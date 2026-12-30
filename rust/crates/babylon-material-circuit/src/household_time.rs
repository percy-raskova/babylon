//! Finite resident time after actual attendance and necessary provisioning.
//!
//! These accounts measure hours, not political consent. The organizer must admit
//! an independent agreement before consuming a household contribution.

use std::collections::{BTreeMap, BTreeSet};

use crate::CityPdAttendance;
use crate::HomesBook;
use crate::HouseholdLifecycleBook;
use crate::MaterialCatalog;
use crate::MonetaryCircuit;
use crate::{
    CircuitAccounting, FinalDemandPrincipalId, GoodId, HouseholdCohort,
    HouseholdConsumptionReceipt, HouseholdNeed, HouseholdServiceReceipt, MaterialCircuitError,
    MaterialCircuitState, MemberLaborUseReceipt, UnitId, MAX_MATERIAL_CIRCUIT_ROWS,
};
use std::result::Result as StdResult;

type Result<T> = StdResult<T, MaterialCircuitError>;
type Cohorts<'a> = BTreeMap<FinalDemandPrincipalId, &'a HouseholdCohort>;
type Needs<'a> = BTreeMap<(FinalDemandPrincipalId, GoodId, UnitId), &'a HouseholdNeed>;
type Policies<'a> = BTreeMap<FinalDemandPrincipalId, &'a HouseholdTimePolicy>;

/// Closed controls explicitly omit this account. Captured campaigns model it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HouseholdTimeAccounting {
    NotModeled,
    Modeled(HouseholdTimeBook),
}

/// Whom a commitment's hours are counted by. The first two codes are `HouseholdNeedBasis`'s own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum HouseholdTimeBasis {
    /// Every resident.
    Persons = 1,
    /// Every occupied household.
    Households = 2,
    /// Every resident whose hours the day counts (`HouseholdTimePolicy::eligible_persons`): the adults a survey of
    /// unpaid work asks (ADR461).
    EligiblePersons = 3,
}

/// A declared requirement in hours of residents, of eligible residents or of occupied households.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HouseholdTimeCommitment {
    pub basis: HouseholdTimeBasis,
    pub hours_per_basis: u64,
}

/// An unmet physical requirement creates a declared time claim, not goods.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HouseholdUnmetTimeBurden {
    pub good_id: GoodId,
    pub unit_id: UnitId,
    pub hours_per_unmet_unit: u64,
}

/// Eligibility is captured separately from employment and cannot create people.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HouseholdTimePolicy {
    pub principal_id: FinalDemandPrincipalId,
    pub labor_unit_id: UnitId,
    pub eligible_persons: u64,
    pub hours_per_eligible_person: u64,
    pub protected: HouseholdTimeCommitment,
    pub routine_provisioning: HouseholdTimeCommitment,
    pub unmet_burdens: Vec<HouseholdUnmetTimeBurden>,
    /// The hours each household without a home loses in a period (ADR432); none where a world has no homes.
    pub hours_without_a_home: u64,
}

/// Last completed period; unpaid claims partition allocated and unresolved hours.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HouseholdTimeReceipt {
    pub principal_id: FinalDemandPrincipalId,
    pub period: u64,
    pub labor_unit_id: UnitId,
    pub endowment_hours: u64,
    pub attended_hours: u64,
    pub protected_hours: u64,
    pub protected_unresolved_hours: u64,
    pub unpaid_requested_hours: u64,
    pub unpaid_allocated_hours: u64,
    pub unpaid_unresolved_hours: u64,
    pub contribution_available_hours: u64,
}

impl HouseholdTimeReceipt {
    /// Check exact hour partitions, without interpreting unresolved claims as work.
    /// # Errors
    /// Refuses zero periods, overflow and inconsistent partitions.
    pub fn validate(&self) -> Result<()> {
        sum(&[self.protected_hours, self.protected_unresolved_hours])?;
        if self.period == 0
            || sum(&[
                self.attended_hours,
                self.protected_hours,
                self.unpaid_allocated_hours,
                self.contribution_available_hours,
            ])? != self.endowment_hours
            || sum(&[self.unpaid_allocated_hours, self.unpaid_unresolved_hours])?
                != self.unpaid_requested_hours
            || (self.protected_unresolved_hours != 0
                && (self.unpaid_allocated_hours != 0 || self.contribution_available_hours != 0))
            || (self.unpaid_unresolved_hours != 0 && self.contribution_available_hours != 0)
        {
            return Err(MaterialCircuitError::HouseholdTimeInvariant);
        }
        Ok(())
    }
}

