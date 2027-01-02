//! Authenticate the captured target and actual position without allocating new work.
use super::{
    Definitions, MaterialCircuitState, MaterialTickReceipts, ProductionProjectionError,
    ProductiveEquipment, Result,
};
use babylon_material_circuit::{
    technique, EquipmentCohortId, EquipmentPosition, InstallationPolicy, InstallationTarget,
    InstalledEquipmentCohort, MaterialCatalog, ProcessId, Room,
};
use std::collections::BTreeMap;

type Units = BTreeMap<ProcessId, u64>;

/// The rooms the workplaces have once what was begun is counted, for the closing position to hold.
pub(super) fn validate(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    position: &EquipmentPosition,
    equipment: &ProductiveEquipment,
    receipt: &MaterialTickReceipts,
    definitions: &Definitions<'_>,
    post_wear: &BTreeMap<EquipmentCohortId, InstalledEquipmentCohort>,
) -> Result<Units> {
    let held_machines_installed = catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.equipment_from_realized_surplus);
    let plans: BTreeMap<_, _> = super::super::lifecycle::recurring(prior)
        .into_iter()
        .flat_map(|r| &r.production)
        .map(|r| (r.process_id, r.planned_batches))
        .collect();
    let mut policies: BTreeMap<_, _> = equipment
        .installation_policies
        .iter()
        .map(|r| (r.process_id, r))
        .collect();
    let installed = units(post_wear.values().map(|r| (r.process_id, r.units)))?;
    let pending = units(position.pending.iter().map(|r| (r.process_id, r.units)))?;
    let sizes = units(position.sizes.iter().map(|r| (r.process_id, r.units)))?;
    let mut started = Units::new();
    let mut continuing = Units::new();
    let mut on_sites = Units::new();
    let mut rooms = units(position.rooms.iter().map(|r| (r.process_id, r.units)))?;
    for r in &receipt.installation {
        super::add(
            if r.started {
                &mut started
            } else {
                &mut continuing
            },
            r.process_id,
            r.units,
        )?;
        if r.started
            && r.id
                == babylon_material_circuit::equipment_site_installation_id(r.period, r.process_id)
        {
            super::add(&mut on_sites, r.process_id, r.units)?;
        }
    }
    for r in &receipt.installation_decisions {
        r.validate().map_err(|_| ProductionProjectionError::State)?;
        let policy = policies
            .remove(&r.process_id)
            .ok_or(ProductionProjectionError::State)?;
        let (binding, definition) = definitions.get(r.process_id)?;
        let planned = plans.get(&r.process_id).copied();
        let target = match policy.target {
            InstallationTarget::FixedUnits(n) => n,
            // A plan's machines at the rate its process aims at: one step on while a step is pending (PER-388).
            InstallationTarget::ProductionPlan { replacement_units } => {
                let batches = planned.ok_or(ProductionProjectionError::State)?;
                if definition.batches_per_unit_per_period == 0 {
                    return Err(ProductionProjectionError::State);
                }
                technique::aim(catalog, position, r.process_id, definition)
                    .and_then(|rate| rate.units_for(batches))
                    .map_err(ProductionProjectionError::of_technique)?
                    .max(replacement_units)
            }
        }
        // Growth out of surplus (ADR463): never less than the size the business meant to have at the last close.
        .max(sizes.get(&r.process_id).copied().unwrap_or(0));
        // What wears out in the room of today is replaced beside what waits for a new site.
        let room = room(equipment, position, policy)?;
        let target = room
            .map_or(Ok(target), |room| room.held_for(target))
            .map_err(|_| ProductionProjectionError::Arithmetic)?;
        let live = installed.get(&r.process_id).copied().unwrap_or(0);
        let work_in_progress = pending.get(&r.process_id).copied().unwrap_or(0);
        let position = live
            .checked_add(work_in_progress)
            .ok_or(ProductionProjectionError::Arithmetic)?;
        if r.period != prior.period
            || r.site_id != binding.site_id
            || r.captured_plan_batches != planned.unwrap_or(0)
            // Under equipment from realized surplus a target may stand above the plan's by the machines held.
            || r.target_units < target
            || (r.target_units > target && !held_machines_installed)
            || r.installed_units != live
            || r.pending_units != work_in_progress
            || r.requested_units != target.saturating_sub(position)
            || r.started_units != started.remove(&r.process_id).unwrap_or(0)
            || r.started_units > policy.maximum_started_units_per_period
            || r.pending_units != continuing.remove(&r.process_id).unwrap_or(0)
        {
            return Err(ProductionProjectionError::State);
        }
        let past = room.map_or(0, |room| {
            room.past(position.saturating_sub(room.building), r.started_units)
        });
        if past != on_sites.remove(&r.process_id).unwrap_or(0) {
            return Err(ProductionProjectionError::State);
        }
        if let Some(room) = room.filter(|_| past > 0) {
            rooms.insert(r.process_id, room.whole().saturating_add(past));
        }
    }
    if !on_sites.is_empty() {
        return Err(ProductionProjectionError::State);
    }
    if !policies.is_empty() || !started.is_empty() || !continuing.is_empty() {
        return Err(ProductionProjectionError::State);
    }
    Ok(rooms)
}
/// The room a workplace has for the machines of a process, where it builds sites for more.
pub(super) fn room(
    equipment: &ProductiveEquipment,
    position: &EquipmentPosition,
    policy: &InstallationPolicy,
) -> Result<Option<Room>> {
    let opening = match policy.target {
        InstallationTarget::FixedUnits(units) => units,
        InstallationTarget::ProductionPlan { replacement_units } => replacement_units,
    };
    Room::of(equipment, position, policy.process_id, opening)
        .map_err(|_| ProductionProjectionError::Arithmetic)
}
fn units(rows: impl Iterator<Item = (ProcessId, u64)>) -> Result<Units> {
    let mut result = Units::new();
    for (key, quantity) in rows {
        super::add(&mut result, key, quantity)?;
    }
    Ok(result)
}
