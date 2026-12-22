//! Machines ordered ahead (PER-370): where the market policy sets `equipment_ordered_ahead`, the purchase
//! decision counts a process's machines that age out within the next `AHEAD_PERIODS` periods
//! as not held, so it orders them before they end, on the same terms as any order (its ceiling, the buyer's free
//! cash and its budget).

use super::{InstalledEquipmentCohort, Result};
use crate::technique::MachineRate;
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

/// The machines of a process that age out in the `periods` periods after `period` (ADR371): each period every
/// cohort usable by then ages by its nameplate at `rate`, run or idle (`MachineRate::age`); a cohort whose service
/// is all aged ends and is counted once.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(crate) fn ending_within(
    cohorts: &[InstalledEquipmentCohort],
    period: u64,
    periods: u64,
    rate: &MachineRate,
) -> Result<u64> {
    let mut ends = 0_u64;
    for cohort in cohorts {
        let mut service = cohort.remaining_service_batches;
        for ahead in 1..=periods {
            let at = period
                .checked_add(ahead)
                .ok_or(MaterialCircuitError::Arithmetic)?;
            if service == 0 || cohort.usable_from_period > at {
                continue;
            }
            service -= rate.age(cohort.units, service)?;
            if service == 0 {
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
    use crate::technique::MachineRate;
    use crate::{
        EquipmentCohortId, EquipmentDefinition, EquipmentDefinitionId, GoodId,
        InstalledEquipmentCohort, ProcessId, UnitId,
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
        MachineRate::catalog(&definition)
    }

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
    fn the_machines_that_age_out_within_the_periods_ahead_are_counted_once() {
        // Two machines at 2 batches a period with 5 batches left age by 4 then 1: they end two periods ahead.
        // Three with 300 left last.
        let cohorts = [cohort(1, 2, 5, 1), cohort(2, 3, 300, 1)];
        assert_eq!(ending_within(&cohorts, 1, 1, &rate(2)), Ok(0));
        assert_eq!(ending_within(&cohorts, 1, 2, &rate(2)), Ok(2));
        // Three periods ahead the first still ends once.
        assert_eq!(ending_within(&cohorts, 1, 3, &rate(2)), Ok(2));
    }

    #[test]
    fn a_cohort_usable_later_ages_only_once_it_is_usable() {
        // The first is usable from period 3 with 4 left: it ages in period 3 and ends there; the second lasts.
        let cohorts = [cohort(1, 2, 4, 3), cohort(2, 3, 600, 1)];
        assert_eq!(ending_within(&cohorts, 1, 1, &rate(2)), Ok(0));
        assert_eq!(ending_within(&cohorts, 1, 2, &rate(2)), Ok(2));
    }
}
