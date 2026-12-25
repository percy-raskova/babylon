//! Authenticated native order movements shared by capacity and merchant accounts.
//! These joins check committed facts; they never allocate or predict a shipment.

use super::lifecycle::PeriodOrders;
use super::ProductionProjectionError;
use crate::production_observation::ProductionOutboundKind;
use babylon_material_circuit::{
    GoodId, MaterialCatalog, MaterialCircuitState, OrderId, OrderRow, OutboundOrderId, RouteId,
    SiteId, SupplierRoute, SupplierTransport, UnitId,
};
use babylon_tick::material_world::MaterialTickReceipts;
use std::collections::BTreeMap;
use std::result::Result as StdResult;

type Result<T> = StdResult<T, ProductionProjectionError>;

#[derive(Clone)]
pub(super) struct OutboundFact {
    pub id: OutboundOrderId,
    pub site: SiteId,
    pub buyer: Option<SiteId>,
    pub good: GoodId,
    pub unit: UnitId,
    pub route: Option<RouteId>,
    pub transport: Option<SupplierTransport>,
    pub requested: u64,
    pub quantity: u64,
    /// What the period's rules took off the order after it moved.
    pub withdrawn: u64,
    pub remaining: u64,
    pub grams_per_unit: u64,
}

pub(super) fn mass(catalog: &MaterialCatalog, good: GoodId, unit: UnitId) -> Result<u64> {
    let mut rows = catalog
        .commodities
        .iter()
        .filter(|row| row.good_id == good && row.unit_id == unit);
    let row = rows.next().ok_or(ProductionProjectionError::State)?;
    if rows.next().is_some() {
        return Err(ProductionProjectionError::State);
    }
    row.grams_per_unit()
        .map_err(|_| ProductionProjectionError::State)
}

/// One completed period's orders and what moved on them. The accounts of a period read the same join: a played
/// country holds some two hundred thousand orders, and joining them again for each account took half of a read.
pub(crate) struct CompletedPeriod {
    pub(super) orders: PeriodOrders,
    pub(super) facts: Vec<OutboundFact>,
}

impl CompletedPeriod {
    pub(crate) const fn orders(&self) -> &PeriodOrders {
        &self.orders
    }
}

/// The join `given` for this pair of states, or the pair's own, kept in `own`.
///
/// # Errors
/// As [`complete`].
pub(super) fn completed<'a>(
    given: Option<&'a CompletedPeriod>,
    own: &'a mut Option<CompletedPeriod>,
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    current: &MaterialCircuitState,
    receipt: &MaterialTickReceipts,
) -> Result<&'a CompletedPeriod> {
    match given {
        Some(period) => Ok(period),
        None => Ok(own.insert(complete(catalog, prior, current, receipt)?)),
    }
}

/// Join a completed period's orders, and read what moved on each.
///
/// # Errors
/// `History` for states that are not the period's opening and close; `State` or `Arithmetic` for receipts that do
/// not carry one to the other.
pub(crate) fn complete(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    current: &MaterialCircuitState,
    receipt: &MaterialTickReceipts,
) -> Result<CompletedPeriod> {
    if prior.period.checked_add(1) != Some(current.period) || receipt.resolve_tick != prior.period {
        return Err(ProductionProjectionError::History);
    }
    if !same_rows(
        &prior.final_demand_principals,
        &current.final_demand_principals,
    ) {
        return Err(ProductionProjectionError::State);
    }
    let orders = super::lifecycle::join(catalog, prior, current, receipt)?;
    let mut facts = delivery_facts(catalog, &orders, receipt)?;
    facts.extend(final_facts(catalog, &orders, receipt)?);
    Ok(CompletedPeriod { orders, facts })
}

pub(super) fn same_rows<T: Clone + Ord>(before: &[T], after: &[T]) -> bool {
    let mut before = before.to_vec();
    let mut after = after.to_vec();
    before.sort_unstable();
    after.sort_unstable();
    before == after
}

type RelationKey = (SiteId, SiteId, GoodId, UnitId);

fn supplier_relations(catalog: &MaterialCatalog) -> Result<BTreeMap<RelationKey, &SupplierRoute>> {
    let mut relations = BTreeMap::new();
    for r in &catalog.supplier_routes {
        if relations
            .insert(
                (r.buyer_site_id, r.supplier_site_id, r.good_id, r.unit_id),
                r,
            )
            .is_some()
        {
            return Err(ProductionProjectionError::State);
        }
    }
    Ok(relations)
}

