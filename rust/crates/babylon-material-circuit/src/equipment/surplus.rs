//! Equipment from realized surplus (PER-379, accumulation): what the purchase decision and the installation
//! decision share of the rule.
//!
//! A market policy that sets `equipment_from_realized_surplus` lets a process whose plan stands at what its
//! installed equipment runs aim at more machines than that plan needs. The purchase decision adds the machines
//! the site's net income of the closed period pays for. The installation decision, which reads no income,
//! installs the machines such a process's site holds beyond what its plans ask, where the site does not sell
//! that machine. Every number is whole.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    InstallationDecisionReceipt, InstallationTarget, InstalledEquipmentCohort, ProductiveEquipment,
    Result,
};
use crate::inventory::InventoryLedger;
use crate::technique::MachineRate;
use crate::{
    CircuitAccounting, EquipmentPosition, GoodId, MaterialCatalog, MaterialCircuitError,
    MaterialCircuitState, ProcessId, SiteId, UnitId,
};

/// Whether the catalog's market policy lets a process aim past its plan from realized surplus.
pub(crate) fn asked_for(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.equipment_from_realized_surplus)
}

/// The batches a process's installed cohorts run in a period at `rate`: each cohort's nameplate, or the service
/// it has left where that is less, the process rounded once (PER-388).
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn runs(
    cohorts: &[InstalledEquipmentCohort],
    process: ProcessId,
    rate: &MachineRate,
) -> Result<u64> {
    let rows: Vec<(u64, u64)> = cohorts[super::cohorts_for(cohorts, process)]
        .iter()
        .map(|cohort| (cohort.units, cohort.remaining_service_batches))
        .collect();
    rate.capacity(&rows)
}

/// Whether a plan stands at the bound its installed equipment sets: some batches, and no fewer than the
/// equipment runs.
pub(super) const fn at_bound(planned: u64, capacity: u64) -> bool {
    planned > 0 && planned >= capacity
}

/// One installation decision with `extra` machines more: its target is at least what it holds, and then
/// `extra` beyond.
fn raised(decision: &mut InstallationDecisionReceipt, extra: u64) -> Result<()> {
    let held = decision
        .installed_units
        .checked_add(decision.pending_units)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    decision.target_units = decision
        .target_units
        .max(held)
        .checked_add(extra)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    decision.requested_units = decision.target_units - held;
    Ok(())
}

/// The installation decisions with the machines held beyond the plans: at a site that posts no price for a
/// machine, the units of it that may be installed and that no decision asks for go to the site's processes
/// whose plan stands at the bound, in the order of the policies, the first taking all.
///
/// # Errors
/// `EquipmentInvariant` for a process without a definition; `Arithmetic` on overflow.
pub(super) fn install_held(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    content: &ProductiveEquipment,
    position: &EquipmentPosition,
    eligible: &InventoryLedger,
    decisions: &mut [InstallationDecisionReceipt],
) -> Result<()> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Ok(());
    };
    let sold: BTreeSet<(SiteId, GoodId, UnitId)> = economy
        .recurring
        .iter()
        .flat_map(|rows| rows.offers.iter())
        .map(|row| (row.site_id, row.good_id, row.unit_id))
        .collect();
    let mut left = BTreeMap::<(SiteId, GoodId, UnitId), u64>::new();
    for decision in decisions.iter() {
        let (binding, definition) = content.definition(decision.process_id)?;
        let key = (
            binding.site_id,
            definition.equipment_good_id,
            definition.equipment_unit_id,
        );
        if sold.contains(&key) {
            continue;
        }
        let units = left
            .entry(key)
            .or_insert_with(|| eligible.get(&key).copied().unwrap_or(0));
        *units = units.saturating_sub(decision.requested_units);
    }
    for (policy, decision) in content.installation_policies.iter().zip(decisions) {
        let (binding, definition) = content.definition(policy.process_id)?;
        let key = (
            binding.site_id,
            definition.equipment_good_id,
            definition.equipment_unit_id,
        );
        let Some(units) = left.get_mut(&key) else {
            continue;
        };
        let capacity = runs(
            &position.cohorts,
            policy.process_id,
            &crate::technique::rate(catalog, position, policy.process_id, definition)?,
        )?;
        if *units == 0
            || !matches!(policy.target, InstallationTarget::ProductionPlan { .. })
            || !at_bound(decision.captured_plan_batches, capacity)
        {
            continue;
        }
        raised(decision, std::mem::take(units))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{at_bound, raised, runs};
    use crate::technique::MachineRate;
    use crate::{
        EquipmentCohortId, EquipmentDefinition, EquipmentDefinitionId, GoodId,
        InstallationDecisionReceipt, InstalledEquipmentCohort, ProcessId, SiteId, UnitId,
    };

    /// The rate at step 0 of a machine of `batches` a period.
    fn rate(batches: u64) -> MachineRate {
        let definition = EquipmentDefinition {
            id: EquipmentDefinitionId::from_bytes([1; 32]),
            equipment_good_id: GoodId::from_bytes([1; 32]),
            equipment_unit_id: UnitId::from_bytes([1; 32]),
            batches_per_unit_per_period: batches,
            service_batches_per_unit: 300,
            installation_labor_unit_id: UnitId::from_bytes([2; 32]),
            installation_hours_per_unit: 1,
        };
        MachineRate::new(&definition, None, 0).expect("a rate")
    }

    fn cohort(units: u64, remaining_service_batches: u64) -> InstalledEquipmentCohort {
        InstalledEquipmentCohort {
            id: EquipmentCohortId::from_bytes([3; 32]),
            process_id: ProcessId::from_bytes([1; 32]),
            units,
            usable_from_period: 1,
            remaining_service_batches,
        }
    }

    fn decision(target: u64, installed: u64, pending: u64) -> InstallationDecisionReceipt {
        InstallationDecisionReceipt {
            period: 1,
            process_id: ProcessId::from_bytes([1; 32]),
            site_id: SiteId::from_bytes([2; 32]),
            captured_plan_batches: 4,
            target_units: target,
            installed_units: installed,
            pending_units: pending,
            requested_units: target.saturating_sub(installed + pending),
            started_units: 0,
        }
    }

    #[test]
    fn cohorts_run_their_nameplate_or_the_service_left() {
        let cohorts = [cohort(2, 100), cohort(3, 4)];
        // Two machines at five batches run ten; three worn ones have four batches left.
        assert_eq!(
            runs(&cohorts, ProcessId::from_bytes([1; 32]), &rate(5)),
            Ok(14)
        );
        assert_eq!(
            runs(&cohorts, ProcessId::from_bytes([9; 32]), &rate(5)),
            Ok(0)
        );
    }

    #[test]
    fn a_plan_at_or_past_what_the_equipment_runs_is_at_the_bound() {
        assert!(at_bound(10, 10));
        assert!(at_bound(11, 10));
        assert!(!at_bound(9, 10));
        assert!(!at_bound(0, 0));
    }

    #[test]
    fn held_machines_raise_a_target_that_was_asking_for_some() {
        let mut row = decision(3, 2, 0);
        raised(&mut row, 2).expect("raised");
        assert_eq!((row.target_units, row.requested_units), (5, 3));
        row.validate().expect("a valid decision");
    }

    #[test]
    fn held_machines_raise_a_target_under_what_is_held() {
        // The plan needs two and three are installed with one pending: the two held go on top of the four.
        let mut row = decision(2, 3, 1);
        raised(&mut row, 2).expect("raised");
        assert_eq!((row.target_units, row.requested_units), (6, 2));
        row.validate().expect("a valid decision");
    }
}
