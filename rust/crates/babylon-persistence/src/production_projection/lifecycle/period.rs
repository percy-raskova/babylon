//! Leaf implementation for the parent module; public paths stay on the parent.

use super::{equipment_pay, investment, services, unsent};

use super::super::ProductionProjectionError;

use babylon_kernel::currency::Currency;

use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, CircuitAccounting, FinalDemandOrder, HouseholdPurchasePolicy,
    MarketMoment, MaterialCatalog, MaterialCircuitState, MonetaryCircuit, MoneyLocation,
    MoneyTransferPurpose, OrderAccessMode, OrderId, OrderRow, OutboundOrderId, ProcurementReceipt,
    PurchaseEscrow, RecurringEconomy, ReplenishmentPolicy, RestockSizingReceipt,
};

use babylon_tick::material_world::MaterialTickReceipts;

use super::super::diagnostics::{self, Stage};
use babylon_material_circuit::GoodId;
use babylon_material_circuit::SiteId;
use babylon_material_circuit::UnitId;
use services::ServiceWitness;
use std::collections::{BTreeMap, BTreeSet};
use std::result::Result as StdResult;

pub(in crate::production_projection) type Result<T> = StdResult<T, ProductionProjectionError>;

pub(crate) struct PeriodOrders {
    pub deliveries: BTreeMap<OrderId, (OrderRow, OrderRow)>,
    pub final_orders: BTreeMap<OrderId, (FinalDemandOrder, FinalDemandOrder)>,
    pub(in crate::production_projection) services: BTreeMap<OrderId, ServiceWitness>,
    pub early_retired: BTreeSet<OutboundOrderId>,
    /// Positive investment admissions occur after both outbound passes.
    pub after_outbound: BTreeSet<OrderId>,
    pub expired: BTreeMap<OrderId, u64>,
    /// The units the period's rules took off an order after it moved, so that its closing row orders that much
    /// less than its opening row: a restocking order cut to what was sent (the writer's
    /// `recurring::firms::cancel_unsent`) and an equipment order's units not sent withdrawn where any maker fills
    /// an order (the writer's `equipment::makers::withdraw_unsent`).
    pub shrunk: BTreeMap<OrderId, u64>,
}

pub(in crate::production_projection) fn recurring(
    state: &MaterialCircuitState,
) -> Option<&RecurringEconomy> {
    match &state.accounting {
        CircuitAccounting::Monetary(book) => book.recurring.as_deref(),
        CircuitAccounting::PhysicalControl => None,
    }
}

pub(in crate::production_projection) fn monetary(
    state: &MaterialCircuitState,
) -> Option<&MonetaryCircuit> {
    match &state.accounting {
        CircuitAccounting::Monetary(book) => Some(book),
        CircuitAccounting::PhysicalControl => None,
    }
}

/// Add `units` to what the period's rules took off order `id` after it moved.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn shrink(shrunk: &mut BTreeMap<OrderId, u64>, id: OrderId, units: u64) -> Result<()> {
    let taken = shrunk.entry(id).or_default();
    *taken = taken
        .checked_add(units)
        .ok_or(ProductionProjectionError::Arithmetic)?;
    Ok(())
}

pub(in crate::production_projection) fn join(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    current: &MaterialCircuitState,
    receipts: &MaterialTickReceipts,
) -> Result<PeriodOrders> {
    if prior.period.checked_add(1) != Some(current.period) || receipts.resolve_tick != prior.period
    {
        return Err(ProductionProjectionError::History);
    }
    if monetary(prior).is_some() != monetary(current).is_some()
        || recurring(prior).is_some() != recurring(current).is_some()
    {
        return Err(ProductionProjectionError::State);
    }
    if monetary(prior).is_none()
        && (!receipts.money_transfers.is_empty()
            || !receipts.wage_accruals.is_empty()
            || !receipts.labor_use.is_empty())
    {
        return Err(ProductionProjectionError::State);
    }
    let mut orders = PeriodOrders {
        deliveries: BTreeMap::new(),
        final_orders: BTreeMap::new(),
        services: BTreeMap::new(),
        early_retired: BTreeSet::new(),
        after_outbound: BTreeSet::new(),
        expired: BTreeMap::new(),
        shrunk: BTreeMap::new(),
    };
    for row in &prior.orders {
        if orders
            .deliveries
            .insert(row.order_id, (row.clone(), row.clone()))
            .is_some()
        {
            return Err(ProductionProjectionError::State);
        }
    }
    for row in &prior.final_demand_orders {
        if orders
            .final_orders
            .insert(row.order_id, (row.clone(), row.clone()))
            .is_some()
        {
            return Err(ProductionProjectionError::State);
        }
    }
    let mut admissions = BTreeMap::new();
    admit_households(catalog, prior, receipts, &mut orders, &mut admissions)?;
    admit_firms(catalog, prior, receipts, &mut orders, &mut admissions)?;
    investment::admit(catalog, prior, receipts, &mut orders, &mut admissions)?;
    services::admit(
        catalog,
        prior,
        current,
        receipts,
        &mut orders,
        &mut admissions,
    )?;
    add_movements(receipts, &mut orders)?;
    for id in &orders.after_outbound {
        let (before, after) = orders
            .deliveries
            .get(id)
            .ok_or(ProductionProjectionError::State)?;
        if before != after {
            return Err(ProductionProjectionError::State);
        }
    }
    let cancelled = unsent::cancel(catalog, prior, receipts, &mut orders)?;
    equipment_pay::withdraw(catalog, prior, receipts, &mut orders)?;
    reconcile(prior, current, &mut orders)?;
    let equipment = equipment_pay::check(catalog, prior, current, receipts, &orders)?;
    check_purchases(
        prior,
        current,
        receipts,
        &orders,
        (&admissions, &equipment, &cancelled),
    )?;
    Ok(orders)
}

