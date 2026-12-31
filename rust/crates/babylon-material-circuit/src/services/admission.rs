use super::GoodId;
use super::MaterialCircuitError;
use super::MaterialCircuitState;
use super::Result;
use super::ServiceOrder;
use super::ServicePerformanceReceipt;
use super::UnitId;
use super::MAX_SERVICE_RECEIPTS_PER_PERIOD;
use crate::clearing::{self, LimitIndex, MarketMoment, MarketTable, OneHousehold};
use crate::custom::{carry, purse, Dealing, SharedCustom};
use crate::inventory::InventoryLedger;
use crate::tiers::HouseholdLists;
use crate::valuation::CostClose;
use crate::MaterialCatalog;
use crate::OrderId;
use crate::{
    AccountId, CircuitAccounting, MoneyTransferReceipt, OutboundOrderId, PurchaseEscrow, SiteId,
};
use crate::{
    CommodityKind, MarketBid, MarketClearingPolicy, RecurringEconomy, ServiceStage, WantTier,
};
use babylon_kernel::content_digest;
use babylon_kernel::currency::Currency;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

/// Exact identity of a generated current-period service request.
#[must_use]
pub fn recurring_service_order_id(
    period: u64,
    buyer: AccountId,
    provider: SiteId,
    good: GoodId,
    unit: UnitId,
) -> OrderId {
    let (tag, id) = buyer.wire_parts();
    let mut bytes = b"babylon.recurring-service-order.v1\0".to_vec();
    bytes.extend_from_slice(&period.to_be_bytes());
    bytes.push(tag);
    bytes.extend_from_slice(&id);
    bytes.extend_from_slice(&provider.as_bytes());
    bytes.extend_from_slice(&good.as_bytes());
    bytes.extend_from_slice(&unit.as_bytes());
    OrderId::from_bytes(content_digest::sha256_of(&bytes))
}
/// Exact identity of a top-up against captured, accepted service commitments.
/// `due` is the strictly order-ID-sorted `(order, quantity, accepted price)` slice.
#[must_use]
pub fn recurring_service_topup_order_id(
    base: OrderId,
    due: &[(OrderId, u64, Currency)],
) -> OrderId {
    let mut bytes = b"babylon.recurring-service-topup.v1\0".to_vec();
    bytes.extend_from_slice(&base.as_bytes());
    for (order, quantity, price) in due {
        bytes.extend_from_slice(&order.as_bytes());
        bytes.extend_from_slice(&quantity.to_be_bytes());
        bytes.extend_from_slice(&price.micro_units().to_be_bytes());
    }
    OrderId::from_bytes(content_digest::sha256_of(&bytes))
}
pub(crate) struct Request {
    pub(crate) order_id: OrderId,
    pub(crate) buyer: AccountId,
    pub(crate) provider: SiteId,
    pub(crate) good: GoodId,
    pub(crate) unit: UnitId,
    pub(crate) requested: u64,
    pub(crate) floor: Currency,
    /// The tier of a want; `None` for a need and for a business.
    pub(crate) tier: Option<WantTier>,
    /// The most a struck workplace bids for: the share of its ask that the hours it kept can use (PER-395).
    /// `None` bids the whole ask. The ask itself stays whole, so its provider keeps planning for it.
    pub(crate) most: Option<u64>,
    /// For a household's need, what one of its households has for the service, where the policy limits what a unit
    /// costs it (ADR407). A want's limit is on its item of the household's list.
    pub(crate) one_household: Option<OneHousehold>,
    /// For a business that uses several services, what this one costs it at the posted price and what those cost that
    /// it buys after it: it keeps the money of the later ones back. The third is what those of a later stage cost,
    /// for a unit bought once this stage's markets are over. `None` spends all it has.
    pub(crate) beside: Option<(i128, i128, i128)>,
}
impl Request {
    /// What a business's request may spend of the `cash` its buyer holds: all above its floor but the posted cost of
    /// the services it buys later. Where it can't pay for all of them, this one gets its part, so that the business
    /// has a part of each rather than all of the first and none of the last.
    pub(crate) fn purse(&self, cash: i128) -> i128 {
        let usable = cash.saturating_sub(self.floor.micro_units()).max(0);
        let Some((own, later, _)) = self.beside else {
            return usable;
        };
        let all = own.saturating_add(later);
        if usable >= all {
            return usable - later;
        }
        // Money in micro-dollars: neither factor nears 2^63, so the product fits.
        usable.saturating_mul(own) / all.max(1)
    }
    /// What the request bids for of `units`: all of them, or no more than its `most`.
    pub(crate) fn capped(&self, units: u64) -> u64 {
        self.most.map_or(units, |most| units.min(most))
    }
    /// What the request asks and does not bid for: its provider plans for it all the same.
    pub(crate) fn held(&self) -> u64 {
        self.requested - self.capped(self.requested)
    }
}
/// What a request asks now: its own part and the units the carry moved into it from the household's earlier
/// providers (C6). The requests are read through shared references for the whole phase, so the moved units
/// are held beside them, by order.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(crate) fn asked(custom: &SharedCustom, request: &Request) -> Result<u64> {
    request
        .requested
        .checked_add(custom.moved_in(request.order_id))
        .ok_or(MaterialCircuitError::Arithmetic)
}
/// The period's requests: a business's for each provider of its inputs, and a household's for each of its
/// providers, a need and each want. A product with several providers (`custom`) is asked of each by its
/// part.
pub(crate) fn requests(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    custom: &SharedCustom,
) -> Result<Vec<Request>> {
    let CircuitAccounting::Monetary(e) = &state.accounting else {
        return Ok(vec![]);
    };
    let Some(r) = &e.recurring else {
        return Ok(vec![]);
    };
    let requirements = super::input_requirements(catalog, state, false)?;
    let shares = super::required_inputs(catalog, &requirements)?;
    // Service inputs from the market (PER-370): a business's request carries no cash floor.
    let no_floor = super::rematch::asked_for(catalog);
    let mut result = Vec::new();
    for p in &catalog.service_inputs {
        result.push(Request {
            order_id: recurring_service_order_id(
                state.period,
                AccountId::Site(p.buyer_site_id),
                p.provider_site_id,
                p.good_id,
                p.unit_id,
            ),
            buyer: AccountId::Site(p.buyer_site_id),
            provider: p.provider_site_id,
            good: p.good_id,
            unit: p.unit_id,
            requested: shares
                .get(&(p.buyer_site_id, p.provider_site_id, p.good_id, p.unit_id))
                .copied()
                .unwrap_or(0),
            floor: if no_floor {
                Currency::from_micro_units(0)
            } else {
                p.cash_floor
            },
            tier: None,
            most: None,
            one_household: None,
            beside: None,
        });
    }
    let mut dealing = Dealing::default();
    for p in &r.household_purchases {
        if !super::is_service(catalog, p.good_id, p.unit_id) {
            continue;
        }
        let cohort = r
            .households
            .binary_search_by_key(&p.principal_id, |r| r.principal_id)
            .ok()
            .map(|i| &r.households[i])
            .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
        let Ok(need) = catalog
            .household_needs
            .binary_search_by_key(&(p.principal_id, p.good_id, p.unit_id), |r| {
                (r.principal_id, r.good_id, r.unit_id)
            })
            .map(|i| &catalog.household_needs[i])
        else {
            // A want alone: no need request; its wants are requested below.
            continue;
        };
        let required = need.required_quantity(cohort)?;
        let key = (p.principal_id, p.good_id, p.unit_id);
        let asked = if p.enabled {
            required.min(p.maximum_purchase)
        } else {
            0
        };
        let requested = if custom.is_shared(&key) {
            dealing.part(custom, key, asked, p.retailer_site_id)?
        } else {
            asked
        };
        result.push(Request {
            order_id: recurring_service_order_id(
                state.period,
                AccountId::Household(p.principal_id),
                p.retailer_site_id,
                p.good_id,
                p.unit_id,
            ),
            buyer: AccountId::Household(p.principal_id),
            provider: p.retailer_site_id,
            good: p.good_id,
            unit: p.unit_id,
            requested,
            floor: Currency::from_micro_units(0),
            tier: None,
            most: None,
            one_household: OneHousehold::of(catalog, required, cohort),
            beside: None,
        });
    }
    want_requests(catalog, state, (r, custom), &mut result)?;
    deduct_due_commitments(state, &mut result)?;
    result.sort_by_key(|r| (r.buyer, r.good, r.unit, r.provider));
    Ok(result)
}
/// One request for each want of a service at each provider of the product: its own order, the purchase
/// row's provider, no floor. A want of a product with several providers is dealt over them.
fn want_requests(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    books: (&RecurringEconomy, &SharedCustom),
    result: &mut Vec<Request>,
) -> Result<()> {
    let (rows, custom) = books;
    let Some(policy) = &catalog.market_clearing else {
        return Ok(());
    };
    // Each key's purchase rows, one a provider, in provider order.
    let mut purchases = BTreeMap::<_, Vec<_>>::new();
    for p in &rows.household_purchases {
        purchases
            .entry((p.principal_id, p.good_id, p.unit_id))
            .or_default()
            .push(p);
    }
    let mut dealing = Dealing::default();
    for want in &policy.household_wants {
        if !super::is_service(catalog, want.good_id, want.unit_id) {
            continue;
        }
        let key = (want.principal_id, want.good_id, want.unit_id);
        let providers = purchases
            .get(&key)
            .filter(|rows| !rows.is_empty())
            .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
        let cohort = rows
            .households
            .binary_search_by_key(&want.principal_id, |r| r.principal_id)
            .ok()
            .map(|i| &rows.households[i])
            .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
        for purchase in providers {
            let asked = if purchase.enabled {
                want.quantity(cohort)?
            } else {
                0
            };
            let requested = if custom.is_shared(&key) {
                dealing.part(custom, key, asked, purchase.retailer_site_id)?
            } else {
                asked
            };
            result.push(Request {
                order_id: crate::recurring_service_want_order_id(
                    state.period,
                    want.principal_id,
                    purchase.retailer_site_id,
                    want.good_id,
                    want.unit_id,
                    want.tier,
                ),
                buyer: AccountId::Household(want.principal_id),
                provider: purchase.retailer_site_id,
                good: want.good_id,
                unit: want.unit_id,
                requested,
                floor: Currency::from_micro_units(0),
                tier: Some(want.tier),
                most: None,
                one_household: None,
                beside: None,
            });
        }
    }
    Ok(())
}
type DueKey = (AccountId, SiteId, GoodId, UnitId);
fn deduct_due_commitments(state: &MaterialCircuitState, requests: &mut [Request]) -> Result<()> {
    let mut due = BTreeMap::<DueKey, (u64, Vec<&ServiceOrder>)>::new();
    for order in state
        .service_orders
        .iter()
        .filter(|o| o.performance_period == state.period)
    {
        let entry = due
            .entry((
                order.buyer,
                order.provider_site_id,
                order.good_id,
                order.unit_id,
            ))
            .or_default();
        entry.0 = entry
            .0
            .checked_add(order.quantity)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        entry.1.push(order);
    }
    let CircuitAccounting::Monetary(e) = &state.accounting else {
        return Ok(());
    };
    for request in requests.iter_mut().filter(|r| r.tier.is_none()) {
        if let Some((quantity, orders)) =
            due.get(&(request.buyer, request.provider, request.good, request.unit))
        {
            request.requested = request.requested.saturating_sub(*quantity);
            // Preserve accepted reserves; a remaining requirement is a separate current-price purchase.
            let accepted = orders
                .iter()
                .map(|order| {
                    let reserve = e.book.purchase(OutboundOrderId::Service(order.order_id))?;
                    Ok((order.order_id, order.quantity, reserve.unit_price))
                })
                .collect::<Result<Vec<_>>>()?;
            request.order_id = recurring_service_topup_order_id(request.order_id, &accepted);
        }
    }
    Ok(())
}
pub(super) fn admit(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    movements: &mut Vec<MoneyTransferReceipt>,
) -> Result<Vec<ServicePerformanceReceipt>> {
    // Without a market policy no key has several providers.
    let requests = requests(catalog, state, &SharedCustom::default())?;
    let CircuitAccounting::Monetary(e) = &mut state.accounting else {
        return Ok(vec![]);
    };
    let mut result = Vec::new();
    // New orders append until the final sort; index only actual positive admissions.
    let mut order_ids: BTreeSet<_> = state
        .service_orders
        .iter()
        .map(|row| row.order_id)
        .collect();
    for order in &state.service_orders {
        if order.performance_period == state.period {
            let price = e
                .book
                .purchase(OutboundOrderId::Service(order.order_id))?
                .unit_price;
            result.push(receipt(order, order.quantity, price));
        }
    }
    for request in requests {
        let recurring = e
            .recurring
            .as_ref()
            .ok_or(MaterialCircuitError::ServiceInvariant)?;
        let price = recurring
            .offers
            .binary_search_by_key(&(request.provider, request.good, request.unit), |o| {
                (o.site_id, o.good_id, o.unit_id)
            })
            .ok()
            .map(|i| &recurring.offers[i])
            .ok_or(MaterialCircuitError::PurchaseInvariant)?
            .unit_price;
        let cash = e
            .book
            .cash(request.buyer)?
            .micro_units()
            .saturating_sub(request.floor.micro_units())
            .max(0);
        let quantity =
            u64::try_from((cash / price.micro_units()).min(i128::from(request.requested)))
                .map_err(|_| MaterialCircuitError::Arithmetic)?;
        let order = ServiceOrder {
            order_id: request.order_id,
            performance_period: state.period,
            provider_site_id: request.provider,
            buyer: request.buyer,
            good_id: request.good,
            unit_id: request.unit,
            quantity,
        };
        if order_ids.contains(&order.order_id) {
            return Err(MaterialCircuitError::DuplicateRow);
        }
        if quantity > 0 {
            crate::transition::check_order_principal_limits(
                state.orders.len(),
                state.final_demand_orders.len(),
                state
                    .service_orders
                    .len()
                    .checked_add(1)
                    .ok_or(MaterialCircuitError::Arithmetic)?,
            )?;
            movements.push(e.book.reserve_purchase(PurchaseEscrow::new(
                OutboundOrderId::Service(order.order_id),
                order.buyer,
                AccountId::Site(order.provider_site_id),
                quantity,
                price,
            )?)?);
            order_ids.insert(order.order_id);
            state.service_orders.push(order.clone());
        }
        result.push(receipt(&order, request.requested, price));
    }
    result.sort_by_key(|r| r.order_id);
    state.service_orders.sort_by_key(|r| r.order_id);
    if result.len() > MAX_SERVICE_RECEIPTS_PER_PERIOD {
        return Err(MaterialCircuitError::RowLimit);
    }
    if result.windows(2).any(|r| r[0].order_id == r[1].order_id) {
        return Err(MaterialCircuitError::DuplicateRow);
    }
    Ok(result)
}
fn receipt(order: &ServiceOrder, requested: u64, price: Currency) -> ServicePerformanceReceipt {
    ServicePerformanceReceipt {
        period: order.performance_period,
        order_id: order.order_id,
        provider_site_id: order.provider_site_id,
        buyer: order.buyer,
        good_id: order.good_id,
        unit_id: order.unit_id,
        requested_quantity: requested,
        admitted_quantity: order.quantity,
        performed_quantity: 0,
        used_quantity: 0,
        unused_quantity: 0,
        expired_quantity: 0,
        unit_price: price,
    }
}

