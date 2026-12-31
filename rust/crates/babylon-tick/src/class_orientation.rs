//! The class orientation (ledger 1.2, "how classes orient"; ADR366 as amended by ADR425): each period, how many of
//! each household group survive by going along with the order, how many with the movement, how many took the fascist
//! offer, and how many nobody has reached.
//!
//! What going along pays decides it (`crate::leaning`). For each household group it is what its people got beyond
//! their own labour (`crate::transfer`), their share of profit, what the State paid them, and what a won raise adds
//! that the first does not already count. Each is counted once, and every amount is the period's own exact money.
//!
//! - Those who live off the transfer defend it. When a year of what going along pays is worth less than the best year
//!   of the last two, that part of them is threatened. The ones the movement met beforehand count themselves with the
//!   people below them; the rest take the offer that fascism makes them.
//! - Those whom the transfer misses have nothing to lose. They go along only while their needs are met, and meeting
//!   them wins them (`crate::leaning::meet`).
//! - A member or a recipient of food from common land stays with the movement where it can replace what they give up
//!   with what is left of its provision after repression: q = min(1, O ÷ R), the hours its members gave last period over the paid hours the forces spent
//!   against it then (the Director's "Keep O÷R").
//!
//! Where a county's nations are counted, each nation's people of a group weigh what they themselves lost, and the
//! group's sides are the sum of theirs (ADR487, `crate::nation_sides`).
//!
//! Two questions are asked in one place each, so that a later rule can narrow or widen them: whom the movement
//! *reached* ([`Movement::reached_at`]) and whether it has *proven* that it can keep people alive
//! ([`Movement::has_proven_itself`]).
//!
//! A household group is a pool of persons. Its persons who went without are the largest share of any one need or
//! service that went unmet: the fewest it could be, if the same persons went without everything. Without a movement
//! that keeps them they are stranded, the Warsaw case: they revolt with no proven way out.
//!
//! A raise an organization's strike won (the Director's ruling of 2026-12-17 on trade-union strikes) is a concession:
//! the rise on every hour paid at the won workplace, member or not (PF11), counts on the order's side while the
//! contract covers the period, and is taken out of what the household bought beyond its needs. Where the line's raise
//! counts is one switch, [`credit_of`]. Members' struck hours under an anti-imperialist call count in O as hours given
//! to the organization; a trade-union call's do not. Nobody's leaning is written by a strike.
//!
//! The step runs after the class reading, only where the graph carries the class layer, and writes the four counts on
//! each of a group's memberships through the observed write log.

use crate::class_reading::{self, ClassReadingError, HouseholdStake, Relation};
use crate::leaning::{self, GroupLeaning, Leaning, Meeting, Part, Showing};
use crate::material_staffing::{
    self, MaterialStaffingError, StaffingComposition, StaffingEffectContext,
};
use crate::material_world::{
    CityPdRegister, ClassHoursRegister, GroupMemory, WorkplaceMemory, PERSON, YEAR_PERIODS,
};
use crate::members_gave::MembersGave;
use crate::nation_sides::{self, NationPart, OrderPaid, Stand};
use babylon_bsl::causal_contract::{
    self, AuditReceipt, ContractError, EvidenceClass, RuleContract, RuleRole,
};
use babylon_bsl::evaluator::{EvalCode, EvalError};
use babylon_bsl::structural_verbs::{
    EffectExecutor, PendingWrite, UpdateOp, WriteOperand, WriteTarget,
};
use babylon_bsl::write_log::CollectingWriteLog;
use babylon_graph::substrate::{GraphError, GraphSubstrate, HyperedgeId, NodeId};
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    CommonHarvestReceipt, FinalDemandPrincipal, FinalDemandPrincipalId, GoodId,
    HouseholdConsumptionReceipt, HouseholdDemandReceipt, HouseholdServiceReceipt,
    HouseholdTierReceipt, LaborCompensation, MarketClearingReceipt, MarketMoment,
    MemberLaborUseReceipt, PublicProgramReceipt, SiteId, UnitId, WithheldReceipt,
};
use babylon_practice_contract::{
    BenefitKind, CityPdOutcome, EngagementInformant, EngagementSanctuary, FactionGround,
    FactionPlace, ForceKind, MemberRole, OrganizationBook, OrganizationBrought,
    OrganizationMemberId, OrganizerFullTimeRow, OrganizerMemberContacts, OrganizerPeriodJournal,
    OrganizerPeriodJournalEntries, OrganizerState, OrganizerStrikeCall, StateForces, StrikeLine,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;

/// The native composition's governed rule identity.
pub const CLASS_ORIENTATION_ID: &str = "class/orientation";

const CLASS: &str = "CLASS";
/// A membership's people by how they lean: the four come to all of them.
pub const LEANINGS: [&str; 4] = [
    "class/liberal",
    "class/revolutionary",
    "class/fascist",
    "class/stranded",
];
const WITHOUT: &str = "class/without";
const PERSONS: &str = "class/persons";
const RENT_SHARE: &str = "class/rent-share";

/// The sums each class body carries of what its households weighed this period, in micro-units
/// (the class screen's survival panel), each beside the field that keeps the period before's.
/// The before-field is written only where the period before wrote its own.
const BODY_MONEY: [(&str, Option<&str>); 7] = [
    (
        "class-body/rent-share",
        Some("class-body/rent-share-before"),
    ),
    (
        "class-body/social-wage",
        Some("class-body/social-wage-before"),
    ),
    ("class-body/won-raise", Some("class-body/won-raise-before")),
    ("class-body/won-raise-in-rent", None),
    ("class-body/comforts", Some("class-body/comforts-before")),
    (
        "class-body/strike-pay",
        Some("class-body/strike-pay-before"),
    ),
    (
        "class-body/home-share",
        Some("class-body/home-share-before"),
    ),
];
/// The movement as the period opened, the same on every body: whether there is one and its
/// provision is proven, and O and R in hours.
const BODY_MOVEMENT: &str = "class-body/movement";
const BODY_HOURS: [(&str, &str); 2] = [
    (
        "class-body/movement-hours",
        "class-body/movement-hours-before",
    ),
    (
        "class-body/repression-hours",
        "class-body/repression-hours-before",
    ),
];

/// Which side of the comparison a won raise counts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Credit {
    /// The order pays it: it raises the household's odds of surviving by going along.
    Order,
    /// The movement's own organs won and keep it: it counts with what the movement provides.
    Movement,
}

/// Where a raise won on `line` counts (the Director's ruling of 2026-12-17 on trade-union strikes).
/// Every raise counts with the order, whichever line called the strike: imperial rent pays it either
/// way. The anti-imperialist line earns organization hours instead (`struck_hours_count`), not a
/// different raise. The Director, 2026-12-18, on a raise won by an anti-imperialist strike: "Yes,
/// acquiescence".
#[must_use]
pub const fn credit_of(line: StrikeLine) -> Option<Credit> {
    match line {
        StrikeLine::TradeUnion | StrikeLine::AntiImperialist => Some(Credit::Order),
    }
}

/// Whether members' struck hours under a call put on `line` count in O as hours given to the
/// organization (Q8 b): an anti-imperialist strike pays in organization hours, a trade-union
/// strike does not. A call under no line counts none.
#[must_use]
pub const fn struck_hours_count(line: Option<StrikeLine>) -> bool {
    matches!(line, Some(StrikeLine::AntiImperialist))
}

/// A raise an organization won (PF11): the rise of an hour at a workplace and unit, from the
/// contract's first period to its last, and the side it counts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Concession {
    pub site_id: SiteId,
    pub unit_id: UnitId,
    pub from_period: u64,
    pub last_period: u64,
    /// The rise of an hour, in micro-units.
    pub rise_micros_per_hour: u128,
    pub credit: Credit,
}

impl Concession {
    /// The concessions of `book`'s contracts, in its order: each contract won on a line that
    /// counts somewhere. A contract won under no line counts on neither side.
    #[must_use]
    pub fn of_book(book: &OrganizationBook) -> Vec<Self> {
        book.contracts
            .iter()
            .filter_map(|contract| {
                let credit = credit_of(contract.line?)?;
                let rise = u128::try_from(contract.rise_micros_per_hour).ok()?;
                Some(Self {
                    site_id: SiteId::from_bytes(contract.site_id),
                    unit_id: UnitId::from_bytes(contract.unit_id),
                    from_period: contract.from_period,
                    last_period: contract.last_period,
                    rise_micros_per_hour: rise,
                    credit,
                })
            })
            .collect()
    }

    /// Whether the won rate is paid in `period`: the contract covers it, so the employer may not
    /// cut (PF11). A renewed contract covers its new term.
    #[must_use]
    pub const fn covers(&self, period: u64) -> bool {
        self.from_period <= period && period <= self.last_period
    }
}

/// The hours of one workplace's part in the movement's fight with the forces, in one period.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorkplaceHours {
    /// What members who work there gave in assignments, contacts and struck hours.
    pub given: u64,
    /// What a force spent on detaining them.
    pub against: u64,
}

