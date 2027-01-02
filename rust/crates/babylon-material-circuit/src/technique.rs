//! Mechanization on reinvestment (PER-388): the arithmetic of one process's step along its range.
//!
//! A step cuts the labour hours of a batch by `hours_cut_bps` (d) and is set, when a business decides it, to cut
//! what a unit costs it at today's wage and machine price by `cost_cut_bps` (g): the step's machine factor, the
//! batches a machine runs after it over those it ran before, is worked out from the business's own prices at that
//! moment. Low wages give a mild step, high wages a heavy one. The hours factor is recomputed from the step; the
//! machine factor, which differs by step and business, is stored with the process's row. A process's industry, its
//! equipment definition, opens its next step only after it has built enough machines. Every function here is pure
//! exact integer arithmetic and refuses overflow.

use crate::{
    CapacitySupply, EquipmentDefinition, EquipmentDefinitionId, EquipmentPosition,
    InstalledEquipmentCohort, InstalledProcessCapacity, LaborCoefficient, MarketClearingPolicy,
    MaterialCatalog, MaterialCircuitError, MaterialCircuitState, ProcessId, ProductiveEquipment,
    RollingProcessSupply,
};
use babylon_kernel::currency::Currency;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::result::Result as StdResult;

type Result<T> = StdResult<T, MaterialCircuitError>;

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
    /// g: what one step cuts from what a unit costs at the prices of the moment it is decided, over 10,000; under d.
    pub cost_cut_bps: u16,
    /// The last step of the range.
    pub max_steps: u16,
}

/// One industry's terms: the machines of one equipment definition. `opening_units` is the industry's installed
/// fleet at the opening; it opens its next step each time it has built `unlock_share_bps` of that fleet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct MechanizationIndustry {
    pub definition_id: EquipmentDefinitionId,
    pub opening_units: u64,
    pub unlock_share_bps: u16,
}

/// The step one process stands at along its range: state, sparse. A process at step 0 with nothing pending has no
/// row. `machine_factor_ppb` is the cumulative machine factor of the step it stands at (10^9 at step 0);
/// `pending` is a step decided and waiting for its machines, which takes the process to `step + 1` at the
/// cumulative factor `pending_machine_factor_ppb` (0 where nothing is pending).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ProcessTechnique {
    pub process_id: ProcessId,
    pub step: u16,
    pub pending: bool,
    pub machine_factor_ppb: u64,
    pub pending_machine_factor_ppb: u64,
}

/// How far one industry has opened its range: state, sparse. A business of the industry may consider the step from
/// k to k + 1 only where k is under `open_steps`. `built_since_open` counts the machines the industry finished
/// installing since it last opened a step. An industry with no step open and nothing built has no row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct IndustryFrontier {
    pub definition_id: EquipmentDefinitionId,
    pub open_steps: u16,
    pub built_since_open: u64,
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

/// The remaining service of a cohort when a step takes its process from the cumulative machine factor `from` to
/// `to`: `floor(remaining × to / from)`, so the machine's life in periods is unchanged.
///
/// # Errors
/// Refuses a factor of 0 at `from`, or an overflow.
pub fn rescale(remaining: u64, from: u64, to: u64) -> Result<u64> {
    if from == to {
        return Ok(remaining);
    }
    scaled(remaining, to, from)
}

/// What a business reads to work out its next step: the hours of a batch at the step it stands at and at the
/// next (`hours`), its machine's service at step 0 (`service`), the cumulative machine factor it stands at
/// (`factor_ppb`), its wage of an hour and the price it reckons a machine at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepReckoning {
    pub hours: [u64; 2],
    pub service: u64,
    pub factor_ppb: u64,
    pub wage: Currency,
    pub price: Currency,
}

