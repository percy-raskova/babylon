//! The county review's section of the material register and the labor facts it is fed.
//!
//! The section holds the county administration's captured configuration and the roster the
//! session rolls forward. It is the City PD's section in shape: one optional frame, canonical
//! bytes, and a check against the world it sits in at every rebuild. The labor facts are read from
//! the receipts of the close that prepared the successor, before any later operation runs.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Formatter, Result as FmtResult};

use babylon_kernel::content_digest;
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, CircuitAccounting, FinalDemandPrincipalId,
    HouseholdContributionUse, HouseholdKind, HouseholdTimeAccounting, LaborCompensation,
    MaterialCatalog, MaterialCircuitState, MaterialCircuitTransition, MonetaryCircuit,
    PublicAccountId, PublicAllocation, PublicSpendingRule, PublicTransferTreatment, SiteId,
    StaffingMemberId, TaxBasis, UnitId,
};
use babylon_practice_contract::{
    CountyReviewConfig, CountyReviewError, CountyReviewGroup, CountyReviewState, CrewMove,
    CrewPeriodFacts, GroupKind, HourCharge, PayMode, PerceivedThreat, SupportLine,
};

use super::register;
use super::MaterialWorldError;

/// The priority of household support lines: after grants and appropriations, which are at 0.
const SUPPORT_PRIORITY: u32 = 1;
/// The domain of the county's frame in a version 9 register.
pub(super) const COUNTY_FRAME_DOMAIN: &[u8] = b"babylon.material-world-register.county-review.v1\0";

/// Why the county's section, or a period's facts for it, was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountyReviewRegisterError {
    /// The kernel refused the configuration, the roster, the facts or the session.
    Kernel(CountyReviewError),
    /// The world is not a monetary circuit with household cohorts and modeled household time.
    Economy,
    /// The county's public account or its budget is not in the world.
    PublicAccount,
    /// A configured group is not a household cohort of the world, or the households differ.
    Cohort,
    /// A configured crew is not an employment row of its group.
    Employment,
    /// The public account's household support lines are not the lines the section announces.
    Lines,
    /// The roster, the facts or the session stand for another period than the register.
    Period,
    /// A receipt of the close does not belong to the configured crew or group it names.
    Receipt,
    /// The organizer's journal does not hold exactly one coherent review contact.
    Contact,
    /// The section's frame is malformed.
    Framing,
    /// The county's government cannot be held: a government in a game without the Commission's
    /// terms, terms of another county, a count that missed its seating or waits beside another, or
    /// a count the rules of the count refuse (ADR364).
    Government,
    /// A crew at a workplace the county funds is not paid a wage by the hour, so the count cannot
    /// read each household's pay from the county (ADR364).
    CountyPay,
    /// A county pay floor in force lifts a workplace in a world whose pay fight is not weighed, so
    /// no order can carry the floor's rate to the next opening (ADR364, design D.2).
    PayFloorWithoutOrders,
    /// An exact sum left its range.
    Arithmetic,
}

impl std::fmt::Display for CountyReviewRegisterError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        write!(formatter, "county review register refused: {self:?}")
    }
}
impl std::error::Error for CountyReviewRegisterError {}

impl From<CountyReviewError> for CountyReviewRegisterError {
    fn from(error: CountyReviewError) -> Self {
        Self::Kernel(error)
    }
}

impl From<CountyReviewError> for MaterialWorldError {
    fn from(error: CountyReviewError) -> Self {
        Self::CountyReview(CountyReviewRegisterError::Kernel(error))
    }
}

impl From<CountyReviewRegisterError> for MaterialWorldError {
    fn from(error: CountyReviewRegisterError) -> Self {
        Self::CountyReview(error)
    }
}

/// The captured county administration and the roster of its households, bound into the register.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CountyReviewRegister {
    config: CountyReviewConfig,
    state: CountyReviewState,
}

impl CountyReviewRegister {
    /// Bind a configuration to the state that follows it.
    ///
    /// # Errors
    ///
    /// The kernel's refusal of a state that does not follow its configuration.
    pub fn try_new(
        config: CountyReviewConfig,
        state: CountyReviewState,
    ) -> Result<Self, MaterialWorldError> {
        babylon_practice_contract::validate_county_review_state(&config, &state)?;
        Ok(Self { config, state })
    }

