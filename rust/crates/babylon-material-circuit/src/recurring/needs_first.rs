//! What a business needs for its next period comes before anyone's shelves (`next_period_before_shelves`, ADR392
//! B16).
//!
//! A market of restocking clears twice. The first time every buyer bids for what it needs to work one period, less
//! what it holds and has on the way. The second time every buyer bids for the rest of its order, over what the
//! maker has left. Money decides within each: the price rises until what the buyers can pay for equals what there
//! is (ADR312). A maker's own buyers and the buyers another maker sent on stand level in the first: the pass is
//! played once on a copy for the needs alone, and each maker holds back what others' buyers need of it before it
//! fills its own buyers' shelves.

use super::firms::{Shared, StockKey};
use super::model::ReplenishmentPolicy;
use crate::clearing::{self, MarketBid, MarketOutcome};
use crate::{MaterialCatalog, MaterialCircuitError};
use babylon_kernel::currency::Currency;
use std::collections::BTreeMap;

/// What a pass that restocks for the needs alone found.
#[derive(Debug, Default)]
pub(super) struct Needs {
    /// By the row's index in the policies: the part of its buyer's need that it carries.
    of_rows: BTreeMap<usize, u64>,
    /// The units each maker sold to buyers that another maker had sent on.
    moved: BTreeMap<StockKey, u64>,
}

/// Whom a pass of restocking serves first.
#[derive(Debug)]
pub(super) enum First {
    /// Nobody: every order is one bid.
    Nobody,
    /// It restocks for the needs alone and notes them.
    Find(Needs),
    /// It serves these needs before the rest.
    Serve(Needs),
}

/// Whether the catalog's market policy serves the next period first. It reads the buyers' orders as they are shared
/// over their makers, so without `restock_by_shares` it does nothing.
pub(super) fn asked_for(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.next_period_before_shelves && policy.restock_by_shares)
}

impl First {
    /// After a pass that found the needs: serve them.
    pub(super) fn serve(self) -> Self {
        match self {
            Self::Find(needs) => Self::Serve(needs),
            other => other,
        }
    }

