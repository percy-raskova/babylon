//! Admission spends existing cash; physical handoff and period consumption differ.

use super::{HouseholdConsumptionReceipt, HouseholdDemandReceipt, RecurringEconomy, Result};
use crate::clearing::{self, LadderBid, MarketMoment, MarketTable, Offer, OneHousehold};
use crate::custom::{carry, purse, Dealing, SharedCustom};
use crate::inventory::{self, InventoryLedger};
use crate::tiers::{HouseholdLists, ListRung};
use crate::transition::outbound::HandOver;
use crate::valuation::CostClose;
use crate::MaterialCatalog;
use crate::{
    AccountId, CircuitAccounting, FinalDemandOrder, FinalDemandPrincipalId, GoodId,
    LocalRetailFulfillmentReceipt, MarketBid, MarketClearingPolicy, MaterialCircuitError,
    MaterialCircuitState, MerchantHandlingReceipt, MonetaryBook, MonetaryCircuit,
    MoneyTransferReceipt, OrderId, OutboundOrderId, PurchaseEscrow, SiteId, UnitId,
    MAX_MATERIAL_CIRCUIT_ROWS,
};
use babylon_kernel::content_digest;
use babylon_kernel::currency::Currency;
use std::collections::{BTreeMap, BTreeSet};

type HouseholdKey = (FinalDemandPrincipalId, GoodId, UnitId);

/// Stable per-period household intent key used by admission and evidence joins.
#[must_use]
pub fn recurring_household_order_id(
    period: u64,
    key: (FinalDemandPrincipalId, GoodId, UnitId),
) -> OrderId {
    let mut bytes = b"babylon.recurring-household-order.v1\0".to_vec();
    bytes.extend_from_slice(&period.to_be_bytes());
    bytes.extend_from_slice(&key.0.as_bytes());
    bytes.extend_from_slice(&key.1.as_bytes());
    bytes.extend_from_slice(&key.2.as_bytes());
    OrderId::from_bytes(content_digest::sha256_of(&bytes))
}

/// Exact identity of one seller's part of a household's need of a product that has several sellers.
#[must_use]
pub fn recurring_household_seller_order_id(
    period: u64,
    key: (FinalDemandPrincipalId, GoodId, UnitId),
    seller: SiteId,
) -> OrderId {
    let mut bytes = b"babylon.recurring-household-order.v2\0".to_vec();
    bytes.extend_from_slice(&period.to_be_bytes());
    bytes.extend_from_slice(&key.0.as_bytes());
    bytes.extend_from_slice(&key.1.as_bytes());
    bytes.extend_from_slice(&key.2.as_bytes());
    bytes.extend_from_slice(&seller.as_bytes());
    OrderId::from_bytes(content_digest::sha256_of(&bytes))
}

/// The order id of a need's row: the version 2 id (it names its seller) when the key has share rows
/// (`shared`), the version 1 id otherwise, which leaves the seller out.
#[must_use]
pub fn household_order_id(
    period: u64,
    key: (FinalDemandPrincipalId, GoodId, UnitId),
    seller: SiteId,
    shared: bool,
) -> OrderId {
    if shared {
        recurring_household_seller_order_id(period, key, seller)
    } else {
        recurring_household_order_id(period, key)
    }
}

/// Whether the catalog deals the account's product over several sellers (the key has share rows).
#[must_use]
pub fn household_key_is_shared(
    catalog: &MaterialCatalog,
    key: (FinalDemandPrincipalId, GoodId, UnitId),
) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| !policy.shares_of(key.0, key.1, key.2).is_empty())
}

/// A purchase row's order id for the period: version 2 where its key has share rows.
fn catalog_order_id(
    catalog: &MaterialCatalog,
    period: u64,
    key: HouseholdKey,
    seller: SiteId,
) -> OrderId {
    household_order_id(period, key, seller, household_key_is_shared(catalog, key))
}

fn desired(required: u64, buffer: u64, stock: u64) -> Result<u64> {
    if required == 0 {
        return Ok(0);
    }
    required
        .checked_add(buffer)
        .map(|target| target.saturating_sub(stock))
        .ok_or(MaterialCircuitError::Arithmetic)
}

fn requirements(
    catalog: &MaterialCatalog,
    rows: &RecurringEconomy,
) -> Result<BTreeMap<HouseholdKey, u64>> {
    let households: BTreeMap<_, _> = rows
        .households
        .iter()
        .map(|r| (r.principal_id, r))
        .collect();
    catalog
        .household_needs
        .iter()
        .map(|need| {
            let cohort = households
                .get(&need.principal_id)
                .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
            let quantity = need.required_quantity(cohort)?;
            Ok(((need.principal_id, need.good_id, need.unit_id), quantity))
        })
        .collect()
}

fn household_phase(rows: &RecurringEconomy, period: u64) -> Result<()> {
    let previous = period
        .checked_sub(1)
        .ok_or(MaterialCircuitError::PeriodInvariant)?;
    if rows.last_household_admission_period != period
        || rows.last_household_consumption_period != previous
    {
        return Err(MaterialCircuitError::PeriodInvariant);
    }
    Ok(())
}

/// Admit once after payroll, sharing real cash in household/good/unit order.
/// Only completed staging is installed, including its admission cursor.
pub(crate) fn admit_household_orders(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    transfers: &mut Vec<MoneyTransferReceipt>,
) -> Result<Vec<HouseholdDemandReceipt>> {
    super::validate(catalog, state)?;
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Ok(vec![]);
    };
    let Some(rows) = &mut economy.recurring else {
        return Ok(vec![]);
    };
    let required = requirements(catalog, rows)?;
    let stock: BTreeMap<_, _> = rows
        .household_stocks
        .iter()
        .map(|r| ((r.principal_id, r.good_id, r.unit_id), r.quantity))
        .collect();
    let offers: BTreeMap<_, _> = rows
        .offers
        .iter()
        .map(|r| ((r.site_id, r.good_id, r.unit_id), r.unit_price))
        .collect();
    let existing: BTreeSet<_> = state
        .final_demand_orders
        .iter()
        .map(|r| r.order_id)
        .collect();
    let mut policies: Vec<_> = rows.household_purchases.iter().collect();
    policies.sort_by_key(|r| (r.principal_id, r.good_id, r.unit_id));
    let mut book = economy.book.clone();
    let mut orders = vec![];
    let mut movements = vec![];
    let mut receipts = vec![];
    for policy in policies {
        let key = (policy.principal_id, policy.good_id, policy.unit_id);
        let Some(&opening_stock) = stock.get(&key) else {
            continue;
        };
        let id = catalog_order_id(catalog, state.period, key, policy.retailer_site_id);
        if existing.contains(&id) {
            return Err(MaterialCircuitError::DuplicateRow);
        }
        let required_quantity = *required
            .get(&key)
            .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
        let desired_quantity = desired(
            required_quantity,
            policy.target_closing_stock,
            opening_stock,
        )?;
        let requested_quantity = if policy.enabled {
            desired_quantity.min(policy.maximum_purchase)
        } else {
            0
        };
        let unit_price = *offers
            .get(&(policy.retailer_site_id, policy.good_id, policy.unit_id))
            .ok_or(MaterialCircuitError::PurchaseInvariant)?;
        let buyer = AccountId::Household(policy.principal_id);
        let affordable = book.cash(buyer)?.micro_units() / unit_price.micro_units();
        let admitted_quantity = u64::try_from(affordable.min(i128::from(requested_quantity)))
            .map_err(|_| MaterialCircuitError::Arithmetic)?;
        let demand = HouseholdDemandReceipt {
            period: state.period,
            principal_id: policy.principal_id,
            retailer_site_id: policy.retailer_site_id,
            good_id: policy.good_id,
            unit_id: policy.unit_id,
            order_id: id,
            opening_stock,
            required_quantity,
            desired_quantity,
            requested_quantity,
            admitted_quantity,
            fulfilled_quantity: 0,
            expired_quantity: 0,
            unit_price,
        };
        if admitted_quantity > 0 {
            let retail = state
                .final_demand_orders
                .len()
                .checked_add(orders.len())
                .and_then(|n| n.checked_add(1))
                .ok_or(MaterialCircuitError::Arithmetic)?;
            crate::transition::check_order_principal_limits(
                state.orders.len(),
                retail,
                state.service_orders.len(),
            )?;
            let (order, movement) = fund_order(&mut book, &demand)?;
            orders.push(order);
            movements.push(movement);
        }
        receipts.push(demand);
    }
    economy.book = book;
    rows.last_household_admission_period = state.period;
    state.final_demand_orders.extend(orders);
    state.final_demand_orders.sort_by_key(|r| r.order_id);
    transfers.extend(movements);
    Ok(receipts)
}