    /// The captured configuration.
    #[must_use]
    pub const fn config(&self) -> &CountyReviewConfig {
        &self.config
    }

    /// The roster, the facts of the last close and the last session.
    #[must_use]
    pub const fn state(&self) -> &CountyReviewState {
        &self.state
    }
}

/// One budget group's wage tax, income and households in the period just closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CountyGroupLabor {
    /// Index of the group in the configuration.
    pub group: u32,
    /// Wages taxed.
    pub taxed_wages_micros: i128,
    /// Wage tax collected.
    pub wage_tax_collected_micros: i128,
    /// Income from ownership.
    pub ownership_income_micros: i128,
    /// Income from county support.
    pub support_income_micros: i128,
    /// Income from mutual aid.
    pub aid_income_micros: i128,
    /// Households after the period.
    pub closing_households: u64,
}

/// The labor and tax facts of one close, for every configured crew and group, in the
/// configuration's order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CountyLaborFacts {
    /// One entry for each configured crew.
    pub crews: Vec<CrewPeriodFacts>,
    /// How the close paid each configured crew, in the configuration's order: the compensation of
    /// its labor-use receipt, at which its wages accrued, or none for a crew with no receipt.
    pub paid: Vec<Option<LaborCompensation>>,
    /// One entry for each configured group.
    pub groups: Vec<CountyGroupLabor>,
    /// The close's moves between configured crews, sorted by the crew left and the host.
    pub moves: Vec<CrewMove>,
    /// The county account's spending cap as the close left it. The session reads it here, not from
    /// the register's state, because the county's own write holds the cap to its lines (`hold_cap_to_lines`).
    pub spending_limit_micros: i128,
}

fn index(value: usize) -> Result<u32, CountyReviewRegisterError> {
    u32::try_from(value).map_err(|_| CountyReviewRegisterError::Arithmetic)
}

fn checked_add(a: u64, b: u64) -> Result<u64, CountyReviewRegisterError> {
    a.checked_add(b)
        .ok_or(CountyReviewRegisterError::Arithmetic)
}

fn checked_add_micros(a: i128, b: i128) -> Result<i128, CountyReviewRegisterError> {
    a.checked_add(b)
        .ok_or(CountyReviewRegisterError::Arithmetic)
}

/// The group a crew belongs to.
fn group_of(
    config: &CountyReviewConfig,
    group: u32,
) -> Result<&CountyReviewGroup, CountyReviewRegisterError> {
    usize::try_from(group)
        .ok()
        .and_then(|g| config.groups.get(g))
        .ok_or(CountyReviewRegisterError::Kernel(
            CountyReviewError::UnknownGroup,
        ))
}

/// The canonical bytes of the county's frame: the domain, then the configuration and the state,
/// each length-prefixed.
pub(super) fn encode(register: &CountyReviewRegister) -> Result<Vec<u8>, MaterialWorldError> {
    let config = babylon_practice_contract::encode_county_review_config(&register.config)?;
    let state = babylon_practice_contract::encode_county_review_state(&register.state)?;
    let length = COUNTY_FRAME_DOMAIN
        .len()
        .checked_add(16)
        .and_then(|n| n.checked_add(config.len()))
        .and_then(|n| n.checked_add(state.len()))
        .ok_or(MaterialWorldError::Arithmetic)?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(length)
        .map_err(|_| MaterialWorldError::Allocation)?;
    bytes.extend_from_slice(COUNTY_FRAME_DOMAIN);
    for part in [&config, &state] {
        bytes.extend_from_slice(
            &u64::try_from(part.len())
                .map_err(|_| MaterialWorldError::Arithmetic)?
                .to_be_bytes(),
        );
        bytes.extend_from_slice(part);
    }
    Ok(bytes)
}

/// Reads the county's frame. The bytes must be exactly the canonical bytes of what they hold.
pub(super) fn decode(frame: &[u8]) -> Result<CountyReviewRegister, MaterialWorldError> {
    let mut rest = frame
        .strip_prefix(COUNTY_FRAME_DOMAIN)
        .ok_or(CountyReviewRegisterError::Framing)?;
    let config = register::take_organizer_section(&mut rest)?;
    let state = register::take_organizer_section(&mut rest)?;
    if !rest.is_empty() {
        return Err(CountyReviewRegisterError::Framing.into());
    }
    let register = CountyReviewRegister::try_new(
        babylon_practice_contract::decode_county_review_config(config)?,
        babylon_practice_contract::decode_county_review_state(state)?,
    )?;
    if encode(&register)? != frame {
        return Err(CountyReviewRegisterError::Framing.into());
    }
    Ok(register)
}

