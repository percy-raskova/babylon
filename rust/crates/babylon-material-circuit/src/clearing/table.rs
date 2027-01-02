//! The moments at which a market is priced, the market's receipt, and the period's table of markets.

use super::ladder::{self, LadderBid};
use super::rule::MarketOutcome;
use crate::{GoodId, MaterialCircuitError, SiteId, UnitId};
use babylon_kernel::currency::Currency;
use std::collections::BTreeMap;

/// The moments of a period at which a market is priced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum MarketMoment {
    HouseholdGoods = 1,
    Utility = 2,
    LocalService = 3,
    Restocking = 4,
}

/// What one short market cleared at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarketClearingReceipt {
    pub period: u64,
    pub moment: MarketMoment,
    /// The seller.
    pub site_id: SiteId,
    pub good_id: GoodId,
    pub unit_id: UnitId,
    pub quote_price: Currency,
    pub clearing_price: Currency,
    /// On offer to new buyers.
    pub supply: u64,
    pub demand_at_quote: u64,
    pub sold_quantity: u64,
    pub bidders: u32,
    pub served_bidders: u32,
}

impl MarketClearingReceipt {
    /// # Errors
    /// `MarketClearingInvariant` unless the period is positive, the quote is positive, the clearing
    /// price is at least the quote, the demand at the quote exceeds the supply, everything on offer
    /// was sold, no more buyers were served than bid, and the price is the quote when nothing was
    /// on offer.
    pub fn validate(&self) -> Result<(), MaterialCircuitError> {
        if self.period == 0
            || self.quote_price.micro_units() <= 0
            || self.clearing_price < self.quote_price
            || self.demand_at_quote <= self.supply
            || self.sold_quantity != self.supply
            || self.served_bidders > self.bidders
            || (self.supply == 0 && self.clearing_price != self.quote_price)
        {
            return Err(MaterialCircuitError::MarketClearingInvariant);
        }
        Ok(())
    }
}

type MarketKey = (MarketMoment, SiteId, GoodId, UnitId);

/// One seller's product: the site, the good and the unit.
type Product = (SiteId, GoodId, UnitId);

#[derive(Debug)]
struct MarketRow {
    key: MarketKey,
    price: Currency,
    /// What the buyers could pay for at the posted price, `None` when no buyer bid.
    demand: Option<u64>,
    priced_out: u64,
    receipt: Option<MarketClearingReceipt>,
    /// What the seller put on offer to new buyers at this market.
    supply: u64,
    /// The posted price the market opened at.
    quote: Currency,
    /// What the market sold.
    sold: u64,
    /// What its buyers paid for that: a market that serves workplaces first sells to them at the posted price.
    paid: i128,
    /// The bids, as rungs, so that what they could pay for at another price can be read; empty for a
    /// market no rule reads that way.
    bids: Vec<LadderBid>,
    /// What struck workplaces asked and did not bid for, which the seller plans for all the same (PER-395).
    held: u64,
}

/// What `quantity` units come to at `price`.
fn worth(quantity: u64, price: Currency) -> Result<i128, MaterialCircuitError> {
    i128::from(quantity)
        .checked_mul(price.micro_units())
        .ok_or(MaterialCircuitError::Arithmetic)
}

/// What a market's workplaces asked at the posted price and were served before its bidders (PER-395).
#[derive(Debug, Clone, Copy)]
pub(crate) struct FirstRow {
    /// What they could pay for at the posted price.
    pub(crate) asked: u64,
    /// What they were served.
    pub(crate) served: u64,
    /// How many of them could pay for something.
    pub(crate) bidders: u32,
    /// How many of them were served something.
    pub(crate) served_bidders: u32,
}

/// The markets of one close, in the order they cleared.
#[derive(Debug, Default)]
pub(crate) struct MarketTable {
    rows: Vec<MarketRow>,
    /// The place in `rows` of each market, by its key.
    by_key: BTreeMap<MarketKey, usize>,
    /// What buyers were priced out of at each seller's product, over every moment.
    priced_out_by_product: BTreeMap<(SiteId, GoodId, UnitId), u64>,
    /// The places in `rows`, in row order, of each seller's product's markets, over every moment.
    by_product: BTreeMap<Product, Vec<usize>>,
    /// The same, for its goods markets only (`HouseholdGoods` and `Restocking`).
    goods_by_product: BTreeMap<Product, Vec<usize>>,
}

