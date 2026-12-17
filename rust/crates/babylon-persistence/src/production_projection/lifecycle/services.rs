//! Authenticate transient service principals against captured reach and policies.
use super::{PeriodOrders, ProductionProjectionError, Result};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, CommodityKind, FinalDemandPrincipalId, GoodId, HouseholdWantReceipt, MarketMoment,
    MaterialCatalog, MaterialCircuitState, OrderId, OutboundOrderId, PurchaseEscrow, ServiceOrder,
    ServicePerformanceReceipt, SiteId, UnitId, WantTier,
};
use babylon_tick::material_world::MaterialTickReceipts;
use std::collections::{BTreeMap, BTreeSet};
pub(super) type Key = (AccountId, SiteId, GoodId, UnitId);

pub(crate) struct ServiceWitness {
    pub order: ServiceOrder,
    pub performed: u64,
    pub expired: u64,
}
pub(super) struct Request {
    pub(super) key: Key,
    pub(super) maximum: u64,
    pub(super) price: Currency,
}

pub(super) fn admit(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    current: &MaterialCircuitState,
    receipts: &MaterialTickReceipts,
    orders: &mut PeriodOrders,
    admissions: &mut BTreeMap<OutboundOrderId, PurchaseEscrow>,
) -> Result<()> {
    let purchases: BTreeMap<_, _> = super::monetary(prior)
        .into_iter()
        .flat_map(|economy| economy.book.purchases())
        .map(|p| (p.order, p))
        .collect();
    let mut due = standing(prior, current, orders)?;
    let mut generated = Generated::of(catalog, prior, receipts, &purchases)?;
    let connections: BTreeSet<_> = prior
        .service_connections
        .iter()
        .map(|r| (r.buyer, r.provider_site_id, r.good_id, r.unit_id))
        .collect();
    let mut seen = BTreeSet::new();
    for row in &receipts.service_performance {
        row.validate()
            .map_err(|_| ProductionProjectionError::State)?;
        let key = (row.buyer, row.provider_site_id, row.good_id, row.unit_id);
        // A request its own provider could not fill is sold on by a provider the buyer has no connection to.
        let sold_on = generated.rematches.takes(row);
        if row.period != prior.period
            || !seen.insert(row.order_id)
            || !(sold_on || connections.contains(&key))
        {
            return Err(ProductionProjectionError::State);
        }
        if let Some(order) = due.remove(&row.order_id) {
            let purchase = purchases
                .get(&OutboundOrderId::Service(row.order_id))
                .ok_or(ProductionProjectionError::State)?;
            if key
                != (
                    order.buyer,
                    order.provider_site_id,
                    order.good_id,
                    order.unit_id,
                )
                || row.admitted_quantity != order.quantity
                || row.requested_quantity != order.quantity
                || row.unit_price != purchase.unit_price
            {
                return Err(ProductionProjectionError::State);
            }
        } else {
            if !(sold_on || generated.explains(row, key))
                || orders.services.contains_key(&row.order_id)
            {
                return Err(ProductionProjectionError::State);
            }
            if row.admitted_quantity == 0 {
                continue;
            }
            admit_generated(row, orders, admissions)?;
        }
        let witness = orders
            .services
            .get_mut(&row.order_id)
            .ok_or(ProductionProjectionError::State)?;
        witness.performed = row.performed_quantity;
        witness.expired = row.expired_quantity;
    }
    if !due.is_empty() || generated.left_unanswered() {
        return Err(ProductionProjectionError::State);
    }
    Ok(())
}

