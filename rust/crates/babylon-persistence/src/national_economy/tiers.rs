//! God-mode tier pages (ADR347 A): a place, its state and the nation, each the exact sum of the
//! tier below it. Nothing here is stored, hashed or read by the tick.
//!
//! A page reads only what one frame's material state already holds:
//!
//! - households and persons: the recurring economy's cohorts, each at its principal's location;
//! - employed persons, by the QCEW owner of the site they work at: each member's scheduled hours
//!   for the period over its pool's hours per person. The tick checks those hours against the
//!   graph's staffing stocks at every close, so the quotient is the stock;
//! - public payroll, by public owner: the scheduled payroll, that is each member's scheduled hours
//!   at its hourly wage under the terms in force. A reopened game holds no past wage receipts, so
//!   a page built from receipts would differ between a played game and a reopened one;
//! - public cash: the public accounts at each place. The national fund stands at 11001, but by
//!   its identity it is the nation's, so it is on the nation's page alone, on its own line.
//!
//! A place is a domestic county where something stands: a protected county or a catchment's hub.
//! A place's state is its county's two-digit prefix (`Jurisdiction::parent`). A location abroad or
//! in a dependency is outside the tree and on no page. Counts are `u64` and money is `Currency`;
//! every sum is checked, and an overflow refuses the page.

use super::laws::Jurisdiction;
use crate::economic_catalog::{EconomicOpening, EconomicSiteSource};
use crate::national_economy;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::QcewOwnership;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    AccountId, CircuitAccounting, EmploymentTerms, FinalDemandPrincipal, FinalDemandPrincipalId,
    HouseholdCohort, InstitutionLocation, MaterialCircuitState, MemberLaborCapacityRow,
    MonetaryBook, PublicAccountId, SiteId, StaffingMemberId, UnitId,
};
use babylon_practice_contract::{
    ForceJurisdiction, ForceKind, ForcePayroll, PerceivedThreat, StateForces, StateTreeRecord,
    TreeNodeId,
};
use babylon_tick::material_world::CityPdRegister;
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt::{Display, Formatter, Result as FmtResult};
use std::result::Result as StdResult;

/// Why a page, or the index it reads, cannot be built.
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TierError {
    /// A count or an amount does not fit its type.
    Overflow,
    /// The state keeps no monetary recurring economy, so it has no households and no book.
    NoMonetaryEconomy,
    /// The opening seeds a site twice.
    DuplicateSite(SiteId),
    /// The opening seeds two staffing pools for one site and labor unit.
    DuplicatePool(SiteId),
    /// A staffing pool or an employment term names a site the opening does not seed.
    UnknownSite(SiteId),
    /// An employment term's site and labor unit have no staffing pool.
    UnknownPool(SiteId),
    /// A member has two employment terms, or two scheduled rows for the period.
    DuplicateMember(StaffingMemberId),
    /// A member has no scheduled hours for the period.
    UnscheduledMember(StaffingMemberId),
    /// A member's scheduled hours are not whole persons at its pool's hours per person.
    PartialPerson(StaffingMemberId),
    /// A household cohort's principal has no location.
    UnlocatedHousehold(FinalDemandPrincipalId),
    /// A principal is given two different locations.
    ConflictingPrincipalLocation(FinalDemandPrincipalId),
    /// A public account other than the national fund has no location.
    UnlocatedPublicAccount(PublicAccountId),
    /// A public account is given two different locations.
    ConflictingPublicLocation(PublicAccountId),
    /// No place of the economy lies in the jurisdiction.
    UnknownJurisdiction(Jurisdiction),
    /// The jurisdiction is abroad or a dependency, outside the tree.
    OutsideTree(Jurisdiction),
}

impl Display for TierError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        write!(formatter, "tier page refused: {self:?}")
    }
}

impl Error for TierError {}

type Result<T> = StdResult<T, TierError>;

fn add_count(total: &mut u64, value: u64) -> Result<()> {
    *total = total.checked_add(value).ok_or(TierError::Overflow)?;
    Ok(())
}

fn add_money(total: &mut Currency, value: Currency) -> Result<()> {
    *total = total.checked_add(value).map_err(|_| TierError::Overflow)?;
    Ok(())
}