/// The goods purchase policies that owe a household-demand receipt: those of a product that is not a period
/// service and of which the account holds a stock row.
fn owing_policies<'a>(
    catalog: &MaterialCatalog,
    prior: &'a MaterialCircuitState,
) -> Vec<&'a HouseholdPurchasePolicy> {
    let policies = recurring(prior)
        .map(|rows| rows.household_purchases.as_slice())
        .unwrap_or_default();
    let services: BTreeSet<_> = catalog
        .commodities
        .iter()
        .filter(|r| {
            matches!(
                r.kind,
                babylon_material_circuit::CommodityKind::PeriodService { .. }
            )
        })
        .map(|r| (r.good_id, r.unit_id))
        .collect();
    // The writer leaves a policy alone whose account holds no stock row of the product (a bare want): such a
    // policy owes no receipt, and a receipt that names it is refused below as one nothing expects.
    let stocked: BTreeSet<_> = recurring(prior)
        .map(|rows| rows.household_stocks.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|r| (r.principal_id, r.good_id, r.unit_id))
        .collect();
    let policies: Vec<_> = policies
        .iter()
        .filter(|r| !services.contains(&(r.good_id, r.unit_id)))
        .filter(|r| stocked.contains(&(r.principal_id, r.good_id, r.unit_id)))
        .collect();
    policies
}

pub(in crate::production_projection) fn admit_households(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    receipts: &MaterialTickReceipts,
    orders: &mut PeriodOrders,
    admissions: &mut BTreeMap<OutboundOrderId, PurchaseEscrow>,
) -> Result<()> {
    let offers = offer_index(prior)?;
    // Every member of a household goods market pays its price: the posted one, or the short market's own.
    let cleared = cleared_prices(receipts, MarketMoment::HouseholdGoods)?;
    let policies = owing_policies(catalog, prior);
    let mut expected: BTreeMap<_, _> = policies
        .iter()
        .map(|row| {
            (
                (
                    row.principal_id,
                    row.good_id,
                    row.unit_id,
                    row.retailer_site_id,
                ),
                *row,
            )
        })
        .collect();
    // One row a seller: an account's product with several sellers holds a policy and a receipt for each.
    if expected.len() != policies.len() {
        return Err(ProductionProjectionError::State);
    }
    for row in &receipts.household_demand {
        let key = (row.principal_id, row.good_id, row.unit_id);
        let policy = expected
            .remove(&(key.0, key.1, key.2, row.retailer_site_id))
            .ok_or(ProductionProjectionError::State)?;
        let seller = (policy.retailer_site_id, row.good_id, row.unit_id);
        let posted = offers
            .get(&seller)
            .ok_or(ProductionProjectionError::State)?;
        let price = *cleared.get(&seller).unwrap_or(posted);
        if row.period != prior.period
            || row.order_id
                != babylon_material_circuit::household_order_id(
                    prior.period,
                    key,
                    policy.retailer_site_id,
                    babylon_material_circuit::household_key_is_shared(catalog, key),
                )
            || row.retailer_site_id != policy.retailer_site_id
            || row.unit_price != price
            || row.admitted_quantity > row.requested_quantity
            || row.requested_quantity > row.desired_quantity
            || row.requested_quantity > policy.maximum_purchase
            || (!policy.enabled && row.requested_quantity != 0)
            || row.fulfilled_quantity.checked_add(row.expired_quantity)
                != Some(row.admitted_quantity)
            || orders.final_orders.contains_key(&row.order_id)
        {
            return Err(ProductionProjectionError::State);
        }
        if row.admitted_quantity == 0 {
            continue;
        }
        let order = FinalDemandOrder {
            order_id: row.order_id,
            demand_principal_id: row.principal_id,
            retailer_site_id: row.retailer_site_id,
            good_id: row.good_id,
            unit_id: row.unit_id,
            ordered: row.admitted_quantity,
            fulfilled: 0,
        };
        orders
            .final_orders
            .insert(row.order_id, (order.clone(), order));
        orders.expired.insert(row.order_id, row.expired_quantity);
        let id = OutboundOrderId::LocalFinalDemand(row.order_id);
        let purchase = PurchaseEscrow::new(
            id,
            AccountId::Household(row.principal_id),
            AccountId::Site(row.retailer_site_id),
            row.admitted_quantity,
            row.unit_price,
        )
        .map_err(|_| ProductionProjectionError::State)?;
        if admissions.insert(id, purchase).is_some() {
            return Err(ProductionProjectionError::State);
        }
    }
    if !expected.is_empty() {
        return Err(ProductionProjectionError::State);
    }
    super::wants::admit_goods(
        catalog,
        prior.period,
        &want_sellers(prior),
        &offers,
        &receipts.household_wants,
        (orders, admissions),
    )
}