/// Several organizational aliases may draw from this one household account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HouseholdContributionUse {
    pub use_id: [u8; 32],
    pub principal_id: FinalDemandPrincipalId,
    pub actor_id: u64,
    pub contributor_id: u64,
    pub hours: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HouseholdContributionReceipt {
    pub period: u64,
    pub contribution: HouseholdContributionUse,
}

/// Receipts and uses describe exactly the last completed period.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HouseholdTimeBook {
    pub lifecycle: Option<HouseholdLifecycleBook>,
    pub receipts: Vec<HouseholdTimeReceipt>,
    pub contributions: Vec<HouseholdContributionReceipt>,
}

fn sum(values: &[u64]) -> Result<u64> {
    values.iter().try_fold(0_u64, |n, value| {
        n.checked_add(*value)
            .ok_or(MaterialCircuitError::Arithmetic)
    })
}

fn multiply(left: u64, right: u64) -> Result<u64> {
    left.checked_mul(right)
        .ok_or(MaterialCircuitError::Arithmetic)
}

fn requirement(
    commitment: &HouseholdTimeCommitment,
    cohort: &HouseholdCohort,
    eligible: u64,
) -> Result<u64> {
    multiply(
        match commitment.basis {
            HouseholdTimeBasis::Persons => cohort.persons,
            HouseholdTimeBasis::Households => cohort.households,
            HouseholdTimeBasis::EligiblePersons => eligible,
        },
        commitment.hours_per_basis,
    )
}

fn canonicalize_book(book: &mut HouseholdTimeBook) {
    book.receipts.sort_by_key(|row| row.principal_id);
    book.contributions
        .sort_by_key(|row| row.contribution.use_id);
}

pub(crate) fn canonicalize(accounting: &mut HouseholdTimeAccounting) {
    if let HouseholdTimeAccounting::Modeled(book) = accounting {
        canonicalize_book(book);
    }
}

pub(crate) fn validate_structure(book: &HouseholdTimeBook) -> Result<()> {
    if [book.receipts.len(), book.contributions.len()]
        .into_iter()
        .any(|length| length > MAX_MATERIAL_CIRCUIT_ROWS)
    {
        return Err(MaterialCircuitError::RowLimit);
    }
    let mut receipts = BTreeMap::new();
    for row in &book.receipts {
        row.validate()?;
        if receipts.insert(row.principal_id, row).is_some() {
            return Err(MaterialCircuitError::HouseholdTimeInvariant);
        }
    }
    let mut identities = BTreeSet::new();
    let mut consumed = BTreeMap::<_, u64>::new();
    for row in &book.contributions {
        let usage = &row.contribution;
        let receipt = receipts
            .get(&usage.principal_id)
            .ok_or(MaterialCircuitError::HouseholdTimeInvariant)?;
        if row.period != receipt.period
            || usage.hours == 0
            || usage.actor_id == 0
            || usage.contributor_id == 0
            || usage.use_id == [0; 32]
            || !identities.insert(usage.use_id)
        {
            return Err(MaterialCircuitError::HouseholdTimeInvariant);
        }
        let used = consumed.entry(usage.principal_id).or_default();
        *used = sum(&[*used, usage.hours])?;
        if *used > receipt.contribution_available_hours {
            return Err(MaterialCircuitError::HouseholdTimeInvariant);
        }
    }
    Ok(())
}

