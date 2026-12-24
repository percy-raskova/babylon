//! Finite procurement and subsequent plans derived from the same market close.

use crate::financial::credit::{Lending, Owing};
use crate::financial::BillsDrawn;
use crate::BillReceipt;
use std::collections::{BTreeMap, BTreeSet};

use babylon_kernel::currency::Currency;

use super::moved::{self, Moving};
use super::AttendancePlan;
use crate::clearing::{LimitIndex, MarketBid, MarketMoment, MarketTable, Offer};
use crate::transition::{MaterialContext, SupplierKey};
use crate::valuation::CostClose;
use crate::LocalRetailFulfillmentReceipt;
use crate::MaintenanceReceipt;
use crate::MaterialCatalog;
use crate::RestockSizingReceipt;
use crate::ServiceMarketReceipt;
use crate::{
    AccountId, CircuitAccounting, GoodId, HouseholdDemandReceipt, LocalTransferReceipt,
    MaterialCircuitError, MaterialCircuitState, MonetaryCircuit, MoneyTransferReceipt,
    OrderAccessMode, OrderId, OrderRow, OutboundOrderId, ProcessId, PurchaseEscrow,
    RecurringEconomy, ReplenishmentPolicy, RoutedDispatchReceipt, SiteId, UnitId,
};
use babylon_kernel::content_digest;

pub(crate) type StockKey = (SiteId, GoodId, UnitId);
pub(super) type StockLedger = BTreeMap<StockKey, u64>;

fn active(state: &MaterialCircuitState) -> bool {
    matches!(&state.accounting, CircuitAccounting::Monetary(economy) if economy.recurring.is_some())
}

/// Inspection of an inventory-position decision before any supplier allocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcurementReceipt {
    pub period: u64,
    pub order_id: OrderId,
    pub buyer_site_id: SiteId,
    pub supplier_site_id: SiteId,
    pub good_id: GoodId,
    pub unit_id: UnitId,
    pub on_hand: u64,
    pub outstanding_inbound: u64,
    pub target_stock: u64,
    pub desired_quantity: u64,
    pub admitted_quantity: u64,
    pub unit_price: Currency,
}

/// A demand cap is a plan, not a promise that inputs, labor or money will exist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionPlanReceipt {
    pub period: u64,
    pub next_period: u64,
    pub process_id: ProcessId,
    pub site_id: SiteId,
    pub dispatched_quantity: u64,
    pub unshipped_quantity: u64,
    pub closing_output_stock: u64,
    pub output_buffer: u64,
    pub planned_batches: u64,
}

pub(super) fn add(
    rows: &mut BTreeMap<StockKey, u64>,
    key: StockKey,
    quantity: u64,
) -> Result<(), MaterialCircuitError> {
    let value = rows.entry(key).or_default();
    *value = value
        .checked_add(quantity)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(())
}

fn stock_position(
    state: &MaterialCircuitState,
    deferred_local: &[LocalTransferReceipt],
) -> Result<(StockLedger, StockLedger), MaterialCircuitError> {
    let mut on_hand: BTreeMap<_, _> = state
        .inventory
        .iter()
        .map(|row| ((row.site_id, row.good_id, row.unit_id), row.quantity))
        .collect();
    for row in deferred_local {
        add(
            &mut on_hand,
            (row.buyer_site_id, row.good_id, row.unit_id),
            row.quantity,
        )?;
    }
    let mut pending = BTreeMap::new();
    for row in &state.orders {
        let outstanding = row
            .ordered
            .checked_sub(row.delivered)
            .and_then(|value| value.checked_sub(row.lost))
            .ok_or(MaterialCircuitError::PurchaseInvariant)?;
        // Undelivered order quantity already contains its freight. Adding the
        // freight table here would count each in-transit good twice.
        add(
            &mut pending,
            (row.buyer_site_id, row.good_id, row.unit_id),
            outstanding,
        )?;
    }
    Ok((on_hand, pending))
}

/// Stable supplier-order identity independent of subsequent fulfillment or quote changes.
#[must_use]
pub fn recurring_procurement_order_id(
    period: u64,
    buyer: SiteId,
    supplier: SiteId,
    good: GoodId,
    unit: UnitId,
) -> OrderId {
    let mut bytes = b"babylon.recurring-procurement.v1\0".to_vec();
    bytes.extend_from_slice(&period.to_be_bytes());
    bytes.extend_from_slice(&buyer.as_bytes());
    bytes.extend_from_slice(&supplier.as_bytes());
    bytes.extend_from_slice(&good.as_bytes());
    bytes.extend_from_slice(&unit.as_bytes());
    OrderId::from_bytes(content_digest::sha256_of(&bytes))
}

/// The stock a buyer holds, what is on its way, and what its policy asks it to buy now.
struct Position {
    stock: u64,
    inbound: u64,
    desired: u64,
}

fn position(
    policy: &ReplenishmentPolicy,
    on_hand: &StockLedger,
    pending: &StockLedger,
) -> Result<Position, MaterialCircuitError> {
    let key = (policy.buyer_site_id, policy.good_id, policy.unit_id);
    let stock = on_hand.get(&key).copied().unwrap_or(0);
    let inbound = pending.get(&key).copied().unwrap_or(0);
    let held = stock
        .checked_add(inbound)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let desired = policy
        .target_stock
        .saturating_sub(held)
        .min(policy.maximum_purchase);
    Ok(Position {
        stock,
        inbound,
        desired,
    })
}

fn economy_of(
    state: &MaterialCircuitState,
) -> Result<(&MonetaryCircuit, &RecurringEconomy), MaterialCircuitError> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Err(MaterialCircuitError::MonetaryInvariant);
    };
    let recurring = economy
        .recurring
        .as_deref()
        .ok_or(MaterialCircuitError::MonetaryInvariant)?;
    Ok((economy, recurring))
}

fn posted_price(
    state: &MaterialCircuitState,
    policy: &ReplenishmentPolicy,
) -> Result<Currency, MaterialCircuitError> {
    let seller = (policy.supplier_site_id, policy.good_id, policy.unit_id);
    price_of(state, seller)?.ok_or(MaterialCircuitError::PurchaseInvariant)
}

/// The price a maker posts for its product; `None` where it posts none.
pub(super) fn price_of(
    state: &MaterialCircuitState,
    seller: StockKey,
) -> Result<Option<Currency>, MaterialCircuitError> {
    let (_, recurring) = economy_of(state)?;
    Ok(recurring
        .offers
        .binary_search_by_key(&seller, |row| (row.site_id, row.good_id, row.unit_id))
        .ok()
        .map(|index| recurring.offers[index].unit_price))
}

/// The buyer's cash above the policy's floor and what it owes on bills (ADR398).
pub(super) fn spendable(
    state: &MaterialCircuitState,
    owing: &Owing,
    policy: &ReplenishmentPolicy,
) -> Result<i128, MaterialCircuitError> {
    let (economy, _) = economy_of(state)?;
    let cash = economy
        .book
        .cash(AccountId::Site(policy.buyer_site_id))?
        .micro_units();
    Ok(owing
        .after_bills(policy.buyer_site_id, cash)
        .saturating_sub(policy.cash_floor.micro_units())
        .max(0))
}

/// What one restocking pass has accepted so far.
pub(super) struct Accepted<'a> {
    ids: BTreeSet<OrderId>,
    pub(super) receipts: Vec<(usize, ProcurementReceipt)>,
    pub(super) pending: StockLedger,
    pub(super) transfers: &'a mut Vec<MoneyTransferReceipt>,
    /// The buyers whose order is shared over their makers (`restock_by_shares`); empty when off.
    pub(super) shares: BTreeMap<StockKey, Shared>,
    /// What the pass that moves unmet restocking reads of this one (`restock_moves_to_other_makers`).
    pub(super) moving: Option<Moving>,
    /// By the row's index in the policies: what it asked of its maker in the pass that moves unmet restocking.
    pub(super) moved_asks: BTreeMap<usize, u64>,
    /// Bills between businesses (PER-393): what each maker keeps before it sells on terms, `None` when off.
    pub(super) credit: Option<Lending>,
    /// What each business still owes on bills as the pass begins; the open has paid what cash paid.
    pub(super) owing: Owing,
    /// The credit drawn for each order of the pass.
    pub(super) drawn: BillsDrawn,
    /// What happened to bills in the pass.
    pub(super) bills: Vec<BillReceipt>,
}

