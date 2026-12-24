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

/// The share of an hour, in parts per billion, that a process adds before it drops the rest of one. It comes from
/// the process's identity, so it is the same in every replay, and over many processes it is spread evenly.
fn head_start(process: ProcessId) -> u64 {
    let bytes = process.as_bytes();
    bytes[24..].iter().fold(0, |sum, byte| {
        (sum * 256 + u64::from(*byte)) % FACTOR_ONE_PPB
    })
}

/// The hours of a batch of a process at a factor, in whole hours and at least one where the batch takes any.
///
/// A batch of food takes 124 hours, and soil that wears at the measured pace adds a few hundredths of one. Rounded
/// alike on every farm, that work would vanish until a sixth of the soil was gone. So each process rounds from its
/// own [`head_start`]: where a batch takes 124.03 hours, three farms in a hundred work 125 and the rest 124, and the
/// country's farms together work what the soil asks.
///
/// # Errors
/// `Arithmetic` where the hours do not fit.
pub fn hours(base: u64, factor_ppb: u64, process: ProcessId) -> Result<u64> {
    let scaled = (u128::from(base) * u128::from(factor_ppb) + u128::from(head_start(process)))
        / u128::from(FACTOR_ONE_PPB);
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
    use super::{hours, ProcessId, FACTOR_ONE_PPB};

    /// A process whose head start is this many parts per billion.
    fn process(head_start: u32) -> ProcessId {
        let mut bytes = [0; 32];
        bytes[28..].copy_from_slice(&head_start.to_be_bytes());
        ProcessId::from_bytes(bytes)
    }

    #[test]
    fn ground_as_it_opened_takes_the_recipe_s_hours_whatever_the_head_start() {
        for head_start in [0, 500_000_000, 999_999_999] {
            assert_eq!(hours(124, FACTOR_ONE_PPB, process(head_start)), Ok(124));
            assert_eq!(hours(124, 2 * FACTOR_ONE_PPB, process(head_start)), Ok(248));
        }
    }

    #[test]
    fn a_little_wear_is_worked_by_as_many_farms_as_it_asks() {
        // 124.031 hours a batch: 31 farms in a thousand take the hour the others drop.
        let worked: u64 = (0..1_000)
            .map(|farm| hours(124, 1_000_250_000, process(farm * 1_000_000)).expect("hours"))
            .sum();
        assert_eq!(worked, 124_031);
    }

    #[test]
    fn more_wear_never_takes_fewer_hours() {
        let farm = process(123_456_789);
        let taken: Vec<u64> = (0..100)
            .map(|step| hours(124, FACTOR_ONE_PPB + step * 1_000_000, farm).expect("hours"))
            .collect();
        assert!(taken.windows(2).all(|pair| pair[0] <= pair[1]));
        assert_eq!((taken[0], taken[99]), (124, 136));
    }

    #[test]
    fn a_batch_that_takes_work_never_takes_none() {
        assert_eq!(hours(1, 1, process(0)), Ok(1));
        assert_eq!(hours(0, 2 * FACTOR_ONE_PPB, process(999_999_999)), Ok(0));
    }

    #[test]
    fn hours_past_the_integer_are_refused() {
        assert!(hours(u64::MAX, 2 * FACTOR_ONE_PPB, process(0)).is_err());
    }
}
