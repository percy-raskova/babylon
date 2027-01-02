//! A harvest from common land (ADR441), handed to the households of the place where it was grown just before they
//! use what they have. Those that would go without the good take first, by what each is short of; what is over goes
//! to all that need it, by their need. It carries no cost: nobody bought its seed and nobody was paid.
//!
//! A service that members give, like care, is handed out the same way once the paid providers are done. It can't be
//! kept, so only those who would go without take any.

use super::model::{CommonHarvestOrder, PeriodOrders};
use super::receipts::{CommonHarvestReceipt, OrderReceipt};
use crate::{
    recurring, services, CircuitAccounting, FinalDemandPrincipalId, HouseholdConsumptionReceipt,
    HouseholdServiceReceipt, MaterialCatalog, MaterialCircuitError, MaterialCircuitState,
};
use std::collections::{BTreeMap, BTreeSet};
use std::result::Result as StdResult;

type Result<T> = StdResult<T, MaterialCircuitError>;

/// Part `quantity` by `weights`: each its share rounded down, then one more unit each to the largest parts cut off,
/// the first of equals first, so the whole of it is parted. Nothing where nobody weighs anything.
fn part(quantity: u64, weights: &[u64]) -> Result<Vec<u64>> {
    let whole: u128 = weights.iter().map(|weight| u128::from(*weight)).sum();
    if whole == 0 {
        return Ok(vec![0; weights.len()]);
    }
    let mut left = quantity;
    let mut parts = Vec::with_capacity(weights.len());
    let mut cut = Vec::with_capacity(weights.len());
    for (index, weight) in weights.iter().enumerate() {
        let product = u128::from(quantity) * u128::from(*weight);
        let share = u64::try_from(product / whole).map_err(|_| MaterialCircuitError::Arithmetic)?;
        left -= share;
        parts.push(share);
        cut.push((std::cmp::Reverse(product % whole), index));
    }
    cut.sort_unstable();
    for (_, index) in cut {
        if left == 0 {
            break;
        }
        parts[index] += 1;
        left -= 1;
    }
    Ok(parts)
}

/// What each household of `needs` takes of `quantity`: what it is short of, whole or in part, then its share of the
/// rest by its need.
fn shares(quantity: u64, needs: &[&HouseholdConsumptionReceipt]) -> Result<Vec<u64>> {
    let short: Vec<_> = needs.iter().map(|row| row.unmet_quantity).collect();
    let missing: u128 = short.iter().map(|units| u128::from(*units)).sum();
    if u128::from(quantity) <= missing {
        return part(quantity, &short);
    }
    let over = u64::try_from(u128::from(quantity) - missing)
        .map_err(|_| MaterialCircuitError::Arithmetic)?;
    let need: Vec<_> = needs.iter().map(|row| row.required_quantity).collect();
    short
        .iter()
        .zip(part(over, &need)?)
        .map(|(short, more)| {
            short
                .checked_add(more)
                .ok_or(MaterialCircuitError::Arithmetic)
        })
        .collect()
}

/// Hand each harvest to the households where it was grown, in key order, with a receipt for each that took some. A
/// period without orders has none.
///
/// # Errors
/// `MonetaryInvariant` for a state without recurring households; `Arithmetic`.
pub(crate) fn share_harvests(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    orders: Option<&PeriodOrders>,
    services: &[HouseholdServiceReceipt],
) -> Result<Vec<OrderReceipt>> {
    let mut receipts = Vec::new();
    for harvest in orders.iter().flat_map(|orders| &orders.common_harvests) {
        receipts.extend(
            if services::is_service(catalog, harvest.good_id, harvest.unit_id) {
                share_service(state, harvest, services)
            } else {
                share_harvest(catalog, state, harvest)
            }?,
        );
    }
    Ok(receipts)
}

/// The households that live where `harvest` is handed out.
fn neighbors(
    state: &MaterialCircuitState,
    harvest: &CommonHarvestOrder,
) -> BTreeSet<FinalDemandPrincipalId> {
    let homes = state.final_demand_principals.iter();
    homes
        .filter(|row| row.location == harvest.location)
        .map(|row| row.id)
        .collect()
}

/// Hand a service to those who are short of it after `services`, by what each is short of, each hour of it with what it
/// gave. What is over is not given.
fn share_service(
    state: &MaterialCircuitState,
    harvest: &CommonHarvestOrder,
    services: &[HouseholdServiceReceipt],
) -> Result<Vec<OrderReceipt>> {
    let neighbors = neighbors(state, harvest);
    let short: Vec<_> = services
        .iter()
        .filter(|row| {
            (row.good_id, row.unit_id) == (harvest.good_id, harvest.unit_id)
                && row.unmet_quantity > 0
                && neighbors.contains(&row.principal_id)
        })
        .collect();
    let missing: Vec<_> = short.iter().map(|row| row.unmet_quantity).collect();
    Ok(short
        .iter()
        .zip(service_parts(harvest.quantity, harvest.hours, &missing)?)
        .filter(|(_, (quantity, _))| *quantity > 0)
        .map(|(row, (quantity, hours))| {
            OrderReceipt::CommonHarvest(CommonHarvestReceipt {
                period: state.period,
                household: row.principal_id,
                good_id: harvest.good_id,
                unit_id: harvest.unit_id,
                quantity,
                hours,
            })
        })
        .collect())
}