/// One buyer's order of one good, dealt over its rows at the start of the pass.
pub(super) struct Shared {
    /// Each row's part, by the row's index in the policies.
    pub(super) parts: BTreeMap<usize, u64>,
    /// What the earlier rows of the buyer were not sold of their parts in this pass.
    carry: u64,
}

/// Deal `gap` over rows with these caps by largest remainder: floors first, then one unit each
/// to the largest remainders, ties to the earlier row. The sum is `gap` limited to the sum of
/// the caps; no part passes its cap.
fn deal(gap: u64, caps: &[u64]) -> Result<Vec<u64>, MaterialCircuitError> {
    let total = caps.iter().try_fold(0_u128, |sum, &cap| {
        sum.checked_add(u128::from(cap))
            .ok_or(MaterialCircuitError::Arithmetic)
    })?;
    let dealt = u128::from(gap).min(total);
    let mut parts = Vec::with_capacity(caps.len());
    let mut remainders = Vec::with_capacity(caps.len());
    let mut floors = 0_u128;
    for (index, &cap) in caps.iter().enumerate() {
        let product = dealt
            .checked_mul(u128::from(cap))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let floor = product.checked_div(total).unwrap_or(0);
        let remainder = product.checked_rem(total).unwrap_or(0);
        floors += floor;
        parts.push(floor);
        remainders.push((std::cmp::Reverse(remainder), index));
    }
    remainders.sort_unstable();
    let left = usize::try_from(dealt - floors).map_err(|_| MaterialCircuitError::Arithmetic)?;
    for &(_, index) in remainders.iter().take(left) {
        parts[index] += 1;
    }
    parts
        .iter()
        .zip(caps)
        .map(|(&part, &cap)| {
            u64::try_from(part.min(u128::from(cap))).map_err(|_| MaterialCircuitError::Arithmetic)
        })
        .collect()
}

/// The shared order of every buyer with `fewest` rows of a good or more, from the state at the start
/// of the pass: the gap is the largest target of its rows less its stock and what is inbound.
fn share_orders(
    fewest: usize,
    policies: &[ReplenishmentPolicy],
    on_hand: &StockLedger,
    pending: &StockLedger,
) -> Result<BTreeMap<StockKey, Shared>, MaterialCircuitError> {
    let mut groups: BTreeMap<StockKey, Vec<usize>> = BTreeMap::new();
    for (index, policy) in policies.iter().enumerate() {
        groups
            .entry((policy.buyer_site_id, policy.good_id, policy.unit_id))
            .or_default()
            .push(index);
    }
    let mut shared = BTreeMap::new();
    for (key, mut rows) in groups {
        if rows.len() < fewest {
            continue;
        }
        rows.sort_by_key(|&index| (policies[index].supplier_site_id, index));
        let target = rows
            .iter()
            .map(|&index| policies[index].target_stock)
            .max()
            .unwrap_or(0);
        let held = on_hand
            .get(&key)
            .copied()
            .unwrap_or(0)
            .checked_add(pending.get(&key).copied().unwrap_or(0))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let caps: Vec<u64> = rows
            .iter()
            .map(|&index| policies[index].maximum_purchase)
            .collect();
        let parts = deal(target.saturating_sub(held), &caps)?;
        shared.insert(
            key,
            Shared {
                parts: rows.into_iter().zip(parts).collect(),
                carry: 0,
            },
        );
    }
    Ok(shared)
}

/// Fund and record one accepted order of a policy.
pub(super) fn accept(
    state: &mut MaterialCircuitState,
    accepted: &mut Accepted<'_>,
    policy: &ReplenishmentPolicy,
    id: OrderId,
    sale: (u64, Currency),
) -> Result<(), MaterialCircuitError> {
    let (quantity, price) = sale;
    crate::transition::check_order_principal_limits(
        state
            .orders
            .len()
            .checked_add(1)
            .ok_or(MaterialCircuitError::Arithmetic)?,
        state.final_demand_orders.len(),
        state.service_orders.len(),
    )?;
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Err(MaterialCircuitError::MonetaryInvariant);
    };
    accepted
        .transfers
        .push(economy.book.reserve_purchase(PurchaseEscrow::new(
            OutboundOrderId::Delivery(id),
            AccountId::Site(policy.buyer_site_id),
            AccountId::Site(policy.supplier_site_id),
            quantity,
            price,
        )?)?);
    state.orders.push(OrderRow {
        order_id: id,
        access_mode: OrderAccessMode::CommoditySale,
        buyer_site_id: policy.buyer_site_id,
        supplier_site_id: policy.supplier_site_id,
        good_id: policy.good_id,
        unit_id: policy.unit_id,
        ordered: quantity,
        shipped: 0,
        lost: 0,
        delivered: 0,
        realized: 0,
    });
    accepted.ids.insert(id);
    add(
        &mut accepted.pending,
        (policy.buyer_site_id, policy.good_id, policy.unit_id),
        quantity,
    )
}

/// Bills between businesses (PER-393): what the maker of a row may extend its buyer on terms now; nothing when
/// the policy does not ask for bills.
fn credit_room(
    state: &MaterialCircuitState,
    accepted: &Accepted<'_>,
    policy: &ReplenishmentPolicy,
) -> Result<i128, MaterialCircuitError> {
    match &accepted.credit {
        Some(lending) => crate::financial::credit::room(
            state,
            lending,
            &accepted.owing,
            policy.supplier_site_id,
            policy.buyer_site_id,
        ),
        None => Ok(0),
    }
}

/// Fund and record one accepted order of a policy whose buyer's own purse was `own`: what the order costs beyond
/// it is drawn on terms of its maker first.
fn accept_on_terms(
    state: &mut MaterialCircuitState,
    accepted: &mut Accepted<'_>,
    policy: &ReplenishmentPolicy,
    id: OrderId,
    sale: (u64, Currency),
    own: i128,
) -> Result<(), MaterialCircuitError> {
    let cost = i128::from(sale.0)
        .checked_mul(sale.1.micro_units())
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let drawn = cost.saturating_sub(own.max(0));
    if drawn > 0 {
        crate::financial::credit::draw(
            state,
            policy.supplier_site_id,
            policy.buyer_site_id,
            drawn,
            accepted.transfers,
            &mut accepted.bills,
        )?;
        accepted
            .drawn
            .insert(id, (policy.supplier_site_id, policy.buyer_site_id, drawn));
    }
    accept(state, accepted, policy, id, sale)
}

fn procurement_receipt(
    period: u64,
    policy: &ReplenishmentPolicy,
    held: &Position,
    sale: (u64, Currency),
) -> ProcurementReceipt {
    ProcurementReceipt {
        period,
        order_id: recurring_procurement_order_id(
            period,
            policy.buyer_site_id,
            policy.supplier_site_id,
            policy.good_id,
            policy.unit_id,
        ),
        buyer_site_id: policy.buyer_site_id,
        supplier_site_id: policy.supplier_site_id,
        good_id: policy.good_id,
        unit_id: policy.unit_id,
        on_hand: held.stock,
        outstanding_inbound: held.inbound,
        target_stock: policy.target_stock,
        desired_quantity: held.desired,
        admitted_quantity: sale.0,
        unit_price: sale.1,
    }
}