/// A phase's markets: the place in the order of paying, then the seller's product. A product left
/// out of the order is first (ADR375), and is shared in proportion as it always was.
type StageKey = (Option<usize>, SiteId, GoodId, UnitId);

pub(super) fn phase_of(
    catalog: &MaterialCatalog,
    good: GoodId,
    unit: UnitId,
) -> Result<ServiceStage> {
    match super::kind(catalog, good, unit)? {
        CommodityKind::PeriodService { stage: found } => Ok(found),
        CommodityKind::Storable { .. } => Err(MaterialCircuitError::ServiceInvariant),
    }
}

pub(super) fn market_policy(catalog: &MaterialCatalog) -> Result<&MarketClearingPolicy> {
    catalog
        .market_clearing
        .as_ref()
        .ok_or(MaterialCircuitError::MarketClearingInvariant)
}

/// What each provider's product owes for the period to orders funded before its stage: the
/// admitted quantity of every performance row that is not one of this close's requests.
pub(super) fn owed_quantities(
    performance: &[ServicePerformanceReceipt],
    requests: &[Request],
) -> Result<BTreeMap<(SiteId, GoodId, UnitId), u64>> {
    let asked: BTreeSet<OrderId> = requests.iter().map(|r| r.order_id).collect();
    let mut owed = BTreeMap::new();
    for row in performance.iter().filter(|r| !asked.contains(&r.order_id)) {
        let total: &mut u64 = owed
            .entry((row.provider_site_id, row.good_id, row.unit_id))
            .or_default();
        *total = total
            .checked_add(row.admitted_quantity)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    Ok(owed)
}

/// The requests of one phase, by market, each market's buyers in order identity. A product left out of the order
/// of paying is public provision and comes first: its provider lives on its public body's money (ADR325, N3) and
/// asks a token price, which no household is to miss because it paid for everything else before (ADR375).
fn phase_markets<'a>(
    catalog: &MaterialCatalog,
    requests: &'a [Request],
    phase: ServiceStage,
) -> Result<BTreeMap<StageKey, Vec<&'a Request>>> {
    let policy = market_policy(catalog)?;
    let mut markets = BTreeMap::<StageKey, Vec<&Request>>::new();
    for request in requests {
        if phase_of(catalog, request.good, request.unit)? != phase {
            continue;
        }
        let place = policy.place(request.good, request.unit);
        markets
            .entry((place, request.provider, request.good, request.unit))
            .or_default()
            .push(request);
    }
    for members in markets.values_mut() {
        members.sort_by_key(|request| request.order_id);
    }
    Ok(markets)
}