pub(crate) fn validate(catalog: &MaterialCatalog, state: &MaterialCircuitState) -> Result<()> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return if catalog.household_time_policy.is_empty() {
            Ok(())
        } else {
            Err(MaterialCircuitError::HouseholdTimeInvariant)
        };
    };
    let HouseholdTimeAccounting::Modeled(book) = &economy.household_time else {
        return if catalog.household_time_policy.is_empty() {
            Ok(())
        } else {
            Err(MaterialCircuitError::HouseholdTimeInvariant)
        };
    };
    validate_structure(book)?;
    let recurring = economy
        .recurring
        .as_ref()
        .ok_or(MaterialCircuitError::HouseholdTimeInvariant)?;
    let cohorts: Cohorts<'_> = recurring
        .households
        .iter()
        .map(|r| (r.principal_id, r))
        .collect();
    if catalog.household_time_policy.len() != cohorts.len() {
        return Err(MaterialCircuitError::HouseholdTimeInvariant);
    }
    let needs: Needs<'_> = catalog
        .household_needs
        .iter()
        .map(|r| ((r.principal_id, r.good_id, r.unit_id), r))
        .collect();
    let policies: Policies<'_> = catalog
        .household_time_policy
        .iter()
        .map(|r| (r.principal_id, r))
        .collect();
    if cohorts.len() != recurring.households.len() || needs.len() != catalog.household_needs.len() {
        return Err(MaterialCircuitError::HouseholdTimeInvariant);
    }
    if let Some(life) = &book.lifecycle {
        life.validate_rates()?;
        life.validate_workforce(&state.final_demand_principals)?;
        if life.positions.is_empty()
            || life.positions.len() > MAX_MATERIAL_CIRCUIT_ROWS
            || life
                .positions
                .windows(2)
                .any(|p| p[0].principal_id >= p[1].principal_id)
        {
            return Err(MaterialCircuitError::HouseholdLifecycleInvariant);
        }
        for position in &life.positions {
            position.validate(state.period)?;
            let principal = position.principal_id;
            let home = cohorts
                .get(&principal)
                .ok_or(MaterialCircuitError::HouseholdLifecycleInvariant)?;
            let policy = policies
                .get(&principal)
                .ok_or(MaterialCircuitError::HouseholdLifecycleInvariant)?;
            if position.ages.persons()? != home.persons
                || (state.period == 1
                    && (position.ages.eligible()? != policy.eligible_persons
                        || position.previous != position.ages
                        || position.previous_households != 0
                        || !position.birthdays.is_empty()
                        || position.death_remainders != [0; 4]
                        || position.initial
                            != [
                                position.ages.under_16,
                                position.ages.age_16_17,
                                position.ages.age_18_64,
                            ]
                        || position.birth_remainder != 0))
            {
                return Err(MaterialCircuitError::HouseholdLifecycleInvariant);
            }
        }
    }
    validate_policies(catalog, state, economy, &cohorts, &needs, &policies)?;
    validate_receipts(state.period, book, &cohorts, &needs, &policies)
}

fn validate_policies(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    economy: &MonetaryCircuit,
    cohorts: &Cohorts<'_>,
    needs: &Needs<'_>,
    policies: &Policies<'_>,
) -> Result<()> {
    let terms: BTreeMap<_, _> = economy
        .employment
        .iter()
        .map(|r| (r.member_id, r))
        .collect();
    let time_units: BTreeSet<_> = state
        .labor
        .iter()
        .map(|r| r.unit_id)
        .chain(catalog.labor_coefficients.iter().map(|r| r.unit_id))
        .chain(catalog.merchants.iter().map(|r| r.labor_unit_id))
        .chain(catalog.maintenance_binding.iter().map(|r| r.labor_unit_id))
        .collect();
    let mut capacities = BTreeMap::<_, u64>::new();
    for row in &economy.member_labor {
        if row.period != state.period {
            continue;
        }
        let term = terms
            .get(&row.member_id)
            .ok_or(MaterialCircuitError::HouseholdTimeInvariant)?;
        let policy = policies
            .get(&term.payee)
            .ok_or(MaterialCircuitError::HouseholdTimeInvariant)?;
        if term.unit_id != policy.labor_unit_id {
            return Err(MaterialCircuitError::HouseholdTimeInvariant);
        }
        let available = capacities.entry(term.payee).or_default();
        *available = sum(&[*available, row.available_hours])?;
    }
    for policy in &catalog.household_time_policy {
        let cohort = cohorts
            .get(&policy.principal_id)
            .ok_or(MaterialCircuitError::HouseholdTimeInvariant)?;
        let eligible = live_eligible(state, policy)?;
        if eligible > cohort.persons
            || !time_units.contains(&policy.labor_unit_id)
            || capacities.get(&policy.principal_id).copied().unwrap_or(0)
                > multiply(eligible, policy.hours_per_eligible_person)?
            || policy
                .unmet_burdens
                .iter()
                .any(|r| !needs.contains_key(&(policy.principal_id, r.good_id, r.unit_id)))
        {
            return Err(MaterialCircuitError::HouseholdTimeInvariant);
        }
        requirement(&policy.protected, cohort, eligible)?;
        requirement(&policy.routine_provisioning, cohort, eligible)?;
    }
    Ok(())
}