/// What selling goods to households at the market's price leaves behind.
pub(crate) struct HouseholdGoodsSale {
    /// Final: fulfilled equals admitted and nothing is expired.
    pub demand: Vec<HouseholdDemandReceipt>,
    pub fulfillments: Vec<LocalRetailFulfillmentReceipt>,
    pub handling: Vec<MerchantHandlingReceipt>,
}

/// A household's plan to buy one good at its retailer in this period.
pub(crate) struct Intent {
    pub(crate) principal_id: FinalDemandPrincipalId,
    pub(crate) retailer_site_id: SiteId,
    pub(crate) good_id: GoodId,
    pub(crate) unit_id: UnitId,
    pub(crate) order_id: OrderId,
    opening_stock: u64,
    required_quantity: u64,
    desired_quantity: u64,
    pub(crate) requested_quantity: u64,
    quote: Currency,
    /// What one of the account's households has for the good, where the policy limits what a unit costs it
    /// (ADR407).
    pub(crate) one_household: Option<OneHousehold>,
}

/// The plans of every household with a stock row, in household, good, unit and seller order. A product
/// with several sellers (`custom`) is asked of each by its part; the product's required, opening and
/// desired quantities are the same on each of its rows.
pub(crate) fn household_intents(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    rows: &RecurringEconomy,
    custom: &SharedCustom,
) -> Result<Vec<Intent>> {
    let required = requirements(catalog, rows)?;
    let cohorts: BTreeMap<_, _> = rows
        .households
        .iter()
        .map(|r| (r.principal_id, r))
        .collect();
    let stock: BTreeMap<_, _> = rows
        .household_stocks
        .iter()
        .map(|r| ((r.principal_id, r.good_id, r.unit_id), r.quantity))
        .collect();
    let offers: BTreeMap<_, _> = rows
        .offers
        .iter()
        .map(|r| ((r.site_id, r.good_id, r.unit_id), r.unit_price))
        .collect();
    let existing: BTreeSet<_> = state
        .final_demand_orders
        .iter()
        .map(|r| r.order_id)
        .collect();
    let mut policies: Vec<_> = rows.household_purchases.iter().collect();
    policies.sort_by_key(|r| (r.principal_id, r.good_id, r.unit_id));
    let mut intents = vec![];
    let mut dealing = Dealing::default();
    for policy in policies {
        let key = (policy.principal_id, policy.good_id, policy.unit_id);
        let Some(&opening_stock) = stock.get(&key) else {
            continue;
        };
        let order_id = catalog_order_id(catalog, state.period, key, policy.retailer_site_id);
        if existing.contains(&order_id) {
            return Err(MaterialCircuitError::DuplicateRow);
        }
        let required_quantity = *required
            .get(&key)
            .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
        let desired_quantity = desired(
            required_quantity,
            policy.target_closing_stock,
            opening_stock,
        )?;
        let asked = if policy.enabled {
            desired_quantity.min(policy.maximum_purchase)
        } else {
            0
        };
        let requested_quantity = if custom.is_shared(&key) {
            dealing.part(custom, key, asked, policy.retailer_site_id)?
        } else {
            asked
        };
        let quote = *offers
            .get(&(policy.retailer_site_id, policy.good_id, policy.unit_id))
            .ok_or(MaterialCircuitError::PurchaseInvariant)?;
        intents.push(Intent {
            principal_id: policy.principal_id,
            retailer_site_id: policy.retailer_site_id,
            good_id: policy.good_id,
            unit_id: policy.unit_id,
            order_id,
            opening_stock,
            required_quantity,
            desired_quantity,
            requested_quantity,
            quote,
            one_household: cohorts
                .get(&policy.principal_id)
                .and_then(|cohort| OneHousehold::of(catalog, required_quantity, cohort)),
        });
    }
    Ok(intents)
}

fn economy_mut(state: &mut MaterialCircuitState) -> Result<&mut MonetaryCircuit> {
    match &mut state.accounting {
        CircuitAccounting::Monetary(economy) => Ok(economy),
        CircuitAccounting::PhysicalControl => Err(MaterialCircuitError::MonetaryInvariant),
    }
}

/// Sell goods to households at the market's price, where `admit_household_orders` admits them at
/// the posted price. Each retailer's markets clear in the campaign's order of paying, and the
/// buyers of one market in order identity. A household's purchase is handed over, paid and retired
/// at once, so nothing the seller does later in the period can take it back.
///
/// # Errors
/// `MarketClearingInvariant` for a catalog without a market policy, or for a household that still
/// holds an order of an earlier period; the refusals of the rule, the hand-over and the book.
pub(crate) fn sell_household_goods(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    costs: &mut CostClose,
    transfers: &mut Vec<MoneyTransferReceipt>,
    markets: &mut MarketTable,
    lists: &mut HouseholdLists,
    custom: &mut SharedCustom,
) -> Result<HouseholdGoodsSale> {
    super::validate(catalog, state)?;
    let policy = catalog
        .market_clearing
        .as_ref()
        .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
    let mut sale = HouseholdGoodsSale {
        demand: vec![],
        fulfillments: vec![],
        handling: vec![],
    };
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Ok(sale);
    };
    let Some(rows) = &economy.recurring else {
        return Ok(sale);
    };
    let households: BTreeSet<_> = rows.households.iter().map(|r| r.principal_id).collect();
    if state
        .final_demand_orders
        .iter()
        .any(|order| households.contains(&order.demand_principal_id))
    {
        return Err(MaterialCircuitError::MarketClearingInvariant);
    }
    let mut intents = household_intents(catalog, state, rows, custom)?;
    let stocked = intents.len();
    intents.extend(bare_want_intents(catalog, state, rows, &intents)?);
    register_asks(custom, &intents, lists)?;
    let walk = markets_in_order(policy, &intents);
    let mut offer = Offer::new(catalog, state)?;
    let stock_at = stock_positions(rows);
    let mut paid = vec![(Currency::from_micro_units(0), 0_u64); intents.len()];
    let mut selling = Selling {
        offer: &mut offer,
        costs,
        transfers,
        markets,
        lists,
        custom,
        rules: BidRules {
            need_budget: clearing::budget::asked_for(catalog),
            want_budget: clearing::budget::asked_for_wants(catalog),
            need_first: clearing::budget::hands_pay(catalog),
        },
        inventory: inventory::take_inventory(state),
        stock_at,
    };
    if clearing::budget::hands_pay(catalog) {
        keep_hands_where_they_pay(catalog, state, &intents, &walk, &mut selling)?;
    }
    let mut at = 0;
    while at < walk.len() {
        let end = run_end(&walk, at);
        clear_run(
            (catalog, &mut *state),
            &mut intents,
            &walk[at..end],
            &mut selling,
            (&mut sale, &mut paid),
        )?;
        at = end;
    }
    inventory::publish_inventory(state, selling.inventory);
    sale.demand = intents
        .iter()
        .take(stocked)
        .zip(&paid)
        .map(|(intent, &(unit_price, sold))| HouseholdDemandReceipt {
            period: state.period,
            principal_id: intent.principal_id,
            retailer_site_id: intent.retailer_site_id,
            good_id: intent.good_id,
            unit_id: intent.unit_id,
            order_id: intent.order_id,
            opening_stock: intent.opening_stock,
            required_quantity: intent.required_quantity,
            desired_quantity: intent.desired_quantity,
            requested_quantity: intent.requested_quantity,
            admitted_quantity: sold,
            fulfilled_quantity: sold,
            expired_quantity: 0,
            unit_price,
        })
        .collect();
    let period = state.period;
    let economy = economy_mut(state)?;
    let rows = economy
        .recurring
        .as_mut()
        .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
    rows.last_household_admission_period = period;
    Ok(sale)
}

/// A goods market: its place in the order of paying, its seller, and the product.
type MarketKey = (usize, SiteId, GoodId, UnitId);

/// The goods markets the asks fall in, in the order in which they sell, each with its asks by order identity.
fn markets_in_order(
    policy: &MarketClearingPolicy,
    intents: &[Intent],
) -> Vec<(MarketKey, Vec<usize>)> {
    let mut by_market: BTreeMap<MarketKey, Vec<usize>> = BTreeMap::new();
    for (index, intent) in intents.iter().enumerate() {
        let place = policy
            .place(intent.good_id, intent.unit_id)
            .unwrap_or(usize::MAX);
        by_market
            .entry((
                place,
                intent.retailer_site_id,
                intent.good_id,
                intent.unit_id,
            ))
            .or_default()
            .push(index);
    }
    let mut walk: Vec<(MarketKey, Vec<usize>)> = by_market.into_iter().collect();
    for (_, members) in &mut walk {
        members.sort_by_key(|&index| intents[index].order_id);
    }
    walk
}