/// A want of a good is sold by a seller the account holds a purchase row for, stocked or not.
fn want_sellers(prior: &MaterialCircuitState) -> BTreeSet<(AccountId, OfferKey)> {
    recurring(prior)
        .map(|rows| rows.household_purchases.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|r| {
            (
                AccountId::Household(r.principal_id),
                (r.retailer_site_id, r.good_id, r.unit_id),
            )
        })
        .collect()
}

pub(in crate::production_projection) type OfferKey = (SiteId, GoodId, UnitId);

pub(in crate::production_projection) fn offer_index(
    prior: &MaterialCircuitState,
) -> Result<BTreeMap<OfferKey, Currency>> {
    let mut result = BTreeMap::new();
    for row in recurring(prior)
        .map(|rows| rows.offers.as_slice())
        .unwrap_or_default()
    {
        if row.unit_price.micro_units() <= 0
            || result
                .insert((row.site_id, row.good_id, row.unit_id), row.unit_price)
                .is_some()
        {
            return Err(ProductionProjectionError::State);
        }
    }
    Ok(result)
}

/// Whether restocking may ask the maker of a receipt over a supply way that no row of the buyer stands for (ADR392
/// B13): the policy asks what moved of the soonest makers, and the catalog gives the buyer the way.
pub(super) fn has_way_beside(catalog: &MaterialCatalog, row: &ProcurementReceipt) -> bool {
    let key = (
        row.buyer_site_id,
        row.supplier_site_id,
        row.good_id,
        row.unit_id,
    );
    let asked_for = catalog.market_clearing.as_ref().is_some_and(|policy| {
        policy.restock_moves_to_other_makers && policy.restock_soonest_maker_first
    });
    asked_for
        && catalog
            .supplier_routes
            .binary_search_by_key(&key, |way| {
                (
                    way.buyer_site_id,
                    way.supplier_site_id,
                    way.good_id,
                    way.unit_id,
                )
            })
            .is_ok()
}

/// Whether a procurement receipt of a way beside the buyer's rows holds what its decision used: its sizing row says
/// that all it asked had moved, to the largest target of the buyer's own rows of the good.
pub(super) fn asked_beside_the_rows(
    row: &ProcurementReceipt,
    own_target: Option<u64>,
    sizing: Option<&RestockSizingReceipt>,
) -> bool {
    let held = row.on_hand.checked_add(row.outstanding_inbound);
    let room = held.map(|held| row.target_stock.saturating_sub(held));
    own_target == Some(row.target_stock)
        && row.desired_quantity > 0
        && room.is_some_and(|room| row.desired_quantity <= room)
        && sizing.is_some_and(|sizing| {
            (sizing.target_stock, sizing.maximum_purchase) == (row.target_stock, 0)
                && sizing.moved_ask == row.desired_quantity
        })
}

/// The largest target that each buyer's own rows of a good were read with, `own` telling a row's receipt by its buyer,
/// maker, good and unit.
fn own_targets(
    receipts: &MaterialTickReceipts,
    own: impl Fn(&(SiteId, SiteId, GoodId, UnitId)) -> bool,
) -> BTreeMap<(SiteId, GoodId, UnitId), u64> {
    let mut targets = BTreeMap::new();
    for row in &receipts.procurement {
        let key = (
            row.buyer_site_id,
            row.supplier_site_id,
            row.good_id,
            row.unit_id,
        );
        if own(&key) {
            let target = targets.entry((key.0, key.2, key.3)).or_default();
            *target = row.target_stock.max(*target);
        }
    }
    targets
}