pub(super) fn quote(
    state: &MaterialCircuitState,
    provider: SiteId,
    good: GoodId,
    unit: UnitId,
) -> Result<Currency> {
    let CircuitAccounting::Monetary(e) = &state.accounting else {
        return Err(MaterialCircuitError::MonetaryInvariant);
    };
    let recurring = e
        .recurring
        .as_ref()
        .ok_or(MaterialCircuitError::ServiceInvariant)?;
    recurring
        .offers
        .binary_search_by_key(&(provider, good, unit), |o| {
            (o.site_id, o.good_id, o.unit_id)
        })
        .ok()
        .map(|i| recurring.offers[i].unit_price)
        .ok_or(MaterialCircuitError::PurchaseInvariant)
}

/// The funded orders of the period whose product belongs to this phase.
fn funded_orders<'a>(
    catalog: &MaterialCatalog,
    state: &'a MaterialCircuitState,
    phase: ServiceStage,
) -> Result<Vec<&'a ServiceOrder>> {
    let mut rows = vec![];
    for order in state
        .service_orders
        .iter()
        .filter(|o| o.performance_period == state.period)
    {
        if phase_of(catalog, order.good_id, order.unit_id)? == phase {
            rows.push(order);
        }
    }
    Ok(rows)
}

fn add_quantity(
    ledger: &mut InventoryLedger,
    key: (SiteId, GoodId, UnitId),
    quantity: u64,
) -> Result<()> {
    let value = ledger.entry(key).or_default();
    *value = value
        .checked_add(quantity)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(())
}