/// The end of the run of markets that starts at `at`: the markets of one product, which sit side by side
/// (the key leads with the product's place). A product left out of the order of paying has no run to speak of.
fn run_end(walk: &[(MarketKey, Vec<usize>)], at: usize) -> usize {
    let (place, _, good, unit) = walk[at].0;
    if place == usize::MAX {
        return at + 1;
    }
    walk[at..]
        .iter()
        .position(|((p, _, g, u), _)| (*p, *g, *u) != (place, good, unit))
        .map_or(walk.len(), |len| at + len)
}

fn intent_key(intent: &Intent) -> HouseholdKey {
    (intent.principal_id, intent.good_id, intent.unit_id)
}

/// Clear one product's run of markets. A product with share rows clears its short markets first and carries
/// what a seller could not serve to the household's next seller (C6); any other product clears in seller order
/// as it always did.
fn clear_run(
    context: (&MaterialCatalog, &mut MaterialCircuitState),
    intents: &mut [Intent],
    run: &[(MarketKey, Vec<usize>)],
    selling: &mut Selling<'_, '_>,
    outcome: (&mut HouseholdGoodsSale, &mut [(Currency, u64)]),
) -> Result<()> {
    let (catalog, state) = context;
    let (sale, paid) = outcome;
    let shared = run.iter().any(|(_, members)| {
        members
            .iter()
            .any(|&index| selling.custom.is_shared(&intent_key(&intents[index])))
    });
    let order = if shared {
        let shortages = shortages_of(state, intents, run, selling)?;
        carry::clearing_order(&shortages)
    } else {
        (0..run.len()).collect()
    };
    for at in order {
        let members = &run[at].1;
        if shared {
            carry_into_market(state, intents, members, selling)?;
        }
        let cleared = sell_market((catalog, &mut *state), intents, members, selling)?;
        let first = &intents[members[0]];
        selling
            .offer
            .is_sold((first.retailer_site_id, first.good_id, first.unit_id));
        sale.fulfillments.extend(cleared.hand_over.fulfillments);
        sale.handling.extend(cleared.hand_over.handling);
        for &index in members {
            paid[index] = (
                cleared.price,
                cleared.sold.get(&index).copied().unwrap_or(0),
            );
        }
        if shared {
            pass_on_market(
                intents,
                members,
                &cleared.sold,
                &cleared.wants,
                cleared.price,
                selling,
            )?;
        }
    }
    if shared {
        selling.custom.end_run();
    }
    Ok(())
}

/// What a market's members ask, and who among them would take carried units.
struct Asked {
    /// The units its bidders ask: the need and every rung of each.
    asks: u64,
    /// The orders its bidders make: one a bid, or one a rung where households have wants.
    orders: u64,
    /// The members the key's earlier rows left units for, with money to buy them.
    takers: Vec<Taker>,
}

struct Taker {
    index: usize,
    carried: [u64; 3],
    /// Whether the member bids on its own asks, so that its orders are already counted.
    bidding: bool,
    /// The orders it would make were it to bid.
    rungs: u64,
}