    /// Where the pass restocks for the needs alone, no row aims for more than its buyer uses in one period.
    pub(super) fn narrow(
        &self,
        policies: &mut [ReplenishmentPolicy],
    ) -> Result<(), MaterialCircuitError> {
        if !matches!(self, Self::Find(_)) {
            return Ok(());
        }
        let mut a_period = BTreeMap::<StockKey, u64>::new();
        for row in policies.iter() {
            let units = a_period
                .entry((row.buyer_site_id, row.good_id, row.unit_id))
                .or_default();
            *units = units
                .checked_add(row.maximum_purchase)
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
        for row in policies {
            let need = a_period[&(row.buyer_site_id, row.good_id, row.unit_id)];
            row.target_stock = row.target_stock.min(need);
        }
        Ok(())
    }

    /// Note the parts of a pass for the needs alone.
    pub(super) fn note_needs(&mut self, shares: &BTreeMap<StockKey, Shared>) {
        if let Self::Find(needs) = self {
            for group in shares.values() {
                needs
                    .of_rows
                    .extend(group.parts.iter().map(|(&index, &part)| (index, part)));
            }
        }
    }

    /// Note units that a maker sold to a buyer another maker had sent on.
    pub(super) fn note_moved(
        &mut self,
        seller: StockKey,
        units: u64,
    ) -> Result<(), MaterialCircuitError> {
        if let Self::Find(needs) = self {
            let moved = needs.moved.entry(seller).or_default();
            *moved = moved
                .checked_add(units)
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
        Ok(())
    }

    /// The units a maker holds back of its own market for others' buyers; `None` where nobody is served first.
    pub(super) fn held_back(&self, seller: StockKey) -> Option<u64> {
        match self {
            Self::Serve(needs) => Some(needs.moved.get(&seller).copied().unwrap_or(0)),
            _ => None,
        }
    }

    /// The need a row carries; `None` where nobody is served first.
    pub(super) fn need_of(&self, index: usize) -> Option<u64> {
        match self {
            Self::Serve(needs) => Some(needs.of_rows.get(&index).copied().unwrap_or(0)),
            _ => None,
        }
    }
}

/// Clear the needs of the bids first, then the rest over what is left. The second figure says which bids pay the
/// posted price: a bid that got no more than its need, where the needs did not raise the price.
///
/// # Errors
/// `Arithmetic` for a figure that does not fit; the clearing's own refusals.
pub(super) fn clear(
    supply: u64,
    quote: Currency,
    bids: &[MarketBid],
    needs: &[u64],
) -> Result<(MarketOutcome, Vec<bool>), MaterialCircuitError> {
    let demand = clearing::clear_market(supply, quote, bids)?.demand_at_quote;
    let mut of_needs = Vec::with_capacity(bids.len());
    let mut asked = Vec::with_capacity(bids.len());
    for (at, (bid, &need)) in bids.iter().zip(needs).enumerate() {
        let wanted = bid.wanted.min(need);
        if wanted > 0 {
            of_needs.push(at);
            asked.push(MarketBid { wanted, ..*bid });
        }
    }
    let served = clearing::clear_market(supply, quote, &asked)?;
    let mut got = vec![0_u64; bids.len()];
    for (&at, &units) in of_needs.iter().zip(&served.quantities) {
        got[at] = units;
    }
    let left = supply
        .checked_sub(got.iter().sum())
        .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
    if served.price > quote || left == 0 {
        let outcome = MarketOutcome {
            quantities: got,
            demand_at_quote: demand,
            ..served
        };
        return Ok((outcome, vec![false; bids.len()]));
    }
    let (asking, asked) = for_shelves(quote, bids, &got)?;
    let mut outcome = clearing::clear_market(left, quote, &asked)?;
    let mut at_quote = vec![true; bids.len()];
    for (&at, &units) in asking.iter().zip(&outcome.quantities) {
        if units == 0 {
            continue;
        }
        // One order has one price: a buyer of both pays the shelves' price for all of it, as far as its purse goes.
        let most = u64::try_from(bids[at].purse.micro_units() / outcome.price.micro_units())
            .map_err(|_| MaterialCircuitError::Arithmetic)?;
        let whole = got[at]
            .checked_add(units)
            .ok_or(MaterialCircuitError::Arithmetic)?
            .min(most);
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

/// The bids for what is still wanted once the needs are served at the posted price, each with the money it has left,
/// and whose they are.
fn for_shelves(
    quote: Currency,
    bids: &[MarketBid],
    got: &[u64],
) -> Result<(Vec<usize>, Vec<MarketBid>), MaterialCircuitError> {
    let mut asking = Vec::new();
    let mut asked = Vec::new();
    for (at, (bid, &got)) in bids.iter().zip(got).enumerate() {
        if bid.wanted <= got {
            continue;
        }
        let spent = i128::from(got)
            .checked_mul(quote.micro_units())
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let purse = bid.purse.micro_units().saturating_sub(spent);
        if purse > 0 {
            asking.push(at);
            asked.push(MarketBid {
                wanted: bid.wanted - got,
                purse: Currency::from_micro_units(purse),
                ..*bid
            });
        }
    }
    Ok((asking, asked))
}

#[cfg(test)]
mod tests {
    use super::{clear, Currency, MarketBid};

    fn bid(wanted: u64, purse: i128, limit: i128) -> MarketBid {
        MarketBid {
            wanted,
            purse: Currency::from_micro_units(purse),
            limit: Some(Currency::from_micro_units(limit)),
        }
    }

    #[test]
    fn enough_for_all_sells_every_ask_at_the_posted_price() {
        let quote = Currency::from_micro_units(10);
        let bids = [bid(10, 1_000, 50), bid(30, 1_000, 50)];
        let (all, _) = clear(40, quote, &bids, &[10, 5]).expect("clears");
        assert_eq!((all.quantities, all.price), (vec![10, 30], quote));
        assert!(all.demand_at_quote <= 40);
    }

    #[test]
    fn a_need_comes_before_a_shelf() {
        let quote = Currency::from_micro_units(10);
        let bids = [bid(10, 1_000, 50), bid(30, 1_000, 50)];
        // Twenty units: both needs, then five for the shelf, whose price rises on its own bid alone.
        let (some, posted) = clear(20, quote, &bids, &[10, 5]).expect("clears");
        assert_eq!(some.quantities, vec![10, 10]);
        assert_eq!(some.demand_at_quote, 40);
        assert!(
            posted[0],
            "the buyer of its need alone pays the posted price"
        );
        assert!(!posted[1], "the buyer of both pays the shelves' price");
    }

    #[test]
    fn money_decides_among_the_needs() {
        let quote = Currency::from_micro_units(10);
        // Eight units for needs of ten and ten: the buyer that can pay four times as much gets the most of them.
        let bids = [bid(10, 400, 50), bid(10, 100, 50)];
        let (few, _) = clear(8, quote, &bids, &[10, 10]).expect("clears");
        assert_eq!(few.quantities.iter().sum::<u64>(), 8);
        assert!(few.quantities[0] > few.quantities[1]);
        assert!(few.price > quote);
    }
}
