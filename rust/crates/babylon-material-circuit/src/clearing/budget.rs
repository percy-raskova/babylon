//! A budget for each need (PER-378), and one for each want (ADR389).
//!
//! A market policy that sets `households_budget_each_need` lets a household's bid for a need spend at most the
//! posted cost of what it asks in that market: the quantity at the seller's posted price. The bid has no limit
//! price, so in a short market the price still rises to where what the buyers can pay for equals the offer;
//! but a household's need there takes the same money for fewer units, and the money of its other needs is
//! not touched. A policy that also sets `households_budget_each_want` gives each want a budget too, out of the
//! money its reserve leaves: the posted cost of what it asks at the posted price, growing as the square root of
//! the price, to twice that at four times the posted price and beyond. So a want still outbids a need where
//! there is little, and a market a little short takes little more. Every number is whole.

use crate::{MaterialCatalog, MaterialCircuitError};
use babylon_kernel::currency::Currency;

/// Whether the catalog's market policy asks for a budget for each need.
pub(crate) fn asked_for(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.households_budget_each_need)
}

/// Whether the catalog's market policy asks for a budget for each want.
pub(crate) fn asked_for_wants(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.households_budget_each_want)
}

/// The posted cost of `wanted` units at `quote`.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(crate) fn of_ask(wanted: u64, quote: Currency) -> Result<Currency, MaterialCircuitError> {
    quote
        .micro_units()
        .checked_mul(i128::from(wanted))
        .map(Currency::from_micro_units)
        .ok_or(MaterialCircuitError::Arithmetic)
}

/// The most a want spends for `wanted` units at the price `p`, in micro-units: the geometric mean of what they cost
/// at the posted price and at `p`, and no more than twice what they cost at the posted price. The root is of one
/// whole product, so what it buys at `p` is the whole part of a number that falls as `p` rises.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn of_want(wanted: u64, posted: i128, p: i128) -> Result<i128, MaterialCircuitError> {
    let cost = posted
        .checked_mul(i128::from(wanted))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let twice = cost
        .checked_mul(2)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    // Past four times the posted price the mean is over twice the cost. A cost whose square does not fit is above
    // nine million million dollars, more than any purse: its budget bounds nothing at any price.
    if p >= posted.saturating_mul(4) || twice.checked_mul(twice).is_none() {
        return Ok(twice);
    }
    let at_price = i128::from(wanted) * p;
    Ok((cost * at_price).isqrt())
}

/// The purse of a bid for a need alone: `purse`, or the posted cost of the need where the policy asks and that
/// is less.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(crate) fn purse_of_need(
    asked: bool,
    purse: Currency,
    wanted: u64,
    quote: Currency,
) -> Result<Currency, MaterialCircuitError> {
    if !asked {
        return Ok(purse);
    }
    Ok(Currency::from_micro_units(
        purse
            .micro_units()
            .min(of_ask(wanted, quote)?.micro_units()),
    ))
}

#[cfg(test)]
mod tests {
    use super::{of_ask, purse_of_need};
    use babylon_kernel::currency::Currency;

    fn money(micros: i128) -> Currency {
        Currency::from_micro_units(micros)
    }

    #[test]
    fn a_want_spends_its_posted_cost_at_the_posted_price_and_twice_it_at_most() {
        let spends = |p| super::of_want(6, 25, p);
        assert_eq!(spends(25), Ok(150));
        assert_eq!(spends(36), Ok(180));
        assert_eq!(spends(100), Ok(300));
        assert_eq!(spends(1_000_000), Ok(300));
        assert_eq!(spends(i128::MAX), Ok(300));
        // A cost that no purse holds has no root to take.
        let huge = super::of_want(u64::MAX, 1_000_000, 1_500_000);
        assert_eq!(huge, Ok(2_000_000 * i128::from(u64::MAX)));
    }

    #[test]
    fn what_a_want_buys_never_rises_with_the_price() {
        for (wanted, posted) in [(39_276_499_001, 9_147), (3_000_017, 211), (7, 4_000_000)] {
            let buys = |p| super::of_want(wanted, posted, p).expect("a budget") / p;
            let mut last = i128::from(wanted);
            for p in posted..posted + 60_000 {
                let units = buys(p);
                assert!(units <= last, "{units} at {p} after {last}");
                last = units;
            }
        }
    }

    #[test]
    fn the_purse_of_a_need_is_its_posted_cost_or_the_cash_where_that_is_less() {
        assert_eq!(of_ask(4, money(5)), Ok(money(20)));
        assert_eq!(purse_of_need(true, money(100), 4, money(5)), Ok(money(20)));
        assert_eq!(purse_of_need(true, money(12), 4, money(5)), Ok(money(12)));
        assert_eq!(
            purse_of_need(false, money(100), 4, money(5)),
            Ok(money(100))
        );
    }
}