/// What the market's members ask now, as `price_needs` and `price_rungs` would bid.
fn market_asked(
    state: &MaterialCircuitState,
    intents: &[Intent],
    members: &[usize],
    selling: &Selling<'_, '_>,
) -> Result<Asked> {
    let mut asked = Asked {
        asks: 0,
        orders: 0,
        takers: vec![],
    };
    for &index in members {
        let intent = &intents[index];
        let key = intent_key(intent);
        let cash = household_cash(state, intent.principal_id)?;
        let purse = if selling.custom.is_shared(&key) {
            selling
                .custom
                .purse_peek(&key, intent.retailer_site_id, cash)?
        } else {
            cash
        };
        let (wanted, rungs) = if selling.lists.is_empty() {
            (intent.requested_quantity, 1)
        } else {
            let rungs = selling.lists.rungs(
                intent.principal_id,
                intent.good_id,
                intent.unit_id,
                intent.retailer_site_id,
                intent.requested_quantity,
            )?;
            let wanted = rungs
                .iter()
                .try_fold(0_u64, |sum, r| sum.checked_add(r.rung.wanted))
                .ok_or(MaterialCircuitError::Arithmetic)?;
            (
                wanted,
                u64::try_from(rungs.len()).map_err(|_| MaterialCircuitError::Arithmetic)?,
            )
        };
        let bidding = wanted > 0 && purse.micro_units() > 0;
        if bidding {
            asked.asks = asked
                .asks
                .checked_add(wanted)
                .ok_or(MaterialCircuitError::Arithmetic)?;
            asked.orders = asked
                .orders
                .checked_add(rungs)
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
        if let Some(carry) = selling.custom.carried(&key).filter(|c| c.has_units()) {
            if purse.micro_units() > 0 {
                asked.takers.push(Taker {
                    index,
                    carried: carry.units(),
                    bidding,
                    rungs,
                });
            }
        }
    }
    Ok(asked)
}

/// Each market's shortage of a shared product, asks less supply, before any of them clears.
fn shortages_of(
    state: &MaterialCircuitState,
    intents: &[Intent],
    run: &[(MarketKey, Vec<usize>)],
    selling: &Selling<'_, '_>,
) -> Result<Vec<(SiteId, i128)>> {
    run.iter()
        .map(|((_, seller, good, unit), members)| {
            let asked = market_asked(state, intents, members, selling)?;
            let supply = selling.offer.supply(*seller, *good, *unit, asked.orders)?;
            Ok((*seller, i128::from(asked.asks) - i128::from(supply)))
        })
        .collect()
}

/// What waits for this market's members from the earlier rows of their products moves in, but only into the room
/// the market has left after its own asks: the need of every member first, then the comfort, then the luxury.
fn carry_into_market(
    state: &MaterialCircuitState,
    intents: &mut [Intent],
    members: &[usize],
    selling: &mut Selling<'_, '_>,
) -> Result<()> {
    let asked = market_asked(state, intents, members, selling)?;
    if asked.takers.is_empty() {
        return Ok(());
    }
    let first = &intents[members[0]];
    let seller = (first.retailer_site_id, first.good_id, first.unit_id);
    // The orders are counted as if every taker bid: the offer holds back more with more orders, so the room
    // never counts on hours the carried bids will need.
    let mut orders = asked.orders;
    for taker in asked.takers.iter().filter(|taker| !taker.bidding) {
        orders = orders
            .checked_add(taker.rungs)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    let supply = selling.offer.supply(seller.0, seller.1, seller.2, orders)?;
    let mut takers = asked.takers;
    takers.sort_by_key(|taker| intents[taker.index].principal_id);
    let carried: Vec<[u64; 3]> = takers.iter().map(|taker| taker.carried).collect();
    let took = carry::deal_room(carry::room_left(supply, asked.asks), &carried)?;
    for (taker, took) in takers.iter().zip(took) {
        if took.iter().all(|&units| units == 0) {
            continue;
        }
        let key = intent_key(&intents[taker.index]);
        let lists = !selling.lists.is_empty();
        for (origin, from) in selling.custom.take_carried(&key, took)? {
            for (tier, &units) in (1_u8..).zip(&from).filter(|_| lists) {
                selling.lists.lower(key, origin, tier, units)?;
            }
        }
        intents[taker.index].requested_quantity = intents[taker.index]
            .requested_quantity
            .checked_add(took[0])
            .ok_or(MaterialCircuitError::Arithmetic)?;
        for (tier, &units) in (1_u8..).zip(&took).filter(|_| lists) {
            selling.lists.raise(key, seller.0, tier, units)?;
        }
    }
    Ok(())
}

/// A market of shared products has cleared: what each member did not get, the money of its purse it did not
/// spend and its reserves wait for the household's next seller.
fn pass_on_market(
    intents: &[Intent],
    members: &[usize],
    sold: &BTreeMap<usize, u64>,
    wants: &[(usize, OrderId, u64)],
    price: Currency,
    selling: &mut Selling<'_, '_>,
) -> Result<()> {
    // The want units each member bought, read once for the market: a member is not looked up in every want.
    let mut bought_wants: BTreeMap<usize, u64> = BTreeMap::new();
    for &(at, _, quantity) in wants {
        let total = bought_wants.entry(at).or_insert(0);
        *total = total
            .checked_add(quantity)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    for &index in members {
        let intent = &intents[index];
        let key = intent_key(intent);
        if !selling.custom.is_shared(&key) {
            continue;
        }
        let bought = sold
            .get(&index)
            .copied()
            .unwrap_or(0)
            .checked_add(bought_wants.get(&index).copied().unwrap_or(0))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let spent = price
            .micro_units()
            .checked_mul(i128::from(bought))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let unmet = if selling.lists.is_empty() {
            [
                intent
                    .requested_quantity
                    .saturating_sub(sold.get(&index).copied().unwrap_or(0)),
                0,
                0,
            ]
        } else {
            selling.lists.unmet(key, intent.retailer_site_id)
        };
        selling.custom.pass_on(
            &key,
            intent.retailer_site_id,
            Currency::from_micro_units(spent),
            unmet,
        )?;
    }
    Ok(())
}

/// What the market policy asks of every household's bid.
#[derive(Clone, Copy)]
struct BidRules {
    /// A bid for a need spends at most the posted cost of what it asks (PER-378).
    need_budget: bool,
    /// A bid for a want does too (ADR389).
    want_budget: bool,
    /// The units an account buys go to its need before its wants (ADR409).
    need_first: bool,
}

/// The accumulators that every market of one moment of sale shares.
struct Selling<'a, 'c> {
    offer: &'a mut Offer<'c>,
    costs: &'a mut CostClose,
    transfers: &'a mut Vec<MoneyTransferReceipt>,
    markets: &'a mut MarketTable,
    lists: &'a mut HouseholdLists,
    /// What each seller of a shared product sees of an account's money (C5).
    custom: &'a mut SharedCustom,
    rules: BidRules,
    /// The state's stocks while the moment's markets sell, taken once and published after the last sale:
    /// turning them into a ledger and back for every market is a square.
    inventory: InventoryLedger,
    /// Where each household's stock row stands. Selling changes the rows' quantities, never their order.
    stock_at: BTreeMap<HouseholdKey, usize>,
}

/// Where each household stock row stands, the first of its key.
fn stock_positions(rows: &RecurringEconomy) -> BTreeMap<HouseholdKey, usize> {
    let mut stock_at = BTreeMap::new();
    for (at, row) in rows.household_stocks.iter().enumerate() {
        stock_at
            .entry((row.principal_id, row.good_id, row.unit_id))
            .or_insert(at);
    }
    stock_at
}

/// What a household's bid at one seller can spend: its cash, or for a product with several sellers the
/// part of the purse the product's first market took, dealt by what each seller is asked.
fn bid_purse(custom: &mut SharedCustom, intent: &Intent, cash: Currency) -> Result<Currency> {
    let key = (intent.principal_id, intent.good_id, intent.unit_id);
    if custom.is_shared(&key) {
        custom.purse(&key, intent.retailer_site_id, cash)
    } else {
        Ok(cash)
    }
}

/// For a shared product, each rung's reserve becomes the seller's part of it (C5) with what the earlier
/// rows held on the same tier (C6); other rungs are kept.
fn shared_reserves(
    custom: &mut SharedCustom,
    intent: &Intent,
    rungs: &mut [ListRung],
) -> Result<()> {
    let key = (intent.principal_id, intent.good_id, intent.unit_id);
    if !custom.is_shared(&key) {
        return Ok(());
    }
    for rung in rungs {
        rung.rung.reserve =
            custom.rung_reserve(&key, intent.retailer_site_id, rung.tier, rung.rung.reserve)?;
    }
    Ok(())
}

/// The posted cost of what each seller of a shared product is asked, need and wants, for the purse and
/// the reserves of the moment's bids. A want's quantity is the list's item at that seller.
fn register_asks(
    custom: &mut SharedCustom,
    intents: &[Intent],
    lists: &HouseholdLists,
) -> Result<()> {
    let mut asked = BTreeMap::<(HouseholdKey, SiteId), u128>::new();
    let mut add = |row: (HouseholdKey, SiteId), cost: u128| -> Result<()> {
        let total = asked.entry(row).or_insert(0);
        *total = total
            .checked_add(cost)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        Ok(())
    };
    let mut goods = BTreeSet::<HouseholdKey>::new();
    for intent in intents {
        let key = (intent.principal_id, intent.good_id, intent.unit_id);
        if custom.is_shared(&key) {
            goods.insert(key);
            add(
                (key, intent.retailer_site_id),
                purse::posted_cost(intent.requested_quantity, intent.quote)?,
            )?;
        }
    }
    for (row, cost) in lists.want_costs()? {
        if goods.contains(&row.0) {
            add(row, cost)?;
        }
    }
    custom.set_asked(asked);
    Ok(())
}

struct ClearedMarket {
    price: Currency,
    /// What each buyer, by intent index, bought to meet its need.
    sold: BTreeMap<usize, u64>,
    /// What each buyer, by intent index, bought of its wants: the want's order and quantity.
    wants: Vec<(usize, OrderId, u64)>,
    hand_over: HandOver,
}

/// One household's purchase in one market: its need, or one of its wants.
struct Sale {
    order_id: OrderId,
    principal_id: FinalDemandPrincipalId,
    retailer_site_id: SiteId,
    good_id: GoodId,
    unit_id: UnitId,
    quantity: u64,
    /// A want is used at its purchase and never reaches the household's stock.
    want: bool,
}

impl Sale {
    fn of(intent: &Intent, order_id: OrderId, quantity: u64, want: bool) -> Self {
        Self {
            order_id,
            principal_id: intent.principal_id,
            retailer_site_id: intent.retailer_site_id,
            good_id: intent.good_id,
            unit_id: intent.unit_id,
            quantity,
            want,
        }
    }
}

/// The price of one market and what each buyer's rungs bought at it.
struct Priced {
    price: Currency,
    /// What each buyer, by intent index, bought to meet its need.
    sold: BTreeMap<usize, u64>,
    /// What each buyer, by intent index, bought of its wants: the want's order and quantity.
    wants: Vec<(usize, OrderId, u64)>,
}

/// The plans of the accounts that want a goods product they do not need, in household, good and
/// unit order. They plan to buy none of it as a need, so a catalog without wants has none.
fn bare_want_intents(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    rows: &RecurringEconomy,
    intents: &[Intent],
) -> Result<Vec<Intent>> {
    let Some(policy) = &catalog.market_clearing else {
        return Ok(vec![]);
    };
    // Each family is read once into a map by key, not scanned for every want.
    let planned: BTreeSet<HouseholdKey> = intents
        .iter()
        .map(|i| (i.principal_id, i.good_id, i.unit_id))
        .collect();
    let keys: BTreeSet<HouseholdKey> = policy
        .household_wants
        .iter()
        .map(|want| (want.principal_id, want.good_id, want.unit_id))
        .filter(|&(_, good, unit)| !crate::services::is_service(catalog, good, unit))
        .filter(|key| !planned.contains(key))
        .collect();
    // Each key's purchase rows, one a seller: a bare want is planned at every one of them.
    let mut purchases = BTreeMap::<HouseholdKey, Vec<_>>::new();
    for p in &rows.household_purchases {
        purchases
            .entry((p.principal_id, p.good_id, p.unit_id))
            .or_default()
            .push(p);
    }
    let mut quotes = BTreeMap::new();
    for o in &rows.offers {
        quotes
            .entry((o.site_id, o.good_id, o.unit_id))
            .or_insert(o.unit_price);
    }
    let mut bare = vec![];
    for key in keys {
        let rows = purchases
            .get(&key)
            .filter(|rows| !rows.is_empty())
            .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
        for purchase in rows {
            let quote = quotes
                .get(&(purchase.retailer_site_id, key.1, key.2))
                .copied()
                .ok_or(MaterialCircuitError::PurchaseInvariant)?;
            bare.push(Intent {
                principal_id: key.0,
                retailer_site_id: purchase.retailer_site_id,
                good_id: key.1,
                unit_id: key.2,
                order_id: catalog_order_id(catalog, state.period, key, purchase.retailer_site_id),
                opening_stock: 0,
                required_quantity: 0,
                desired_quantity: 0,
                requested_quantity: 0,
                quote,
                one_household: None,
            });
        }
    }
    Ok(bare)
}

/// Clear one market: find its price, then complete each household's purchase.
fn sell_market(
    context: (&MaterialCatalog, &mut MaterialCircuitState),
    intents: &[Intent],
    members: &[usize],
    selling: &mut Selling<'_, '_>,
) -> Result<ClearedMarket> {
    let (catalog, state) = context;
    let first = &intents[members[0]];
    let seller = (first.retailer_site_id, first.good_id, first.unit_id);
    let priced = if selling.lists.is_empty() {
        price_needs(state, intents, members, selling)?
    } else {
        price_rungs(state, intents, members, selling)?
    };
    // Each sale is handed over on its own and charged its own handling hours.
    for &quantity in priced
        .sold
        .values()
        .chain(priced.wants.iter().map(|(_, _, quantity)| quantity))
        .filter(|&&quantity| quantity > 0)
    {
        selling.offer.take(seller.0, seller.1, seller.2, quantity)?;
    }
    let mut sales: Vec<Sale> = priced
        .sold
        .iter()
        .map(|(&index, &quantity)| {
            Sale::of(&intents[index], intents[index].order_id, quantity, false)
        })
        .collect();
    sales.extend(
        priced
            .wants
            .iter()
            .map(|&(index, order, quantity)| Sale::of(&intents[index], order, quantity, true)),
    );
    let hand_over = complete_purchases(catalog, state, &sales, priced.price, selling)?;
    Ok(ClearedMarket {
        price: priced.price,
        sold: priced.sold,
        wants: priced.wants,
        hand_over,
    })
}

/// A market of households that only need: every bid has one rung, as the price rule first priced it.
fn price_needs(
    state: &MaterialCircuitState,
    intents: &[Intent],
    members: &[usize],
    selling: &mut Selling<'_, '_>,
) -> Result<Priced> {
    let first = &intents[members[0]];
    let seller = (first.retailer_site_id, first.good_id, first.unit_id);
    let mut bids = vec![];
    let mut bidders = vec![];
    for &index in members {
        let intent = &intents[index];
        let purse = bid_purse(
            selling.custom,
            intent,
            household_cash(state, intent.principal_id)?,
        )?;
        let purse = clearing::budget::purse_of_need(
            selling.rules.need_budget,
            purse,
            intent.requested_quantity,
            first.quote,
        )?;
        if intent.requested_quantity > 0 && purse.micro_units() > 0 {
            bids.push(MarketBid {
                wanted: intent.requested_quantity,
                purse,
                limit: intent
                    .one_household
                    .map(|one| one.for_a_need(first.quote))
                    .transpose()?,
            });
            bidders.push(index);
        }
    }
    let orders = u64::try_from(bids.len()).map_err(|_| MaterialCircuitError::Arithmetic)?;
    let supply = selling.offer.supply(seller.0, seller.1, seller.2, orders)?;
    let outcome = clearing::clear_market(supply, first.quote, &bids)?;
    selling.markets.record(
        state.period,
        MarketMoment::HouseholdGoods,
        seller,
        first.quote,
        supply,
        bids.len(),
        &outcome,
        clearing::one_rung(&bids),
    )?;
    let sold = bidders
        .iter()
        .zip(&outcome.quantities)
        .filter(|(_, &quantity)| quantity > 0)
        .map(|(&index, &quantity)| (index, quantity))
        .collect();
    Ok(Priced {
        price: outcome.price,
        sold,
        wants: vec![],
    })
}

/// Each shop short of hands or room uses them where they bring in the most (ADR409). The bids are the ones its
/// buyers would make for each of its products as the period's sales open; a shop with enough keeps nothing.
fn keep_hands_where_they_pay(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    intents: &[Intent],
    walk: &[(MarketKey, Vec<usize>)],
    selling: &mut Selling<'_, '_>,
) -> Result<()> {
    let mut shops: BTreeMap<SiteId, Vec<usize>> = BTreeMap::new();
    for (at, ((_, site, good, unit), _)) in walk.iter().enumerate() {
        if selling.offer.holds((*site, *good, *unit)).1.is_some() {
            shops.entry(*site).or_default().push(at);
        }
    }
    // The bids are only read here, so the purses they open are not the sales' own.
    let mut custom = selling.custom.clone();
    for markets in shops.values() {
        let mut products = Vec::with_capacity(markets.len());
        let mut hands = (0, 0);
        for &at in markets {
            let ((_, site, good, unit), members) = &walk[at];
            let (stock, held) = selling.offer.holds((*site, *good, *unit));
            hands = held.ok_or(MaterialCircuitError::MerchantInvariant)?;
            let (bids, _) = rung_bids(
                state,
                intents,
                members,
                (selling.lists, &mut custom),
                selling.rules,
            )?;
            products.push(clearing::hands::Product {
                quote: intents[members[0]].quote,
                block: crate::transition::merchant_admission::handling_row(
                    catalog, *site, *good, *unit,
                )?,
                grams: catalog.grams_per_unit(*good, *unit)?,
                stock,
                bids,
            });
        }
        let Some(sold) = clearing::hands::where_they_pay(&products, hands.0, hands.1)? else {
            continue;
        };
        for (&at, units) in markets.iter().zip(sold) {
            let ((_, site, good, unit), _) = &walk[at];
            selling.offer.keep((*site, *good, *unit), units);
        }
    }
    Ok(())
}

/// The member and the rungs behind each bid of a market, in the bids' order.
type Bidders = Vec<(usize, Vec<ListRung>)>;

/// A market's bids, each household's a rung for its need and one for each want of the product, and the member and
/// the rungs behind each.
fn rung_bids(
    state: &MaterialCircuitState,
    intents: &[Intent],
    members: &[usize],
    books: (&HouseholdLists, &mut SharedCustom),
    rules: BidRules,
) -> Result<(Vec<LadderBid>, Bidders)> {
    let (lists, custom) = books;
    let first = &intents[members[0]];
    let mut bids = vec![];
    let mut bidders = vec![];
    for &index in members {
        let intent = &intents[index];
        let purse = bid_purse(custom, intent, household_cash(state, intent.principal_id)?)?;
        let mut rungs = lists.rungs(
            intent.principal_id,
            intent.good_id,
            intent.unit_id,
            intent.retailer_site_id,
            intent.requested_quantity,
        )?;
        shared_reserves(custom, intent, &mut rungs)?;
        let wanted = rungs
            .iter()
            .try_fold(0_u64, |sum, r| sum.checked_add(r.rung.wanted))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        if wanted > 0 && purse.micro_units() > 0 {
            let need_budget = if rules.need_budget {
                Some(clearing::budget::of_ask(
                    intent.requested_quantity,
                    first.quote,
                )?)
            } else {
                None
            };
            bids.push(LadderBid {
                rungs: rungs.iter().map(|r| r.rung).collect(),
                purse,
                limit: None,
                need_budget,
                wants_posted: rules.want_budget.then_some(first.quote),
                dearest: rungs.iter().map(|r| r.dearest).collect(),
                need_first: rules.need_first,
            });
            bidders.push((index, rungs));
        }
    }
    Ok((bids, bidders))
}

/// A market in a catalog with wants: each household bids a rung for its need and one for each want
/// of the product, and the market prices the bids' totals as it does one-rung bids.
fn price_rungs(
    state: &MaterialCircuitState,
    intents: &[Intent],
    members: &[usize],
    selling: &mut Selling<'_, '_>,
) -> Result<Priced> {
    let first = &intents[members[0]];
    let seller = (first.retailer_site_id, first.good_id, first.unit_id);
    let (bids, bidders) = rung_bids(
        state,
        intents,
        members,
        (selling.lists, selling.custom),
        selling.rules,
    )?;
    let orders = bids
        .iter()
        .try_fold(0_u64, |sum, bid| {
            u64::try_from(bid.rungs.len())
                .ok()
                .and_then(|rungs| sum.checked_add(rungs))
        })
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let supply = selling.offer.supply(seller.0, seller.1, seller.2, orders)?;
    let outcome = clearing::clear_ladder_market(supply, first.quote, &bids)?;
    selling.markets.record(
        state.period,
        MarketMoment::HouseholdGoods,
        seller,
        first.quote,
        supply,
        bids.len(),
        &outcome.totals()?,
        bids.clone(),
    )?;
    let mut priced = Priced {
        price: outcome.price,
        sold: BTreeMap::new(),
        wants: vec![],
    };
    let mut bought: BTreeMap<usize, Vec<(OrderId, u64)>> = BTreeMap::new();
    for ((index, rungs), quantities) in bidders.iter().zip(&outcome.quantities) {
        for (rung, &quantity) in rungs.iter().zip(quantities) {
            bought
                .entry(*index)
                .or_default()
                .push((rung.order_id, quantity));
            if quantity == 0 {
                continue;
            }
            if selling.lists.is_want_order(rung.order_id) {
                priced.wants.push((*index, rung.order_id, quantity));
            } else {
                priced.sold.insert(*index, quantity);
            }
        }
    }
    for &index in members {
        let intent = &intents[index];
        let rungs = bought.get(&index).map_or(&[][..], Vec::as_slice);
        selling.lists.settle(
            intent.principal_id,
            intent.good_id,
            intent.unit_id,
            intent.retailer_site_id,
            rungs,
            outcome.price,
        )?;
    }
    Ok(priced)
}

fn household_cash(
    state: &MaterialCircuitState,
    principal: FinalDemandPrincipalId,
) -> Result<Currency> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Err(MaterialCircuitError::MonetaryInvariant);
    };
    Ok(economy.book.cash(AccountId::Household(principal))?)
}

/// Fund, hand over, pay and retire each purchase of one market: the needs in order identity, then
/// the wants. A want is used at its purchase, so it is never credited to the household's stock.
fn complete_purchases(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    sales: &[Sale],
    price: Currency,
    selling: &mut Selling<'_, '_>,
) -> Result<HandOver> {
    let mut handed_over = vec![];
    for sale in sales {
        let retail = state
            .final_demand_orders
            .len()
            .checked_add(1)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        crate::transition::check_order_principal_limits(
            state.orders.len(),
            retail,
            state.service_orders.len(),
        )?;
        let movement = economy_mut(state)?
            .book
            .reserve_purchase(PurchaseEscrow::new(
                OutboundOrderId::LocalFinalDemand(sale.order_id),
                AccountId::Household(sale.principal_id),
                AccountId::Site(sale.retailer_site_id),
                sale.quantity,
                price,
            )?)?;
        selling.transfers.push(movement);
        state.final_demand_orders.push(FinalDemandOrder {
            order_id: sale.order_id,
            retailer_site_id: sale.retailer_site_id,
            demand_principal_id: sale.principal_id,
            good_id: sale.good_id,
            unit_id: sale.unit_id,
            ordered: sale.quantity,
            fulfilled: 0,
        });
        if sale.want {
            selling.costs.use_at_purchase(sale.order_id);
        }
        handed_over.push((sale.order_id, sale.quantity));
    }
    state.final_demand_orders.sort_by_key(|row| row.order_id);
    let handed = crate::transition::outbound::hand_over_household_goods(
        catalog,
        state,
        &mut selling.inventory,
        &handed_over,
        selling.costs,
    )?;
    for sale in sales {
        let id = OutboundOrderId::LocalFinalDemand(sale.order_id);
        let economy = economy_mut(state)?;
        if !sale.want {
            let rows = economy
                .recurring
                .as_mut()
                .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
            let at = selling
                .stock_at
                .get(&(sale.principal_id, sale.good_id, sale.unit_id))
                .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
            let stock = &mut rows.household_stocks[*at];
            stock.quantity = stock
                .quantity
                .checked_add(sale.quantity)
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
        selling
            .transfers
            .push(economy.book.settle_purchase(id, sale.quantity)?.transfer);
        economy.book.retire_purchase(id)?;
    }
    let done: BTreeSet<_> = handed_over.iter().map(|&(id, _)| id).collect();
    state
        .final_demand_orders
        .retain(|row| !done.contains(&row.order_id));
    Ok(handed)
}

fn fund_order(
    book: &mut MonetaryBook,
    demand: &HouseholdDemandReceipt,
) -> Result<(FinalDemandOrder, MoneyTransferReceipt)> {
    let movement = book.reserve_purchase(PurchaseEscrow::new(
        OutboundOrderId::LocalFinalDemand(demand.order_id),
        AccountId::Household(demand.principal_id),
        AccountId::Site(demand.retailer_site_id),
        demand.admitted_quantity,
        demand.unit_price,
    )?)?;
    Ok((
        FinalDemandOrder {
            order_id: demand.order_id,
            retailer_site_id: demand.retailer_site_id,
            demand_principal_id: demand.principal_id,
            good_id: demand.good_id,
            unit_id: demand.unit_id,
            ordered: demand.admitted_quantity,
            fulfilled: 0,
        },
        movement,
    ))
}

fn validate_demand_receipts(
    catalog: &MaterialCatalog,
    rows: &RecurringEconomy,
    period: u64,
    demands: &[HouseholdDemandReceipt],
) -> Result<()> {
    if demands.len() != rows.household_stocks.len() {
        return Err(MaterialCircuitError::FinalDemandInvariant);
    }
    let policies: BTreeMap<_, _> = rows
        .household_purchases
        .iter()
        .map(|r| ((r.principal_id, r.good_id, r.unit_id), r))
        .collect();
    let required = requirements(catalog, rows)?;
    let stocks: BTreeMap<_, _> = rows
        .household_stocks
        .iter()
        .map(|r| ((r.principal_id, r.good_id, r.unit_id), r.quantity))
        .collect();
    let offers: BTreeMap<_, _> = rows
        .offers
        .iter()
        .map(|r| ((r.site_id, r.good_id, r.unit_id), r.unit_price))
        .collect();
    let mut seen = BTreeSet::new();
    for demand in demands {
        let key = (demand.principal_id, demand.good_id, demand.unit_id);
        let policy = policies
            .get(&key)
            .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
        let required_quantity = *required
            .get(&key)
            .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
        let opening_stock = *stocks
            .get(&key)
            .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
        let desired_quantity = desired(
            required_quantity,
            policy.target_closing_stock,
            opening_stock,
        )?;
        let requested_quantity = if policy.enabled {
            desired_quantity.min(policy.maximum_purchase)
        } else {
            0
        };
        let unit_price = offers
            .get(&(policy.retailer_site_id, policy.good_id, policy.unit_id))
            .ok_or(MaterialCircuitError::PurchaseInvariant)?;
        if (
            demand.required_quantity,
            demand.opening_stock,
            demand.desired_quantity,
            demand.requested_quantity,
            demand.unit_price,
        ) != (
            required_quantity,
            opening_stock,
            desired_quantity,
            requested_quantity,
            *unit_price,
        ) {
            return Err(MaterialCircuitError::FinalDemandInvariant);
        }
        if !seen.insert(key)
            || demand.period != period
            || demand.order_id != catalog_order_id(catalog, period, key, policy.retailer_site_id)
            || demand.retailer_site_id != policy.retailer_site_id
            || demand.unit_price.micro_units() <= 0
            || demand.admitted_quantity > demand.requested_quantity
            || demand.requested_quantity > demand.desired_quantity
            || demand.fulfilled_quantity != 0
            || demand.expired_quantity != 0
        {
            return Err(MaterialCircuitError::FinalDemandInvariant);
        }
    }
    Ok(())
}

fn validate_handoff(
    order: &FinalDemandOrder,
    receipt: &LocalRetailFulfillmentReceipt,
) -> Result<()> {
    if receipt.quantity == 0
        || receipt.retailer_site_id != order.retailer_site_id
        || receipt.demand_principal_id != order.demand_principal_id
        || receipt.good_id != order.good_id
        || receipt.unit_id != order.unit_id
        || order.fulfilled > order.ordered
    {
        return Err(MaterialCircuitError::FinalDemandInvariant);
    }
    Ok(())
}

/// Credit and settle new handoffs once, then expire only generated principals.
/// A prior finite household order remains open for its undelivered remainder.
pub(crate) fn complete_household_orders(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    demands: &mut [HouseholdDemandReceipt],
    handoffs: &[LocalRetailFulfillmentReceipt],
    transfers: &mut Vec<MoneyTransferReceipt>,
) -> Result<()> {
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Ok(());
    };
    let Some(rows) = &mut economy.recurring else {
        return Ok(());
    };
    household_phase(rows, state.period)?;
    validate_demand_receipts(catalog, rows, state.period, demands)?;
    if handoffs.len() > MAX_MATERIAL_CIRCUIT_ROWS {
        return Err(MaterialCircuitError::RowLimit);
    }
    let household_ids: BTreeSet<_> = rows.households.iter().map(|r| r.principal_id).collect();
    let physical: BTreeMap<_, _> = state
        .final_demand_orders
        .iter()
        .map(|r| (r.order_id, r))
        .collect();
    let mut stock: BTreeMap<_, _> = rows
        .household_stocks
        .iter()
        .map(|r| ((r.principal_id, r.good_id, r.unit_id), r.quantity))
        .collect();
    let mut book = economy.book.clone();
    let mut movements = vec![];
    let mut seen = BTreeSet::new();
    let mut ordered: Vec<_> = handoffs.iter().collect();
    ordered.sort_by_key(|receipt| receipt.order_id);
    for receipt in ordered {
        if !seen.insert(receipt.order_id) {
            return Err(MaterialCircuitError::DuplicateRow);
        }
        let order = physical
            .get(&receipt.order_id)
            .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
        validate_handoff(order, receipt)?;
        if !household_ids.contains(&receipt.demand_principal_id) {
            continue;
        }
        let id = OutboundOrderId::LocalFinalDemand(receipt.order_id);
        let purchase = book.purchase(id)?;
        if purchase.buyer != AccountId::Household(receipt.demand_principal_id)
            || purchase.seller != AccountId::Site(receipt.retailer_site_id)
            || purchase.quantity != order.ordered
            || purchase.refunded != 0
            || purchase.delivered.checked_add(receipt.quantity) != Some(order.fulfilled)
        {
            return Err(MaterialCircuitError::PurchaseInvariant);
        }
        let quantity = stock
            .get_mut(&(
                receipt.demand_principal_id,
                receipt.good_id,
                receipt.unit_id,
            ))
            .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
        *quantity = quantity
            .checked_add(receipt.quantity)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        movements.push(book.settle_purchase(id, order.fulfilled)?.transfer);
    }
    let mut resolved = demands.to_vec();
    let mut retired = BTreeSet::new();
    for demand in &mut resolved {
        if let Some(id) =
            resolve_generated_order(&mut book, &physical, demand, &seen, &mut movements)?
        {
            retired.insert(id);
        }
    }
    let mut next_stocks = rows.household_stocks.clone();
    for row in &mut next_stocks {
        row.quantity = *stock
            .get(&(row.principal_id, row.good_id, row.unit_id))
            .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
    }
    rows.household_stocks = next_stocks;
    economy.book = book;
    state
        .final_demand_orders
        .retain(|row| !retired.contains(&row.order_id));
    demands.clone_from_slice(&resolved);
    transfers.extend(movements);
    Ok(())
}

fn resolve_generated_order(
    book: &mut MonetaryBook,
    physical: &BTreeMap<OrderId, &FinalDemandOrder>,
    demand: &mut HouseholdDemandReceipt,
    seen: &BTreeSet<OrderId>,
    movements: &mut Vec<MoneyTransferReceipt>,
) -> Result<Option<OrderId>> {
    let id = OutboundOrderId::LocalFinalDemand(demand.order_id);
    if demand.admitted_quantity == 0 {
        if physical.contains_key(&demand.order_id) || book.purchase(id).is_ok() {
            return Err(MaterialCircuitError::PurchaseInvariant);
        }
        return Ok(None);
    }
    let order = physical
        .get(&demand.order_id)
        .ok_or(MaterialCircuitError::PurchaseInvariant)?;
    let purchase = book.purchase(id)?;
    if order.ordered != demand.admitted_quantity
        || order.demand_principal_id != demand.principal_id
        || order.retailer_site_id != demand.retailer_site_id
        || order.good_id != demand.good_id
        || order.unit_id != demand.unit_id
        || purchase.quantity != demand.admitted_quantity
        || purchase.unit_price != demand.unit_price
        || purchase.buyer != AccountId::Household(demand.principal_id)
        || purchase.seller != AccountId::Site(demand.retailer_site_id)
        || purchase.delivered != order.fulfilled
        || purchase.refunded != 0
        || (order.fulfilled > 0 && !seen.contains(&demand.order_id))
    {
        return Err(MaterialCircuitError::PurchaseInvariant);
    }
    demand.fulfilled_quantity = order.fulfilled;
    demand.expired_quantity = demand
        .admitted_quantity
        .checked_sub(order.fulfilled)
        .ok_or(MaterialCircuitError::PurchaseInvariant)?;
    if demand.expired_quantity > 0 {
        movements.push(book.refund_purchase(id, demand.expired_quantity)?.transfer);
    }
    book.retire_purchase(id)?;
    Ok(Some(demand.order_id))
}

/// Consume this period's need from actual stock; unmet units are evidence, not debt.
pub(crate) fn consume_household_needs(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
) -> Result<Vec<HouseholdConsumptionReceipt>> {
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Ok(vec![]);
    };
    let Some(rows) = &mut economy.recurring else {
        return Ok(vec![]);
    };
    household_phase(rows, state.period)?;
    let existing: BTreeSet<_> = state
        .final_demand_orders
        .iter()
        .map(|r| r.order_id)
        .collect();
    for policy in &rows.household_purchases {
        let key = (policy.principal_id, policy.good_id, policy.unit_id);
        let id = catalog_order_id(catalog, state.period, key, policy.retailer_site_id);
        if existing.contains(&id)
            || economy
                .book
                .purchase(OutboundOrderId::LocalFinalDemand(id))
                .is_ok()
        {
            return Err(MaterialCircuitError::PurchaseInvariant);
        }
    }
    refuse_open_want_orders(
        catalog,
        &economy.book,
        &state.final_demand_orders,
        state.period,
    )?;
    let receipts = preview_household_needs(catalog, rows, state.period)?;
    let closing: BTreeMap<_, _> = receipts
        .iter()
        .map(|r| ((r.principal_id, r.good_id, r.unit_id), r.closing_quantity))
        .collect();
    let mut next_stocks = rows.household_stocks.clone();
    for row in &mut next_stocks {
        row.quantity = *closing
            .get(&(row.principal_id, row.good_id, row.unit_id))
            .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
    }
    rows.household_stocks = next_stocks;
    rows.last_household_consumption_period = state.period;
    Ok(receipts)
}

