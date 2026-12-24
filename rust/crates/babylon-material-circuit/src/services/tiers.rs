//! A stage's markets when households have wants: each household brings one bid per market, a rung
//! for its need and one for each want of the product, and the market prices the bids' totals.

use super::admission::{self, Request};
use super::{MaterialCircuitError, MaterialCircuitState, Result};
use crate::clearing::{self, BidRung, LadderBid, LimitIndex, MarketMoment, MarketTable};
use crate::custom::SharedCustom;
use crate::tiers::{HouseholdLists, ListRung};
use crate::valuation::CostClose;
use crate::{
    AccountId, CircuitAccounting, FinalDemandPrincipalId, GoodId, MaterialCatalog, OrderId, UnitId,
};
use babylon_kernel::currency::Currency;
use std::collections::BTreeMap;

/// One buyer of a market: its need request, if it has one, and its want requests in tier order.
pub(super) struct Buyer<'a> {
    key: OrderId,
    account: AccountId,
    need: Option<&'a Request>,
    wants: Vec<&'a Request>,
    first: &'a Request,
}

/// One order to fund: what the buyer could pay for at the posted price, and what it bought.
pub(super) struct Taken<'a> {
    pub(super) request: &'a Request,
    pub(super) requested: u64,
    pub(super) quantity: u64,
}

/// The price of a market and the orders its buyers fund, in booking order.
pub(super) struct Cleared<'a> {
    pub(super) price: Currency,
    pub(super) taken: Vec<Taken<'a>>,
}

/// A market's requests, one buyer each, in the order of the need's identity; an account that only
/// wants the product sorts by the identity its need would have.
pub(super) fn buyers<'a>(period: u64, members: &[&'a Request]) -> Vec<Buyer<'a>> {
    let mut by_account = BTreeMap::<AccountId, Vec<&'a Request>>::new();
    for request in members {
        by_account.entry(request.buyer).or_default().push(request);
    }
    let mut buyers: Vec<Buyer<'a>> = by_account
        .into_iter()
        .map(|(account, mut requests)| {
            requests.sort_by_key(|r| (r.tier.is_some(), r.tier, r.order_id));
            let first = requests[0];
            let need = requests.iter().copied().find(|r| r.tier.is_none());
            Buyer {
                key: need.map_or_else(
                    || {
                        admission::recurring_service_order_id(
                            period,
                            account,
                            first.provider,
                            first.good,
                            first.unit,
                        )
                    },
                    |r| r.order_id,
                ),
                account,
                need,
                wants: requests.into_iter().filter(|r| r.tier.is_some()).collect(),
                first,
            }
        })
        .collect();
    buyers.sort_by_key(|b| b.key);
    buyers
}

/// What a buyer's bid is, with the order each rung is bought under.
struct Seat {
    bid: LadderBid,
    orders: Vec<OrderId>,
}

/// A household's seat. `budget_at` is the provider's posted price where the policy gives each need a budget
/// (PER-378): the need's rung then spends at most the posted cost of what it asks. `wants_at` is that price where
/// the policy gives each want one (ADR389). `need_first` gives the units it buys to its need before its wants.
fn household_seat(
    books: (&HouseholdLists, &mut SharedCustom),
    buyer: &Buyer<'_>,
    cash: i128,
    (budget_at, wants_at, need_first): (Option<Currency>, Option<Currency>, bool),
) -> Result<Option<Seat>> {
    let (lists, custom) = books;
    let AccountId::Household(principal) = buyer.account else {
        return Ok(None);
    };
    let mut rungs: Vec<ListRung> = lists.rungs(
        principal,
        buyer.first.good,
        buyer.first.unit,
        buyer.first.provider,
        buyer.need.map_or(Ok(0), |r| admission::asked(custom, r))?,
    )?;
    // A product with several providers: this provider sees its part of the purse and of each reserve, and
    // what the household's earlier providers did not spend or hold (C6).
    let key = (principal, buyer.first.good, buyer.first.unit);
    let mut purse = Currency::from_micro_units(cash.max(0));
    if custom.is_shared(&key) {
        for rung in &mut rungs {
            rung.rung.reserve =
                custom.rung_reserve(&key, buyer.first.provider, rung.tier, rung.rung.reserve)?;
        }
        purse = custom.purse(&key, buyer.first.provider, purse)?;
    }
    let need_budget = match (budget_at, rungs.first()) {
        (Some(posted), Some(need)) => Some(clearing::budget::of_ask(need.rung.wanted, posted)?),
        _ => None,
    };
    Ok(Some(Seat {
        bid: LadderBid {
            rungs: rungs.iter().map(|r| r.rung).collect(),
            purse,
            limit: None,
            need_budget,
            wants_posted: wants_at,
            dearest: rungs.iter().map(|r| r.dearest).collect(),
            need_first,
        },
        orders: rungs.iter().map(|r| r.order_id).collect(),
    }))
}