/// What buyers could fund at the posted prices, by seller's product: the orders already funded for
/// the period in this phase, and each phase request in the order of paying, each buyer spending
/// from a scratch copy of its cash.
pub(super) fn funded_at_quotes(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    requests: &[Request],
    phase: ServiceStage,
    books: (&HouseholdLists, &SharedCustom),
) -> Result<InventoryLedger> {
    let (lists, custom) = books;
    let CircuitAccounting::Monetary(e) = &state.accounting else {
        return Ok(InventoryLedger::new());
    };
    let mut funded = InventoryLedger::new();
    for order in funded_orders(catalog, state, phase)? {
        add_quantity(
            &mut funded,
            (order.provider_site_id, order.good_id, order.unit_id),
            order.quantity,
        )?;
    }
    let mut scratch = BTreeMap::<AccountId, i128>::new();
    // With wants, each market is read through the households' rungs, in a scratch clone of the lists.
    let mut scratch_lists = lists.clone();
    // The scratch pass deals its own purses, from its scratch cash: the real pass, after it, takes the live
    // cash at each product's first market, and a purse dealt here would be the real one's.
    let mut scratch_custom = custom.clone();
    for ((_, provider, good, unit), members) in phase_markets(catalog, requests, phase)? {
        if !lists.is_empty() {
            let quantity = super::tiers::fund_market(
                state,
                &members,
                &mut scratch,
                (&mut scratch_lists, &mut scratch_custom),
            )?;
            add_quantity(&mut funded, (provider, good, unit), quantity)?;
            continue;
        }
        let price = quote(state, provider, good, unit)?.micro_units();
        for request in members {
            let cash = match scratch.get(&request.buyer) {
                Some(&cash) => cash,
                None => e.book.cash(request.buyer)?.micro_units(),
            };
            let usable = request.purse(cash);
            let usable = household_share(&mut scratch_custom, request, usable)?;
            let quantity =
                u64::try_from((usable / price).min(i128::from(request.capped(request.requested))))
                    .map_err(|_| MaterialCircuitError::Arithmetic)?;
            scratch.insert(
                request.buyer,
                cash.saturating_sub(price.saturating_mul(i128::from(quantity))),
            );
            add_quantity(&mut funded, (provider, good, unit), quantity)?;
        }
    }
    Ok(funded)
}

/// What a household's request can spend of `usable`: all of it, or for a product with several providers
/// this provider's part of the purse (C5). A business keeps its usable cash.
fn household_share(custom: &mut SharedCustom, request: &Request, usable: i128) -> Result<i128> {
    let AccountId::Household(principal) = request.buyer else {
        return Ok(usable);
    };
    let key = (principal, request.good, request.unit);
    if !custom.is_shared(&key) {
        return Ok(usable);
    }
    Ok(custom
        .purse(&key, request.provider, Currency::from_micro_units(usable))?
        .micro_units())
}

/// What a request asks once it follows the hours its workplace kept: `floor(asked x kept / rolls)`; the whole ask
/// where nothing is on the rolls.
///
/// # Errors
/// `Arithmetic` when the result does not fit.
pub(crate) fn kept_share(asked: u64, (kept, rolls): (u64, u64)) -> Result<u64> {
    if rolls == 0 {
        return Ok(asked);
    }
    let share = u128::from(asked)
        .checked_mul(u128::from(kept.min(rolls)))
        .ok_or(MaterialCircuitError::Arithmetic)?
        / u128::from(rolls);
    u64::try_from(share).map_err(|_| MaterialCircuitError::Arithmetic)
}

/// Services follow the hours worked (PER-395): where the market policy asks, each request of a workplace whose
/// people withheld hours this period bids for no more than the share its hours kept can use. It still asks the
/// whole, and what it holds back is planned for by its provider, so the provider keeps its people for the
/// workplace's return. `kept` holds `(kept, rolls)` for each workplace with hours withheld; a household's request
/// and every other workplace's are left as they are.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(crate) fn follow_hours_kept(
    catalog: &MaterialCatalog,
    requests: &mut [Request],
    kept: &BTreeMap<SiteId, (u64, u64)>,
) -> Result<()> {
    let asked = catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.services_follow_hours_worked);
    if !asked || kept.is_empty() {
        return Ok(());
    }
    for request in requests {
        let AccountId::Site(site) = request.buyer else {
            continue;
        };
        if let Some(&hours) = kept.get(&site) {
            request.most = Some(kept_share(request.requested, hours)?);
        }
    }
    Ok(())
}