pub(in crate::production_projection) fn admit_firms(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    receipts: &MaterialTickReceipts,
    orders: &mut PeriodOrders,
    admissions: &mut BTreeMap<OutboundOrderId, PurchaseEscrow>,
) -> Result<()> {
    let offers = offer_index(prior)?;
    let policies = recurring(prior)
        .map(|rows| rows.replenishment.as_slice())
        .unwrap_or_default();
    let mut expected: BTreeMap<_, _> = policies
        .iter()
        .map(|row| {
            (
                (
                    row.buyer_site_id,
                    row.supplier_site_id,
                    row.good_id,
                    row.unit_id,
                ),
                row,
            )
        })
        .collect();
    if expected.len() != policies.len() {
        return Err(ProductionProjectionError::State);
    }
    let targets = own_targets(receipts, |key| expected.contains_key(key));
    let mut sizings = restock_sizings(receipts)?;
    let cleared = cleared_prices(receipts, MarketMoment::Restocking)?;
    for row in &receipts.procurement {
        let key = (
            row.buyer_site_id,
            row.supplier_site_id,
            row.good_id,
            row.unit_id,
        );
        let sizing = sizings.remove(&row.order_id);
        let decided = if let Some(policy) = expected.remove(&key) {
            sized_as_decided(row, policy, sizing)
        } else {
            let own = targets.get(&(key.0, key.2, key.3)).copied();
            has_way_beside(catalog, row) && asked_beside_the_rows(row, own, sizing)
        };
        if row.period != prior.period
            || row.order_id
                != babylon_material_circuit::recurring_procurement_order_id(
                    prior.period,
                    key.0,
                    key.1,
                    key.2,
                    key.3,
                )
            || Some(&row.unit_price) != restocked_at(row, &offers, &cleared)
            || !decided
            || row.admitted_quantity > row.desired_quantity
            || orders.deliveries.contains_key(&row.order_id)
        {
            return Err(ProductionProjectionError::State);
        }
        if row.admitted_quantity == 0 {
            continue;
        }
        let order = OrderRow {
            order_id: row.order_id,
            access_mode: OrderAccessMode::CommoditySale,
            buyer_site_id: key.0,
            supplier_site_id: key.1,
            good_id: key.2,
            unit_id: key.3,
            ordered: row.admitted_quantity,
            shipped: 0,
            delivered: 0,
            realized: 0,
            lost: 0,
        };
        orders
            .deliveries
            .insert(row.order_id, (order.clone(), order));
        let id = OutboundOrderId::Delivery(row.order_id);
        let purchase = PurchaseEscrow::new(
            id,
            AccountId::Site(key.0),
            AccountId::Site(key.1),
            row.admitted_quantity,
            row.unit_price,
        )
        .map_err(|_| ProductionProjectionError::State)?;
        if admissions.insert(id, purchase).is_some() {
            return Err(ProductionProjectionError::State);
        }
    }
    // A sizing row that names no procurement receipt of the period explains nothing.
    if !expected.is_empty() || !sizings.is_empty() {
        return Err(ProductionProjectionError::State);
    }
    Ok(())
}

/// The prices the short markets of one moment cleared at, by the seller's product, one row a market: a market
/// that was not short cleared at its posted price and has no receipt.
fn cleared_prices(
    receipts: &MaterialTickReceipts,
    moment: MarketMoment,
) -> Result<BTreeMap<OfferKey, Currency>> {
    let mut cleared = BTreeMap::new();
    for row in &receipts.market_clearings {
        if row.moment == moment
            && cleared
                .insert((row.site_id, row.good_id, row.unit_id), row.clearing_price)
                .is_some()
        {
            return Err(ProductionProjectionError::State);
        }
    }
    Ok(cleared)
}

/// The price of a restocking decision as the writer sets it: a row that was sold units pays what its maker's
/// market cleared at, which is the posted price where the market was not short; a row sold nothing holds the
/// posted price.
pub(super) fn restocked_at<'a>(
    row: &ProcurementReceipt,
    offers: &'a BTreeMap<OfferKey, Currency>,
    cleared: &'a BTreeMap<OfferKey, Currency>,
) -> Option<&'a Currency> {
    let seller = (row.supplier_site_id, row.good_id, row.unit_id);
    let posted = offers.get(&seller)?;
    if row.admitted_quantity == 0 {
        return Some(posted);
    }
    Some(cleared.get(&seller).unwrap_or(posted))
}

/// The period's restock sizing rows by procurement order: one a row at most.
fn restock_sizings(
    receipts: &MaterialTickReceipts,
) -> Result<BTreeMap<OrderId, &RestockSizingReceipt>> {
    let mut sizings = BTreeMap::new();
    for row in &receipts.adjustments {
        if let AdjustmentReceipt::RestockSizing(sizing) = row {
            if sizings.insert(sizing.order_id, sizing).is_some() {
                return Err(ProductionProjectionError::State);
            }
        }
    }
    Ok(sizings)
}

