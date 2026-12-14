//! Reconcile physical identities and per-account net assets without recapture.
use super::Result;
use crate::DebtBook;
use crate::MaterialCatalog;
use crate::{AccountId, CircuitAccounting, MaterialCircuitError, MaterialCircuitState};
use babylon_kernel::currency::Currency;
use std::collections::BTreeMap;

pub(crate) fn validate(catalog: &MaterialCatalog, state: &MaterialCircuitState) -> Result<()> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Ok(());
    };
    let costs = &economy.costs;
    let mut quantities: BTreeMap<_, _> = state
        .inventory
        .iter()
        .map(|r| {
            (
                (AccountId::Site(r.site_id), r.good_id, r.unit_id),
                r.quantity,
            )
        })
        .collect();
    if let Some(recurring) = &economy.recurring {
        for row in &recurring.household_stocks {
            quantities.insert(
                (
                    AccountId::Household(row.principal_id),
                    row.good_id,
                    row.unit_id,
                ),
                row.quantity,
            );
        }
    }
    if !quantities.keys().eq(costs.stocks.keys()) {
        return Err(MaterialCircuitError::ValuationInvariant);
    }
    for (key, quantity) in quantities {
        if quantity == 0 && costs.stocks[&key].micro_units() != 0 {
            return Err(MaterialCircuitError::ValuationInvariant);
        }
    }
    if costs.freight.len() != state.freight.len() + economy.aid.freight.len() {
        return Err(MaterialCircuitError::ValuationInvariant);
    }
    for lot in &state.freight {
        let &(owner, cost) = costs
            .freight
            .get(&lot.lot_id)
            .ok_or(MaterialCircuitError::ValuationInvariant)?;
        if owner != AccountId::Site(lot.source_site_id)
            || (lot.quantity == 0 && cost.micro_units() != 0)
        {
            return Err(MaterialCircuitError::ValuationInvariant);
        }
    }
    for lot in &economy.aid.freight {
        let &(owner, cost) = costs
            .freight
            .get(&lot.lot_id)
            .ok_or(MaterialCircuitError::ValuationInvariant)?;
        if owner != AccountId::Household(lot.donor) || lot.quantity == 0 || cost.micro_units() < 0 {
            return Err(MaterialCircuitError::ValuationInvariant);
        }
    }
    super::equipment::validate_assets(catalog, state, costs)?;
    let mut net_assets = costs.net_assets(&economy.book)?;
    // An advance on equipment not yet delivered is its buyer's asset and its maker's debt (PER-379).
    for (buyer, maker, advance) in crate::equipment::advance::outstanding(state)? {
        for (account, value) in [
            (buyer, advance),
            (maker, super::sub(super::zero(), advance)?),
        ] {
            let total = net_assets
                .get_mut(&account)
                .ok_or(MaterialCircuitError::ValuationInvariant)?;
            *total = super::add(*total, value)?;
        }
    }
    // A bill between businesses is its maker's asset and its buyer's debt (PER-393).
    for bill in &economy.financial.bills {
        let owed = super::add(bill.due, bill.overdue)?;
        for (account, value) in [
            (AccountId::Site(bill.creditor), owed),
            (
                AccountId::Site(bill.debtor),
                super::sub(super::zero(), owed)?,
            ),
        ] {
            let total = net_assets
                .get_mut(&account)
                .ok_or(MaterialCircuitError::ValuationInvariant)?;
            *total = super::add(*total, value)?;
        }
    }
    add_public_debt(&mut net_assets, &economy.financial.debt_books)?;
    for (account, assets) in net_assets {
        let row = &costs.accounts[&account];
        if assets
            != super::add(
                super::add(row.opening_capital, row.contributed_capital)?,
                row.retained_earnings,
            )?
        {
            return Err(MaterialCircuitError::ValuationInvariant);
        }
    }
    Ok(())
}

/// A public account's bond is its holder's asset and the account's debt (ADR362).
fn add_public_debt(
    net_assets: &mut BTreeMap<AccountId, Currency>,
    books: &[DebtBook],
) -> Result<()> {
    for debt in books {
        for claim in &debt.claims {
            let owed = super::add(super::add(claim.principal, claim.arrears)?, claim.due)?;
            for (account, value) in [
                (AccountId::Site(claim.holder), owed),
                (
                    AccountId::Public(debt.account),
                    super::sub(super::zero(), owed)?,
                ),
            ] {
                let total = net_assets
                    .get_mut(&account)
                    .ok_or(MaterialCircuitError::ValuationInvariant)?;
                *total = super::add(*total, value)?;
            }
        }
    }
    Ok(())
}
