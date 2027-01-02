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
//!
//! A market policy that also sets `equipment_fund_counts_savings` (ADR382) has a workplace set aside only what the
//! machines still lack: their price less what it held above its floor and its need of a period before the
//! period's income. Without it a workplace whose machines do not come, because its company buys none or no
//! maker has one, puts their price by again in every period and never pays it out. The machines are then all
//! those its plan runs and it does not hold, the worn out with the new: what wear puts by is what a machine once
//! cost, and where the price has risen since that buys fewer than wear out.

use std::collections::BTreeMap;

use super::Result;
use crate::financial::credit::Owing;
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

/// What the machines a plan asks for still cost a workplace that has saved: their price less the cash it held
/// above its floor and its need of a period before the period's income came in; never under zero.
pub(crate) fn lacking(
    machines: i128,
    (cash, income): (i128, i128),
    (floor, need): (i128, i128),
) -> i128 {
    let saved = cash
        .saturating_sub(income.max(0))
        .saturating_sub(floor)
        .saturating_sub(need)
        .max(0);
    machines.saturating_sub(saved).max(0)
}

/// The cash a workplace has saved over what it keeps for its machines, its floor and its need of a period; never under
/// zero.
fn idle(machines: i128, (cash, income): (i128, i128), (floor, need): (i128, i128)) -> i128 {
    cash.saturating_sub(income.max(0))
        .saturating_sub(floor)
        .saturating_sub(need)
        .saturating_sub(machines)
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
    let counts_savings = catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.equipment_fund_counts_savings);
    let needs = if counts_savings {
        super::need::kept_back(catalog, state)?
    } else {
        BTreeMap::new()
    };
    // What a workplace owes on bills is its makers' (ADR398): it saves none of it.
    let owing = Owing::of(&economy.financial.bills)?;
    for (site, plan) in super::investment::plan_needs(catalog, state, &costs.sold_for)? {
        let income = costs.period_surplus(site)?.micro_units();
        let cash = economy.book.cash(AccountId::Site(site))?.micro_units();
        let cash = owing.after_bills(site, cash);
        let floor = plan.floor.micro_units();
        let need = needs.get(&site).copied().unwrap_or(0);
        let machines = if counts_savings {
            lacking(plan.lacked, (cash, income), (floor, need))
        } else {
            plan.expansion
        };
        let fund = of(income, machines, cash, floor);
        if fund > 0 {
            costs.set_aside(site, Currency::from_micro_units(fund))?;
        }
        // The machines it lets go were paid for out of its sales as they wore out. That money goes back to its owners as
        // far as it would lie idle (ADR463).
        let kept = plan.lacked.saturating_add(plan.year);
        let released = idle(kept, (cash, income), (floor, need)).min(plan.let_go);
        if released > 0 {
            costs.release(site, Currency::from_micro_units(released))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{idle, lacking, of};

    #[test]
    fn the_fund_is_the_least_of_income_machines_and_cash_above_the_floor() {
        assert_eq!(of(100, 40, 500, 10), 40);
        assert_eq!(of(30, 40, 500, 10), 30);
        assert_eq!(of(100, 40, 25, 10), 15);
    }

    #[test]
    fn a_workplace_saves_only_what_its_machines_still_lack() {
        // Cash 500 with this period's 100 in it, floor 10 and need 90: 300 was saved before. Machines of 340 lack
        // 40, and machines of 250 lack nothing.
        assert_eq!(lacking(340, (500, 100), (10, 90)), 40);
        assert_eq!(lacking(250, (500, 100), (10, 90)), 0);
        // Nothing saved: the whole price. A loss is not taken out of the cash twice.
        assert_eq!(lacking(340, (150, 100), (10, 90)), 340);
        assert_eq!(lacking(340, (500, -20), (10, 90)), 0);
        assert_eq!(lacking(340, (300, -20), (10, 90)), 140);
    }

    #[test]
    fn money_is_idle_only_over_the_machines_the_floor_and_the_need() {
        // 300 was saved before this period's 100.
        assert_eq!(idle(250, (500, 100), (10, 90)), 50);
        assert_eq!(idle(340, (500, 100), (10, 90)), 0);
        assert_eq!(idle(0, (150, 100), (10, 90)), 0);
    }

    #[test]
    fn no_income_no_machine_asked_or_no_cash_above_the_floor_sets_nothing_aside() {
        assert_eq!(of(0, 40, 500, 10), 0);
        assert_eq!(of(-7, 40, 500, 10), 0);
        assert_eq!(of(100, 0, 500, 10), 0);
        assert_eq!(of(100, 40, 5, 10), 0);
    }
}
