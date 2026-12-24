//! Restocking that moves to a buyer's other makers (PER-370, `restock_moves_to_other_makers`).
//!
//! With `restock_by_shares` a buyer's order of a good is dealt over its makers by their rows' caps, and each
//! market of restocking clears with those parts. A maker that is short sells a buyer less than its part, and
//! the part is lost to the buyer even where its other makers have units left. With this switch, after every
//! market has cleared:
//!
//! - what a buyer was not sold of its dealt order (the parts of its rows less what they were sold) is asked of
//!   its makers of the good that still have units on offer and whose market cleared at the posted price,
//!   split over them by their rows' caps (largest remainder), and no more than its cash above the rows' floor
//!   pays at the posted prices: the asks of all the buyer's goods in a round are paid from that one purse, and
//!   each is cut in the same proportion. No row asks past its own target, which may be under the largest target
//!   of the buyer's rows of the good;
//! - a maker asked for no more than it has left sells every ask; one asked for more divides what it has left
//!   among the buyers in proportion to what each asked, rounded down, and sells no more in this pass;
//! - what a buyer was still not sold is asked again of its makers that are left, until nothing moves.
//!
//! Where the policy also sets `restock_soonest_maker_first` (ADR392 B13), a buyer's makers are asked by the periods
//! their ways take: none for a maker in its own place, else the sum of its stages'. Only the makers of the fewest
//! periods are asked in a round, and those of the next periods once these have nothing left, or no room, for the
//! buyer. So what a near maker did not send is what a farther one is asked. The makers are then not only those of the
//! buyer's rows but every maker the catalog gives it a supply way to, as an order for a machine may go to any of
//! them (PER-379). A way beside the rows carries nothing until the pass asks its maker, takes an equal part with the
//! other such makers of its periods, and has a receipt only in a close that asked it.
//!
//! A row's receipt adds to what it asked the most it asked of the maker in the pass, after the cut to its cash.
//! A purchase is at the maker's posted price and is part of the buyer's one order with that maker: the units
//! are added to the order, its principal and its receipt (asked and admitted). Nothing is kept from one close to
//! the next, and no buyer or maker is served by the order of an identifier. Every number is whole.

use std::collections::{BTreeMap, BTreeSet};
use std::result::Result as StdResult;

use babylon_kernel::currency::Currency;

use super::firms::{self, Accepted, Market, ProcurementReceipt, StockKey, StockLedger};
use crate::clearing::MarketMoment;
use crate::financial::credit::Owing;
use crate::transition::SupplierKey;
use crate::{
    CircuitAccounting, MaterialCatalog, MaterialCircuitError, MaterialCircuitState, OrderId,
    OutboundOrderId, ReplenishmentPolicy, SiteId, SupplierTransport,
};

type Result<T> = StdResult<T, MaterialCircuitError>;

/// Whether the catalog's market policy asks for it.
pub(super) fn asked_for(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.restock_by_shares && policy.restock_moves_to_other_makers)
}

/// What the pass reads of the supply ways where the policy asks for the soonest maker first.
#[derive(Default)]
struct Ways {
    /// By row, the periods the way from its maker takes; empty, so that every maker counts as equally near, where
    /// the policy does not ask.
    periods: BTreeMap<usize, u32>,
    /// A row for each way of a buyer still short to a maker with units left that none of its own rows names, in the
    /// ways' order. It purchases nothing of its own, and holds the largest target and the highest cash floor of the
    /// buyer's rows of the good.
    beside: Vec<(ReplenishmentPolicy, u32)>,
}