/// The receipt of a row that has asked for nothing yet, at the price its maker posts.
pub(super) fn receipt_of_nothing(
    period: u64,
    policy: &ReplenishmentPolicy,
    (on_hand, pending): (&StockLedger, &StockLedger),
    quote: Currency,
) -> Result<ProcurementReceipt, MaterialCircuitError> {
    let mut held = position(policy, on_hand, pending)?;
    held.desired = 0;
    Ok(procurement_receipt(period, policy, &held, (0, quote)))
}

/// Order one policy by today's rule: what its cash affords at the posted price.
fn restock_at_posted_price(
    state: &mut MaterialCircuitState,
    on_hand: &StockLedger,
    accepted: &mut Accepted<'_>,
    index: usize,
    policy: &ReplenishmentPolicy,
) -> Result<(), MaterialCircuitError> {
    let held = position(policy, on_hand, &accepted.pending)?;
    let price = posted_price(state, policy)?;
    let own = spendable(state, &accepted.owing, policy)?;
    let purse = own
        .checked_add(credit_room(state, accepted, policy)?)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let affordable = purse / price.micro_units();
    let quantity = u64::try_from(affordable.min(i128::from(held.desired)))
        .map_err(|_| MaterialCircuitError::Arithmetic)?;
    let receipt = procurement_receipt(state.period, policy, &held, (quantity, price));
    let id = receipt.order_id;
    accepted.receipts.push((index, receipt));
    if quantity == 0 {
        return Ok(());
    }
    accept_on_terms(state, accepted, policy, id, (quantity, price), own)
}

/// What a restocking pass reads besides the state it changes.
pub(super) struct Market<'a> {
    catalog: &'a MaterialCatalog,
    costs: &'a CostClose,
    index: &'a LimitIndex,
    pub(super) offer: Offer<'a>,
    pub(super) table: &'a mut MarketTable,
}

impl<'a> Market<'a> {
    pub(super) const fn catalog(&self) -> &'a MaterialCatalog {
        self.catalog
    }

    /// Hold the market of a seller that no restocking row names, before it sells over a way beside the rows: nobody
    /// bids in it, so it stands at the posted price.
    pub(super) fn hold_without_bids(
        &mut self,
        period: u64,
        seller: StockKey,
        quote: Currency,
    ) -> Result<(), MaterialCircuitError> {
        let moment = MarketMoment::Restocking;
        if self.table.has_row(moment, seller.0, seller.1, seller.2) {
            return Ok(());
        }
        let supply = self.offer.supply(seller.0, seller.1, seller.2, 1)?;
        let outcome = crate::clearing::clear_market(supply, quote, &[])?;
        self.table.record(
            period,
            moment,
            seller,
            quote,
            supply,
            0,
            &outcome,
            Vec::new(),
        )
    }
}

/// Bills between businesses (PER-393): the maker of one market deals what it may extend on terms over its bidders
/// in proportion to what their own purses fall short of their wants at the quote, and each bid's purse grows by
/// its share. A bidder with nothing of its own and no share leaves the market.
fn on_terms(
    state: &MaterialCircuitState,
    accepted: &Accepted<'_>,
    members: &[(usize, &ReplenishmentPolicy)],
    held: &[Position],
    quote: Currency,
    bidders: &mut Vec<usize>,
    bids: &mut Vec<MarketBid>,
) -> Result<(), MaterialCircuitError> {
    let mut shortfalls = Vec::with_capacity(bids.len());
    let mut rooms = Vec::with_capacity(bids.len());
    for (bid, &slot) in bids.iter().zip(bidders.iter()) {
        let want = i128::from(held[slot].desired)
            .checked_mul(quote.micro_units())
            .ok_or(MaterialCircuitError::Arithmetic)?;
        rooms.push(credit_room(state, accepted, members[slot].1)?);
        shortfalls.push(if rooms.last() == Some(&0) {
            0
        } else {
            want.saturating_sub(bid.purse.micro_units()).max(0)
        });
    }
    // One maker sells in a market; a buyer that owes it an overdue bill has no room and no share.
    let room = rooms.iter().copied().max().unwrap_or(0);
    let shares = crate::financial::credit::deal(room, &shortfalls)?;
    for (bid, share) in bids.iter_mut().zip(shares) {
        bid.purse = Currency::from_micro_units(
            bid.purse
                .micro_units()
                .checked_add(share)
                .ok_or(MaterialCircuitError::Arithmetic)?,
        );
    }
    let mut kept = 0;
    for at in 0..bids.len() {
        if bids[at].purse.micro_units() > 0 {
            bids.swap(kept, at);
            bidders.swap(kept, at);
            kept += 1;
        }
    }
    bids.truncate(kept);
    bidders.truncate(kept);
    Ok(())
}

/// TRIAL: clear the needs of the bids first, then the rest over what is left. A bid that gets no more than its need
/// pays the price the needs cleared at; the second figure says which bids pay the posted price.
fn needs_then_shelves(
    supply: u64,
    quote: Currency,
    bids: &[MarketBid],
    needs: &[u64],
) -> Result<(crate::clearing::MarketOutcome, Vec<bool>), MaterialCircuitError> {
    let demand = crate::clearing::clear_market(supply, quote, bids)?.demand_at_quote;
    let first: Vec<MarketBid> = bids
        .iter()
        .zip(needs)
        .map(|(bid, &need)| MarketBid {
            wanted: bid.wanted.min(need),
            ..*bid
        })
        .collect();
    let of_needs: Vec<usize> = (0..first.len())
        .filter(|&at| first[at].wanted > 0)
        .collect();
    let asked: Vec<MarketBid> = of_needs.iter().map(|&at| first[at]).collect();
    let served = crate::clearing::clear_market(supply, quote, &asked)?;
    let mut got = vec![0_u64; bids.len()];
    for (&at, &units) in of_needs.iter().zip(&served.quantities) {
        got[at] = units;
    }
    let left = supply - got.iter().sum::<u64>();
    if served.price > quote || left == 0 {
        let outcome = crate::clearing::MarketOutcome {
            quantities: got,
            demand_at_quote: demand,
            ..served
        };
        return Ok((outcome, vec![false; bids.len()]));
    }
    let of_shelves: Vec<usize> = (0..bids.len())
        .filter(|&at| bids[at].wanted > got[at])
        .collect();
    let mut asked = Vec::with_capacity(of_shelves.len());
    let mut asking = Vec::with_capacity(of_shelves.len());
    for &at in &of_shelves {
        let spent = i128::from(got[at])
            .checked_mul(quote.micro_units())
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let purse = bids[at].purse.micro_units().saturating_sub(spent);
        if purse > 0 {
            asked.push(MarketBid {
                wanted: bids[at].wanted - got[at],
                purse: Currency::from_micro_units(purse),
                ..bids[at]
            });
            asking.push(at);
        }
    }
    let mut outcome = crate::clearing::clear_market(left, quote, &asked)?;
    let mut at_quote = vec![true; bids.len()];
    for (&at, &units) in asking.iter().zip(&outcome.quantities) {
        if units == 0 {
            continue;
        }
        // One order has one price: a buyer of both pays the shelves' price for all of it, as far as its purse goes.
        let most = u64::try_from(bids[at].purse.micro_units() / outcome.price.micro_units())
            .map_err(|_| MaterialCircuitError::Arithmetic)?;
        let whole = (got[at] + units).min(most);
        if whole > got[at] {
            got[at] = whole;
            at_quote[at] = false;
        }
    }
    // Where a purse did not reach the shelves' price for the whole order, units are left and the market is not short.
    let sold: u64 = got.iter().sum();
    outcome.demand_at_quote = if sold < supply {
        sold.min(demand)
    } else {
        demand
    };
    outcome.quantities = got;
    Ok((outcome, at_quote))
}

