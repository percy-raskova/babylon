//! Restocking rows sized to the labour employed (PER-379, part 4).
//!
//! The opening writes each restocking row for the opening workforce: a row's maximum purchase is its part of one
//! period's need and its target is that need times the buffer in periods. A market policy that sets
//! `inputs_follow_labour` keeps those figures only as the buffer and as the makers' shares. At each restocking
//! the rows of a goods input of a process at the buyer are multiplied by `need / opening need`, rounded up:
//! `need` is what the site's processes use of the good in a period if every hour its people attended is worked,
//! and at least one batch of each process; `opening need` is the sum of the rows' maximum purchases. Rows for a
//! good that no process at the buyer uses are left as they are. Every number is whole.

use std::collections::BTreeMap;

use super::{ReplenishmentPolicy, Result};
use crate::valuation::CostClose;
use crate::{
    GoodId, InputOutputCoefficient, LaborCoefficient, MaterialCatalog, MaterialCircuitError,
    ProcessOutput, SiteId, UnitId,
};

/// One buyer's stock of a good: the site, the good and the unit.
type StockKey = (SiteId, GoodId, UnitId);

/// Whether the catalog's market policy lets inputs follow the labour employed.
pub(crate) fn asked_for(catalog: &MaterialCatalog) -> bool {
    crate::services::follows_labour(catalog)
}

