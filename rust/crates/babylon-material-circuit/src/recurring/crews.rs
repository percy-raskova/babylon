//! The money a workplace opens its next period on (ADR383): its crew's wages and the services the crew takes.
//!
//! A workplace pays its people and its services as a period opens. Its captured cash floor is the opening's payroll in
//! the opening's dollars. Where the market policy takes the payout cap away, what it holds back before it pays its
//! owners follows its crew and the wages of the day instead: the money of the crew it has, or of the crew that was
//! asked of it where that is more.

use std::collections::BTreeMap;
use std::result::Result as StdResult;

use crate::equipment::need;
use crate::financial::follow;
use crate::{
    CircuitAccounting, MaterialCatalog, MaterialCircuitError, MaterialCircuitState, SiteId, UnitId,
};

type Result<T> = StdResult<T, MaterialCircuitError>;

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

fn add(rows: &mut BTreeMap<SiteId, i128>, site: SiteId, amount: i128) -> Result<()> {
    let row = rows.entry(site).or_insert(0);
    *row = row
        .checked_add(amount)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(())
}
