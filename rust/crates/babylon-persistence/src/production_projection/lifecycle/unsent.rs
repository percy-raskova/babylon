//! The period's restocking orders cut to what moved, as the writer's `recurring::firms::cancel_unsent` cuts them:
//! with a market policy, what the pass after a sale did not send of an order accepted at the period's restocking
//! is cancelled, its money returns to the buyer and the order shrinks to what moved, so that a buyer counts only
//! goods in transit as arriving. An order of which nothing moved leaves no row and no principal.

use super::{PeriodOrders, ProductionProjectionError, Result};
use babylon_material_circuit::{
    MaterialCatalog, MaterialCircuitState, OrderId, OrderRow, OutboundOrderId,
};
use babylon_tick::material_world::MaterialTickReceipts;
use std::collections::BTreeMap;

/// Cut each order the period's restocking accepted to the units sent, and give the units cancelled by order.
/// Nothing is cut without a market policy or without money.
///
/// # Errors
/// `State` for an accepted order with no row of the period or that sent more than it ordered.
pub(super) fn cancel(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    receipts: &MaterialTickReceipts,
    orders: &mut PeriodOrders,
) -> Result<BTreeMap<OutboundOrderId, u64>> {
    if catalog.market_clearing.is_none() || super::monetary(prior).is_none() {
        return Ok(BTreeMap::new());
    }
    let cancelled = cut(
        receipts
            .procurement
            .iter()
            .filter(|row| row.admitted_quantity > 0)
            .map(|row| row.order_id),
        &mut orders.deliveries,
    )?;
    for (id, &units) in &cancelled {
        if let OutboundOrderId::Delivery(order) = id {
            super::shrink(&mut orders.shrunk, *order, units)?;
        }
    }
    Ok(cancelled)
}

/// Each accepted order shrinks to what it sent; the units it did not send, by order.
fn cut(
    accepted: impl IntoIterator<Item = OrderId>,
    deliveries: &mut BTreeMap<OrderId, (OrderRow, OrderRow)>,
) -> Result<BTreeMap<OutboundOrderId, u64>> {
    let mut cancelled = BTreeMap::new();
    for id in accepted {
        let (_, after) = deliveries
            .get_mut(&id)
            .ok_or(ProductionProjectionError::State)?;
        let unsent = after
            .ordered
            .checked_sub(after.shipped)
            .ok_or(ProductionProjectionError::State)?;
        if unsent == 0 {
            continue;
        }
        after.ordered = after.shipped;
        cancelled.insert(OutboundOrderId::Delivery(id), unsent);
    }
    Ok(cancelled)
}

#[cfg(test)]
mod tests {
    use super::cut;
    use crate::production_projection::lifecycle::PeriodOrders;
    use crate::production_projection::ProductionProjectionError;
    use babylon_kernel::currency::Currency;
    use babylon_material_circuit::{
        AccountId, GoodId, OrderAccessMode, OrderId, OrderRow, OutboundOrderId, PurchaseEscrow,
        SiteId, UnitId,
    };
    use std::collections::{BTreeMap, BTreeSet};

    fn order(id: u8, ordered: u64, shipped: u64) -> OrderRow {
        OrderRow {
            order_id: OrderId::from_bytes([id; 32]),
            access_mode: OrderAccessMode::CommoditySale,
            buyer_site_id: SiteId::from_bytes([1; 32]),
            supplier_site_id: SiteId::from_bytes([2; 32]),
            good_id: GoodId::from_bytes([3; 32]),
            unit_id: UnitId::from_bytes([4; 32]),
            ordered,
            shipped,
            lost: 0,
            delivered: shipped,
            realized: shipped,
        }
    }

    fn deliveries(rows: &[OrderRow]) -> BTreeMap<OrderId, (OrderRow, OrderRow)> {
        rows.iter()
            .map(|row| (row.order_id, (row.clone(), row.clone())))
            .collect()
    }

    #[test]
    fn an_accepted_order_shrinks_to_what_it_sent() {
        let mut rows = deliveries(&[order(7, 10, 4), order(8, 5, 5), order(9, 6, 0)]);
        let ids = [7, 8, 9].map(|id| OrderId::from_bytes([id; 32]));
        let cancelled = cut(ids, &mut rows);
        assert_eq!(
            cancelled,
            Ok(BTreeMap::from([
                (OutboundOrderId::Delivery(ids[0]), 6),
                (OutboundOrderId::Delivery(ids[2]), 6),
            ]))
        );
        assert_eq!(rows[&ids[0]].1.ordered, 4);
        assert_eq!(rows[&ids[1]].1.ordered, 5);
        // Nothing moved: the order holds nothing, and the writer keeps no row of it.
        assert_eq!(rows[&ids[2]].1.ordered, 0);
        // The order before the period's moves is not touched.
        assert_eq!(rows[&ids[0]].0.ordered, 10);
    }

    #[test]
    fn an_accepted_order_without_a_row_is_refused() {
        let mut rows = deliveries(&[order(7, 10, 4)]);
        assert_eq!(
            cut([OrderId::from_bytes([8; 32])], &mut rows),
            Err(ProductionProjectionError::State)
        );
    }

    #[test]
    fn a_cut_principal_reserved_the_admission_and_refunded_the_cut() {
        let row = order(7, 4, 4);
        let orders = PeriodOrders {
            deliveries: deliveries(std::slice::from_ref(&row)),
            final_orders: BTreeMap::new(),
            services: BTreeMap::new(),
            early_retired: BTreeSet::new(),
            after_outbound: BTreeSet::new(),
            expired: BTreeMap::new(),
            shrunk: BTreeMap::new(),
        };
        let id = OutboundOrderId::Delivery(row.order_id);
        // Admitted for ten at seven a unit, cut to the four sent.
        let mut principal = PurchaseEscrow::new(
            id,
            AccountId::Site(row.buyer_site_id),
            AccountId::Site(row.supplier_site_id),
            10,
            Currency::from_micro_units(7),
        )
        .expect("a principal");
        principal.quantity = 4;
        let read = |admitted, amounts| {
            crate::production_projection::lifecycle::period::advance_purchase(
                principal.clone(),
                &orders,
                admitted,
                amounts,
            )
        };
        let settled = read(Some(6), [70, 28, 42]).expect("the cut is read");
        assert_eq!(
            (settled.quantity, settled.delivered, settled.refunded),
            (4, 4, 0)
        );
        // Without the refund of the units cut, or read as a whole admission of four.
        assert_eq!(
            read(Some(6), [70, 28, 0]),
            Err(ProductionProjectionError::State)
        );
        assert_eq!(
            read(Some(0), [70, 28, 42]),
            Err(ProductionProjectionError::State)
        );
    }
}