fn zero() -> Currency {
    Currency::from_micro_units(0)
}

/// Households and persons whose principal stands in the jurisdiction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HouseholdLine {
    /// Ordinary households; a collective residence counts persons and no household.
    pub households: u64,
    pub persons: u64,
}

/// Employed persons at the jurisdiction's sites, by the QCEW owner of the site.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EmployedLine {
    pub private: u64,
    pub local: u64,
    pub state: u64,
    pub federal: u64,
    /// At sites whose source names no QCEW owner: household enterprises, resident-employer
    /// fallbacks and the Designed counterparts. The opening claims no ownership for them.
    pub unattributed: u64,
}

impl EmployedLine {
    /// Every employed person of the line: the four owners and the unattributed.
    ///
    /// # Errors
    /// `Overflow` if the sum does not fit in `u64`.
    pub fn total(self) -> Result<u64> {
        let mut total = 0;
        for count in [
            self.private,
            self.local,
            self.state,
            self.federal,
            self.unattributed,
        ] {
            add_count(&mut total, count)?;
        }
        Ok(total)
    }

    fn slot(&mut self, owner: Option<QcewOwnership>) -> &mut u64 {
        match owner {
            Some(QcewOwnership::Private) => &mut self.private,
            Some(QcewOwnership::LocalGovernment) => &mut self.local,
            Some(QcewOwnership::StateGovernment) => &mut self.state,
            Some(QcewOwnership::FederalGovernment) => &mut self.federal,
            None => &mut self.unattributed,
        }
    }

    fn add(&mut self, other: Self) -> Result<()> {
        add_count(&mut self.private, other.private)?;
        add_count(&mut self.local, other.local)?;
        add_count(&mut self.state, other.state)?;
        add_count(&mut self.federal, other.federal)?;
        add_count(&mut self.unattributed, other.unattributed)
    }
}

/// The scheduled public payroll of a period at the jurisdiction's sites, by public owner: each
/// member's scheduled hours at its hourly wage under the terms in force.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PayrollLine {
    pub local: Currency,
    pub state: Currency,
    pub federal: Currency,
}

impl PayrollLine {
    fn zero() -> Self {
        Self {
            local: zero(),
            state: zero(),
            federal: zero(),
        }
    }

    fn slot(&mut self, owner: Option<QcewOwnership>) -> Option<&mut Currency> {
        match owner {
            Some(QcewOwnership::LocalGovernment) => Some(&mut self.local),
            Some(QcewOwnership::StateGovernment) => Some(&mut self.state),
            Some(QcewOwnership::FederalGovernment) => Some(&mut self.federal),
            Some(QcewOwnership::Private) | None => None,
        }
    }

    fn add(&mut self, other: Self) -> Result<()> {
        add_money(&mut self.local, other.local)?;
        add_money(&mut self.state, other.state)?;
        add_money(&mut self.federal, other.federal)
    }
}

/// The government's own account at a tier, beside the public cash its places hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TierAccount {
    /// A place's own accounts are the public accounts located in it.
    Place,
    /// No state government account exists before real state budgets (ADR347 A.1); the state's
    /// public cash is its places'.
    NoStateAccount,
    /// The national fund, by its identity the nation's; `None` where the book holds no fund.
    NationalFund(Option<Currency>),
}

/// The force line of a page (ADR347 A.1 and A.5): which force can act on the organization from
/// this tier, what it holds, and what would make the State take its next step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TierForce {
    /// The campaign carries no force: it plays no City PD.
    NotCarried,
    /// No force acts on the organization from this tier: a place other than City PD's county, a
    /// state other than Michigan, or a tier whose force the campaign's content does not author.
    NoForce,
    /// The force at this tier.
    Force(Box<TierForceLine>),
}

/// One of the three counts of the State's perceived threat (ADR344 R3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ThreatCount {
    OpenCases,
    KnownMembers,
    StrikesLast13,
}