/// The posted price and the units left of each maker that a buyer still short has a way to and whose market nobody's
/// row held: it stands at its posted price. None where the policy does not ask for the soonest maker first.
fn makers_nobody_restocks_from(
    state: &MaterialCircuitState,
    wanting: &BTreeMap<StockKey, Wanting>,
    moving: &Moving,
    market: &Market<'_>,
) -> Result<BTreeMap<StockKey, (Currency, u64)>> {
    let mut makers = BTreeMap::new();
    if !soonest_first(market.catalog()) {
        return Ok(makers);
    }
    let mut read = BTreeSet::new();
    for way in &market.catalog().supplier_routes {
        let seller = (way.supplier_site_id, way.good_id, way.unit_id);
        if moving.held.contains(&seller)
            || !wanting.contains_key(&(way.buyer_site_id, way.good_id, way.unit_id))
            || !read.insert(seller)
        {
            continue;
        }
        let units = market.offer.supply(seller.0, seller.1, seller.2, 1)?;
        if let Some(quote) = firms::price_of(state, seller)?.filter(|_| units > 0) {
            makers.insert(seller, (quote, units));
        }
    }
    Ok(makers)
}

/// Whether the catalog's market policy asks the soonest maker first.
pub(super) fn soonest_first(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.restock_soonest_maker_first)
}

impl Ways {
    fn read(
        catalog: &MaterialCatalog,
        policies: &[ReplenishmentPolicy],
        wanting: &BTreeMap<StockKey, Wanting>,
        left: &BTreeMap<StockKey, u64>,
        shut: &BTreeSet<SupplierKey>,
    ) -> Self {
        let mut ways = Self::default();
        if !soonest_first(catalog) {
            return ways;
        }
        for way in &catalog.supplier_routes {
            let (good, unit) = (way.good_id, way.unit_id);
            let Some(want) = wanting.get(&(way.buyer_site_id, good, unit)) else {
                continue;
            };
            let periods = if way.transport_kind == SupplierTransport::Local {
                0
            } else {
                catalog
                    .route_stages(way.route_id)
                    .iter()
                    .map(|stage| u32::from(stage.travel_periods))
                    .sum()
            };
            let seller = (way.supplier_site_id, good, unit);
            if let Some(&(index, _)) = want.rows.iter().find(|row| row.1 == seller) {
                ways.periods.insert(index, periods);
                continue;
            }
            let key = (way.buyer_site_id, way.supplier_site_id, good, unit);
            if want.unmet == 0 || !left.contains_key(&seller) || shut.contains(&key) {
                continue;
            }
            let own = want.rows.iter().map(|&(index, _)| &policies[index]);
            let target = own.clone().map(|row| row.target_stock).max();
            if let (Some(target_stock), Some(cash_floor)) =
                (target, own.map(|row| row.cash_floor).max())
            {
                let row = ReplenishmentPolicy {
                    buyer_site_id: way.buyer_site_id,
                    supplier_site_id: way.supplier_site_id,
                    good_id: good,
                    unit_id: unit,
                    target_stock,
                    maximum_purchase: 0,
                    cash_floor,
                };
                ways.beside.push((row, periods));
            }
        }
        ways
    }
}

/// What the first pass left for this one: each row's receipt and what it was sold, and the makers whose market
/// cleared at the posted price.
#[derive(Default)]
pub(super) struct Moving {
    /// By the row's index in the policies: the place of its receipt among the accepted, and the units sold.
    rows: BTreeMap<usize, (usize, u64)>,
    /// The posted price of each maker's product whose market sold at it.
    open: BTreeMap<StockKey, Currency>,
    /// The makers' products whose market was held.
    held: BTreeSet<StockKey>,
}

impl Moving {
    pub(super) fn note_market(&mut self, seller: StockKey, quote: Currency, price: Currency) {
        self.held.insert(seller);
        if price == quote {
            self.open.insert(seller, quote);
        }
    }

    pub(super) fn note_row(&mut self, index: usize, receipt: usize, sold: u64) {
        self.rows.insert(index, (receipt, sold));
    }
}

