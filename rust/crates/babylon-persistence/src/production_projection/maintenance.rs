//! Exact maintenance identities and completed accounts from authenticated registers.
use super::ProductionProjectionError;
use crate::production_observation::{CompletedProductionMaintenance, ProductionMaintenanceAccount};

use super::metadata::Metadata;
use crate::michigan_economy;
use babylon_material_circuit::{
    MaintenanceBinding, MaintenanceReceipt, MaterialCatalog, MaterialCircuitState,
};
use babylon_tick::material_world::MaterialTickReceipts;
use std::result::Result as StdResult;
type Result<T> = StdResult<T, ProductionProjectionError>;

pub(super) fn project_maintenance(
    metadata: &Metadata<'_>,
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    opening: Option<&MaterialCircuitState>,
    receipt: Option<&MaterialTickReceipts>,
) -> Result<Option<ProductionMaintenanceAccount>> {
    let done = completed(catalog, state, opening, receipt)?;
    let captured = metadata.opening().maintenance.as_ref().map(|r| &r.binding);
    if catalog.maintenance_binding.as_ref() != captured {
        return Err(ProductionProjectionError::Content);
    }
    let Some(binding) = captured else {
        return Ok(None);
    };
    let provider = metadata.site(binding.provider_site_id)?;
    let (consumer, _, recipe) = metadata
        .processes
        .get(&binding.consumer_process_id)
        .ok_or(ProductionProjectionError::Content)?;
    let spare = metadata.good(binding.spare_good_id, binding.spare_unit_id)?;
    let output = catalog
        .process_outputs
        .iter()
        .find(|r| r.process_id == binding.consumer_process_id)
        .ok_or(ProductionProjectionError::State)?;
    if (
        output.site_id,
        output.good_id,
        output.unit_id,
        output.quantity_per_batch,
    ) != (
        consumer.site_id,
        recipe.output.good_id,
        recipe.output.unit_id,
        recipe.output.quantity,
    ) {
        return Err(ProductionProjectionError::Content);
    }
    let good = metadata.good(output.good_id, output.unit_id)?;
    let service = state
        .maintenance_service
        .ok_or(ProductionProjectionError::State)?;
    service
        .available_batches
        .checked_mul(output.quantity_per_batch)
        .ok_or(ProductionProjectionError::Arithmetic)?;
    Ok(Some(ProductionMaintenanceAccount {
        provider_site_id: michigan_economy::digest_hex(&provider.site_id.as_bytes()),
        consumer_site_id: michigan_economy::digest_hex(&consumer.site_id.as_bytes()),
        consumer_process_id: michigan_economy::digest_hex(&binding.consumer_process_id.as_bytes()),
        spare_good_id: michigan_economy::digest_hex(&spare.good_id.as_bytes()),
        spare_unit_id: michigan_economy::digest_hex(&spare.unit_id.as_bytes()),
        spare_good: spare.label.clone(),
        spare_unit: spare.unit_label.clone(),
        labor_unit_id: michigan_economy::digest_hex(&binding.labor_unit_id.as_bytes()),
        labor_unit: "labor-hours".into(),
        output_good_id: michigan_economy::digest_hex(&good.good_id.as_bytes()),
        output_unit_id: michigan_economy::digest_hex(&good.unit_id.as_bytes()),
        output_good: good.label.clone(),
        output_unit: good.unit_label.clone(),
        output_per_batch: output.quantity_per_batch,
        spare_units_per_job: binding.spare_units_per_job,
        labor_units_per_job: binding.labor_units_per_job,
        enabled_batches_per_job: binding.enabled_batches_per_job,
        maximum_jobs_per_period: binding.maximum_jobs_per_period,
        next_service_period: service.period,
        next_service_batches: service.available_batches,
        completed: done.map(completed_account),
    }))
}