/// Clear one market of restocking: every business that buys this seller's product bids for it, the
/// price rises while the seller is short, and each buyer's order is made at that price.
fn restock_at_market_price(
    state: &mut MaterialCircuitState,
    on_hand: &StockLedger,
    accepted: &mut Accepted<'_>,
    market: &mut Market<'_>,
    members: &[(usize, &ReplenishmentPolicy)],
    serving: &First,
) -> Result<(), MaterialCircuitError> {
    let first = members
        .first()
        .ok_or(MaterialCircuitError::MarketClearingInvariant)?
        .1;
    let seller = (first.supplier_site_id, first.good_id, first.unit_id);
    let quote = posted_price(state, first)?;
    let supply = market.offer.supply(seller.0, seller.1, seller.2, 1)?;
    let mut bids = vec![];
    let mut bidders = vec![];
    let mut held = vec![];
    let mut available = vec![None; members.len()];
    let mut own = vec![0_i128; members.len()];
    for (slot, &(index, policy)) in members.iter().enumerate() {
        let mut position = position(policy, on_hand, &accepted.pending)?;
        let key = (policy.buyer_site_id, policy.good_id, policy.unit_id);
        if let Some(group) = accepted.shares.get(&key) {
            let part = group.parts.get(&index).copied().unwrap_or(0);
            let allowed = part
                .checked_add(group.carry)
                .ok_or(MaterialCircuitError::Arithmetic)?;
            available[slot] = Some(allowed);
            position.desired = position.desired.min(allowed).min(policy.maximum_purchase);
        }
        let purse = spendable(state, &accepted.owing, policy)?;
        own[slot] = purse;
        if position.desired > 0 && (purse > 0 || accepted.credit.is_some()) {
            bids.push(MarketBid {
                wanted: position.desired,
                purse: Currency::from_micro_units(purse),
                limit: Some(crate::clearing::limit_price(
                    market.catalog,
                    market.index,
                    state,
                    market.costs,
                    (policy.buyer_site_id, policy.good_id, policy.unit_id),
                    quote,
                )?),
            });
            bidders.push(slot);
        }
        held.push(position);
    }
    if accepted.credit.is_some() {
        on_terms(
            state,
            accepted,
            members,
            &held,
            quote,
            &mut bidders,
            &mut bids,
        )?;
    }
    let mut held_back = 0;
    let (outcome, posted) = if let First::Serve {
        needs,
        held_back: kept,
    } = serving
    {
        held_back = kept.get(&seller).copied().unwrap_or(0).min(supply);
        let parts: Vec<u64> = bidders
            .iter()
            .map(|&slot| needs.get(&members[slot].0).copied().unwrap_or(0))
            .collect();
        needs_then_shelves(supply - held_back, quote, &bids, &parts)?
    } else {
        let outcome = crate::clearing::clear_market(supply, quote, &bids)?;
        let posted = vec![false; bids.len()];
        (outcome, posted)
    };
    market.table.record(
        state.period,
        MarketMoment::Restocking,
        seller,
        quote,
        supply - held_back,
        bids.len(),
        &outcome,
        crate::clearing::one_rung(&bids),
    )?;
    market
        .table
        .hold_back(MarketMoment::Restocking, seller, held_back);
    let mut sold = vec![0_u64; members.len()];
    let mut at_quote = vec![false; members.len()];
    for ((&slot, &quantity), &posted) in bidders.iter().zip(&outcome.quantities).zip(&posted) {
        sold[slot] = quantity;
        at_quote[slot] = posted;
    }
    let total = sold
        .iter()
        .try_fold(0_u64, |sum, &quantity| sum.checked_add(quantity))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    market.offer.take(seller.0, seller.1, seller.2, total)?;
    if let Some(moving) = accepted.moving.as_mut() {
        // A maker that holds units back for others' buyers sells them at its posted price.
        let price = if held_back > 0 { quote } else { outcome.price };
        moving.note_market(seller, quote, price);
    }
    for (slot, &(index, policy)) in members.iter().enumerate() {
        let price = if sold[slot] > 0 && !at_quote[slot] {
            outcome.price
        } else {
            quote
        };
        let receipt = procurement_receipt(state.period, policy, &held[slot], (sold[slot], price));
        let id = receipt.order_id;
        if let Some(moving) = accepted.moving.as_mut() {
            moving.note_row(index, accepted.receipts.len(), sold[slot]);
        }
        accepted.receipts.push((index, receipt));
        if sold[slot] > 0 {
            accept_on_terms(state, accepted, policy, id, (sold[slot], price), own[slot])?;
        }
        if let Some(allowed) = available[slot] {
            let key = (policy.buyer_site_id, policy.good_id, policy.unit_id);
            if let Some(group) = accepted.shares.get_mut(&key) {
                group.carry = allowed.saturating_sub(sold[slot]);
            }
        }
    }
    Ok(())
}

/// What a restocking pass gives: the orders it made, a receipt a row, and what it decided of a row beyond the
/// row's stored figures.
pub(crate) type Restocked = (
    BTreeSet<OrderId>,
    Vec<ProcurementReceipt>,
    Vec<RestockSizingReceipt>,
    OnTerms,
);

/// What a restocking pass did on terms (PER-393): the credit drawn for each order and the bills' receipts.
#[derive(Default)]
pub(crate) struct OnTerms {
    pub(crate) drawn: BillsDrawn,
    pub(crate) bills: Vec<BillReceipt>,
}

/// A market of restocking: its product's place in the order of paying, then its seller and product.
type MarketKey = (usize, SiteId, GoodId, UnitId);

/// The rows of each market of a product in the order of paying, and the rows of the products that are not in it, which
/// sell at the posted price.
fn markets_of(
    catalog: &MaterialCatalog,
    policies: &[ReplenishmentPolicy],
) -> (BTreeMap<MarketKey, Vec<usize>>, Vec<usize>) {
    let mut at_posted_price = vec![];
    let mut by_market: BTreeMap<_, Vec<usize>> = BTreeMap::new();
    for (index, policy) in policies.iter().enumerate() {
        let place = catalog
            .market_clearing
            .as_ref()
            .and_then(|rule| rule.place(policy.good_id, policy.unit_id));
        match place {
            Some(place) => by_market
                .entry((
                    place,
                    policy.supplier_site_id,
                    policy.good_id,
                    policy.unit_id,
                ))
                .or_default()
                .push(index),
            None => at_posted_price.push(index),
        }
    }
    (by_market, at_posted_price)
}

/// Put the receipts in the order of the stored rows, of which there are `own`. The rows stand by buyer, maker, good and
/// unit, and a maker asked over a way beside them takes its place there.
fn in_the_rows_order(receipts: &mut [(usize, ProcurementReceipt)], own: usize) {
    if receipts.iter().any(|&(index, _)| index >= own) {
        receipts.sort_by_key(|(_, row)| {
            (
                row.buyer_site_id,
                row.supplier_site_id,
                row.good_id,
                row.unit_id,
            )
        });
    } else {
        receipts.sort_by_key(|&(index, _)| index);
    }
}

