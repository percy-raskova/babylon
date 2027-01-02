//! Receipt reconciliation only; attendance and work allocation remain engine decisions.
use super::{
    Budgets, MaterialCircuitState, MaterialTickReceipts, Principal, ProductionProjectionError,
    Totals,
};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    CircuitAccounting, EmploymentTerms, LaborCompensation, MemberLaborUseReceipt, MonetaryCircuit,
    RateReceipt, StaffingMemberId,
};
use std::collections::{BTreeMap, BTreeSet};
use std::result::Result as StdResult;
type Result<T> = StdResult<T, ProductionProjectionError>;

#[derive(Default)]
struct MemberUses {
    available: u64,
    production: u64,
    handling: u64,
    maintenance: u64,
    installation: u64,
}
impl MemberUses {
    fn add(&mut self, row: &MemberLaborUseReceipt) -> Result<()> {
        self.available = super::add_time(self.available, row.available_hours, 1)?;
        self.production = super::add_time(self.production, row.production_hours, 1)?;
        self.handling = super::add_time(self.handling, row.handling_hours, 1)?;
        self.maintenance = super::add_time(self.maintenance, row.maintenance_hours, 1)?;
        self.installation = super::add_time(self.installation, row.installation_hours, 1)?;
        Ok(())
    }
}

/// Each person's order draws from the same staffing member's hours. The strike
/// applies to the hours left after full-time organizers leave the job (ADR505).
#[derive(Default)]
pub(in crate::production_projection) struct Absences {
    by_member: BTreeMap<StaffingMemberId, u64>,
    pub(in crate::production_projection) by_unit: Budgets,
}

pub(in crate::production_projection) fn absences(
    opening: &MaterialCircuitState,
    receipt: &MaterialTickReceipts,
) -> Result<Absences> {
    let mut result = Absences::default();
    if receipt.off_the_job.is_empty() && receipt.withheld.is_empty() {
        return Ok(result);
    }
    let CircuitAccounting::Monetary(economy) = &opening.accounting else {
        return Err(ProductionProjectionError::History);
    };
    let terms: BTreeMap<_, _> = economy
        .employment
        .iter()
        .map(|r| (r.member_id, r))
        .collect();
    let rolls: BTreeMap<_, _> = economy
        .member_labor
        .iter()
        .filter(|r| r.period == opening.period)
        .map(|r| (r.member_id, r.available_hours))
        .collect();
    let member = |id| {
        terms
            .get(&id)
            .zip(rolls.get(&id))
            .map(|(&term, &hours)| (term, hours))
            .ok_or(ProductionProjectionError::History)
    };
    let mut people = BTreeSet::new();
    for row in &receipt.off_the_job {
        let order = &row.order;
        let (term, hours) = member(order.member_id)?;
        if (row.period, row.site_id, row.household) != (opening.period, term.site_id, term.payee)
            || !matches!(term.compensation, LaborCompensation::Wage(_))
            || order.hours == 0
            || row.hours != order.hours.min(hours)
            || !people.insert((order.organization, order.person))
        {
            return Err(ProductionProjectionError::History);
        }
        let absent = result.by_member.entry(order.member_id).or_default();
        *absent = absent.saturating_add(row.hours).min(hours);
    }
    let mut strikers = BTreeSet::new();
    for row in &receipt.withheld {
        let (term, hours) = member(row.member_id)?;
        let absent = result.by_member.entry(row.member_id).or_default();
        if (row.period, row.site_id, row.payee) != (opening.period, term.site_id, term.payee)
            || !strikers.insert(row.member_id)
            || row.rolls_hours != offered(hours, Some(absent))?
            || row.withheld_hours > row.rolls_hours
        {
            return Err(ProductionProjectionError::History);
        }
        *absent = super::add_time(*absent, row.withheld_hours, 1)?;
    }
    for (&id, &hours) in &result.by_member {
        let (term, _) = member(id)?;
        let total = result
            .by_unit
            .entry((term.site_id, term.unit_id))
            .or_default();
        *total = super::add_time(*total, hours, 1)?;
    }
    Ok(result)
}