/// Whether a procurement receipt holds the figures its decision used: those of its sizing row where the pass
/// wrote one, else those of the stored policy. The writer writes a sizing row only where it sized the row to
/// other figures than the stored ones or the row asked its maker for what the buyer's other makers did not
/// sell, so a row that says neither is refused. The receipt's target is the decision's; what it asked, less what
/// it asked for the other makers, is no more than the decision's target less the stock held and inbound, and
/// no more than the most the decision buys.
pub(super) fn sized_as_decided(
    row: &ProcurementReceipt,
    policy: &ReplenishmentPolicy,
    sizing: Option<&RestockSizingReceipt>,
) -> bool {
    let stored = (policy.target_stock, policy.maximum_purchase);
    let (target, maximum, moved) = match sizing {
        Some(sizing) => {
            let sized = (sizing.target_stock, sizing.maximum_purchase);
            if sized == stored && sizing.moved_ask == 0 {
                return false;
            }
            (sized.0, sized.1, sizing.moved_ask)
        }
        None => (stored.0, stored.1, 0),
    };
    let Some(first) = row.desired_quantity.checked_sub(moved) else {
        return false;
    };
    let Some(held) = row.on_hand.checked_add(row.outstanding_inbound) else {
        return false;
    };
    row.target_stock == target && first <= maximum && first <= target.saturating_sub(held)
}

pub(in crate::production_projection) fn add(total: &mut u64, value: u64) -> Result<()> {
    if value == 0 {
        return Err(ProductionProjectionError::State);
    }
    *total = total
        .checked_add(value)
        .ok_or(ProductionProjectionError::Arithmetic)?;
    Ok(())
}

pub(in crate::production_projection) fn quantities(
    rows: impl Iterator<Item = (OrderId, u64)>,
) -> Result<BTreeMap<OrderId, u64>> {
    let mut result = BTreeMap::new();
    for (id, quantity) in rows {
        add(result.entry(id).or_default(), quantity)?;
    }
    Ok(result)
}

pub(in crate::production_projection) fn add_movements(
    receipts: &MaterialTickReceipts,
    orders: &mut PeriodOrders,
) -> Result<()> {
    add_transport_movements(receipts, orders)?;
    let mut outbound = BTreeSet::new();
    for row in &receipts.dispatches {
        if !outbound.insert(OutboundOrderId::Delivery(row.order_id)) {
            return Err(ProductionProjectionError::State);
        }
        add(
            &mut orders
                .deliveries
                .get_mut(&row.order_id)
                .ok_or(ProductionProjectionError::State)?
                .1
                .shipped,
            row.quantity,
        )?;
    }
    for row in &receipts.local_transfers {
        if !outbound.insert(OutboundOrderId::Delivery(row.order_id)) {
            return Err(ProductionProjectionError::State);
        }
        let value = &mut orders
            .deliveries
            .get_mut(&row.order_id)
            .ok_or(ProductionProjectionError::State)?
            .1;
        if (
            value.supplier_site_id,
            value.buyer_site_id,
            value.good_id,
            value.unit_id,
        ) != (
            row.supplier_site_id,
            row.buyer_site_id,
            row.good_id,
            row.unit_id,
        ) {
            return Err(ProductionProjectionError::State);
        }
        add(&mut value.shipped, row.quantity)?;
        add(&mut value.delivered, row.quantity)?;
        add(&mut value.realized, row.quantity)?;
    }
    for row in &receipts.local_fulfillments {
        if !outbound.insert(OutboundOrderId::LocalFinalDemand(row.order_id)) {
            return Err(ProductionProjectionError::State);
        }
        let value = &mut orders
            .final_orders
            .get_mut(&row.order_id)
            .ok_or(ProductionProjectionError::State)?
            .1;
        if (
            value.demand_principal_id,
            value.retailer_site_id,
            value.good_id,
            value.unit_id,
        ) != (
            row.demand_principal_id,
            row.retailer_site_id,
            row.good_id,
            row.unit_id,
        ) {
            return Err(ProductionProjectionError::State);
        }
        add(&mut value.fulfilled, row.quantity)?;
    }
    for row in &receipts.household_demand {
        let quantity = orders
            .final_orders
            .get(&row.order_id)
            .map_or(0, |(_, close)| close.fulfilled);
        if quantity != row.fulfilled_quantity {
            return Err(ProductionProjectionError::State);
        }
    }
    Ok(())
}

