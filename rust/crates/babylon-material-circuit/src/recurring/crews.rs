//! The money a workplace opens its next period on (ADR383): its crew's wages and the services the crew takes.
//!
//! A workplace pays its people and its services as a period opens and buys its goods at the close. Its captured cash
//! floors are the opening's payroll in the opening's dollars. Where the market policy takes the payout cap away, what
//! it holds back follows its crew and the wages of the day: before it restocks, the money of the crew it has, or the
//! crew's part of a cash that does not pay crew and goods; and before it pays its owners, the money of the crew that
//! was asked of it where that is more.

use std::collections::BTreeMap;
use std::result::Result as StdResult;

use crate::equipment::need;
use crate::financial::follow;
use crate::{
    AccountId, CircuitAccounting, MaterialCatalog, MaterialCircuitError, MaterialCircuitState,
};
use crate::{ReplenishmentPolicy, SiteId, UnitId};
use babylon_kernel::currency::Currency;

type Result<T> = StdResult<T, MaterialCircuitError>;

/// The parts a share of cash is counted in.
const MILLION: i128 = 1_000_000;

/// Whether the catalog's workplaces hold the money of their crews back (ADR383).
pub(crate) fn asked_for(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.payouts_without_period_cap)
}

/// The wages of `hours` in the state's period, by workplace.
///
/// # Errors
/// `Arithmetic` for a sum that does not fit.
pub(crate) fn wage_bills(
    state: &MaterialCircuitState,
    hours: &BTreeMap<(SiteId, UnitId), u64>,
) -> Result<BTreeMap<SiteId, i128>> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Ok(BTreeMap::new());
    };
    let wages = super::spare_money::wages(economy, state.period)?;
    let mut bills = BTreeMap::new();
    for (&(site, unit), &asked) in hours {
        let wage = wages.get(&(site, unit)).copied().unwrap_or(0);
        let cost = i128::from(asked)
            .checked_mul(wage)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        add(&mut bills, site, cost)?;
    }
    Ok(bills)
}

/// The money of the crew each workplace has: the wages of the hours it planned for the period and the price of the
/// services its standing plan takes; for a workplace whose need a public grant covers, the money it plans its next
/// crew on (ADR384).
///
/// # Errors
/// What the reading of the plans refuses; `Arithmetic` for a sum that does not fit.
pub(crate) fn standing(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<BTreeMap<SiteId, i128>> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Ok(BTreeMap::new());
    };
    let Some(recurring) = economy.recurring.as_deref() else {
        return Ok(BTreeMap::new());
    };
    let hours = recurring
        .attendance
        .iter()
        .filter(|row| row.period == state.period)
        .map(|row| ((row.site_id, row.unit_id), row.planned_hours))
        .collect();
    let mut money = wage_bills(state, &hours)?;
    for (site, services) in need::of_services(catalog, state)? {
        add(&mut money, site, services)?;
    }
    for (site, crew) in follow::crew_money(catalog, state)? {
        money.insert(site, crew.kept().micro_units());
    }
    Ok(money)
}

/// Raises the cash floor of each restocking row to what its buyer holds back for its crew. `goods` is what the goods
/// that each buyer lacks cost.
///
/// # Errors
/// As `standing`; what the book refuses.
pub(super) fn hold_back(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    goods: &BTreeMap<SiteId, i128>,
    policies: &mut [ReplenishmentPolicy],
) -> Result<()> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Ok(());
    };
    let crews = standing(catalog, state)?;
    for policy in policies {
        let site = policy.buyer_site_id;
        let crew = crews.get(&site).copied().unwrap_or(0);
        let wanted = goods.get(&site).copied().unwrap_or(0);
        let cash = economy.book.cash(AccountId::Site(site))?.micro_units();
        let held = held_for(crew, wanted, cash)?;
        policy.cash_floor = policy.cash_floor.max(Currency::from_micro_units(held));
    }
    Ok(())
}

/// What a buyer holds back for its crew before it restocks: all its crew costs, or where its cash does not pay the
/// crew and the goods, the crew's part of the cash, in parts per million rounded down. A crew without goods stands
/// idle as goods without a crew do.
fn held_for(crew: i128, goods: i128, cash: i128) -> Result<i128> {
    let both = crew
        .checked_add(goods)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    if cash >= both || both == 0 {
        return Ok(crew);
    }
    let part = cash
        .max(0)
        .checked_mul(MILLION)
        .ok_or(MaterialCircuitError::Arithmetic)?
        / both;
    crew.checked_mul(part)
        .map(|share| share / MILLION)
        .ok_or(MaterialCircuitError::Arithmetic)
}

fn add(rows: &mut BTreeMap<SiteId, i128>, site: SiteId, amount: i128) -> Result<()> {
    let row = rows.entry(site).or_insert(0);
    *row = row
        .checked_add(amount)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::held_for;

    #[test]
    fn a_buyer_that_can_pay_both_holds_all_its_crew_costs() {
        assert_eq!(held_for(70, 30, 100), Ok(70));
        assert_eq!(held_for(70, 0, 200), Ok(70));
        assert_eq!(held_for(0, 0, 0), Ok(0));
    }

    #[test]
    fn a_short_buyer_shares_its_cash_between_its_crew_and_its_goods() {
        // Half of what both cost: half of the crew and half of the goods.
        assert_eq!(held_for(70, 30, 50), Ok(35));
        assert_eq!(held_for(70, 30, 0), Ok(0));
        assert_eq!(held_for(70, 30, -5), Ok(0));
        assert_eq!(held_for(1, 2, 1), Ok(0));
    }
}