/// A want is bought and retired inside the household moment: no order or reserve of the period may
/// still carry a want's order identity.
fn refuse_open_want_orders(
    catalog: &MaterialCatalog,
    book: &MonetaryBook,
    orders: &[FinalDemandOrder],
    period: u64,
) -> Result<()> {
    let Some(policy) = &catalog.market_clearing else {
        return Ok(());
    };
    let mut ids = BTreeSet::<OrderId>::new();
    for want in &policy.household_wants {
        let key = (want.principal_id, want.good_id, want.unit_id);
        let shares = policy.shares_of(key.0, key.1, key.2);
        if shares.is_empty() {
            ids.insert(crate::tiers::recurring_household_want_order_id(
                period, key, want.tier,
            ));
        }
        for share in shares {
            ids.insert(crate::tiers::recurring_household_seller_want_order_id(
                period,
                key,
                share.seller_site_id,
                want.tier,
            ));
        }
    }
    if orders.iter().any(|r| ids.contains(&r.order_id))
        || ids
            .iter()
            .any(|&id| book.purchase(OutboundOrderId::LocalFinalDemand(id)).is_ok())
    {
        return Err(MaterialCircuitError::PurchaseInvariant);
    }
    Ok(())
}

pub(crate) fn preview_household_needs(
    catalog: &MaterialCatalog,
    rows: &RecurringEconomy,
    period: u64,
) -> Result<Vec<HouseholdConsumptionReceipt>> {
    let needed = requirements(catalog, rows)?;
    let stocks: BTreeMap<_, _> = rows
        .household_stocks
        .iter()
        .map(|r| ((r.principal_id, r.good_id, r.unit_id), r.quantity))
        .collect();
    let mut receipts = vec![];
    for (key, required_quantity) in needed {
        if !stocks.contains_key(&key) {
            continue;
        }
        let available_quantity = *stocks
            .get(&key)
            .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
        let consumed_quantity = available_quantity.min(required_quantity);
        receipts.push(HouseholdConsumptionReceipt {
            period,
            principal_id: key.0,
            good_id: key.1,
            unit_id: key.2,
            required_quantity,
            available_quantity,
            consumed_quantity,
            unmet_quantity: required_quantity - consumed_quantity,
            closing_quantity: available_quantity - consumed_quantity,
        });
    }
    Ok(receipts)
}