fn validate_receipts(
    period: u64,
    book: &HouseholdTimeBook,
    cohorts: &Cohorts<'_>,
    needs: &Needs<'_>,
    policies: &Policies<'_>,
) -> Result<()> {
    let previous = period
        .checked_sub(1)
        .ok_or(MaterialCircuitError::PeriodInvariant)?;
    if (previous == 0 && (!book.receipts.is_empty() || !book.contributions.is_empty()))
        || (previous != 0 && book.receipts.len() != policies.len())
    {
        return Err(MaterialCircuitError::HouseholdTimeInvariant);
    }
    for row in &book.receipts {
        let policy = policies
            .get(&row.principal_id)
            .ok_or(MaterialCircuitError::HouseholdTimeInvariant)?;
        let cohort = cohorts
            .get(&row.principal_id)
            .ok_or(MaterialCircuitError::HouseholdTimeInvariant)?;
        let mut previous_cohort = (**cohort).clone();
        let mut eligible = policy.eligible_persons;
        if let Some(position) = book
            .lifecycle
            .as_ref()
            .and_then(|b| b.position(policy.principal_id))
        {
            previous_cohort.persons = position.previous.persons()?;
            previous_cohort.households = position.previous_households;
            eligible = position.previous.eligible()?;
        }
        let cohort = &previous_cohort;
        let after_attendance = row
            .endowment_hours
            .checked_sub(row.attended_hours)
            .ok_or(MaterialCircuitError::HouseholdTimeInvariant)?;
        let protected_request = requirement(&policy.protected, cohort, eligible)?;
        let after_protected = after_attendance
            .checked_sub(row.protected_hours)
            .ok_or(MaterialCircuitError::HouseholdTimeInvariant)?;
        // The book does not hold the homes: at most, no household of the group had one (ADR432).
        let mut maximum_unpaid = sum(&[
            requirement(&policy.routine_provisioning, cohort, eligible)?,
            multiply(cohort.households, policy.hours_without_a_home)?,
        ])?;
        for burden in &policy.unmet_burdens {
            let need = needs
                .get(&(policy.principal_id, burden.good_id, burden.unit_id))
                .ok_or(MaterialCircuitError::HouseholdTimeInvariant)?;
            maximum_unpaid = sum(&[
                maximum_unpaid,
                multiply(need.required_quantity(cohort)?, burden.hours_per_unmet_unit)?,
            ])?;
        }
        if row.period != previous
            || row.labor_unit_id != policy.labor_unit_id
            || row.endowment_hours != multiply(eligible, policy.hours_per_eligible_person)?
            || sum(&[row.protected_hours, row.protected_unresolved_hours])? != protected_request
            || row.protected_hours != protected_request.min(after_attendance)
            || row.unpaid_allocated_hours != row.unpaid_requested_hours.min(after_protected)
            || row.unpaid_requested_hours
                < requirement(&policy.routine_provisioning, cohort, eligible)?
            || row.unpaid_requested_hours > maximum_unpaid
        {
            return Err(MaterialCircuitError::HouseholdTimeInvariant);
        }
    }
    Ok(())
}

pub(crate) fn close(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    attendance: &[MemberLaborUseReceipt],
    paid: &[CityPdAttendance],
    consumption: &[HouseholdConsumptionReceipt],
    services: &[HouseholdServiceReceipt],
    homes: Option<&HomesBook>,
) -> Result<Vec<HouseholdTimeReceipt>> {
    let result = preview_with_paid(
        catalog,
        state,
        attendance,
        paid,
        consumption,
        services,
        homes,
    )?;
    if let CircuitAccounting::Monetary(economy) = &mut state.accounting {
        if let HouseholdTimeAccounting::Modeled(book) = &mut economy.household_time {
            book.receipts.clone_from(&result);
            book.contributions.clear();
        }
    }
    Ok(result)
}