/// The movement as the period opened: who is on its roster, whether its provision is proven, the
/// hours its members gave and the paid hours the forces spent against it last period, and what
/// its fund brought each household then.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Movement {
    /// The households with a member on the roster, by household group: a slice counts all of its households.
    pub members: BTreeMap<FinalDemandPrincipalId, u64>,
    /// Those of them that joined where they live, because nobody there is paid (ADR190).
    pub at_home: BTreeMap<FinalDemandPrincipalId, u64>,
    /// Whether the organization has come through a City PD action.
    pub came_through: bool,
    /// The people its members talked with at each workplace last period.
    pub talked_with: BTreeMap<SiteId, u64>,
    /// O: the hours the organization's members gave last period, their assigned work delivered
    /// and their contacts, including hours sent away from work.
    pub organization_hours: u64,
    /// R: the paid hours City PD and the forces above it spent against the organization last
    /// period, its completed visits and each detention begun then at its force's hours.
    pub repression_hours: u64,
    /// The part of both that belongs to one workplace, by workplace (ADR423). The organizer's own hours, those of a
    /// group on the roster whole, cadre off the job and City PD's visits belong to the organization alone.
    pub workplaces: BTreeMap<SiteId, WorkplaceHours>,
    /// What the organization's fund paid each household's members last period, in micro-units.
    pub provision: BTreeMap<FinalDemandPrincipalId, u128>,
    /// The raises its strikes won, from its book's contracts.
    pub concessions: Vec<Concession>,
    /// O again, by who gave it: what counts for holding the county reads this (R261231).
    pub gave: MembersGave,
    /// The people it had met at a workplace whom the county's faction turned back last period (ADR481).
    pub turned_back: Option<(SiteId, u64)>,
}

impl Movement {
    /// The people whom the movement reached at `site` last period: those its members met at work. The one place that
    /// says what reaching somebody takes.
    #[must_use]
    pub fn reached_at(&self, site: SiteId) -> u64 {
        self.talked_with.get(&site).copied().unwrap_or(0)
    }

    /// Whether the movement has proven that it can keep people alive: it came through a City PD action. The one place
    /// that says what proof takes.
    #[must_use]
    pub const fn has_proven_itself(&self) -> bool {
        self.came_through
    }

    /// The share of the movement that survives repression, q = min(1, O ÷ R) (the Director's
    /// "Keep O÷R"), as an exact part over a whole: the whole of it where nothing was spent
    /// against it.
    #[must_use]
    pub fn survival(&self) -> (u64, u64) {
        if self.repression_hours == 0 {
            (1, 1)
        } else {
            (
                self.organization_hours.min(self.repression_hours),
                self.repression_hours,
            )
        }
    }

    /// Put `hours` down for the one who gave them: the organizer and the cadre together, and a supporter with the rest
    /// of their household group. Someone no longer on the roster gave them to nobody's credit.
    fn credit(
        &mut self,
        book: &OrganizationBook,
        member: OrganizationMemberId,
        hours: u64,
        at_program: bool,
    ) {
        let Some(row) = book.roster.member(member) else {
            return;
        };
        if row.role != MemberRole::Supporter {
            self.gave.cadre = self.gave.cadre.saturating_add(hours);
            return;
        }
        let group = FinalDemandPrincipalId::from_bytes(row.household);
        let crew = self.gave.crews.entry(group).or_default();
        let sum = if at_program {
            &mut crew.at_programs
        } else {
            &mut crew.hours
        };
        *sum = sum.saturating_add(hours);
    }

    /// The crew's workplace gets its hours even if the meeting sends it elsewhere.
    /// Cadre off the job can still meet workers there on the organization's time.
    fn record_contacts(
        &mut self,
        contacts: &OrganizerMemberContacts,
        away: &[OrganizerFullTimeRow],
    ) {
        let site = SiteId::from_bytes(contacts.workplace.site_id);
        for row in &contacts.hours {
            self.organization_hours = self.organization_hours.saturating_add(row.hours);
            if on_the_job(away, row.member) && !contacts.from_home() {
                let there = self.workplaces.entry(site).or_default();
                there.given = there.given.saturating_add(row.hours);
            }
        }
        if contacts.at_work() {
            let met = self.talked_with.entry(site).or_default();
            *met = met.saturating_add(contacts.households_reached);
        }
    }

    fn record_period(
        &mut self,
        book: &OrganizationBook,
        journal: &OrganizerPeriodJournal,
        city_pd: Option<&CityPdRegister>,
        forces: &StateForces,
    ) {
        let Some(last) = journal.latest() else {
            return;
        };
        // The roster already carries the next meeting's orders. Use the period
        // that earned these hours, including a last period spent looking for work.
        let away = last
            .meeting
            .as_ref()
            .map_or(&[][..], |meeting| meeting.full_time.as_slice());
        if let Some(meeting) = &last.meeting {
            for row in &meeting.assigned_work {
                self.organization_hours =
                    self.organization_hours.saturating_add(row.delivered_hours);
                self.credit(book, row.member, row.delivered_hours, false);
                if let Some(site) = member_site(book, row.member, away, &journal.periods) {
                    let there = self.workplaces.entry(site).or_default();
                    there.given = there.given.saturating_add(row.delivered_hours);
                }
            }
            for contacts in &meeting.member_contacts {
                let at_program = contacts.on_common_land || contacts.giving_care;
                for row in &contacts.hours {
                    self.credit(book, row.member, row.hours, at_program);
                }
                self.record_contacts(contacts, away);
            }
        }
        if let Some(pd) = city_pd {
            self.repression_hours = visit_hours(pd, last.period);
            for (participant, hours) in detention_hours(pd, forces, last.period) {
                self.repression_hours = self.repression_hours.saturating_add(hours);
                let member = OrganizationMemberId::from_bytes(participant);
                // A detention can precede a resignation in this meeting. A member
                // who left earlier no longer belongs to the workplace local.
                if let Some(site) = member_site(book, member, away, std::slice::from_ref(last)) {
                    let there = self.workplaces.entry(site).or_default();
                    there.against = there.against.saturating_add(hours);
                }
            }
        }
    }

    /// The movement as `state` and its journal open the period, with the paid hours `city_pd`
    /// and `forces` spent against it; none without an organization book. `withheld` is the
    /// period's hours withheld by order: under a call standing as the period opened on the
    /// anti-imperialist line, its members' struck hours count in O (Q8 b).
    #[must_use]
    pub fn read(
        state: &OrganizerState,
        journal: Option<&OrganizerPeriodJournal>,
        city_pd: Option<&CityPdRegister>,
        forces: &StateForces,
        withheld: &[WithheldReceipt],
    ) -> Option<Self> {
        let book = state.organization.as_ref()?;
        let household = |id: OrganizationMemberId| {
            book.roster
                .member(id)
                .map(|member| FinalDemandPrincipalId::from_bytes(member.household))
        };
        let mut movement = Self {
            came_through: state
                .engagement
                .as_ref()
                .is_some_and(|engagement| engagement.proven.is_some()),
            concessions: Concession::of_book(book),
            turned_back: state
                .faction
                .as_ref()
                .and_then(|faction| faction.turned_back)
                .map(|crew| (SiteId::from_bytes(crew.site), crew.people)),
            ..Self::default()
        };
        for member in book.roster.members() {
            let households = movement
                .members
                .entry(FinalDemandPrincipalId::from_bytes(member.household))
                .or_default();
            let count = member.slice_households().unwrap_or(1);
            *households = households.saturating_add(count);
            if member.slice.is_some_and(|slice| slice.is_at_home()) {
                let at_home = movement
                    .at_home
                    .entry(FinalDemandPrincipalId::from_bytes(member.household));
                let at_home = at_home.or_default();
                *at_home = at_home.saturating_add(count);
            }
            if member.role == MemberRole::Supporter {
                let group = FinalDemandPrincipalId::from_bytes(member.household);
                let crew = movement.gave.crews.entry(group).or_default();
                crew.households = crew.households.saturating_add(count);
            }
        }
        // Struck hours count by the line of the call at the workplace they were struck at: a strike may stand at
        // several, each called on the line held then (ADR506). A call that names none is at the organization's own.
        let counts = |row: &WithheldReceipt| {
            let named = |call: &OrganizerStrikeCall| {
                call.workplace
                    .is_some_and(|terms| terms.site_id == row.site_id.as_bytes())
            };
            state
                .standing_calls()
                .find(named)
                .or_else(|| state.standing_calls().find(|call| call.workplace.is_none()))
                .is_some_and(|call| struck_hours_count(call.line))
        };
        for row in withheld {
            if movement.members.contains_key(&row.payee) && counts(row) {
                movement.organization_hours = movement
                    .organization_hours
                    .saturating_add(row.withheld_hours);
                let crew = movement.gave.crews.entry(row.payee).or_default();
                crew.hours = crew.hours.saturating_add(row.withheld_hours);
                let there = movement.workplaces.entry(row.site_id).or_default();
                there.given = there.given.saturating_add(row.withheld_hours);
            }
        }
        if let Some(journal) = journal {
            movement.record_period(book, journal, city_pd, forces);
        }
        let strike_pay = |row: &&OrganizationBrought| row.benefit.kind == BenefitKind::StrikePay;
        for row in book.brought.iter().filter(strike_pay) {
            if row.benefit.period != state.period || row.benefit.money_micros <= 0 {
                continue;
            }
            if let Some(principal) = household(row.member) {
                let paid = movement.provision.entry(principal).or_default();
                *paid = paid.saturating_add(row.benefit.money_micros.unsigned_abs());
            }
        }
        Some(movement)
    }
}

fn on_the_job(away: &[OrganizerFullTimeRow], member: OrganizationMemberId) -> bool {
    away.binary_search_by_key(&member, |row| row.member)
        .is_err()
}