/// Refuse omitted completed accounts and mismatched binding/period/quantity identities.
/// This checks receipt algebra; the circuit remains the only transition authority.
pub(super) fn completed<'a>(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    opening: Option<&MaterialCircuitState>,
    receipt: Option<&'a MaterialTickReceipts>,
) -> Result<Option<&'a MaintenanceReceipt>> {
    let Some(binding) = &catalog.maintenance_binding else {
        if state.maintenance_service.is_some()
            || receipt.is_some_and(|receipt| receipt.maintenance.is_some())
        {
            return Err(ProductionProjectionError::State);
        }
        return Ok(None);
    };
    let service = state
        .maintenance_service
        .ok_or(ProductionProjectionError::State)?;
    if service.period != state.period {
        return Err(ProductionProjectionError::State);
    }
    let (prior, receipt) = match (opening, receipt) {
        (None, None) if state.period == 1 => return Ok(None),
        (Some(prior), Some(receipt))
            if prior.period.checked_add(1) == Some(state.period)
                && receipt.resolve_tick == prior.period =>
        {
            (prior, receipt)
        }
        _ => return Err(ProductionProjectionError::History),
    };
    let done = receipt
        .maintenance
        .as_ref()
        .ok_or(ProductionProjectionError::History)?;
    let opening_service = prior
        .maintenance_service
        .ok_or(ProductionProjectionError::State)?;
    if &done.binding != binding
        || done.period != prior.period
        || opening_service.period != prior.period
        || done.opening_service_batches != opening_service.available_batches
        || done.next_service != service
    {
        return Err(ProductionProjectionError::State);
    }
    check_inputs(catalog, prior, receipt, binding, done)?;
    check_quantities(binding, done)?;
    Ok(Some(done))
}

fn check_inputs(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    receipt: &MaterialTickReceipts,
    binding: &MaintenanceBinding,
    done: &MaintenanceReceipt,
) -> Result<()> {
    let stocks = prior
        .inventory
        .iter()
        .filter(|row| {
            row.site_id == binding.provider_site_id
                && row.good_id == binding.spare_good_id
                && row.unit_id == binding.spare_unit_id
        })
        .collect::<Vec<_>>();
    let labor = prior
        .labor
        .iter()
        .filter(|row| {
            row.site_id == binding.provider_site_id
                && row.unit_id == binding.labor_unit_id
                && row.period == prior.period
        })
        .collect::<Vec<_>>();
    if stocks.len() > 1 || labor.len() > 1 {
        return Err(ProductionProjectionError::State);
    }
    let mut arrived = 0_u64;
    for row in &receipt.arrivals {
        let order = prior
            .orders
            .iter()
            .find(|order| order.order_id == row.order_id)
            .ok_or(ProductionProjectionError::State)?;
        if order.buyer_site_id == binding.provider_site_id
            && order.good_id == binding.spare_good_id
            && order.unit_id == binding.spare_unit_id
        {
            arrived = arrived
                .checked_add(row.quantity)
                .ok_or(ProductionProjectionError::Arithmetic)?;
        }
    }
    let production = receipt
        .production
        .iter()
        .filter(|row| row.process_id == binding.consumer_process_id)
        .collect::<Vec<_>>();
    if production.len() > 1
        || done.opening_spare_parts != stocks.first().map_or(0, |row| row.quantity)
        || done.arrived_spare_parts != arrived
        || done.available_labor_hours
            != maintenance_hours(
                catalog,
                prior,
                receipt,
                binding,
                labor.first().map_or(0, |row| row.available),
            )?
        || done.consumed_service_batches != production.first().map_or(0, |row| row.produced_batches)
    {
        return Err(ProductionProjectionError::State);
    }
    Ok(())
}