/// `gap` over rows with these weights by largest remainder: floors first, then one unit each to the largest
/// remainders, ties to the earlier row. Nothing where every weight is 0.
fn split(gap: u64, weights: &[u64]) -> Vec<u64> {
    let total: u128 = weights.iter().map(|&weight| u128::from(weight)).sum();
    if total == 0 {
        return vec![0; weights.len()];
    }
    let mut parts = Vec::with_capacity(weights.len());
    let mut remainders = Vec::with_capacity(weights.len());
    let mut floors = 0_u128;
    for (at, &weight) in weights.iter().enumerate() {
        let product = u128::from(gap) * u128::from(weight);
        let floor = product / total;
        floors += floor;
        parts.push(u64::try_from(floor).unwrap_or(u64::MAX));
        remainders.push((std::cmp::Reverse(product % total), at));
    }
    remainders.sort_unstable();
    let left = usize::try_from(u128::from(gap) - floors).unwrap_or(usize::MAX);
    for &(_, at) in remainders.iter().take(left) {
        parts[at] += 1;
    }
    parts
}

/// Cut every ask in the proportion `purse / cost` where the asks cost more than the purse, rounded down.
fn within_purse(asks: &mut [u64], quotes: &[i128], purse: i128) -> Result<()> {
    let mut cost = 0_i128;
    for (&ask, &quote) in asks.iter().zip(quotes) {
        cost = i128::from(ask)
            .checked_mul(quote)
            .and_then(|amount| cost.checked_add(amount))
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    if cost <= purse {
        return Ok(());
    }
    let (purse, cost) = (purse.max(0).unsigned_abs(), cost.unsigned_abs());
    for ask in asks {
        let cut = crate::production::proportional_floor(*ask, purse, cost)?;
        *ask = cut;
    }
    Ok(())
}

/// What each ask of one maker is sold: all of it where the asks fit what is left, else its part of what is left
/// in proportion to the asks, rounded down. The second figure says whether the maker was asked for more.
fn divided(left: u64, asks: &[u64]) -> Result<(Vec<u64>, bool)> {
    let total: u128 = asks.iter().map(|&ask| u128::from(ask)).sum();
    if total <= u128::from(left) {
        return Ok((asks.to_vec(), false));
    }
    let sold = asks
        .iter()
        .map(|&ask| crate::production::proportional_floor(left, u128::from(ask), total))
        .collect::<Result<Vec<_>>>()?;
    Ok((sold, true))
}

/// What a row's own target leaves it to ask past its stock, what is inbound and what it already asked. The rows
/// of a buyer's good may hold different targets, and the order dealt over them is sized to the largest.
const fn room_of(receipt: &ProcurementReceipt) -> u64 {
    receipt
        .target_stock
        .saturating_sub(receipt.on_hand)
        .saturating_sub(receipt.outstanding_inbound)
        .saturating_sub(receipt.desired_quantity)
}

/// One buyer's good in the pass: what it is still not sold, and its rows with their makers.
struct Wanting {
    unmet: u64,
    rows: Vec<(usize, StockKey)>,
}

/// What one buyer asks in a round over all its goods: each row with its good and maker, the units asked of it,
/// the maker's posted price, and the least its rows may spend.
struct Asking {
    rows: Vec<(StockKey, usize, StockKey)>,
    parts: Vec<u64>,
    quotes: Vec<i128>,
    purse: i128,
}

impl Asking {
    const fn new() -> Self {
        Self {
            rows: Vec::new(),
            parts: Vec::new(),
            quotes: Vec::new(),
            purse: i128::MAX,
        }
    }
}

/// The pass as it stands between rounds.
struct Pass {
    wanting: BTreeMap<StockKey, Wanting>,
    /// What each open maker has left.
    left: BTreeMap<StockKey, u64>,
    quotes: BTreeMap<StockKey, Currency>,
    /// What each buyer has spent in the pass, in micros.
    spent: BTreeMap<SiteId, i128>,
    /// By row: the units moved to it, and the most it was asked with what it had been sold in the pass.
    moved: BTreeMap<usize, (u64, u64)>,
    /// By row: what its own target leaves it to ask in the pass, past its stock, what is inbound and what it
    /// asked in the first pass.
    room: BTreeMap<usize, u64>,
    /// The rows whose own target cut an ask: they ask no more, and what they left is asked of the others.
    full: BTreeSet<usize>,
    /// By row: the periods its maker's way takes; empty where every maker is asked at once.
    periods: BTreeMap<usize, u32>,
    /// The rows from here on stand for ways beside the buyers' own rows.
    own: usize,
}

impl Pass {
    fn read(
        state: &MaterialCircuitState,
        policies: &mut Vec<ReplenishmentPolicy>,
        accepted: &Accepted<'_>,
        moving: &Moving,
        market: &Market<'_>,
        (on_hand, shut): (&StockLedger, &BTreeSet<SupplierKey>),
    ) -> Result<Self> {
        let mut left = BTreeMap::new();
        for &seller in moving.open.keys() {
            let units = market.offer.supply(seller.0, seller.1, seller.2, 1)?;
            if units > 0 {
                left.insert(seller, units);
            }
        }
        let mut wanting = BTreeMap::new();
        let mut room = BTreeMap::new();
        for (&key, group) in &accepted.shares {
            let (mut dealt, mut sold) = (0_u64, 0_u64);
            let mut rows = Vec::new();
            for (&index, &part) in &group.parts {
                let Some(&(receipt_at, row_sold)) = moving.rows.get(&index) else {
                    continue;
                };
                room.insert(index, room_of(&accepted.receipts[receipt_at].1));
                dealt = dealt.saturating_add(part);
                sold = sold.saturating_add(row_sold);
                let policy = &policies[index];
                rows.push((
                    index,
                    (policy.supplier_site_id, policy.good_id, policy.unit_id),
                ));
            }
            let unmet = dealt.saturating_sub(sold);
            if unmet > 0 {
                wanting.insert(key, Wanting { unmet, rows });
            }
        }
        let mut quotes = moving.open.clone();
        for (seller, (quote, units)) in
            makers_nobody_restocks_from(state, &wanting, moving, market)?
        {
            quotes.insert(seller, quote);
            left.insert(seller, units);
        }
        let own = policies.len();
        let ways = Ways::read(market.catalog(), policies, &wanting, &left, shut);
        let mut periods = ways.periods;
        for (row, taken) in ways.beside {
            let index = policies.len();
            let key = (row.buyer_site_id, row.good_id, row.unit_id);
            let held = |ledger: &StockLedger| ledger.get(&key).copied().unwrap_or(0);
            let position = held(on_hand).saturating_add(held(&accepted.pending));
            room.insert(index, row.target_stock.saturating_sub(position));
            periods.insert(index, taken);
            if let Some(want) = wanting.get_mut(&key) {
                want.rows
                    .push((index, (row.supplier_site_id, row.good_id, row.unit_id)));
            }
            policies.push(row);
        }
        Ok(Self {
            wanting,
            left,
            periods,
            own,
            quotes,
            spent: BTreeMap::new(),
            moved: BTreeMap::new(),
            room,
            full: BTreeSet::new(),
        })
    }

    /// What a row may still ask: its room less the units moved to it.
    fn room_left(&self, index: usize) -> u64 {
        let moved = self.moved.get(&index).map_or(0, |&(units, _)| units);
        let room = self.room.get(&index).copied().unwrap_or(0);
        room.saturating_sub(moved)
    }

    /// What a row counts for beside a buyer's others: what it purchases, and one for a way beside the rows.
    fn weight(&self, index: usize, policies: &[ReplenishmentPolicy]) -> u64 {
        if index < self.own {
            policies[index].maximum_purchase
        } else {
            1
        }
    }

    /// Keep of a buyer's makers those whose ways take the fewest periods. A row that purchases nothing, as one whose
    /// way is shut does, asks nothing, so it holds back no maker farther away.
    fn soonest(&self, open: &mut Vec<(usize, StockKey)>, policies: &[ReplenishmentPolicy]) {
        if self.periods.is_empty() {
            return;
        }
        open.retain(|&(index, _)| self.weight(index, policies) > 0);
        let periods = |index: &usize| self.periods.get(index).copied().unwrap_or(0);
        if let Some(least) = open.iter().map(|(index, _)| periods(index)).min() {
            open.retain(|(index, _)| periods(index) == least);
        }
    }

    /// Where the next period comes before shelves (`next_period_before_shelves`): leave each buyer wanting no more
    /// than its need still lacks, and give what was taken off, by its key.
    fn keep_the_needs(
        &mut self,
        accepted: &Accepted<'_>,
        moving: &Moving,
    ) -> Result<BTreeMap<StockKey, u64>> {
        let mut later = BTreeMap::new();
        for (&key, group) in &accepted.shares {
            let Some(wanting) = self.wanting.get_mut(&key) else {
                continue;
            };
            let (mut need, mut sold) = (0_u64, 0_u64);
            for index in group.parts.keys() {
                let Some(part) = accepted.first.need_of(*index) else {
                    return Ok(later);
                };
                let bought = moving.rows.get(index).map_or(0, |row| row.1);
                need = need
                    .checked_add(part)
                    .ok_or(MaterialCircuitError::Arithmetic)?;
                sold = sold
                    .checked_add(bought)
                    .ok_or(MaterialCircuitError::Arithmetic)?;
            }
            let first = wanting.unmet.min(need.saturating_sub(sold));
            later.insert(key, wanting.unmet - first);
            wanting.unmet = first;
        }
        Ok(later)
    }

    /// Rounds until nothing moves. A round that is not the last either ends a maker, fills a row or sells every ask,
    /// so the makers and the rows bound the rounds.
    fn rounds(
        &mut self,
        state: &MaterialCircuitState,
        owing: &Owing,
        policies: &[ReplenishmentPolicy],
    ) -> Result<()> {
        for _ in 0..=self.quotes.len().saturating_add(self.room.len()) {
            if !self.round(state, owing, policies)? {
                break;
            }
        }
        Ok(())
    }

    /// One round: every buyer asks, every maker sells. Gives whether anything moved, or, where the soonest makers are
    /// asked first, whether a maker or a row fell away, so that the next periods' are asked.
    fn round(
        &mut self,
        state: &MaterialCircuitState,
        owing: &Owing,
        policies: &[ReplenishmentPolicy],
    ) -> Result<bool> {
        let mut asks: BTreeMap<StockKey, Vec<(StockKey, usize, u64)>> = BTreeMap::new();
        // A buyer's asks of all its goods are paid from one purse, so they are cut together.
        let mut buyers: BTreeMap<SiteId, Asking> = BTreeMap::new();
        for (&key, wanting) in &self.wanting {
            let mut open: Vec<_> = wanting
                .rows
                .iter()
                .filter(|(index, seller)| {
                    self.left.contains_key(seller) && !self.full.contains(index)
                })
                .copied()
                .collect();
            if wanting.unmet == 0 || open.is_empty() {
                continue;
            }
            self.soonest(&mut open, policies);
            let weights: Vec<u64> = open
                .iter()
                .map(|&(index, _)| self.weight(index, policies))
                .collect();
            let asking = buyers.entry(key.0).or_insert_with(Asking::new);
            for (&(index, seller), part) in open.iter().zip(split(wanting.unmet, &weights)) {
                asking.purse = asking
                    .purse
                    .min(firms::spendable(state, owing, &policies[index])?);
                asking.rows.push((key, index, seller));
                asking.parts.push(part);
                asking.quotes.push(self.quotes[&seller].micro_units());
            }
        }
        let mut any = false;
        let by_periods = !self.periods.is_empty();
        for (buyer, mut asking) in buyers {
            let purse = asking
                .purse
                .saturating_sub(self.spent.get(&buyer).copied().unwrap_or(0));
            within_purse(&mut asking.parts, &asking.quotes, purse)?;
            for (&(key, index, seller), part) in asking.rows.iter().zip(asking.parts) {
                // The cut to the cash comes first, so this binds only on an ask that the receipt could not hold.
                let room = self.room_left(index);
                if part > room {
                    self.full.insert(index);
                    any |= by_periods;
                }
                let part = part.min(room);
                if part > 0 {
                    asks.entry(seller).or_default().push((key, index, part));
                }
            }
        }
        for (seller, rows) in asks {
            let left = self.left.get(&seller).copied().unwrap_or(0);
            let asked: Vec<u64> = rows.iter().map(|row| row.2).collect();
            let (sold, short) = divided(left, &asked)?;
            let quote = self.quotes[&seller].micro_units();
            let mut taken = 0_u64;
            for (&(key, index, ask), &units) in rows.iter().zip(&sold) {
                let entry = self.moved.entry(index).or_insert((0, 0));
                entry.1 = entry.1.max(entry.0.saturating_add(ask));
                entry.0 += units;
                taken += units;
                any |= units > 0;
                if let Some(wanting) = self.wanting.get_mut(&key) {
                    wanting.unmet -= units;
                }
                let spent = self.spent.entry(key.0).or_insert(0);
                *spent = i128::from(units)
                    .checked_mul(quote)
                    .and_then(|amount| spent.checked_add(amount))
                    .ok_or(MaterialCircuitError::Arithmetic)?;
            }
            if short || taken == left {
                self.left.remove(&seller);
                any |= by_periods;
            } else {
                self.left.insert(seller, left - taken);
            }
        }
        Ok(any)
    }
}

/// Run the pass and write what moved: the makers' offers and market rows, the orders, their money and the
/// receipts.
///
/// # Errors
/// `Arithmetic` for a figure that does not fit; the book's refusals of a purchase; `PurchaseInvariant` for an
/// order of the first pass that is not among the state's.
pub(super) fn move_unmet(
    state: &mut MaterialCircuitState,
    policies: &mut Vec<ReplenishmentPolicy>,
    accepted: &mut Accepted<'_>,
    market: &mut Market<'_>,
    (on_hand, shut): (&StockLedger, &BTreeSet<SupplierKey>),
) -> Result<()> {
    let Some(mut moving) = accepted.moving.take() else {
        return Ok(());
    };
    let mut pass = Pass::read(state, policies, accepted, &moving, market, (on_hand, shut))?;
    // What the needs still lack moves before what the shelves do.
    let later = pass.keep_the_needs(accepted, &moving)?;
    if !later.is_empty() {
        pass.rounds(state, &accepted.owing, policies)?;
        for (key, units) in later {
            if let Some(wanting) = pass.wanting.get_mut(&key) {
                wanting.unmet = wanting
                    .unmet
                    .checked_add(units)
                    .ok_or(MaterialCircuitError::Arithmetic)?;
            }
        }
    }
    pass.rounds(state, &accepted.owing, policies)?;
    // A maker asked over a way beside the rows gets its receipt here, before any purchase of the pass is made.
    for (&index, &(_, asked)) in pass.moved.range(pass.own..) {
        if asked > 0 {
            let policy = &policies[index];
            let seller = (policy.supplier_site_id, policy.good_id, policy.unit_id);
            let receipt = firms::receipt_of_nothing(
                state.period,
                policy,
                (on_hand, &accepted.pending),
                pass.quotes[&seller],
            )?;
            moving.note_row(index, accepted.receipts.len(), 0);
            accepted.receipts.push((index, receipt));
        }
    }
    let orders: BTreeMap<OrderId, usize> = state
        .orders
        .iter()
        .enumerate()
        .map(|(at, row)| (row.order_id, at))
        .collect();
    for (index, (units, asked)) in pass.moved {
        if index >= pass.own && asked == 0 {
            continue;
        }
        let policy = &policies[index];
        let &(receipt_at, sold) = moving
            .rows
            .get(&index)
            .ok_or(MaterialCircuitError::PurchaseInvariant)?;
        let receipt = &mut accepted.receipts[receipt_at].1;
        receipt.desired_quantity = receipt
            .desired_quantity
            .checked_add(asked)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        if asked > 0 {
            accepted.moved_asks.insert(index, asked);
        }
        if units == 0 {
            continue;
        }
        let seller = (policy.supplier_site_id, policy.good_id, policy.unit_id);
        accepted.first.note_moved(seller, units)?;
        receipt.admitted_quantity += units;
        let (id, price) = (receipt.order_id, receipt.unit_price);
        if index >= pass.own {
            market.hold_without_bids(state.period, seller, price)?;
        }
        market.offer.take(seller.0, seller.1, seller.2, units)?;
        market
            .table
            .add_sold(MarketMoment::Restocking, seller, units)?;
        if sold == 0 {
            firms::accept(state, accepted, policy, id, (units, price))?;
            continue;
        }
        let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
            return Err(MaterialCircuitError::MonetaryInvariant);
        };
        accepted.transfers.push(
            economy
                .book
                .add_purchase_units(OutboundOrderId::Delivery(id), units)?,
        );
        let at = *orders
            .get(&id)
            .ok_or(MaterialCircuitError::PurchaseInvariant)?;
        state.orders[at].ordered = state.orders[at]
            .ordered
            .checked_add(units)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        firms::add(
            &mut accepted.pending,
            (policy.buyer_site_id, policy.good_id, policy.unit_id),
            units,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{divided, split, within_purse};

    #[test]
    fn a_gap_is_split_by_the_weights_past_them() {
        assert_eq!(split(90, &[60, 40]), vec![54, 36]);
        assert_eq!(split(500, &[60, 40]), vec![300, 200]);
        assert_eq!(split(5, &[2, 2, 3]), vec![2, 1, 2]);
        assert_eq!(split(7, &[0, 0]), vec![0, 0]);
    }

    #[test]
    fn asks_that_fit_the_purse_stand() {
        let mut asks = vec![10, 20];
        within_purse(&mut asks, &[3, 2], 70).expect("fits");
        assert_eq!(asks, vec![10, 20]);
    }

    #[test]
    fn asks_past_the_purse_are_cut_alike() {
        // 10 at 3 and 20 at 2 cost 70; a purse of 35 pays half of each.
        let mut asks = vec![10, 20];
        within_purse(&mut asks, &[3, 2], 35).expect("cut");
        assert_eq!(asks, vec![5, 10]);
        let mut none = vec![10, 20];
        within_purse(&mut none, &[3, 2], 0).expect("cut");
        assert_eq!(none, vec![0, 0]);
    }

    #[test]
    fn a_buyer_s_asks_of_two_goods_are_cut_from_one_purse() {
        // Ten units of each of two goods at 3: together they cost 60, and a purse of 30 pays half of each.
        // Cut one good at a time, each would have fitted the purse and the two together would not.
        let mut asks = vec![10, 10];
        within_purse(&mut asks, &[3, 3], 30).expect("cut");
        assert_eq!(asks, vec![5, 5]);
    }

    #[test]
    fn a_maker_asked_for_more_divides_by_the_asks() {
        assert_eq!(divided(100, &[30, 20]), Ok((vec![30, 20], false)));
        assert_eq!(divided(30, &[60, 30]), Ok((vec![20, 10], true)));
        // Rounded down: nobody is given the unit left over.
        assert_eq!(divided(10, &[1, 1, 1]), Ok((vec![1, 1, 1], false)));
        assert_eq!(divided(2, &[1, 1, 1]), Ok((vec![0, 0, 0], true)));
    }
}