/// The household support allocation for one group's principal, if the account has one.
fn support_row(
    economy: &MonetaryCircuit,
    account: PublicAccountId,
    principal: FinalDemandPrincipalId,
) -> Option<i128> {
    economy
        .financial
        .public_allocations
        .iter()
        .find(|row| {
            row.public_account == account
                && row.treatment == PublicTransferTreatment::HouseholdIncomeSupport
                && row.recipient == AccountId::Household(principal)
        })
        .map(|row| row.amount_per_period.micro_units())
}

/// What the section says a group's household support line is.
enum Announced {
    /// The section has no session for the register's period: it says nothing.
    Unsaid,
    /// The group has no line.
    NoLine,
    /// The group's line, in millionths of a dollar.
    Line(i128),
}

/// The lines the section announces for a group: the session's lines once it has held one for the
/// register's period, otherwise the opening roll at the unit price.
fn announced_line(
    register: &CountyReviewRegister,
    completed_tick: u64,
    group: u32,
) -> Result<Announced, CountyReviewRegisterError> {
    let config = &register.config;
    let configured = group_of(config, group)?;
    if completed_tick < config.first_session_period {
        let units = i128::from(configured.roll_units);
        let amount = units
            .checked_mul(config.unit_price_micros)
            .ok_or(CountyReviewRegisterError::Arithmetic)?;
        return Ok(if amount > 0 {
            Announced::Line(amount)
        } else {
            Announced::NoLine
        });
    }
    let Some(session) = register
        .state
        .last_session
        .as_ref()
        .filter(|session| session.period == completed_tick)
    else {
        return Ok(Announced::Unsaid);
    };
    let line = session
        .lines
        .iter()
        .chain(&session.collective_lines)
        .find(|line| line.group == group);
    Ok(line.map_or(Announced::NoLine, |line| {
        Announced::Line(line.amount_micros)
    }))
}

/// Checks the section against the world it is bound into.
///
/// Every configured group is a household cohort with the roster's households, every crew is an
/// employment row of its group, the public account and its budget exist, the roster, the facts and
/// the session stand for the register's period, and the account's household support lines are the
/// ones the section announces.
pub(super) fn validate_world(
    register: &CountyReviewRegister,
    state: &MaterialCircuitState,
    completed_tick: u64,
) -> Result<(), MaterialWorldError> {
    use CountyReviewRegisterError as E;
    let config = &register.config;
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Err(E::Economy.into());
    };
    let cohorts = &economy.recurring.as_ref().ok_or(E::Economy)?.households;
    if !matches!(economy.household_time, HouseholdTimeAccounting::Modeled(_)) {
        return Err(E::Economy.into());
    }
    let account = PublicAccountId::from_bytes(config.public_account_id);
    economy
        .book
        .cash(AccountId::Public(account))
        .map_err(|_| E::PublicAccount)?;
    if !economy
        .financial
        .public_budgets
        .iter()
        .any(|budget| budget.public_account == account)
    {
        return Err(E::PublicAccount.into());
    }
    let roster = &register.state.roster;
    for (position, group) in config.groups.iter().enumerate() {
        let principal = FinalDemandPrincipalId::from_bytes(group.group_id);
        let cohort = cohorts
            .iter()
            .find(|cohort| cohort.principal_id == principal)
            .ok_or(E::Cohort)?;
        let kind = match group.kind {
            GroupKind::Ordinary => HouseholdKind::Ordinary,
            GroupKind::CollectiveResidence => HouseholdKind::CollectiveResidence,
        };
        let households = roster.groups.get(position).ok_or(E::Cohort)?.households;
        if cohort.kind != kind || cohort.households != households {
            return Err(E::Cohort.into());
        }
    }
    for crew in &config.crews {
        let principal = FinalDemandPrincipalId::from_bytes(group_of(config, crew.group)?.group_id);
        let paid = economy.employment.iter().any(|row| {
            row.member_id == StaffingMemberId::from_bytes(crew.crew_id)
                && row.site_id == SiteId::from_bytes(crew.site_id)
                && row.unit_id == UnitId::from_bytes(crew.unit_id)
                && row.payee == principal
                && matches!(
                    (crew.pay_mode, row.compensation),
                    (PayMode::Wage, LaborCompensation::Wage(_))
                        | (PayMode::WorkingOwner, LaborCompensation::WorkingOwner)
                        | (PayMode::UnpaidFamily, LaborCompensation::UnpaidFamily)
                )
        });
        if !paid {
            return Err(E::Employment.into());
        }
    }
    let content = &register.state;
    if roster.period != completed_tick
        || content
            .last_facts
            .as_ref()
            .is_some_and(|facts| facts.period != completed_tick)
        || content
            .last_session
            .as_ref()
            .is_some_and(|session| session.period > completed_tick)
    {
        return Err(E::Period.into());
    }
    for (position, group) in config.groups.iter().enumerate() {
        let principal = FinalDemandPrincipalId::from_bytes(group.group_id);
        let held = support_row(economy, account, principal);
        let agrees = match announced_line(register, completed_tick, index(position)?)? {
            Announced::Unsaid => true,
            Announced::NoLine => held.is_none(),
            Announced::Line(amount) => held == Some(amount),
        };
        if !agrees {
            return Err(E::Lines.into());
        }
    }
    Ok(())
}

