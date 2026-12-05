//! Machines ordered ahead (PER-370): where the market policy sets `equipment_ordered_ahead`, the purchase
//! decision counts a process's machines whose service its plan uses up within the next `AHEAD_PERIODS` periods
//! as not held, so it orders them before they end, on the same terms as any order (its ceiling, the buyer's free
//! cash and its budget).

use super::{InstalledEquipmentCohort, Result};
use crate::{MaterialCatalog, MaterialCircuitError};

/// The periods ahead a purchase decision looks for machines that end.
pub(crate) const AHEAD_PERIODS: u64 = 2;

/// Whether the catalog's market policy orders machines ahead.
pub(crate) fn asked_for(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.equipment_ordered_ahead)
}

/// The machines of a process whose service a plan of `planned` batches a period uses up in the `periods`
/// periods after `period`: each period its cohorts are taken in the order wear takes them, each for its nameplate
/// at `rate` batches a machine or the service it has left where that is less, a cohort not yet usable left out;
/// a cohort whose service is all taken ends and is counted once.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(crate) fn ending_within(
    cohorts: &[InstalledEquipmentCohort],
    period: u64,
    periods: u64,
    rate: u64,
    planned: u64,
) -> Result<u64> {
    let mut left_service: Vec<u64> = cohorts
        .iter()
        .map(|cohort| cohort.remaining_service_batches)
        .collect();
    let mut ends = 0_u64;
    for ahead in 1..=periods {
        let at = period
            .checked_add(ahead)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let mut left = planned;
        for (cohort, service) in cohorts.iter().zip(left_service.iter_mut()) {
            if left == 0 {
                break;
            }
            if cohort.usable_from_period > at || *service == 0 {
                continue;
            }
            let nameplate = cohort
                .units
                .checked_mul(rate)
                .ok_or(MaterialCircuitError::Arithmetic)?;
            let used = left.min(nameplate).min(*service);
            if used == 0 {
                continue;
            }
            left -= used;
            *service -= used;
            if *service == 0 {
                ends = ends
                    .checked_add(cohort.units)
                    .ok_or(MaterialCircuitError::Arithmetic)?;
            }
        }
    }
    Ok(ends)
}

#[cfg(test)]
mod tests {
    use super::ending_within;
    use crate::{EquipmentCohortId, InstalledEquipmentCohort, ProcessId};

    fn cohort(
        id: u8,
        units: u64,
        remaining: u64,
        usable_from_period: u64,
    ) -> InstalledEquipmentCohort {
        InstalledEquipmentCohort {
            id: EquipmentCohortId::from_bytes([id; 32]),
            process_id: ProcessId::from_bytes([1; 32]),
            units,
            remaining_service_batches: remaining,
            usable_from_period,
        }
    }

    #[test]
    fn the_machines_a_plan_ends_within_the_periods_ahead_are_counted_once() {
        // Two machines at 2 batches a period with 5 batches left, then three with 300 left; a plan of 4 batches a
        // period takes 4 of the first in the next period and its last 1 the period after, where it ends.
        let cohorts = [cohort(1, 2, 5, 1), cohort(2, 3, 300, 1)];
        assert_eq!(ending_within(&cohorts, 1, 1, 2, 4), Ok(0));
        assert_eq!(ending_within(&cohorts, 1, 2, 2, 4), Ok(2));
        // Three periods ahead the first still ends once, and the second lasts.
        assert_eq!(ending_within(&cohorts, 1, 3, 2, 4), Ok(2));
        // No plan ends nothing.
        assert_eq!(ending_within(&cohorts, 1, 2, 2, 0), Ok(0));
    }

    #[test]
    fn a_cohort_usable_later_is_left_out_until_it_is_usable() {
        // The first is usable from period 3: in period 2 the plan wears the second, in period 3 the first ends.
        let cohorts = [cohort(1, 2, 3, 3), cohort(2, 3, 6, 1)];
        assert_eq!(ending_within(&cohorts, 1, 1, 2, 3), Ok(0));
        assert_eq!(ending_within(&cohorts, 1, 2, 2, 3), Ok(2));
    }
}
