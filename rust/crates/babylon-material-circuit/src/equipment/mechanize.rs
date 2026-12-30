//! Mechanization on reinvestment (PER-388): where the market policy sets `mechanize_on_reinvest`, a business may
//! take its process one step along its range out of its realized surplus.
//!
//! The purchase decision considers a step for each process with a range that is not already stepping, is short
//! of its range's last step and stands under the steps its industry has opened, whether or not it stands at its
//! equipment's bound. The step's machine factor is worked out from the site's wage and the machine's price so the
//! step cuts what a unit costs by the range's cost cut (`technique::next_machine_factor`); it is taken where it
//! still pays (`technique::step_pays`) and the site's surplus left pays for the machines the plan needs at the step
//! beyond those the process holds installed. The step is paid before the surplus reaches for more machines.
//! It is recorded pending with its factor and does not change the recipe: the purchase and installation targets
//! aim at the step's machines. At a later close, before any decision, a pending step takes effect once the
//! process's installed machines at the step run its standing plan: the step advances by one, its factor becomes
//! the process's, and each cohort's service is rescaled so its life in periods is unchanged. The released hours
//! leave through the plan of the next period. Every number is whole.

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
        if technique::range_of(catalog, row.process_id).is_none() {
            return Err(MaterialCircuitError::EquipmentInvariant);
        }
        let (from, to) = (row.machine_factor_ppb, row.pending_machine_factor_ppb);
        let next = row
            .step
            .checked_add(1)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let span = super::cohorts_for(&position.cohorts, row.process_id);
        let rescale =
            |remaining: u64| -> Result<u64> { Ok(technique::rescale(remaining, from, to)?.max(1)) };
        let installed = position.cohorts[span.clone()]
            .iter()
            .filter(|cohort| cohort.remaining_service_batches > 0)
            .map(|cohort| Ok((cohort.units, rescale(cohort.remaining_service_batches)?)))
            .collect::<Result<Vec<_>>>()?;
        let runs = MachineRate::new(definition, to)?.capacity(&installed)?;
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
            machine_factor_ppb: to,
            pending_machine_factor_ppb: 0,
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
    /// The machines it holds installed with service left.
    pub(super) installed: u64,
    /// The site's wage of an hour of the process's labour, if it has one.
    pub(super) wage: Option<i128>,
    /// The price the decision reckons a machine at, if there is one.
    pub(super) price: Option<Currency>,
    /// The turns the money of a batch is out, in ten-thousandths.
    pub(super) turnover: i128,
}

/// A step a process may take.
pub(super) struct Step {
    /// Its cumulative machine factor.
    pub(super) factor_ppb: u64,
    /// What it costs in machines.
    pub(super) cost: i128,
    /// What the money it ties up earns a year, in basis points (ADR463).
    pub(super) yearly_bps: i128,
}

/// The step one on from where a process stands, where the process may take it and it pays: its cumulative machine
/// factor, worked out from the site's wage and the machine's price, and what it costs in machines, those the plan
/// needs at the step beyond those the process holds installed, at the machine's price. A business with idle
/// machines that run the plan at the step buys none. `None` for a process with no range, a step pending or at its
/// last step, a step its industry has not opened, no labour row, wage or price, a step whose factor cannot be
/// worked out, or one that does not lower what a unit costs.
///
/// # Errors
/// `Arithmetic` on overflow; what the range's arithmetic refuses.
pub(super) fn step_of(
    catalog: &MaterialCatalog,
    position: &EquipmentPosition,
    candidate: &Candidate<'_>,
) -> Result<Option<Step>> {
    let Some(range) = technique::range_of(catalog, candidate.process) else {
        return Ok(None);
    };
    let row = technique::standing(position, candidate.process);
    let (Some(wage), Some(price)) = (candidate.wage, candidate.price) else {
        return Ok(None);
    };
    if row.pending
        || row.step >= range.max_steps
        || row.step >= technique::frontier(position, candidate.definition.id).open_steps
    {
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
    let ground = crate::ground::factor(position, candidate.process);
    let stands = |step| {
        crate::ground::hours(
            technique::hours(range, base, step)?,
            ground,
            candidate.process,
        )
    };
    let hours = [stands(row.step)?, stands(next)?];
    let wage = Currency::from_micro_units(wage);
    let Some(factor) = technique::next_machine_factor(
        range,
        &technique::StepReckoning {
            hours,
            service: candidate.definition.service_batches_per_unit,
            factor_ppb: row.machine_factor_ppb,
            wage,
            price,
        },
    )?
    else {
        return Ok(None);
    };
    let now = MachineRate::new(candidate.definition, row.machine_factor_ppb)?;
    let then = MachineRate::new(candidate.definition, factor)?;
    let service = [now.service_per_unit()?, then.service_per_unit()?];
    if !technique::step_pays(wage, price, hours, service)? {
        return Ok(None);
    }
    let life = i128::from(
        candidate.definition.service_batches_per_unit
            / candidate.definition.batches_per_unit_per_period.max(1),
    );
    let yearly_bps =
        technique::step_yearly_return_bps(wage, price, hours, service, (life, candidate.turnover))?;
    let extra = then
        .units_for(candidate.planned)?
        .saturating_sub(candidate.installed);
    i128::from(extra)
        .checked_mul(price.micro_units().max(0))
        .map(|cost| {
            Some(Step {
                factor_ppb: factor,
                cost,
                yearly_bps,
            })
        })
        .ok_or(MaterialCircuitError::Arithmetic)
}

/// A step decided for a process: pending at the cumulative machine factor `factor`, one on from the step it stands
/// at.
pub(super) fn record(position: &mut EquipmentPosition, process: ProcessId, factor: u64) {
    match position
        .techniques
        .binary_search_by_key(&process, |row| row.process_id)
    {
        Ok(index) => {
            let row = &mut position.techniques[index];
            row.pending = true;
            row.pending_machine_factor_ppb = factor;
        }
        Err(index) => position.techniques.insert(
            index,
            ProcessTechnique {
                process_id: process,
                step: 0,
                pending: true,
                machine_factor_ppb: technique::FACTOR_ONE_PPB,
                pending_machine_factor_ppb: factor,
            },
        ),
    }
}
