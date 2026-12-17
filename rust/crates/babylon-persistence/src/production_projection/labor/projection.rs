//! Leaf implementation for the parent module; public paths stay on the parent.

use super::attendance;

use std::collections::{BTreeMap, BTreeSet};

use babylon_material_circuit::{MaterialCatalog, MaterialCircuitState, ProcessId, SiteId, UnitId};

use babylon_tick::material_world::MaterialTickReceipts;

use super::super::ProductionProjectionError;

use super::super::equipment::EquipmentFacts;
use crate::michigan_economy;
use crate::production_observation::{CompletedProductionLabor, ProductionLaborAccount};
use babylon_material_circuit::MaintenanceReceipt;

pub(in crate::production_projection) type Principal = (SiteId, UnitId);

pub(in crate::production_projection) type Budgets = BTreeMap<Principal, u64>;

pub(in crate::production_projection) type Totals = BTreeMap<Principal, LaborTotals>;

#[derive(Clone, Copy, Default)]
pub(in crate::production_projection) struct LaborTotals {
    planned: u64,
    pub(in crate::production_projection) used: u64,
    handling_needed: u64,
    pub(in crate::production_projection) handling_used: u64,
    maintenance_needed: u64,
    pub(in crate::production_projection) maintenance_used: u64,
    installation_needed: u64,
    pub(in crate::production_projection) installation_used: u64,
}

/// Reconcile actual batch, handling, maintenance and installation hours to member attendance.
pub(crate) fn validate_completed_labor(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
    state: &MaterialCircuitState,
    receipt: &MaterialTickReceipts,
) -> Result<(), ProductionProjectionError> {
    let maintenance =
        super::super::maintenance::completed(catalog, state, Some(opening), Some(receipt))?;
    close_labor(catalog, opening, state, receipt, maintenance).map(|_| ())
}

fn close_labor(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    state: &MaterialCircuitState,
    receipt: &MaterialTickReceipts,
    maintenance: Option<&MaintenanceReceipt>,
) -> Result<(Budgets, Totals), ProductionProjectionError> {
    let available = budgets(catalog, prior)?;
    let equipment = super::super::equipment::validate(catalog, prior, state, receipt)?;
    let totals = completed_totals(catalog, prior, receipt, maintenance, &available, &equipment)?;
    Ok((available, totals))
}

pub(in crate::production_projection) fn project_labor_accounts(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    opening: Option<&MaterialCircuitState>,
    receipt: Option<&MaterialTickReceipts>,
) -> Result<Vec<ProductionLaborAccount>, ProductionProjectionError> {
    let maintenance = super::super::maintenance::completed(catalog, state, opening, receipt)?;
    let next = budgets(catalog, state)?;
    let (prior, totals) = match (opening, receipt) {
        (None, None) if state.period == 1 => (None, Totals::new()),
        (Some(prior), Some(receipt))
            if prior.period.checked_add(1) == Some(state.period)
                && receipt.resolve_tick == prior.period =>
        {
            let (available, totals) = close_labor(catalog, prior, state, receipt, maintenance)?;
            (Some(available), totals)
        }
        _ => return Err(ProductionProjectionError::History),
    };
    let mut keys: BTreeSet<_> = next.keys().copied().collect();
    if let Some(prior) = &prior {
        keys.extend(prior.keys().copied());
    }
    keys.extend(totals.keys().copied());
    keys.into_iter()
        .map(|key| {
            let completed = prior
                .as_ref()
                .map(|prior| {
                    let available = prior.get(&key).copied().unwrap_or(0);
                    let account = totals.get(&key).copied().unwrap_or_default();
                    let used = account.used;
                    let unused = available
                        .checked_sub(used)
                        .ok_or(ProductionProjectionError::State)?;
                    Ok::<_, ProductionProjectionError>(CompletedProductionLabor {
                        period: state.period - 1,
                        opening: available,
                        planned: account.planned,
                        used,
                        unused,
                        handling_needed: account.handling_needed,
                        handling_used: account.handling_used,
                        maintenance_needed: account.maintenance_needed,
                        maintenance_used: account.maintenance_used,
                        installation_needed: account.installation_needed,
                        installation_used: account.installation_used,
                    })
                })
                .transpose()?;
            Ok(ProductionLaborAccount {
                site_id: michigan_economy::digest_hex(&key.0.as_bytes()),
                unit_id: michigan_economy::digest_hex(&key.1.as_bytes()),
                unit: "labor-hours".to_owned(),
                next_opening_period: state.period,
                next_opening_available: next.get(&key).copied().unwrap_or(0),
                completed,
            })
        })
        .collect()
}