/// A slice keeps its workplace for its lifetime. Only a member no longer
/// on the roster needs the meeting record. In particular, an engagement
/// can kill a cadre after delivery. Trace a learner back to the crew it left.
fn member_site(
    book: &OrganizationBook,
    mut member: OrganizationMemberId,
    away: &[OrganizerFullTimeRow],
    periods: &[OrganizerPeriodJournalEntries],
) -> Option<SiteId> {
    if !on_the_job(away, member) {
        return None;
    }
    if let Some(current) = book.roster.member(member) {
        let at_work = current.slice.filter(|slice| !slice.is_at_home());
        return at_work.map(|slice| SiteId::from_bytes(slice.site_id));
    }
    for meeting in periods
        .iter()
        .rev()
        .filter_map(|entry| entry.meeting.as_ref())
    {
        if let Some(crew) = meeting
            .learners
            .iter()
            .find(|row| row.member == member)
            .and_then(|row| row.came_out_of)
        {
            member = crew;
        }
        for row in &meeting.membership {
            let Some(slice) = row.slice else { continue };
            if OrganizationMemberId::derive_slice(book.roster.organization(), row.household, &slice)
                == member
            {
                return (!slice.is_at_home()).then(|| SiteId::from_bytes(slice.site_id));
            }
        }
    }
    None
}

/// The paid hours of City PD's visits completed in `period`, at their attendance.
fn visit_hours(pd: &CityPdRegister, period: u64) -> u64 {
    pd.attempts
        .iter()
        .filter(|attempt| {
            attempt.receipt.resolve_period == period
                && attempt.receipt.outcome == CityPdOutcome::Completed
        })
        .fold(0_u64, |hours, attempt| {
            hours.saturating_add(attempt.receipt.attendance_hours)
        })
}

/// Each member a force began to hold in `period`, with the paid hours its force's detention act costs.
fn detention_hours<'a>(
    pd: &'a CityPdRegister,
    forces: &'a StateForces,
    period: u64,
) -> impl Iterator<Item = ([u8; 32], u64)> + 'a {
    pd.detention.iter().flat_map(move |record| {
        record
            .held
            .iter()
            .filter(move |row| row.detention.from_period == period)
            .map(move |row| {
                (
                    row.detention.participant_id,
                    detention_price(pd, forces, row.detention.force_kind()),
                )
            })
    })
}

/// The paid hours that `force` spends to hold one member; none where it cannot hold anyone.
pub(crate) fn detention_price(pd: &CityPdRegister, forces: &StateForces, force: ForceKind) -> u64 {
    let price = match force {
        ForceKind::CityPd => pd.detention.as_ref().map(|record| record.terms.price),
        ForceKind::StatePolice => forces
            .state_police
            .as_ref()
            .and_then(|force| force.detention)
            .map(|detention| detention.price),
        ForceKind::Federal => forces
            .federal
            .as_ref()
            .and_then(|force| force.detention)
            .map(|detention| detention.price),
    };
    price.map_or(0, |price| price.hours)
}

/// The receipt rows and readings the orientation needs, borrowed from one closed period.
#[derive(Clone, Copy, Debug)]
pub struct OrientationReceipts<'a> {
    /// Each household's stake in the order, from the period's class reading.
    pub stakes: &'a BTreeMap<NodeId, HouseholdStake>,
    pub consumption: &'a [HouseholdConsumptionReceipt],
    pub services: &'a [HouseholdServiceReceipt],
    pub demand: &'a [HouseholdDemandReceipt],
    /// The period's short markets, to value food from common land at each shop's posted price.
    pub markets: &'a [MarketClearingReceipt],
    pub tiers: &'a [HouseholdTierReceipt],
    pub programs: &'a [PublicProgramReceipt],
    /// What each household took of what the members' programs gave: the food grown on common land, and care.
    pub harvests: &'a [CommonHarvestReceipt],
    /// The needs that only the State's offices meet, which no program of a movement can.
    pub public_offices: &'a BTreeSet<(GoodId, UnitId)>,
    /// Each member's waged hours at each workplace, which a won raise is paid on.
    pub labor_use: &'a [MemberLaborUseReceipt],
    /// The movement as the period opened; none in a campaign without an organization.
    pub movement: Option<&'a Movement>,
    /// Where each final-demand principal lives: a household pool's county, which its Contact
    /// cards are dealt in (ADR368 and ADR369 as amended 2026-12-18).
    pub residents: &'a [FinalDemandPrincipal],
    /// What each group has in the homes it lives in and who of it has none, where the graph holds a place's homes
    /// (ADR430, ADR435). The one place the class rules read a home from.
    pub homes: &'a BTreeMap<FinalDemandPrincipalId, HomeStanding>,
    /// The settler program's offer in the county whose nations are counted; none without them (ADR480).
    pub offer: Option<&'a OfferMade>,
}

/// How one household group stands with its homes as a period closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HomeStanding {
    pub households: u64,
    /// Those of them that own their home.
    pub owned: u64,
    /// Those with no home.
    pub without: u64,
    /// The tenants and the owners among them whom the court's officers put out this period.
    pub tenants_put_out: u64,
    pub owners_put_out: u64,
    /// Those that own their home and owe nothing on it.
    pub paid_off: u64,
    /// The price of its homes less what is owed on each, in micro-units.
    pub equity: u128,
    /// The interest it paid on its home loans this period, in micro-units.
    pub interest: u128,
}

impl HomeStanding {
    /// What owning pays a group that goes along (ADR435; the Director, 2026-12-24, "Take all four"): when the order
    /// falls it loses the price of its homes and the debt on them and keeps the roof, so it is what it owns spread
    /// over a year, less the interest that would end. Nothing where the interest is more.
    #[must_use]
    pub const fn pays(&self) -> u128 {
        (self.equity / YEAR_PERIODS as u128).saturating_sub(self.interest)
    }
}

/// The settler program's offer as a period closed: whom it is made to and what it is worth to them (R2 of ADR367).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OfferMade {
    /// Each household group's people by nation, in the nations' order, with whom it is made to and whom it takes from.
    pub to: BTreeMap<FinalDemandPrincipalId, Vec<NationPart>>,
    /// The workplace whose wages are paid out of the budget for repression, whatever nation draws them.
    pub police: Option<SiteId>,
    /// What it would pay each of them a period, in micro-units.
    pub each: u128,
    /// What each household group was paid in wages, in micro-units.
    pub wages: BTreeMap<FinalDemandPrincipalId, u128>,
    /// A member's dues, as a share of their pay in basis points.
    pub dues_bps: u16,
    /// Whether the program is law and pays already.
    pub pays: bool,
}

impl OfferMade {
    /// The county as its faction finds it: its people at `places`, and whether the program is law and pays.
    #[must_use]
    pub fn ground(offer: Option<&Self>, places: Vec<FactionPlace>) -> FactionGround {
        FactionGround {
            places,
            program_pays: offer.is_some_and(|offer| offer.pays),
        }
    }

    /// Whether it is worth more to one of the `workers` for a wage of `principal` than a member's dues would cost them.
    fn worth_joining_for(&self, principal: FinalDemandPrincipalId, workers: u64) -> bool {
        let wages = self.wages.get(&principal).copied().unwrap_or(0);
        self.each
            .saturating_mul(10_000)
            .saturating_mul(u128::from(workers.max(1)))
            > wages.saturating_mul(u128::from(self.dues_bps))
    }
}

/// Closed refusals of the class orientation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClassOrientationError {
    /// A field the orientation writes is undeclared.
    FieldDeclaration(&'static str),
    /// A household node did not resolve.
    Node(MaterialStaffingError),
    /// A class's body did not resolve.
    Body(ClassReadingError),
    Graph(GraphError),
    /// A `CLASS` hyperedge has a member that is not a household.
    Shape,
    /// A class member no household binding owns.
    UnknownHousehold(NodeId),
    /// A sum or product leaves its exact range, or a money amount is negative.
    Arithmetic,
    Effect {
        code: Option<EvalCode>,
        message: String,
    },
    Audit(ContractError),
}

impl std::fmt::Display for ClassOrientationError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "class orientation refused: {self:?}")
    }
}

impl std::error::Error for ClassOrientationError {}

impl From<EvalError> for ClassOrientationError {
    fn from(error: EvalError) -> Self {
        Self::Effect {
            code: error.code,
            message: error.message,
        }
    }
}

/// What one household shows this period, in micro-units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Standing {
    /// What it bought beyond its needs: comforts and luxuries.
    pub margin: u128,
    /// What the order pays it beyond its own labour.
    pub rent_share: u128,
    /// What the State pays it.
    pub social_wage: u128,
    /// What owning its homes pays it (`HomeStanding::pays`).
    pub home_share: u128,
    /// The largest share of any one need or service that went unmet: unmet over required.
    pub without: Part,
    /// What a won raise the order pays it brought it this period, beyond what its rent share
    /// already counts.
    pub won_order: u128,
    /// What a won raise counted with the movement brought it this period.
    pub won_movement: u128,
    /// What the food it took from common land (ADR441) would have cost it at the least price a seller it faced posts.
    pub grown: u128,
    /// The largest share of any need that a program can meet which would have gone unmet without the movement's programs,
    /// and the largest that did with them. A home, power, food, goods and care are such needs. Public offices aren't, so
    /// what proves the movement never reads them.
    pub short_without_us: Part,
    pub short_with_us: Part,
    /// What the care it was given would have cost it.
    pub cared: u128,
}

impl Default for Standing {
    fn default() -> Self {
        Self {
            margin: 0,
            rent_share: 0,
            social_wage: 0,
            home_share: 0,
            without: Part::NONE,
            won_order: 0,
            won_movement: 0,
            grown: 0,
            short_without_us: Part::NONE,
            short_with_us: Part::NONE,
            cared: 0,
        }
    }
}

impl Standing {
    /// What the movement gave the group before repression, including food from common land (ADR441 C5).
    fn provision(
        &self,
        movement: Option<&Movement>,
        principal: FinalDemandPrincipalId,
    ) -> Result<u128, ClassOrientationError> {
        movement
            .and_then(|movement| movement.provision.get(&principal).copied())
            .unwrap_or_default()
            .checked_add(self.won_movement)
            .and_then(|paid| paid.checked_add(self.grown))
            .and_then(|paid| paid.checked_add(self.cared))
            .ok_or(ClassOrientationError::Arithmetic)
    }