pub(in crate::production_projection) fn add_transport_movements(
    receipts: &MaterialTickReceipts,
    orders: &mut PeriodOrders,
) -> Result<()> {
    let arrivals = quantities(
        receipts
            .arrivals
            .iter()
            .map(|row| (row.order_id, row.quantity)),
    )?;
    if arrivals
        != quantities(
            receipts
                .deliveries
                .iter()
                .map(|row| (row.order_id, row.quantity)),
        )?
        || arrivals
            != quantities(
                receipts
                    .realizations
                    .iter()
                    .map(|row| (row.order_id, row.quantity)),
            )?
    {
        return Err(ProductionProjectionError::State);
    }
    for row in &receipts.losses {
        add(
            &mut orders
                .deliveries
                .get_mut(&row.order_id)
                .ok_or(ProductionProjectionError::State)?
                .1
                .lost,
            row.quantity,
        )?;
    }
    for row in &receipts.arrivals {
        add(
            &mut orders
                .deliveries
                .get_mut(&row.order_id)
                .ok_or(ProductionProjectionError::State)?
                .1
                .delivered,
            row.quantity,
        )?;
    }
    for row in &receipts.realizations {
        add(
            &mut orders
                .deliveries
                .get_mut(&row.order_id)
                .ok_or(ProductionProjectionError::State)?
                .1
                .realized,
            row.quantity,
        )?;
    }
    Ok(())
}

pub(in crate::production_projection) fn reconcile(
    prior: &MaterialCircuitState,
    current: &MaterialCircuitState,
    orders: &mut PeriodOrders,
) -> Result<()> {
    let in_transit: BTreeSet<_> = current.freight.iter().map(|lot| lot.order_id).collect();
    let mut actual: BTreeMap<_, _> = current
        .orders
        .iter()
        .map(|row| (row.order_id, row))
        .collect();
    if actual.len() != current.orders.len() {
        return Err(ProductionProjectionError::State);
    }
    for (id, (before, after)) in &orders.deliveries {
        if after.shipped > after.ordered
            || after
                .delivered
                .checked_add(after.lost)
                .is_none_or(|closed| closed > after.shipped)
            || after.realized > after.delivered
            || (monetary(prior).is_some() && after.realized != after.delivered)
        {
            return Err(ProductionProjectionError::State);
        }
        match actual.remove(id) {
            Some(row) if row == after => {}
            None if recurring(prior).is_some()
                && after.delivered.checked_add(after.lost) == Some(after.ordered)
                && !in_transit.contains(id) =>
            {
                if before.shipped == before.ordered {
                    orders.early_retired.insert(OutboundOrderId::Delivery(*id));
                }
            }
            _ => return Err(ProductionProjectionError::State),
        }
    }
    if !actual.is_empty() {
        return Err(ProductionProjectionError::State);
    }
    let mut actual: BTreeMap<_, _> = current
        .final_demand_orders
        .iter()
        .map(|row| (row.order_id, row))
        .collect();
    if actual.len() != current.final_demand_orders.len() {
        return Err(ProductionProjectionError::State);
    }
    for (id, (before, after)) in &orders.final_orders {
        if after.fulfilled > after.ordered {
            return Err(ProductionProjectionError::State);
        }
        match actual.remove(id) {
            Some(row) if row == after && !orders.expired.contains_key(id) => {}
            None if recurring(prior).is_some()
                && after
                    .fulfilled
                    .checked_add(orders.expired.get(id).copied().unwrap_or(0))
                    == Some(after.ordered) =>
            {
                if before.fulfilled == before.ordered {
                    orders
                        .early_retired
                        .insert(OutboundOrderId::LocalFinalDemand(*id));
                }
            }
            _ => return Err(ProductionProjectionError::State),
        }
    }
    if !actual.is_empty() {
        return Err(ProductionProjectionError::State);
    }
    Ok(())
}

pub(in crate::production_projection) fn check_cash(
    before: &MonetaryCircuit,
    after: &MonetaryCircuit,
    receipts: &MaterialTickReceipts,
) -> Result<()> {
    let mut cash: BTreeMap<_, _> = before
        .book
        .cash_accounts()
        .map(|(&id, &cash)| (id, cash.micro_units()))
        .collect();
    for transfer in &receipts.money_transfers {
        if transfer.debit.delta.micro_units() >= 0
            || transfer.credit.delta.micro_units() <= 0
            || transfer
                .debit
                .delta
                .micro_units()
                .checked_add(transfer.credit.delta.micro_units())
                != Some(0)
        {
            return Err(ProductionProjectionError::State);
        }
        for posting in [&transfer.debit, &transfer.credit] {
            if let MoneyLocation::Cash(id) = posting.location {
                let value = cash.get_mut(&id).ok_or(ProductionProjectionError::State)?;
                *value = value
                    .checked_add(posting.delta.micro_units())
                    .ok_or(ProductionProjectionError::Arithmetic)?;
                if *value < 0 {
                    return Err(ProductionProjectionError::State);
                }
            }
        }
    }
    let closing: BTreeMap<_, _> = after
        .book
        .cash_accounts()
        .map(|(&id, &cash)| (id, cash.micro_units()))
        .collect();
    if cash != closing {
        return Err(ProductionProjectionError::State);
    }
    Ok(())
}