#[cfg(test)]
mod open_want_order_tests {
    use super::*;
    use crate::{
        CapacitySupply, CommodityDefinition, CommodityKind, HouseholdNeed, HouseholdNeedBasis,
        HouseholdWant, MarketClearingPolicy, MaterialCatalogDefinition, WantTier,
    };

    fn principal() -> FinalDemandPrincipalId {
        FinalDemandPrincipalId::from_bytes([9; 32])
    }
    fn good(n: u8) -> GoodId {
        GoodId::from_bytes([n; 32])
    }
    fn unit(n: u8) -> UnitId {
        UnitId::from_bytes([n; 32])
    }

    fn want(n: u8, tier: WantTier) -> HouseholdWant {
        HouseholdWant {
            principal_id: principal(),
            tier,
            good_id: good(n),
            unit_id: unit(n),
            basis: HouseholdNeedBasis::Persons,
            units_per_basis: 1,
            scale_bps: crate::WANT_SCALE_ONE_BPS,
        }
    }

    /// Two wants, a comfort of good 2 and a luxury of good 3, over a need of good 1.
    fn catalog() -> MaterialCatalog {
        let commodity = |n: u8| CommodityDefinition {
            good_id: good(n),
            unit_id: unit(n),
            kind: CommodityKind::Storable { grams_per_unit: 1 },
        };
        MaterialCatalog::try_new(MaterialCatalogDefinition {
            company_portfolios: None,
            company_payouts: vec![],
            capacity_policy: CapacitySupply::FiniteSchedule,
            site_logistics_nodes: vec![],
            process_outputs: vec![],
            input_coefficients: vec![],
            trades: vec![],
            labor_coefficients: vec![],
            commodities: vec![commodity(1), commodity(2), commodity(3)],
            supplier_routes: vec![],
            route_stages: vec![],
            merchants: vec![],
            handling_coefficients: vec![],
            maintenance_binding: None,
            aid_mandates: vec![],
            household_time_policy: vec![],
            service_inputs: vec![],
            household_needs: vec![HouseholdNeed {
                principal_id: principal(),
                good_id: good(1),
                unit_id: unit(1),
                basis: HouseholdNeedBasis::Persons,
                units_per_basis: 1,
            }],
            market_clearing: Some(MarketClearingPolicy {
                plans_from_spare_money: false,
                service_inputs_from_the_market: false,
                equipment_from_free_cash: false,
                equipment_from_any_maker: false,
                inputs_follow_labour: false,
                equipment_paid_at_delivery: false,
                equipment_without_opening_ceiling: false,
                equipment_from_realized_surplus: false,
                public_budgets_follow_receipts: false,
                equipment_advance_at_order: false,
                households_budget_each_need: false,
                equipment_fund_before_payout: false,
                restock_moves_to_other_makers: false,
                restock_soonest_maker_first: false,
                public_budgets_spend_idle_cash: false,
                restart_reads_every_supplier: false,
                restart_counts_orders_and_idle_machines: false,
                restart_prices_unoffered_input_free: false,
                owners_put_in_wages: false,
                equipment_on_order_at_opening: false,
                merchants_plan_room: false,
                merchants_plan_held_back: false,
                equipment_ordered_ahead: false,
                mechanize_on_reinvest: false,
                mechanization: Vec::new(),
                mechanization_industries: Vec::new(),
                services_follow_hours_worked: false,
                hiring_reads_refused_services: false,
                services_serve_workplaces_first: false,
                bills_between_businesses: false,
                limits_share_the_margin: false,
                restock_by_shares: false,
                employers_move_pay: false,
                makers_close_the_gap_in_parts: false,
                owners_restart_in_part: false,
                public_grants_cover_shortfalls: false,
                payouts_without_period_cap: false,
                equipment_fund_counts_savings: false,
                households_budget_each_want: false,
                households_limit_each_unit: false,
                hands_go_where_they_pay: false,
                equipment_soonest_maker_first: false,
                growth_out_of_surplus: None,
                public_debt: None,
                share_market: None,
                household_shares: Vec::new(),
                seller_reaches: Vec::new(),
                adjustments: Vec::new(),
                paying_order: vec![(good(1), unit(1)), (good(2), unit(2)), (good(3), unit(3))],
                household_wants: vec![want(2, WantTier::Comfort), want(3, WantTier::Luxury)],
            }),
        })
        .expect("the fixture catalog is valid")
    }