/// The use of one group's hours the session charges: the SHA-256 of the campaign, the period and
/// the group.
pub(super) fn hours_use_id(
    config: &CountyReviewConfig,
    period: u64,
    group_id: [u8; 32],
) -> [u8; 32] {
    let mut identity = b"babylon.county-review-hours.v1\0".to_vec();
    identity.extend_from_slice(&config.campaign_id);
    identity.extend_from_slice(&period.to_be_bytes());
    identity.extend_from_slice(&group_id);
    content_digest::sha256_of(&identity)
}

/// The single row of a receipt family for one member, if there is one.
fn only<'a, T>(
    rows: impl Iterator<Item = &'a T>,
) -> Result<Option<&'a T>, CountyReviewRegisterError> {
    let mut rows = rows;
    let first = rows.next();
    if rows.next().is_some() {
        return Err(CountyReviewRegisterError::Receipt);
    }
    Ok(first)
}

/// The close's moves between the county's crews, summed by the crew left and the host. A move between
/// two members that are not the county's is another county's.
///
/// # Errors
///
/// `Receipt` for a move with one end in the county and the other outside it.
fn crew_moves(
    config: &CountyReviewConfig,
    transition: &MaterialCircuitTransition,
) -> Result<Vec<CrewMove>, CountyReviewRegisterError> {
    use CountyReviewRegisterError as E;
    let mut sums: BTreeMap<(u32, u32), u64> = BTreeMap::new();
    if transition
        .adjustments
        .iter()
        .all(|row| !matches!(row, AdjustmentReceipt::PlaceMove(_)))
    {
        return Ok(Vec::new());
    }
    let mut crews = BTreeMap::new();
    for (position, crew) in config.crews.iter().enumerate() {
        crews.insert(crew.crew_id, index(position)?);
    }
    for row in &transition.adjustments {
        let AdjustmentReceipt::PlaceMove(moved) = row else {
            continue;
        };
        let from = crews.get(&moved.from_member.as_bytes()).copied();
        let host = crews.get(&moved.host_member.as_bytes()).copied();
        match (from, host) {
            (None, None) => {}
            (Some(from), Some(host)) => {
                let sum = sums.entry((from, host)).or_default();
                *sum = checked_add(*sum, moved.persons)?;
            }
            _ => return Err(E::Receipt),
        }
    }
    Ok(sums
        .into_iter()
        .map(|((from, host), persons)| CrewMove {
            from,
            host,
            persons,
        })
        .collect())
}

/// A crew's closing counts after the close's moves: less those who left its people looking for work,
/// plus those it took on.
fn after_moves(
    mut facts: CrewPeriodFacts,
    moves: &[CrewMove],
) -> Result<CrewPeriodFacts, CountyReviewRegisterError> {
    for moved in moves {
        if moved.from == facts.crew {
            facts.closing_seeking = facts
                .closing_seeking
                .checked_sub(moved.persons)
                .ok_or(CountyReviewRegisterError::Receipt)?;
        }
        if moved.host == facts.crew {
            facts.closing_at_work = checked_add(facts.closing_at_work, moved.persons)?;
        }
    }
    Ok(facts)
}