/// The force at a tier, the State tree nodes it pays for, and the State's next step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TierForceLine {
    /// The force: who it is, its positions and its paid time, named and never moved.
    pub force: ForcePayroll,
    /// The nodes the State holds that this force pays for, in id order.
    pub holds: Vec<TreeNodeId>,
    /// The next node in the State's line and the force that would pay for it; None when the
    /// State holds every node.
    pub next: Option<(TreeNodeId, ForceKind)>,
    /// The threat City PD's pooled file documents at this frame.
    pub threat_now: PerceivedThreat,
    /// The threat at the State's last adoption.
    pub threat_at_last_adoption: PerceivedThreat,
    /// The counts that do not stand above their value at the last adoption. The State adopts
    /// only when no count is lower and one is higher, so one of these must still grow (and none
    /// fall). Empty once the threat has grown.
    pub must_grow: Vec<ThreatCount>,
}

/// What a frame holds of the forces and the State's tree, for the force lines of its pages.
#[derive(Clone, Copy, Debug)]
pub struct TierForceSources<'a> {
    /// City PD's shared part as a force.
    pub city_pd: ForcePayroll,
    /// The state and federal forces the admission recomputed.
    pub forces: &'a StateForces,
    /// The State's tree at the frame, where the campaign plays it.
    pub tree: Option<&'a StateTreeRecord>,
    /// The threat City PD's file documents at the frame.
    pub threat_now: PerceivedThreat,
}

impl<'a> TierForceSources<'a> {
    /// What City PD's register holds at the close of `period`: its shared part, its tree, and
    /// the threat its file documents, read as the State's tree turn reads it.
    #[must_use]
    pub fn of_city_pd(pd: &'a CityPdRegister, forces: &'a StateForces, period: u64) -> Self {
        let cases = &pd.state.cases;
        Self {
            city_pd: pd
                .config
                .payroll(pd.detention.as_ref().map(|record| &record.terms)),
            forces,
            tree: pd.state_tree.as_ref(),
            threat_now: PerceivedThreat::from_city_pd(
                cases,
                pd.known_members(),
                babylon_practice_contract::stoppages_documented(cases, period),
            ),
        }
    }
}

/// The force line of one jurisdiction's page: City PD at its county, the state force at
/// Michigan and the federal force at the nation.
#[must_use]
pub fn tier_force(jurisdiction: Jurisdiction, sources: &TierForceSources<'_>) -> TierForce {
    let force = match jurisdiction {
        Jurisdiction::Place(county) => (sources.city_pd.jurisdiction
            == ForceJurisdiction::Place(county.as_bytes()))
        .then_some(sources.city_pd),
        Jurisdiction::State(state) => sources
            .forces
            .state_police
            .filter(|force| force.jurisdiction == ForceJurisdiction::State(state)),
        Jurisdiction::Nation => sources.forces.federal,
        Jurisdiction::Outside(_) => None,
    };
    let Some(force) = force else {
        return TierForce::NoForce;
    };
    let catalog = babylon_practice_contract::state_tree_catalog();
    let (holds, next, remembered) = match sources.tree {
        Some(tree) => (
            tree.holding
                .iter()
                .filter(|node| {
                    babylon_practice_contract::state_tree_payer(node) == Some(force.kind)
                })
                .cloned()
                .collect(),
            babylon_practice_contract::state_tree_next_in_line(&catalog, &tree.holding).and_then(
                |node| {
                    babylon_practice_contract::state_tree_payer(&node.id)
                        .map(|payer| (node.id.clone(), payer))
                },
            ),
            tree.memory.threat_at_last_adoption,
        ),
        None => (Vec::new(), None, PerceivedThreat::default()),
    };
    let now = sources.threat_now;
    let must_grow = if now.has_grown_since(&remembered) {
        Vec::new()
    } else {
        [
            (
                ThreatCount::OpenCases,
                now.open_cases,
                remembered.open_cases,
            ),
            (
                ThreatCount::KnownMembers,
                now.known_members,
                remembered.known_members,
            ),
            (
                ThreatCount::StrikesLast13,
                now.strikes_last_13,
                remembered.strikes_last_13,
            ),
        ]
        .into_iter()
        .filter(|(_, now, then)| now <= then)
        .map(|(count, _, _)| count)
        .collect()
    };
    TierForce::Force(Box::new(TierForceLine {
        force,
        holds,
        next,
        threat_now: now,
        threat_at_last_adoption: remembered,
        must_grow,
    }))
}