fn delivery_facts(
    catalog: &MaterialCatalog,
    orders: &PeriodOrders,
    receipt: &MaterialTickReceipts,
) -> Result<Vec<OutboundFact>> {
    let mut next = BTreeMap::new();
    for (_, row) in orders.deliveries.values().filter(|(row, _)| {
        !orders
            .early_retired
            .contains(&OutboundOrderId::Delivery(row.order_id))
            && !orders.after_outbound.contains(&row.order_id)
    }) {
        if next.insert(row.order_id, row).is_some() {
            return Err(ProductionProjectionError::State);
        }
    }
    let mut dispatches = BTreeMap::new();
    for row in &receipt.dispatches {
        if row.quantity == 0 || dispatches.insert(row.order_id, row).is_some() {
            return Err(ProductionProjectionError::State);
        }
    }
    let mut local = BTreeMap::new();
    for row in &receipt.local_transfers {
        if row.quantity == 0 || local.insert(row.order_id, row).is_some() {
            return Err(ProductionProjectionError::State);
        }
    }
    let relations = supplier_relations(catalog)?;
    let mut facts = Vec::new();
    for (order, _) in orders.deliveries.values().filter(|(row, _)| {
        !orders
            .early_retired
            .contains(&OutboundOrderId::Delivery(row.order_id))
            && !orders.after_outbound.contains(&row.order_id)
    }) {
        let closing = next
            .remove(&order.order_id)
            .ok_or(ProductionProjectionError::State)?;
        let route = relations
            .get(&(
                order.buyer_site_id,
                order.supplier_site_id,
                order.good_id,
                order.unit_id,
            ))
            .copied();
        let dispatch = dispatches.remove(&order.order_id);
        let transfer = local.remove(&order.order_id);
        let quantity = match route.map(|row| row.transport_kind) {
            Some(SupplierTransport::Staged) if transfer.is_none() => {
                if dispatch.is_some_and(|row| Some(row.route_id) != route.map(|row| row.route_id)) {
                    return Err(ProductionProjectionError::State);
                }
                dispatch.map_or(0, |row| row.quantity)
            }
            Some(SupplierTransport::Local) if dispatch.is_none() => {
                if transfer.is_some_and(|row| {
                    row.supplier_site_id != order.supplier_site_id
                        || row.buyer_site_id != order.buyer_site_id
                        || row.good_id != order.good_id
                        || row.unit_id != order.unit_id
                }) {
                    return Err(ProductionProjectionError::State);
                }
                transfer.map_or(0, |row| row.quantity)
            }
            None if dispatch.is_none() && transfer.is_none() => 0,
            _ => return Err(ProductionProjectionError::State),
        };
        if order.supplier_site_id != closing.supplier_site_id
            || order.buyer_site_id != closing.buyer_site_id
            || order.good_id != closing.good_id
            || order.unit_id != closing.unit_id
            || ordered_at_close(order, &orders.shrunk) != Some(closing.ordered)
            || order.access_mode != closing.access_mode
            || order.shipped.checked_add(quantity) != Some(closing.shipped)
        {
            return Err(ProductionProjectionError::State);
        }
        facts.push(OutboundFact {
            id: OutboundOrderId::Delivery(order.order_id),
            site: order.supplier_site_id,
            buyer: Some(order.buyer_site_id),
            good: order.good_id,
            unit: order.unit_id,
            route: route.map(|row| row.route_id),
            transport: route.map(|row| row.transport_kind),
            requested: order
                .ordered
                .checked_sub(order.shipped)
                .ok_or(ProductionProjectionError::State)?,
            quantity,
            withdrawn: orders.shrunk.get(&order.order_id).copied().unwrap_or(0),
            remaining: closing
                .ordered
                .checked_sub(closing.shipped)
                .ok_or(ProductionProjectionError::State)?,
            grams_per_unit: mass(catalog, order.good_id, order.unit_id)?,
        });
    }
    if !next.is_empty() || !dispatches.is_empty() || !local.is_empty() {
        return Err(ProductionProjectionError::State);
    }
    Ok(facts)
}

/// What an order closes the period ordering: what it opened ordering, less what the period's rules took off it
/// after it moved (a restocking order cut to what was sent, an equipment order's unsent units withdrawn).
pub(in crate::production_projection) fn ordered_at_close(
    order: &OrderRow,
    shrunk: &BTreeMap<OrderId, u64>,
) -> Option<u64> {
    order
        .ordered
        .checked_sub(shrunk.get(&order.order_id).copied().unwrap_or(0))
}

