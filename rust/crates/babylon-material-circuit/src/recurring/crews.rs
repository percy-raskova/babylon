//! The money a workplace opens its next period on (ADR383): its crew's wages and the services the crew takes.
//!
//! A workplace pays its people and its services as a period opens and buys its goods at the close. Its captured cash
//! floors are the opening's payroll in the opening's dollars. Where the market policy takes the payout cap away, what
//! it holds back follows its crew and the wages of the day: before it restocks, the money of the crew it has, and
//! before it pays its owners, the money of the crew that was asked of it where that is more.

use std::collections::BTreeMap;
use std::result::Result as StdResult;

use crate::equipment::need;
use crate::financial::follow;
use crate::{CircuitAccounting, MaterialCatalog, MaterialCircuitError, MaterialCircuitState};
use crate::{ReplenishmentPolicy, SiteId, UnitId};
use babylon_kernel::currency::Currency;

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

/// Raises the cash floor of each restocking row to the money of its buyer's crew, where the catalog asks for it: a
/// workplace restocks after its people and its services.
///
/// # Errors
/// As `standing`.
pub(super) fn hold_back(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    policies: &mut [ReplenishmentPolicy],
) -> Result<()> {
    if !asked_for(catalog) {
        return Ok(());
    }
    raise(&standing(catalog, state)?, policies);
    Ok(())
}

/// Raises each row's cash floor to its buyer's crew money; a row whose captured floor is more keeps it.
fn raise(crews: &BTreeMap<SiteId, i128>, policies: &mut [ReplenishmentPolicy]) {
    for policy in policies {
        let money = crews.get(&policy.buyer_site_id).copied().unwrap_or(0);
        policy.cash_floor = policy.cash_floor.max(Currency::from_micro_units(money));
    }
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
    use super::raise;
    use crate::{GoodId, ReplenishmentPolicy, SiteId, UnitId};
    use babylon_kernel::currency::Currency;
    use std::collections::BTreeMap;

    fn row(buyer: u8, floor: i128) -> ReplenishmentPolicy {
        ReplenishmentPolicy {
            buyer_site_id: SiteId::from_bytes([buyer; 32]),
            supplier_site_id: SiteId::from_bytes([9; 32]),
            good_id: GoodId::from_bytes([5; 32]),
            unit_id: UnitId::from_bytes([6; 32]),
            target_stock: 10,
            maximum_purchase: 10,
            cash_floor: Currency::from_micro_units(floor),
        }
    }

    #[test]
    fn a_restocking_row_is_held_to_the_money_of_its_buyers_crew() {
        let mut rows = vec![row(1, 40), row(1, 90), row(2, 40)];
        raise(
            &BTreeMap::from([(SiteId::from_bytes([1; 32]), 70)]),
            &mut rows,
        );
        let floors: Vec<_> = rows.iter().map(|r| r.cash_floor.micro_units()).collect();
        assert_eq!(floors, [70, 90, 40]);
    }
}
