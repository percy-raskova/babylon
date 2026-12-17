//! A budget for each need (PER-378).
//!
//! A market policy that sets `households_budget_each_need` lets a household's bid for a need spend at most the
//! posted cost of what it asks in that market: the quantity at the seller's posted price. The bid has no limit
//! price, so in a short market the price still rises to where what the buyers can pay for equals the offer;
//! but a household's need there takes the same money for fewer units, and the money of its other needs is
//! not touched. Every number is whole.

use crate::{MaterialCatalog, MaterialCircuitError};
use babylon_kernel::currency::Currency;

/// Whether the catalog's market policy asks for a budget for each need.
pub(crate) fn asked_for(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.households_budget_each_need)
}

/// The posted cost of `wanted` units at `quote`.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(crate) fn of_need(wanted: u64, quote: Currency) -> Result<Currency, MaterialCircuitError> {
    quote
        .micro_units()
        .checked_mul(i128::from(wanted))
        .map(Currency::from_micro_units)
        .ok_or(MaterialCircuitError::Arithmetic)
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
            .min(of_need(wanted, quote)?.micro_units()),
    ))
}

#[cfg(test)]
mod tests {
    use super::{of_need, purse_of_need};
    use babylon_kernel::currency::Currency;

    fn money(micros: i128) -> Currency {
        Currency::from_micro_units(micros)
    }

    #[test]
    fn the_purse_of_a_need_is_its_posted_cost_or_the_cash_where_that_is_less() {
        assert_eq!(of_need(4, money(5)), Ok(money(20)));
        assert_eq!(purse_of_need(true, money(100), 4, money(5)), Ok(money(20)));
        assert_eq!(purse_of_need(true, money(12), 4, money(5)), Ok(money(12)));
        assert_eq!(
            purse_of_need(false, money(100), 4, money(5)),
            Ok(money(100))
        );
    }
}