/// The orders standing at the open join the period's witnesses; those due this period are returned, and those
/// of a later period must stand unchanged at the close.
fn standing<'a>(
    prior: &'a MaterialCircuitState,
    current: &MaterialCircuitState,
    orders: &mut PeriodOrders,
) -> Result<BTreeMap<OrderId, &'a ServiceOrder>> {
    let mut due = BTreeMap::new();
    let mut future = BTreeMap::new();
    for order in &prior.service_orders {
        if order.performance_period < prior.period
            || orders
                .services
                .insert(
                    order.order_id,
                    ServiceWitness {
                        order: order.clone(),
                        performed: 0,
                        expired: 0,
                    },
                )
                .is_some()
        {
            return Err(ProductionProjectionError::State);
        }
        if order.performance_period == prior.period {
            due.insert(order.order_id, order);
        } else {
            future.insert(order.order_id, order);
        }
    }
    let actual: BTreeMap<_, _> = current
        .service_orders
        .iter()
        .map(|r| (r.order_id, r))
        .collect();
    if actual.len() != current.service_orders.len() || actual != future {
        return Err(ProductionProjectionError::State);
    }
    Ok(due)
}

/// What explains a performance row of an order that did not stand at the open: a policy's request of the
/// period, a household's want row, or a request sold on by another provider.
struct Generated<'a> {
    expected: BTreeMap<OrderId, Request>,
    wants: BTreeMap<OrderId, &'a HouseholdWantReceipt>,
    wholes: BTreeMap<WholeKey, u64>,
    cleared: BTreeMap<(SiteId, GoodId, UnitId), Currency>,
    rematches: Rematches,
    /// Whether a badly short market serves its workplaces first at the posted price (PER-395).
    workplaces_first: bool,
}

impl<'a> Generated<'a> {
    fn of(
        catalog: &MaterialCatalog,
        prior: &MaterialCircuitState,
        receipts: &'a MaterialTickReceipts,
        purchases: &BTreeMap<OutboundOrderId, &PurchaseEscrow>,
    ) -> Result<Self> {
        let expected = requests(catalog, prior, purchases)?;
        let wants = service_wants(catalog, receipts)?;
        Ok(Self {
            wholes: whole_wants(&wants)?,
            cleared: service_prices(receipts)?,
            rematches: Rematches::of(catalog, prior, &expected, receipts)?,
            workplaces_first: catalog
                .market_clearing
                .as_ref()
                .is_some_and(|policy| policy.services_serve_workplaces_first),
            expected,
            wants,
        })
    }

    /// Whether `row` is a policy's request of the period or the order of a want row; either is used up.
    fn explains(&mut self, row: &ServicePerformanceReceipt, key: Key) -> bool {
        match self.expected.remove(&row.order_id) {
            Some(request) => {
                let seller = (row.provider_site_id, row.good_id, row.unit_id);
                request.key == key
                    && is_the_request_s_price(
                        row,
                        &request,
                        self.cleared.get(&seller).copied(),
                        self.workplaces_first,
                    )
                    && row.requested_quantity <= request.maximum
            }
            // An order no policy asks for is a household's want of a service: its want row explains it.
            None => self.wants.remove(&row.order_id).is_some_and(|want| {
                is_the_want_s(row, want, self.wholes.get(&whole_key(want)).copied())
            }),
        }
    }

    /// Whether a request has no row, or a want of a service bought units of nobody: no performance row.
    fn left_unanswered(&self) -> bool {
        !self.expected.is_empty() || self.wants.values().any(|want| want.bought_quantity > 0)
    }
}

/// Whether `row` paid what its request pays: the price its market cleared at where the market was short, else the
/// posted price. Where the policy serves workplaces first (PER-395), a badly short market serves a business's
/// request at the posted price before anyone bids (`services/first.rs` of the writer), so a business's row in a
/// short market may also hold the posted price. A household's request is never served first.
pub(super) fn is_the_request_s_price(
    row: &ServicePerformanceReceipt,
    request: &Request,
    cleared: Option<Currency>,
    workplaces_first: bool,
) -> bool {
    let first = workplaces_first && matches!(row.buyer, AccountId::Site(_));
    row.unit_price == cleared.unwrap_or(request.price) || (first && row.unit_price == request.price)
}