/// One god-mode page: a place, a state or the nation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TierPage {
    pub jurisdiction: Jurisdiction,
    pub households: HouseholdLine,
    pub employed: EmployedLine,
    /// Scheduled, not paid: the full period at the terms in force.
    pub public_payroll: PayrollLine,
    /// A place's located public accounts; a state's sum of its places; the nation's sum of its
    /// states, without the national fund.
    pub public_cash: Currency,
    pub account: TierAccount,
    pub force: TierForce,
}

/// Where a site stands and which QCEW owner its source names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct IndexedSite {
    jurisdiction: Jurisdiction,
    owner: Option<QcewOwnership>,
}

/// Each site's place and owner and each pool's hours per person, read from the opening.
///
/// At runtime a site's name is a digest and does not show its owner; the opening's site source
/// does. The index is recomputed from the admitted opening and never stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TierIndex {
    sites: BTreeMap<SiteId, IndexedSite>,
    per_person: BTreeMap<(SiteId, UnitId), u64>,
    fund: PublicAccountId,
}

impl TierIndex {
    /// Index every site of the opening by its location and source owner, and every staffing pool
    /// by its hours per person.
    ///
    /// # Errors
    /// `DuplicateSite` for a site seeded twice, `UnknownSite` for a pool at a site the opening
    /// does not seed, and `DuplicatePool` for two pools of one site and labor unit.
    pub fn from_opening(opening: &EconomicOpening) -> Result<Self> {
        let mut sites = BTreeMap::new();
        for site in &opening.sites {
            let indexed = IndexedSite {
                jurisdiction: Jurisdiction::located(site.location),
                owner: source_owner(&site.source),
            };
            if sites.insert(site.site_id, indexed).is_some() {
                return Err(TierError::DuplicateSite(site.site_id));
            }
        }
        let mut per_person = BTreeMap::new();
        for seed in &opening.staffing {
            let site = seed.pool.site_id();
            if !sites.contains_key(&site) {
                return Err(TierError::UnknownSite(site));
            }
            let hours = seed.pool.policy().hours_per_person();
            if per_person
                .insert((site, seed.pool.unit_id()), hours)
                .is_some()
            {
                return Err(TierError::DuplicatePool(site));
            }
        }
        Ok(Self {
            sites,
            per_person,
            fund: national_economy::fund_account(),
        })
    }
}

/// The QCEW owner a site's source names, if any. A Michigan-sector control site and a Designed
/// site without a retained owner name none.
pub(super) fn source_owner(source: &EconomicSiteSource) -> Option<QcewOwnership> {
    match source {
        EconomicSiteSource::Qcew(key) => Some(key.ownership),
        EconomicSiteSource::Designed {
            source_ownership, ..
        } => *source_ownership,
        EconomicSiteSource::MichiganSector { .. } => None,
    }
}

/// The rows of one frame that a page reads.
#[derive(Clone, Copy, Debug)]
pub struct TierSources<'a> {
    /// The period the scheduled hours belong to: the state's own period.
    pub period: u64,
    pub principals: &'a [FinalDemandPrincipal],
    pub households: &'a [HouseholdCohort],
    pub employment: &'a [EmploymentTerms],
    pub member_labor: &'a [MemberLaborCapacityRow],
    pub locations: &'a [InstitutionLocation],
    pub book: &'a MonetaryBook,
}

impl<'a> TierSources<'a> {
    /// The rows a material state holds.
    ///
    /// # Errors
    /// `NoMonetaryEconomy` for a physical-control state or one without a recurring economy.
    pub fn of_state(state: &'a MaterialCircuitState) -> Result<Self> {
        let CircuitAccounting::Monetary(economy) = &state.accounting else {
            return Err(TierError::NoMonetaryEconomy);
        };
        let recurring = economy
            .recurring
            .as_deref()
            .ok_or(TierError::NoMonetaryEconomy)?;
        Ok(Self {
            period: state.period,
            principals: &state.final_demand_principals,
            households: &recurring.households,
            employment: &economy.employment,
            member_labor: &economy.member_labor,
            locations: &economy.financial.locations,
            book: &economy.book,
        })
    }
}

