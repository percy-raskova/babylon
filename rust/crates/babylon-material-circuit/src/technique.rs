//! Mechanization on reinvestment (PER-388): the arithmetic of one process's step along its range.
//!
//! A step cuts the labour hours of a batch by `hours_cut_bps` and the workers a machine needs by
//! `workers_per_machine_cut_bps`, so each machine runs `(1 - e) / (1 - d)` of the batches it ran before. Both
//! factors are parts per billion, taken one step at a time and rounded down, and recomputed from the step each
//! time; neither is stored. Every function here is pure exact integer arithmetic and refuses overflow.

use crate::{EquipmentDefinition, LaborCoefficient, MaterialCircuitError, ProcessId};
use babylon_kernel::currency::Currency;
use std::borrow::Cow;

type Result<T> = std::result::Result<T, MaterialCircuitError>;

/// One, as a factor in parts per billion.
pub const FACTOR_ONE_PPB: u64 = 1_000_000_000;

/// One, in basis points.
const BPS_ONE: u64 = 10_000;

/// The most steps a range may have.
pub const MAX_MECHANIZATION_STEPS: u16 = 64;

/// One process's mechanization range: captured `Designed` content of the catalog's market policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct MechanizationRange {
    pub process_id: ProcessId,
    /// d: what one step cuts from the hours of a batch, over 10,000.
    pub hours_cut_bps: u16,
    /// e: what one step cuts from the workers a machine needs, over 10,000.
    pub workers_per_machine_cut_bps: u16,
    /// The last step of the range.
    pub max_steps: u16,
}

/// The step one process stands at along its range: state, sparse. A process at step 0 with nothing pending has no
/// row; `pending` is a step decided and waiting for its machines, which takes the process to `step + 1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ProcessTechnique {
    pub process_id: ProcessId,
    pub step: u16,
    pub pending: bool,
}

/// The cut in basis points, refused at 0 or at 10,000 and above.
fn cut(bps: u16) -> Result<u64> {
    let bps = u64::from(bps);
    if bps == 0 || bps >= BPS_ONE {
        return Err(MaterialCircuitError::EquipmentInvariant);
    }
    Ok(bps)
}

/// The step, refused past `MAX_MECHANIZATION_STEPS`.
fn bounded(step: u16) -> Result<u16> {
    if step > MAX_MECHANIZATION_STEPS {
        return Err(MaterialCircuitError::EquipmentInvariant);
    }
    Ok(step)
}

/// `floor(factor × numerator / denominator)`, in u128, refused when it does not fit a u64.
fn scaled(factor: u64, numerator: u64, denominator: u64) -> Result<u64> {
    if denominator == 0 {
        return Err(MaterialCircuitError::Arithmetic);
    }
    let product = u128::from(factor)
        .checked_mul(u128::from(numerator))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    u64::try_from(product / u128::from(denominator)).map_err(|_| MaterialCircuitError::Arithmetic)
}

/// The hours factor of a step in parts per billion: `hf_0 = 10^9`, `hf_k = floor(hf_{k-1} × (10000 − d) / 10000)`.
///
/// # Errors
/// Refuses a cut of 0 or of 10,000 and above, or a step past `MAX_MECHANIZATION_STEPS`.
pub fn hours_factor(range: &MechanizationRange, step: u16) -> Result<u64> {
    let d = cut(range.hours_cut_bps)?;
    (0..bounded(step)?).try_fold(FACTOR_ONE_PPB, |factor, _| {
        scaled(factor, BPS_ONE - d, BPS_ONE)
    })
}