/// What the businesses' requests left unmet at their own providers, and the posted prices another provider
/// sells them on at: the writer's rematch (`services/rematch.rs`), read back from the period's own rows.
pub(super) struct Rematches {
    /// The requests of each business for a product: the order and its own provider.
    bases: BTreeMap<(AccountId, GoodId, UnitId), Vec<(OrderId, SiteId)>>,
    /// What each request asked and was not admitted, less what other providers have sold it since.
    unmet: BTreeMap<OrderId, u64>,
    /// Each provider's posted price.
    posted: BTreeMap<(SiteId, GoodId, UnitId), Currency>,
}

impl Rematches {
    /// The requests a rematch may serve: none unless the market policy takes service inputs from the market.
    fn of(
        catalog: &MaterialCatalog,
        prior: &MaterialCircuitState,
        expected: &BTreeMap<OrderId, Request>,
        receipts: &MaterialTickReceipts,
    ) -> Result<Self> {
        let asked = catalog
            .market_clearing
            .as_ref()
            .is_some_and(|policy| policy.service_inputs_from_the_market);
        if !asked {
            return Ok(Self::over(&BTreeMap::new(), &[], BTreeMap::new()));
        }
        Ok(Self::over(
            expected,
            &receipts.service_performance,
            super::offer_index(prior)?,
        ))
    }

    /// The businesses' requests among `expected`, with what the period's rows left unmet of each.
    pub(super) fn over(
        expected: &BTreeMap<OrderId, Request>,
        rows: &[ServicePerformanceReceipt],
        posted: BTreeMap<(SiteId, GoodId, UnitId), Currency>,
    ) -> Self {
        let mut bases = BTreeMap::<_, Vec<_>>::new();
        for (&order, request) in expected {
            let (buyer, provider, good, unit) = request.key;
            if matches!(buyer, AccountId::Site(_)) {
                bases
                    .entry((buyer, good, unit))
                    .or_default()
                    .push((order, provider));
            }
        }
        let unmet = rows
            .iter()
            .filter(|row| expected.contains_key(&row.order_id))
            .map(|row| {
                (
                    row.order_id,
                    row.requested_quantity.saturating_sub(row.admitted_quantity),
                )
            })
            .collect();
        Self {
            bases,
            unmet,
            posted,
        }
    }

    /// Whether `row` is a rematch as the writer makes one, and if so takes its units from what its request
    /// left unmet: the order named by a request of the same business and product and by this provider, which
    /// is not the request's own; asked and admitted alike, above nothing; at the provider's posted price; and
    /// no more, with the request's other rematches, than the request asked and was not admitted.
    pub(super) fn takes(&mut self, row: &ServicePerformanceReceipt) -> bool {
        let Some(requests) = self.bases.get(&(row.buyer, row.good_id, row.unit_id)) else {
            return false;
        };
        let Some(&(base, _)) = requests.iter().find(|&&(base, own)| {
            own != row.provider_site_id
                && row.order_id
                    == babylon_material_circuit::recurring_service_rematch_order_id(
                        base,
                        row.provider_site_id,
                    )
        }) else {
            return false;
        };
        let seller = (row.provider_site_id, row.good_id, row.unit_id);
        let Some(left) = self.unmet.get_mut(&base) else {
            return false;
        };
        if row.admitted_quantity == 0
            || row.requested_quantity != row.admitted_quantity
            || row.admitted_quantity > *left
            || self.posted.get(&seller) != Some(&row.unit_price)
        {
            return false;
        }
        *left -= row.admitted_quantity;
        true
    }
}