/// One crew's facts, before the close's moves. The engine removes people before it hires or lays off, so a staffing
/// receipt's opening counts are the counts after the removal: the kernel's opening counts are
/// those plus the people removed. A crew with no staffing receipt in the period keeps the roster's
/// counts; its wages are still read from its labor-use receipt (zero when it has none).
fn crew_facts(
    register: &CountyReviewRegister,
    transition: &MaterialCircuitTransition,
    position: usize,
) -> Result<CrewPeriodFacts, CountyReviewRegisterError> {
    use CountyReviewRegisterError as E;
    let config = &register.config;
    let crew = config.crews.get(position).ok_or(E::Receipt)?;
    let id = StaffingMemberId::from_bytes(crew.crew_id);
    let at = index(position)?;
    let principal = FinalDemandPrincipalId::from_bytes(group_of(config, crew.group)?.group_id);
    let (site, unit) = (
        SiteId::from_bytes(crew.site_id),
        UnitId::from_bytes(crew.unit_id),
    );
    let staffing = only(
        transition
            .staffing_members
            .iter()
            .filter(|row| row.member.member_id() == id),
    )?;
    let attrition = only(
        transition
            .resident_workforce_attrition
            .iter()
            .filter(|row| row.member_id == id),
    )?;
    let labor = only(
        transition
            .member_labor_use
            .iter()
            .filter(|row| row.member_id == id),
    )?;
    let wages = match labor {
        Some(row) if row.site_id != site || row.unit_id != unit || row.payee != principal => {
            return Err(E::Receipt)
        }
        Some(row) => row.accrued_wages.micro_units(),
        None => 0,
    };
    match (staffing, attrition) {
        (Some(row), removed) => {
            if row.member.household_id() != principal || row.site_id != site || row.unit_id != unit
            {
                return Err(E::Receipt);
            }
            let (left_at_work, left_seeking, came_home) = removed.map_or((0, 0, 0), |r| {
                (r.employed_removed, r.reserve_removed, r.reserve_returned)
            });
            Ok(CrewPeriodFacts {
                crew: at,
                accrued_wages_micros: wages,
                opening_at_work: checked_add(row.opening_employed, left_at_work)?,
                opening_seeking: checked_add(row.opening_reserve, left_seeking)?
                    .checked_sub(came_home)
                    .ok_or(E::Receipt)?,
                left_at_work,
                left_seeking,
                came_home,
                hires: row.hires,
                separations: row.separations,
                closing_at_work: row.closing_employed,
                closing_seeking: row.closing_reserve,
            })
        }
        (None, None) => {
            let at_work = register.state.roster.engine_at_work(at);
            let seeking = register.state.roster.engine_seeking(at);
            Ok(CrewPeriodFacts {
                crew: at,
                accrued_wages_micros: wages,
                opening_at_work: at_work,
                opening_seeking: seeking,
                left_at_work: 0,
                left_seeking: 0,
                came_home: 0,
                hires: 0,
                separations: 0,
                closing_at_work: at_work,
                closing_seeking: seeking,
            })
        }
        (None, Some(_)) => Err(E::Receipt),
    }
}