/// The machine factor of a step in parts per billion: `mf_0 = 10^9`,
/// `mf_k = floor(mf_{k-1} × (10000 − e) / (10000 − d))`.
///
/// # Errors
/// Refuses a cut of 0 or of 10,000 and above, a step past `MAX_MECHANIZATION_STEPS`, or a factor that overflows.
pub fn machine_factor(range: &MechanizationRange, step: u16) -> Result<u64> {
    let d = cut(range.hours_cut_bps)?;
    let e = cut(range.workers_per_machine_cut_bps)?;
    (0..bounded(step)?).try_fold(FACTOR_ONE_PPB, |factor, _| {
        scaled(factor, BPS_ONE - e, BPS_ONE - d)
    })
}

/// The hours of a batch at a step: `h_k = max(1, floor(h_0 × hf_k / 10^9))`, `h_0` the catalog's
/// `quantity_per_batch`; step 0 is `h_0` itself, and a batch of no hours stays at none.
///
/// # Errors
/// Refuses what `hours_factor` refuses.
pub fn hours(range: &MechanizationRange, base: u64, step: u16) -> Result<u64> {
    if step == 0 {
        return Ok(base);
    }
    Ok(scaled(base, hours_factor(range, step)?, FACTOR_ONE_PPB)?.max(base.min(1)))
}

/// The remaining service of a cohort when the step `to` takes effect over `from`:
/// `floor(remaining × mf_to / mf_from)`, so the machine's life in periods is unchanged.
///
/// # Errors
/// Refuses what `machine_factor` refuses, or a factor of 0 at `from`.
pub fn rescale(range: &MechanizationRange, remaining: u64, from: u16, to: u16) -> Result<u64> {
    if from == to {
        return Ok(remaining);
    }
    scaled(
        remaining,
        machine_factor(range, to)?,
        machine_factor(range, from)?,
    )
}

/// Whether the step from k to k + 1 pays: `w × h_{k+1} + p / S_{k+1} < w × h_k + p / S_k`, tested without
/// division as `w × (h_k − h_{k+1}) × S_k × S_{k+1} > p × (S_k − S_{k+1})`. `hours` and `service` are [at k, at k + 1]; the
/// materials of a batch cancel. A wage of nothing or less never pays.
///
/// # Errors
/// Refuses an overflow.
pub fn step_pays(
    wage: Currency,
    price: Currency,
    hours: [u64; 2],
    service: [u64; 2],
) -> Result<bool> {
    let w = wage.micro_units();
    if w <= 0 {
        return Ok(false);
    }
    let saved = i128::from(hours[0])
        .checked_sub(i128::from(hours[1]))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let saving = w
        .checked_mul(saved)
        .and_then(|v| v.checked_mul(i128::from(service[0])))
        .and_then(|v| v.checked_mul(i128::from(service[1])))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let wear = price
        .micro_units()
        .checked_mul(
            i128::from(service[0])
                .checked_sub(i128::from(service[1]))
                .ok_or(MaterialCircuitError::Arithmetic)?,
        )
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(saving > wear)
}

/// A market policy's ranges are admitted only under its switch, each for a process with machines, each process
/// once in order, each cut above 0 and under 10,000, and each range of 1 to `MAX_MECHANIZATION_STEPS` steps.
///
/// # Errors
/// Refuses any other policy with `MarketClearingInvariant`.
pub(crate) fn validate_ranges(
    policy: &crate::MarketClearingPolicy,
    equipment: Option<&crate::ProductiveEquipment>,
) -> Result<()> {
    let ranges = &policy.mechanization;
    let bound = |row: &MechanizationRange| {
        equipment.is_some_and(|content| {
            content
                .bindings
                .binary_search_by_key(&row.process_id, |binding| binding.process_id)
                .is_ok()
        })
    };
    if (!policy.mechanize_on_reinvest && !ranges.is_empty())
        || ranges
            .windows(2)
            .any(|pair| pair[0].process_id >= pair[1].process_id)
        || ranges.iter().any(|row| {
            cut(row.hours_cut_bps).is_err()
                || cut(row.workers_per_machine_cut_bps).is_err()
                || row.max_steps == 0
                || row.max_steps > MAX_MECHANIZATION_STEPS
                || !bound(row)
        })
    {
        return Err(MaterialCircuitError::MarketClearingInvariant);
    }
    Ok(())
}

