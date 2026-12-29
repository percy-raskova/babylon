//! Receipt reconciliation only; attendance and work allocation remain engine decisions.
use super::{
    Budgets, MaterialCircuitState, MaterialTickReceipts, Principal, ProductionProjectionError,
    Totals,
};
use babylon_material_circuit::{
    CircuitAccounting, EmploymentTerms, LaborCompensation, MemberLaborUseReceipt, MonetaryCircuit,
    StaffingMemberId,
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

/// The hours that people withheld by order in the period (ADR323), by workplace and unit of time. A strike
/// leaves them on the rolls the period opened with, and out of what the receipts offer to work.
pub(in crate::production_projection) fn withheld_hours(
    opening: &MaterialCircuitState,
    receipt: &MaterialTickReceipts,
) -> Result<BTreeMap<Principal, u64>> {
    let mut result = BTreeMap::new();
    let CircuitAccounting::Monetary(economy) = &opening.accounting else {
        return Ok(result);
    };
    let units: BTreeMap<_, _> = economy
        .employment
        .iter()
        .map(|row| (row.member_id, (row.site_id, row.unit_id)))
        .collect();
    for row in &receipt.withheld {
        let key = *units
            .get(&row.member_id)
            .ok_or(ProductionProjectionError::History)?;
        let total = result.entry(key).or_insert(0);
        *total = super::add_time(*total, row.withheld_hours, 1)?;
    }
    Ok(result)
}

/// The terms that each member's hours were paid on: those the period opened with, at the rate an order set where the
/// member is paid a wage at that workplace, since the close sets a rate before anything reads it (ADR323, PF1).
fn paid_terms(
    economy: &MonetaryCircuit,
    receipt: &MaterialTickReceipts,
) -> BTreeMap<StaffingMemberId, EmploymentTerms> {
    let ordered: BTreeMap<Principal, _> = receipt
        .rates
        .iter()
        .map(|row| ((row.site_id, row.unit_id), row.new_rate))
        .collect();
    economy
        .employment
        .iter()
        .map(|row| {
            let mut terms = row.clone();
            if let (LaborCompensation::Wage(_), Some(&rate)) =
                (row.compensation, ordered.get(&(row.site_id, row.unit_id)))
            {
                terms.compensation = LaborCompensation::Wage(rate);
            }
            (row.member_id, terms)
        })
        .collect()
}

pub(super) fn reconcile(
    opening: &MaterialCircuitState,
    receipt: &MaterialTickReceipts,
    actual: &Totals,
    available: &Budgets,
) -> Result<()> {
    let CircuitAccounting::Monetary(economy) = &opening.accounting else {
        return Ok(());
    };
    let mut terms = paid_terms(economy, receipt);
    let hours: BTreeMap<_, _> = economy
        .member_labor
        .iter()
        .filter(|r| r.period == opening.period)
        .map(|r| (r.member_id, r.available_hours))
        .collect();
    let by_order: BTreeMap<_, _> = receipt
        .withheld
        .iter()
        .map(|row| (row.member_id, row.withheld_hours))
        .collect();
    let withheld = withheld_hours(opening, receipt)?;
    let offered = |rolls: u64, withheld: Option<&u64>| {
        rolls
            .checked_sub(withheld.copied().unwrap_or(0))
            .ok_or(ProductionProjectionError::History)
    };
    let mut member_uses = BTreeMap::<Principal, MemberUses>::new();
    for row in &receipt.member_labor_use {
        let term = terms
            .remove(&row.member_id)
            .ok_or(ProductionProjectionError::History)?;
        row.validate()
            .map_err(|_| ProductionProjectionError::History)?;
        if row.period != opening.period
            || (row.site_id, row.unit_id, row.payee, row.compensation)
                != (term.site_id, term.unit_id, term.payee, term.compensation)
            || row.available_hours
                != offered(
                    hours.get(&row.member_id).copied().unwrap_or(0),
                    by_order.get(&row.member_id),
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
                    withheld.get(&key),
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