/// The price each short market of a service cleared at, by the provider's product: one row a market.
fn service_prices(
    receipts: &MaterialTickReceipts,
) -> Result<BTreeMap<(SiteId, GoodId, UnitId), Currency>> {
    let mut cleared = BTreeMap::new();
    for row in &receipts.market_clearings {
        if matches!(
            row.moment,
            MarketMoment::Utility | MarketMoment::LocalService
        ) && cleared
            .insert((row.site_id, row.good_id, row.unit_id), row.clearing_price)
            .is_some()
        {
            return Err(ProductionProjectionError::State);
        }
    }
    Ok(cleared)
}

/// The period's want rows of services, by order: one row an order.
fn service_wants<'a>(
    catalog: &MaterialCatalog,
    receipts: &'a MaterialTickReceipts,
) -> Result<BTreeMap<OrderId, &'a HouseholdWantReceipt>> {
    let services: BTreeSet<_> = catalog
        .commodities
        .iter()
        .filter(|r| matches!(r.kind, CommodityKind::PeriodService { .. }))
        .map(|r| (r.good_id, r.unit_id))
        .collect();
    let mut wants = BTreeMap::new();
    for want in &receipts.household_wants {
        if services.contains(&(want.good_id, want.unit_id))
            && wants.insert(want.order_id, want).is_some()
        {
            return Err(ProductionProjectionError::State);
        }
    }
    Ok(wants)
}

/// An account's want of a product at one tier, whatever the provider.
type WholeKey = (FinalDemandPrincipalId, GoodId, UnitId, WantTier);

fn whole_key(want: &HouseholdWantReceipt) -> WholeKey {
    (want.principal_id, want.good_id, want.unit_id, want.tier)
}

/// What each account wanted of a product at a tier over all its providers: the carry moves unserved units of
/// a want from one provider's row to another's, and the whole stays what the account asked.
fn whole_wants(
    wants: &BTreeMap<OrderId, &HouseholdWantReceipt>,
) -> Result<BTreeMap<WholeKey, u64>> {
    let mut wholes = BTreeMap::<WholeKey, u64>::new();
    for want in wants.values() {
        let whole = wholes.entry(whole_key(want)).or_default();
        *whole = whole
            .checked_add(want.wanted_quantity)
            .ok_or(ProductionProjectionError::State)?;
    }
    Ok(wholes)
}