/// Restock every business from its policies.
///
/// `shut` names the ways that a rule holds at nothing in the period: their part of a buyer's purchases goes to its
/// other makers first (`closed_ways`).
///
/// Without a market policy each policy orders what its cash affords at the posted price. With one,
/// the products in the order of paying clear market by market, sorted by place and seller, and
/// the others are ordered as before.
pub(crate) fn replenish(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    deferred_local: &[LocalTransferReceipt],
    transfers: &mut Vec<MoneyTransferReceipt>,
    (costs, markets, settled): (&CostClose, &mut MarketTable, &[BillReceipt]),
    shut: &BTreeSet<SupplierKey>,
) -> Result<Restocked, MaterialCircuitError> {
    // TRIAL: `TRIAL_NEXT_TURN=n` serves what a buyer needs for n periods, with what it holds and has on the way,
    // before any buyer's shelves past that.
    let periods: Option<u64> = std::env::var("TRIAL_NEXT_TURN")
        .ok()
        .and_then(|text| text.parse().ok());
    let Some(periods) = periods else {
        return replenish_in(
            catalog,
            state,
            deferred_local,
            transfers,
            (costs, markets, settled),
            shut,
            &First::Nobody,
        );
    };
    let mut copy = state.clone();
    let mut table = markets.clone();
    let mut found = First::Find {
        periods,
        needs: std::cell::RefCell::new(BTreeMap::new()),
        moved: std::cell::RefCell::new(BTreeMap::new()),
    };
    replenish_in(
        catalog,
        &mut copy,
        deferred_local,
        &mut Vec::new(),
        (costs, &mut table, settled),
        shut,
        &found,
    )?;
    if let First::Find { needs, moved, .. } = found {
        found = First::Serve {
            needs: needs.into_inner(),
            held_back: moved.into_inner(),
        };
    }
    replenish_in(
        catalog,
        state,
        deferred_local,
        transfers,
        (costs, markets, settled),
        shut,
        &found,
    )
}

/// TRIAL: who is served first.
pub(super) enum First {
    Nobody,
    /// Restock for the needs alone, and note each row's need and the units each maker sold to others' buyers.
    Find {
        periods: u64,
        needs: std::cell::RefCell<BTreeMap<usize, u64>>,
        moved: std::cell::RefCell<BTreeMap<StockKey, u64>>,
    },
    /// Serve each row's need first, and hold back at each maker what others' buyers need of it.
    Serve {
        needs: BTreeMap<usize, u64>,
        held_back: BTreeMap<StockKey, u64>,
    },
}

fn replenish_in(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    deferred_local: &[LocalTransferReceipt],
    transfers: &mut Vec<MoneyTransferReceipt>,
    (costs, markets, settled): (&CostClose, &mut MarketTable, &[BillReceipt]),
    shut: &BTreeSet<SupplierKey>,
    serving: &First,
) -> Result<Restocked, MaterialCircuitError> {
    if !active(state) {
        return Ok((BTreeSet::new(), Vec::new(), Vec::new(), OnTerms::default()));
    }
    let (on_hand, pending) = stock_position(state, deferred_local)?;
    let mut policies: Vec<ReplenishmentPolicy> = economy_of(state)?.1.replenishment.clone();
    // Inputs follow the labour employed (PER-379): the pass reads the rows sized to the labour the plan asks.
    let sized = super::sizing::asked_for(catalog);
    let stored = (sized || !shut.is_empty()).then(|| policies.clone());
    if sized {
        super::sizing::size(catalog, state, &mut policies)?;
    }
    super::closed_ways::turn(&mut policies, shut)?;
    if let First::Find { periods, .. } = serving {
        let mut a_period = BTreeMap::<StockKey, u64>::new();
        for row in &policies {
            *a_period
                .entry((row.buyer_site_id, row.good_id, row.unit_id))
                .or_default() += row.maximum_purchase;
        }
        for row in &mut policies {
            let need = a_period[&(row.buyer_site_id, row.good_id, row.unit_id)];
            row.target_stock = row.target_stock.min(need.saturating_mul(*periods));
        }
    }
    let shares = if catalog
        .market_clearing
        .as_ref()
        .is_some_and(|rule| rule.restock_by_shares)
    {
        // A buyer with one row shares its order with nobody, unless what its maker does not send may go on to the
        // makers of its ways (`moved`).
        let fewest = if moved::soonest_first(catalog) { 1 } else { 2 };
        share_orders(fewest, &policies, &on_hand, &pending)?
    } else {
        BTreeMap::new()
    };
    if let First::Find { needs, .. } = serving {
        for group in shares.values() {
            needs
                .borrow_mut()
                .extend(group.parts.iter().map(|(&index, &part)| (index, part)));
        }
    }
    let mut accepted = Accepted {
        ids: BTreeSet::new(),
        receipts: Vec::new(),
        pending,
        transfers,
        shares,
        moving: moved::asked_for(catalog).then(Moving::default),
        moved_asks: BTreeMap::new(),
        credit: crate::financial::credit::asked_for(catalog)
            .then(|| Lending::of(catalog, state, &policies, settled))
            .transpose()?,
        owing: Owing::of(&economy_of(state)?.0.financial.bills)?,
        drawn: BTreeMap::new(),
        bills: Vec::new(),
    };
    let (by_market, at_posted_price) = markets_of(catalog, &policies);
    if !by_market.is_empty() {
        let index = LimitIndex::of_state(catalog, state)?;
        let mut market = Market {
            catalog,
            costs,
            index: &index,
            offer: Offer::new(catalog, state)?,
            table: markets,
        };
        for indices in by_market.into_values() {
            let mut members: Vec<_> = indices.iter().map(|&i| (i, &policies[i])).collect();
            members.sort_by_key(|&(_, p)| {
                recurring_procurement_order_id(
                    state.period,
                    p.buyer_site_id,
                    p.supplier_site_id,
                    p.good_id,
                    p.unit_id,
                )
            });
            restock_at_market_price(
                state,
                &on_hand,
                &mut accepted,
                &mut market,
                &members,
                serving,
            )?;
        }
        moved::move_unmet(
            state,
            &mut policies,
            &mut accepted,
            &mut market,
            (&on_hand, shut),
            serving,
        )?;
    }
    for index in at_posted_price {
        restock_at_posted_price(state, &on_hand, &mut accepted, index, &policies[index])?;
    }
    state.orders.sort_by_key(|row| row.order_id);
    let mut receipts = accepted.receipts;
    in_the_rows_order(&mut receipts, economy_of(state)?.1.replenishment.len());
    let sizings = sizing_receipts(
        &receipts,
        &policies,
        stored.as_deref(),
        &accepted.moved_asks,
    );
    Ok((
        accepted.ids,
        receipts.into_iter().map(|(_, receipt)| receipt).collect(),
        sizings,
        OnTerms {
            drawn: accepted.drawn,
            bills: accepted.bills,
        },
    ))
}

/// The rows a restocking pass sized to the labour asked, or asked again of other makers, as receipts.
fn sizing_receipts(
    receipts: &[(usize, ProcurementReceipt)],
    policies: &[ReplenishmentPolicy],
    stored: Option<&[ReplenishmentPolicy]>,
    moved_asks: &BTreeMap<usize, u64>,
) -> Vec<RestockSizingReceipt> {
    receipts
        .iter()
        .filter_map(|(index, receipt)| {
            let read = &policies[*index];
            let kept = stored.and_then(|rows| rows.get(*index)).unwrap_or(read);
            let moved_ask = moved_asks.get(index).copied().unwrap_or(0);
            let sized = (read.target_stock, read.maximum_purchase)
                != (kept.target_stock, kept.maximum_purchase);
            (sized || moved_ask > 0).then_some(RestockSizingReceipt {
                period: receipt.period,
                order_id: receipt.order_id,
                target_stock: read.target_stock,
                maximum_purchase: read.maximum_purchase,
                moved_ask,
            })
        })
        .collect()
}