pub(crate) fn preview(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    attendance: &[MemberLaborUseReceipt],
    consumption: &[HouseholdConsumptionReceipt],
    services: &[HouseholdServiceReceipt],
    homes: Option<&HomesBook>,
) -> Result<Vec<HouseholdTimeReceipt>> {
    preview_with_paid(
        catalog,
        state,
        attendance,
        &[],
        consumption,
        services,
        homes,
    )
}

fn preview_with_paid(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    attendance: &[MemberLaborUseReceipt],
    paid: &[CityPdAttendance],
    consumption: &[HouseholdConsumptionReceipt],
    services: &[HouseholdServiceReceipt],
    homes: Option<&HomesBook>,
) -> Result<Vec<HouseholdTimeReceipt>> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Ok(Vec::new());
    };
    let HouseholdTimeAccounting::Modeled(_) = &economy.household_time else {
        return Ok(Vec::new());
    };
    let recurring = economy
        .recurring
        .as_ref()
        .ok_or(MaterialCircuitError::HouseholdTimeInvariant)?;
    let cohorts: BTreeMap<_, _> = recurring
        .households
        .iter()
        .map(|r| (r.principal_id, r))
        .collect();
    let mut attended = BTreeMap::<_, (UnitId, u64)>::new();
    let mut members = BTreeSet::new();
    for row in attendance {
        row.validate()?;
        if row.period != state.period || !members.insert(row.member_id) {
            return Err(MaterialCircuitError::HouseholdTimeInvariant);
        }
        let entry = attended.entry(row.payee).or_insert((row.unit_id, 0));
        if entry.0 != row.unit_id {
            return Err(MaterialCircuitError::HouseholdTimeInvariant);
        }
        entry.1 = sum(&[entry.1, row.attended_hours])?;
    }
    let mut paid_shifts = BTreeSet::new();
    for row in paid {
        if row.period != state.period
            || row.hours == 0
            || row.intent_id == [0; 32]
            || !paid_shifts.insert(row.shift_id)
        {
            return Err(MaterialCircuitError::HouseholdTimeInvariant);
        }
        let entry = attended
            .entry(row.principal_id)
            .or_insert((row.labor_unit_id, 0));
        if entry.0 != row.labor_unit_id {
            return Err(MaterialCircuitError::HouseholdTimeInvariant);
        }
        entry.1 = sum(&[entry.1, row.hours])?;
    }
    let mut unmet = BTreeMap::new();
    for (period, principal, good, unit, quantity) in consumption
        .iter()
        .map(|r| {
            (
                r.period,
                r.principal_id,
                r.good_id,
                r.unit_id,
                r.unmet_quantity,
            )
        })
        .chain(services.iter().map(|r| {
            (
                r.period,
                r.principal_id,
                r.good_id,
                r.unit_id,
                r.unmet_quantity,
            )
        }))
    {
        if period != state.period || unmet.insert((principal, good, unit), quantity).is_some() {
            return Err(MaterialCircuitError::HouseholdTimeInvariant);
        }
    }
    let without_a_home = crate::housing::without_a_home(homes);
    let mut result = Vec::with_capacity(catalog.household_time_policy.len());
    for policy in &catalog.household_time_policy {
        let cohort = cohorts
            .get(&policy.principal_id)
            .ok_or(MaterialCircuitError::HouseholdTimeInvariant)?;
        let attendance = attended
            .remove(&policy.principal_id)
            .unwrap_or((policy.labor_unit_id, 0));
        let receipt = close_household(
            policy,
            cohort,
            state.period,
            attendance,
            &Claims {
                unmet: &unmet,
                without_a_home: &without_a_home,
            },
            live_eligible(state, policy)?,
        )?;
        result.push(receipt);
    }
    if !attended.is_empty() {
        return Err(MaterialCircuitError::HouseholdTimeInvariant);
    }
    Ok(result)
}

fn live_eligible(state: &MaterialCircuitState, policy: &HouseholdTimePolicy) -> Result<u64> {
    state
        .household_lifecycle()
        .and_then(|b| b.position(policy.principal_id))
        .map_or(Ok(policy.eligible_persons), |p| p.ages.eligible())
}
/// What a period left households to make up for in time of their own.
struct Claims<'a> {
    /// Each need or service that went unmet.
    unmet: &'a BTreeMap<(FinalDemandPrincipalId, GoodId, UnitId), u64>,
    /// The households without a home (ADR432).
    without_a_home: &'a BTreeMap<FinalDemandPrincipalId, u64>,
}