/// One place's, or one location outside the tree's, own amounts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Totals {
    households: HouseholdLine,
    employed: EmployedLine,
    payroll: PayrollLine,
    cash: Currency,
}

impl Totals {
    fn zero() -> Self {
        Self {
            households: HouseholdLine::default(),
            employed: EmployedLine::default(),
            payroll: PayrollLine::zero(),
            cash: zero(),
        }
    }

    fn add(&mut self, other: &Self) -> Result<()> {
        add_count(&mut self.households.households, other.households.households)?;
        add_count(&mut self.households.persons, other.households.persons)?;
        self.employed.add(other.employed)?;
        self.payroll.add(other.payroll)?;
        add_money(&mut self.cash, other.cash)
    }
}

/// Every place's amounts for one frame, from which each page sums.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TierLedger {
    /// Keyed by `Jurisdiction::Place`, or by `Jurisdiction::Outside` for what stands outside the
    /// tree and is on no page.
    places: BTreeMap<Jurisdiction, Totals>,
    fund: Option<Currency>,
}

impl TierLedger {
    /// Place every household, employed person, scheduled wage and public account of a frame.
    ///
    /// # Errors
    /// Refuses a row it cannot place (an unlocated household or public account, a site or pool
    /// the index does not hold, a member without whole scheduled persons), a location given
    /// twice, and an overflow.
    pub fn collect(index: &TierIndex, sources: &TierSources<'_>) -> Result<Self> {
        let mut ledger = Self {
            places: BTreeMap::new(),
            fund: None,
        };
        ledger.add_households(sources)?;
        ledger.add_staffing(index, sources)?;
        ledger.add_cash(index, sources)?;
        Ok(ledger)
    }

    fn at(&mut self, jurisdiction: Jurisdiction) -> &mut Totals {
        self.places.entry(jurisdiction).or_insert_with(Totals::zero)
    }

    fn add_households(&mut self, sources: &TierSources<'_>) -> Result<()> {
        let mut located = BTreeMap::new();
        for principal in sources.principals {
            if let Some(previous) = located.insert(principal.id, principal.location) {
                if previous != principal.location {
                    return Err(TierError::ConflictingPrincipalLocation(principal.id));
                }
            }
        }
        for cohort in sources.households {
            let location: EconomicLocation = *located
                .get(&cohort.principal_id)
                .ok_or(TierError::UnlocatedHousehold(cohort.principal_id))?;
            let line = &mut self.at(Jurisdiction::located(location)).households;
            add_count(&mut line.households, cohort.households)?;
            add_count(&mut line.persons, cohort.persons)?;
        }
        Ok(())
    }

    fn add_staffing(&mut self, index: &TierIndex, sources: &TierSources<'_>) -> Result<()> {
        let mut scheduled = BTreeMap::new();
        for row in sources.member_labor {
            if row.period == sources.period
                && scheduled
                    .insert(row.member_id, row.available_hours)
                    .is_some()
            {
                return Err(TierError::DuplicateMember(row.member_id));
            }
        }
        let mut seen = BTreeSet::new();
        for terms in sources.employment {
            if !seen.insert(terms.member_id) {
                return Err(TierError::DuplicateMember(terms.member_id));
            }
            let site = index
                .sites
                .get(&terms.site_id)
                .ok_or(TierError::UnknownSite(terms.site_id))?;
            let per_person = *index
                .per_person
                .get(&(terms.site_id, terms.unit_id))
                .ok_or(TierError::UnknownPool(terms.site_id))?;
            let hours = *scheduled
                .get(&terms.member_id)
                .ok_or(TierError::UnscheduledMember(terms.member_id))?;
            if hours.checked_rem(per_person) != Some(0) {
                return Err(TierError::PartialPerson(terms.member_id));
            }
            let employed = hours / per_person;
            let totals = self.at(site.jurisdiction);
            add_count(totals.employed.slot(site.owner), employed)?;
            if let Some(slot) = totals.payroll.slot(site.owner) {
                let wage = terms.compensation.wage_rate().micro_units();
                let payroll = i128::from(hours)
                    .checked_mul(wage)
                    .ok_or(TierError::Overflow)?;
                add_money(slot, Currency::from_micro_units(payroll))?;
            }
        }
        Ok(())
    }