    /// Of `people`, those whom the movement's programs gave all they were short of: the fewest who would have gone
    /// without, less the fewest who still did.
    fn kept(&self, people: u64) -> u64 {
        self.short_without_us
            .of(people)
            .saturating_sub(self.short_with_us.of(people))
    }

    /// What going along pays the whole group.
    fn going_along_pays(&self) -> Result<u128, ClassOrientationError> {
        self.rent_share
            .checked_add(self.social_wage)
            .and_then(|sum| sum.checked_add(self.home_share))
            .and_then(|sum| sum.checked_add(self.won_order))
            .ok_or(ClassOrientationError::Arithmetic)
    }
}

/// What one household weighed this period, in micro-units: the figures its class body sums for
/// the class screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Weighed {
    /// What the order pays it beyond its own labour.
    pub rent_share: u128,
    /// What the State paid it.
    pub social_wage: u128,
    /// The raise a won strike brought it that the order pays, whole.
    pub won_raise: u128,
    /// The part of that raise its rent share already counts: the share that commands hours
    /// beyond those it gave, paid out of imperial rent.
    pub won_in_rent: u128,
    /// What it bought beyond its needs.
    pub comforts: u128,
    /// What the movement gave it: what its fund paid its members, a raise counted with the movement, and the food
    /// its members grew on common land.
    pub strike_pay: u128,
    /// What owning its homes pays it.
    pub home_share: u128,
}

impl Weighed {
    fn add(&mut self, other: &Self) -> Result<(), ClassOrientationError> {
        for (total, value) in [
            (&mut self.rent_share, other.rent_share),
            (&mut self.social_wage, other.social_wage),
            (&mut self.won_raise, other.won_raise),
            (&mut self.won_in_rent, other.won_in_rent),
            (&mut self.comforts, other.comforts),
            (&mut self.strike_pay, other.strike_pay),
            (&mut self.home_share, other.home_share),
        ] {
            *total = total
                .checked_add(value)
                .ok_or(ClassOrientationError::Arithmetic)?;
        }
        Ok(())
    }

    const fn money(&self) -> [u128; 7] {
        [
            self.rent_share,
            self.social_wage,
            self.won_raise,
            self.won_in_rent,
            self.comforts,
            self.strike_pay,
            self.home_share,
        ]
    }
}

/// The code `class-body/movement` stores: 0 with no organization, 1 while its provision is not
/// proven, 2 once it is.
#[must_use]
pub fn movement_code(movement: Option<&Movement>) -> u8 {
    match movement {
        None => 0,
        Some(movement) if !movement.has_proven_itself() => 1,
        Some(_) => 2,
    }
}

/// The part of a group's people looking for work who have something to lose. It is the part the transfer reaches of
/// those at work for a wage, since that is the work they left and look for. Where nobody of the group is paid it is
/// the part whose homes are paid off, property that stands in for the wage (ADR435; the Director, 2026-12-24, "Take
/// all four").
fn held_out_of_work(stake: &HouseholdStake, home: &HomeStanding) -> Part {
    let crews = stake.at_work.values();
    let (over, at_work) = crews.fold((0_u128, 0_u128), |(over, all), crew| {
        (over + u128::from(crew.over), all + u128::from(crew.waged()))
    });
    if at_work > 0 {
        return Part {
            part: over,
            whole: at_work,
        };
    }
    Part {
        part: u128::from(home.paid_off),
        whole: u128::from(home.households.max(1)),
    }
}

/// One household group's people of one class.
#[derive(Clone, Copy, Debug)]
struct ClassPeople {
    class: HyperedgeId,
    relation: Relation,
    persons: u64,
    /// Those of them whom going along pays.
    holding: u64,
}

/// One household group's people in the classes this period: where each count is written, and which of its people the
/// transfer reaches.
struct GroupPeople {
    memberships: Vec<ClassPeople>,
    people: u64,
    holding: u64,
}

impl GroupPeople {
    /// Read a group's memberships. Those in the labour aristocracy live off the transfer and those in the proletariat
    /// do not. Those who work for themselves have their business to lose, whatever it paid this period. Of the people
    /// looking for work, `held_out_of_work` says which part does. The lumpen have nothing.
    fn read(
        graph: &impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        household: NodeId,
        hyperedges: &[HyperedgeId],
        stake: &HouseholdStake,
        home: &HomeStanding,
    ) -> Result<Self, ClassOrientationError> {
        let reaches = held_out_of_work(stake, home);
        let mut group = Self {
            memberships: Vec::with_capacity(hyperedges.len()),
            people: 0,
            holding: 0,
        };
        for hyperedge in hyperedges {
            let persons = whole_persons(
                graph
                    .membership_attribute(*hyperedge, household, PERSONS)
                    .map_err(ClassOrientationError::Graph)?,
            )?;
            let relation = class_reading::relation(graph, context, *hyperedge)
                .map_err(ClassOrientationError::Body)?;
            let holding = match relation {
                Relation::LabourAristocracy | Relation::Ownership => persons,
                Relation::LabourReserve => reaches.nearest(persons),
                _ => 0,
            };
            for (total, part) in [(&mut group.people, persons), (&mut group.holding, holding)] {
                *total = total
                    .checked_add(part)
                    .ok_or(ClassOrientationError::Arithmetic)?;
            }
            group.memberships.push(ClassPeople {
                class: *hyperedge,
                relation,
                persons,
                holding,
            });
        }
        Ok(group)
    }

    /// Give each membership its own people's leanings, so that they come to the group's.
    fn share_out(&self, mut leaning: GroupLeaning) -> Vec<(HyperedgeId, Leaning)> {
        self.memberships
            .iter()
            .map(|row| {
                let some = leaning.holding.take(row.holding);
                let none = leaning.nothing_to_lose.take(row.persons - row.holding);
                (row.class, nation_sides::sum([some, none].into_iter()))
            })
            .collect()
    }
}

/// The part of a group's people with something to lose at work, by the transfer or a business of their own, whom the movement's members met at work in the last year: at
/// each workplace, those met over those who work there.
fn met_part(stake: &HouseholdStake, memory: &ClassHoursRegister, workers: &Workers) -> Part {
    let (mut met, mut all) = (0_u128, 0_u128);
    for (site, crew) in &stake.at_work {
        let holding = crew.over.saturating_add(crew.own);
        all += u128::from(holding);
        if let (Some(place), Some(workers)) = (memory.workplaces.get(site), workers.get(site)) {
            let there = Part {
                part: u128::from(place.met_in_a_year()),
                whole: u128::from((*workers).max(1)),
            };
            met += u128::from(there.of(holding.saturating_mul(PERSON)));
        }
    }
    Part {
        part: met,
        whole: (all * u128::from(PERSON)).max(1),
    }
}

/// The part of what the movement gives that survives repression.
fn survives(movement: Option<&Movement>, given: u128) -> Result<u128, ClassOrientationError> {
    let (survived, whole) = movement.map_or((1, 1), Movement::survival);
    given
        .checked_mul(u128::from(survived))
        .and_then(|given| given.checked_div(u128::from(whole)))
        .ok_or(ClassOrientationError::Arithmetic)
}

/// How many of those with something to lose the proven movement gives at least that much after repression.
/// It reaches its members, and also those it feeds from common land (ADR441 C5). A delivery is not a meeting
/// at a workplace and never writes the workplace's memory.
fn provided_for(
    movement: Option<&Movement>,
    principal: FinalDemandPrincipalId,
    standing: &Standing,
    group: &GroupPeople,
) -> Result<u64, ClassOrientationError> {
    let Some(movement) = movement.filter(|movement| movement.has_proven_itself()) else {
        return Ok(0);
    };
    let reached = if standing.grown > 0 {
        group.holding
    } else {
        movement
            .members
            .get(&principal)
            .copied()
            .unwrap_or_default()
    };
    if reached == 0 {
        return Ok(0);
    }
    let left = kept_after_repression(movement, principal, standing)?;
    let covered = left / stake_each(standing, group)?.max(1);
    Ok(u64::try_from(covered).unwrap_or(reached).min(reached))
}

/// What the movement gave the group and repression left of it, in micro-units.
fn kept_after_repression(
    movement: &Movement,
    principal: FinalDemandPrincipalId,
    standing: &Standing,
) -> Result<u128, ClassOrientationError> {
    survives(
        Some(movement),
        standing.provision(Some(movement), principal)?,
    )
}

/// What one of the group's people with something to lose gives up by leaving the order, in micro-units.
fn stake_each(standing: &Standing, group: &GroupPeople) -> Result<u128, ClassOrientationError> {
    standing
        .rent_share
        .checked_add(standing.won_order)
        .and_then(|sum| sum.checked_add(standing.home_share))
        .and_then(|sum| sum.checked_div(u128::from(group.holding.max(1))))
        .zip(
            standing
                .social_wage
                .checked_div(u128::from(group.people.max(1))),
        )
        .and_then(|(own, social)| own.checked_add(social))
        .ok_or(ClassOrientationError::Arithmetic)
}

