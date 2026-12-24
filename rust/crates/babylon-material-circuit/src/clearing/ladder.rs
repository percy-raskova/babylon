//! The bid with rungs.
//!
//! A buyer's bid in one market is a list of rungs, one for the need and one for each want of the
//! product, each with a reserve: the money that rung may not touch. The market prices the bids'
//! totals as `clear_market` does, so there is one price for every buyer and every rung.

use super::rule::{self, MarketOutcome};
use crate::MaterialCircuitError;
use babylon_kernel::currency::Currency;

/// One rung of a bid: a quantity and the money the rung may not touch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BidRung {
    pub wanted: u64,
    pub reserve: Currency,
}

/// One buyer's bid in one market, rungs in its list's order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LadderBid {
    pub rungs: Vec<BidRung>,
    pub purse: Currency,
    pub limit: Option<Currency>,
    /// The most the first rung, the need's, may spend (PER-378). `None` lets it spend the purse.
    pub need_budget: Option<Currency>,
    /// The posted price of the market where what each want's rung may spend follows the price (ADR389): what it
    /// asks costs at the posted price, more as the price rises, and never over twice that. `None` lets a want
    /// spend all the money its reserve leaves.
    pub wants_posted: Option<Currency>,
    /// The dearest price at which each rung still buys (ADR407), one for each rung: what one household of the
    /// account can spend on the product. Empty, or `None` for a rung, where nothing but its money stops it.
    pub dearest: Vec<Option<Currency>>,
    /// Whether the units the bid buys fill its rungs in their order, the need before the wants (ADR409). `false`
    /// leaves each rung the units its own money bought.
    pub need_first: bool,
}

/// The price of a market and what each rung of each bid gets at it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LadderOutcome {
    /// The price every buyer pays.
    pub price: Currency,
    /// For each bid, in the bids' order, one quantity per rung.
    pub quantities: Vec<Vec<u64>>,
    /// What the buyers could pay for at the posted price, every rung counted.
    pub demand_at_quote: u64,
}

impl LadderOutcome {
    /// One quantity per bid, the sum of its rungs, for `MarketTable::record`.
    ///
    /// # Errors
    /// `Arithmetic` when a bid's rungs do not add within `u64`.
    pub fn totals(&self) -> Result<MarketOutcome, MaterialCircuitError> {
        let quantities = self
            .quantities
            .iter()
            .map(|rungs| sum_units(rungs))
            .collect::<Result<Vec<u64>, _>>()?;
        Ok(MarketOutcome {
            price: self.price,
            quantities,
            demand_at_quote: self.demand_at_quote,
        })
    }
}

fn sum_units(rungs: &[u64]) -> Result<u64, MaterialCircuitError> {
    rungs.iter().try_fold(0_u64, |sum, &quantity| {
        sum.checked_add(quantity)
            .ok_or(MaterialCircuitError::Arithmetic)
    })
}

/// One rung read in micro-units.
struct RungReading {
    wanted: u64,
    reserve: i128,
    budget: Option<Budget>,
    dearest: Option<i128>,
}

/// The most a rung may spend.
#[derive(Clone, Copy)]
enum Budget {
    /// A need's: a sum that no price moves.
    Need(i128),
    /// A want's: it follows the price from the posted one.
    Want { posted: i128 },
}

impl Budget {
    /// What the rung may spend for `wanted` units at the price `p`.
    fn at(self, wanted: u64, p: i128) -> Result<i128, MaterialCircuitError> {
        match self {
            Self::Need(sum) => Ok(sum),
            Self::Want { posted } => super::budget::of_want(wanted, posted, p),
        }
    }
}

/// A bid read in micro-units, its limit read against the quote.
pub(super) struct Reading {
    rungs: Vec<RungReading>,
    purse: i128,
    limit: Option<i128>,
}