/// Where service inputs come from the market (PER-370), each business's request learns what it costs at the posted
/// price and what those cost that the business buys after it, in the order the markets clear
/// (D261230-money-for-every-service).
///
/// # Errors
/// `PurchaseInvariant` for a provider that posts no price; `Arithmetic` on overflow.
pub(crate) fn keep_for_later(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    requests: &mut [Request],
) -> Result<()> {
    if !super::rematch::asked_for(catalog) {
        return Ok(());
    }
    let policy = market_policy(catalog)?;
    let mut order = Vec::new();
    for (index, request) in requests.iter().enumerate() {
        if matches!(request.buyer, AccountId::Site(_)) && request.requested > 0 {
            order.push((
                (
                    request.buyer,
                    phase_of(catalog, request.good, request.unit)?,
                    policy.place(request.good, request.unit),
                    request.provider,
                    request.good,
                    request.unit,
                ),
                index,
            ));
        }
    }
    order.sort_unstable();
    let (mut later, mut next) = (0_i128, 0_i128);
    let mut at = None;
    for &(key, index) in order.iter().rev() {
        match at {
            Some((buyer, phase)) if buyer == key.0 && phase == key.1 => {}
            Some((buyer, _)) if buyer == key.0 => next = later,
            _ => (later, next) = (0, 0),
        }
        at = Some((key.0, key.1));
        let request = &mut requests[index];
        let price = quote(state, request.provider, request.good, request.unit)?;
        let own = i128::from(request.capped(request.requested))
            .checked_mul(price.micro_units())
            .ok_or(MaterialCircuitError::Arithmetic)?;
        request.beside = Some((own, later, next));
        later = later
            .checked_add(own)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    Ok(())
}

/// The posted cost of what each provider of a shared product is asked by a household, its need and wants
/// in the period's requests, for the purse's split (C5).
pub(crate) fn register_asks(
    state: &MaterialCircuitState,
    requests: &[Request],
    custom: &mut SharedCustom,
) -> Result<()> {
    let mut asked = BTreeMap::<_, u128>::new();
    for request in requests {
        let AccountId::Household(principal) = request.buyer else {
            continue;
        };
        let key = (principal, request.good, request.unit);
        if !custom.is_shared(&key) {
            continue;
        }
        let price = quote(state, request.provider, request.good, request.unit)?;
        let cost = purse::posted_cost(request.requested, price)?;
        let total: &mut u128 = asked.entry((key, request.provider)).or_default();
        *total = total
            .checked_add(cost)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    custom.set_asked(asked);
    Ok(())
}

/// What a market's buyers get, and the price they pay.
fn price_stage_market(
    books: (
        &MaterialCatalog,
        &MaterialCircuitState,
        &CostClose,
        &LimitIndex,
    ),
    moment: MarketMoment,
    members: &[&Request],
    supply: Option<u64>,
    tables: (&mut MarketTable, &mut SharedCustom),
) -> Result<(Currency, Vec<u64>)> {
    let (catalog, state, costs, limits) = books;
    let (markets, custom) = tables;
    let CircuitAccounting::Monetary(e) = &state.accounting else {
        return Err(MaterialCircuitError::MonetaryInvariant);
    };
    let first = members
        .first()
        .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
    let posted = quote(state, first.provider, first.good, first.unit)?;
    let purse = |request: &Request, custom: &mut SharedCustom| -> Result<Currency> {
        let usable = request.purse(e.book.cash(request.buyer)?.micro_units());
        Ok(Currency::from_micro_units(household_share(
            custom, request, usable,
        )?))
    };
    let Some(supply) = supply else {
        // Public provision: admitted at the posted price for what each buyer can pay for.
        let mut quantities = vec![];
        for request in members {
            let affordable = purse(request, custom)?.micro_units() / posted.micro_units();
            quantities.push(
                u64::try_from(affordable.min(i128::from(request.capped(request.requested))))
                    .map_err(|_| MaterialCircuitError::Arithmetic)?,
            );
        }
        return Ok((posted, quantities));
    };
    let mut bids = vec![];
    let mut bidders = vec![];
    for (index, request) in members.iter().enumerate() {
        let money = purse(request, custom)?;
        let wanted = request.capped(asked(custom, request)?);
        // A household's need spends at most its posted cost where the policy asks (PER-378).
        let budgeted = clearing::budget::asked_for(catalog)
            && matches!(request.buyer, AccountId::Household(_))
            && request.tier.is_none();
        let money = clearing::budget::purse_of_need(budgeted, money, wanted, posted)?;
        if wanted > 0 && money.micro_units() > 0 {
            // A business stops at its limit (P5); a household pays up to its purse, or what one of the account's
            // households has for the service where the policy asks (ADR407).
            let limit = match request.buyer {
                AccountId::Site(site) => Some(clearing::limit_price(
                    catalog,
                    limits,
                    state,
                    costs,
                    (site, request.good, request.unit),
                    posted,
                )?),
                _ => request
                    .one_household
                    .map(|one| one.for_a_need(posted))
                    .transpose()?,
            };
            bids.push(MarketBid {
                wanted,
                purse: money,
                limit,
            });
            bidders.push(index);
        }
    }
    let outcome = clearing::clear_market(supply, posted, &bids)?;
    markets.record(
        state.period,
        moment,
        (first.provider, first.good, first.unit),
        posted,
        supply,
        bids.len(),
        &outcome,
        Vec::new(),
    )?;
    let mut quantities = vec![0; members.len()];
    for (&index, &quantity) in bidders.iter().zip(&outcome.quantities) {
        quantities[index] = quantity;
    }
    Ok((outcome.price, quantities))
}

/// Fund one order of a request, or only its receipt when nothing was bought.
pub(super) fn book_order(
    state: &mut MaterialCircuitState,
    order_ids: &mut BTreeSet<OrderId>,
    request: &Request,
    sale: (u64, u64, Currency),
    movements: &mut Vec<MoneyTransferReceipt>,
) -> Result<ServicePerformanceReceipt> {
    let (requested, quantity, price) = sale;
    let order = ServiceOrder {
        order_id: request.order_id,
        performance_period: state.period,
        provider_site_id: request.provider,
        buyer: request.buyer,
        good_id: request.good,
        unit_id: request.unit,
        quantity,
    };
    if order_ids.contains(&order.order_id) {
        return Err(MaterialCircuitError::DuplicateRow);
    }
    if quantity > 0 {
        crate::transition::check_order_principal_limits(
            state.orders.len(),
            state.final_demand_orders.len(),
            state
                .service_orders
                .len()
                .checked_add(1)
                .ok_or(MaterialCircuitError::Arithmetic)?,
        )?;
        let CircuitAccounting::Monetary(e) = &mut state.accounting else {
            return Err(MaterialCircuitError::MonetaryInvariant);
        };
        movements.push(e.book.reserve_purchase(PurchaseEscrow::new(
            OutboundOrderId::Service(order.order_id),
            order.buyer,
            AccountId::Site(order.provider_site_id),
            quantity,
            price,
        )?)?);
        order_ids.insert(order.order_id);
        state.service_orders.push(order.clone());
    }
    Ok(receipt(&order, requested, price))
}

/// The receipts of the orders already funded for the period in this phase, and what they owe of
/// each product.
fn funded_receipts(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    phase: ServiceStage,
    performance: &mut Vec<ServicePerformanceReceipt>,
) -> Result<InventoryLedger> {
    let CircuitAccounting::Monetary(e) = &state.accounting else {
        return Ok(InventoryLedger::new());
    };
    let mut owed = InventoryLedger::new();
    for order in funded_orders(catalog, state, phase)? {
        let price = e
            .book
            .purchase(OutboundOrderId::Service(order.order_id))?
            .unit_price;
        performance.push(receipt(order, order.quantity, price));
        add_quantity(
            &mut owed,
            (order.provider_site_id, order.good_id, order.unit_id),
            order.quantity,
        )?;
    }
    Ok(owed)
}

/// What a market's buyers got, for the carry: the price, and the units each account bought of every tier.
struct StageCleared {
    price: Currency,
    bought: BTreeMap<AccountId, u64>,
}

/// A stage market's shortage: what its bidders ask less what it can supply, signed.
fn shortage(
    state: &MaterialCircuitState,
    members: &[&Request],
    supply: Option<u64>,
    tables: (&HouseholdLists, &SharedCustom),
) -> Result<i128> {
    let supply = supply.ok_or(MaterialCircuitError::MarketClearingInvariant)?;
    let asked = super::tiers::market_asks(state, members, tables)?;
    Ok(i128::from(asked.asks) - i128::from(supply))
}

/// What waits for this market's households from their earlier providers of the product moves in, but only into
/// the room the market has left after its own asks: the need of every household first, then the comfort, then
/// the luxury. The need goes into its request by order; the wants into the list's items.
fn carry_into_market(
    state: &MaterialCircuitState,
    members: &[&Request],
    supply: Option<u64>,
    tables: (&mut HouseholdLists, &mut SharedCustom),
) -> Result<()> {
    let (lists, custom) = tables;
    let supply = supply.ok_or(MaterialCircuitError::MarketClearingInvariant)?;
    let asked = super::tiers::market_asks(state, members, (&*lists, &*custom))?;
    let provider = members
        .first()
        .ok_or(MaterialCircuitError::MarketClearingInvariant)?
        .provider;
    let mut takers = asked.takers;
    takers.sort_by_key(|taker| taker.principal);
    let carried: Vec<[u64; 3]> = takers.iter().map(|taker| taker.carried).collect();
    let took = carry::deal_room(carry::room_left(supply, asked.asks), &carried)?;
    let on_lists = !lists.is_empty();
    for (taker, took) in takers.iter().zip(took) {
        if took.iter().all(|&units| units == 0) {
            continue;
        }
        for (origin, from) in custom.take_carried(&taker.key, took)? {
            for (tier, &units) in (1_u8..).zip(&from).filter(|_| on_lists) {
                lists.lower(taker.key, origin, tier, units)?;
            }
        }
        if let Some(order) = taker.need_order {
            custom.move_into(order, took[0])?;
        }
        for (tier, &units) in (1_u8..).zip(&took).filter(|_| on_lists) {
            lists.raise(taker.key, provider, tier, units)?;
        }
    }
    Ok(())
}

/// A stage market of shared products has cleared: what each household did not get, the money of its purse it did
/// not spend and its reserves wait for its next provider.
fn pass_on_market(
    members: &[&Request],
    cleared: &StageCleared,
    tables: (&HouseholdLists, &mut SharedCustom),
) -> Result<()> {
    let (lists, custom) = tables;
    let mut done = BTreeSet::new();
    for request in members {
        let AccountId::Household(principal) = request.buyer else {
            continue;
        };
        let key = (principal, request.good, request.unit);
        if !custom.is_shared(&key) || !done.insert(key) {
            continue;
        }
        let bought = cleared.bought.get(&request.buyer).copied().unwrap_or(0);
        let spent = cleared
            .price
            .micro_units()
            .checked_mul(i128::from(bought))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let unmet = if lists.is_empty() {
            [asked(custom, request)?.saturating_sub(bought), 0, 0]
        } else {
            lists.unmet(key, request.provider)
        };
        custom.pass_on(
            &key,
            request.provider,
            Currency::from_micro_units(spent),
            unmet,
        )?;
    }
    Ok(())
}

/// Add units to what an account bought at a market.
fn add_bought(
    bought: &mut BTreeMap<AccountId, u64>,
    buyer: AccountId,
    quantity: u64,
) -> Result<()> {
    let total = bought.entry(buyer).or_default();
    *total = total
        .checked_add(quantity)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(())
}

/// Price one stage market, fund the orders its buyers bought and book their receipts. Where the policy serves
/// workplaces first (PER-395), their orders are funded at the posted price before the rest of the market bids for
/// what they left.
fn clear_stage_market(
    context: (&MaterialCatalog, &mut MaterialCircuitState),
    pricing: (&LimitIndex, MarketMoment, Option<u64>),
    members: &[&Request],
    books: (
        &mut MarketTable,
        &CostClose,
        &mut HouseholdLists,
        &mut SharedCustom,
    ),
    out: (
        &mut BTreeSet<OrderId>,
        &mut Vec<ServicePerformanceReceipt>,
        &mut Vec<MoneyTransferReceipt>,
    ),
) -> Result<StageCleared> {
    let (catalog, state) = context;
    let (index, moment, supply) = pricing;
    let (markets, costs, lists, custom) = books;
    let (order_ids, performance, movements) = out;
    let served = super::first::serve(catalog, state, members, supply, (&*lists, &*custom))?;
    let mut first_bought = BTreeMap::new();
    if let Some(first) = &served {
        for &(request, quantity) in &first.orders {
            performance.push(book_order(
                state,
                order_ids,
                request,
                (asked(custom, request)?, quantity, first.posted),
                movements,
            )?);
            add_bought(&mut first_bought, request.buyer, quantity)?;
        }
    }
    let books = (&mut *markets, costs, &mut *lists, &mut *custom);
    let out = (&mut *order_ids, &mut *performance, &mut *movements);
    let mut cleared = match &served {
        Some(first) if first.rest.is_empty() => {
            let supply = supply.ok_or(MaterialCircuitError::MarketClearingInvariant)?;
            super::first::record_alone(state.period, markets, moment, supply, first)?;
            StageCleared {
                price: first.posted,
                bought: BTreeMap::new(),
            }
        }
        Some(first) => {
            let cleared = price_bidders(
                (catalog, state),
                (index, moment, Some(first.left)),
                &first.rest,
                books,
                out,
            )?;
            let any = first.orders[0].0;
            markets.add_first(
                state.period,
                moment,
                (any.provider, any.good, any.unit),
                first.row,
            )?;
            cleared
        }
        None => price_bidders(
            (catalog, state),
            (index, moment, supply),
            members,
            books,
            out,
        )?,
    };
    for (buyer, quantity) in first_bought {
        add_bought(&mut cleared.bought, buyer, quantity)?;
    }
    hold_for_plan(markets, moment, members, supply)?;
    Ok(cleared)
}

/// Price the bidders of one stage market at what is on offer to them, fund the orders they bought and book their
/// receipts.
fn price_bidders(
    context: (&MaterialCatalog, &mut MaterialCircuitState),
    pricing: (&LimitIndex, MarketMoment, Option<u64>),
    members: &[&Request],
    books: (
        &mut MarketTable,
        &CostClose,
        &mut HouseholdLists,
        &mut SharedCustom,
    ),
    out: (
        &mut BTreeSet<OrderId>,
        &mut Vec<ServicePerformanceReceipt>,
        &mut Vec<MoneyTransferReceipt>,
    ),
) -> Result<StageCleared> {
    let (catalog, state) = context;
    let (index, moment, supply) = pricing;
    let (markets, costs, lists, custom) = books;
    let (order_ids, performance, movements) = out;
    let mut bought = BTreeMap::<AccountId, u64>::new();
    if lists.is_empty() {
        let (price, quantities) = price_stage_market(
            (catalog, state, costs, index),
            moment,
            members,
            supply,
            (&mut *markets, &mut *custom),
        )?;
        for (request, quantity) in members.iter().zip(quantities) {
            performance.push(book_order(
                state,
                order_ids,
                request,
                (asked(custom, request)?, quantity, price),
                movements,
            )?);
            add_bought(&mut bought, request.buyer, quantity)?;
        }
        return Ok(StageCleared { price, bought });
    }
    let cleared = super::tiers::price_market(
        (catalog, state, costs, index),
        moment,
        members,
        supply,
        (&mut *markets, &mut *lists, &mut *custom),
    )?;
    for taken in cleared.taken {
        performance.push(book_order(
            state,
            order_ids,
            taken.request,
            (taken.requested, taken.quantity, cleared.price),
            movements,
        )?);
        add_bought(&mut bought, taken.request.buyer, taken.quantity)?;
    }
    Ok(StageCleared {
        price: cleared.price,
        bought,
    })
}

/// What a market's struck workplaces asked and did not bid for is booked for its provider's next plan
/// (PER-395). A product left out of the order of paying plans from what was asked already.
fn hold_for_plan(
    markets: &mut MarketTable,
    moment: MarketMoment,
    members: &[&Request],
    supply: Option<u64>,
) -> Result<()> {
    let held = members
        .iter()
        .try_fold(0_u64, |sum, request| sum.checked_add(request.held()))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let Some(first) = members.first().filter(|_| supply.is_some() && held > 0) else {
        return Ok(());
    };
    markets.hold(moment, (first.provider, first.good, first.unit), held)
}

/// What one stage's markets share: its limit index, its moment and its output.
struct Stage<'a> {
    index: LimitIndex,
    moment: MarketMoment,
    potential: &'a InventoryLedger,
    owed: InventoryLedger,
}

impl Stage<'_> {
    /// What the market offers: the provider's potential output less what it owes. A product left out of the
    /// order of paying is public provision and has none.
    fn supply(&self, key: StageKey) -> Option<u64> {
        let (place, provider, good, unit) = key;
        let product = (provider, good, unit);
        place.is_some().then(|| {
            self.potential
                .get(&product)
                .copied()
                .unwrap_or(0)
                .saturating_sub(self.owed.get(&product).copied().unwrap_or(0))
        })
    }
}