/// Missing sparse capacity is zero; a duplicated principal is never summed.
pub(in crate::production_projection) fn budgets(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<Budgets, ProductionProjectionError> {
    let mut result = Budgets::new();
    for row in state.labor.iter().filter(|row| row.period == state.period) {
        if result
            .insert((row.site_id, row.unit_id), row.available)
            .is_some()
        {
            return Err(ProductionProjectionError::State);
        }
    }
    for (key, _) in process_labor(catalog, state)?.into_values() {
        result.entry(key).or_insert(0);
    }
    for merchant in &catalog.merchants {
        result
            .entry((merchant.site_id, merchant.labor_unit_id))
            .or_insert(0);
    }
    if let Some(binding) = &catalog.maintenance_binding {
        result
            .entry((binding.provider_site_id, binding.labor_unit_id))
            .or_insert(0);
    }
    Ok(result)
}

pub(in crate::production_projection) fn completed_totals(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
    receipt: &MaterialTickReceipts,
    maintenance: Option<&MaintenanceReceipt>,
    available: &Budgets,
    equipment: &EquipmentFacts,
) -> Result<Totals, ProductionProjectionError> {
    let sources = process_labor(catalog, opening)?;
    let mut processes = BTreeMap::<ProcessId, (Principal, u64, u64)>::new();
    for plan in &opening.production_commitments {
        let (key, coefficient) = sources
            .get(&plan.process_id)
            .copied()
            .ok_or(ProductionProjectionError::State)?;
        if plan.period != opening.period
            || plan.site_id != key.0
            || processes
                .insert(plan.process_id, (key, coefficient, plan.planned_batches))
                .is_some()
        {
            return Err(ProductionProjectionError::State);
        }
    }
    let mut totals = Totals::new();
    for row in &receipt.production {
        let (key, coefficient, planned) = processes
            .remove(&row.process_id)
            .ok_or(ProductionProjectionError::State)?;
        if row.site_id != key.0 || row.planned_batches != planned || row.produced_batches > planned
        {
            return Err(ProductionProjectionError::State);
        }
        let account = totals.entry(key).or_default();
        account.planned = add_time(account.planned, planned, coefficient)?;
        account.used = add_time(account.used, row.produced_batches, coefficient)?;
    }
    if !processes.is_empty() {
        return Err(ProductionProjectionError::State);
    }
    add_handling_time(catalog, receipt, &mut totals)?;
    if let Some(done) = maintenance {
        let account = totals
            .entry((done.binding.provider_site_id, done.binding.labor_unit_id))
            .or_default();
        account.maintenance_needed =
            add_time(0, done.requested_jobs, done.binding.labor_units_per_job)?;
        account.maintenance_used = done.consumed_labor_hours;
        account.used = add_time(account.used, done.consumed_labor_hours, 1)?;
    }
    for (&key, &(needed, used)) in &equipment.labor {
        let account = totals.entry(key).or_default();
        account.installation_needed = needed;
        account.installation_used = used;
        account.used = add_time(account.used, used, 1)?;
    }
    attendance::reconcile(opening, receipt, &totals, available)?;
    Ok(totals)
}

pub(in crate::production_projection) fn add_handling_time(
    catalog: &MaterialCatalog,
    receipt: &MaterialTickReceipts,
    totals: &mut Totals,
) -> Result<(), ProductionProjectionError> {
    let merchants: BTreeMap<_, _> = catalog
        .merchants
        .iter()
        .map(|row| (row.site_id, row.labor_unit_id))
        .collect();
    if merchants.len() != catalog.merchants.len() {
        return Err(ProductionProjectionError::State);
    }
    let mut seen = BTreeSet::new();
    for row in &receipt.handling {
        let unit = merchants
            .get(&row.site_id)
            .ok_or(ProductionProjectionError::State)?;
        if !seen.insert(row.order)
            || row.handled_quantity > row.feasible_quantity
            || row.used_hours > row.needed_hours
        {
            return Err(ProductionProjectionError::State);
        }
        let account = totals.entry((row.site_id, *unit)).or_default();
        account.handling_needed = add_time(account.handling_needed, row.needed_hours, 1)?;
        account.handling_used = add_time(account.handling_used, row.used_hours, 1)?;
        account.used = add_time(account.used, row.used_hours, 1)?;
    }
    Ok(())
}

/// One checked immutable lookup replaces a coefficient scan for every process: a batch's hours at the step the
/// process stands at in `state` (PER-388).
pub(in crate::production_projection) fn process_labor(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<BTreeMap<ProcessId, (Principal, u64)>, ProductionProjectionError> {
    let rows = babylon_material_circuit::technique::labour_rows(catalog, state)
        .map_err(ProductionProjectionError::of_technique)?;
    let mut coefficients: BTreeMap<_, _> = rows
        .iter()
        .map(|row| (row.process_id, (row.unit_id, row.quantity_per_batch)))
        .collect();
    if coefficients.len() != rows.len() {
        return Err(ProductionProjectionError::State);
    }
    let mut result = BTreeMap::new();
    for row in &catalog.process_outputs {
        let (unit, quantity) = coefficients
            .remove(&row.process_id)
            .ok_or(ProductionProjectionError::State)?;
        if result
            .insert(row.process_id, ((row.site_id, unit), quantity))
            .is_some()
        {
            return Err(ProductionProjectionError::State);
        }
    }
    if !coefficients.is_empty() {
        return Err(ProductionProjectionError::State);
    }
    Ok(result)
}

pub(in crate::production_projection) fn add_time(
    total: u64,
    batches: u64,
    coefficient: u64,
) -> Result<u64, ProductionProjectionError> {
    coefficient
        .checked_mul(batches)
        .and_then(|time| total.checked_add(time))
        .ok_or(ProductionProjectionError::Arithmetic)
}