    fn order(id: OrderId) -> FinalDemandOrder {
        FinalDemandOrder {
            order_id: id,
            retailer_site_id: SiteId::from_bytes([5; 32]),
            demand_principal_id: principal(),
            good_id: good(2),
            unit_id: unit(2),
            ordered: 1,
            fulfilled: 0,
        }
    }

    fn id_of(n: u8, tier: WantTier, period: u64) -> OrderId {
        crate::tiers::recurring_household_want_order_id(
            period,
            (principal(), good(n), unit(n)),
            tier,
        )
    }

    #[test]
    fn the_second_wants_open_order_is_refused_among_three_orders() {
        let catalog = catalog();
        let book = MonetaryBook::open(vec![]).expect("an empty book opens");
        let others = [OrderId::from_bytes([1; 32]), OrderId::from_bytes([2; 32])];
        let open = id_of(3, WantTier::Luxury, 4);
        let orders = [order(others[0]), order(open), order(others[1])];
        assert_eq!(
            refuse_open_want_orders(&catalog, &book, &orders, 4),
            Err(MaterialCircuitError::PurchaseInvariant)
        );
        // The same orders of another period carry no want's identity of this one.
        assert_eq!(refuse_open_want_orders(&catalog, &book, &orders, 5), Ok(()));
    }
    fn hex(id: OrderId) -> String {
        use std::fmt::Write as _;
        id.as_bytes().iter().fold(String::new(), |mut out, b| {
            write!(out, "{b:02x}").expect("a string takes a write");
            out
        })
    }