fn business_seat(request: &Request, cash: i128, limit: Option<Currency>) -> Seat {
    Seat {
        bid: LadderBid {
            rungs: vec![BidRung {
                wanted: request.capped(request.requested),
                reserve: Currency::from_micro_units(0),
            }],
            purse: Currency::from_micro_units(
                cash.saturating_sub(request.floor.micro_units()).max(0),
            ),
            limit,
            need_budget: None,
            wants_posted: None,
            dearest: Vec::new(),
            need_first: false,
        },
        orders: vec![request.order_id],
    }
}

fn wanted(seat: &Seat) -> Result<u64> {
    seat.bid
        .rungs
        .iter()
        .try_fold(0_u64, |sum, r| sum.checked_add(r.wanted))
        .ok_or(MaterialCircuitError::Arithmetic)
}

/// What each rung of a bid could pay for at the posted price: the market at that price with
/// everything on offer.
fn at_posted(seat: &Seat, posted: Currency) -> Result<Vec<u64>> {
    if wanted(seat)? == 0 || seat.bid.purse.micro_units() <= 0 {
        return Ok(vec![0; seat.bid.rungs.len()]);
    }
    let mut outcome =
        clearing::clear_ladder_market(u64::MAX, posted, std::slice::from_ref(&seat.bid))?;
    outcome
        .quantities
        .pop()
        .ok_or(MaterialCircuitError::MarketClearingInvariant)
}

fn lookup(rows: &[(OrderId, u64)], order: OrderId) -> u64 {
    rows.iter()
        .find(|(id, _)| *id == order)
        .map_or(0, |(_, quantity)| *quantity)
}

/// The bid of one buyer at a market: a household's rungs, or a business's one rung and its limit.
fn seat_of(
    books: (
        &MaterialCatalog,
        &MaterialCircuitState,
        &CostClose,
        &LimitIndex,
    ),
    tables: (&HouseholdLists, &mut SharedCustom),
    buyer: &Buyer<'_>,
    pricing: (Currency, bool),
) -> Result<Seat> {
    let (catalog, state, costs, index) = books;
    let (posted, limited) = pricing;
    let CircuitAccounting::Monetary(e) = &state.accounting else {
        return Err(MaterialCircuitError::MonetaryInvariant);
    };
    let cash = e.book.cash(buyer.account)?.micro_units();
    let budgets = (
        clearing::budget::asked_for(catalog).then_some(posted),
        clearing::budget::asked_for_wants(catalog).then_some(posted),
        clearing::budget::hands_pay(catalog),
    );
    if let Some(seat) = household_seat(tables, buyer, cash, budgets)? {
        return Ok(seat);
    }
    let AccountId::Site(site) = buyer.account else {
        return Err(MaterialCircuitError::ServiceInvariant);
    };
    let request = buyer.need.ok_or(MaterialCircuitError::ServiceInvariant)?;
    // A business stops at its limit (P5); public provision has none. Only a seat that bids has one:
    // a seat that asks for nothing, or has no money, is never priced.
    let mut seat = business_seat(request, cash, None);
    if limited && wanted(&seat)? > 0 && seat.bid.purse.micro_units() > 0 {
        seat.bid.limit = Some(clearing::limit_price(
            catalog,
            index,
            state,
            costs,
            (site, request.good, request.unit),
            posted,
        )?);
    }
    Ok(seat)
}