/// Add one household group's people at each workplace to what the county's faction finds there (ADR481): those at work,
/// those who took the offer and gain more by it than a member's dues, and those of the offered whom the movement met.
/// The police who took the offer keep their own pay for it, so only the settlers of those who took it are open.
fn find_people(
    found: &mut BTreeMap<SiteId, FactionPlace>,
    principal: FinalDemandPrincipalId,
    offer: &OfferMade,
    stake: &HouseholdStake,
    sides: &[GroupLeaning],
    (memory, workers): (&ClassHoursRegister, &Workers),
) {
    let Some(parts) = offer.to.get(&principal) else {
        return;
    };
    let at_work = |of: fn(&NationPart) -> bool| -> u128 {
        let rows = parts.iter().filter(|part| of(part));
        rows.map(|part| u128::from(part.at_work)).sum()
    };
    let offered = Part {
        part: at_work(|part| part.settler),
        whole: at_work(|_| true).max(1),
    };
    let waged = stake.at_work.values().map(|crew| crew.waged()).sum();
    let took = if offer.worth_joining_for(principal, waged) {
        let rows = parts.iter().zip(sides).filter(|(part, _)| part.settler);
        rows.map(|(_, side)| side.holding.fascist).sum()
    } else {
        0
    };
    let holding: u64 = sides.iter().map(|side| side.holding.people()).sum();
    let took = Part {
        part: u128::from(took),
        whole: u128::from(holding.max(1)),
    };
    for (site, crew) in &stake.at_work {
        let all = workers.get(site).copied().unwrap_or(0);
        let met = memory
            .workplaces
            .get(site)
            .map_or(0, WorkplaceMemory::met_in_a_year);
        let met = Part {
            part: u128::from(met),
            whole: u128::from(all.max(1)),
        };
        let place = found.entry(*site).or_insert(FactionPlace {
            site: site.as_bytes(),
            workers: all,
            open: 0,
            met: 0,
        });
        let holding = crew.over.saturating_add(crew.own);
        place.open = place.open.saturating_add(took.of(holding));
        place.met = place.met.saturating_add(met.of(offered.of(holding)));
    }
}

/// How many of the group's people with nothing to lose the proven movement gives more than the settler program pays
/// each of them, `each`: those its provision still reaches once it has kept `provided_for` of those with something to
/// lose.
fn outbid(
    movement: Option<&Movement>,
    principal: FinalDemandPrincipalId,
    standing: &Standing,
    group: &GroupPeople,
    (provided_for, each): (u64, u128),
) -> Result<u64, ClassOrientationError> {
    let Some(movement) = movement.filter(|movement| movement.has_proven_itself()) else {
        return Ok(0);
    };
    let members = movement.members.get(&principal).copied().unwrap_or(0);
    let reached = if standing.grown > 0 {
        group.people - group.holding
    } else {
        members.saturating_sub(provided_for)
    };
    let left = kept_after_repression(movement, principal, standing)?
        .saturating_sub(stake_each(standing, group)?.saturating_mul(u128::from(provided_for)));
    let covered = left / each.saturating_add(1);
    Ok(u64::try_from(covered).unwrap_or(reached).min(reached))
}

/// Lean one household group: as a whole where no nation is counted, and else each nation's people by what they
/// themselves lost, with a memory of their own (ADR487). The second gives a row for each nation, in their order.
fn lean_group(
    group: &GroupPeople,
    standing: &Standing,
    stake: &HouseholdStake,
    whole: &Showing,
    around: (FinalDemandPrincipalId, &OrientationReceipts<'_>),
    memory: &mut ClassHoursRegister,
) -> Result<Vec<GroupLeaning>, ClassOrientationError> {
    let (principal, receipts) = around;
    let nations = receipts
        .offer
        .and_then(|offer| Some((offer, offer.to.get(&principal)?)));
    let Some((offer, parts)) = nations else {
        let memory = memory.groups.entry(principal).or_default();
        return Ok(vec![leaning::lean(whole, memory)]);
    };
    let showings = by_nation(
        group,
        standing,
        stake,
        whole,
        (principal, receipts, offer, parts),
    )?;
    let memories = memory
        .nations
        .entry(principal)
        .or_insert_with(|| vec![GroupMemory::default(); parts.len()]);
    if memories.len() != parts.len() {
        return Err(ClassOrientationError::Shape);
    }
    Ok(leaning::lean_each(showings, memories, whole.without))
}

/// What each nation's people of a group show: the group's own counts dealt by where its people stand, and what the
/// order paid them.
fn by_nation(
    group: &GroupPeople,
    standing: &Standing,
    stake: &HouseholdStake,
    whole: &Showing,
    (principal, receipts, offer, parts): (
        FinalDemandPrincipalId,
        &OrientationReceipts<'_>,
        &OfferMade,
        &[NationPart],
    ),
) -> Result<Vec<Showing>, ClassOrientationError> {
    let bad = |_| ClassOrientationError::Arithmetic;
    let mut counts = vec![[0_u64; 4]; parts.len()];
    for row in &group.memberships {
        let stand = match row.relation {
            Relation::LabourReserve => Stand::Looking,
            Relation::Lumpen => Stand::Outside,
            _ => Stand::AtWork,
        };
        let persons = nation_sides::deal(row.persons, stand, parts).map_err(bad)?;
        let holding = nation_sides::part_of(row.holding, &persons).map_err(bad)?;
        for (all, (persons, holding)) in counts.iter_mut().zip(persons.into_iter().zip(holding)) {
            all[0] += persons;
            all[1] += holding;
            // Whoever works with nothing to lose by it is whom the movement wins at work.
            if stand == Stand::AtWork {
                all[2] += persons - holding;
            } else {
                all[3] += persons - holding;
            }
        }
    }
    let column = |at: usize| counts.iter().map(|row| row[at]).collect::<Vec<u64>>();
    let won = nation_sides::part_of(whole.won, &column(2)).map_err(bad)?;
    let joined_at_home = nation_sides::part_of(whole.joined_at_home, &column(3)).map_err(bad)?;
    let provided_for = nation_sides::part_of(whole.provided_for, &column(1)).map_err(bad)?;
    let kept = nation_sides::part_of(whole.kept, &column(0)).map_err(bad)?;
    // The transfers of public budgets stand in the social wage beside what the programs paid.
    let transfers = u128::from(stake.transfers);
    let profit = u128::from(stake.distributions);
    let paid = nation_sides::paid(
        parts,
        &OrderPaid {
            work: standing.rent_share.saturating_sub(profit) + standing.won_order,
            alike: profit + transfers,
            programs: standing.social_wage.saturating_sub(transfers),
            homes: standing.home_share,
        },
    );
    let crews = stake.at_work.values();
    let at_work = crews.map(|crew| crew.people).sum();
    let police = offer.police.and_then(|site| stake.at_work.get(&site));
    let police = police.map_or(0, |crew| crew.people);
    let mut showings = Vec::with_capacity(parts.len());
    for (at, part) in parts.iter().enumerate() {
        let [people, holding, ..] = counts[at];
        let bid = part.settler && part.paid > 0;
        let outbid = if bid {
            let each = part.paid / u128::from(part.own.max(1));
            let kept = (whole.provided_for, each);
            outbid(receipts.movement, principal, standing, group, kept)?
        } else {
            0
        };
        showings.push(Showing {
            people,
            holding,
            paid_each: u64::try_from(paid[at] / u128::from(people.max(1)))
                .map_err(|_| ClassOrientationError::Arithmetic)?,
            won: won[at],
            joined_at_home: joined_at_home[at],
            provided_for: provided_for[at],
            kept: kept[at],
            offered: nation_sides::offered(part, people, police, at_work),
            bid,
            outbid,
            ..*whole
        });
    }
    Ok(showings)
}

/// The people at work at each workplace.
type Workers = BTreeMap<SiteId, u64>;

/// Every household group's stake, by its principal.
type Stakes<'a> = BTreeMap<FinalDemandPrincipalId, &'a HouseholdStake>;

/// Meet the people at each workplace the movement reached or still remembers, and count who works everywhere.
fn meet_at_work(
    stakes: &Stakes<'_>,
    movement: Option<&Movement>,
    memory: &mut ClassHoursRegister,
) -> Workers {
    let mut workers = Workers::new();
    let mut left_out: BTreeMap<SiteId, BTreeMap<FinalDemandPrincipalId, u64>> = BTreeMap::new();
    for (principal, stake) in stakes {
        for (site, crew) in &stake.at_work {
            let all = workers.entry(*site).or_default();
            *all = all.saturating_add(crew.people);
            if crew.left_out() > 0 {
                let there = left_out.entry(*site).or_default();
                there.insert(*principal, crew.left_out());
            }
        }
    }
    let reached = movement.map(|movement| movement.talked_with.keys().copied());
    for site in reached.into_iter().flatten() {
        memory.workplaces.entry(site).or_default();
    }
    let nobody = BTreeMap::new();
    if let Some((site, people)) = movement.and_then(|movement| movement.turned_back) {
        if let Some(place) = memory.workplaces.get_mut(&site) {
            leaning::turn_back(place, people);
        }
    }
    memory.workplaces.retain(|site, place| {
        let meeting = Meeting {
            reached: movement.map_or(0, |movement| movement.reached_at(*site)),
            workers: workers.get(site).copied().unwrap_or(0),
            proven: movement.is_some_and(Movement::has_proven_itself),
        };
        leaning::meet(place, &meeting, left_out.get(site).unwrap_or(&nobody));
        !place.is_empty()
    });
    workers
}

/// The people of the homes of a group that joined where they live. Joining is being met, so they come over for having
/// nothing to lose by the rule that holds at work: once the movement has proven itself (ADR190).
fn joined_at_home(
    movement: Option<&Movement>,
    principal: FinalDemandPrincipalId,
    group: &GroupPeople,
    home: &HomeStanding,
) -> u64 {
    let homes = movement
        .filter(|movement| movement.has_proven_itself())
        .and_then(|movement| movement.at_home.get(&principal))
        .copied()
        .unwrap_or(0);
    Part {
        part: u128::from(homes.min(home.households)),
        whole: u128::from(home.households.max(1)),
    }
    .nearest(group.people)
}

/// The people of each household group who came over at every workplace.
#[must_use]
pub fn won_over(memory: &ClassHoursRegister) -> BTreeMap<FinalDemandPrincipalId, u64> {
    let mut parts: BTreeMap<FinalDemandPrincipalId, u64> = BTreeMap::new();
    for place in memory.workplaces.values() {
        for (group, won) in &place.won {
            let total = parts.entry(*group).or_default();
            *total = total.saturating_add(*won);
        }
    }
    for total in parts.values_mut() {
        *total /= PERSON;
    }
    parts
}

/// The recorded writes and their audit receipts; both empty when the graph has no class layer.
#[derive(Debug, Default)]
pub struct ClassOrientationEffects {
    audit_receipts: Vec<AuditReceipt>,
    leanings: BTreeMap<NodeId, GroupLeaning>,
    sanctuary: Vec<EngagementSanctuary>,
    informants: Vec<EngagementInformant>,
    found: BTreeMap<SiteId, FactionPlace>,
    sides: NationSides,
}

/// How each nation's people of each household group lean, in the nations' order.
pub(crate) type NationSides = BTreeMap<FinalDemandPrincipalId, Vec<Leaning>>;

impl ClassOrientationEffects {
    /// How each nation's people lean, where nations are counted (ADR487).
    pub(crate) fn sides(&self) -> &NationSides {
        &self.sides
    }

    /// The workplaces of the county's people as its faction finds them, in workplace order (ADR481); none where no
    /// nations are counted.
    #[must_use]
    pub fn found(&self) -> Vec<FactionPlace> {
        self.found.values().copied().collect()
    }
    #[must_use]
    pub fn audit_receipts(&self) -> &[AuditReceipt] {
        &self.audit_receipts
    }
    /// Move the audit receipts out for the tick's audit stream.
    #[must_use]
    pub fn into_audit_receipts(self) -> Vec<AuditReceipt> {
        self.audit_receipts
    }
    /// How each household group leans this period, by household node.
    #[must_use]
    pub fn leanings(&self) -> &BTreeMap<NodeId, GroupLeaning> {
        &self.leanings
    }
    /// The household pools with persons who stand with the movement this period, each with the
    /// county it lives in, in household node order: the sanctuary the next period's Contact
    /// fights in that county deal (ADR368). A pool that lives in no county is not listed.
    #[must_use]
    pub fn sanctuary(&self) -> &[EngagementSanctuary] {
        &self.sanctuary
    }
    /// The household pools with persons who would inform for City PD this period, each with the
    /// county it lives in, in household node order: every person who took the fascist offer
    /// and half of those who go along (ADR369 R3). The State deals them in that county's fights,
    /// only while it holds the informant. A pool that lives in no county is not listed.
    #[must_use]
    pub fn informants(&self) -> &[EngagementInformant] {
        &self.informants
    }
}

/// Every class household's demand principal, and its memberships in hyperedge order.
#[allow(
    clippy::type_complexity,
    reason = "two maps read in one pass over the class layer"
)]
fn households(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    composition: &StaffingComposition,
) -> Result<
    (
        BTreeMap<NodeId, FinalDemandPrincipalId>,
        BTreeMap<NodeId, Vec<HyperedgeId>>,
    ),
    ClassOrientationError,