/// The end of the run of markets that starts at `at`: the markets of one product, which sit side by side (the
/// key leads with the product's place). A product left out of the order of paying has no run to speak of.
fn run_end(markets: &[(StageKey, Vec<&Request>)], at: usize) -> usize {
    let (place, _, good, unit) = markets[at].0;
    if place.is_none() {
        return at + 1;
    }
    markets[at..]
        .iter()
        .position(|((p, _, g, u), _)| (*p, *g, *u) != (place, good, unit))
        .map_or(markets.len(), |len| at + len)
}

fn shared_request(custom: &SharedCustom, request: &Request) -> bool {
    matches!(request.buyer, AccountId::Household(principal)
        if custom.is_shared(&(principal, request.good, request.unit)))
}

/// The products of a phase that a household's shared request reaches: what a provider of one may be carried
/// to, so its batches are not capped by its own buyers' funded asks (C6). Where the policy takes service inputs
/// from the market, every product of the phase in the order of paying is open as well.
pub(super) fn carry_open(
    catalog: &MaterialCatalog,
    requests: &[Request],
    phase: ServiceStage,
    custom: &SharedCustom,
) -> Result<BTreeSet<(SiteId, GoodId, UnitId)>> {
    let mut open = BTreeSet::new();
    for ((place, provider, good, unit), members) in phase_markets(catalog, requests, phase)? {
        if place.is_some() && members.iter().any(|r| shared_request(custom, r)) {
            open.insert((provider, good, unit));
        }
    }
    if super::rematch::asked_for(catalog) {
        super::rematch::offering(catalog, phase, &mut open)?;
    }
    Ok(open)
}