/// Check the period's purchase principals. Those of equipment paid at delivery (`equipment`: each order's own,
/// its advance's record and its advance paid back) were checked by `equipment_pay::check` and are left out here,
/// with their orders and their money. An admission cut to what moved (`cancelled`, by `unsent::cancel`) holds the
/// units sent, having reserved the units admitted and refunded the units cut.
pub(in crate::production_projection) fn check_purchases(
    prior: &MaterialCircuitState,
    current: &MaterialCircuitState,
    receipts: &MaterialTickReceipts,
    orders: &PeriodOrders,
    (admissions, equipment, cancelled): (
        &BTreeMap<OutboundOrderId, PurchaseEscrow>,
        &BTreeSet<OutboundOrderId>,
        &BTreeMap<OutboundOrderId, u64>,
    ),
) -> Result<()> {
    let (Some(before), Some(after)) = (monetary(prior), monetary(current)) else {
        return Ok(());
    };
    check_cash(before, after, receipts)?;
    let mut closing: BTreeMap<_, _> = after
        .book
        .purchases()
        .filter(|row| !equipment.contains(&row.order))
        .map(|row| (row.order, row))
        .collect();
    let mut principals: BTreeMap<_, _> = before
        .book
        .purchases()
        .filter(|row| !equipment.contains(&row.order))
        .cloned()
        .map(|row| (row.order, row))
        .collect();
    for (id, row) in admissions {
        let mut row = row.clone();
        row.quantity = row
            .quantity
            .checked_sub(cancelled.get(id).copied().unwrap_or(0))
            .ok_or(ProductionProjectionError::State)?;
        if equipment.contains(id) || principals.insert(*id, row).is_some() {
            return Err(ProductionProjectionError::State);
        }
    }
    let paid_at_delivery = orders
        .deliveries
        .keys()
        .filter(|id| equipment.contains(&OutboundOrderId::Delivery(**id)))
        .count();
    if principals.len() + paid_at_delivery
        != orders.deliveries.len() + orders.final_orders.len() + orders.services.len()
    {
        return Err(ProductionProjectionError::State);
    }
    let active: BTreeSet<_> = current
        .orders
        .iter()
        .map(|row| OutboundOrderId::Delivery(row.order_id))
        .filter(|id| !equipment.contains(id))
        .chain(
            current
                .final_demand_orders
                .iter()
                .map(|row| OutboundOrderId::LocalFinalDemand(row.order_id)),
        )
        .collect();
    let active: BTreeSet<_> = active
        .into_iter()
        .chain(
            current
                .service_orders
                .iter()
                .map(|r| OutboundOrderId::Service(r.order_id)),
        )
        .collect();
    if active.iter().ne(closing.keys()) {
        return Err(ProductionProjectionError::State);
    }
    let mut amounts = purchase_amounts(receipts, &principals, equipment)?;
    for (id, mut principal) in principals {
        let admitted = admissions
            .contains_key(&id)
            .then(|| cancelled.get(&id).copied().unwrap_or(0));
        principal = advance_purchase(
            principal,
            orders,
            admitted,
            amounts.remove(&id).unwrap_or_default(),
        )?;
        match closing.remove(&id) {
            Some(value) if *value == principal => {}
            None if (recurring(prior).is_some() || matches!(id, OutboundOrderId::Service(_)))
                && principal.delivered.checked_add(principal.refunded)
                    == Some(principal.quantity) => {}
            _ => return Err(ProductionProjectionError::State),
        }
    }
    if !closing.is_empty() || !amounts.is_empty() {
        return Err(ProductionProjectionError::State);
    }
    Ok(())
}

/// The money each principal moved in the period: reserved, settled and refunded. The principals of `checked`
/// are left out.
pub(in crate::production_projection) fn purchase_amounts(
    receipts: &MaterialTickReceipts,
    principals: &BTreeMap<OutboundOrderId, PurchaseEscrow>,
    checked: &BTreeSet<OutboundOrderId>,
) -> Result<BTreeMap<OutboundOrderId, [i128; 3]>> {
    let mut amounts = BTreeMap::<_, [i128; 3]>::new();
    for row in &receipts.money_transfers {
        let (id, offset) = match row.purpose {
            MoneyTransferPurpose::PurchaseReservation(id) => (id, 0),
            MoneyTransferPurpose::DeliverySettlement(id) => (id, 1),
            MoneyTransferPurpose::PurchaseRefund(id) => (id, 2),
            _ => continue,
        };
        if checked.contains(&id) {
            continue;
        }
        let principal = principals
            .get(&id)
            .ok_or(ProductionProjectionError::State)?;
        let (debit, credit) = match offset {
            0 => (
                MoneyLocation::Cash(principal.buyer),
                MoneyLocation::PurchaseReserve(id),
            ),
            1 => (
                MoneyLocation::PurchaseReserve(id),
                MoneyLocation::Cash(principal.seller),
            ),
            _ => (
                MoneyLocation::PurchaseReserve(id),
                MoneyLocation::Cash(principal.buyer),
            ),
        };
        let value = row.credit.delta.micro_units();
        if value <= 0
            || row.debit.delta.micro_units().checked_add(value) != Some(0)
            || (row.debit.location, row.credit.location) != (debit, credit)
        {
            return Err(ProductionProjectionError::State);
        }
        let total = &mut amounts.entry(id).or_default()[offset];
        *total = total
            .checked_add(value)
            .ok_or(ProductionProjectionError::Arithmetic)?;
    }
    Ok(amounts)
}