impl MarketTable {
    /// Record one market: always its price, and a receipt when it was short.
    #[allow(
        clippy::too_many_arguments,
        reason = "the plan fixes this signature; later tasks call it at four moments"
    )]
    pub(crate) fn record(
        &mut self,
        period: u64,
        moment: MarketMoment,
        seller: (SiteId, GoodId, UnitId),
        quote: Currency,
        supply: u64,
        bids: usize,
        outcome: &MarketOutcome,
        bid_rows: Vec<LadderBid>,
    ) -> Result<(), MaterialCircuitError> {
        let key = (moment, seller.0, seller.1, seller.2);
        if self.has_row(moment, seller.0, seller.1, seller.2) {
            return Err(MaterialCircuitError::MarketClearingInvariant);
        }
        let sold = outcome
            .quantities
            .iter()
            .try_fold(0_u64, |sum, &quantity| sum.checked_add(quantity))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let mut priced_out = 0;
        let mut receipt = None;
        if outcome.demand_at_quote > supply {
            let count = |n: usize| u32::try_from(n).map_err(|_| MaterialCircuitError::Arithmetic);
            let row = MarketClearingReceipt {
                period,
                moment,
                site_id: seller.0,
                good_id: seller.1,
                unit_id: seller.2,
                quote_price: quote,
                clearing_price: outcome.price,
                supply,
                demand_at_quote: outcome.demand_at_quote,
                sold_quantity: sold,
                bidders: count(bids)?,
                served_bidders: count(outcome.quantities.iter().filter(|&&q| q > 0).count())?,
            };
            row.validate()?;
            priced_out = outcome.demand_at_quote.saturating_sub(sold);
            receipt = Some(row);
        }
        let total = self
            .priced_out_by_product
            .entry((seller.0, seller.1, seller.2))
            .or_insert(0);
        *total = total
            .checked_add(priced_out)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let at = self.rows.len();
        self.by_key.insert(key, at);
        let product = (seller.0, seller.1, seller.2);
        self.by_product.entry(product).or_default().push(at);
        if matches!(
            moment,
            MarketMoment::HouseholdGoods | MarketMoment::Restocking
        ) {
            self.goods_by_product.entry(product).or_default().push(at);
        }
        self.rows.push(MarketRow {
            key,
            price: outcome.price,
            demand: (bids > 0).then_some(outcome.demand_at_quote),
            priced_out,
            receipt,
            supply,
            quote,
            sold,
            paid: worth(sold, outcome.price)?,
            bids: bid_rows,
            held: 0,
        });
        Ok(())
    }

    /// Units struck workplaces asked of a market and did not bid for (PER-395): its seller plans for them.
    ///
    /// # Errors
    /// `MarketClearingInvariant` for a market with no row; `Arithmetic` on overflow.
    pub(crate) fn hold(
        &mut self,
        moment: MarketMoment,
        seller: Product,
        quantity: u64,
    ) -> Result<(), MaterialCircuitError> {
        let at = *self
            .by_key
            .get(&(moment, seller.0, seller.1, seller.2))
            .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
        let row = &mut self.rows[at];
        row.held = row
            .held
            .checked_add(quantity)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        Ok(())
    }

    /// What workplaces were served before a market's bidders (PER-395), added to its row so that it reads as one
    /// market: its supply, its sales, its demand at the quote and what was priced out. A market that is short once
    /// they are added carries a receipt of the whole.
    ///
    /// # Errors
    /// `MarketClearingInvariant` for a market with no row or a receipt that does not hold; `Arithmetic` on
    /// overflow.
    pub(crate) fn add_first(
        &mut self,
        period: u64,
        moment: MarketMoment,
        seller: Product,
        first: FirstRow,
    ) -> Result<(), MaterialCircuitError> {
        let at = *self
            .by_key
            .get(&(moment, seller.0, seller.1, seller.2))
            .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
        let short = first.asked.saturating_sub(first.served);
        let total = self.priced_out_by_product.entry(seller).or_insert(0);
        *total = total
            .checked_add(short)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let row = &mut self.rows[at];
        let add = |a: u64, b: u64| a.checked_add(b).ok_or(MaterialCircuitError::Arithmetic);
        row.supply = add(row.supply, first.served)?;
        row.sold = add(row.sold, first.served)?;
        row.paid = row
            .paid
            .checked_add(worth(first.served, row.quote)?)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        row.priced_out = add(row.priced_out, short)?;
        if first.bidders > 0 || row.demand.is_some() {
            row.demand = Some(add(row.demand.unwrap_or(0), first.asked)?);
        }
        let demand = row.demand.unwrap_or(0);
        if demand <= row.supply {
            return Ok(());
        }
        let count = |a: u32, b: u32| a.checked_add(b).ok_or(MaterialCircuitError::Arithmetic);
        let receipt = match row.receipt.take() {
            Some(mut receipt) => {
                receipt.bidders = count(receipt.bidders, first.bidders)?;
                receipt.served_bidders = count(receipt.served_bidders, first.served_bidders)?;
                receipt
            }
            None => MarketClearingReceipt {
                period,
                moment,
                site_id: seller.0,
                good_id: seller.1,
                unit_id: seller.2,
                quote_price: row.quote,
                clearing_price: row.price,
                supply: 0,
                demand_at_quote: 0,
                sold_quantity: 0,
                bidders: first.bidders,
                served_bidders: first.served_bidders,
            },
        };
        let receipt = MarketClearingReceipt {
            supply: row.supply,
            demand_at_quote: demand,
            sold_quantity: row.sold,
            ..receipt
        };
        receipt.validate()?;
        row.receipt = Some(receipt);
        Ok(())
    }

    /// What struck workplaces held back of a market, 0 for a market with no row.
    pub(crate) fn held(
        &self,
        moment: MarketMoment,
        site: SiteId,
        good: GoodId,
        unit: UnitId,
    ) -> u64 {
        self.row(moment, site, good, unit).map_or(0, |row| row.held)
    }

    /// Units a market sold after it cleared, at its price, of what it had left on offer (PER-370, restocking
    /// that moves to a buyer's other makers). The demand at the posted price and the bids stay as they cleared.
    ///
    /// # Errors
    /// `MarketClearingInvariant` for a market with no row or for more than it had left.
    pub(crate) fn add_sold(
        &mut self,
        moment: MarketMoment,
        seller: Product,
        quantity: u64,
    ) -> Result<(), MaterialCircuitError> {
        let at = *self
            .by_key
            .get(&(moment, seller.0, seller.1, seller.2))
            .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
        let row = &mut self.rows[at];
        row.sold = row
            .sold
            .checked_add(quantity)
            .filter(|&sold| sold <= row.supply)
            .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
        row.paid = row
            .paid
            .checked_add(worth(quantity, row.price)?)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        Ok(())
    }

    /// What a unit of each seller's product really sold for in the period, over all its markets: what they paid over
    /// what they bought. A product nobody bought has none.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub(crate) fn sold_for(&self) -> Result<BTreeMap<Product, Currency>, MaterialCircuitError> {
        let mut sums = BTreeMap::<Product, (i128, i128)>::new();
        for row in self.rows.iter().filter(|row| row.sold > 0) {
            let (_, site, good, unit) = row.key;
            let (paid, sold) = sums.entry((site, good, unit)).or_default();
            *paid = paid
                .checked_add(row.paid)
                .ok_or(MaterialCircuitError::Arithmetic)?;
            *sold = sold
                .checked_add(i128::from(row.sold))
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
        Ok(sums
            .into_iter()
            .map(|(key, (paid, sold))| (key, Currency::from_micro_units(paid / sold)))
            .collect())
    }

    /// The goods markets of one seller's product (`HouseholdGoods` and `Restocking` rows).
    fn goods_rows(&self, key: Product) -> impl Iterator<Item = &MarketRow> + '_ {
        self.goods_by_product
            .get(&key)
            .into_iter()
            .flatten()
            .map(move |&at| &self.rows[at])
    }

    /// What its goods markets offered and sold this period; `None` when it has no goods market row.
    pub(crate) fn goods_offered_sold(&self, key: Product) -> Option<(u64, u64)> {
        let mut seen = false;
        let (mut supply, mut sold) = (0_u64, 0_u64);
        for row in self.goods_rows(key) {
            seen = true;
            supply = supply.saturating_add(row.supply);
            sold = sold.saturating_add(row.sold);
        }
        seen.then_some((supply, sold))
    }

    /// Whether a seller's goods markets sold less than they offered beyond `kept`: `sold + kept < supply`.
    /// A seller with no goods market row has sold nothing it offered.
    ///
    /// # Errors
    /// `Arithmetic` when the sums overflow.
    pub(crate) fn goods_unsold(
        &self,
        key: Product,
        kept: u64,
    ) -> Result<bool, MaterialCircuitError> {
        let (mut supply, mut sold) = (0_u128, 0_u128);
        for row in self.goods_rows(key) {
            supply = supply
                .checked_add(u128::from(row.supply))
                .ok_or(MaterialCircuitError::Arithmetic)?;
            sold = sold
                .checked_add(u128::from(row.sold))
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
        let covered = sold
            .checked_add(u128::from(kept))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        Ok(covered < supply)
    }

    /// What its bids could pay for at `price` beyond what they could pay for at the posted price
    /// (`demand_at_price` less `demand_at_quote`, summed over its goods markets in which anyone bid).
    ///
    /// # Errors
    /// `MarketClearingInvariant` for a price that is not positive; `Arithmetic` on overflow.
    pub(crate) fn goods_gain_at(
        &self,
        key: Product,
        price: Currency,
    ) -> Result<u64, MaterialCircuitError> {
        let mut gain = 0_u64;
        for row in self.goods_rows(key) {
            let Some(at_quote) = row.demand else {
                continue;
            };
            let below = ladder::demand_at_price(row.quote, &row.bids, price)?;
            gain = gain
                .checked_add(below.saturating_sub(at_quote))
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
        Ok(gain)
    }

    /// What a seller offered of its product at its markets this period: the sum of `supply` over its rows;
    /// 0 when it had no market.
    pub(crate) fn offered(&self, site: SiteId, good: GoodId, unit: UnitId) -> u64 {
        self.by_product
            .get(&(site, good, unit))
            .into_iter()
            .flatten()
            .map(|&at| self.rows[at].supply)
            .fold(0_u64, u64::saturating_add)
    }

    /// What buyers could pay for at the posted price and did not get, at this seller's product.
    pub(crate) fn priced_out(&self, site: SiteId, good: GoodId, unit: UnitId) -> u64 {
        self.priced_out_by_product
            .get(&(site, good, unit))
            .copied()
            .unwrap_or(0)
    }

    /// What this market's buyers could pay for at the posted price this period, short or not.
    /// `None` when no buyer bid in it.
    pub(crate) fn demand_at_quote(
        &self,
        moment: MarketMoment,
        site: SiteId,
        good: GoodId,
        unit: UnitId,
    ) -> Option<u64> {
        self.row(moment, site, good, unit)
            .and_then(|row| row.demand)
    }

    /// What goods buyers were priced out of, by seller and product, for the seller's next plan.
    /// Services are left out: without a market policy they are planned from what was asked, and
    /// under one from the demand at the quote (rule P14).
    pub(crate) fn priced_out_goods(
        &self,
    ) -> impl Iterator<Item = ((SiteId, GoodId, UnitId), u64)> + '_ {
        self.rows
            .iter()
            .filter(|row| {
                matches!(
                    row.key.0,
                    MarketMoment::HouseholdGoods | MarketMoment::Restocking
                ) && row.priced_out > 0
            })
            .map(|row| ((row.key.1, row.key.2, row.key.3), row.priced_out))
    }

    /// The orders a seller's product's household-goods market took: one for each rung of each bid, as the offer
    /// counted them when it held hours back. 0 where the product had no such market.
    pub(crate) fn household_orders(&self, key: Product) -> u64 {
        self.row(MarketMoment::HouseholdGoods, key.0, key.1, key.2)
            .map_or(0, |row| {
                row.bids
                    .iter()
                    .map(|bid| u64::try_from(bid.rungs.len()).unwrap_or(u64::MAX))
                    .fold(0_u64, u64::saturating_add)
            })
    }

    fn row(
        &self,
        moment: MarketMoment,
        site: SiteId,
        good: GoodId,
        unit: UnitId,
    ) -> Option<&MarketRow> {
        self.by_key
            .get(&(moment, site, good, unit))
            .map(|&at| &self.rows[at])
    }

    pub(crate) fn has_row(
        &self,
        moment: MarketMoment,
        site: SiteId,
        good: GoodId,
        unit: UnitId,
    ) -> bool {
        self.by_key.contains_key(&(moment, site, good, unit))
    }

    /// The price paid at one market of this close, if it cleared.
    #[allow(dead_code, reason = "later moments and the stored records read it")]
    pub(crate) fn price(
        &self,
        moment: MarketMoment,
        site: SiteId,
        good: GoodId,
        unit: UnitId,
    ) -> Option<Currency> {
        self.row(moment, site, good, unit).map(|row| row.price)
    }

    /// Sorted by (moment, site, good, unit).
    pub(crate) fn into_receipts(self) -> Vec<MarketClearingReceipt> {
        let mut receipts: Vec<_> = self
            .rows
            .into_iter()
            .filter_map(|row| row.receipt)
            .collect();
        receipts.sort_by_key(|row| (row.moment, row.site_id, row.good_id, row.unit_id));
        receipts
    }
}

