//! Orders turn away from a way that a rule holds shut (ADR392 B12).
//!
//! A rule may hold a shared corridor at nothing for a period, as `imperial-rent/labour-access` does with the lane
//! of a region that broke away. The sellers behind it still post a price and still hold stock, so restocking
//! would sell a buyer its part of every order from them, dispatch could send none of it, and the order would be
//! cancelled after the pass: the part would be lost at every close, asked of nobody else and seen by no other
//! maker. A shut way is therefore no way. Its rows ask nothing, and the buyer's other rows of the good take over
//! its part, each in proportion to its own. Nothing is kept: the ways are read again at every close, so an opened
//! corridor has its rows' parts back at once.

use std::collections::{BTreeMap, BTreeSet};

use super::{ReplenishmentPolicy, Result};
use crate::transition::SupplierKey;
use crate::{
    CorridorId, GoodId, MaterialCatalog, MaterialCircuitError, MaterialCircuitState,
    SharedCapacitySupply, SiteId, UnitId,
};

/// The supply ways that pass a corridor held at nothing in the period.
pub(crate) fn read(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    limits: &[SharedCapacitySupply],
) -> BTreeSet<SupplierKey> {
    let shut: BTreeSet<CorridorId> = limits
        .iter()
        .filter(|limit| limit.grams_per_period == 0)
        .map(|limit| limit.corridor_id)
        .collect();
    if shut.is_empty() {
        return BTreeSet::new();
    }
    let routes: BTreeSet<_> = state
        .route_stage_capacities
        .iter()
        .filter(|row| shut.contains(&row.corridor_id))
        .map(|row| row.route_id)
        .collect();
    catalog
        .supplier_routes
        .iter()
        .filter(|way| routes.contains(&way.route_id))
        .map(|way| {
            (
                way.buyer_site_id,
                way.supplier_site_id,
                way.good_id,
                way.unit_id,
            )
        })
        .collect()
}

/// Give a shut row's part of its buyer's purchases to the buyer's other rows of the good, rounded up, and leave
/// the shut row nothing. A buyer with no other row orders nothing of the good.
///
/// # Errors
/// `Arithmetic` for a part that does not fit.
pub(super) fn turn(
    policies: &mut [ReplenishmentPolicy],
    shut: &BTreeSet<SupplierKey>,
) -> Result<()> {
    if shut.is_empty() {
        return Ok(());
    }
    let is_shut = |row: &ReplenishmentPolicy| {
        shut.contains(&(
            row.buyer_site_id,
            row.supplier_site_id,
            row.good_id,
            row.unit_id,
        ))
    };
    // By buyer and good: what all its rows purchase at most, and what those left open do.
    let mut parts = BTreeMap::<(SiteId, GoodId, UnitId), (u128, u128)>::new();
    for row in policies.iter() {
        let part = parts
            .entry((row.buyer_site_id, row.good_id, row.unit_id))
            .or_default();
        part.0 += u128::from(row.maximum_purchase);
        if !is_shut(row) {
            part.1 += u128::from(row.maximum_purchase);
        }
    }
    for row in policies.iter_mut() {
        let (whole, open) = parts[&(row.buyer_site_id, row.good_id, row.unit_id)];
        if is_shut(row) {
            row.maximum_purchase = 0;
        } else if open < whole && open > 0 {
            let part = u128::from(row.maximum_purchase)
                .checked_mul(whole)
                .ok_or(MaterialCircuitError::Arithmetic)?
                .div_ceil(open);
            row.maximum_purchase =
                u64::try_from(part).map_err(|_| MaterialCircuitError::Arithmetic)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::turn;
    use crate::{GoodId, ReplenishmentPolicy, SiteId, UnitId};
    use babylon_kernel::currency::Currency;
    use std::collections::BTreeSet;

    fn row(buyer: u8, supplier: u8, most: u64) -> ReplenishmentPolicy {
        ReplenishmentPolicy {
            buyer_site_id: SiteId::from_bytes([buyer; 32]),
            supplier_site_id: SiteId::from_bytes([supplier; 32]),
            good_id: GoodId::from_bytes([1; 32]),
            unit_id: UnitId::from_bytes([1; 32]),
            target_stock: 200,
            maximum_purchase: most,
            cash_floor: Currency::from_micro_units(0),
        }
    }

    /// The rows after the ways to these suppliers are shut, by what each may purchase.
    fn turned(rows: &[(u8, u8, u64)], shut: &[(u8, u8)]) -> Vec<u64> {
        let mut policies: Vec<_> = rows.iter().map(|&(b, s, most)| row(b, s, most)).collect();
        let shut: BTreeSet<_> = shut
            .iter()
            .map(|&(b, s)| {
                let way = row(b, s, 0);
                (
                    way.buyer_site_id,
                    way.supplier_site_id,
                    way.good_id,
                    way.unit_id,
                )
            })
            .collect();
        turn(&mut policies, &shut).expect("the parts fit");
        assert!(policies.iter().all(|row| row.target_stock == 200));
        policies.iter().map(|row| row.maximum_purchase).collect()
    }

    #[test]
    fn a_shut_ways_part_goes_to_the_buyers_other_makers() {
        assert_eq!(
            turned(&[(1, 2, 54), (1, 3, 46), (4, 3, 46)], &[(1, 3)]),
            [100, 0, 46],
            "another buyer's way to the same maker is its own"
        );
        assert_eq!(
            turned(&[(1, 2, 30), (1, 3, 10), (1, 4, 60)], &[(1, 4)]),
            [75, 25, 0]
        );
    }

    #[test]
    fn a_buyer_with_no_other_maker_orders_nothing() {
        assert_eq!(turned(&[(1, 2, 54)], &[(1, 2)]), [0]);
    }

    #[test]
    fn rows_stand_where_nothing_is_shut() {
        assert_eq!(turned(&[(1, 2, 54), (1, 3, 46)], &[]), [54, 46]);
        assert_eq!(turned(&[(1, 2, 54), (1, 3, 46)], &[(5, 3)]), [54, 46]);
    }
}