/// The canonical rows of the processes' techniques: in process order, a step of 0 with nothing pending left out.
pub(crate) fn canonicalize(rows: &mut Vec<ProcessTechnique>) {
    rows.retain(|row| row.step > 0 || row.pending);
    rows.sort_by_key(|row| row.process_id);
}

/// The range of a process under the catalog's switch, if it has one.
#[must_use]
pub fn range_of(
    catalog: &crate::MaterialCatalog,
    process: ProcessId,
) -> Option<&MechanizationRange> {
    let policy = catalog
        .market_clearing
        .as_ref()
        .filter(|policy| policy.mechanize_on_reinvest)?;
    policy
        .mechanization
        .binary_search_by_key(&process, |row| row.process_id)
        .ok()
        .map(|index| &policy.mechanization[index])
}

/// The processes' techniques of a state stand on its catalog: each process once and in order, each with a range
/// under the catalog's switch, its step within the range and a pending step short of its last.
///
/// # Errors
/// Refuses too many rows, a process twice, or any other row with `EquipmentInvariant`.
pub(crate) fn validate_techniques(
    catalog: &crate::MaterialCatalog,
    state: &crate::MaterialCircuitState,
) -> Result<()> {
    let rows = &state.capacity_reservations.equipment.techniques;
    if rows.len() > crate::MAX_MATERIAL_CIRCUIT_ROWS {
        return Err(MaterialCircuitError::RowLimit);
    }
    if rows
        .windows(2)
        .any(|pair| pair[0].process_id >= pair[1].process_id)
    {
        return Err(MaterialCircuitError::DuplicateRow);
    }
    for row in rows {
        let range =
            range_of(catalog, row.process_id).ok_or(MaterialCircuitError::EquipmentInvariant)?;
        if row.step > range.max_steps
            || (row.pending && row.step >= range.max_steps)
            || (row.step == 0 && !row.pending)
        {
            return Err(MaterialCircuitError::EquipmentInvariant);
        }
    }
    Ok(())
}

/// The step a process stands at and whether a step is pending: step 0 with nothing pending where it has no row.
#[must_use]
pub fn standing(position: &crate::EquipmentPosition, process: ProcessId) -> ProcessTechnique {
    position
        .techniques
        .binary_search_by_key(&process, |row| row.process_id)
        .map_or(
            ProcessTechnique {
                process_id: process,
                step: 0,
                pending: false,
            },
            |index| position.techniques[index],
        )
}

/// A catalog's labour row at a step of its process: its hours of a batch are `hours` at the step.
fn stepped(
    catalog: &crate::MaterialCatalog,
    row: &LaborCoefficient,
    step: u16,
) -> Result<LaborCoefficient> {
    if step == 0 {
        return Ok(row.clone());
    }
    let range =
        range_of(catalog, row.process_id).ok_or(MaterialCircuitError::EquipmentInvariant)?;
    Ok(LaborCoefficient {
        quantity_per_batch: hours(range, row.quantity_per_batch, step)?,
        ..row.clone()
    })
}

/// The labour of a batch of a process at the step it stands at in a state; `None` where the catalog has no labour
/// row for it. At step 0 it is the catalog's row.
///
/// # Errors
/// Refuses a step without a range, or what `hours` refuses.
pub fn labour(
    catalog: &crate::MaterialCatalog,
    state: &crate::MaterialCircuitState,
    process: ProcessId,
) -> Result<Option<LaborCoefficient>> {
    let rows = &catalog.labor_coefficients;
    let Ok(index) = rows.binary_search_by_key(&process, |row| row.process_id) else {
        return Ok(None);
    };
    let step = standing(&state.capacity_reservations.equipment, process).step;
    stepped(catalog, &rows[index], step).map(Some)
}

