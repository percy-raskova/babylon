//! Transient installation eligibility; physical stock and sale principals stay authoritative.
use super::InstallationDecisionReceipt;
use super::InstallationPolicy;
use super::InstallationTarget;
use super::ProductiveEquipment;
use super::Result;
use super::Room;
use crate::inventory::InventoryLedger;
use crate::ProcessId;
use crate::{
    CircuitAccounting, EquipmentPosition, MaterialCatalog, MaterialCircuitError,
    MaterialCircuitState,
};

/// A temporary eligibility mask, not a stock reservation or another durable owner.
/// Uncovered pledges remain available to mask prospective inbound units too.
pub(super) fn protect_sales(available: &mut InventoryLedger, pledges: &mut InventoryLedger) {
    for (key, pledged) in pledges {
        if let Some(quantity) = available.get_mut(key) {
            let covered = (*quantity).min(*pledged);
            *quantity -= covered;
            *pledged -= covered;
        }
    }
}

pub(super) fn eligible_inventory(state: &MaterialCircuitState) -> Result<InventoryLedger> {
    let mut available = state
        .inventory
        .iter()
        .map(|r| ((r.site_id, r.good_id, r.unit_id), r.quantity))
        .collect();
    protect_sales(
        &mut available,
        &mut crate::clearing::sale_commitments(state)?,
    );
    Ok(available)
}

pub(super) fn planned_batches(state: &MaterialCircuitState, process: ProcessId) -> Option<u64> {
    let CircuitAccounting::Monetary(m) = &state.accounting else {
        return None;
    };
    let rows = &m.recurring.as_ref()?.production;
    rows.binary_search_by_key(&process, |r| r.process_id)
        .ok()
        .map(|i| rows[i].planned_batches)
}

/// The room of the process an installation policy is of, where it builds sites.
pub(super) fn room(
    content: &ProductiveEquipment,
    position: &EquipmentPosition,
    p: &InstallationPolicy,
) -> Result<Option<Room>> {
    let opening = match p.target {
        InstallationTarget::FixedUnits(units) => units,
        InstallationTarget::ProductionPlan { replacement_units } => replacement_units,
    };
    Room::of(content, position, p.process_id, opening)
}

pub(super) fn decision(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    content: &ProductiveEquipment,
    position: &EquipmentPosition,
    p: &InstallationPolicy,
) -> Result<InstallationDecisionReceipt> {
    let (binding, definition) = content.definition(p.process_id)?;
    let planned = planned_batches(state, p.process_id);
    let target = match p.target {
        InstallationTarget::FixedUnits(units) => units,
        // A plan's machines at the rate its process aims at: one step on while a step is pending (PER-388).
        InstallationTarget::ProductionPlan { replacement_units } => {
            let planned = planned.ok_or(MaterialCircuitError::EquipmentInvariant)?;
            crate::technique::aim(catalog, position, p.process_id, definition)?
                .units_for(planned)?
                .max(replacement_units)
        }
    };
    let installed = position.cohorts[super::cohorts_for(&position.cohorts, p.process_id)]
        .iter()
        .filter(|r| r.remaining_service_batches > 0)
        .try_fold(0_u64, |n, r| {
            n.checked_add(r.units)
                .ok_or(MaterialCircuitError::Arithmetic)
        })?;
    let lo = position
        .pending
        .partition_point(|r| r.process_id < p.process_id);
    let hi = position
        .pending
        .partition_point(|r| r.process_id <= p.process_id);
    let pending = position.pending[lo..hi].iter().try_fold(0_u64, |n, r| {
        n.checked_add(r.units)
            .ok_or(MaterialCircuitError::Arithmetic)
    })?;
    // While a site is built, what wears out in the room of today is replaced beside it.
    let target = super::site::held_for(room(content, position, p)?, target)?;
    let position = installed
        .checked_add(pending)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(InstallationDecisionReceipt {
        period: state.period,
        process_id: p.process_id,
        site_id: binding.site_id,
        captured_plan_batches: planned.unwrap_or(0),
        target_units: target,
        installed_units: installed,
        pending_units: pending,
        requested_units: target.saturating_sub(position),
        started_units: 0,
    })
}