/// PF1 sets the rate before attendance. The order covers every wage row in its unit.
/// The old rate is the first such wage in the opening book, even if the others differ.
fn ordered_rates(
    period: u64,
    employment: &[EmploymentTerms],
    orders: &[RateReceipt],
) -> Result<BTreeMap<Principal, Currency>> {
    let mut rates = BTreeMap::new();
    for order in orders {
        let key = (order.site_id, order.unit_id);
        if order.period != period
            || order.new_rate.micro_units() <= 0
            || rates.insert(key, order.new_rate).is_some()
        {
            return Err(ProductionProjectionError::History);
        }
    }
    if rates.is_empty() {
        return Ok(rates);
    }
    let mut wages = BTreeMap::new();
    for term in employment {
        let key = (term.site_id, term.unit_id);
        if let LaborCompensation::Wage(rate) = term.compensation {
            if rates.contains_key(&key) {
                let (_, count) = wages.entry(key).or_insert((rate, 0_u32));
                *count = count
                    .checked_add(1)
                    .ok_or(ProductionProjectionError::Arithmetic)?;
            }
        }
    }
    for order in orders {
        if wages.get(&(order.site_id, order.unit_id)) != Some(&(order.old_rate, order.rows)) {
            return Err(ProductionProjectionError::History);
        }
    }
    Ok(rates)
}

fn offered(rolls: u64, absent: Option<&u64>) -> Result<u64> {
    rolls
        .checked_sub(absent.copied().unwrap_or(0))
        .ok_or(ProductionProjectionError::History)
}

/// Match each member to the opening rolls and the wage in force when work began.
fn member_totals(
    economy: &MonetaryCircuit,
    period: u64,
    receipt: &MaterialTickReceipts,
    absent: &Absences,
) -> Result<BTreeMap<Principal, MemberUses>> {
    let rates = ordered_rates(period, &economy.employment, &receipt.rates)?;
    let mut terms: BTreeMap<_, _> = economy
        .employment
        .iter()
        .map(|r| (r.member_id, r))
        .collect();
    let hours: BTreeMap<_, _> = economy
        .member_labor
        .iter()
        .filter(|r| r.period == period)
        .map(|r| (r.member_id, r.available_hours))
        .collect();
    let mut member_uses = BTreeMap::<Principal, MemberUses>::new();
    for row in &receipt.member_labor_use {
        let term = terms
            .remove(&row.member_id)
            .ok_or(ProductionProjectionError::History)?;
        row.validate()
            .map_err(|_| ProductionProjectionError::History)?;
        let compensation = match (term.compensation, rates.get(&(term.site_id, term.unit_id))) {
            (LaborCompensation::Wage(_), Some(rate)) => LaborCompensation::Wage(*rate),
            (original, _) => original,
        };
        if row.period != period
            || (row.site_id, row.unit_id, row.payee, row.compensation)
                != (term.site_id, term.unit_id, term.payee, compensation)
            || row.available_hours
                != offered(
                    hours.get(&row.member_id).copied().unwrap_or(0),
                    absent.by_member.get(&row.member_id),
                )?
        {
            return Err(ProductionProjectionError::History);
        }
        member_uses
            .entry((row.site_id, row.unit_id))
            .or_default()
            .add(row)?;
    }
    if !terms.is_empty() {
        return Err(ProductionProjectionError::History);
    }
    Ok(member_uses)
}

pub(super) fn reconcile(
    opening: &MaterialCircuitState,
    receipt: &MaterialTickReceipts,
    actual: &Totals,
    available: &Budgets,
) -> Result<()> {
    let absent = absences(opening, receipt)?;
    let CircuitAccounting::Monetary(economy) = &opening.accounting else {
        if !receipt.rates.is_empty() {
            return Err(ProductionProjectionError::History);
        }
        return Ok(());
    };
    let mut member_uses = member_totals(economy, opening.period, receipt, &absent)?;
    let mut seen = BTreeSet::new();
    for row in &receipt.labor_use {
        let key = (row.site_id, row.unit_id);
        let members = member_uses
            .remove(&key)
            .ok_or(ProductionProjectionError::History)?;
        let physical = actual.get(&key).copied().unwrap_or_default();
        let production = physical
            .used
            .checked_sub(physical.handling_used)
            .and_then(|n| n.checked_sub(physical.maintenance_used))
            .and_then(|n| n.checked_sub(physical.installation_used))
            .ok_or(ProductionProjectionError::Arithmetic)?;
        if !seen.insert(key)
            || row.period != opening.period
            || row.available_hours
                != offered(
                    available.get(&key).copied().unwrap_or(0),
                    absent.by_unit.get(&key),
                )?
            || row.available_hours != members.available
            || row.used_hours != physical.used
            || (
                members.production,
                members.handling,
                members.maintenance,
                members.installation,
            ) != (
                production,
                physical.handling_used,
                physical.maintenance_used,
                physical.installation_used,
            )
        {
            return Err(ProductionProjectionError::History);
        }
    }
    if !member_uses.is_empty()
        || actual
            .iter()
            .any(|(key, row)| row.used > 0 && !seen.contains(key))
    {
        return Err(ProductionProjectionError::History);
    }
    Ok(())
}
