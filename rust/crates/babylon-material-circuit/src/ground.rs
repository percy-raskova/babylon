//! The ground a process works (ADR440): how many hours a batch takes on the soil under it, against the opening.
//!
//! A farm's recipe is written for the soil it opens on. When that soil wears, the same food takes more work, so a
//! process on worn ground carries one factor on the hours of its batch. A rule outside the circuit decides the
//! factor from the land; the circuit only holds it and multiplies. The factor of the next period is set once the
//! period's production is done, so a period's plan and its work stand on the same ground.

use crate::technique::FACTOR_ONE_PPB;
use crate::{EquipmentPosition, MaterialCatalog, MaterialCircuitError, ProcessId};
use std::result::Result as StdResult;

type Result<T> = StdResult<T, MaterialCircuitError>;

/// The most a factor may be: a thousand times the opening's hours. A rule that asks for more has left the numbers
/// that a crew could ever work.
pub const MAX_HOURS_FACTOR_PPB: u64 = 1_000 * FACTOR_ONE_PPB;

/// The hours of a batch of one process on its ground against the opening's, in parts per billion: state, sparse. A
/// process whose ground is as it opened has no row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ProcessGround {
    pub process_id: ProcessId,
    pub hours_factor_ppb: u64,
}

/// The factor a process works at: one where it has no row.
#[must_use]
pub fn factor(position: &EquipmentPosition, process: ProcessId) -> u64 {
    position
        .grounds
        .binary_search_by_key(&process, |row| row.process_id)
        .map_or(FACTOR_ONE_PPB, |index| {
            position.grounds[index].hours_factor_ppb
        })
}

/// The hours of a batch at a factor, to the nearest whole hour and at least one where the batch takes any.
///
/// # Errors
/// `Arithmetic` where the hours do not fit.
pub fn hours(base: u64, factor_ppb: u64) -> Result<u64> {
    if factor_ppb == FACTOR_ONE_PPB {
        return Ok(base);
    }
    let one = u128::from(FACTOR_ONE_PPB);
    let scaled = (u128::from(base) * u128::from(factor_ppb) + one / 2) / one;
    u64::try_from(scaled)
        .map(|hours| hours.max(base.min(1)))
        .map_err(|_| MaterialCircuitError::Arithmetic)
}

/// The rows in process order, without those that say nothing.
pub(crate) fn canonicalize(position: &mut EquipmentPosition) {
    position
        .grounds
        .retain(|row| row.hours_factor_ppb != FACTOR_ONE_PPB);
    position.grounds.sort_by_key(|row| row.process_id);
}

/// Each row names a process of the catalog that takes labour, once and in order, at a factor above zero and no more
/// than [`MAX_HOURS_FACTOR_PPB`].
///
/// # Errors
/// `RowLimit`, `DuplicateRow` or `ProcessInvariant` for the first row that does not.
pub(crate) fn validate(catalog: &MaterialCatalog, position: &EquipmentPosition) -> Result<()> {
    let rows = &position.grounds;
    if rows.len() > crate::MAX_MATERIAL_CIRCUIT_ROWS {
        return Err(MaterialCircuitError::RowLimit);
    }
    if rows
        .windows(2)
        .any(|pair| pair[0].process_id >= pair[1].process_id)
    {
        return Err(MaterialCircuitError::DuplicateRow);
    }
    let stands = |row: &ProcessGround| {
        (1..=MAX_HOURS_FACTOR_PPB).contains(&row.hours_factor_ppb)
            && catalog
                .labor_coefficients
                .binary_search_by_key(&row.process_id, |labour| labour.process_id)
                .is_ok()
    };
    if rows.iter().all(stands) {
        Ok(())
    } else {
        Err(MaterialCircuitError::ProcessInvariant)
    }
}

#[cfg(test)]
mod tests {
    use super::{hours, FACTOR_ONE_PPB};

    #[test]
    fn worn_ground_takes_more_hours_to_the_nearest() {
        assert_eq!(hours(124, FACTOR_ONE_PPB), Ok(124));
        assert_eq!(hours(124, 1_003_000_000), Ok(124), "124.37");
        assert_eq!(hours(124, 1_004_100_000), Ok(125), "124.51");
        assert_eq!(hours(124, 2 * FACTOR_ONE_PPB), Ok(248));
    }

    #[test]
    fn a_batch_that_takes_work_never_takes_none() {
        assert_eq!(hours(1, 1), Ok(1));
        assert_eq!(hours(0, 2 * FACTOR_ONE_PPB), Ok(0));
    }

    #[test]
    fn hours_past_the_integer_are_refused() {
        assert!(hours(u64::MAX, 2 * FACTOR_ONE_PPB).is_err());
    }
}