fn final_facts(
    catalog: &MaterialCatalog,
    orders: &PeriodOrders,
    receipt: &MaterialTickReceipts,
) -> Result<Vec<OutboundFact>> {
    let mut next = BTreeMap::new();
    for (_, row) in orders.final_orders.values().filter(|(row, _)| {
        !orders
            .early_retired
            .contains(&OutboundOrderId::LocalFinalDemand(row.order_id))
    }) {
        if next.insert(row.order_id, row).is_some() {
            return Err(ProductionProjectionError::State);
        }
    }
    let mut movements = BTreeMap::new();
    for row in &receipt.local_fulfillments {
        if row.quantity == 0 || movements.insert(row.order_id, row).is_some() {
            return Err(ProductionProjectionError::State);
        }
    }
    let mut facts = Vec::new();
    for (order, _) in orders.final_orders.values().filter(|(row, _)| {
        !orders
            .early_retired
            .contains(&OutboundOrderId::LocalFinalDemand(row.order_id))
    }) {
        let closing = next
            .remove(&order.order_id)
            .ok_or(ProductionProjectionError::State)?;
        let movement = movements.remove(&order.order_id);
        let quantity = movement.map_or(0, |row| row.quantity);
        if order.retailer_site_id != closing.retailer_site_id
            || order.demand_principal_id != closing.demand_principal_id
            || order.good_id != closing.good_id
            || order.unit_id != closing.unit_id
            || order.ordered != closing.ordered
            || order.fulfilled.checked_add(quantity) != Some(closing.fulfilled)
            || movement.is_some_and(|row| {
                row.retailer_site_id != order.retailer_site_id
                    || row.demand_principal_id != order.demand_principal_id
                    || row.good_id != order.good_id
                    || row.unit_id != order.unit_id
            })
        {
            return Err(ProductionProjectionError::State);
        }
        facts.push(OutboundFact {
            id: OutboundOrderId::LocalFinalDemand(order.order_id),
            site: order.retailer_site_id,
            buyer: None,
            good: order.good_id,
            unit: order.unit_id,
            route: None,
            transport: None,
            requested: order
                .ordered
                .checked_sub(order.fulfilled)
                .ok_or(ProductionProjectionError::State)?,
            quantity,
            withdrawn: 0,
            remaining: closing
                .ordered
                .checked_sub(closing.fulfilled)
                .ok_or(ProductionProjectionError::State)?,
            grams_per_unit: mass(catalog, order.good_id, order.unit_id)?,
        });
    }
    if !next.is_empty() || !movements.is_empty() {
        return Err(ProductionProjectionError::State);
    }
    Ok(facts)
}

pub(super) fn identity(id: OutboundOrderId) -> Result<(OrderId, ProductionOutboundKind)> {
    Ok(match id {
        OutboundOrderId::Delivery(id) => (id, ProductionOutboundKind::Delivery),
        OutboundOrderId::LocalFinalDemand(id) => (id, ProductionOutboundKind::LocalFinalDemand),
        OutboundOrderId::Service(_) => return Err(ProductionProjectionError::State),
    })
}

#[cfg(test)]
mod tests {
    use super::ordered_at_close;
    use babylon_material_circuit::{GoodId, OrderAccessMode, OrderId, OrderRow, SiteId, UnitId};
    use std::collections::BTreeMap;

    fn order(id: u8, ordered: u64) -> OrderRow {
        OrderRow {
            order_id: OrderId::from_bytes([id; 32]),
            access_mode: OrderAccessMode::CommoditySale,
            buyer_site_id: SiteId::from_bytes([1; 32]),
            supplier_site_id: SiteId::from_bytes([2; 32]),
            good_id: GoodId::from_bytes([3; 32]),
            unit_id: UnitId::from_bytes([4; 32]),
            ordered,
            shipped: 0,
            lost: 0,
            delivered: 0,
            realized: 0,
        }
    }

    #[test]
    fn an_order_closes_ordering_what_the_period_did_not_take_off_it() {
        let shrunk = BTreeMap::from([(OrderId::from_bytes([7; 32]), 6)]);
        // Cut from ten to the four sent.
        assert_eq!(ordered_at_close(&order(7, 10), &shrunk), Some(4));
        // An order no rule cut closes as it opened.
        assert_eq!(ordered_at_close(&order(8, 10), &shrunk), Some(10));
        // More taken off than was ordered is no close at all.
        assert_eq!(ordered_at_close(&order(7, 5), &shrunk), None);
    }
}