/// One group's wage tax, income and households. A group with no receipt of a kind has zero for
/// that figure.
fn group_facts(
    config: &CountyReviewConfig,
    transition: &MaterialCircuitTransition,
    cohorts: &BTreeMap<FinalDemandPrincipalId, u64>,
    position: usize,
) -> Result<CountyGroupLabor, CountyReviewRegisterError> {
    let group = config
        .groups
        .get(position)
        .ok_or(CountyReviewRegisterError::Receipt)?;
    let principal = FinalDemandPrincipalId::from_bytes(group.group_id);
    let account = PublicAccountId::from_bytes(config.public_account_id);
    let (mut taxed, mut collected) = (0_i128, 0_i128);
    for tax in transition.taxes.iter().filter(|tax| {
        tax.payer == AccountId::Household(principal)
            && tax.basis == TaxBasis::WageIncome
            && tax.public_recipient == account
    }) {
        taxed = checked_add_micros(taxed, tax.taxable_amount.micro_units())?;
        collected = checked_add_micros(collected, tax.collected.micro_units())?;
    }
    let mut support_paid = 0_i128;
    for budget in transition.public_budgets.iter().filter(|budget| {
        budget.public_account == account && budget.recipient == AccountId::Household(principal)
    }) {
        support_paid = checked_add_micros(support_paid, budget.paid.micro_units())?;
    }
    let income = only(
        transition
            .income
            .iter()
            .filter(|row| row.account == AccountId::Household(principal)),
    )?;
    let closing_households = match only(
        transition
            .household_lifecycle
            .iter()
            .filter(|row| row.principal_id == principal),
    )? {
        Some(row) => row.closing_households,
        None => *cohorts
            .get(&principal)
            .ok_or(CountyReviewRegisterError::Cohort)?,
    };
    Ok(CountyGroupLabor {
        group: index(position)?,
        taxed_wages_micros: taxed,
        wage_tax_collected_micros: collected,
        ownership_income_micros: income
            .map_or(0, |row| row.statement.distribution_income.micro_units()),
        support_income_micros: support_paid,
        aid_income_micros: income.map_or(0, |row| row.statement.gift_income.micro_units()),
        closing_households,
    })
}

/// Reads the labor and tax facts of the close from its receipts, for every configured crew and
/// group in the configuration's order.
pub(super) fn labor_facts(
    register: &CountyReviewRegister,
    transition: &MaterialCircuitTransition,
) -> Result<CountyLaborFacts, MaterialWorldError> {
    let cohorts: BTreeMap<_, _> = match &transition.state.accounting {
        CircuitAccounting::Monetary(economy) => economy
            .recurring
            .as_ref()
            .ok_or(CountyReviewRegisterError::Economy)?
            .households
            .iter()
            .map(|cohort| (cohort.principal_id, cohort.households))
            .collect(),
        CircuitAccounting::PhysicalControl => return Err(CountyReviewRegisterError::Economy.into()),
    };
    let moves = crew_moves(&register.config, transition)?;
    let spending_limit_micros = closed_cap(&register.config, &transition.state)?;
    let crews = (0..register.config.crews.len())
        .map(|position| {
            let facts = crew_facts(register, transition, position)?;
            if moves.is_empty() {
                Ok(facts)
            } else {
                after_moves(facts, &moves)
            }
        })
        .collect::<Result<_, CountyReviewRegisterError>>()?;
    let paid = register
        .config
        .crews
        .iter()
        .map(|crew| {
            let id = StaffingMemberId::from_bytes(crew.crew_id);
            only(
                transition
                    .member_labor_use
                    .iter()
                    .filter(|row| row.member_id == id),
            )
            .map(|row| row.map(|row| row.compensation))
        })
        .collect::<Result<_, CountyReviewRegisterError>>()?;
    let groups = (0..register.config.groups.len())
        .map(|position| group_facts(&register.config, transition, &cohorts, position))
        .collect::<Result<_, _>>()?;
    Ok(CountyLaborFacts {
        crews,
        paid,
        groups,
        moves,
        spending_limit_micros,
    })
}

/// The county account's budget cap in `state`.
fn closed_cap(
    config: &CountyReviewConfig,
    state: &MaterialCircuitState,
) -> Result<i128, MaterialWorldError> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Err(CountyReviewRegisterError::Economy.into());
    };
    let account = PublicAccountId::from_bytes(config.public_account_id);
    let budget = economy
        .financial
        .public_budgets
        .iter()
        .find(|budget| budget.public_account == account)
        .ok_or(CountyReviewRegisterError::PublicAccount)?;
    Ok(budget.period_cap.micro_units())
}