/// The cumulative machine factor of the next step, worked out so the step cuts what a unit costs at today's prices
/// by g and never by more.
///
/// At the step it stands at, at the cumulative factor mf, a batch costs L + W: `L = w × h_k` the labour,
/// W = p / (S0 × mf / 10^9) the wear, materials cancelling. At the next step it costs
/// w × h_{k+1} + p / (S0 × m / 10^9), m the cumulative factor sought. Setting that to (1 − g)(L + W) and clearing
/// the fractions: `m ≤ 10^4 × p × 10^9 × mf / A`,
/// `A = w × S0 × mf × ((10^4 − g) × h_k − 10^4 × h_{k+1}) + (10^4 − g) × p × 10^9`. m is that bound rounded down,
/// the largest factor whose cost is still at least (1 − g)(L + W): so the step cuts the cost by at most g, and one
/// part per billion more would cut it by more. The step's own factor is m / mf = (1 − e) / (1 − d). `None` for no
/// wage, no price, a step that cannot cut g (A ≤ 0), e ≥ 1 (m = 0), e ≤ 0 (m × (10^4 − d) ≥ 10^4 × mf), or a number
/// past i128 or a factor past u64: the business takes no step.
///
/// # Errors
/// Refuses a range whose cuts are out of bounds.
pub fn next_machine_factor(range: &MechanizationRange, at: &StepReckoning) -> Result<Option<u64>> {
    let hours_cut = i128::from(cut(range.hours_cut_bps)?);
    let cost_cut = i128::from(cut(range.cost_cut_bps)?);
    let (wage, price) = (at.wage.micro_units(), at.price.micro_units());
    if wage <= 0 || price <= 0 || at.service == 0 || at.factor_ppb == 0 {
        return Ok(None);
    }
    let one = i128::from(BPS_ONE);
    let billion = i128::from(FACTOR_ONE_PPB);
    let (now, next) = (i128::from(at.hours[0]), i128::from(at.hours[1]));
    let factor = i128::from(at.factor_ppb);
    let keep = one - cost_cut;
    let bound = keep
        .checked_mul(now)
        .and_then(|v| v.checked_sub(one.checked_mul(next)?))
        .and_then(|v| v.checked_mul(wage))
        .and_then(|v| v.checked_mul(i128::from(at.service)))
        .and_then(|v| v.checked_mul(factor))
        .and_then(|v| v.checked_add(keep.checked_mul(price)?.checked_mul(billion)?));
    let numerator = one
        .checked_mul(price)
        .and_then(|v| v.checked_mul(billion))
        .and_then(|v| v.checked_mul(factor));
    let (Some(bound), Some(numerator)) = (bound, numerator) else {
        return Ok(None);
    };
    if bound <= 0 {
        return Ok(None);
    }
    let stepped = numerator / bound;
    let Some(heavy) = stepped.checked_mul(one - hours_cut) else {
        return Ok(None);
    };
    if stepped == 0 || heavy >= one * factor {
        return Ok(None);
    }
    Ok(u64::try_from(stepped).ok())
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

/// What the money a step ties up earns a year, in basis points, rounded down (ADR463). A batch saves
/// `w × (h_k − h_{k+1})` of wages and wears `p × (1 / S_{k+1} − 1 / S_k)` more of machines; it ties up that wear over
/// the machine's life of `life` turns, less the wages saved over the `turnover` turns, in ten-thousandths, that the
/// money of a batch is out. The most an `i128` holds where the step ties up nothing and saves something.
///
/// # Errors
/// Refuses an overflow.
pub fn step_yearly_return_bps(
    wage: Currency,
    price: Currency,
    hours: [u64; 2],
    service: [u64; 2],
    (life, turnover): (i128, i128),
) -> Result<i128> {
    const YEAR_BPS: i128 = 13 * 10_000;
    let worked = || -> Option<i128> {
        let less = i128::from(hours[0]).checked_sub(i128::from(hours[1]))?;
        let saved = wage
            .micro_units()
            .checked_mul(less)?
            .checked_mul(i128::from(service[0]))?
            .checked_mul(i128::from(service[1]))?;
        let wear = price
            .micro_units()
            .checked_mul(i128::from(service[0]).checked_sub(i128::from(service[1]))?)?;
        let freed = (saved / 10_000).checked_mul(turnover)?;
        let tied = wear.checked_mul(life)?.checked_sub(freed)?;
        let earned = saved.checked_sub(wear)?;
        if tied <= 0 {
            return Some(if earned > 0 { i128::MAX } else { i128::MIN });
        }
        Some(earned.checked_mul(YEAR_BPS)?.div_euclid(tied))
    };
    worked().ok_or(MaterialCircuitError::Arithmetic)
}

/// The machines an industry must build to open its next step: `ceil(unlock_share_bps × opening_units / 10^4)`,
/// at least one.
///
/// # Errors
/// Refuses an overflow.
pub fn unlock_threshold(industry: &MechanizationIndustry) -> Result<u64> {
    let product = u128::from(industry.unlock_share_bps)
        .checked_mul(u128::from(industry.opening_units))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    u64::try_from(product.div_ceil(u128::from(BPS_ONE)))
        .map(|n| n.max(1))
        .map_err(|_| MaterialCircuitError::Arithmetic)
}

/// A market policy's ranges and industries are admitted only under its switch. Each range is for a process with
/// machines, each process once in order, with d above 0 and under 10,000, g above 0 and under d, and 1 to
/// `MAX_MECHANIZATION_STEPS` steps, and its process's equipment definition has an industry row. Each industry row is
/// for a definition of the catalog, each definition once in order, with an opening fleet above 0 and an unlock
/// share of 1 to 10,000 basis points.
///
/// # Errors
/// Refuses any other policy with `MarketClearingInvariant`.
pub(crate) fn validate_ranges(
    policy: &MarketClearingPolicy,
    equipment: Option<&ProductiveEquipment>,
) -> Result<()> {
    let (ranges, industries) = (&policy.mechanization, &policy.mechanization_industries);
    let industry = |definition: EquipmentDefinitionId| {
        industries
            .binary_search_by_key(&definition, |row| row.definition_id)
            .is_ok()
    };
    let bound = |row: &MechanizationRange| {
        equipment.is_some_and(|content| {
            content
                .bindings
                .binary_search_by_key(&row.process_id, |binding| binding.process_id)
                .is_ok_and(|index| industry(content.bindings[index].definition_id))
        })
    };
    let defined = |row: &MechanizationIndustry| {
        equipment.is_some_and(|content| {
            content
                .definitions
                .binary_search_by_key(&row.definition_id, |definition| definition.id)
                .is_ok()
        })
    };
    if (!policy.mechanize_on_reinvest && (!ranges.is_empty() || !industries.is_empty()))
        || ranges
            .windows(2)
            .any(|pair| pair[0].process_id >= pair[1].process_id)
        || ranges.iter().any(|row| {
            cut(row.hours_cut_bps).is_err()
                || row.cost_cut_bps == 0
                || row.cost_cut_bps >= row.hours_cut_bps
                || row.max_steps == 0
                || row.max_steps > MAX_MECHANIZATION_STEPS
                || !bound(row)
        })
        || industries
            .windows(2)
            .any(|pair| pair[0].definition_id >= pair[1].definition_id)
        || industries.iter().any(|row| {
            row.opening_units == 0
                || row.unlock_share_bps == 0
                || u64::from(row.unlock_share_bps) > BPS_ONE
                || !defined(row)
        })
    {
        return Err(MaterialCircuitError::MarketClearingInvariant);
    }
    Ok(())
}

/// The canonical rows of the processes' techniques and the industries' frontiers: in key order, a process at step 0
/// with nothing pending and an industry with no step open and nothing built left out.
pub(crate) fn canonicalize(position: &mut EquipmentPosition) {
    position
        .techniques
        .retain(|row| row.step > 0 || row.pending);
    position.techniques.sort_by_key(|row| row.process_id);
    position
        .frontiers
        .retain(|row| row.open_steps > 0 || row.built_since_open > 0);
    position.frontiers.sort_by_key(|row| row.definition_id);
    crate::ground::canonicalize(position);
}

/// The catalog's market policy where it sets the switch.
fn switched(catalog: &MaterialCatalog) -> Option<&MarketClearingPolicy> {
    catalog
        .market_clearing
        .as_ref()
        .filter(|policy| policy.mechanize_on_reinvest)
}

/// The range of a process under the catalog's switch, if it has one.
#[must_use]
pub fn range_of(catalog: &MaterialCatalog, process: ProcessId) -> Option<&MechanizationRange> {
    let policy = switched(catalog)?;
    policy
        .mechanization
        .binary_search_by_key(&process, |row| row.process_id)
        .ok()
        .map(|index| &policy.mechanization[index])
}

/// The industry row of an equipment definition under the catalog's switch, if it has one.
#[must_use]
pub fn industry_of(
    catalog: &MaterialCatalog,
    definition: EquipmentDefinitionId,
) -> Option<&MechanizationIndustry> {
    let policy = switched(catalog)?;
    policy
        .mechanization_industries
        .binary_search_by_key(&definition, |row| row.definition_id)
        .ok()
        .map(|index| &policy.mechanization_industries[index])
}

/// The last step each industry may open: the most `max_steps` of the ranges of its processes.
fn industry_caps(catalog: &MaterialCatalog) -> BTreeMap<EquipmentDefinitionId, u16> {
    let mut caps = BTreeMap::new();
    let (Some(policy), Some(content)) = (switched(catalog), catalog.equipment_content()) else {
        return caps;
    };
    for range in &policy.mechanization {
        if let Ok(index) = content
            .bindings
            .binary_search_by_key(&range.process_id, |binding| binding.process_id)
        {
            let cap = caps
                .entry(content.bindings[index].definition_id)
                .or_insert(0);
            *cap = range.max_steps.max(*cap);
        }
    }
    caps
}

/// The processes' techniques and the industries' frontiers of a state stand on its catalog. Each process once and
/// in order, with a range under the catalog's switch, its step within the range, a factor above 0 that is the
/// catalog's at step 0, a pending step short of its last with a pending factor above 0 and none without, and its
/// step (and the pending one) open in its industry. Each industry once and in order, with an industry row, and no
/// more steps open than its processes' ranges have.
///
/// # Errors
/// Refuses too many rows, a key twice, or any other row with `EquipmentInvariant`.
pub(crate) fn validate_techniques(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<()> {
    let position = &state.capacity_reservations.equipment;
    let (rows, frontiers) = (&position.techniques, &position.frontiers);
    if rows.len() > crate::MAX_MATERIAL_CIRCUIT_ROWS
        || frontiers.len() > crate::MAX_MATERIAL_CIRCUIT_ROWS
    {
        return Err(MaterialCircuitError::RowLimit);
    }
    if rows
        .windows(2)
        .any(|pair| pair[0].process_id >= pair[1].process_id)
        || frontiers
            .windows(2)
            .any(|pair| pair[0].definition_id >= pair[1].definition_id)
    {
        return Err(MaterialCircuitError::DuplicateRow);
    }
    let caps = industry_caps(catalog);
    for row in frontiers {
        if industry_of(catalog, row.definition_id).is_none()
            || row.open_steps > caps.get(&row.definition_id).copied().unwrap_or(0)
        {
            return Err(MaterialCircuitError::EquipmentInvariant);
        }
    }
    for row in rows {
        let range =
            range_of(catalog, row.process_id).ok_or(MaterialCircuitError::EquipmentInvariant)?;
        let (_, definition) = catalog
            .equipment_content()
            .ok_or(MaterialCircuitError::EquipmentInvariant)?
            .definition(row.process_id)?;
        let reached = row
            .step
            .checked_add(u16::from(row.pending))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        if row.step > range.max_steps
            || (row.pending && row.step >= range.max_steps)
            || (row.step == 0 && !row.pending)
            || row.machine_factor_ppb == 0
            || (row.step == 0 && row.machine_factor_ppb != FACTOR_ONE_PPB)
            || row.pending != (row.pending_machine_factor_ppb > 0)
            || reached > frontier(position, definition.id).open_steps
        {
            return Err(MaterialCircuitError::EquipmentInvariant);
        }
    }
    crate::ground::validate(catalog, position)
}

/// The step a process stands at, its factor and whether a step is pending: step 0 at the catalog's factor with
/// nothing pending where it has no row.
#[must_use]
pub fn standing(position: &EquipmentPosition, process: ProcessId) -> ProcessTechnique {
    position
        .techniques
        .binary_search_by_key(&process, |row| row.process_id)
        .map_or(
            ProcessTechnique {
                process_id: process,
                step: 0,
                pending: false,
                machine_factor_ppb: FACTOR_ONE_PPB,
                pending_machine_factor_ppb: 0,
            },
            |index| position.techniques[index],
        )
}

/// How far an industry has opened its range: no step open and nothing built where it has no row.
#[must_use]
pub fn frontier(
    position: &EquipmentPosition,
    definition: EquipmentDefinitionId,
) -> IndustryFrontier {
    position
        .frontiers
        .binary_search_by_key(&definition, |row| row.definition_id)
        .map_or(
            IndustryFrontier {
                definition_id: definition,
                open_steps: 0,
                built_since_open: 0,
            },
            |index| position.frontiers[index],
        )
}

/// Machines of an industry finished installing: they count toward the industry's next step where the catalog's
/// switch gives the industry a row.
///
/// # Errors
/// Refuses an overflow.
pub(crate) fn count_built(
    catalog: &MaterialCatalog,
    position: &mut EquipmentPosition,
    definition: EquipmentDefinitionId,
    units: u64,
) -> Result<()> {
    if units == 0 || industry_of(catalog, definition).is_none() {
        return Ok(());
    }
    match position
        .frontiers
        .binary_search_by_key(&definition, |row| row.definition_id)
    {
        Ok(index) => {
            let row = &mut position.frontiers[index];
            row.built_since_open = row
                .built_since_open
                .checked_add(units)
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
        Err(index) => position.frontiers.insert(
            index,
            IndustryFrontier {
                definition_id: definition,
                open_steps: 0,
                built_since_open: units,
            },
        ),
    }
    Ok(())
}

/// At the close, each industry that has built its unlock share of its opening fleet since it last opened a step,
/// and has a step left to open, opens one more: one at most a close, its count carrying the excess.
///
/// # Errors
/// Refuses an overflow.
pub(crate) fn open_steps(
    catalog: &MaterialCatalog,
    position: &mut EquipmentPosition,
) -> Result<()> {
    let caps = industry_caps(catalog);
    for index in 0..position.frontiers.len() {
        let row = position.frontiers[index];
        let industry = industry_of(catalog, row.definition_id)
            .ok_or(MaterialCircuitError::EquipmentInvariant)?;
        let threshold = unlock_threshold(industry)?;
        if row.built_since_open < threshold
            || row.open_steps >= caps.get(&row.definition_id).copied().unwrap_or(0)
        {
            continue;
        }
        position.frontiers[index] = IndustryFrontier {
            open_steps: row.open_steps + 1,
            built_since_open: row.built_since_open - threshold,
            ..row
        };
    }
    Ok(())
}

/// A catalog's labour row as its process stands: its hours of a batch are `hours` at its step, on the ground it
/// works (ADR440).
fn stepped(
    catalog: &MaterialCatalog,
    row: &LaborCoefficient,
    position: &EquipmentPosition,
) -> Result<LaborCoefficient> {
    let step = standing(position, row.process_id).step;
    let mut quantity_per_batch = row.quantity_per_batch;
    if step > 0 {
        let range =
            range_of(catalog, row.process_id).ok_or(MaterialCircuitError::EquipmentInvariant)?;
        quantity_per_batch = hours(range, quantity_per_batch, step)?;
    }
    Ok(LaborCoefficient {
        quantity_per_batch: crate::ground::hours(
            quantity_per_batch,
            crate::ground::factor(position, row.process_id),
            row.process_id,
        )?,
        ..row.clone()
    })
}

/// The labour of a batch of a process at the step it stands at in a state; `None` where the catalog has no labour
/// row for it. At step 0 it is the catalog's row.
///
/// # Errors
/// Refuses a step without a range, or what `hours` refuses.
pub fn labour(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    process: ProcessId,
) -> Result<Option<LaborCoefficient>> {
    let rows = &catalog.labor_coefficients;
    let Ok(index) = rows.binary_search_by_key(&process, |row| row.process_id) else {
        return Ok(None);
    };
    let position = &state.capacity_reservations.equipment;
    stepped(catalog, &rows[index], position).map(Some)
}

/// The catalog's labour rows at the steps a state's processes stand at, in the catalog's order: the catalog's
/// own rows, borrowed, where no process has stepped.
///
/// # Errors
/// Refuses what `labour` refuses.
pub fn labour_rows<'a>(
    catalog: &'a MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<Cow<'a, [LaborCoefficient]>> {
    let position = &state.capacity_reservations.equipment;
    if position.grounds.is_empty() && position.techniques.iter().all(|row| row.step == 0) {
        return Ok(Cow::Borrowed(&catalog.labor_coefficients));
    }
    catalog
        .labor_coefficients
        .iter()
        .map(|row| stepped(catalog, row, position))
        .collect::<Result<Vec<_>>>()
        .map(Cow::Owned)
}

/// The rate of a process's machine at the step it stands at, from the factor stored with its row.
///
/// # Errors
/// Refuses a factor off the catalog's for a process without a range, or a factor of 0.
pub fn rate(
    catalog: &MaterialCatalog,
    position: &EquipmentPosition,
    process: ProcessId,
    definition: &EquipmentDefinition,
) -> Result<MachineRate> {
    let row = standing(position, process);
    if row.machine_factor_ppb != FACTOR_ONE_PPB && range_of(catalog, process).is_none() {
        return Err(MaterialCircuitError::EquipmentInvariant);
    }
    MachineRate::new(definition, row.machine_factor_ppb)
}

/// The rate a process aims its machines at: the pending step's factor while a step is pending, else the rate it
/// stands at. The purchase target, the need of a plan and the installation target read it.
///
/// # Errors
/// Refuses what `rate` refuses.
pub fn aim(
    catalog: &MaterialCatalog,
    position: &EquipmentPosition,
    process: ProcessId,
    definition: &EquipmentDefinition,
) -> Result<MachineRate> {
    let row = standing(position, process);
    if !row.pending {
        return rate(catalog, position, process, definition);
    }
    if range_of(catalog, process).is_none() {
        return Err(MaterialCircuitError::EquipmentInvariant);
    }
    MachineRate::new(definition, row.pending_machine_factor_ppb)
}

/// Each process's batches of `period` from its installed cohorts usable by then, at the step it stands at; a
/// catalog of captured nameplates gives its rows.
///
/// # Errors
/// Refuses a missing binding, a step without a range, or an overflowing aggregate.
pub fn process_capacities(
    catalog: &MaterialCatalog,
    position: &EquipmentPosition,
    period: u64,
) -> Result<Vec<InstalledProcessCapacity>> {
    let CapacitySupply::Rolling(rows) = &catalog.capacity_policy else {
        return Ok(Vec::new());
    };
    match &rows.processes {
        RollingProcessSupply::CapturedNameplate(rows) => Ok(rows.clone()),
        RollingProcessSupply::Equipment(content) => {
            content.capacities_at(&position.cohorts, period, |process, definition| {
                rate(catalog, position, process, definition)
            })
        }
    }
}

/// A process's cohorts as (units, service left), a cohort not usable by `period` running nothing.
#[must_use]
pub fn usable(cohorts: &[InstalledEquipmentCohort], period: u64) -> Vec<(u64, u64)> {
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
    /// The rate of a definition's machine at a cumulative machine factor: `FACTOR_ONE_PPB` is the catalog's.
    ///
    /// # Errors
    /// Refuses a factor of 0.
    pub fn new(definition: &EquipmentDefinition, factor_ppb: u64) -> Result<Self> {
        if factor_ppb == 0 {
            return Err(MaterialCircuitError::EquipmentInvariant);
        }
        Ok(Self {
            batches_per_unit: definition.batches_per_unit_per_period,
            service_per_unit: definition.service_batches_per_unit,
            factor_ppb,
        })
    }

    /// The rate of a definition's machine at the catalog's technique, step 0.
    #[must_use]
    pub const fn catalog(definition: &EquipmentDefinition) -> Self {
        Self {
            batches_per_unit: definition.batches_per_unit_per_period,
            service_per_unit: definition.service_batches_per_unit,
            factor_ppb: FACTOR_ONE_PPB,
        }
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

    /// The service a cohort of `units` machines with `remaining` service ages by in one period, run or idle
    /// (ADR371): `min(remaining, ceil(units × B0 × mf_k / 10^9))`; at step 0, `min(remaining, units × B0)`. A
    /// machine's service is `B0` times its life in periods, so a cohort ages out after its life whatever it ran,
    /// and a cohort with service left always ages by at least one batch.
    ///
    /// # Errors
    /// Refuses an overflow.
    pub fn age(&self, units: u64, remaining: u64) -> Result<u64> {
        let run = u128::from(units)
            .checked_mul(u128::from(self.batches_per_unit))
            .and_then(|v| v.checked_mul(u128::from(self.factor_ppb)))
            .ok_or(MaterialCircuitError::Arithmetic)?
            .div_ceil(u128::from(FACTOR_ONE_PPB));
        Ok(u64::try_from(run).unwrap_or(u64::MAX).min(remaining))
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

    /// The most service a cohort of `units` machines may hold at the rate: its catalog life `units × S0`, or
    /// `floor(units × S0 × mf_k / 10^9)` where that is more. A cohort installed at the rate holds `units × S_k`
    /// and a cohort rescaled to it at a step `floor(remaining × mf_k / mf_{k-1})`, neither more: so a step whose
    /// factor is above one (a mild step at a low wage) lengthens a machine's service past its catalog life.
    ///
    /// # Errors
    /// Refuses an overflow.
    pub fn life(&self, units: u64) -> Result<u64> {
        let catalog = units
            .checked_mul(self.service_per_unit)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        if self.factor_ppb <= FACTOR_ONE_PPB {
            return Ok(catalog);
        }
        let stepped = u128::from(catalog)
            .checked_mul(u128::from(self.factor_ppb))
            .ok_or(MaterialCircuitError::Arithmetic)?
            / u128::from(FACTOR_ONE_PPB);
        u64::try_from(stepped).map_err(|_| MaterialCircuitError::Arithmetic)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EquipmentDefinitionId, GoodId, UnitId};

    fn range(d: u16, g: u16) -> MechanizationRange {
        MechanizationRange {
            process_id: ProcessId::from_bytes([1; 32]),
            hours_cut_bps: d,
            cost_cut_bps: g,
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

    fn rate(batches: u64, service: u64, factor: u64) -> MachineRate {
        MachineRate::new(&machine(batches, service), factor).expect("a rate")
    }

    #[test]
    fn a_step_earns_what_it_saves_beyond_its_wear_on_the_machines_it_adds() {
        let yearly = |turnover| {
            super::step_yearly_return_bps(
                Currency::from_micro_units(10),
                Currency::from_micro_units(1_000),
                [10, 9],
                [1_000, 800],
                (100, turnover),
            )
        };
        // A batch saves 10 of wages and wears a quarter more: 9.75 on 25 of machines, thirteen times a year.
        assert_eq!(yearly(0), Ok(50_700));
        // The wages of one turn it no longer lays out leave 15 tied up.
        assert_eq!(yearly(10_000), Ok(84_500));
        // Where they are more than the machines it adds, it ties up nothing.
        assert_eq!(yearly(30_000), Ok(i128::MAX));
    }

    #[test]
    fn step_zero_is_the_catalog_exactly() {
        let r = range(1_000, 200);
        assert_eq!(hours_factor(&r, 0), Ok(FACTOR_ONE_PPB));
        for base in [0_u64, 1, 7, 40, u64::MAX] {
            assert_eq!(hours(&r, base, 0), Ok(base));
        }
        let at_zero = rate(7, 300, FACTOR_ONE_PPB);
        assert_eq!(at_zero, MachineRate::catalog(&machine(7, 300)));
        let cohorts = [(3, 1_000), (2, 5), (4, 0), (1, 6)];
        assert_eq!(at_zero.shares(&cohorts), Ok(vec![21, 5, 0, 6]));
        assert_eq!(at_zero.capacity(&cohorts), Ok(32));
        for b in 0..50 {
            assert_eq!(at_zero.units_for(b), Ok(b.div_ceil(7)));
        }
        assert_eq!(at_zero.service_per_unit(), Ok(300));
        assert_eq!(rescale(123, FACTOR_ONE_PPB, FACTOR_ONE_PPB), Ok(123));
        assert_eq!(
            at_zero.shares(&[(u64::MAX, 1)]),
            Err(MaterialCircuitError::Arithmetic),
            "an overflowing nameplate is refused at step 0 as the catalog's reading refuses it"
        );
        assert_eq!(
            MachineRate::new(&machine(7, 300), 0),
            Err(MaterialCircuitError::EquipmentInvariant)
        );
    }

    #[test]
    fn hours_factors_step_down_and_round_down() {
        let r = range(1_000, 200);
        // hf_1 = 10^9 × 9000 / 10000; hf_2 = 900_000_000 × 0.9.
        assert_eq!(hours_factor(&r, 1), Ok(900_000_000));
        assert_eq!(hours_factor(&r, 2), Ok(810_000_000));
        let odd = range(3_333, 200);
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
            hours_factor(&range(0, 200), 1),
            Err(MaterialCircuitError::EquipmentInvariant)
        );
    }

    #[test]
    fn the_hours_floor_of_a_quarter_allows_thirteen_tenth_steps() {
        let r = range(1_000, 200);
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
        let cohorts = [(3, 1_000), (2, 5), (4, 0), (1, 6), (5, 17), (9, 1_000_000)];
        for factor in [
            FACTOR_ONE_PPB,
            888_888_888,
            790_123_456,
            1_234_567_891,
            3_000_000_001,
        ] {
            let rate = rate(7, 300, factor);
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
        let rate = rate(1, 50, 888_888_888);
        // Each machine runs 0.888… batches: rounded each, three machines would run nothing.
        let cohorts = [(1, 50), (1, 50), (1, 50)];
        assert_eq!(rate.shares(&cohorts), Ok(vec![0, 1, 1]));
        assert_eq!(rate.capacity(&cohorts), Ok(2));
        assert_eq!(rate.capacity(&[(3, 150)]), Ok(2), "one cohort or three");
        assert_eq!(rate.capacity(&[(1, 50)]), Ok(0));
    }

    #[test]
    fn units_for_is_the_least_fleet_that_runs_the_plan() {
        for (batches_per_unit, factor) in [
            (1, 888_888_888),
            (7, 888_888_888),
            (7, 492_000_123),
            (12, 77_000_000),
            (1, 1_400_000_000),
        ] {
            let rate = rate(batches_per_unit, u64::MAX, factor);
            for b in 1..200 {
                let n = rate.units_for(b).expect("units");
                assert!(rate.capacity(&[(n, u64::MAX)]).expect("capacity") >= b);
                assert!(rate.capacity(&[(n - 1, u64::MAX)]).expect("capacity") < b);
            }
            assert_eq!(rate.units_for(0), Ok(0));
        }
        // ceil(8 × 10^9 / 888_888_888) = 10 machines for 8 batches.
        assert_eq!(rate(1, 50, 888_888_888).units_for(8), Ok(10));
        assert_eq!(
            rate(0, 50, 888_888_888).units_for(1),
            Err(MaterialCircuitError::EquipmentInvariant)
        );
    }

    #[test]
    fn rescale_keeps_a_machine_s_life_in_periods() {
        // A machine of 10 batches a period and 1,000 batches of service lives 100 periods.
        let before = rate(10, 1_000, FACTOR_ONE_PPB);
        let after = rate(10, 1_000, 888_888_888);
        let remaining = rescale(1_000, FACTOR_ONE_PPB, 888_888_888).expect("rescaled");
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
            rescale(888, 888_888_888, 790_123_456),
            Ok(789),
            "floor(888 × 790_123_456 / 888_888_888)"
        );
        assert_eq!(rescale(1, 0, 5), Err(MaterialCircuitError::Arithmetic));
        assert_eq!(
            rate(10, 1, 300_000_000).service_per_unit(),
            Ok(1),
            "never under one batch"
        );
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

    /// A batch's labour and wear at wage `w` and machine price `p`, `h` hours and the cumulative factor `m` of a
    /// machine of `service` batches at step 0: the cost (w·h·S0·m + p·10^9) / (S0·m), as numerator and
    /// denominator.
    fn unit_cost(w: i128, p: i128, h: u64, service: u64, m: u64) -> (i128, i128) {
        let denominator = i128::from(service) * i128::from(m);
        (
            w * i128::from(h) * denominator + p * i128::from(FACTOR_ONE_PPB),
            denominator,
        )
    }

    /// Whether `a` is at least `share.0 / share.1` of `b`, both costs as (numerator, denominator).
    fn at_least(a: (i128, i128), b: (i128, i128), share: (i128, i128)) -> bool {
        a.0 * b.1 * share.1 >= share.0 * b.0 * a.1
    }

    /// $1,000 machines of 100 batches of service and 2 batches a period; a batch of 10 hours that a tenth's cut
    /// takes to 9; a cut of 2% in what a unit costs.
    fn reckoning(wage: i128, factor_ppb: u64) -> StepReckoning {
        StepReckoning {
            hours: [10, 9],
            service: 100,
            factor_ppb,
            wage: Currency::from_micro_units(wage),
            price: Currency::from_micro_units(1_000_000_000),
        }
    }

    #[test]
    fn the_derived_step_cuts_the_unit_cost_by_g_and_never_more() {
        let r = range(1_000, 200);
        // At $1 an hour labour and wear are $10 a batch each; at $10 labour is $100. From the catalog's factor and
        // from one a step already took.
        for (wage, factor) in [
            (1_000_000, FACTOR_ONE_PPB),
            (10_000_000, FACTOR_ONE_PPB),
            (1_000_000, 943_396_226),
            (10_000_000, 561_797_752),
        ] {
            let at = reckoning(wage, factor);
            let m = next_machine_factor(&r, &at)
                .expect("the arithmetic")
                .expect("a step");
            let p = at.price.micro_units();
            let now = unit_cost(wage, p, 10, 100, factor);
            let next = unit_cost(wage, p, 9, 100, m);
            // The cut is at most g: the next cost is at least 98% of today's.
            assert!(at_least(next, now, (9_800, 10_000)), "wage {wage}");
            // One part per billion more would cut it by more than g.
            let more = unit_cost(wage, p, 9, 100, m + 1);
            assert!(!at_least(more, now, (9_800, 10_000)), "wage {wage}");
            // So the cut is g to within a millionth of the cost: the next cost is at most 98.0001% of today's.
            assert!(at_least(now, next, (1_000_000, 980_001)), "wage {wage}");
            // 0 < e < 1: the step's own factor is under 1 / (1 − d) and above 0.
            assert!(u128::from(m) * 9_000 < u128::from(factor) * 10_000);
            assert!(m > 0);
        }
        // f = W / ((d − g) L + (1 − g) W): 10 / 10.6 at $1 and 10 / 17.8 at $10, rounded down.
        let low = next_machine_factor(&r, &reckoning(1_000_000, FACTOR_ONE_PPB));
        assert_eq!(low, Ok(Some(943_396_226)));
        let high = next_machine_factor(&r, &reckoning(10_000_000, FACTOR_ONE_PPB));
        assert_eq!(high, Ok(Some(561_797_752)));
    }

    #[test]
    fn a_low_wage_gives_fewer_extra_machines_than_a_high_wage() {
        let r = range(1_000, 200);
        let factor = |wage| {
            next_machine_factor(&r, &reckoning(wage, FACTOR_ONE_PPB))
                .expect("the arithmetic")
                .expect("a step")
        };
        let plan = 100;
        let today = rate(2, 100, FACTOR_ONE_PPB).units_for(plan).expect("units");
        let low = rate(2, 100, factor(1_000_000))
            .units_for(plan)
            .expect("units");
        let high = rate(2, 100, factor(10_000_000))
            .units_for(plan)
            .expect("units");
        assert_eq!((today, low, high), (50, 54, 90));
        // The lower the wage, the milder the step: the factor rises as the wage falls.
        let mut before = 0;
        for wage in [100_000_000, 10_000_000, 3_000_000, 1_000_000, 100_000, 1] {
            let now = factor(wage);
            assert!(now > before, "wage {wage}");
            before = now;
        }
        assert!(
            before > FACTOR_ONE_PPB,
            "a wage near nothing asks fewer machines than today"
        );
    }

    #[test]
    fn no_step_without_a_wage_or_a_price_or_a_factor_in_bounds() {
        let r = range(1_000, 200);
        let at = reckoning(1_000_000, FACTOR_ONE_PPB);
        for refused in [
            StepReckoning {
                wage: Currency::from_micro_units(0),
                ..at
            },
            StepReckoning {
                price: Currency::from_micro_units(0),
                ..at
            },
            // An hour that does not fall, against a machine so cheap that wear alone cannot give 2%.
            StepReckoning {
                hours: [1, 1],
                price: Currency::from_micro_units(1_000_000),
                ..at
            },
            // Labour so dear against a machine nearly free that halving the hours cuts far more than 2%: only a factor
            // under one part per billion, e reaching 1, would hold the cut to 2%.
            StepReckoning {
                hours: [10, 5],
                wage: Currency::from_micro_units(100_000_000),
                price: Currency::from_micro_units(1),
                ..at
            },
            StepReckoning {
                wage: Currency::from_micro_units(i128::MAX / 2),
                ..at
            },
        ] {
            assert_eq!(next_machine_factor(&r, &refused), Ok(None), "{refused:?}");
        }
        assert_eq!(
            next_machine_factor(&range(1_000, 0), &at),
            Err(MaterialCircuitError::EquipmentInvariant)
        );
        // An hour that does not fall against a dear machine: the 2% comes from the machine running more batches.
        let harder = StepReckoning {
            hours: [1, 1],
            ..at
        };
        let factor = next_machine_factor(&range(1_000, 200), &harder).expect("the arithmetic");
        assert!(factor.is_some_and(|m| m > FACTOR_ONE_PPB));
    }

    #[test]
    fn an_industry_s_unlock_share_is_rounded_up() {
        let industry = |opening_units, unlock_share_bps| MechanizationIndustry {
            definition_id: EquipmentDefinitionId::from_bytes([2; 32]),
            opening_units,
            unlock_share_bps,
        };
        assert_eq!(unlock_threshold(&industry(100, 1_000)), Ok(10));
        assert_eq!(unlock_threshold(&industry(101, 1_000)), Ok(11));
        assert_eq!(unlock_threshold(&industry(3, 1_000)), Ok(1));
        assert_eq!(unlock_threshold(&industry(7, 10_000)), Ok(7));
    }
}