/// What the pass after a sale did not send is cancelled: its money returns to the buyer and the
/// order shrinks to what moved, so that a buyer counts only goods in transit as arriving. An order
/// of which nothing moved leaves no row.
///
/// Bills between businesses (PER-393): out of the money refunded, the buyer pays its maker back at once the credit
/// drawn for the order, as far as the refund goes.
pub(crate) fn cancel_unsent(
    state: &mut MaterialCircuitState,
    accepted: &BTreeSet<OrderId>,
    terms: &mut OnTerms,
    transfers: &mut Vec<MoneyTransferReceipt>,
) -> Result<(), MaterialCircuitError> {
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Ok(());
    };
    let mut refunded = Vec::new();
    for order in &mut state.orders {
        if !accepted.contains(&order.order_id) {
            continue;
        }
        let unsent = order
            .ordered
            .checked_sub(order.shipped)
            .ok_or(MaterialCircuitError::OrderInvariant)?;
        if unsent == 0 {
            continue;
        }
        let movement = economy
            .book
            .cancel_purchase_units(OutboundOrderId::Delivery(order.order_id), unsent)?;
        if let Some(&(maker, buyer, drawn)) = terms.drawn.get(&order.order_id) {
            refunded.push((
                maker,
                buyer,
                drawn.min(movement.transfer.credit.delta.micro_units()),
            ));
        }
        transfers.push(movement.transfer);
        order.ordered = order.shipped;
    }
    state.orders.retain(|order| order.ordered > 0);
    for (maker, buyer, amount) in refunded {
        crate::financial::credit::return_unsent(
            state,
            maker,
            buyer,
            amount,
            transfers,
            &mut terms.bills,
        )?;
    }
    Ok(())
}

/// What a period's close tells the seller about what was wanted: what households asked for, and
/// what buyers could pay for at the posted price and did not get at the market's.
#[derive(Clone, Copy)]
pub(crate) struct Wanted<'a> {
    pub(crate) demand: &'a [HouseholdDemandReceipt],
    pub(crate) markets: &'a MarketTable,
    /// The period's service markets: what each provider was asked and planned (rule A6).
    pub(crate) services: &'a [ServiceMarketReceipt],
    /// The period's restocking decisions (rule A6).
    pub(crate) procurement: &'a [ProcurementReceipt],
}

/// What each seller was asked for and has not sent: orders still open, households' expired demand,
/// and what buyers were priced out of.
fn unshipped_quantities(
    state: &MaterialCircuitState,
    wanted: Wanted<'_>,
    gains: &StockLedger,
) -> Result<StockLedger, MaterialCircuitError> {
    let Wanted {
        demand, markets, ..
    } = wanted;
    let mut unshipped = BTreeMap::new();
    for order in &state.orders {
        add(
            &mut unshipped,
            (order.supplier_site_id, order.good_id, order.unit_id),
            order.ordered - order.shipped,
        )?;
    }
    for row in demand {
        add(
            &mut unshipped,
            (row.retailer_site_id, row.good_id, row.unit_id),
            row.expired_quantity,
        )?;
    }
    for row in &state.final_demand_orders {
        add(
            &mut unshipped,
            (row.retailer_site_id, row.good_id, row.unit_id),
            row.ordered - row.fulfilled,
        )?;
    }
    // Under a market policy a buyer that could pay at the posted price and was priced out wanted
    // the goods as much as one that held an order, and the seller plans from it.
    for (key, quantity) in markets.priced_out_goods() {
        add(&mut unshipped, key, quantity)?;
    }
    // A seller whose price stepped down plans for what its buyers could pay for at the new price (A1).
    for (&key, &quantity) in gains {
        add(&mut unshipped, key, quantity)?;
    }
    Ok(unshipped)
}

/// The periods over which a maker brings its stock to its buffer (ADR379): Designed.
const GAP_PARTS: u64 = 4;

/// What a maker plans to make: what its buyers took and wait for, and one part in `GAP_PARTS` of what its stock
/// lacks of its buffer, rounded up, or less one part of what its stock holds beyond it, rounded down. A stock
/// above the buffer is let down as slowly as one below it is built up.
fn closed_in_parts(flow: u64, buffer: u64, stock: u64) -> u64 {
    if stock > buffer {
        flow.saturating_sub((stock - buffer) / GAP_PARTS)
    } else {
        flow.saturating_add((buffer - stock).div_ceil(GAP_PARTS))
    }
}

pub(crate) fn plan_production(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    dispatches: &[RoutedDispatchReceipt],
    sold: (&[LocalTransferReceipt], &[LocalRetailFulfillmentReceipt]),
    wanted: Wanted<'_>,
    gains: &StockLedger,
    next_period: u64,
) -> Result<Vec<ProductionPlanReceipt>, MaterialCircuitError> {
    if !active(state) {
        return Ok(Vec::new());
    }
    let (local, retail) = sold;
    let mut outbound = BTreeMap::new();
    let order_index: BTreeMap<_, _> = state.orders.iter().map(|row| (row.order_id, row)).collect();
    for row in dispatches {
        let order = order_index
            .get(&row.order_id)
            .ok_or(MaterialCircuitError::OrderInvariant)?;
        add(
            &mut outbound,
            (order.supplier_site_id, order.good_id, order.unit_id),
            row.quantity,
        )?;
    }
    for row in local {
        add(
            &mut outbound,
            (row.supplier_site_id, row.good_id, row.unit_id),
            row.quantity,
        )?;
    }
    for row in retail {
        add(
            &mut outbound,
            (row.retailer_site_id, row.good_id, row.unit_id),
            row.quantity,
        )?;
    }
    let unshipped = unshipped_quantities(state, wanted, gains)?;
    let inventory: BTreeMap<_, _> = state
        .inventory
        .iter()
        .map(|row| ((row.site_id, row.good_id, row.unit_id), row.quantity))
        .collect();
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Ok(Vec::new());
    };
    let Some(recurring) = &mut economy.recurring else {
        return Ok(Vec::new());
    };
    let in_parts = catalog
        .market_clearing
        .as_ref()
        .is_some_and(|rule| rule.makers_close_the_gap_in_parts);
    let mut receipts = Vec::new();
    for policy in &mut recurring.production {
        let output = catalog
            .process_outputs
            .binary_search_by_key(&policy.process_id, |row| row.process_id)
            .ok()
            .map(|index| &catalog.process_outputs[index])
            .ok_or(MaterialCircuitError::ProcessInvariant)?;
        let key = (policy.site_id, output.good_id, output.unit_id);
        if catalog.commodities.iter().any(|r| {
            (r.good_id, r.unit_id) == (output.good_id, output.unit_id)
                && matches!(r.kind, crate::CommodityKind::PeriodService { .. })
        }) {
            continue;
        }
        let sent = outbound.get(&key).copied().unwrap_or(0);
        let waiting = unshipped.get(&key).copied().unwrap_or(0);
        let stock = inventory.get(&key).copied().unwrap_or(0);
        let target = sent
            .checked_add(waiting)
            .and_then(|value| value.checked_add(policy.output_buffer))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let wanted = if in_parts {
            closed_in_parts(sent.saturating_add(waiting), policy.output_buffer, stock)
        } else {
            target.saturating_sub(stock)
        };
        // Checked ceil division: a partial batch is not a production operation.
        policy.planned_batches =
            wanted / output.quantity_per_batch + u64::from(wanted % output.quantity_per_batch != 0);
        receipts.push(ProductionPlanReceipt {
            period: state.period,
            next_period,
            process_id: policy.process_id,
            site_id: policy.site_id,
            dispatched_quantity: sent,
            unshipped_quantity: waiting,
            closing_output_stock: stock,
            output_buffer: policy.output_buffer,
            planned_batches: policy.planned_batches,
        });
    }
    Ok(receipts)
}

