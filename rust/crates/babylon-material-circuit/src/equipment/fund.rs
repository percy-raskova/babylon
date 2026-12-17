//! A fund for equipment before the owners are paid (PER-370, accumulation).
//!
//! A market policy that sets `equipment_fund_before_payout` lets each workplace decide, at the close and before
//! it pays its owners, what it keeps of the period's net income for machines: the least of that net income
//! where it is above zero, the price of the machines its standing plan asks beyond those it holds, has on
//! order and replaces, and its cash above the cash floor of its equipment policy. A workplace whose plan asks
//! for no more machines sets nothing aside. Losses carried do not enter: the fund reads the period's net
//! income and not the retained earnings. The fund is no account: it stays in the workplace's cash and
//! earnings. Under the policy the owners are paid of the period's net income less the fund, so what a close
//! kept is never paid out by a later one; and the equipment decision expands from the fund or from the
//! retained earnings after the owners' pay where those are more, so funds too small for a machine add up
//! until they reach one, and a period's loss takes from what was saved. Every number is whole.

use super::Result;
use crate::valuation::CostClose;
use crate::{AccountId, CircuitAccounting, MaterialCatalog, MaterialCircuitState};
use babylon_kernel::currency::Currency;

/// Whether the catalog's market policy asks for the fund.
pub(crate) fn asked_for(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.equipment_fund_before_payout)
}

/// The fund of one workplace: the least of its net income of the period, the price of the machines its plan
/// asks for and its cash above the floor; never under zero.
pub(crate) fn of(net_income: i128, machines: i128, cash: i128, floor: i128) -> i128 {
    net_income
        .min(machines)
        .min(cash.saturating_sub(floor))
        .max(0)
}

/// Every workplace sets its fund aside in the close's costs, where the market policy asks for it; else
/// nothing happens.
///
/// # Errors
/// What the reading of the plans' needs, the book and the costs refuse.
pub(crate) fn set_aside(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    costs: &mut CostClose,
) -> Result<()> {
    if !asked_for(catalog) {
        return Ok(());
    }
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Ok(());
    };
    for (site, (machines, floor)) in super::investment::plan_needs(catalog, state)? {
        let fund = of(
            costs.period_surplus(site)?.micro_units(),
            machines,
            economy.book.cash(AccountId::Site(site))?.micro_units(),
            floor.micro_units(),
        );
        if fund > 0 {
            costs.set_aside(site, Currency::from_micro_units(fund))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::of;

    #[test]
    fn the_fund_is_the_least_of_income_machines_and_cash_above_the_floor() {
        assert_eq!(of(100, 40, 500, 10), 40);
        assert_eq!(of(30, 40, 500, 10), 30);
        assert_eq!(of(100, 40, 25, 10), 15);
    }

    #[test]
    fn no_income_no_machine_asked_or_no_cash_above_the_floor_sets_nothing_aside() {
        assert_eq!(of(0, 40, 500, 10), 0);
        assert_eq!(of(-7, 40, 500, 10), 0);
        assert_eq!(of(100, 0, 500, 10), 0);
        assert_eq!(of(100, 40, 5, 10), 0);
    }
}