impl Reading {
    /// The quantity of each rung at price `p` (positive micro-units).
    fn rungs_at(&self, p: i128) -> Result<Vec<u64>, MaterialCircuitError> {
        if self.limit.is_some_and(|limit| p > limit) {
            return Ok(vec![0; self.rungs.len()]);
        }
        let mut spent = 0_i128;
        let mut quantities = Vec::with_capacity(self.rungs.len());
        for rung in &self.rungs {
            let &RungReading {
                wanted,
                reserve,
                budget,
                dearest,
            } = rung;
            let left = self
                .purse
                .checked_sub(reserve)
                .and_then(|left| left.checked_sub(spent))
                .ok_or(MaterialCircuitError::Arithmetic)?;
            // A rung with a budget spends no more than it, and one the budget does not fill holds all of it:
            // the rungs after it never see what its last unit left over. A want's budget grows with the price
            // and buys fewer units all the same. So every total still falls or stays as the price rises, and
            // no rung is reached in a short market that the posted price does not reach.
            let budget = budget.map(|budget| budget.at(wanted, p)).transpose()?;
            let room = budget.map_or(left, |budget| left.min(budget));
            // A price no household of the account can pay buys nothing, and the rung holds its money as one its
            // budget does not fill does.
            let too_dear = wanted > 0 && dearest.is_some_and(|dearest| p > dearest);
            let quantity = if room <= 0 || too_dear {
                0
            } else {
                u64::try_from((room / p).min(i128::from(wanted)))
                    .map_err(|_| MaterialCircuitError::Arithmetic)?
            };
            // `quantity x p` is at most `room`, so it cannot overflow.
            spent += if too_dear || (budget.is_some() && quantity < wanted) {
                room.max(0)
            } else {
                i128::from(quantity) * p
            };
            quantities.push(quantity);
        }
        Ok(quantities)
    }

    fn total_at(&self, p: i128) -> Result<u64, MaterialCircuitError> {
        sum_units(&self.rungs_at(p)?)
    }
}

pub(super) fn read_bids(
    quote: i128,
    bids: &[LadderBid],
) -> Result<Vec<Reading>, MaterialCircuitError> {
    bids.iter()
        .map(|bid| {
            let purse = bid.purse.micro_units();
            let limits = bid.dearest.len();
            if purse < 0 || bid.rungs.is_empty() || (limits > 0 && limits != bid.rungs.len()) {
                return Err(MaterialCircuitError::MarketClearingInvariant);
            }
            let mut rungs = Vec::with_capacity(bid.rungs.len());
            let mut last = 0_i128;
            for (at, rung) in bid.rungs.iter().enumerate() {
                let reserve = rung.reserve.micro_units();
                let budget = if at == 0 {
                    bid.need_budget.map(|sum| Budget::Need(sum.micro_units()))
                } else {
                    bid.wants_posted.map(|posted| Budget::Want {
                        posted: posted.micro_units(),
                    })
                };
                if reserve < last || matches!(budget, Some(Budget::Need(sum)) if sum < 0) {
                    return Err(MaterialCircuitError::MarketClearingInvariant);
                }
                last = reserve;
                rungs.push(RungReading {
                    wanted: rung.wanted,
                    reserve,
                    budget,
                    dearest: bid
                        .dearest
                        .get(at)
                        .copied()
                        .flatten()
                        .map(|dearest| dearest.micro_units().max(quote)),
                });
            }
            Ok(Reading {
                rungs,
                purse,
                limit: bid.limit.map(|limit| limit.micro_units().max(quote)),
            })
        })
        .collect()
}

pub(super) fn demand(readings: &[Reading], p: i128) -> Result<u128, MaterialCircuitError> {
    readings.iter().try_fold(0_u128, |sum, reading| {
        sum.checked_add(u128::from(reading.total_at(p)?))
            .ok_or(MaterialCircuitError::Arithmetic)
    })
}

fn rungs_at_all(readings: &[Reading], p: i128) -> Result<Vec<Vec<u64>>, MaterialCircuitError> {
    readings.iter().map(|reading| reading.rungs_at(p)).collect()
}

