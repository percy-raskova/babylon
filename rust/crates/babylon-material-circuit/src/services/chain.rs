//! Rule A5 (ADR314): plans through the chain. At the close each business orders what its new plan
//! needs of the services it buys, as far as its cash pays at the price posted in the period that
//! closed, and each service in the order of paying plans from those orders. The plans are made again
//! from the plans before until a pass changes nothing, a bounded number of times.

use super::Result;
use crate::recurring::firms::StockKey;
use crate::recurring::spare_money;
use crate::{MaterialCircuitError, SiteId};
use babylon_kernel::currency::Currency;
use std::collections::BTreeMap;

/// One more pass than there are service stages: the plans of the last stage are final after one
/// pass, those of each stage before it one pass later, and one more pass confirms the rest.
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "Task 4 calls them from the close")
)]
pub(crate) const CHAIN_PASSES: usize = 3;

/// What households could pay for at the posted price: what every buyer could, less the business
/// buyers' part.
///
/// # Errors
/// `ServiceInvariant` when the business part is larger.
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "Task 4 calls them from the close")
)]
pub(crate) fn households_part(payable: Option<u64>, business: u64) -> Result<u64> {
    payable
        .unwrap_or(0)
        .checked_sub(business)
        .ok_or(MaterialCircuitError::ServiceInvariant)
}

/// A placed service's plan for the next period: owed, households' part and business orders, or
/// what is funded for the next period if that is more.
///
/// # Errors
/// `Arithmetic` on overflow.
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "Task 4 calls them from the close")
)]
pub(crate) fn chained_plan(owed: u64, households: u64, orders: u64, future: u64) -> Result<u64> {
    owed.checked_add(households)
        .and_then(|sum| sum.checked_add(orders))
        .map(|wanted| wanted.max(future))
        .ok_or(MaterialCircuitError::Arithmetic)
}

/// One order a business places at the close for the next period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "Task 4 calls them from the close")
)]
pub(crate) struct ChainOrder {
    pub(crate) buyer: SiteId,
    /// The product's place in the order of paying.
    pub(crate) place: usize,
    pub(crate) provider: StockKey,
    /// What the buyer's new plan needs, capped by its policy.
    pub(crate) need: u64,
    /// The provider's price posted in the period that closed.
    pub(crate) price: Currency,
    pub(crate) floor: Currency,
}