fn close_household(
    policy: &HouseholdTimePolicy,
    cohort: &HouseholdCohort,
    period: u64,
    (unit, attendance): (UnitId, u64),
    claims: &Claims<'_>,
    eligible: u64,
) -> Result<HouseholdTimeReceipt> {
    let endowment = multiply(eligible, policy.hours_per_eligible_person)?;
    if unit != policy.labor_unit_id {
        return Err(MaterialCircuitError::HouseholdTimeInvariant);
    }
    let mut available = endowment
        .checked_sub(attendance)
        .ok_or(MaterialCircuitError::HouseholdTimeInvariant)?;
    let protected = requirement(&policy.protected, cohort, eligible)?;
    let protected_allocated = protected.min(available);
    available -= protected_allocated;
    let mut unpaid = requirement(&policy.routine_provisioning, cohort, eligible)?;
    for burden in &policy.unmet_burdens {
        let missing = claims
            .unmet
            .get(&(policy.principal_id, burden.good_id, burden.unit_id))
            .ok_or(MaterialCircuitError::HouseholdTimeInvariant)?;
        unpaid = sum(&[unpaid, multiply(*missing, burden.hours_per_unmet_unit)?])?;
    }
    // A household without a home loses hours to it, asked like those of a need that went unmet (ADR432).
    if let Some(households) = claims.without_a_home.get(&policy.principal_id) {
        unpaid = sum(&[unpaid, multiply(*households, policy.hours_without_a_home)?])?;
    }
    let unpaid_allocated = unpaid.min(available);
    available -= unpaid_allocated;
    let receipt = HouseholdTimeReceipt {
        principal_id: policy.principal_id,
        period,
        labor_unit_id: policy.labor_unit_id,
        endowment_hours: endowment,
        attended_hours: attendance,
        protected_hours: protected_allocated,
        protected_unresolved_hours: protected - protected_allocated,
        unpaid_requested_hours: unpaid,
        unpaid_allocated_hours: unpaid_allocated,
        unpaid_unresolved_hours: unpaid - unpaid_allocated,
        contribution_available_hours: available,
    };
    receipt.validate()?;
    Ok(receipt)
}

/// Debit authorized contributions atomically from the last close. Exact retries
/// return the same receipts; shared aliases cannot spend the same hours twice.
/// # Errors
/// Refuses stale periods, missing modeled accounts, reused IDs with changed terms,
/// duplicate admission rows, overdraw, unsupported quantities or overflow.
pub fn consume_household_contributions(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    period: u64,
    uses: &[HouseholdContributionUse],
) -> Result<Vec<HouseholdContributionReceipt>> {
    validate(catalog, state)?;
    if period.checked_add(1) != Some(state.period) || uses.len() > MAX_MATERIAL_CIRCUIT_ROWS {
        return Err(MaterialCircuitError::HouseholdTimeInvariant);
    }
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Err(MaterialCircuitError::HouseholdTimeInvariant);
    };
    let HouseholdTimeAccounting::Modeled(book) = &mut economy.household_time else {
        return Err(MaterialCircuitError::HouseholdTimeInvariant);
    };
    let mut candidate = book.clone();
    let mut ledger: BTreeMap<_, _> = candidate
        .contributions
        .into_iter()
        .map(|r| (r.contribution.use_id, r))
        .collect();
    let mut seen = BTreeSet::new();
    let mut result = Vec::with_capacity(uses.len());
    for usage in uses {
        if !seen.insert(usage.use_id) {
            return Err(MaterialCircuitError::HouseholdTimeInvariant);
        }
        let receipt = HouseholdContributionReceipt {
            period,
            contribution: usage.clone(),
        };
        match ledger.get(&usage.use_id) {
            Some(existing) if *existing == receipt => {}
            Some(_) => return Err(MaterialCircuitError::HouseholdTimeInvariant),
            None => {
                ledger.insert(usage.use_id, receipt.clone());
            }
        }
        result.push(receipt);
    }
    candidate.contributions = ledger.into_values().collect();
    validate_structure(&candidate)?;
    *book = candidate;
    Ok(result)
}