> {
    let mut principals = BTreeMap::new();
    for row in composition.households() {
        let node = material_staffing::resolve_node(graph, context, row.subject(), "HOUSEHOLD")
            .map_err(ClassOrientationError::Node)?;
        principals.insert(node, row.principal());
    }
    let mut memberships: BTreeMap<NodeId, Vec<HyperedgeId>> = BTreeMap::new();
    for hyperedge in graph.hyperedges(CLASS) {
        for member in graph
            .members_of(hyperedge)
            .map_err(ClassOrientationError::Graph)?
        {
            if graph
                .node_type_of(member)
                .map_err(ClassOrientationError::Graph)?
                != "HOUSEHOLD"
            {
                return Err(ClassOrientationError::Shape);
            }
            memberships.entry(member).or_default().push(hyperedge);
        }
    }
    Ok((principals, memberships))
}

/// A pool's persons who would inform for City PD (ADR369 R3): all of its persons who took the
/// fascist offer and [`ENGAGEMENT_LIBERAL_INFORMANT_SHARE`] of those who go along, rounded down.
///
/// [`ENGAGEMENT_LIBERAL_INFORMANT_SHARE`]: babylon_practice_contract::ENGAGEMENT_LIBERAL_INFORMANT_SHARE
pub(crate) fn informing(fascist: u64, liberal: u64) -> Result<u64, ClassOrientationError> {
    let (numerator, denominator) = babylon_practice_contract::ENGAGEMENT_LIBERAL_INFORMANT_SHARE;
    let liberal = liberal
        .checked_mul(numerator)
        .and_then(|share| share.checked_div(denominator))
        .ok_or(ClassOrientationError::Arithmetic)?;
    fascist
        .checked_add(liberal)
        .ok_or(ClassOrientationError::Arithmetic)
}

/// One household pool's persons as the Contact decks read them: all of them, and those of each leaning.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct PoolCount {
    pub(crate) all: u64,
    pub(crate) revolutionary: u64,
    pub(crate) fascist: u64,
    pub(crate) liberal: u64,
}

impl PoolCount {
    pub(crate) const fn of(leaning: &GroupLeaning) -> Self {
        let (some, none) = (leaning.holding, leaning.nothing_to_lose);
        Self {
            all: some.people().saturating_add(none.people()),
            revolutionary: some.revolutionary.saturating_add(none.revolutionary),
            fascist: some.fascist.saturating_add(none.fascist),
            liberal: some.liberal.saturating_add(none.liberal),
        }
    }

    /// The Contact cards of `principal`'s pool, dealt in the fights of the county it lives in, as
    /// `counties` records it: its sanctuary where some of it stands with the movement (ADR368),
    /// and its informants where some of it would inform (ADR369). A pool that lives in no county
    /// is at no fight's table, so it deals no card.
    fn deal(
        self,
        principal: FinalDemandPrincipalId,
        counties: &BTreeMap<FinalDemandPrincipalId, [u8; 5]>,
        sanctuary: &mut Vec<EngagementSanctuary>,
        informants: &mut Vec<EngagementInformant>,
    ) -> Result<(), ClassOrientationError> {
        let Some(county) = counties.get(&principal).copied() else {
            return Ok(());
        };
        let household = principal.as_bytes();
        if self.revolutionary > 0 {
            sanctuary.push(EngagementSanctuary {
                household,
                persons: self.revolutionary,
                of: self.all,
                county,
            });
        }
        let informers = informing(self.fascist, self.liberal)?;
        if informers > 0 {
            informants.push(EngagementInformant {
                household,
                persons: informers,
                of: self.all,
                county,
            });
        }
        Ok(())
    }
}

/// Queue one household group's leanings, persons without and rent share on each of its memberships. Returns the classes
/// it has persons in.
fn membership_writes(
    household: NodeId,
    leanings: &[(HyperedgeId, Leaning)],
    without: Part,
    rent: Currency,
    pending: &mut Vec<PendingWrite>,
) -> Result<Vec<HyperedgeId>, ClassOrientationError> {
    let mut peopled = Vec::new();
    for (hyperedge, leaning) in leanings {
        let persons = leaning.people();
        if persons > 0 {
            peopled.push(*hyperedge);
        }
        let mut write = |field: &str, operand| {
            pending.push(PendingWrite {
                target: WriteTarget::Membership {
                    hyperedge: *hyperedge,
                    member: household,
                },
                field: field.to_owned(),
                op: UpdateOp::Set,
                operand,
            });
        };
        for (field, count) in LEANINGS.into_iter().zip(leaning.counts()) {
            write(field, WriteOperand::Real(exact_real(count)?));
        }
        let went_without = exact_real(without.of(persons))?;
        write(WITHOUT, WriteOperand::Real(went_without));
        write(RENT_SHARE, WriteOperand::Currency(rent));
    }
    Ok(peopled)
}

/// Queue a class body's sums of what its households weighed and the movement as the period
/// opened, each after the value the period before left there, where it left one.
fn body_writes(
    graph: &impl GraphSubstrate,
    body: NodeId,
    weighed: &Weighed,
    movement: Option<&Movement>,
    pending: &mut Vec<PendingWrite>,
) -> Result<(), ClassOrientationError> {
    let mut write = |field: &str, operand| {
        pending.push(PendingWrite {
            target: WriteTarget::Node(body),
            field: field.to_owned(),
            op: UpdateOp::Set,
            operand,
        });
    };
    for ((field, before), amount) in BODY_MONEY.into_iter().zip(weighed.money()) {
        if let (Some(before), Ok(last)) = (before, graph.node_attribute_currency(body, field)) {
            write(before, WriteOperand::Currency(last));
        }
        let amount = i128::try_from(amount).map_err(|_| ClassOrientationError::Arithmetic)?;
        write(
            field,
            WriteOperand::Currency(Currency::from_micro_units(amount)),
        );
    }
    let hours = movement.map_or([0, 0], |movement| {
        [movement.organization_hours, movement.repression_hours]
    });
    for ((field, before), hours) in BODY_HOURS.into_iter().zip(hours) {
        if let Ok(last) = graph.node_attribute(body, field) {
            write(before, WriteOperand::Real(last));
        }
        write(field, WriteOperand::Real(exact_real(hours)?));
    }
    write(
        BODY_MOVEMENT,
        WriteOperand::Real(f64::from(movement_code(movement))),
    );
    Ok(())
}