/// The catalog's labour rows at the steps a state's processes stand at, in the catalog's order: the catalog's
/// own rows, borrowed, where no process has stepped.
///
/// # Errors
/// Refuses what `labour` refuses.
pub fn labour_rows<'a>(
    catalog: &'a crate::MaterialCatalog,
    state: &crate::MaterialCircuitState,
) -> Result<Cow<'a, [LaborCoefficient]>> {
    let position = &state.capacity_reservations.equipment;
    if position.techniques.iter().all(|row| row.step == 0) {
        return Ok(Cow::Borrowed(&catalog.labor_coefficients));
    }
    catalog
        .labor_coefficients
        .iter()
        .map(|row| stepped(catalog, row, standing(position, row.process_id).step))
        .collect::<Result<Vec<_>>>()
        .map(Cow::Owned)
}

/// The rate of a process's machine at the step it stands at.
///
/// # Errors
/// Refuses a step without a range, or what `machine_factor` refuses.
pub fn rate(
    catalog: &crate::MaterialCatalog,
    position: &crate::EquipmentPosition,
    process: ProcessId,
    definition: &EquipmentDefinition,
) -> Result<MachineRate> {
    MachineRate::new(
        definition,
        range_of(catalog, process),
        standing(position, process).step,
    )
}

/// The rate a process aims its machines at: one step on from where it stands while a step is pending, else the
/// rate it stands at. The purchase target, the need of a plan and the installation target read it.
///
/// # Errors
/// Refuses what `rate` refuses.
pub fn aim(
    catalog: &crate::MaterialCatalog,
    position: &crate::EquipmentPosition,
    process: ProcessId,
    definition: &EquipmentDefinition,
) -> Result<MachineRate> {
    let row = standing(position, process);
    let step = if row.pending {
        row.step
            .checked_add(1)
            .ok_or(MaterialCircuitError::Arithmetic)?
    } else {
        row.step
    };
    MachineRate::new(definition, range_of(catalog, process), step)
}

/// Each process's batches of `period` from its installed cohorts usable by then, at the step it stands at; a
/// catalog of captured nameplates gives its rows.
///
/// # Errors
/// Refuses a missing binding, a step without a range, or an overflowing aggregate.
pub fn process_capacities(
    catalog: &crate::MaterialCatalog,
    position: &crate::EquipmentPosition,
    period: u64,
) -> Result<Vec<crate::InstalledProcessCapacity>> {
    let crate::CapacitySupply::Rolling(rows) = &catalog.capacity_policy else {
        return Ok(Vec::new());
    };
    match &rows.processes {
        crate::RollingProcessSupply::CapturedNameplate(rows) => Ok(rows.clone()),
        crate::RollingProcessSupply::Equipment(content) => {
            content.capacities_at(&position.cohorts, period, |process, definition| {
                rate(catalog, position, process, definition)
            })
        }
    }
}

/// A process's cohorts as (units, service left), a cohort not usable by `period` running nothing.
#[must_use]
pub fn usable(cohorts: &[crate::InstalledEquipmentCohort], period: u64) -> Vec<(u64, u64)> {
    cohorts
        .iter()
        .map(|cohort| {
            if cohort.usable_from_period <= period {
                (cohort.units, cohort.remaining_service_batches)
            } else {
                (0, 0)
            }
        })
        .collect()
}

/// What a machine of a process runs at its step: its batches a period and its service, scaled by the machine
/// factor. At step 0 every reading is the catalog's exactly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MachineRate {
    batches_per_unit: u64,
    service_per_unit: u64,
    factor_ppb: u64,
}

