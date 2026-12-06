//! Mechanization on reinvestment (PER-388): where the market policy sets `mechanize_on_reinvest`, a business may
//! take its process one step along its range out of its realized surplus.
//!
//! The purchase decision considers a step for a process that stands at its equipment's bound and sold what it
//! made, is not already stepping and is short of its range's last step: the step is taken where it lowers what a
//! unit costs at the site's wage and the machine's price, and the site's surplus left pays for the machines the
//! plan needs at the step beyond those it needs now. The step is paid before the surplus reaches for more machines.
//! It is recorded pending and does not change the recipe: the purchase and installation targets aim at the step's
//! machines. At a later close, before any decision, a pending step takes effect once the process's installed
//! machines at the step run its standing plan: the step advances by one and each cohort's service is rescaled so
//! its life in periods is unchanged. The released hours leave through the plan of the next period. Every number
//! is whole.

use std::collections::BTreeMap;

use super::{EquipmentDefinition, Result};
use crate::technique::{self, MachineRate, ProcessTechnique};
use crate::{
    CircuitAccounting, EquipmentPosition, MaterialCatalog, MaterialCircuitError,
    MaterialCircuitState, ProcessId,
};
use babylon_kernel::currency::Currency;

/// Whether the catalog's market policy lets a business mechanize on reinvestment.
pub(crate) fn asked_for(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.mechanize_on_reinvest)
}

/// Each pending step whose machines run the standing plan at the step takes effect: the step advances by one,
/// the pending mark clears and each cohort of the process with service left is rescaled to the step, keeping at
/// least one batch. A step whose machines do not yet run the plan stays pending.
///
/// # Errors
/// `EquipmentInvariant` for a process without a definition or a range; `Arithmetic` on overflow.
pub(crate) fn take_effect(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
) -> Result<()> {
    if !asked_for(catalog) {
        return Ok(());
    }
    let Some(content) = catalog.equipment_content() else {
        return Ok(());
    };
    let plans: BTreeMap<ProcessId, u64> = match &state.accounting {
        CircuitAccounting::Monetary(economy) => economy
            .recurring
            .iter()
            .flat_map(|rows| rows.production.iter())
            .map(|row| (row.process_id, row.planned_batches))
            .collect(),
        CircuitAccounting::PhysicalControl => BTreeMap::new(),
    };
    let position = super::position_mut(state);
    for index in 0..position.techniques.len() {
        let row = position.techniques[index];
        if !row.pending {
            continue;
        }
        let (_, definition) = content.definition(row.process_id)?;
        let range = technique::range_of(catalog, row.process_id)
            .ok_or(MaterialCircuitError::EquipmentInvariant)?;
        let next = row
            .step
            .checked_add(1)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let span = super::cohorts_for(&position.cohorts, row.process_id);
        let rescale = |remaining: u64| -> Result<u64> {
            Ok(technique::rescale(range, remaining, row.step, next)?.max(1))
        };
        let installed = position.cohorts[span.clone()]
            .iter()
            .filter(|cohort| cohort.remaining_service_batches > 0)
            .map(|cohort| Ok((cohort.units, rescale(cohort.remaining_service_batches)?)))
            .collect::<Result<Vec<_>>>()?;
        let runs = MachineRate::new(definition, Some(range), next)?.capacity(&installed)?;
        if runs < plans.get(&row.process_id).copied().unwrap_or(0) {
            continue;
        }
        for cohort in &mut position.cohorts[span] {
            if cohort.remaining_service_batches > 0 {
                cohort.remaining_service_batches = rescale(cohort.remaining_service_batches)?;
            }
        }
        position.techniques[index] = ProcessTechnique {
            step: next,
            pending: false,
            ..row
        };
    }
    Ok(())
}

/// What the purchase decision reads of one process to consider a step.
pub(super) struct Candidate<'a> {
    pub(super) process: ProcessId,
    pub(super) definition: &'a EquipmentDefinition,
    /// The batches of its standing plan.
    pub(super) planned: u64,
    /// Whether it stands at its equipment's bound and sold what it made.
    pub(super) at_bound_and_sold: bool,
    /// The site's wage of an hour of the process's labour, if it has one.
    pub(super) wage: Option<i128>,
    /// The price the decision reckons a machine at, if there is one.
    pub(super) price: Option<Currency>,
}

/// What the step one on from where a process stands costs in machines, where the process may take it and it
/// pays: the plan's machines at the step beyond those at the step it stands at, at the machine's price. `None`
/// for a process with no range, a step pending or at its last step, one not at its bound with its output sold,
/// no wage or price, or a step that does not lower what a unit costs.
///
/// # Errors
/// `Arithmetic` on overflow; what the range's arithmetic refuses.
pub(super) fn cost_of_step(
    catalog: &MaterialCatalog,
    position: &EquipmentPosition,
    candidate: &Candidate<'_>,
) -> Result<Option<i128>> {
    let Some(range) = technique::range_of(catalog, candidate.process) else {
        return Ok(None);
    };
    let row = technique::standing(position, candidate.process);
    let (Some(wage), Some(price)) = (candidate.wage, candidate.price) else {
        return Ok(None);
    };
    if row.pending || row.step >= range.max_steps || !candidate.at_bound_and_sold {
        return Ok(None);
    }
    let Ok(labour) = catalog
        .labor_coefficients
        .binary_search_by_key(&candidate.process, |row| row.process_id)
    else {
        return Ok(None);
    };
    let base = catalog.labor_coefficients[labour].quantity_per_batch;
    let next = row
        .step
        .checked_add(1)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let now = MachineRate::new(candidate.definition, Some(range), row.step)?;
    let then = MachineRate::new(candidate.definition, Some(range), next)?;
    if !technique::step_pays(
        Currency::from_micro_units(wage),
        price,
        [
            technique::hours(range, base, row.step)?,
            technique::hours(range, base, next)?,
        ],
        [now.service_per_unit()?, then.service_per_unit()?],
    )? {
        return Ok(None);
    }
    let extra = then
        .units_for(candidate.planned)?
        .saturating_sub(now.units_for(candidate.planned)?);
    i128::from(extra)
        .checked_mul(price.micro_units().max(0))
        .map(Some)
        .ok_or(MaterialCircuitError::Arithmetic)
}

/// A step decided for a process: pending, one on from the step it stands at.
pub(super) fn record(position: &mut EquipmentPosition, process: ProcessId) {
    match position
        .techniques
        .binary_search_by_key(&process, |row| row.process_id)
    {
        Ok(index) => position.techniques[index].pending = true,
        Err(index) => position.techniques.insert(
            index,
            ProcessTechnique {
                process_id: process,
                step: 0,
                pending: true,
            },
        ),
    }
}
