//! What each household opens with, where the side file says so (Task 20 of the shared custom plan, R23): a going
//! period's money in place of the carving's two periods of needs.
//!
//! Whole numbers only: a row's money is a count of millionths of a dollar, taken as written.
use super::{Builder, NationalOpeningError, Result};
use crate::economic_catalog::EconomicHouseholdSeed;
use crate::national_household_allocation::HouseholdBudgetKey;
use babylon_graph::stable_element::StableElementKey;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::FinalDemandPrincipalId;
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
    let mut owners_abroad = vec![];
    for (index, household) in builder.opening.households.iter_mut().enumerate() {
        let local = name(&household.subject)
            .ok_or(NationalOpeningError::Identity)?
            .to_owned();
        let Some(row) = micros.get(local.as_str()) else {
            if owner_abroad(
                &builder.household_keys,
                builder.policy.abroad.owning_class,
                household,
            ) {
                owners_abroad.push(index);
                continue;
            }
            return Err(NationalOpeningError::MissingCash(local));
        };
        household.opening_cash = Currency::from_micro_units(i128::from(*row));
        taken.push(local);
    }
    for owners in owners_abroad {
        split_with_owners(builder, owners)?;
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

/// Whether a household with no cash row is the owners of a place abroad under `[abroad] owning_class` (PER-378):
/// the side file was written before the switch, so it names only the pooled household of the place.
fn owner_abroad(
    keys: &BTreeMap<FinalDemandPrincipalId, HouseholdBudgetKey>,
    switch: bool,
    household: &EconomicHouseholdSeed,
) -> bool {
    switch
        && !matches!(household.location, EconomicLocation::County(_))
        && keys.get(&household.principal_id) == Some(&HouseholdBudgetKey::NoEarnerOwner)
}

/// The owners of a place abroad take from the place's pooled household its row's money in proportion to their
/// persons, `floor(row x owners' persons / (owners' + pooled persons))`, so the place opens with the money its
/// row names, split between the two.
fn split_with_owners(builder: &mut Builder<'_>, owners: usize) -> Result<()> {
    let location = builder.opening.households[owners].location;
    let pooled = builder
        .opening
        .households
        .iter()
        .position(|row| {
            row.location == location
                && builder.household_keys.get(&row.principal_id)
                    == Some(&HouseholdBudgetKey::PooledExternal)
        })
        .ok_or(NationalOpeningError::Identity)?;
    let owner_persons = i128::from(builder.opening.households[owners].persons);
    let all = owner_persons + i128::from(builder.opening.households[pooled].persons);
    let row = builder.opening.households[pooled]
        .opening_cash
        .micro_units();
    let share = row
        .checked_mul(owner_persons)
        .ok_or(NationalOpeningError::Arithmetic)?
        / all.max(1);
    builder.opening.households[owners].opening_cash = Currency::from_micro_units(share);
    builder.opening.households[pooled].opening_cash = Currency::from_micro_units(row - share);
    Ok(())
}