impl MachineRate {
    /// The rate of a definition's machine at a step of its process's range; without a range only step 0 is
    /// admitted.
    ///
    /// # Errors
    /// Refuses a step without a range, or what `machine_factor` refuses.
    pub fn new(
        definition: &EquipmentDefinition,
        range: Option<&MechanizationRange>,
        step: u16,
    ) -> Result<Self> {
        let factor_ppb = match range {
            Some(range) => machine_factor(range, step)?,
            None if step == 0 => FACTOR_ONE_PPB,
            None => return Err(MaterialCircuitError::EquipmentInvariant),
        };
        Ok(Self {
            batches_per_unit: definition.batches_per_unit_per_period,
            service_per_unit: definition.service_batches_per_unit,
            factor_ppb,
        })
    }

    /// The machine factor of the rate in parts per billion.
    #[must_use]
    pub const fn factor_ppb(&self) -> u64 {
        self.factor_ppb
    }

    /// Each cohort's `x_c = min(units_c × B0 × mf_k, remaining_c × 10^9)`, the cohorts given as (units, remaining).
    fn contributions(&self, cohorts: &[(u64, u64)]) -> Result<Vec<u128>> {
        cohorts
            .iter()
            .map(|&(units, remaining)| {
                let run = u128::from(units)
                    .checked_mul(u128::from(self.batches_per_unit))
                    .and_then(|v| v.checked_mul(u128::from(self.factor_ppb)))
                    .ok_or(MaterialCircuitError::Arithmetic)?;
                let left = u128::from(remaining)
                    .checked_mul(u128::from(FACTOR_ONE_PPB))
                    .ok_or(MaterialCircuitError::Arithmetic)?;
                Ok(run.min(left))
            })
            .collect()
    }

    /// Each cohort's batches of a period, in the order given: `cum_c − cum_{c−1}`, `cum_c = floor(Σ_{j≤c} x_j / 10^9)`,
    /// so the process is rounded once and not each machine. At step 0 each is min(units × B0, remaining), its
    /// product refused where it overflows a u64 as the catalog's reading refuses it.
    ///
    /// # Errors
    /// Refuses an overflow.
    pub fn shares(&self, cohorts: &[(u64, u64)]) -> Result<Vec<u64>> {
        if self.factor_ppb == FACTOR_ONE_PPB {
            return cohorts
                .iter()
                .map(|&(units, remaining)| {
                    units
                        .checked_mul(self.batches_per_unit)
                        .map(|nameplate| nameplate.min(remaining))
                        .ok_or(MaterialCircuitError::Arithmetic)
                })
                .collect();
        }
        let mut shares = Vec::with_capacity(cohorts.len());
        let (mut sum, mut before) = (0_u128, 0_u64);
        for x in self.contributions(cohorts)? {
            sum = sum.checked_add(x).ok_or(MaterialCircuitError::Arithmetic)?;
            let cum = u64::try_from(sum / u128::from(FACTOR_ONE_PPB))
                .map_err(|_| MaterialCircuitError::Arithmetic)?;
            shares.push(cum - before);
            before = cum;
        }
        Ok(shares)
    }

    /// The process's batches of a period from its cohorts, given as (units, remaining): `floor(Σ x_c / 10^9)`.
    ///
    /// # Errors
    /// Refuses an overflow.
    pub fn capacity(&self, cohorts: &[(u64, u64)]) -> Result<u64> {
        self.shares(cohorts)?
            .into_iter()
            .try_fold(0_u64, |total, share| {
                total
                    .checked_add(share)
                    .ok_or(MaterialCircuitError::Arithmetic)
            })
    }

    /// The least machines that run `batches` a period: `ceil(b × 10^9 / (B0 × mf_k))`; at step 0, `b.div_ceil(B0)`.
    ///
    /// # Errors
    /// Refuses a machine that runs nothing, or an overflow.
    pub fn units_for(&self, batches: u64) -> Result<u64> {
        let per_unit = u128::from(self.batches_per_unit)
            .checked_mul(u128::from(self.factor_ppb))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        if per_unit == 0 {
            return Err(MaterialCircuitError::EquipmentInvariant);
        }
        let wanted = u128::from(batches)
            .checked_mul(u128::from(FACTOR_ONE_PPB))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        u64::try_from(wanted.div_ceil(per_unit)).map_err(|_| MaterialCircuitError::Arithmetic)
    }