#[cfg(test)]
mod tests {
    use super::{FirstRow, MarketMoment, MarketOutcome, MarketTable};
    use crate::{GoodId, SiteId, UnitId};
    use babylon_kernel::currency::Currency;

    fn product(site: u8) -> (SiteId, GoodId, UnitId) {
        (
            SiteId::from_bytes([site; 32]),
            GoodId::from_bytes([1; 32]),
            UnitId::from_bytes([7; 32]),
        )
    }

    /// A market of `site` that posted 10 and sold `sold` of `sold` units at `price`.
    fn record(table: &mut MarketTable, moment: MarketMoment, site: u8, (sold, price): (u64, i128)) {
        let outcome = MarketOutcome {
            price: Currency::from_micro_units(price),
            quantities: vec![sold],
            demand_at_quote: sold + 1,
        };
        let quote = Currency::from_micro_units(10);
        let seller = product(site);
        table
            .record(1, moment, seller, quote, sold, 1, &outcome, Vec::new())
            .expect("a market");
    }

    #[test]
    fn a_unit_sold_for_what_its_buyers_paid_over_what_they_bought_in_all_the_markets_of_its_seller()
    {
        let mut table = MarketTable::default();
        record(&mut table, MarketMoment::HouseholdGoods, 1, (3, 40));
        record(&mut table, MarketMoment::Restocking, 1, (1, 20));
        // Workplaces that are served first pay the posted price: four at 10 beside the two at 40.
        record(&mut table, MarketMoment::HouseholdGoods, 2, (2, 40));
        let first = FirstRow {
            asked: 4,
            served: 4,
            bidders: 1,
            served_bidders: 1,
        };
        table
            .add_first(1, MarketMoment::HouseholdGoods, product(2), first)
            .expect("served first");
        // Nobody bought of the third.
        record(&mut table, MarketMoment::HouseholdGoods, 3, (0, 10));
        let sold_for = table.sold_for().expect("whole");
        assert_eq!(sold_for[&product(1)].micro_units(), (3 * 40 + 20) / 4);
        assert_eq!(sold_for[&product(2)].micro_units(), (2 * 40 + 4 * 10) / 6);
        assert!(!sold_for.contains_key(&product(3)));
    }
}