/// What each provider is ordered, summed over its buyers, providers ordered above 0 only. A buyer's
/// cash pays its orders once, in the order (buyer, place, provider); each takes what the cash left
/// above its floor pays for at its price.
///
/// # Errors
/// `MonetaryInvariant` for a buyer missing from `cash` or a negative price; `Arithmetic` on overflow.
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "Task 4 calls them from the close")
)]
pub(crate) fn orders_from_purses(
    orders: &[ChainOrder],
    cash: &BTreeMap<SiteId, i128>,
) -> Result<BTreeMap<StockKey, u64>> {
    let mut sorted = orders.to_vec();
    sorted.sort_by_key(|order| (order.buyer, order.place, order.provider));
    let mut left = BTreeMap::<SiteId, i128>::new();
    let mut ordered = BTreeMap::<StockKey, u64>::new();
    for order in sorted {
        let purse = match left.get(&order.buyer) {
            Some(&purse) => purse,
            None => *cash
                .get(&order.buyer)
                .ok_or(MaterialCircuitError::MonetaryInvariant)?,
        };
        let price = order.price.micro_units();
        let spare = purse
            .checked_sub(order.floor.micro_units())
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let quantity = spare_money::affordable(order.need, price, spare)?;
        let spent = price
            .checked_mul(i128::from(quantity))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        left.insert(
            order.buyer,
            purse
                .checked_sub(spent)
                .ok_or(MaterialCircuitError::Arithmetic)?,
        );
        if quantity > 0 {
            let total = ordered.entry(order.provider).or_insert(0);
            *total = total
                .checked_add(quantity)
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
    }
    Ok(ordered)
}

/// Repeat `pass` from `first` until a pass returns what it was given, at most `bound` passes.
/// Returns the rested plans and the number of passes.
///
/// # Errors
/// `ServiceInvariant` when the plans have not rested at the bound; the first error of `pass`.
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "Task 4 calls them from the close")
)]
pub(crate) fn rest<P: PartialEq>(
    bound: usize,
    first: P,
    mut pass: impl FnMut(&P) -> Result<P>,
) -> Result<(P, usize)> {
    let mut plans = first;
    for made in 1..=bound {
        let next = pass(&plans)?;
        if next == plans {
            return Ok((next, made));
        }
        plans = next;
    }
    Err(MaterialCircuitError::ServiceInvariant)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GoodId, ServiceStage, UnitId};

    const DOLLAR: i128 = 1_000_000;

    fn site(byte: u8) -> SiteId {
        SiteId::from_bytes([byte; 32])
    }

    fn provider(byte: u8) -> StockKey {
        (
            site(byte),
            GoodId::from_bytes([7; 32]),
            UnitId::from_bytes([8; 32]),
        )
    }

    fn order(buyer: u8, place: usize, seller: u8, need: u64, price: i128) -> ChainOrder {
        ChainOrder {
            buyer: site(buyer),
            place,
            provider: provider(seller),
            need,
            price: Currency::from_micro_units(price * DOLLAR),
            floor: Currency::from_micro_units(0),
        }
    }

    fn cash(rows: &[(u8, i128)]) -> BTreeMap<SiteId, i128> {
        rows.iter()
            .map(|&(buyer, dollars)| (site(buyer), dollars * DOLLAR))
            .collect()
    }

    #[test]
    fn the_plan_is_owed_households_and_orders() {
        assert_eq!(chained_plan(2, 30, 50, 0), Ok(82));
        assert_eq!(chained_plan(2, 30, 50, 100), Ok(100));
        assert_eq!(
            chained_plan(u64::MAX, 1, 0, 0),
            Err(MaterialCircuitError::Arithmetic)
        );
    }

    #[test]
    fn households_part_is_payable_less_business() {
        assert_eq!(households_part(Some(80), 50), Ok(30));
        assert_eq!(households_part(Some(80), 0), Ok(80));
        assert_eq!(households_part(None, 0), Ok(0));
        assert_eq!(
            households_part(Some(10), 11),
            Err(MaterialCircuitError::ServiceInvariant)
        );
        assert_eq!(
            households_part(None, 1),
            Err(MaterialCircuitError::ServiceInvariant)
        );
    }

    #[test]
    fn a_buyer_orders_what_its_plan_needs_when_its_cash_pays() {
        let orders = orders_from_purses(&[order(1, 0, 9, 50, 12)], &cash(&[(1, 1_000)]));
        assert_eq!(orders, Ok(BTreeMap::from([(provider(9), 50)])));
    }

    #[test]
    fn a_buyer_orders_only_what_its_cash_pays() {
        let orders = orders_from_purses(&[order(1, 0, 9, 50, 12)], &cash(&[(1, 300)]));
        assert_eq!(orders, Ok(BTreeMap::from([(provider(9), 25)])));
        let mut floored = order(1, 0, 9, 50, 12);
        floored.floor = Currency::from_micro_units(60 * DOLLAR);
        let orders = orders_from_purses(&[floored], &cash(&[(1, 300)]));
        assert_eq!(orders, Ok(BTreeMap::from([(provider(9), 20)])));
    }

    #[test]
    fn one_purse_pays_a_buyers_orders_once() {
        let first = order(1, 0, 8, 10, 10);
        let second = order(1, 1, 9, 10, 10);
        let want = Ok(BTreeMap::from([(provider(8), 10), (provider(9), 5)]));
        let purse = cash(&[(1, 150)]);
        assert_eq!(orders_from_purses(&[first, second], &purse), want);
        assert_eq!(orders_from_purses(&[second, first], &purse), want);
    }

    #[test]
    fn two_buyers_of_one_provider_add() {
        let orders = orders_from_purses(
            &[order(1, 0, 9, 30, 12), order(2, 0, 9, 12, 12)],
            &cash(&[(1, 1_000), (2, 1_000)]),
        );
        assert_eq!(orders, Ok(BTreeMap::from([(provider(9), 42)])));
    }

    #[test]
    fn a_purse_at_or_below_its_floor_orders_nothing() {
        let asked = [order(1, 0, 9, 50, 12)];
        assert_eq!(
            orders_from_purses(&asked, &cash(&[(1, 0)])),
            Ok(BTreeMap::new())
        );
        assert_eq!(
            orders_from_purses(&asked, &cash(&[(1, -40)])),
            Ok(BTreeMap::new())
        );
        let mut floored = order(1, 0, 9, 50, 12);
        floored.floor = Currency::from_micro_units(60 * DOLLAR);
        assert_eq!(
            orders_from_purses(&[floored], &cash(&[(1, 60)])),
            Ok(BTreeMap::new())
        );
    }

    #[test]
    fn a_buyer_without_a_purse_is_refused() {
        assert_eq!(
            orders_from_purses(&[order(1, 0, 9, 50, 12)], &BTreeMap::new()),
            Err(MaterialCircuitError::MonetaryInvariant)
        );
    }

    #[test]
    fn a_free_service_is_ordered_in_full() {
        let free = [order(1, 0, 9, 7, 0)];
        assert_eq!(
            orders_from_purses(&free, &cash(&[(1, 1)])),
            Ok(BTreeMap::from([(provider(9), 7)]))
        );
        // The purse is read before the price.
        assert_eq!(
            orders_from_purses(&free, &cash(&[(1, 0)])),
            Ok(BTreeMap::new())
        );
    }

    #[test]
    fn rest_stops_when_a_pass_changes_nothing() {
        assert_eq!(rest(3, 5_u64, |plans| Ok(*plans)), Ok((5, 1)));
    }

    /// A chain of two stages: `first` plans 10 whatever it is given, and `second` plans one more
    /// than `first` planned in the pass before.
    fn two_stages(
        first: &'static str,
        second: &'static str,
    ) -> Result<(BTreeMap<&'static str, u64>, usize)> {
        rest(
            CHAIN_PASSES,
            BTreeMap::from([(first, 0_u64), (second, 0)]),
            |plans| Ok(BTreeMap::from([(first, 10), (second, plans[first] + 1)])),
        )
    }

    #[test]
    fn a_chain_of_two_stages_rests_in_three_passes() {
        assert_eq!(
            two_stages("a", "b"),
            Ok((BTreeMap::from([("a", 10), ("b", 11)]), 3))
        );
    }

    #[test]
    fn the_order_of_the_keys_does_not_change_the_rest() {
        // The dependent market sorts first.
        assert_eq!(
            two_stages("z", "b"),
            Ok((BTreeMap::from([("z", 10), ("b", 11)]), 3))
        );
    }

    #[test]
    fn plans_that_never_rest_are_refused_at_the_bound() {
        let mut calls = 0;
        let result = rest(CHAIN_PASSES, 0_u64, |plans| {
            calls += 1;
            Ok(1 - *plans)
        });
        assert_eq!(result, Err(MaterialCircuitError::ServiceInvariant));
        assert_eq!(calls, 3);
    }

    #[test]
    fn the_bound_counts_every_service_stage() {
        // No `_` arm: a new stage breaks the build until the bound is revisited.
        let counted = |stage: ServiceStage| match stage {
            ServiceStage::UtilityProvision | ServiceStage::LocalServiceProvision => 2_usize,
        };
        assert_eq!(counted(ServiceStage::UtilityProvision), 2);
        assert_eq!(CHAIN_PASSES, 2 + 1);
    }
}