fn handling_quantities(
    state: &MaterialCircuitState,
    wanted: Wanted<'_>,
    dispatches: &[RoutedDispatchReceipt],
    sold: (&[LocalTransferReceipt], &[LocalRetailFulfillmentReceipt]),
    gains: &StockLedger,
) -> Result<StockLedger, MaterialCircuitError> {
    let (local, retail) = sold;
    let Wanted {
        demand, markets, ..
    } = wanted;
    let mut merchandise = BTreeMap::new();
    for row in demand {
        add(
            &mut merchandise,
            (row.retailer_site_id, row.good_id, row.unit_id),
            row.admitted_quantity,
        )?;
    }
    let orders: BTreeMap<_, _> = state.orders.iter().map(|row| (row.order_id, row)).collect();
    for row in dispatches {
        let order = orders
            .get(&row.order_id)
            .ok_or(MaterialCircuitError::OrderInvariant)?;
        add(
            &mut merchandise,
            (order.supplier_site_id, order.good_id, order.unit_id),
            row.quantity,
        )?;
    }
    for row in local {
        add(
            &mut merchandise,
            (row.supplier_site_id, row.good_id, row.unit_id),
            row.quantity,
        )?;
    }
    for order in &state.orders {
        add(
            &mut merchandise,
            (order.supplier_site_id, order.good_id, order.unit_id),
            order.ordered - order.shipped,
        )?;
    }
    let generated: BTreeSet<_> = demand.iter().map(|row| row.order_id).collect();
    for row in retail
        .iter()
        .filter(|row| !generated.contains(&row.order_id))
    {
        add(
            &mut merchandise,
            (row.retailer_site_id, row.good_id, row.unit_id),
            row.quantity,
        )?;
    }
    for order in &state.final_demand_orders {
        add(
            &mut merchandise,
            (order.retailer_site_id, order.good_id, order.unit_id),
            order.ordered - order.fulfilled,
        )?;
    }
    for (key, quantity) in markets.priced_out_goods() {
        add(&mut merchandise, key, quantity)?;
    }
    for (&key, &quantity) in gains {
        add(&mut merchandise, key, quantity)?;
    }
    Ok(merchandise)
}

pub(crate) fn plan_attendance(
    context: MaterialContext<'_>,
    wanted: Wanted<'_>,
    dispatches: &[RoutedDispatchReceipt],
    sold: (&[LocalTransferReceipt], &[LocalRetailFulfillmentReceipt]),
    maintenance: Option<&MaintenanceReceipt>,
    gains: &StockLedger,
    next_period: u64,
) -> Result<(), MaterialCircuitError> {
    let MaterialContext { catalog, state } = context;
    if !active(state) {
        return Ok(());
    }
    let (mut hours, mut left) = planned_hours(
        catalog,
        state,
        wanted,
        dispatches,
        sold,
        maintenance,
        gains,
        next_period,
    )?;
    if catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.plans_from_spare_money)
    {
        let extension = super::spare_money::extend(catalog, state, &hours, wanted, next_period)?;
        if extension.raised_batches {
            (hours, left) = planned_hours(
                catalog,
                state,
                wanted,
                dispatches,
                sold,
                maintenance,
                gains,
                next_period,
            )?;
        }
        for ((site, unit), extra) in extension.handling {
            let extra = left
                .get(&(site, unit))
                .map_or(extra, |&room| extra.min(room));
            add_hours(&mut hours, site, unit, extra)?;
        }
    }
    install_attendance_plans(state, &hours, next_period)
}

/// Today's hours: production through `derive_shared_labor_requests`, equipment work, merchant
/// handling and maintenance; and the hours each merchant's room still takes beside its own.
#[allow(
    clippy::too_many_arguments,
    reason = "the closed period's moves and the step down's gains are read beside the plans"
)]
fn planned_hours(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    wanted: Wanted<'_>,
    dispatches: &[RoutedDispatchReceipt],
    sold: (&[LocalTransferReceipt], &[LocalRetailFulfillmentReceipt]),
    maintenance: Option<&MaintenanceReceipt>,
    gains: &StockLedger,
    next_period: u64,
) -> Result<(LaborHours, LaborHours), MaterialCircuitError> {
    let production = crate::production::derive_shared_labor_requests(catalog, state, next_period)?;
    let mut hours = LaborHours::new();
    for request in production {
        add_hours(&mut hours, request.site_id, request.unit_id, request.hours)?;
    }
    for (_, site, unit, requested) in crate::equipment::work_requests(catalog, state)? {
        add_hours(&mut hours, site, unit, requested)?;
    }
    let merchants = merchant_hours(catalog, state, wanted, dispatches, sold, gains, next_period)?;
    for ((site, unit), requested) in merchants.asked {
        add_hours(&mut hours, site, unit, requested)?;
    }
    if let Some(receipt) = maintenance {
        let requested = receipt
            .requested_jobs
            .checked_mul(receipt.binding.labor_units_per_job)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        add_hours(
            &mut hours,
            receipt.binding.provider_site_id,
            receipt.binding.labor_unit_id,
            requested,
        )?;
    }
    Ok((hours, merchants.left))
}

/// Hours by workplace and labour unit.
type LaborHours = BTreeMap<(SiteId, UnitId), u64>;

/// The hours merchants plan.
#[derive(Default)]
pub(crate) struct MerchantHours {
    /// What handling everything asked of each merchant takes, as far as its room handles it.
    pub(crate) asked: LaborHours,
    /// What its room still takes beside that; no row where the catalog does not bound a merchant by its room.
    left: LaborHours,
}

/// The hours that handling everything asked of each merchant takes, by site and labour unit. Where workplaces hold the
/// money of their crews back (ADR383), a merchant asked for more goods than its room handles in a period plans the
/// hours for the part that its room takes: hours beyond it would stand idle.
///
/// # Errors
/// A merchant without a handling coefficient for a product; `Arithmetic` for a sum that does not fit.
pub(crate) fn merchant_hours(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    wanted: Wanted<'_>,
    dispatches: &[RoutedDispatchReceipt],
    sold: (&[LocalTransferReceipt], &[LocalRetailFulfillmentReceipt]),
    gains: &StockLedger,
    next_period: u64,
) -> Result<MerchantHours, MaterialCircuitError> {
    let mut hours = LaborHours::new();
    let mut grams: BTreeMap<SiteId, u128> = BTreeMap::new();
    let merchants: BTreeMap<_, _> = catalog
        .merchants
        .iter()
        .map(|row| (row.site_id, row))
        .collect();
    let coefficients: BTreeMap<_, _> = catalog
        .handling_coefficients
        .iter()
        .map(|row| {
            (
                (row.site_id, row.good_id, row.unit_id),
                (row.hours_per_unit, row.units),
            )
        })
        .collect();
    let policy = catalog.market_clearing.as_ref();
    let room = policy.is_some_and(|policy| policy.merchants_plan_room);
    let held_back = policy.is_some_and(|policy| policy.merchants_plan_held_back);
    let merchandise = handling_quantities(state, wanted, dispatches, sold, gains)?;
    for (key, quantity) in merchandise {
        let Some(merchant) = merchants.get(&key.0) else {
            continue;
        };
        let coefficient = coefficients
            .get(&key)
            .ok_or(MaterialCircuitError::MerchantInvariant)?;
        let quantity = if room { with_room(quantity)? } else { quantity };
        let mass = u128::from(catalog.grams_per_unit(key.1, key.2)?)
            .checked_mul(u128::from(quantity))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let row = grams.entry(merchant.site_id).or_insert(0);
        *row = row
            .checked_add(mass)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let mut requested = crate::transition::merchant_admission::block_hours(
            coefficient.0,
            coefficient.1,
            quantity,
        )?;
        if held_back && coefficient.1 > 1 {
            requested = requested
                .checked_add(wanted.markets.household_orders(key).saturating_sub(1))
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
        add_hours(
            &mut hours,
            merchant.site_id,
            merchant.labor_unit_id,
            requested,
        )?;
    }
    let mut planned = MerchantHours {
        asked: hours,
        left: LaborHours::new(),
    };
    if super::crews::asked_for(catalog) {
        for (site, mass) in grams {
            let merchant = merchants[&site];
            let room = crate::capacity::shared_available(
                catalog,
                state,
                next_period,
                merchant.capacity_id,
            )?;
            planned.within_room((site, merchant.labor_unit_id), mass, room)?;
        }
    }
    Ok(planned)
}

impl MerchantHours {
    /// Cuts one merchant's hours to the part of the `grams` asked that its `room` takes, or notes what the room takes
    /// beside them, both in the proportion of its hours to the grams asked.
    fn within_room(
        &mut self,
        key: (SiteId, UnitId),
        grams: u128,
        room: u64,
    ) -> Result<(), MaterialCircuitError> {
        let asked = self.asked.get(&key).copied().unwrap_or(0);
        let Some(takes) = u128::from(asked)
            .checked_mul(u128::from(room))
            .ok_or(MaterialCircuitError::Arithmetic)?
            .checked_div(grams)
        else {
            return Ok(());
        };
        let takes = u64::try_from(takes).unwrap_or(u64::MAX);
        self.asked.insert(key, asked.min(takes));
        self.left.insert(key, takes.saturating_sub(asked));
        Ok(())
    }
}

/// Units raised by the merchants' planning room: `ceil(quantity x (1,000,000 + MERCHANTS_PLAN_ROOM_PPM) /
/// 1,000,000)`.
fn with_room(quantity: u64) -> Result<u64, MaterialCircuitError> {
    const MILLION: u128 = 1_000_000;
    let raised = u128::from(quantity)
        .checked_mul(MILLION + u128::from(crate::MERCHANTS_PLAN_ROOM_PPM))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    u64::try_from(raised.div_ceil(MILLION)).map_err(|_| MaterialCircuitError::Arithmetic)
}

fn install_attendance_plans(
    state: &mut MaterialCircuitState,
    hours: &BTreeMap<(SiteId, UnitId), u64>,
    next_period: u64,
) -> Result<(), MaterialCircuitError> {
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Err(MaterialCircuitError::MonetaryInvariant);
    };
    let recurring = economy
        .recurring
        .as_mut()
        .ok_or(MaterialCircuitError::MonetaryInvariant)?;
    let employment: BTreeSet<_> = economy
        .employment
        .iter()
        .map(|terms| (terms.site_id, terms.unit_id))
        .collect();
    let principals: BTreeSet<_> = employment
        .iter()
        .copied()
        .chain(
            state
                .labor
                .iter()
                .filter(|row| row.period == state.period)
                .map(|row| (row.site_id, row.unit_id)),
        )
        .collect();
    recurring.attendance = principals
        .into_iter()
        .map(|(site_id, unit_id)| AttendancePlan {
            site_id,
            unit_id,
            period: next_period,
            planned_hours: if employment.contains(&(site_id, unit_id)) {
                hours.get(&(site_id, unit_id)).copied().unwrap_or(0)
            } else {
                0
            },
        })
        .collect();
    Ok(())
}