fn maintenance_hours(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    receipt: &MaterialTickReceipts,
    binding: &MaintenanceBinding,
    available: u64,
) -> Result<u64> {
    if matches!(
        prior.accounting,
        babylon_material_circuit::CircuitAccounting::PhysicalControl
    ) {
        return Ok(available);
    }
    // Full-time organizers and strikers stay on the rolls but cannot supply these hours.
    let available = available
        .checked_sub(
            super::labor::absences(prior, receipt)?
                .by_unit
                .get(&(binding.provider_site_id, binding.labor_unit_id))
                .copied()
                .unwrap_or(0),
        )
        .ok_or(ProductionProjectionError::State)?;
    let mut rows = receipt.labor_use.iter().filter(|row| {
        row.site_id == binding.provider_site_id && row.unit_id == binding.labor_unit_id
    });
    let Some(row) = rows.next() else {
        if available == 0
            && matches!(&prior.accounting, babylon_material_circuit::CircuitAccounting::Monetary(economy) if !economy.employment.iter().any(|term|term.site_id==binding.provider_site_id && term.unit_id==binding.labor_unit_id))
        {
            return Ok(0);
        }
        return Err(ProductionProjectionError::State);
    };
    let attended = row
        .funded_hours
        .checked_add(row.non_wage_hours)
        .ok_or(ProductionProjectionError::Arithmetic)?;
    if rows.next().is_some() || row.available_hours != available || attended > available {
        return Err(ProductionProjectionError::State);
    }
    let mut productive = 0_u64;
    for work in receipt
        .production
        .iter()
        .filter(|work| work.site_id == binding.provider_site_id)
    {
        // A batch's hours at the step the process stood at through the period (PER-388).
        let coefficient =
            babylon_material_circuit::technique::labour(catalog, prior, work.process_id)
                .map_err(ProductionProjectionError::of_technique)?
                .ok_or(ProductionProjectionError::State)?;
        if coefficient.unit_id == binding.labor_unit_id {
            productive = work
                .produced_batches
                .checked_mul(coefficient.quantity_per_batch)
                .and_then(|hours| productive.checked_add(hours))
                .ok_or(ProductionProjectionError::Arithmetic)?;
        }
    }
    attended
        .checked_sub(productive)
        .ok_or(ProductionProjectionError::State)
}

fn check_quantities(binding: &MaintenanceBinding, done: &MaintenanceReceipt) -> Result<()> {
    if binding.spare_units_per_job == 0
        || binding.labor_units_per_job == 0
        || binding.enabled_batches_per_job == 0
    {
        return Err(ProductionProjectionError::State);
    }
    let jobs = done.prospective_batches / binding.enabled_batches_per_job
        + u64::from(
            !done
                .prospective_batches
                .is_multiple_of(binding.enabled_batches_per_job),
        );
    let feasible = jobs
        .min(binding.maximum_jobs_per_period)
        .min(done.available_spare_parts / binding.spare_units_per_job)
        .min(done.available_labor_hours / binding.labor_units_per_job);
    if done.requested_jobs != jobs
        || done.completed_jobs != feasible
        || done
            .opening_spare_parts
            .checked_add(done.arrived_spare_parts)
            != Some(done.available_spare_parts)
        || done
            .consumed_service_batches
            .checked_add(done.expired_service_batches)
            != Some(done.opening_service_batches)
        || done.completed_jobs.checked_mul(binding.spare_units_per_job)
            != Some(done.consumed_spare_parts)
        || done.completed_jobs.checked_mul(binding.labor_units_per_job)
            != Some(done.consumed_labor_hours)
        || done
            .completed_jobs
            .checked_mul(binding.enabled_batches_per_job)
            != Some(done.next_service.available_batches)
    {
        return Err(ProductionProjectionError::State);
    }
    Ok(())
}

fn completed_account(done: &MaintenanceReceipt) -> CompletedProductionMaintenance {
    CompletedProductionMaintenance {
        period: done.period,
        opening_service_batches: done.opening_service_batches,
        consumed_service_batches: done.consumed_service_batches,
        expired_service_batches: done.expired_service_batches,
        prospective_batches: done.prospective_batches,
        requested_jobs: done.requested_jobs,
        opening_spare_parts: done.opening_spare_parts,
        arrived_spare_parts: done.arrived_spare_parts,
        available_spare_parts: done.available_spare_parts,
        available_labor_hours: done.available_labor_hours,
        completed_jobs: done.completed_jobs,
        consumed_spare_parts: done.consumed_spare_parts,
        consumed_labor_hours: done.consumed_labor_hours,
    }
}