/// Whether a performance row is the order of this want row, as the writer makes it: the want's own identity
/// for its account, provider, product and tier in the row's period; asked no more than `whole`, what the
/// account wanted of the product at the tier over all its providers (a provider is asked its dealt part, and
/// the units it could not serve are carried to another provider's want row); admitted what the want bought,
/// at the price the want paid.
pub(super) fn is_the_want_s(
    row: &ServicePerformanceReceipt,
    want: &HouseholdWantReceipt,
    whole: Option<u64>,
) -> bool {
    whole.is_some_and(|whole| row.requested_quantity <= whole)
        && row.period == want.period
        && row.buyer == AccountId::Household(want.principal_id)
        && row.provider_site_id == want.seller_site_id
        && (row.good_id, row.unit_id) == (want.good_id, want.unit_id)
        && row.order_id
            == babylon_material_circuit::recurring_service_want_order_id(
                want.period,
                want.principal_id,
                want.seller_site_id,
                want.good_id,
                want.unit_id,
                want.tier,
            )
        && row.admitted_quantity == want.bought_quantity
        && row.unit_price == want.unit_price
}
fn admit_generated(
    row: &ServicePerformanceReceipt,
    orders: &mut PeriodOrders,
    admissions: &mut BTreeMap<OutboundOrderId, PurchaseEscrow>,
) -> Result<()> {
    let order = ServiceOrder {
        order_id: row.order_id,
        performance_period: row.period,
        provider_site_id: row.provider_site_id,
        buyer: row.buyer,
        good_id: row.good_id,
        unit_id: row.unit_id,
        quantity: row.admitted_quantity,
    };
    let id = OutboundOrderId::Service(row.order_id);
    let principal = PurchaseEscrow::new(
        id,
        row.buyer,
        AccountId::Site(row.provider_site_id),
        row.admitted_quantity,
        row.unit_price,
    )
    .map_err(|_| ProductionProjectionError::State)?;
    if admissions.insert(id, principal).is_some()
        || orders
            .services
            .insert(
                row.order_id,
                ServiceWitness {
                    order,
                    performed: 0,
                    expired: 0,
                },
            )
            .is_some()
    {
        return Err(ProductionProjectionError::State);
    }
    Ok(())
}
fn requests(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    purchases: &BTreeMap<OutboundOrderId, &PurchaseEscrow>,
) -> Result<BTreeMap<OrderId, Request>> {
    let Some(recurring) = super::recurring(prior) else {
        return Ok(BTreeMap::new());
    };
    let offers = super::offer_index(prior)?;
    let services: BTreeSet<_> = catalog
        .commodities
        .iter()
        .filter(|r| matches!(r.kind, CommodityKind::PeriodService { .. }))
        .map(|r| (r.good_id, r.unit_id))
        .collect();
    // A business's row asks its share of the requirement, capped by the row's figures; where inputs follow the
    // labour employed, its share of the whole requirement, which nothing caps.
    let shares = if super::input_shares::asked_for(catalog) {
        Some(super::input_shares::of(catalog, prior)?)
    } else {
        None
    };
    let mut limits = BTreeMap::<Key, u64>::new();
    for p in &catalog.service_inputs {
        let key = (
            AccountId::Site(p.buyer_site_id),
            p.provider_site_id,
            p.good_id,
            p.unit_id,
        );
        let limit = shares
            .as_ref()
            .map_or(p.quantity_per_period.min(p.maximum_purchase), |shares| {
                shares.get(&key).copied().unwrap_or(0)
            });
        if limits.insert(key, limit).is_some() {
            return Err(ProductionProjectionError::State);
        }
    }
    // A purchase row of a product the account only wants, and does not need, has no request of its own: its
    // wants are ordered by their own rows.
    let needed: BTreeSet<_> = catalog
        .household_needs
        .iter()
        .map(|r| (r.principal_id, r.good_id, r.unit_id))
        .collect();
    for p in &recurring.household_purchases {
        if services.contains(&(p.good_id, p.unit_id))
            && needed.contains(&(p.principal_id, p.good_id, p.unit_id))
            && limits
                .insert(
                    (
                        AccountId::Household(p.principal_id),
                        p.retailer_site_id,
                        p.good_id,
                        p.unit_id,
                    ),
                    if p.enabled { p.maximum_purchase } else { 0 },
                )
                .is_some()
        {
            return Err(ProductionProjectionError::State);
        }
    }
    let mut due = BTreeMap::<Key, Vec<(OrderId, u64, Currency)>>::new();
    for o in prior
        .service_orders
        .iter()
        .filter(|o| o.performance_period == prior.period)
    {
        let quote = purchases
            .get(&OutboundOrderId::Service(o.order_id))
            .ok_or(ProductionProjectionError::State)?
            .unit_price;
        due.entry((o.buyer, o.provider_site_id, o.good_id, o.unit_id))
            .or_default()
            .push((o.order_id, o.quantity, quote));
    }
    let mut result = BTreeMap::new();
    for (key, maximum) in limits {
        let mut id = babylon_material_circuit::recurring_service_order_id(
            prior.period,
            key.0,
            key.1,
            key.2,
            key.3,
        );
        if let Some(rows) = due.get_mut(&key) {
            rows.sort_unstable_by_key(|r| r.0);
            id = babylon_material_circuit::recurring_service_topup_order_id(id, rows);
        }
        let price = *offers
            .get(&(key.1, key.2, key.3))
            .ok_or(ProductionProjectionError::State)?;
        if result
            .insert(
                id,
                Request {
                    key,
                    maximum,
                    price,
                },
            )
            .is_some()
        {
            return Err(ProductionProjectionError::State);
        }
    }
    Ok(result)
}