/// Bid for, price and fund the service orders of one phase. The potential output of the phase is
/// what its providers can supply once the funded orders of the period are served first.
///
/// A product with share rows clears its short markets first and carries what a provider could not serve to
/// the household's next provider (C6); any other product clears in provider order as it always did.
pub(super) fn admit_stage(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    requests: &[Request],
    phase: (ServiceStage, &InventoryLedger),
    performance: &mut Vec<ServicePerformanceReceipt>,
    movements: &mut Vec<MoneyTransferReceipt>,
    books: (
        &mut MarketTable,
        &CostClose,
        &mut HouseholdLists,
        &mut SharedCustom,
    ),
) -> Result<()> {
    let (phase, potential) = phase;
    let (markets, costs, lists, custom) = books;
    let owed = funded_receipts(catalog, state, phase, performance)?;
    let phase_books = Stage {
        index: LimitIndex::with_standing_prices(catalog, state)?,
        moment: match phase {
            ServiceStage::UtilityProvision => MarketMoment::Utility,
            ServiceStage::LocalServiceProvision => MarketMoment::LocalService,
        },
        potential,
        owed,
    };
    let mut order_ids: BTreeSet<_> = state.service_orders.iter().map(|r| r.order_id).collect();
    let walk: Vec<_> = phase_markets(catalog, requests, phase)?
        .into_iter()
        .collect();
    let mut at = 0;
    while at < walk.len() {
        let end = run_end(&walk, at);
        let run = &walk[at..end];
        // Public provision is dealt over its offices by their weights alone: it has no supply here to carry into.
        let shared = walk[at].0 .0.is_some()
            && run
                .iter()
                .any(|(_, members)| members.iter().any(|r| shared_request(custom, r)));
        let order = if shared {
            let mut shortages = vec![];
            for (key @ (_, provider, _, _), members) in run {
                let supply = phase_books.supply(*key);
                shortages.push((
                    *provider,
                    shortage(state, members, supply, (&*lists, &*custom))?,
                ));
            }
            carry::clearing_order(&shortages)
        } else {
            (0..run.len()).collect()
        };
        for position in order {
            let (key, members) = &run[position];
            let supply = phase_books.supply(*key);
            if shared {
                carry_into_market(state, members, supply, (&mut *lists, &mut *custom))?;
            }
            let cleared = clear_stage_market(
                (catalog, &mut *state),
                (&phase_books.index, phase_books.moment, supply),
                members,
                (&mut *markets, costs, &mut *lists, &mut *custom),
                (&mut order_ids, &mut *performance, &mut *movements),
            )?;
            if shared {
                pass_on_market(members, &cleared, (&*lists, &mut *custom))?;
            }
        }
        if shared {
            custom.end_run();
        }
        at = end;
    }
    if super::rematch::asked_for(catalog) {
        super::rematch::rematch(
            catalog,
            state,
            requests,
            (phase, potential),
            &mut order_ids,
            (&mut *performance, &mut *movements),
        )?;
    }
    performance.sort_by_key(|r| r.order_id);
    state.service_orders.sort_by_key(|r| r.order_id);
    if performance.len() > MAX_SERVICE_RECEIPTS_PER_PERIOD {
        return Err(MaterialCircuitError::RowLimit);
    }
    if performance
        .windows(2)
        .any(|r| r[0].order_id == r[1].order_id)
    {
        return Err(MaterialCircuitError::DuplicateRow);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recurring::households_tests as fixture;

    /// The local services stage of the two-clinic world, run by hand with the clinics' potential output given.
    fn staged(potential: (u64, u64)) -> Vec<ServicePerformanceReceipt> {
        staged_in(fixture::two_clinics_to_play(10_000, (1, 1)), potential)
    }

    fn staged_in(
        (catalog, mut state): (MaterialCatalog, MaterialCircuitState),
        potential: (u64, u64),
    ) -> Vec<ServicePerformanceReceipt> {
        let mut custom = SharedCustom::open(&catalog, &state).expect("the weights read");
        let asked = requests(&catalog, &state, &custom).expect("the requests are made");
        register_asks(&state, &asked, &mut custom).expect("the asks are posted");
        let mut lists =
            HouseholdLists::open(&catalog, &state, &[], &custom).expect("the lists open");
        let ledger: InventoryLedger = [
            (fixture::s(), potential.0),
            (fixture::second_seller(), potential.1),
        ]
        .into_iter()
        .map(|(site, quantity)| ((site, fixture::g(), fixture::u()), quantity))
        .collect();
        let costs = CostClose::new(&state, &catalog);
        let mut markets = MarketTable::default();
        let mut performance = vec![];
        admit_stage(
            &catalog,
            &mut state,
            &asked,
            (ServiceStage::LocalServiceProvision, &ledger),
            &mut performance,
            &mut vec![],
            (&mut markets, &costs, &mut lists, &mut custom),
        )
        .expect("the stage is admitted");
        performance
    }

    /// A workplace that needs three services has money for all of them, for a part, or for more than all.
    #[test]
    fn a_business_keeps_the_money_of_the_services_it_buys_later() {
        let request = |own, later| Request {
            order_id: OrderId::from_bytes([1; 32]),
            buyer: AccountId::Site(fixture::s()),
            provider: fixture::second_seller(),
            good: fixture::g(),
            unit: fixture::u(),
            requested: 10,
            floor: Currency::from_micro_units(100),
            tier: None,
            most: None,
            one_household: None,
            beside: Some((own, later, 0)),
        };
        assert_eq!(request(30, 70).purse(200), 30, "just enough for all");
        assert_eq!(
            request(30, 70).purse(250),
            80,
            "what is over may meet a dearer price"
        );
        assert_eq!(
            request(30, 70).purse(150),
            15,
            "half the money buys half of each"
        );
        assert_eq!(
            request(20, 0).purse(150),
            50,
            "the last may spend what is left"
        );
        assert_eq!(request(30, 70).purse(90), 0, "nothing under the floor");
        let alone = Request {
            beside: None,
            ..request(30, 70)
        };
        assert_eq!(alone.purse(250), 150);
    }

    /// (requested, admitted) of the household's need and of its comfort at one clinic.
    fn at(performance: &[ServicePerformanceReceipt], clinic: SiteId) -> ((u64, u64), (u64, u64)) {
        let need = recurring_service_order_id(
            1,
            AccountId::Household(fixture::h()),
            clinic,
            fixture::g(),
            fixture::u(),
        );
        let comfort = crate::recurring_service_want_order_id(
            1,
            fixture::h(),
            clinic,
            fixture::g(),
            fixture::u(),
            WantTier::Comfort,
        );
        let of = |id: OrderId| {
            performance
                .iter()
                .find(|row| row.order_id == id)
                .map_or((0, 0), |row| {
                    (row.requested_quantity, row.admitted_quantity)
                })
        };
        (of(need), of(comfort))
    }

    /// Two offices of one household: the service is left out of the paying order, so it is public provision.
    /// Each is asked by its weight (6 and 4 of 10), at the posted price and before what it can do is known: one that
    /// falls short falls short of its own part, and the other's part stands.
    #[test]
    fn two_offices_share_a_household_s_need_by_their_weights() {
        let (catalog, state) = fixture::two_clinics_to_play(10_000, (1, 1));
        let mut definition = (*catalog).clone();
        let mut other = definition.commodities[0].clone();
        other.good_id = GoodId::from_bytes([77; 32]);
        let policy = definition.market_clearing.as_mut().expect("a policy");
        policy.paying_order = vec![(other.good_id, other.unit_id)];
        policy.household_wants.clear();
        definition.commodities.push(other);
        let catalog = MaterialCatalog::try_new(definition).expect("offices may be shared");
        let performance = staged_in((catalog, state), (3, 0));
        assert_eq!(at(&performance, fixture::s()), ((6, 6), (0, 0)));
        assert_eq!(at(&performance, fixture::second_seller()), ((4, 4), (0, 0)));
    }

    #[test]
    fn a_struck_workplace_bids_only_for_what_its_kept_hours_use() {
        assert_eq!(kept_share(10, (1, 4)).expect("it fits"), 2);
        assert_eq!(kept_share(10, (0, 4)).expect("it fits"), 0);
        assert_eq!(kept_share(10, (4, 4)).expect("it fits"), 10);
        assert_eq!(kept_share(10, (0, 0)).expect("it fits"), 10);
        let (catalog, _) = fixture::two_clinics_to_play(10_000, (1, 1));
        let struck = SiteId::from_bytes([42; 32]);
        let request = |buyer| Request {
            order_id: OrderId::from_bytes([1; 32]),
            buyer,
            provider: fixture::s(),
            good: fixture::g(),
            unit: fixture::u(),
            requested: 9,
            floor: Currency::from_micro_units(0),
            tier: None,
            most: None,
            one_household: None,
            beside: None,
        };
        let mut asked = vec![
            request(AccountId::Site(struck)),
            request(AccountId::Household(fixture::h())),
            request(AccountId::Site(fixture::s())),
        ];
        let kept = BTreeMap::from([(struck, (1, 3))]);
        let bids = |rows: &[Request]| {
            rows.iter()
                .map(|row| (row.requested, row.capped(row.requested), row.held()))
                .collect::<Vec<_>>()
        };
        follow_hours_kept(&catalog, &mut asked, &kept).expect("the policy does not ask");
        assert_eq!(bids(&asked), [(9, 9, 0), (9, 9, 0), (9, 9, 0)]);
        let mut definition = (*catalog).clone();
        definition
            .market_clearing
            .as_mut()
            .expect("the world has a market policy")
            .services_follow_hours_worked = true;
        let asking = MaterialCatalog::try_new(definition).expect("the catalog stays valid");
        follow_hours_kept(&asking, &mut asked, &kept).expect("the requests follow the hours");
        // The struck workplace still asks 9; it bids for 3 and holds 6 back for its provider's plan.
        assert_eq!(bids(&asked), [(9, 3, 6), (9, 9, 0), (9, 9, 0)]);
    }

    #[test]
    fn a_clinic_with_room_takes_what_the_short_clinic_could_not_serve() {
        // The need of 10 asks 6 and 4 of the clinics and the comfort of 5 asks 3 and 2 (weights 6 and 4). The
        // first clinic can supply 3 of its 9: it is the shorter, clears first, and serves 3 of the need. The
        // second has room for 20 less its own 6: the household's missing 3 of the need and 3 of the comfort move
        // into it, so it is asked 7 and 5, and the household is served its whole need of 10 and comfort of 5.
        let performance = staged((3, 20));
        let (first_need, first_comfort) = at(&performance, fixture::s());
        let (second_need, second_comfort) = at(&performance, fixture::second_seller());
        assert_eq!(first_need, (6, 3));
        assert_eq!(first_comfort.1, 0);
        assert_eq!(second_need, (7, 7));
        assert_eq!(second_comfort, (5, 5));
    }

    #[test]
    fn a_full_clinic_takes_nothing_moved() {
        // The second clinic can supply only its own 6: it has no room, nothing moves into it, and the need that
        // the first could not serve goes unmet.
        let performance = staged((3, 6));
        let (second_need, second_comfort) = at(&performance, fixture::second_seller());
        assert_eq!(second_need, (4, 4));
        assert_eq!(second_comfort, (2, 2));
    }
}