    /// The service of a new machine: `S_k = max(1, floor(S0 × mf_k / 10^9))`; at step 0, `S0`. A machine's life in
    /// periods is unchanged, so its wear per batch rises with a step.
    ///
    /// # Errors
    /// Refuses an overflow.
    pub fn service_per_unit(&self) -> Result<u64> {
        if self.factor_ppb == FACTOR_ONE_PPB {
            return Ok(self.service_per_unit);
        }
        Ok(
            scaled(self.service_per_unit, self.factor_ppb, FACTOR_ONE_PPB)?
                .max(self.service_per_unit.min(1)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EquipmentDefinitionId, GoodId, UnitId};

    fn range(d: u16, e: u16) -> MechanizationRange {
        MechanizationRange {
            process_id: ProcessId::from_bytes([1; 32]),
            hours_cut_bps: d,
            workers_per_machine_cut_bps: e,
            max_steps: MAX_MECHANIZATION_STEPS,
        }
    }

    fn machine(batches: u64, service: u64) -> EquipmentDefinition {
        EquipmentDefinition {
            id: EquipmentDefinitionId::from_bytes([2; 32]),
            equipment_good_id: GoodId::from_bytes([3; 32]),
            equipment_unit_id: UnitId::from_bytes([4; 32]),
            batches_per_unit_per_period: batches,
            service_batches_per_unit: service,
            installation_labor_unit_id: UnitId::from_bytes([5; 32]),
            installation_hours_per_unit: 1,
        }
    }

    #[test]
    fn step_zero_is_the_catalog_exactly() {
        let r = range(1_000, 2_000);
        assert_eq!(hours_factor(&r, 0), Ok(FACTOR_ONE_PPB));
        assert_eq!(machine_factor(&r, 0), Ok(FACTOR_ONE_PPB));
        for base in [0_u64, 1, 7, 40, u64::MAX] {
            assert_eq!(hours(&r, base, 0), Ok(base));
        }
        let rate = MachineRate::new(&machine(7, 300), Some(&r), 0).expect("a rate");
        assert_eq!(
            rate,
            MachineRate::new(&machine(7, 300), None, 0).expect("a rate")
        );
        let cohorts = [(3, 1_000), (2, 5), (4, 0), (1, 6)];
        assert_eq!(rate.shares(&cohorts), Ok(vec![21, 5, 0, 6]));
        assert_eq!(rate.capacity(&cohorts), Ok(32));
        for b in 0..50 {
            assert_eq!(rate.units_for(b), Ok(b.div_ceil(7)));
        }
        assert_eq!(rate.service_per_unit(), Ok(300));
        assert_eq!(rescale(&r, 123, 0, 0), Ok(123));
        assert_eq!(
            rate.shares(&[(u64::MAX, 1)]),
            Err(MaterialCircuitError::Arithmetic),
            "an overflowing nameplate is refused at step 0 as the catalog's reading refuses it"
        );
        assert_eq!(
            MachineRate::new(&machine(7, 300), None, 1),
            Err(MaterialCircuitError::EquipmentInvariant)
        );
    }

    #[test]
    fn factors_step_down_and_round_down() {
        let r = range(1_000, 2_000);
        // hf_1 = 10^9 × 9000 / 10000; hf_2 = 900_000_000 × 0.9.
        assert_eq!(hours_factor(&r, 1), Ok(900_000_000));
        assert_eq!(hours_factor(&r, 2), Ok(810_000_000));
        // mf_1 = floor(10^9 × 8000 / 9000), mf_2 = floor(888_888_888 × 8000 / 9000).
        assert_eq!(machine_factor(&r, 1), Ok(888_888_888));
        assert_eq!(machine_factor(&r, 2), Ok(790_123_456));
        let odd = range(3_333, 4_000);
        // hf_1 = floor(10^9 × 6667 / 10000) = 666_700_000; hf_2 = floor(666_700_000 × 6667 / 10000).
        assert_eq!(hours_factor(&odd, 2), Ok(444_488_890));
        let mut before = FACTOR_ONE_PPB;
        for step in 1..=MAX_MECHANIZATION_STEPS {
            let now = hours_factor(&r, step).expect("a factor");
            assert!(now < before);
            before = now;
        }
        assert_eq!(hours(&r, 40, 1), Ok(36));
        assert_eq!(hours(&r, 3, 1), Ok(2), "floor(2.7)");
        assert_eq!(hours(&r, 1, 5), Ok(1), "never under one hour");
        assert_eq!(
            hours_factor(&r, MAX_MECHANIZATION_STEPS + 1),
            Err(MaterialCircuitError::EquipmentInvariant)
        );
        assert_eq!(
            hours_factor(&range(0, 2_000), 1),
            Err(MaterialCircuitError::EquipmentInvariant)
        );
        assert_eq!(
            machine_factor(&range(1_000, 10_000), 1),
            Err(MaterialCircuitError::EquipmentInvariant)
        );
        assert_eq!(
            machine_factor(&range(9_999, 1), MAX_MECHANIZATION_STEPS),
            Err(MaterialCircuitError::Arithmetic),
            "a factor that outgrows a u64 is refused"
        );
    }

    #[test]
    fn the_hours_floor_of_a_quarter_allows_thirteen_tenth_steps() {
        let r = range(1_000, 2_000);
        let quarter = 2_500 * 100_000;
        let last = (0..=MAX_MECHANIZATION_STEPS)
            .take_while(|&k| hours_factor(&r, k).expect("a factor") >= quarter)
            .last();
        assert_eq!(last, Some(13));
        assert_eq!(hours_factor(&r, 13), Ok(254_186_582));
        assert_eq!(hours_factor(&r, 14), Ok(228_767_923));
    }

    #[test]
    fn cohort_shares_sum_to_the_process_capacity() {
        let r = range(1_000, 2_000);
        let cohorts = [(3, 1_000), (2, 5), (4, 0), (1, 6), (5, 17), (9, 1_000_000)];
        for step in 0..=13 {
            let rate = MachineRate::new(&machine(7, 300), Some(&r), step).expect("a rate");
            let shares = rate.shares(&cohorts).expect("shares");
            assert_eq!(shares.len(), cohorts.len());
            let sum: u64 = shares.iter().sum();
            assert_eq!(rate.capacity(&cohorts), Ok(sum));
            let exact: u128 = cohorts
                .iter()
                .map(|&(u, rem)| {
                    (u128::from(u) * 7 * u128::from(rate.factor_ppb()))
                        .min(u128::from(rem) * u128::from(FACTOR_ONE_PPB))
                })
                .sum();
            assert_eq!(u128::from(sum), exact / u128::from(FACTOR_ONE_PPB));
            for (share, &(_, rem)) in shares.iter().zip(&cohorts) {
                assert!(*share <= rem, "a cohort never runs past its service");
            }
        }
    }

    #[test]
    fn one_machine_of_one_batch_keeps_its_share_across_cohorts() {
        let r = range(1_000, 2_000);
        let rate = MachineRate::new(&machine(1, 50), Some(&r), 1).expect("a rate");
        // Each machine runs 0.888… batches: rounded each, three machines would run nothing.
        let cohorts = [(1, 50), (1, 50), (1, 50)];
        assert_eq!(rate.shares(&cohorts), Ok(vec![0, 1, 1]));
        assert_eq!(rate.capacity(&cohorts), Ok(2));
        assert_eq!(rate.capacity(&[(3, 150)]), Ok(2), "one cohort or three");
        assert_eq!(rate.capacity(&[(1, 50)]), Ok(0));
    }

    #[test]
    fn units_for_is_the_least_fleet_that_runs_the_plan() {
        let r = range(1_000, 2_000);
        for (batches_per_unit, step) in [(1, 1), (7, 1), (7, 4), (12, 13), (1, 13)] {
            let rate = MachineRate::new(&machine(batches_per_unit, u64::MAX), Some(&r), step)
                .expect("a rate");
            for b in 1..200 {
                let n = rate.units_for(b).expect("units");
                assert!(rate.capacity(&[(n, u64::MAX)]).expect("capacity") >= b);
                assert!(rate.capacity(&[(n - 1, u64::MAX)]).expect("capacity") < b);
            }
            assert_eq!(rate.units_for(0), Ok(0));
        }
        let rate = MachineRate::new(&machine(1, 50), Some(&r), 1).expect("a rate");
        // ceil(8 × 10^9 / 888_888_888) = 10 machines for 8 batches.
        assert_eq!(rate.units_for(8), Ok(10));
        assert_eq!(
            MachineRate::new(&machine(0, 50), Some(&r), 1)
                .expect("a rate")
                .units_for(1),
            Err(MaterialCircuitError::EquipmentInvariant)
        );
    }

    #[test]
    fn rescale_keeps_a_machine_s_life_in_periods() {
        let r = range(1_000, 2_000);
        // A machine of 10 batches a period and 1,000 batches of service lives 100 periods.
        let before = MachineRate::new(&machine(10, 1_000), Some(&r), 0).expect("a rate");
        let after = MachineRate::new(&machine(10, 1_000), Some(&r), 1).expect("a rate");
        let remaining = rescale(&r, 1_000, 0, 1).expect("rescaled");
        assert_eq!(remaining, 888);
        assert_eq!(
            after.service_per_unit(),
            Ok(remaining),
            "a new machine at the step"
        );
        // A hundred periods at the stepped rate use the rescaled service, to within the floor.
        let hundred = u128::from(after.factor_ppb()) * 10 * 100 / u128::from(FACTOR_ONE_PPB);
        assert_eq!(u128::from(remaining), hundred);
        assert_eq!(before.service_per_unit(), Ok(1_000));
        assert_eq!(
            rescale(&r, 888, 1, 2),
            Ok(789),
            "floor(888 × 790_123_456 / 888_888_888)"
        );
        assert_eq!(after.service_per_unit().map(|s| s > 0), Ok(true));
        let tiny = MachineRate::new(&machine(10, 1), Some(&r), 3).expect("a rate");
        assert_eq!(tiny.service_per_unit(), Ok(1), "never under one batch");
    }

    #[test]
    fn the_step_pays_only_when_the_next_unit_cost_is_lower() {
        let dollars = |n: i128| Currency::from_micro_units(n * 1_000_000);
        // From 10 hours and 100 batches of service to 9 hours and 50: a machine of $1,000 wears $10 a batch
        // before and $20 after; the hour saved pays when it costs more than $10.
        let (h, s) = ([10, 9], [100, 50]);
        assert_eq!(step_pays(dollars(11), dollars(1_000), h, s), Ok(true));
        assert_eq!(
            step_pays(dollars(10), dollars(1_000), h, s),
            Ok(false),
            "equal is not lower"
        );
        assert_eq!(step_pays(dollars(9), dollars(1_000), h, s), Ok(false));
        assert_eq!(
            step_pays(dollars(0), dollars(0), h, s),
            Ok(false),
            "no wage, no step"
        );
        assert_eq!(step_pays(dollars(-5), dollars(0), h, s), Ok(false));
        assert_eq!(
            step_pays(dollars(1), dollars(0), h, s),
            Ok(true),
            "a free machine"
        );
        assert_eq!(
            step_pays(
                Currency::from_micro_units(i128::MAX),
                dollars(1),
                [u64::MAX, 0],
                [u64::MAX, u64::MAX]
            ),
            Err(MaterialCircuitError::Arithmetic)
        );
    }
}