/// The county keeps its word where public budgets follow receipts or spend idle cash (PER-380): the funding
/// that opens the next period offers a capped account its whole cap, shared over its rows, so the cap the
/// close wrote would pay the session's lines more than it announced. The county's capped budget is held to
/// the sum of its rows, so each row is offered its own amount. The session still reads the cap the close
/// wrote as its spending limit (`CountyLaborFacts::spending_limit_micros`); spending the county's idle cash
/// is the session's choice. Without either rule nothing changes.
pub(super) fn hold_cap_to_lines(
    config: &CountyReviewConfig,
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
) -> Result<(), MaterialWorldError> {
    let follows = catalog.market_clearing.as_ref().is_some_and(|policy| {
        policy.public_budgets_follow_receipts || policy.public_budgets_spend_idle_cash
    });
    if !follows {
        return Ok(());
    }
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Err(CountyReviewRegisterError::Economy.into());
    };
    let account = PublicAccountId::from_bytes(config.public_account_id);
    let rows = economy
        .financial
        .public_allocations
        .iter()
        .filter(|row| row.public_account == account)
        .try_fold(0_i128, |sum, row| {
            sum.checked_add(row.amount_per_period.micro_units())
        })
        .ok_or(CountyReviewRegisterError::Arithmetic)?;
    let budget = economy
        .financial
        .public_budgets
        .iter_mut()
        .find(|budget| budget.public_account == account)
        .ok_or(CountyReviewRegisterError::PublicAccount)?;
    if budget.rule == PublicSpendingRule::CappedInOrder {
        budget.period_cap = Currency::from_micro_units(rows);
    }
    Ok(())
}

/// The county's choice between its creditors and City PD's force (ADR362 R6), where `account` keeps a debt book:
/// the book compares City PD's documented `threat` and its creditors' pressure with its memory. Without a book
/// nothing changes.
pub(super) fn choose_debt_order(
    account: PublicAccountId,
    threat: PerceivedThreat,
    state: &mut MaterialCircuitState,
) -> Result<(), MaterialWorldError> {
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Err(CountyReviewRegisterError::Economy.into());
    };
    let Some(book) = economy
        .financial
        .debt_books
        .iter_mut()
        .find(|book| book.account == account)
    else {
        return Ok(());
    };
    book.choose([
        threat.open_cases,
        threat.known_members,
        threat.public_acts_last_13,
    ])
    .map_err(|_| CountyReviewRegisterError::Arithmetic.into())
}

/// Replaces the household support rows of the configured groups with the session's lines, at
/// priority 1. A group with no line has no row. No other row changes.
pub(super) fn write_support_lines(
    config: &CountyReviewConfig,
    state: &mut MaterialCircuitState,
    lines: &[SupportLine],
    collective_lines: &[SupportLine],
) -> Result<(), MaterialWorldError> {
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Err(CountyReviewRegisterError::Economy.into());
    };
    let account = PublicAccountId::from_bytes(config.public_account_id);
    let recipients: BTreeSet<AccountId> = config
        .groups
        .iter()
        .map(|group| AccountId::Household(FinalDemandPrincipalId::from_bytes(group.group_id)))
        .collect();
    let allocations = &mut economy.financial.public_allocations;
    allocations.retain(|row| {
        !(row.public_account == account
            && row.treatment == PublicTransferTreatment::HouseholdIncomeSupport
            && recipients.contains(&row.recipient))
    });
    for line in lines.iter().chain(collective_lines) {
        let group = group_of(config, line.group)?;
        allocations.push(PublicAllocation {
            public_account: account,
            recipient: AccountId::Household(FinalDemandPrincipalId::from_bytes(group.group_id)),
            treatment: PublicTransferTreatment::HouseholdIncomeSupport,
            priority: SUPPORT_PRIORITY,
            amount_per_period: Currency::from_micro_units(line.amount_micros),
        });
    }
    allocations.sort_by_key(|row| {
        (
            row.public_account,
            row.priority,
            row.recipient,
            row.treatment,
        )
    });
    Ok(())
}

/// One use of a group's household hours for each charge, under the county's actor.
pub(super) fn hour_uses(
    config: &CountyReviewConfig,
    period: u64,
    charges: &[HourCharge],
) -> Result<Vec<HouseholdContributionUse>, MaterialWorldError> {
    charges
        .iter()
        .map(|charge| {
            let group = group_of(config, charge.group)?;
            Ok(HouseholdContributionUse {
                use_id: hours_use_id(config, period, group.group_id),
                principal_id: FinalDemandPrincipalId::from_bytes(group.group_id),
                actor_id: config.actor_id,
                contributor_id: u64::from(charge.group)
                    .checked_add(1)
                    .ok_or(CountyReviewRegisterError::Arithmetic)?,
                hours: charge.hours,
            })
        })
        .collect()
}