    fn add_cash(&mut self, index: &TierIndex, sources: &TierSources<'_>) -> Result<()> {
        let mut located = BTreeMap::new();
        for row in sources.locations {
            let AccountId::Public(account) = row.account else {
                continue;
            };
            if let Some(previous) = located.insert(account, row.location) {
                if previous != row.location {
                    return Err(TierError::ConflictingPublicLocation(account));
                }
            }
        }
        for (account, cash) in sources.book.cash_accounts() {
            let AccountId::Public(account) = *account else {
                continue;
            };
            if account == index.fund {
                self.fund = Some(*cash);
                continue;
            }
            let location: EconomicLocation = *located
                .get(&account)
                .ok_or(TierError::UnlocatedPublicAccount(account))?;
            add_money(&mut self.at(Jurisdiction::located(location)).cash, *cash)?;
        }
        Ok(())
    }

    /// Every jurisdiction with a page, in `Jurisdiction` order: the nation, then each state with
    /// a place, then each place.
    #[must_use]
    pub fn jurisdictions(&self) -> Vec<Jurisdiction> {
        let places = self
            .places
            .keys()
            .copied()
            .filter(|place| matches!(place, Jurisdiction::Place(_)));
        let mut tree: BTreeSet<Jurisdiction> = places.clone().collect();
        tree.extend(places.filter_map(Jurisdiction::parent));
        tree.insert(Jurisdiction::Nation);
        tree.into_iter().collect()
    }

    /// The page of one jurisdiction: a place's own amounts, a state's sum of its places, or the
    /// nation's sum of its states with the national fund on its own line.
    ///
    /// # Errors
    /// `UnknownJurisdiction` for a place or a state in which nothing stands, `OutsideTree` for a
    /// location abroad or in a dependency, and `Overflow`.
    pub fn page(&self, jurisdiction: Jurisdiction) -> Result<TierPage> {
        let (totals, account) = match jurisdiction {
            Jurisdiction::Place(_) => (
                *self
                    .places
                    .get(&jurisdiction)
                    .ok_or(TierError::UnknownJurisdiction(jurisdiction))?,
                TierAccount::Place,
            ),
            Jurisdiction::State(_) => (self.state(jurisdiction)?, TierAccount::NoStateAccount),
            Jurisdiction::Nation => (self.nation()?, TierAccount::NationalFund(self.fund)),
            Jurisdiction::Outside(_) => return Err(TierError::OutsideTree(jurisdiction)),
        };
        Ok(TierPage {
            jurisdiction,
            households: totals.households,
            employed: totals.employed,
            public_payroll: totals.payroll,
            public_cash: totals.cash,
            account,
            force: TierForce::NotCarried,
        })
    }

    fn state(&self, state: Jurisdiction) -> Result<Totals> {
        let mut sum = Totals::zero();
        let mut any = false;
        for (place, totals) in &self.places {
            if place.parent() == Some(state) {
                sum.add(totals)?;
                any = true;
            }
        }
        if any {
            Ok(sum)
        } else {
            Err(TierError::UnknownJurisdiction(state))
        }
    }

    fn nation(&self) -> Result<Totals> {
        let mut sum = Totals::zero();
        for state in self.jurisdictions() {
            if matches!(state, Jurisdiction::State(_)) {
                sum.add(&self.state(state)?)?;
            }
        }
        Ok(sum)
    }
}

/// The god-mode page of one jurisdiction at the frame a material state holds.
///
/// # Errors
/// Refuses a state without a monetary recurring economy, and whatever `TierLedger::collect` and
/// `TierLedger::page` refuse.
pub fn tier_page(
    index: &TierIndex,
    state: &MaterialCircuitState,
    jurisdiction: Jurisdiction,
) -> Result<TierPage> {
    TierLedger::collect(index, &TierSources::of_state(state)?)?.page(jurisdiction)
}

#[cfg(test)]
#[path = "tiers_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tiers_national_tests.rs"]
mod national_tests;
