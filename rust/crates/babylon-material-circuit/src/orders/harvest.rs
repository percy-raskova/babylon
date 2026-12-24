//! A harvest from common land (ADR441), handed to the households of the place where it was grown just before they
//! use what they have. Those that would go without the good take first, by what each is short of; what is over goes
//! to all that need it, by their need. It carries no cost: nobody bought its seed and nobody was paid.

use super::model::{CommonHarvestOrder, PeriodOrders};
use super::receipts::{CommonHarvestReceipt, OrderReceipt};
use crate::{
    recurring, CircuitAccounting, FinalDemandPrincipalId, HouseholdConsumptionReceipt,
    MaterialCatalog, MaterialCircuitError, MaterialCircuitState,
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
) -> Result<Vec<OrderReceipt>> {
    let mut receipts = Vec::new();
    for harvest in orders.iter().flat_map(|orders| &orders.common_harvests) {
        receipts.extend(share_harvest(catalog, state, harvest)?);
    }
    Ok(receipts)
}

fn share_harvest(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    harvest: &CommonHarvestOrder,
) -> Result<Vec<OrderReceipt>> {
    let period = state.period;
    let neighbors: BTreeSet<FinalDemandPrincipalId> = state
        .final_demand_principals
        .iter()
        .filter(|row| row.location == harvest.location)
        .map(|row| row.id)
        .collect();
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
}