    fn key(n: u8) -> (FinalDemandPrincipalId, GoodId, UnitId) {
        (
            FinalDemandPrincipalId::from_bytes([1; 32]),
            GoodId::from_bytes([2; 32]),
            UnitId::from_bytes([n; 32]),
        )
    }

    #[test]
    fn one_row_a_product_keeps_the_version_one_order_ids() {
        let key = key(3);
        let seller = SiteId::from_bytes([8; 32]);
        let v1 = "b4bc69038e10a9b13feb2845831eadabc7de8fbf7bfa55962cc4037c88a04f9a";
        assert_eq!(hex(recurring_household_order_id(3, key)), v1);
        assert_eq!(hex(household_order_id(3, key, seller, false)), v1);
        let comfort = "81b7af42df96dcbba8bbe13ac01c902655d1bcda0771e8f06dd7742e3333aabd";
        let luxury = "d1f42e0a62eefd50e64a721c6a308d580486746f00206ab00e476d3d15d69e5c";
        for (tier, literal) in [(WantTier::Comfort, comfort), (WantTier::Luxury, luxury)] {
            let id = crate::tiers::household_want_order_id(3, key, seller, tier, false);
            assert_eq!(hex(id), literal);
            assert_eq!(
                id,
                crate::tiers::recurring_household_want_order_id(3, key, tier)
            );
        }
    }

    #[test]
    fn two_sellers_give_two_version_two_order_ids() {
        let key = key(3);
        let (a, b) = (SiteId::from_bytes([8; 32]), SiteId::from_bytes([9; 32]));
        let v1 = recurring_household_order_id(3, key);
        let (ia, ib) = (
            recurring_household_seller_order_id(3, key, a),
            recurring_household_seller_order_id(3, key, b),
        );
        assert_ne!(ia, ib);
        assert!(ia != v1 && ib != v1);
        assert_eq!(household_order_id(3, key, a, true), ia);
        for tier in [WantTier::Comfort, WantTier::Luxury] {
            let v1 = crate::tiers::recurring_household_want_order_id(3, key, tier);
            let wa = crate::tiers::recurring_household_seller_want_order_id(3, key, a, tier);
            let wb = crate::tiers::recurring_household_seller_want_order_id(3, key, b, tier);
            assert!(wa != wb && wa != v1 && wb != v1 && wa != ia && wb != ib);
            assert_eq!(
                crate::tiers::household_want_order_id(3, key, a, tier, true),
                wa
            );
        }
        let comfort =
            crate::tiers::recurring_household_seller_want_order_id(3, key, a, WantTier::Comfort);
        let luxury =
            crate::tiers::recurring_household_seller_want_order_id(3, key, a, WantTier::Luxury);
        assert_ne!(comfort, luxury);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn market(place: usize, seller: u8, good: u8) -> (MarketKey, Vec<usize>) {
        (
            (
                place,
                SiteId::from_bytes([seller; 32]),
                GoodId::from_bytes([good; 32]),
                UnitId::from_bytes([1; 32]),
            ),
            vec![],
        )
    }

    #[test]
    fn a_product_s_markets_are_one_run_and_a_product_out_of_the_order_is_none() {
        let walk = vec![
            market(0, 1, 1),
            market(0, 2, 1),
            market(0, 3, 1),
            market(1, 1, 2),
            market(usize::MAX, 1, 3),
            market(usize::MAX, 2, 3),
        ];
        assert_eq!(run_end(&walk, 0), 3);
        assert_eq!(run_end(&walk, 1), 3);
        assert_eq!(run_end(&walk, 3), 4);
        // A product left out of the order of paying is walked one market a run, in seller order, as it was.
        assert_eq!(run_end(&walk, 4), 5);
        assert_eq!(run_end(&walk, 5), 6);
    }
}