/// What each site's processes use of each stored input in a period if every hour attended is worked, and at
/// least one batch of each process. `attended` gives the hours a site's people attended of one kind of labour.
fn needs(
    outputs: &[ProcessOutput],
    labour: &[LaborCoefficient],
    inputs: &[InputOutputCoefficient],
    mut attended: impl FnMut(SiteId, UnitId) -> Result<u64>,
) -> Result<BTreeMap<StockKey, u128>> {
    let mut by_process = BTreeMap::<_, Vec<&LaborCoefficient>>::new();
    for row in labour {
        by_process.entry(row.process_id).or_default().push(row);
    }
    let mut batches = BTreeMap::new();
    for output in outputs {
        let mut most = u64::MAX;
        for row in by_process.get(&output.process_id).into_iter().flatten() {
            let hours = attended(output.site_id, row.unit_id)?;
            if let Some(run) = hours.checked_div(row.quantity_per_batch) {
                most = most.min(run);
            }
        }
        if most == u64::MAX {
            // A process that takes no labour has no labour to follow: its rows are left as they are.
            continue;
        }
        batches.insert(output.process_id, (output.site_id, most.max(1)));
    }
    let mut needs = BTreeMap::<StockKey, u128>::new();
    for input in inputs {
        let Some(&(site, run)) = batches.get(&input.process_id) else {
            continue;
        };
        let need = needs
            .entry((site, input.good_id, input.unit_id))
            .or_default();
        *need = need
            .checked_add(u128::from(run) * u128::from(input.quantity_per_batch))
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    Ok(needs)
}

/// `ceil(value x need / opening)`.
fn scaled(value: u64, need: u128, opening: u128) -> Result<u64> {
    let product = u128::from(value)
        .checked_mul(need)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    u64::try_from(product.div_ceil(opening)).map_err(|_| MaterialCircuitError::Arithmetic)
}

/// Size the rows whose good a process at the buyer uses to `needs`; the others are left as they are.
fn size_to(policies: &mut [ReplenishmentPolicy], needs: &BTreeMap<StockKey, u128>) -> Result<()> {
    let mut opening = BTreeMap::<StockKey, u128>::new();
    for row in policies.iter() {
        *opening
            .entry((row.buyer_site_id, row.good_id, row.unit_id))
            .or_default() += u128::from(row.maximum_purchase);
    }
    for row in policies {
        let key = (row.buyer_site_id, row.good_id, row.unit_id);
        let (Some(&need), Some(&opening)) = (needs.get(&key), opening.get(&key)) else {
            continue;
        };
        if opening == 0 {
            continue;
        }
        row.target_stock = scaled(row.target_stock, need, opening)?;
        row.maximum_purchase = scaled(row.maximum_purchase, need, opening)?;
    }
    Ok(())
}

/// Size a pass's copy of the restocking rows to the hours the period's people attended. The stored rows are not
/// changed: they stay the opening's, read again at the next restocking.
///
/// # Errors
/// `Arithmetic` for a figure that does not fit.
pub(crate) fn size(
    catalog: &MaterialCatalog,
    costs: &CostClose,
    policies: &mut [ReplenishmentPolicy],
) -> Result<()> {
    let stored: Vec<InputOutputCoefficient> = catalog
        .input_coefficients
        .iter()
        .filter(|row| !crate::services::is_service(catalog, row.good_id, row.unit_id))
        .cloned()
        .collect();
    let needs = needs(
        &catalog.process_outputs,
        &catalog.labor_coefficients,
        &stored,
        |site, unit| Ok(costs.funded_wage(site, unit)?.1),
    )?;
    size_to(policies, &needs)
}

#[cfg(test)]
mod tests {
    use super::{needs, scaled, size_to};
    use crate::{
        GoodId, InputOutputCoefficient, LaborCoefficient, ProcessId, ProcessOutput,
        ReplenishmentPolicy, SiteId, UnitId,
    };
    use babylon_kernel::currency::Currency;
    use std::collections::BTreeMap;

    fn site(byte: u8) -> SiteId {
        SiteId::from_bytes([byte; 32])
    }

    fn good(byte: u8) -> GoodId {
        GoodId::from_bytes([byte; 32])
    }

    fn unit() -> UnitId {
        UnitId::from_bytes([9; 32])
    }

    fn process() -> ProcessId {
        ProcessId::from_bytes([1; 32])
    }

    /// A process at site 1 that takes four hours and three units of good 2 a batch.
    fn need_of(hours: u64) -> BTreeMap<(SiteId, GoodId, UnitId), u128> {
        needs(
            &[ProcessOutput {
                process_id: process(),
                site_id: site(1),
                good_id: good(5),
                unit_id: unit(),
                quantity_per_batch: 1,
            }],
            &[LaborCoefficient {
                process_id: process(),
                unit_id: unit(),
                quantity_per_batch: 4,
            }],
            &[InputOutputCoefficient {
                process_id: process(),
                good_id: good(2),
                unit_id: unit(),
                quantity_per_batch: 3,
            }],
            |_, _| Ok(hours),
        )
        .expect("the needs")
    }

    fn row(supplier: u8, good_byte: u8, target: u64, maximum: u64) -> ReplenishmentPolicy {
        ReplenishmentPolicy {
            buyer_site_id: site(1),
            supplier_site_id: site(supplier),
            good_id: good(good_byte),
            unit_id: unit(),
            target_stock: target,
            maximum_purchase: maximum,
            cash_floor: Currency::from_micro_units(0),
        }
    }

    #[test]
    fn the_need_is_the_use_of_the_hours_attended() {
        assert_eq!(need_of(40)[&(site(1), good(2), unit())], 30);
        assert_eq!(need_of(43)[&(site(1), good(2), unit())], 30);
    }

    #[test]
    fn the_need_is_one_batch_at_least() {
        assert_eq!(need_of(0)[&(site(1), good(2), unit())], 3);
    }

    #[test]
    fn a_figure_is_scaled_and_rounded_up() {
        assert_eq!(scaled(60, 30, 60), Ok(30));
        assert_eq!(scaled(7, 1, 3), Ok(3));
        assert_eq!(scaled(0, 5, 3), Ok(0));
    }

    #[test]
    fn rows_follow_the_need_down_and_up_and_keep_buffer_and_shares() {
        // The opening needs 60 a period from two makers, 40 and 20, with a buffer of two periods.
        let opening = [row(2, 2, 120, 40), row(3, 2, 120, 20)];
        let mut fewer = opening.clone();
        size_to(&mut fewer, &need_of(40)).expect("sized");
        assert_eq!(
            fewer
                .iter()
                .map(|r| (r.target_stock, r.maximum_purchase))
                .collect::<Vec<_>>(),
            [(60, 20), (60, 10)]
        );
        let mut more = opening.clone();
        size_to(&mut more, &need_of(160)).expect("sized");
        assert_eq!(
            more.iter()
                .map(|r| (r.target_stock, r.maximum_purchase))
                .collect::<Vec<_>>(),
            [(240, 80), (240, 40)]
        );
    }

    #[test]
    fn rows_of_a_good_no_process_uses_are_left() {
        let mut rows = [row(2, 7, 120, 40)];
        size_to(&mut rows, &need_of(40)).expect("sized");
        assert_eq!((rows[0].target_stock, rows[0].maximum_purchase), (120, 40));
    }
}