/// Each seat's quantities per rung at the market's price, and the price. Records the market.
fn clear_seats(
    context: (&MaterialCircuitState, MarketMoment, &Request),
    seats: &[Seat],
    reachable: &[Vec<u64>],
    supply: Option<u64>,
    markets: &mut MarketTable,
) -> Result<(Currency, Vec<Vec<u64>>)> {
    let (state, moment, first) = context;
    let posted = admission::quote(state, first.provider, first.good, first.unit)?;
    let Some(supply) = supply else {
        return Ok((posted, reachable.to_vec()));
    };
    let bidding: Vec<usize> = (0..seats.len())
        .filter(|&i| wanted(&seats[i]).is_ok_and(|w| w > 0) && seats[i].bid.purse.micro_units() > 0)
        .collect();
    let bids: Vec<LadderBid> = bidding.iter().map(|&i| seats[i].bid.clone()).collect();
    let outcome = clearing::clear_ladder_market(supply, posted, &bids)?;
    markets.record(
        state.period,
        moment,
        (first.provider, first.good, first.unit),
        posted,
        supply,
        bids.len(),
        &outcome.totals()?,
        Vec::new(),
    )?;
    let mut quantities: Vec<Vec<u64>> = seats.iter().map(|s| vec![0; s.orders.len()]).collect();
    for (&i, got) in bidding.iter().zip(outcome.quantities) {
        quantities[i] = got;
    }
    Ok((outcome.price, quantities))
}

fn paired(orders: &[OrderId], quantities: &[u64]) -> Vec<(OrderId, u64)> {
    orders
        .iter()
        .copied()
        .zip(quantities.iter().copied())
        .collect()
}

/// What a market's buyers get, the price they pay and the orders they fund. A want that money
/// cannot reach at the posted price leaves no order.
pub(super) fn price_market<'a>(
    books: (
        &MaterialCatalog,
        &MaterialCircuitState,
        &CostClose,
        &LimitIndex,
    ),
    moment: MarketMoment,
    members: &[&'a Request],
    supply: Option<u64>,
    tables: (&mut MarketTable, &mut HouseholdLists, &mut SharedCustom),
) -> Result<Cleared<'a>> {
    let state = books.1;
    let (markets, lists, custom) = tables;
    let buyers = buyers(state.period, members);
    let first = buyers
        .first()
        .map(|b| b.first)
        .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
    let posted = admission::quote(state, first.provider, first.good, first.unit)?;
    let seats = buyers
        .iter()
        .map(|buyer| {
            seat_of(
                books,
                (&*lists, &mut *custom),
                buyer,
                (posted, supply.is_some()),
            )
        })
        .collect::<Result<Vec<_>>>()?;
    let reachable = seats
        .iter()
        .map(|seat| at_posted(seat, posted))
        .collect::<Result<Vec<_>>>()?;
    let (price, quantities) =
        clear_seats((state, moment, first), &seats, &reachable, supply, markets)?;
    let mut taken = vec![];
    for (i, buyer) in buyers.iter().enumerate() {
        let bought = paired(&seats[i].orders, &quantities[i]);
        let could = paired(&seats[i].orders, &reachable[i]);
        if let AccountId::Household(principal) = buyer.account {
            lists.settle(
                principal,
                buyer.first.good,
                buyer.first.unit,
                buyer.first.provider,
                &bought,
                price,
            )?;
        }
        if let Some(request) = buyer.need {
            taken.push(Taken {
                request,
                requested: admission::asked(custom, request)?,
                quantity: lookup(&bought, request.order_id),
            });
        }
        for request in &buyer.wants {
            let requested = lookup(&could, request.order_id);
            let quantity = lookup(&bought, request.order_id);
            if quantity > requested {
                return Err(MaterialCircuitError::MarketClearingInvariant);
            }
            if requested > 0 {
                taken.push(Taken {
                    request,
                    requested,
                    quantity,
                });
            }
        }
    }
    Ok(Cleared { price, taken })
}