/// How many people of the group at `household` the class rules count with the movement, as the period closed.
///
/// # Errors
/// Refuses a class whose people the graph doesn't hold as whole numbers.
pub fn with_the_movement(
    graph: &impl GraphSubstrate,
    household: NodeId,
) -> Result<u64, ClassOrientationError> {
    let classes = graph
        .hyperedges_of(household, CLASS)
        .map_err(ClassOrientationError::Graph)?;
    classes.into_iter().try_fold(0_u64, |sum, class| {
        let there = graph
            .membership_attribute(class, household, LEANINGS[1])
            .map_err(ClassOrientationError::Graph)?;
        sum.checked_add(whole_persons(there)?)
            .ok_or(ClassOrientationError::Arithmetic)
    })
}

/// A count of hours or people as an exact real: below 2^53.
fn exact_real(value: u64) -> Result<f64, ClassOrientationError> {
    if value >= 1 << 53 {
        return Err(ClassOrientationError::Arithmetic);
    }
    #[allow(
        clippy::cast_precision_loss,
        reason = "checked above to be below 2^53, so the real holds it exactly"
    )]
    let real = value as f64;
    Ok(real)
}

/// Refuses a period whose types do not declare every field the orientation reads or writes.
fn declared(context: StaffingEffectContext<'_>) -> Result<(), ClassOrientationError> {
    let body_fields = BODY_MONEY
        .into_iter()
        .flat_map(|(field, before)| [Some(field), before])
        .chain(
            BODY_HOURS
                .into_iter()
                .flat_map(|(field, before)| [Some(field), Some(before)]),
        )
        .flatten()
        .chain([BODY_MOVEMENT]);
    for field in LEANINGS
        .into_iter()
        .chain([WITHOUT, RENT_SHARE])
        .chain(body_fields)
    {
        if !context.types.fields.contains_key(field) {
            return Err(ClassOrientationError::FieldDeclaration(field));
        }
    }
    Ok(())
}

/// What one household weighs, as its class body sums it: `standing` after its won raise was
/// cut to the part beyond the rent share, `won_raise` the whole raise it won.
fn weighed(
    standing: &Standing,
    won_raise: u128,
    movement: Option<&Movement>,
    principal: FinalDemandPrincipalId,
) -> Result<Weighed, ClassOrientationError> {
    Ok(Weighed {
        rent_share: standing.rent_share,
        social_wage: standing.social_wage,
        won_raise,
        won_in_rent: won_raise
            .checked_sub(standing.won_order)
            .ok_or(ClassOrientationError::Arithmetic)?,
        comforts: standing.margin,
        strike_pay: standing.provision(movement, principal)?,
        home_share: standing.home_share,
    })
}

/// Writes each class body: the sums over the households whose persons stand in the class, each
/// household whole, since a household weighs once for all its persons.
fn write_bodies(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    classes: &BTreeMap<HyperedgeId, Weighed>,
    movement: Option<&Movement>,
    pending: &mut Vec<PendingWrite>,
) -> Result<(), ClassOrientationError> {
    for hyperedge in graph.hyperedges(CLASS) {
        let body = class_reading::class_body(graph, context, hyperedge)
            .map_err(ClassOrientationError::Body)?;
        let weighed = classes.get(&hyperedge).copied().unwrap_or_default();
        body_writes(graph, body, &weighed, movement, pending)?;
    }
    Ok(())
}

/// A household put out of its home, with none it can pay for, goes without (ADR430), and one that owns has that to
/// lose (ADR435).
fn stand_at_home(standing: &mut Standing, home: &HomeStanding) {
    let share = unmet_share(home.without, home.households.max(1));
    standing.without = standing.without.max(share);
    standing.short_without_us = standing.short_without_us.max(share);
    standing.short_with_us = standing.short_with_us.max(share);
    standing.home_share = home.pays();
}

/// Orient every household group of the class hypergraph for one closed period, and age `memory`, what the class layer
/// remembers, by it.
///
/// # Errors
/// Refuses undeclared fields, unresolved nodes, a class member that is not a household, an amount out of its exact
/// range, or a refused effect.
pub fn apply_class_orientation(
    graph: &mut impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    composition: &StaffingComposition,
    receipts: OrientationReceipts<'_>,
    memory: &mut ClassHoursRegister,
) -> Result<ClassOrientationEffects, ClassOrientationError> {
    if graph.hyperedges(CLASS).is_empty() {
        return Ok(ClassOrientationEffects::default());
    }
    declared(context)?;
    let (principals, memberships) = households(graph, context, composition)?;
    let standings = standings(&receipts)?;
    let counties = counties(receipts.residents);
    let stakes: Stakes<'_> = receipts
        .stakes
        .iter()
        .filter_map(|(household, stake)| Some((*principals.get(household)?, stake)))
        .collect();
    let workers = meet_at_work(&stakes, receipts.movement, memory);
    let won = won_over(memory);
    let mut effects = ClassOrientationEffects::default();
    let mut pending = Vec::new();
    let mut classes: BTreeMap<HyperedgeId, Weighed> = BTreeMap::new();
    let no_stake = HouseholdStake::default();
    let no_home = HomeStanding::default();
    for (household, hyperedges) in &memberships {
        let principal = principals
            .get(household)
            .copied()
            .ok_or(ClassOrientationError::UnknownHousehold(*household))?;
        let stake = stakes.get(&principal).copied().unwrap_or(&no_stake);
        let mut standing = standings.get(&principal).copied().unwrap_or_default();
        let home = receipts.homes.get(&principal).unwrap_or(&no_home);
        stand_at_home(&mut standing, home);
        standing.rent_share = rent_share(stake)?;
        let won_raise = standing.won_order;
        standing.won_order = won_beyond_rent(won_raise, stake)?;
        standing.social_wage = standing
            .social_wage
            .checked_add(u128::from(stake.transfers))
            .ok_or(ClassOrientationError::Arithmetic)?;
        let weighed = weighed(&standing, won_raise, receipts.movement, principal)?;
        let group = GroupPeople::read(graph, context, *household, hyperedges, stake, home)?;
        let paid_each = standing.going_along_pays()? / u128::from(group.people.max(1));
        let kept = standing.kept(group.people);
        let showing = Showing {
            people: group.people,
            holding: group.holding,
            paid_each: u64::try_from(paid_each).map_err(|_| ClassOrientationError::Arithmetic)?,
            met: met_part(stake, memory, &workers),
            without: standing.without.of(group.people),
            won: won.get(&principal).copied().unwrap_or(0),
            joined_at_home: joined_at_home(receipts.movement, principal, &group, home),
            provided_for: provided_for(receipts.movement, principal, &standing, &group)?,
            kept,
            kept_each: u64::try_from(
                survives(receipts.movement, standing.cared)? / u128::from(kept.max(1)),
            )
            .map_err(|_| ClassOrientationError::Arithmetic)?,
            proven: receipts.movement.is_some_and(Movement::has_proven_itself),
            // Where no nation is counted, in the rest of the country, the offer is made to everyone who lived off the
            // transfer, and no program bids for the others.
            offered: Part::ALL,
            bid: false,
            outbid: 0,
        };
        let around = (principal, &receipts);
        let sides = lean_group(&group, &standing, stake, &showing, around, memory)?;
        let leaning = GroupLeaning {
            holding: nation_sides::sum(sides.iter().map(|side| side.holding)),
            nothing_to_lose: nation_sides::sum(sides.iter().map(|side| side.nothing_to_lose)),
        };
        if let Some(offer) = receipts.offer {
            let people = (&*memory, &workers);
            find_people(&mut effects.found, principal, offer, stake, &sides, people);
            if offer.to.contains_key(&principal) {
                let all = |side: &GroupLeaning| {
                    nation_sides::sum([side.holding, side.nothing_to_lose].into_iter())
                };
                let rows = sides.iter().map(all).collect();
                effects.sides.insert(principal, rows);
            }
        }
        let rent = Currency::from_micro_units(
            i128::try_from(standing.rent_share).map_err(|_| ClassOrientationError::Arithmetic)?,
        );
        let leanings = group.share_out(leaning);
        for class in membership_writes(*household, &leanings, standing.without, rent, &mut pending)?
        {
            classes.entry(class).or_default().add(&weighed)?;
        }
        PoolCount::of(&leaning).deal(
            principal,
            &counties,
            &mut effects.sanctuary,
            &mut effects.informants,
        )?;
        effects.leanings.insert(*household, leaning);
    }
    write_bodies(graph, context, &classes, receipts.movement, &mut pending)?;
    effects.audit_receipts = write_down(graph, context, &pending)?;
    Ok(effects)
}

/// Write what the step decided through the observed write log; returns its audit receipts.
fn write_down(
    graph: &mut impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    pending: &[PendingWrite],
) -> Result<Vec<AuditReceipt>, ClassOrientationError> {
    let mut log = CollectingWriteLog::new();
    log.records
        .try_reserve_exact(pending.len())
        .map_err(|_| ClassOrientationError::Arithmetic)?;
    {
        let mut executor =
            EffectExecutor::observed(context.types, context.enums, CLASS_ORIENTATION_ID, &mut log);
        for write in pending {
            executor.apply_pending_write(write, graph)?;
        }
    }
    let contract = RuleContract {
        rule_id: CLASS_ORIENTATION_ID.to_owned(),
        role: RuleRole::Mechanic,
        evidence: EvidenceClass::Derived,
    };
    causal_contract::reduce_audit_receipts(&contract, &[], &log.records)
        .map_err(ClassOrientationError::Audit)
}