/// The part of a service of `quantity` and `hours` that goes to each of those who are `missing` some, and its hours.
fn service_parts(quantity: u64, hours: u64, missing: &[u64]) -> Result<Vec<(u64, u64)>> {
    let whole = |number: u128| u64::try_from(number).map_err(|_| MaterialCircuitError::Arithmetic);
    let short: u128 = missing.iter().copied().map(u128::from).sum();
    let given = u128::from(quantity).min(short);
    let hours = u128::from(hours) * given / u128::from(quantity.max(1));
    let taken = part(whole(given)?, missing)?;
    let hours = part(whole(hours)?, &taken)?;
    Ok(taken.into_iter().zip(hours).collect())
}

fn share_harvest(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    harvest: &CommonHarvestOrder,
) -> Result<Vec<OrderReceipt>> {
    let period = state.period;
    let neighbors = neighbors(state, harvest);
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Err(MaterialCircuitError::MonetaryInvariant);
    };
    let rows = economy
        .recurring
        .as_mut()
        .ok_or(MaterialCircuitError::MonetaryInvariant)?;
    let needs = recurring::households::preview_household_needs(catalog, rows, period)?;
    let needs: Vec<_> = needs
        .iter()
        .filter(|row| {
            (row.good_id, row.unit_id) == (harvest.good_id, harvest.unit_id)
                && neighbors.contains(&row.principal_id)
        })
        .collect();
    let taken = shares(harvest.quantity, &needs)?;
    let taken: BTreeMap<_, _> = needs
        .iter()
        .zip(taken.iter().zip(part(harvest.hours, &taken)?))
        .filter(|(_, (quantity, _))| **quantity > 0)
        .map(|(row, (quantity, hours))| (row.principal_id, (*quantity, hours)))
        .collect();
    for stock in &mut rows.household_stocks {
        if (stock.good_id, stock.unit_id) != (harvest.good_id, harvest.unit_id) {
            continue;
        }
        if let Some((quantity, _)) = taken.get(&stock.principal_id) {
            stock.quantity = stock
                .quantity
                .checked_add(*quantity)
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
    }
    Ok(taken
        .into_iter()
        .map(|(household, (quantity, hours))| {
            OrderReceipt::CommonHarvest(CommonHarvestReceipt {
                period,
                household,
                good_id: harvest.good_id,
                unit_id: harvest.unit_id,
                quantity,
                hours,
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GoodId, UnitId};

    fn need(required: u64, unmet: u64) -> HouseholdConsumptionReceipt {
        HouseholdConsumptionReceipt {
            period: 1,
            principal_id: FinalDemandPrincipalId::from_bytes([1; 32]),
            good_id: GoodId::from_bytes([2; 32]),
            unit_id: UnitId::from_bytes([3; 32]),
            required_quantity: required,
            available_quantity: required - unmet,
            consumed_quantity: required - unmet,
            unmet_quantity: unmet,
            closing_quantity: 0,
        }
    }

    fn taken(quantity: u64, needs: &[(u64, u64)]) -> Vec<u64> {
        let rows: Vec<_> = needs.iter().map(|(r, u)| need(*r, *u)).collect();
        shares(quantity, &rows.iter().collect::<Vec<_>>()).expect("the shares")
    }

    #[test]
    fn a_harvest_goes_first_to_those_who_go_without() {
        assert_eq!(taken(30, &[(100, 0), (100, 40), (100, 20)]), [0, 20, 10]);
        // One unit that does not divide goes to the largest part cut off, then to the first of equals.
        assert_eq!(taken(4, &[(9, 3), (9, 3), (9, 3)]), [2, 1, 1]);
    }

    #[test]
    fn what_is_over_goes_to_everyone_by_their_need_and_none_is_lost() {
        assert_eq!(taken(90, &[(100, 0), (200, 30), (100, 20)]), [10, 50, 30]);
        assert_eq!(
            taken(u64::MAX, &[(1, 1), (1, 0)]).iter().sum::<u64>(),
            u64::MAX
        );
        assert_eq!(taken(5, &[]), Vec::<u64>::new());
    }

    #[test]
    fn care_goes_to_those_short_of_it_and_what_is_over_is_not_given() {
        let parts = |quantity, hours, missing: &[u64]| {
            service_parts(quantity, hours, missing).expect("in range")
        };
        assert_eq!(parts(30, 60, &[0, 40, 20]), [(0, 0), (20, 40), (10, 20)]);
        assert_eq!(
            parts(100, 50, &[40, 20]),
            [(40, 20), (20, 10)],
            "forty of the hundred, and their hours, stay ungiven"
        );
        assert_eq!(parts(10, 10, &[]), []);
    }
}