fn add_hours(
    hours: &mut BTreeMap<(SiteId, UnitId), u64>,
    site: SiteId,
    unit: UnitId,
    quantity: u64,
) -> Result<(), MaterialCircuitError> {
    let current = hours.entry((site, unit)).or_default();
    *current = current
        .checked_add(quantity)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(())
}

pub(crate) fn retire_resolved_purchases(
    state: &mut MaterialCircuitState,
) -> Result<(), MaterialCircuitError> {
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Ok(());
    };
    if economy.recurring.is_none() {
        return Ok(());
    }
    let in_transit: BTreeSet<_> = state.freight.iter().map(|row| row.order_id).collect();
    let mut retained = Vec::new();
    for order in std::mem::take(&mut state.orders) {
        if order.delivered.checked_add(order.lost) == Some(order.ordered)
            && !in_transit.contains(&order.order_id)
        {
            economy
                .book
                .retire_purchase(OutboundOrderId::Delivery(order.order_id))?;
            crate::equipment::advance::retire(&mut economy.book, order.order_id)?;
        } else {
            retained.push(order);
        }
    }
    state.orders = retained;
    let mut retained = Vec::new();
    for order in std::mem::take(&mut state.final_demand_orders) {
        if order.fulfilled == order.ordered {
            economy
                .book
                .retire_purchase(OutboundOrderId::LocalFinalDemand(order.order_id))?;
        } else {
            retained.push(order);
        }
    }
    state.final_demand_orders = retained;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{closed_in_parts, MerchantHours};
    use crate::{SiteId, UnitId};

    #[test]
    fn a_maker_closes_its_gap_a_part_a_period() {
        // Sold 100 with a buffer of 40. Empty shelves ask for 10 more, not 40, and a part is rounded up.
        assert_eq!(closed_in_parts(100, 40, 0), 110);
        assert_eq!(closed_in_parts(100, 40, 39), 101);
        assert_eq!(closed_in_parts(100, 40, 40), 100);
        // Stock beyond the buffer is let down as slowly, a part rounded down.
        assert_eq!(closed_in_parts(100, 40, 80), 90);
        assert_eq!(closed_in_parts(100, 40, 43), 100);
        // Nothing sold and stock beyond the buffer plans nothing; nothing sold and too little refills the shelf.
        assert_eq!(closed_in_parts(0, 40, 80), 0);
        assert_eq!(closed_in_parts(0, 40, 0), 10);
        assert_eq!(closed_in_parts(u64::MAX, 40, 0), u64::MAX);
    }

    #[test]
    fn stock_reaches_its_buffer_without_passing_it() {
        let (flow, buffer) = (100, 40);
        let mut stock = 0;
        for _ in 0..40 {
            stock = stock + closed_in_parts(flow, buffer, stock) - flow;
            assert!(stock <= buffer);
        }
        assert_eq!(stock, buffer);
    }

    #[test]
    fn a_merchant_plans_no_hours_that_its_room_cannot_use() {
        let key = (SiteId::from_bytes([1; 32]), UnitId::from_bytes([2; 32]));
        let within = |asked: u64, grams: u128, room: u64| {
            let mut hours = MerchantHours::default();
            hours.asked.insert(key, asked);
            hours.within_room(key, grams, room).expect("the sums fit");
            (hours.asked[&key], hours.left.get(&key).copied())
        };
        // Twice what the room takes is asked: half the hours are of use.
        assert_eq!(within(100, 2_000, 1_000), (50, Some(0)));
        // Half of what the room takes is asked: as many hours again would be of use.
        assert_eq!(within(100, 500, 1_000), (100, Some(100)));
        // Nothing asked says nothing of the room.
        assert_eq!(within(0, 0, 1_000), (0, None));
    }
}

#[cfg(test)]
mod trial_tests {
    use super::{needs_then_shelves, Currency, MarketBid};

    fn bid(wanted: u64, purse: i128, limit: i128) -> MarketBid {
        MarketBid {
            wanted,
            purse: Currency::from_micro_units(purse),
            limit: Some(Currency::from_micro_units(limit)),
        }
    }

    #[test]
    fn a_need_comes_before_a_shelf_and_money_decides_within_each() {
        let quote = Currency::from_micro_units(10);
        // Enough for all: every ask is sold at the quote.
        let bids = [bid(10, 1_000, 50), bid(30, 1_000, 50)];
        let (all, posted) = needs_then_shelves(40, quote, &bids, &[10, 5]).expect("clears");
        assert_eq!((all.quantities, all.price), (vec![10, 30], quote));
        assert!(all.demand_at_quote <= 40 && !posted[1]);
        // Twenty units: both needs, then five for the shelf, whose price rises on its own bid alone.
        let (some, posted) = needs_then_shelves(20, quote, &bids, &[10, 5]).expect("clears");
        assert_eq!(some.quantities, vec![10, 10]);
        assert!(
            posted[0],
            "the buyer that took its need alone pays the posted price"
        );
        // Eight units: the needs alone compete, and all of it is sold.
        let (few, _) = needs_then_shelves(8, quote, &bids, &[10, 5]).expect("clears");
        assert_eq!(few.quantities.iter().sum::<u64>(), 8);
        assert_eq!(few.demand_at_quote, 40);
    }
}