/// What a stage market's buyers ask, and who among them would take units carried from an earlier provider.
pub(super) struct StageAsked {
    /// The units of every bidder's rungs: a buyer with something to buy and money to pay.
    pub(super) asks: u64,
    pub(super) takers: Vec<StageTaker>,
}

/// A household that the key's earlier providers left units for, with money to buy them.
pub(super) struct StageTaker {
    pub(super) principal: FinalDemandPrincipalId,
    pub(super) key: (FinalDemandPrincipalId, GoodId, UnitId),
    /// Units carried: the need, the comfort, the luxury. The need is 0 where the buyer has no need request.
    pub(super) carried: [u64; 3],
    /// The need request the carried need is added to.
    pub(super) need_order: Option<OrderId>,
}

/// What the buyers of a market ask as `price_market` would bid them, without pricing anything: a household
/// bids its rungs with its purse (peeked, so no purse is fixed), a business its request with its cash.
pub(super) fn market_asks(
    state: &MaterialCircuitState,
    members: &[&Request],
    tables: (&HouseholdLists, &SharedCustom),
) -> Result<StageAsked> {
    let (lists, custom) = tables;
    let CircuitAccounting::Monetary(e) = &state.accounting else {
        return Err(MaterialCircuitError::MonetaryInvariant);
    };
    let mut asked = StageAsked {
        asks: 0,
        takers: vec![],
    };
    for buyer in buyers(state.period, members) {
        let cash = e.book.cash(buyer.account)?.micro_units();
        let need = buyer.need.map_or(Ok(0), |r| admission::asked(custom, r))?;
        let (wanted, purse, key) = if let AccountId::Household(principal) = buyer.account {
            let key = (principal, buyer.first.good, buyer.first.unit);
            let live = Currency::from_micro_units(cash.max(0));
            let purse = if custom.is_shared(&key) {
                custom.purse_peek(&key, buyer.first.provider, live)?
            } else {
                live
            };
            let wanted = if lists.is_empty() {
                need
            } else {
                lists
                    .rungs(principal, key.1, key.2, buyer.first.provider, need)?
                    .iter()
                    .try_fold(0_u64, |sum, r| sum.checked_add(r.rung.wanted))
                    .ok_or(MaterialCircuitError::Arithmetic)?
            };
            (wanted, purse, Some((principal, key)))
        } else {
            let request = buyer.need.ok_or(MaterialCircuitError::ServiceInvariant)?;
            let money = cash.saturating_sub(request.floor.micro_units()).max(0);
            (
                request.capped(request.requested),
                Currency::from_micro_units(money),
                None,
            )
        };
        if wanted > 0 && purse.micro_units() > 0 {
            asked.asks = asked
                .asks
                .checked_add(wanted)
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
        let Some((principal, key)) = key else {
            continue;
        };
        if let Some(carry) = custom.carried(&key).filter(|c| c.has_units()) {
            if purse.micro_units() > 0 {
                let mut carried = carry.units();
                if buyer.need.is_none() {
                    carried[0] = 0;
                }
                asked.takers.push(StageTaker {
                    principal,
                    key,
                    carried,
                    need_order: buyer.need.map(|r| r.order_id),
                });
            }
        }
    }
    Ok(asked)
}

/// What a market's buyers could fund at the posted price, each spending from its scratch cash and
/// closing the items it buys in a scratch list. Returns the quantity.
pub(super) fn fund_market(
    state: &MaterialCircuitState,
    members: &[&Request],
    scratch: &mut BTreeMap<AccountId, i128>,
    tables: (&mut HouseholdLists, &mut SharedCustom),
) -> Result<u64> {
    let (lists, custom) = tables;
    let CircuitAccounting::Monetary(e) = &state.accounting else {
        return Ok(0);
    };
    let buyers = buyers(state.period, members);
    let first = buyers
        .first()
        .map(|b| b.first)
        .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
    let posted = admission::quote(state, first.provider, first.good, first.unit)?;
    let mut total = 0_u64;
    for buyer in &buyers {
        let cash = match scratch.get(&buyer.account) {
            Some(&cash) => cash,
            None => e.book.cash(buyer.account)?.micro_units(),
        };
        // At the posted price a budget is the cost of what is asked, so it bounds nothing here.
        let seat = if let Some(seat) =
            household_seat((&*lists, &mut *custom), buyer, cash, (None, None, false))?
        {
            seat
        } else {
            business_seat(
                buyer.need.ok_or(MaterialCircuitError::ServiceInvariant)?,
                cash,
                None,
            )
        };
        let got = at_posted(&seat, posted)?;
        let bought: u64 = got
            .iter()
            .try_fold(0_u64, |sum, &q| sum.checked_add(q))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        scratch.insert(
            buyer.account,
            cash.saturating_sub(posted.micro_units().saturating_mul(i128::from(bought))),
        );
        if let AccountId::Household(principal) = buyer.account {
            let rows: Vec<(OrderId, u64)> = seat.orders.iter().copied().zip(got).collect();
            lists.settle(
                principal,
                buyer.first.good,
                buyer.first.unit,
                buyer.first.provider,
                &rows,
                posted,
            )?;
        }
        total = total
            .checked_add(bought)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clearing::limit_fixture;

    /// Site 7 buys good 1 and makes good 9; the price of good 9 is so high that no limit for good 1
    /// can be computed.
    fn unlimited_world() -> (MaterialCatalog, MaterialCircuitState) {
        let (catalog, mut recurring) = limit_fixture::world();
        for offer in &mut recurring.offers {
            if offer.good_id == limit_fixture::good(9) {
                offer.unit_price = Currency::from_micro_units(i128::MAX / 2);
            }
        }
        (catalog, limit_fixture::state_of(recurring))
    }

    fn request(requested: u64) -> Request {
        Request {
            order_id: OrderId::from_bytes([3; 32]),
            buyer: AccountId::Site(limit_fixture::site(7)),
            provider: limit_fixture::site(5),
            good: limit_fixture::good(1),
            unit: limit_fixture::units(),
            requested,
            floor: Currency::from_micro_units(0),
            tier: None,
            most: None,
            one_household: None,
        }
    }

    fn seat(requested: u64) -> Result<Seat> {
        let (catalog, state) = unlimited_world();
        let costs = CostClose::new(&state, &catalog);
        let index = LimitIndex::of_state(&catalog, &state)?;
        let request = request(requested);
        let buyer = Buyer {
            key: request.order_id,
            account: request.buyer,
            need: Some(&request),
            wants: vec![],
            first: &request,
        };
        let posted = Currency::from_micro_units(50_000_000);
        seat_of(
            (&catalog, &state, &costs, &index),
            (&HouseholdLists::default(), &mut SharedCustom::default()),
            &buyer,
            (posted, true),
        )
    }

    #[test]
    fn a_seat_that_asks_for_nothing_needs_no_limit() {
        let seat = seat(0).expect("a seat that bids for nothing is not refused");
        assert_eq!(seat.bid.limit, None);
    }

    #[test]
    fn a_seat_that_bids_still_needs_its_limit() {
        assert!(matches!(seat(4), Err(MaterialCircuitError::Arithmetic)));
    }
}