/// One principal carried through the period's money. `admitted` is `Some` for a principal admitted in the
/// period, with the units cut from it after the pass (reserved at admission, then refunded); `None` otherwise.
pub(in crate::production_projection) fn advance_purchase(
    mut principal: PurchaseEscrow,
    orders: &PeriodOrders,
    admitted: Option<u64>,
    amounts: [i128; 3],
) -> Result<PurchaseEscrow> {
    let id = principal.order;
    let (delivered, refunded, buyer, seller, quantity) = match id {
        OutboundOrderId::Service(id) => {
            let witness = orders
                .services
                .get(&id)
                .ok_or(ProductionProjectionError::State)?;
            (
                witness.performed,
                witness.expired,
                witness.order.buyer,
                AccountId::Site(witness.order.provider_site_id),
                witness.order.quantity,
            )
        }
        OutboundOrderId::Delivery(id) => {
            let (_, row) = orders
                .deliveries
                .get(&id)
                .ok_or(ProductionProjectionError::State)?;
            (
                row.delivered,
                row.lost,
                AccountId::Site(row.buyer_site_id),
                AccountId::Site(row.supplier_site_id),
                row.ordered,
            )
        }
        OutboundOrderId::LocalFinalDemand(id) => {
            let (_, row) = orders
                .final_orders
                .get(&id)
                .ok_or(ProductionProjectionError::State)?;
            (
                row.fulfilled,
                orders.expired.get(&id).copied().unwrap_or(0),
                AccountId::Household(row.demand_principal_id),
                AccountId::Site(row.retailer_site_id),
                row.ordered,
            )
        }
    };
    if (principal.buyer, principal.seller, principal.quantity) != (buyer, seller, quantity) {
        return Err(ProductionProjectionError::State);
    }
    let amount = |quantity: u64| {
        principal
            .unit_price
            .micro_units()
            .checked_mul(i128::from(quantity))
            .ok_or(ProductionProjectionError::Arithmetic)
    };
    let cut = admitted.unwrap_or(0);
    let expected = [
        match admitted {
            Some(units) => amount(
                quantity
                    .checked_add(units)
                    .ok_or(ProductionProjectionError::Arithmetic)?,
            )?,
            None => 0,
        },
        amount(
            delivered
                .checked_sub(principal.delivered)
                .ok_or(ProductionProjectionError::State)?,
        )?,
        amount(
            refunded
                .checked_sub(principal.refunded)
                .ok_or(ProductionProjectionError::State)?
                .checked_add(cut)
                .ok_or(ProductionProjectionError::Arithmetic)?,
        )?,
    ];
    if amounts != expected {
        return Err(ProductionProjectionError::State);
    }
    principal.delivered = delivered;
    principal.refunded = refunded;
    Ok(principal)
}

/// Authenticate active and ephemeral principals before a committed period enters history.
pub(crate) fn validate_period(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    current: &MaterialCircuitState,
    receipt: &MaterialTickReceipts,
) -> Result<PeriodOrders> {
    let orders = diagnostics::projection(
        Stage::LifecycleOrders,
        receipt.resolve_tick,
        join(catalog, prior, current, receipt),
    )?;
    validate_joined(catalog, prior, current, receipt, &orders)?;
    Ok(orders)
}

/// [`validate_period`] for a period whose orders are joined already.
///
/// # Errors
/// As [`validate_period`].
pub(crate) fn validate_joined(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    current: &MaterialCircuitState,
    receipt: &MaterialTickReceipts,
    orders: &PeriodOrders,
) -> Result<()> {
    let tick = receipt.resolve_tick;
    diagnostics::projection(
        Stage::LifecycleServices,
        tick,
        super::super::services::validate(catalog, prior, current, receipt),
    )?;
    diagnostics::projection(
        Stage::LifecycleEquipment,
        tick,
        super::super::equipment::validate(catalog, prior, current, receipt),
    )?;
    diagnostics::projection(
        Stage::LifecyclePrices,
        tick,
        super::super::prices::validate(catalog, prior, current, receipt, orders),
    )?;
    if recurring(prior).is_some() {
        diagnostics::projection(
            Stage::LifecycleHouseholds,
            tick,
            super::super::households::completed_balances(catalog, prior, current, receipt),
        )?;
    }
    Ok(())
}
