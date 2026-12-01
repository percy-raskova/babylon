//! What each household opens with, where the side file says so (Task 20 of the shared custom plan, R23): a going
//! period's money in place of the carving's two periods of needs.
//!
//! Whole numbers only: a row's money is a count of millionths of a dollar, taken as written.
use super::{Builder, NationalOpeningError, Result};
use babylon_graph::stable_element::StableElementKey;
use babylon_kernel::currency::Currency;
use std::collections::BTreeMap;

/// The local name of a household's subject key: the name a cash row gives it.
fn name(subject: &StableElementKey) -> Option<&str> {
    match subject {
        StableElementKey::Node { local_name, .. } => Some(local_name.as_str()),
        _ => None,
    }
}

/// Sets every household account's opening money to its row of the side file; with no cash row nothing moves.
/// Called after every household, aid child and claimant exists and after the aid seed is taken, so the row is what
/// the household opens with. The aid organizations' own seed is not touched.
///
/// # Errors
/// `MissingCash` for a household with no row, `UnknownCashHousehold` for a row no household has, `CashTwice` for a name given twice, `Arithmetic` for
/// a row too large to hold as money.
pub(super) fn apply(builder: &mut Builder<'_>) -> Result<()> {
    let Some(rows) = builder
        .policy
        .opening_custom
        .as_ref()
        .map(|table| &table.cash)
        .filter(|rows| !rows.is_empty())
    else {
        return Ok(());
    };
    let mut micros: BTreeMap<&str, u64> = BTreeMap::new();
    for row in rows {
        if micros.insert(row.household.as_str(), row.micros).is_some() {
            return Err(NationalOpeningError::CashTwice(row.household.clone()));
        }
    }
    let mut taken = Vec::with_capacity(micros.len());
    for household in &mut builder.opening.households {
        let local = name(&household.subject)
            .ok_or(NationalOpeningError::Identity)?
            .to_owned();
        let row = micros
            .get(local.as_str())
            .ok_or_else(|| NationalOpeningError::MissingCash(local.clone()))?;
        household.opening_cash = Currency::from_micro_units(i128::from(*row));
        taken.push(local);
    }
    for (household, _) in micros {
        if !taken.iter().any(|local| local == household) {
            return Err(NationalOpeningError::UnknownCashHousehold(
                household.to_owned(),
            ));
        }
    }
    Ok(())
}
