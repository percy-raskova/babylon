//! The year a business reckons one more machine over (D261230-a-machine-is-reckoned-over-a-year, under ADR463).
//!
//! A machine wears whether it runs or not. One that has work in some of the year's turns earns in those and wears in all
//! of them. So the business looks at its plans of the last year and adds a machine only where it would have had work in
//! enough of the turns to earn the least return. This holds for the trades the catalog names a site's turns for, those
//! that take no turn with them.

use super::growth::PERIODS_PER_YEAR;
use super::Result;
use crate::{MaterialCatalog, MaterialCircuitError, MaterialCircuitState, ProcessId};

/// The turns of a year.
pub const TURNS_OF_A_YEAR: usize = 13;
const _: () = assert!(TURNS_OF_A_YEAR as i128 == PERIODS_PER_YEAR);

/// The batches a process planned in each of the last thirteen turns, the newest last. The turns before the game count
/// as the opening plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct YearOfPlans {
    pub process_id: ProcessId,
    pub batches: [u64; TURNS_OF_A_YEAR],
}

impl YearOfPlans {
    /// The year of a process once a turn in which it planned `planned` has closed.
    pub(super) fn after(years: &[Self], process: ProcessId, planned: u64) -> Self {
        let mut year = years
            .binary_search_by_key(&process, |row| row.process_id)
            .map_or(
                Self {
                    process_id: process,
                    batches: [planned; TURNS_OF_A_YEAR],
                },
                |index| years[index],
            );
        year.batches.rotate_left(1);
        year.batches[TURNS_OF_A_YEAR - 1] = planned;
        year
    }

    /// The most batches it planned in at least `turns` of them; none for no turns, or for more than a year has.
    pub(super) fn planned_in(&self, turns: usize) -> u64 {
        let mut batches = self.batches;
        batches.sort_unstable_by(|a, b| b.cmp(a));
        turns
            .checked_sub(1)
            .and_then(|index| batches.get(index))
            .copied()
            .unwrap_or(0)
    }

    /// Puts it among the years of the other processes.
    pub(super) fn keep(self, years: &mut Vec<Self>) {
        match years.binary_search_by_key(&self.process_id, |row| row.process_id) {
            Ok(index) => years[index] = self,
            Err(index) => years.insert(index, self),
        }
    }
}

/// Whether the years stand on the catalog: one only for a process that is reckoned over a year, once and in order.
///
/// # Errors
/// `EquipmentInvariant` for years that do not.
pub(crate) fn validate_years(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<()> {
    let years = &super::position(state).years;
    if years.is_empty() {
        return Ok(());
    }
    let named = |process: ProcessId| {
        catalog
            .equipment_content()
            .is_some_and(|content| content.builds_big_things(process))
    };
    if super::growth::terms(catalog).is_none()
        || years
            .windows(2)
            .any(|pair| pair[0].process_id >= pair[1].process_id)
        || years.iter().any(|row| !named(row.process_id))
    {
        return Err(MaterialCircuitError::EquipmentInvariant);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::YearOfPlans;
    use crate::ProcessId;

    #[test]
    fn a_year_opens_as_the_opening_plan_and_forgets_its_oldest_turn() {
        let process = ProcessId::from_bytes([7; 32]);
        let mut years = Vec::new();
        for planned in [10, 50, 50, 20] {
            YearOfPlans::after(&years, process, planned).keep(&mut years);
        }
        assert_eq!(years.len(), 1);
        assert_eq!(
            years[0].batches,
            [10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 50, 50, 20]
        );
        assert_eq!(years[0].planned_in(1), 50);
        assert_eq!(years[0].planned_in(2), 50);
        assert_eq!(years[0].planned_in(3), 20);
        assert_eq!(years[0].planned_in(4), 10);
        assert_eq!(years[0].planned_in(13), 10);
        assert_eq!((years[0].planned_in(0), years[0].planned_in(14)), (0, 0));
    }

    #[test]
    fn the_years_stay_in_the_order_of_their_processes() {
        let mut years = Vec::new();
        for process in [3, 1, 2, 1] {
            YearOfPlans::after(&years, ProcessId::from_bytes([process; 32]), 5).keep(&mut years);
        }
        let order: Vec<u8> = years
            .iter()
            .map(|row| row.process_id.as_bytes()[0])
            .collect();
        assert_eq!(order, [1, 2, 3]);
    }
}
