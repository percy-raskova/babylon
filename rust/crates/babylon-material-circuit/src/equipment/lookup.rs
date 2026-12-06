//! Leaf implementation for the parent module; public paths stay on the parent.

use super::EquipmentBinding;
use super::EquipmentDefinition;
use super::ProductiveEquipment;

use crate::technique::MachineRate;
use crate::RollingProcessSupply;
use crate::{
    EquipmentPosition, InstalledEquipmentCohort, InstalledProcessCapacity, MaterialCircuitError,
    MaterialCircuitState, ProcessId,
};
use std::ops::Range;
use std::result::Result as StdResult;

pub(crate) type Result<T> = StdResult<T, MaterialCircuitError>;

/// Installed cohorts belonging to one process, in canonical order.
pub(crate) fn cohorts_for(
    cohorts: &[InstalledEquipmentCohort],
    process: ProcessId,
) -> Range<usize> {
    cohorts.partition_point(|r| r.process_id < process)
        ..cohorts.partition_point(|r| r.process_id <= process)
}

pub(crate) fn position_mut(state: &mut MaterialCircuitState) -> &mut EquipmentPosition {
    &mut state.capacity_reservations.equipment
}

pub(crate) fn position(state: &MaterialCircuitState) -> &EquipmentPosition {
    &state.capacity_reservations.equipment
}

impl ProductiveEquipment {
    pub(crate) fn definition(
        &self,
        process: ProcessId,
    ) -> Result<(&EquipmentBinding, &EquipmentDefinition)> {
        let i = self
            .bindings
            .binary_search_by_key(&process, |r| r.process_id)
            .map_err(|_| MaterialCircuitError::EquipmentInvariant)?;
        let b = &self.bindings[i];
        let i = self
            .definitions
            .binary_search_by_key(&b.definition_id, |r| r.id)
            .map_err(|_| MaterialCircuitError::EquipmentInvariant)?;
        Ok((b, &self.definitions[i]))
    }

    /// Exact gross current-period supply from installed cohorts at the catalog's technique (step 0).
    ///
    /// # Errors
    /// Refuses a missing binding or an overflowing aggregate.
    pub(crate) fn capacities(
        &self,
        cohorts: &[InstalledEquipmentCohort],
        period: u64,
    ) -> Result<Vec<InstalledProcessCapacity>> {
        self.capacities_at(cohorts, period, |_, definition| {
            MachineRate::new(definition, None, 0)
        })
    }

    /// Exact gross current-period supply from installed cohorts, each process's machines at the rate `rate`
    /// gives it (PER-388): the cohorts usable by `period` rounded once a process.
    ///
    /// # Errors
    /// Refuses a missing binding, what `rate` refuses, or an overflowing aggregate.
    pub(crate) fn capacities_at(
        &self,
        cohorts: &[InstalledEquipmentCohort],
        period: u64,
        rate: impl Fn(ProcessId, &EquipmentDefinition) -> Result<MachineRate>,
    ) -> Result<Vec<InstalledProcessCapacity>> {
        let mut rows = Vec::with_capacity(self.bindings.len());
        for binding in &self.bindings {
            let (_, definition) = self.definition(binding.process_id)?;
            let capacity =
                rate(binding.process_id, definition)?.capacity(&crate::technique::usable(
                    &cohorts[cohorts_for(cohorts, binding.process_id)],
                    period,
                ))?;
            rows.push(InstalledProcessCapacity {
                process_id: binding.process_id,
                site_id: binding.site_id,
                batches_per_period: capacity,
            });
        }
        rows.sort_by_key(|r| (r.site_id, r.process_id));
        Ok(rows)
    }
}

impl RollingProcessSupply {
    /// Exact gross current-period supply, with one captured owner, at the catalog's technique (step 0): what the
    /// opening compiles. `technique::process_capacities` reads each process at the step it stands at.
    /// # Errors
    /// Refuses missing bindings or overflowing aggregate capacity.
    pub fn capacities(
        &self,
        cohorts: &[InstalledEquipmentCohort],
        period: u64,
    ) -> Result<Vec<InstalledProcessCapacity>> {
        match self {
            Self::CapturedNameplate(rows) => Ok(rows.clone()),
            Self::Equipment(content) => content.capacities(cohorts, period),
        }
    }
}