/// Each final-demand principal that lives in a county, with its five-digit FIPS code.
fn counties(residents: &[FinalDemandPrincipal]) -> BTreeMap<FinalDemandPrincipalId, [u8; 5]> {
    residents
        .iter()
        .filter_map(|resident| match resident.location {
            EconomicLocation::County(county) => Some((resident.id, county.geoid().as_bytes())),
            EconomicLocation::Foreign(_) | EconomicLocation::Dependency(_) => None,
        })
        .collect()
}

/// A membership's persons, a whole number.
fn whole_persons(value: f64) -> Result<u64, ClassOrientationError> {
    if value.fract() != 0.0 || !(0.0..=9.0e15).contains(&value) {
        return Err(ClassOrientationError::Arithmetic);
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "checked above to be a whole number in the exact range of a real"
    )]
    let persons = value as u64;
    Ok(persons)
}

/// What the order pays a household beyond its own labour: what its people who live off the transfer were paid beyond
/// their own hours, and its ownership distributions.
///
/// # Errors
/// `Arithmetic` when the sum leaves its exact range.
pub fn rent_share(stake: &HouseholdStake) -> Result<u128, ClassOrientationError> {
    stake
        .gain
        .checked_add(u128::from(stake.distributions))
        .ok_or(ClassOrientationError::Arithmetic)
}

/// The part of a won raise `won` that the rent share does not already count. Every hour at the workplace gets the
/// raise, and the rent share holds the whole of it for the hours of the people who live off the transfer.
///
/// # Errors
/// `Arithmetic` when a product leaves its exact range.
pub fn won_beyond_rent(won: u128, stake: &HouseholdStake) -> Result<u128, ClassOrientationError> {
    let in_rent = won
        .checked_mul(u128::from(stake.clock_over))
        .ok_or(ClassOrientationError::Arithmetic)?
        .checked_div(u128::from(stake.clock))
        .unwrap_or(0);
    Ok(won - in_rent.min(won))
}

/// The share of a need that went unmet; a need with nothing required counts whole.
fn unmet_share(unmet: u64, required: u64) -> Part {
    Part {
        part: u128::from(unmet),
        whole: u128::from(required.max(unmet).max(1)),
    }
}

fn micros(amount: Currency) -> Result<u128, ClassOrientationError> {
    u128::try_from(amount.micro_units()).map_err(|_| ClassOrientationError::Arithmetic)
}

/// The least price a seller posts each household, by good and unit.
pub(crate) type PostedPrices = BTreeMap<(FinalDemandPrincipalId, GoodId, UnitId), u128>;

/// The least price a seller each household faced posts for each good and unit. A short market's price
/// is what its buyers could pay, not what the good costs to bring them.
pub(crate) fn posted_prices(
    markets: &[MarketClearingReceipt],
    demand: &[HouseholdDemandReceipt],
) -> Result<PostedPrices, ClassOrientationError> {
    let posted: BTreeMap<_, _> = markets
        .iter()
        .filter(|row| row.moment == MarketMoment::HouseholdGoods)
        .map(|row| ((row.site_id, row.good_id, row.unit_id), row.quote_price))
        .collect();
    let mut prices = PostedPrices::new();
    for row in demand {
        let price = micros(
            posted
                .get(&(row.retailer_site_id, row.good_id, row.unit_id))
                .copied()
                .unwrap_or(row.unit_price),
        )?;
        prices
            .entry((row.principal_id, row.good_id, row.unit_id))
            .and_modify(|least| *least = (*least).min(price))
            .or_insert(price);
    }
    Ok(prices)
}

/// Weigh what the members' programs gave each household: food that common land grew at a shop's price, care at a
/// provider's.
fn weigh_programs(
    receipts: &OrientationReceipts<'_>,
    standings: &mut BTreeMap<FinalDemandPrincipalId, Standing>,
) -> Result<(), ClassOrientationError> {
    let served: BTreeSet<_> = receipts
        .services
        .iter()
        .map(|row| (row.good_id, row.unit_id))
        .collect();
    let (care, food): (Vec<&CommonHarvestReceipt>, Vec<_>) = receipts
        .harvests
        .iter()
        .partition(|row| served.contains(&(row.good_id, row.unit_id)));
    for row in care {
        let price = receipts
            .markets
            .iter()
            .filter(|market| {
                market.moment == MarketMoment::LocalService
                    && (market.good_id, market.unit_id) == (row.good_id, row.unit_id)
            })
            .map(|market| market.quote_price)
            .min();
        let Some(price) = price else {
            continue;
        };
        let standing = standings.entry(row.household).or_default();
        standing.cared = micros(price)?
            .checked_mul(u128::from(row.quantity))
            .and_then(|worth| worth.checked_add(standing.cared))
            .ok_or(ClassOrientationError::Arithmetic)?;
    }
    if !food.is_empty() {
        let prices = posted_prices(receipts.markets, receipts.demand)?;
        for row in food {
            let Some(price) = prices.get(&(row.household, row.good_id, row.unit_id)) else {
                continue;
            };
            let standing = standings.entry(row.household).or_default();
            standing.grown = price
                .checked_mul(u128::from(row.quantity))
                .and_then(|worth| worth.checked_add(standing.grown))
                .ok_or(ClassOrientationError::Arithmetic)?;
        }
    }
    Ok(())
}

/// What each household with a receipt shows this period, but its rent share and transfers, which
/// the class reading's stakes carry.
fn standings(
    receipts: &OrientationReceipts<'_>,
) -> Result<BTreeMap<FinalDemandPrincipalId, Standing>, ClassOrientationError> {
    let mut standings: BTreeMap<FinalDemandPrincipalId, Standing> = BTreeMap::new();
    let mut entry = |principal| {
        standings.entry(principal).or_default();
    };
    for row in receipts.consumption {
        entry(row.principal_id);
    }
    for row in receipts.services {
        entry(row.principal_id);
    }
    for row in receipts.tiers {
        entry(row.principal_id);
    }
    for row in receipts.programs {
        entry(row.recipient);
    }
    let given: BTreeMap<_, _> = receipts
        .harvests
        .iter()
        .map(|row| ((row.household, row.good_id, row.unit_id), row.quantity))
        .collect();
    let given = |need| given.get(&need).copied().unwrap_or(0);
    // What was grown is in what they used. Care that members gave comes after what the paid providers left unmet.
    let goods = receipts.consumption.iter().map(|row| {
        let need = (row.principal_id, row.good_id, row.unit_id);
        let bought = row.consumed_quantity.saturating_sub(given(need));
        let without_us = row.required_quantity.saturating_sub(bought);
        (need, row.required_quantity, without_us, row.unmet_quantity)
    });
    let services = receipts.services.iter().map(|row| {
        let need = (row.principal_id, row.good_id, row.unit_id);
        let with_us = row.unmet_quantity.saturating_sub(given(need));
        (need, row.required_quantity, row.unmet_quantity, with_us)
    });
    for ((principal, good, unit), required, without_us, with_us) in goods.chain(services) {
        let standing = standings
            .get_mut(&principal)
            .ok_or(ClassOrientationError::Arithmetic)?;
        let [without_us, with_us] = [without_us, with_us].map(|unmet| unmet_share(unmet, required));
        standing.without = standing.without.max(with_us);
        if !receipts.public_offices.contains(&(good, unit)) {
            standing.short_without_us = standing.short_without_us.max(without_us);
            standing.short_with_us = standing.short_with_us.max(with_us);
        }
    }
    weigh_programs(receipts, &mut standings)?;
    for row in receipts.tiers {
        let standing = standings
            .get_mut(&row.principal_id)
            .ok_or(ClassOrientationError::Arithmetic)?;
        standing.margin = standing
            .margin
            .checked_add(micros(row.bought_value)?)
            .ok_or(ClassOrientationError::Arithmetic)?;
    }
    for row in receipts.programs {
        let standing = standings
            .get_mut(&row.recipient)
            .ok_or(ClassOrientationError::Arithmetic)?;
        standing.social_wage = standing
            .social_wage
            .checked_add(micros(row.paid)?)
            .ok_or(ClassOrientationError::Arithmetic)?;
    }
    won_raises(receipts, &mut standings)?;
    Ok(standings)
}

/// Credit each household the raises won at the workplaces it was paid at this period: the rise on
/// every waged hour paid there while a concession covers the period, whoever it is (PF11), on the
/// concession's side, and taken out of what it bought beyond its needs.
fn won_raises(
    receipts: &OrientationReceipts<'_>,
    standings: &mut BTreeMap<FinalDemandPrincipalId, Standing>,
) -> Result<(), ClassOrientationError> {
    let Some(movement) = receipts.movement else {
        return Ok(());
    };
    for row in receipts.labor_use {
        if !matches!(row.compensation, LaborCompensation::Wage(_)) {
            continue;
        }
        for concession in &movement.concessions {
            if (concession.site_id, concession.unit_id) != (row.site_id, row.unit_id)
                || !concession.covers(row.period)
            {
                continue;
            }
            let paid = concession
                .rise_micros_per_hour
                .checked_mul(u128::from(row.attended_hours))
                .ok_or(ClassOrientationError::Arithmetic)?;
            let standing = standings.entry(row.payee).or_default();
            let side = match concession.credit {
                Credit::Order => &mut standing.won_order,
                Credit::Movement => &mut standing.won_movement,
            };
            *side = side
                .checked_add(paid)
                .ok_or(ClassOrientationError::Arithmetic)?;
            standing.margin = standing.margin.saturating_sub(paid);
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "class_orientation_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "class_orientation_won_tests.rs"]
mod won_tests;

#[cfg(test)]
#[path = "class_orientation_nation_tests.rs"]
mod nation_tests;