/// The least price in `[lo, hi]` at which the demand no longer exceeds `supply`.
fn least_price_within(
    readings: &[Reading],
    supply: u128,
    mut lo: i128,
    mut hi: i128,
) -> Result<i128, MaterialCircuitError> {
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if demand(readings, mid)? <= supply {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    Ok(lo)
}

/// Shares the supply at a step as `clear_market` does, on each bid's total, then fills each bid's
/// rungs in order, each up to its quantity just below the stop.
fn share_step(
    readings: &[Reading],
    supply: u64,
    stop: i128,
) -> Result<Vec<Vec<u64>>, MaterialCircuitError> {
    let below_stop = stop
        .checked_sub(1)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let caps = rungs_at_all(readings, below_stop)?;
    let below = caps
        .iter()
        .map(|rungs| sum_units(rungs))
        .collect::<Result<Vec<u64>, _>>()?;
    let base = readings
        .iter()
        .map(|reading| reading.total_at(stop))
        .collect::<Result<Vec<u64>, _>>()?;
    let grants = rule::share_margins(&base, &below, supply)?;
    Ok(caps
        .iter()
        .zip(grants)
        .map(|(cap, grant)| {
            let mut left = grant;
            cap.iter()
                .map(|&room| {
                    let taken = room.min(left);
                    left -= taken;
                    taken
                })
                .collect()
        })
        .collect())
}

/// Gives the units a bid bought to its rungs in their order, each up to what it wants. The units came to at most
/// what the rungs want together, so all of them are placed.
fn fill_in_order(rungs: &[BidRung], bought: &mut [u64]) {
    let mut left = bought.iter().sum::<u64>();
    for (rung, units) in rungs.iter().zip(bought) {
        *units = rung.wanted.min(left);
        left -= *units;
    }
}

/// What these bids, read against `quote`, could pay for at another price `p`.
///
/// # Errors
/// `MarketClearingInvariant` for a price that is not positive or bids that cannot be read; `Arithmetic` on
/// overflow.
pub(crate) fn demand_at_price(
    quote: Currency,
    bids: &[LadderBid],
    p: Currency,
) -> Result<u64, MaterialCircuitError> {
    if p.micro_units() <= 0 {
        return Err(MaterialCircuitError::MarketClearingInvariant);
    }
    let readings = read_bids(quote.micro_units(), bids)?;
    u64::try_from(demand(&readings, p.micro_units())?).map_err(|_| MaterialCircuitError::Arithmetic)
}

/// Flat bids as one-rung ladder bids with no reserve, as `clear_market` reads them.
pub(crate) fn one_rung(bids: &[rule::MarketBid]) -> Vec<LadderBid> {
    bids.iter()
        .map(|bid| LadderBid {
            rungs: vec![BidRung {
                wanted: bid.wanted,
                reserve: Currency::from_micro_units(0),
            }],
            purse: bid.purse,
            limit: bid.limit,
            need_budget: None,
            wants_posted: None,
            dearest: Vec::new(),
            need_first: false,
        })
        .collect()
}

/// Finds the price of one market of bids with rungs, and each rung's quantity.
///
/// The price is `clear_market`'s on the bids' totals. Reserves that never fall along a bid make
/// each total fall or stay as the price rises, so the search is sound.
///
/// # Errors
/// `MarketClearingInvariant` for a quote that is not positive, a negative purse, reserve or budget, a bid
/// with no rung, limits that are not one for each rung, or reserves that fall along a bid's rungs; `Arithmetic`
/// on overflow.
pub fn clear_ladder_market(
    supply: u64,
    quote: Currency,
    bids: &[LadderBid],
) -> Result<LadderOutcome, MaterialCircuitError> {
    let quote_micro = quote.micro_units();
    if quote_micro <= 0 {
        return Err(MaterialCircuitError::MarketClearingInvariant);
    }
    let readings = read_bids(quote_micro, bids)?;
    let at_quote = demand(&readings, quote_micro)?;
    let demand_at_quote = u64::try_from(at_quote).map_err(|_| MaterialCircuitError::Arithmetic)?;
    let sold_at = |price: i128, mut quantities: Vec<Vec<u64>>| {
        for (bid, bought) in bids.iter().zip(&mut quantities) {
            if bid.need_first {
                fill_in_order(&bid.rungs, bought);
            }
        }
        LadderOutcome {
            price: Currency::from_micro_units(price),
            quantities,
            demand_at_quote,
        }
    };
    if at_quote <= u128::from(supply) {
        return Ok(sold_at(quote_micro, rungs_at_all(&readings, quote_micro)?));
    }
    if supply == 0 {
        let none = readings
            .iter()
            .map(|reading| vec![0; reading.rungs.len()])
            .collect();
        return Ok(sold_at(quote_micro, none));
    }
    let deepest = readings
        .iter()
        .map(|reading| reading.purse.min(reading.limit.unwrap_or(i128::MAX)))
        .max()
        .unwrap_or(0);
    let ceiling = deepest
        .checked_add(1)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let above_quote = quote_micro
        .checked_add(1)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let stop = least_price_within(
        &readings,
        u128::from(supply),
        above_quote,
        ceiling.max(above_quote),
    )?;
    if demand(&readings, stop)? == u128::from(supply) {
        return Ok(sold_at(stop, rungs_at_all(&readings, stop)?));
    }
    let below_stop = stop
        .checked_sub(1)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(sold_at(below_stop, share_step(&readings, supply, stop)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clearing::{self, MarketBid};

    const M: i128 = 1_000_000;

    fn bid(purse: i128, limit: Option<i128>, rungs: &[(u64, i128)]) -> LadderBid {
        LadderBid {
            rungs: rungs
                .iter()
                .map(|&(wanted, reserve)| BidRung {
                    wanted,
                    reserve: Currency::from_micro_units(reserve),
                })
                .collect(),
            purse: Currency::from_micro_units(purse),
            limit: limit.map(Currency::from_micro_units),
            need_budget: None,
            wants_posted: None,
            dearest: Vec::new(),
            need_first: false,
        }
    }

    fn run(supply: u64, quote: i128, bids: &[LadderBid]) -> (i128, Vec<Vec<u64>>, u64) {
        let outcome = clear_ladder_market(supply, Currency::from_micro_units(quote), bids)
            .expect("the market clears");
        (
            outcome.price.micro_units(),
            outcome.quantities,
            outcome.demand_at_quote,
        )
    }

    fn budgeted(mut bid: LadderBid, budget: i128) -> LadderBid {
        bid.need_budget = Some(Currency::from_micro_units(budget));
        bid
    }

    #[test]
    fn a_need_with_a_budget_spends_no_more_than_it() {
        // Five units at 10 are a budget of 50. Two on offer: the price is the least at which 50 buys no more
        // than two, just above 50 / 3, whatever the purse holds.
        let bids = [budgeted(bid(1_000 * M, None, &[(5, 0)]), 50 * M)];
        assert_eq!(run(2, 10 * M, &bids), (16_666_667, vec![vec![2]], 5));
        // Without the budget the purse of 1,000 pays up to 1,000 / 3.
        let bids = [bid(1_000 * M, None, &[(5, 0)])];
        assert_eq!(run(2, 10 * M, &bids).0, 333_333_334);
    }

    #[test]
    fn a_budget_above_the_purse_bounds_nothing() {
        let bids = [budgeted(bid(30 * M, None, &[(5, 0)]), 50 * M)];
        assert_eq!(run(100, 10 * M, &bids), (10 * M, vec![vec![3]], 3));
    }

    #[test]
    fn at_the_posted_price_a_budget_changes_no_rung() {
        let plain = bid(100 * M, None, &[(5, 0), (5, 30 * M)]);
        let bids = [budgeted(plain.clone(), 50 * M)];
        assert_eq!(run(100, 10 * M, &bids), run(100, 10 * M, &[plain]));
    }

    #[test]
    fn a_want_of_the_same_product_still_bids_the_money_its_reserve_leaves() {
        // The need's budget is 50; the comfort of the same product may touch all but 900 of the purse, and
        // the need holds its 50 of that. With four on offer each rung pays for two just above 50 / 3.
        let bids = [budgeted(
            bid(1_000 * M, None, &[(5, 0), (5, 900 * M)]),
            50 * M,
        )];
        let (price, quantities, _) = run(4, 10 * M, &bids);
        assert_eq!(price, 16_666_667);
        assert_eq!(quantities, vec![vec![2, 2]]);
    }

    fn at_posted(bid: LadderBid, posted: i128) -> LadderBid {
        LadderBid {
            wants_posted: Some(Currency::from_micro_units(posted)),
            ..bid
        }
    }

    #[test]
    fn a_want_a_little_short_costs_a_little_more() {
        // One ticket of a hundred is missing. The household's purse holds a million times their posted cost.
        let open = bid(1_000_000_000 * M, None, &[(0, 0), (100, 0)]);
        let (price, quantities, asked) = run(99, 10 * M, &[at_posted(open.clone(), 10 * M)]);
        assert_eq!((price, asked), (10_000_001, 100));
        assert_eq!(quantities, vec![vec![0, 99]]);
        // Ten in a hundred missing cost a fifth more; without the budget one missing takes the purse.
        let (price, _, _) = run(90, 10 * M, &[at_posted(open.clone(), 10 * M)]);
        assert!((12 * M..12_100_000).contains(&price), "{price}");
        assert_eq!(run(99, 10 * M, &[open]).0, 10_000_000 * M + 1);
    }

    #[test]
    fn a_want_never_spends_over_twice_its_posted_cost() {
        // A thousand tickets at 10: half of them cost four times the posted price, 20,000 in all, and a
        // tenth of them the same 20,000.
        let open = at_posted(bid(1_000_000 * M, None, &[(0, 0), (1_000, 0)]), 10 * M);
        for (supply, posted_times) in [(500, 4), (100, 20), (1, 1_000)] {
            let (price, quantities, _) = run(supply, 10 * M, std::slice::from_ref(&open));
            assert_eq!(quantities, vec![vec![0, supply]]);
            let paid = price * i128::from(supply);
            assert!(paid <= 20_000 * M, "{supply} units took {paid}");
            assert!(price > posted_times * 9 * M, "{supply} units at {price}");
        }
    }

    #[test]
    fn a_comfort_outbids_a_need() {
        // A rich household's comfort and a poor household's need ask a hundred each, and there are a hundred.
        // The need spends what a hundred cost at the posted price; the comfort spends more as they grow dear.
        let bids = [
            at_posted(bid(1_000_000 * M, None, &[(0, 0), (100, 0)]), 10 * M),
            budgeted(bid(1_000 * M, None, &[(100, 0)]), 1_000 * M),
        ];
        let (_, quantities, _) = run(100, 10 * M, &bids);
        let (comfort, need) = (quantities[0][1], quantities[1][0]);
        assert_eq!(comfort + need, 100);
        assert!(comfort > need + 20, "{comfort} and {need}");
    }

    #[test]
    fn a_need_cut_short_leaves_its_wants_no_more_than_the_posted_price_does() {
        // At the posted price of 10 the need takes 50 and the comfort reaches nothing with the 5 left. At 26
        // the need buys one unit for 26 of its 50: the 24 it does not spend are not the comfort's.
        let bids = [budgeted(bid(55 * M, None, &[(5, 0), (5, 0)]), 50 * M)];
        assert_eq!(run(100, 10 * M, &bids).1, vec![vec![5, 0]]);
        let asked = demand_at_price(
            Currency::from_micro_units(10 * M),
            &bids,
            Currency::from_micro_units(26 * M),
        );
        assert_eq!(asked, Ok(1));
    }

    fn within(mut bid: LadderBid, dearest: &[i128]) -> LadderBid {
        bid.dearest = dearest
            .iter()
            .map(|&most| Some(Currency::from_micro_units(most)))
            .collect();
        bid
    }

    #[test]
    fn a_shops_last_units_cost_no_more_than_one_household_has_for_the_good() {
        // A million households ask forty units each at 10, and the shop has three left.
        let asked = 40_000_000;
        let open = budgeted(bid(1_000_000_000 * M, None, &[(asked, 0)]), 400_000_000 * M);
        let limited = within(open.clone(), &[400 * M]);
        assert_eq!(run(3, 10 * M, &[limited]), (400 * M, vec![vec![3]], asked));
        // Without the limit the three take the million households' whole budget.
        assert!(run(3, 10 * M, &[open]).0 > 100_000_000 * M);
    }

    #[test]
    fn a_limit_does_not_touch_a_shortage_that_the_budgets_settle_below_it() {
        // Ten times as many units asked as there are: ten times the price, far under the limit of forty.
        let open = budgeted(bid(1_000_000 * M, None, &[(4_000, 0)]), 40_000 * M);
        let limited = within(open.clone(), &[400 * M]);
        let there = run(400, 10 * M, &[open]);
        assert!((99 * M..=100 * M).contains(&there.0), "{}", there.0);
        assert_eq!(run(400, 10 * M, &[limited]), there);
    }

    #[test]
    fn a_want_buys_on_where_a_need_has_stopped() {
        // The need stops at 40 and holds its 400; the comfort of the same product goes on to 80.
        let bids = [within(
            at_posted(
                budgeted(bid(10_000 * M, None, &[(40, 0), (40, 0)]), 400 * M),
                10 * M,
            ),
            &[40 * M, 80 * M],
        )];
        let quote = Currency::from_micro_units(10 * M);
        let asks = |p| demand_at_price(quote, &bids, Currency::from_micro_units(p));
        assert_eq!(asks(40 * M), Ok(10 + 20));
        assert_eq!(asks(40 * M + 1), Ok(19));
        assert_eq!(asks(80 * M), Ok(10));
        assert_eq!(asks(80 * M + 1), Ok(0));
        assert_eq!(run(2, 10 * M, &bids), (80 * M, vec![vec![0, 2]], 80));
    }

    #[test]
    fn a_bid_with_limits_asks_for_no_more_as_the_price_rises() {
        let quote = Currency::from_micro_units(10 * M);
        for budget in [None, Some(70 * M)] {
            let mut open = bid(997 * M, None, &[(7, 0), (5, 100 * M), (9, 300 * M)]);
            if let Some(budget) = budget {
                open = budgeted(open, budget);
            }
            let bids = [within(open, &[33 * M, 66 * M, 50 * M])];
            let mut last = u64::MAX;
            for price in (10 * M..100 * M).step_by(33_331) {
                let asked = demand_at_price(quote, &bids, Currency::from_micro_units(price))
                    .expect("the demand");
                assert!(asked <= last, "{asked} units at {price} after {last}");
                last = asked;
            }
            assert_eq!(last, 0);
        }
    }

    #[test]
    fn limits_that_are_not_one_for_each_rung_are_refused() {
        let bids = [within(bid(10 * M, None, &[(1, 0), (1, 0)]), &[M])];
        assert_eq!(
            clear_ladder_market(1, Currency::from_micro_units(M), &bids),
            Err(MaterialCircuitError::MarketClearingInvariant)
        );
    }

    #[test]
    fn a_budgeted_bid_asks_for_no_more_as_the_price_rises() {
        let bids = [budgeted(
            bid(997 * M, None, &[(7, 0), (5, 100 * M), (9, 300 * M)]),
            70 * M,
        )];
        let quote = Currency::from_micro_units(10 * M);
        let mut last = u64::MAX;
        for price in (10 * M..400 * M).step_by(333_331) {
            let asked = demand_at_price(quote, &bids, Currency::from_micro_units(price))
                .expect("the demand");
            assert!(asked <= last, "{asked} units at {price} after {last}");
            last = asked;
        }
        assert!(last < 21);
    }

    #[test]
    fn a_bid_with_a_budget_on_every_rung_asks_for_no_more_as_the_price_rises() {
        let quote = Currency::from_micro_units(10 * M);
        for purse in [120, 260, 997] {
            let rungs = [(7, 0), (5, 100 * M), (9, 200 * M)];
            let bids = [at_posted(
                budgeted(bid(purse * M, None, &rungs), 70 * M),
                10 * M,
            )];
            let mut last = u64::MAX;
            for price in (10 * M..400 * M).step_by(333_331) {
                let asked = demand_at_price(quote, &bids, Currency::from_micro_units(price))
                    .expect("the demand");
                assert!(asked <= last, "{asked} units at {price} after {last}");
                last = asked;
            }
        }
    }

    #[test]
    fn a_comfort_waits_for_the_money_its_needs_do_not_use() {
        let bids = [bid(100 * M, None, &[(5, 0), (5, 30 * M)])];
        assert_eq!(run(100, 10 * M, &bids), (10 * M, vec![vec![5, 2]], 7));
    }

    #[test]
    fn a_reserve_above_the_purse_bids_nothing() {
        let bids = [bid(100 * M, None, &[(5, 0), (5, 200 * M)])];
        assert_eq!(run(100, 10 * M, &bids), (10 * M, vec![vec![5, 0]], 5));
    }

    #[test]
    fn a_luxury_bids_after_its_comfort() {
        let bids = [bid(200 * M, None, &[(4, 0), (4, 40 * M), (10, 60 * M)])];
        assert_eq!(run(100, 10 * M, &bids), (10 * M, vec![vec![4, 4, 6]], 14));
    }

    #[test]
    fn a_comfort_outbids_a_poorer_need() {
        let bids = [
            bid(1_000 * M, None, &[(5, 0), (10, 0)]),
            bid(60 * M, None, &[(6, 0)]),
        ];
        assert_eq!(
            run(10, 10 * M, &bids),
            (90_909_091, vec![vec![5, 5], vec![0]], 21)
        );
    }

    #[test]
    fn a_short_market_drops_the_luxury_first() {
        let bids = [
            bid(200 * M, None, &[(4, 0), (4, 40 * M), (10, 60 * M)]),
            bid(90 * M, None, &[(6, 0)]),
        ];
        assert_eq!(
            run(12, 10 * M, &bids),
            (18_000_001, vec![vec![4, 4, 0], vec![4]], 20)
        );
    }

    #[test]
    fn a_step_fills_each_bids_rungs_in_order() {
        let bids = vec![bid(300 * M, None, &[(1, 0), (3, 0)]); 3];
        assert_eq!(
            run(7, 75 * M, &bids),
            (100 * M, vec![vec![1, 2], vec![1, 1], vec![1, 1]], 12)
        );
    }

    #[test]
    fn a_step_with_reserves() {
        let bids = vec![bid(1_000 * M, None, &[(2, 0), (2, 100 * M)]); 2];
        assert_eq!(
            run(5, 100 * M, &bids),
            (300 * M, vec![vec![2, 1], vec![2, 0]], 8)
        );
    }

    #[test]
    fn a_business_beside_a_household_ladder() {
        let bids = [
            bid(10_i128.pow(15), Some(245 * M), &[(100, 0)]),
            bid(5_000 * M, None, &[(20, 0), (30, 1_000 * M)]),
        ];
        assert_eq!(
            run(120, 100 * M, &bids),
            (190_476_191, vec![vec![100], vec![20, 0]], 140)
        );
    }

    /// A bid as `(wanted, purse, limit)`.
    type FlatBid = (u64, i128, Option<i128>);

    /// Every market of `clearing::rule`'s tests, as `(quote, bids as (wanted, purse, limit),
    /// every supply at which one of those tests pins a row)`. The pinned supplies are run beside
    /// the strided sweep, so that each row of that table is compared through the ladder.
    fn clearing_markets() -> Vec<(i128, Vec<FlatBid>, &'static [u64])> {
        const DEEP: i128 = 1_000_000_000_000_000;
        vec![
            (
                75 * M,
                vec![
                    (100, 7_500 * M, None),
                    (100, 11_250 * M, None),
                    (100, DEEP, None),
                ],
                &[300, 240, 150],
            ),
            (75 * M, vec![(4, 300 * M, None); 3], &[5]),
            (
                75 * M,
                vec![(100, 7_500 * M, None), (100, DEEP, None)],
                &[0],
            ),
            (
                100 * M,
                vec![
                    (100, DEEP, Some(106 * M)),
                    (100, DEEP, Some(245 * M)),
                    (50, 5_000 * M, None),
                ],
                &[120],
            ),
            (100 * M, vec![(100, DEEP, Some(40 * M)); 2], &[60]),
            (
                100 * M,
                vec![
                    (10, 1_000_000 * M, Some(100 * M)),
                    (10, 1_000_000 * M, Some(100 * M)),
                    (4, 400 * M, None),
                ],
                &[7],
            ),
            (
                100 * M,
                vec![
                    (10, 1_000_000 * M, Some(40 * M)),
                    (10, 1_000_000 * M, Some(150 * M)),
                ],
                &[4],
            ),
            (
                280 * M,
                vec![
                    (1000, 3_000 * M, None),
                    (1000, 9_000 * M, None),
                    (1000, 500 * M, None),
                ],
                &[1],
            ),
            (280 * M, vec![(1000, 9_000 * M, None)], &[10]),
            (
                280 * M,
                vec![(5, 0, None), (5, 1_400 * M, None), (5, 560 * M, None)],
                &[3],
            ),
            (
                280 * M,
                vec![
                    (456_528, 127_827_840_000_000, None),
                    (50_726, 56_813_120_000_000, None),
                    (173_993, 24_359_020_000_000, None),
                    (19_334, 16_240_560_000_000, None),
                ],
                &[400_000],
            ),
            (
                75 * M,
                vec![
                    (2_000_000, 10_i128.pow(27), None),
                    (2_000_000, 150_000_000_000_000, None),
                ],
                &[1_000_000],
            ),
        ]
    }

    #[test]
    fn a_one_rung_ladder_is_clear_market() {
        for (quote, bids, pinned) in clearing_markets() {
            let flat: Vec<MarketBid> = bids
                .iter()
                .map(|&(wanted, purse, limit)| MarketBid {
                    wanted,
                    purse: Currency::from_micro_units(purse),
                    limit: limit.map(Currency::from_micro_units),
                })
                .collect();
            let ladders: Vec<LadderBid> = bids
                .iter()
                .map(|&(wanted, purse, limit)| bid(purse, limit, &[(wanted, 0)]))
                .collect();
            let at_quote = clearing::clear_market(0, Currency::from_micro_units(quote), &flat)
                .expect("clears")
                .demand_at_quote;
            let swept =
                (0..=at_quote + 2).step_by(usize::try_from(at_quote / 40 + 1).expect("small"));
            for supply in swept.chain(pinned.iter().copied()) {
                let expected =
                    clearing::clear_market(supply, Currency::from_micro_units(quote), &flat)
                        .expect("clears");
                let (price, quantities, demand) = run(supply, quote, &ladders);
                assert_eq!(price, expected.price.micro_units(), "price at {supply}");
                let single: Vec<u64> = quantities.iter().map(|rungs| rungs[0]).collect();
                assert_eq!(single, expected.quantities, "quantities at {supply}");
                assert_eq!(demand, expected.demand_at_quote);
            }
        }
    }

    #[test]
    fn the_laws_hold_for_ladders() {
        let markets: [(i128, Vec<LadderBid>); 3] = [
            (
                10 * M,
                vec![
                    bid(200 * M, None, &[(4, 0), (4, 40 * M), (10, 60 * M)]),
                    bid(90 * M, None, &[(6, 0)]),
                ],
            ),
            (75 * M, vec![bid(300 * M, None, &[(1, 0), (3, 0)]); 3]),
            (
                100 * M,
                vec![
                    bid(10_i128.pow(15), Some(245 * M), &[(100, 0)]),
                    bid(5_000 * M, None, &[(20, 0), (30, 1_000 * M)]),
                ],
            ),
        ];
        for (quote, bids) in &markets {
            let at_quote = run(0, *quote, bids).2;
            let mut previous = None;
            for supply in 0..=at_quote + 2 {
                let (price, quantities, demand) = run(supply, *quote, bids);
                assert_eq!(demand, at_quote);
                let sold: u64 = quantities.iter().flatten().sum();
                assert_eq!(
                    sold,
                    supply.min(at_quote),
                    "all on offer is sold at {supply}"
                );
                assert!(price >= *quote);
                for (bid, rungs) in bids.iter().zip(&quantities) {
                    let mut taken = 0_u64;
                    for (k, (&got, rung)) in rungs.iter().zip(&bid.rungs).enumerate() {
                        assert!(got <= rung.wanted);
                        taken += got;
                        // The reserve law is read as: every rung that buys anything
                        // (k > 0 and got > 0) must have been paid for with its reserve.
                        if got > 0 {
                            assert!(
                                i128::from(taken) * price + rung.reserve.micro_units()
                                    <= bid.purse.micro_units(),
                                "rung {k} pays for itself at {supply}"
                            );
                            assert!(bid
                                .limit
                                .is_none_or(|l| l.micro_units().max(*quote) >= price));
                        }
                    }
                }
                if supply >= 2 {
                    assert!(
                        price <= previous.expect("set"),
                        "more supply never raises the price"
                    );
                }
                previous = Some(price);
            }
        }
    }

    #[test]
    fn a_bad_ladder_is_refused() {
        let refused = |quote: i128, bids: &[LadderBid]| {
            clear_ladder_market(5, Currency::from_micro_units(quote), bids)
        };
        let bad = Err(MaterialCircuitError::MarketClearingInvariant);
        assert_eq!(refused(0, &[bid(10, None, &[(1, 0)])]), bad);
        assert_eq!(refused(5, &[bid(-1, None, &[(1, 0)])]), bad);
        assert_eq!(refused(5, &[bid(10, None, &[(1, -1)])]), bad);
        assert_eq!(refused(5, &[bid(10, None, &[])]), bad);
        assert_eq!(
            refused(
                5,
                &[bid(100 * M, None, &[(1, 0), (1, 50 * M), (1, 10 * M)])]
            ),
            bad
        );
    }

    #[test]
    fn totals_add_each_bids_rungs() {
        let bids = [bid(200 * M, None, &[(4, 0), (4, 40 * M), (10, 60 * M)])];
        let outcome =
            clear_ladder_market(100, Currency::from_micro_units(10 * M), &bids).expect("clears");
        let totals = outcome.totals().expect("fits");
        assert_eq!(totals.quantities, vec![14]);
        assert_eq!(totals.price, outcome.price);
        assert_eq!(totals.demand_at_quote, 14);
    }
}
