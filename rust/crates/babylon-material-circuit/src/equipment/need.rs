//! The need of a period (PER-379, part 3): what a site's standing plan costs it in wages and inputs.
//!
//! The equipment decision of a market policy that sets `equipment_from_free_cash` buys only from cash above
//! this need. The decision runs before the next plan is made, so the plan read is the standing one, within what
//! the site's equipment can run in the next period. Every number is whole.

use std::collections::BTreeMap;

use super::Result;
use crate::{
    CircuitAccounting, GoodId, MaterialCatalog, MaterialCircuitError, MaterialCircuitState,
    ProcessId, SiteId, UnitId,
};
use babylon_kernel::currency::Currency;

/// One seller's product: the site, the good and the unit.
type Product = (SiteId, GoodId, UnitId);

/// What a unit of each seller's product really sold for in the period that closes (`MarketTable::sold_for`).
pub(crate) type SoldFor = BTreeMap<Product, Currency>;

/// What a unit of a product is reckoned at: what it really sold for in the period where that is above the posted
/// price, as in a market whose buyers can pay for more than there is (ADR312), else the posted price.
pub(super) fn real_price(sold_for: &SoldFor, product: &Product, posted: i128) -> i128 {
    sold_for
        .get(product)
        .map_or(posted, |sold| sold.micro_units().max(posted))
}

/// Whether the catalog's market policy asks for equipment from free cash.
pub(crate) fn asked_for(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.equipment_from_free_cash)
}

/// The price of a unit over rows of `(weight, price)`: `ceil(sum(weight x price) / sum of weights)`, the
/// largest price where no row has a weight, and nothing where there is no row.
///
/// # Errors
/// `Arithmetic` for a sum that does not fit.
pub(crate) fn weighted_price(rows: &[(u64, i128)]) -> Result<i128> {
    let mut weights = 0_i128;
    let mut sum = 0_i128;
    for &(weight, price) in rows {
        weights = weights
            .checked_add(i128::from(weight))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        sum = i128::from(weight)
            .checked_mul(price)
            .and_then(|weighted| sum.checked_add(weighted))
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    if weights == 0 {
        return Ok(rows.iter().map(|&(_, price)| price).max().unwrap_or(0));
    }
    let whole = sum / weights;
    Ok(if sum % weights > 0 { whole + 1 } else { whole })
}

/// What each buyer pays a unit of each input: a service input over its policy rows weighted by their caps, a
/// goods input over its restocking rows weighted by their maximum purchases. A row whose seller posts no
/// price is left out.
pub(crate) fn input_prices(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<BTreeMap<Product, i128>> {
    input_prices_at(catalog, state, &SoldFor::new())
}

/// `input_prices`, each seller's at what a unit of it really sold for.
fn input_prices_at(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    sold_for: &SoldFor,
) -> Result<BTreeMap<Product, i128>> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Ok(BTreeMap::new());
    };
    let Some(recurring) = economy.recurring.as_ref() else {
        return Ok(BTreeMap::new());
    };
    let posted: BTreeMap<Product, i128> = recurring
        .offers
        .iter()
        .map(|row| {
            let product = (row.site_id, row.good_id, row.unit_id);
            let price = real_price(sold_for, &product, row.unit_price.micro_units());
            (product, price)
        })
        .collect();
    let mut rows: BTreeMap<Product, Vec<(u64, i128)>> = BTreeMap::new();
    for row in &catalog.service_inputs {
        if let Some(&price) = posted.get(&(row.provider_site_id, row.good_id, row.unit_id)) {
            rows.entry((row.buyer_site_id, row.good_id, row.unit_id))
                .or_default()
                .push((row.quantity_per_period, price));
        }
    }
    for row in &recurring.replenishment {
        if let Some(&price) = posted.get(&(row.supplier_site_id, row.good_id, row.unit_id)) {
            rows.entry((row.buyer_site_id, row.good_id, row.unit_id))
                .or_default()
                .push((row.maximum_purchase, price));
        }
    }
    rows.into_iter()
        .map(|(key, rows)| Ok((key, weighted_price(&rows)?)))
        .collect()
}

/// What a period costs each workplace with the machines its plan runs and it does not hold (ADR381, ADR382): its
/// need of a period and the price of those machines.
///
/// # Errors
/// As `of_sites`; what the reading of the plans' machines refuses.
pub(crate) fn with_machines(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<BTreeMap<SiteId, i128>> {
    let mut needs = of_sites(catalog, state)?;
    // This is read before the period's markets, for the workplaces a grant carries, which are not judged by profit.
    for (site, plan) in super::investment::plan_needs(catalog, state, &SoldFor::new())? {
        let need = needs.entry(site).or_insert(0);
        *need = need
            .checked_add(plan.lacked)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    Ok(needs)
}

/// What each workplace keeps back of its cash above its floor for the next period when it buys machines or saves for
/// them: its need of a period; where a public grant covers that need at the next open (ADR381), only what the money
/// it plans its next crew on is more than its floor (ADR384).
///
/// # Errors
/// As `of_sites`.
pub(crate) fn kept_back(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<BTreeMap<SiteId, i128>> {
    let mut needs = of_sites(catalog, state)?;
    for (site, money) in crate::financial::follow::crew_money(catalog, state)? {
        needs.insert(site, money.above_floor()?);
    }
    Ok(needs)
}

/// The need of a period of every site with a process: over its processes, the batches of the standing plan
/// that its equipment can run in the next period, times what a batch costs in wages and in inputs at their
/// prices. An input the site has no priced row for costs nothing.
///
/// # Errors
/// `Arithmetic` for a sum that does not fit; the circuit's own refusals of a capacity read.
pub(crate) fn of_sites(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<BTreeMap<SiteId, i128>> {
    of_plans(catalog, state, Counted::WagesAndInputs)
}

/// What the services cost that every site's standing plan takes in a period (ADR383). They are paid as the period
/// opens, with the wages; the stocked inputs were bought at the close before, out of the sales.
///
/// # Errors
/// As `of_sites`.
pub(crate) fn of_services(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<BTreeMap<SiteId, i128>> {
    of_plans(catalog, state, Counted::Services)
}

/// What every site's standing plan costs it as a period opens (ADR384): the wages of its hours and the services they
/// take.
///
/// # Errors
/// As `of_sites`.
pub(crate) fn of_crews(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<BTreeMap<SiteId, i128>> {
    of_plans(catalog, state, Counted::WagesAndServices)
}

/// What every site's standing plan brings it in a period at the prices it posts, as far as its equipment runs it: the
/// fees of a public office (ADR331 G8). An output the site posts no price for brings nothing.
///
/// # Errors
/// As `of_sites`.
pub(crate) fn of_sales(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<BTreeMap<SiteId, i128>> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Ok(BTreeMap::new());
    };
    let Some(recurring) = economy.recurring.as_ref() else {
        return Ok(BTreeMap::new());
    };
    let posted: BTreeMap<Product, i128> = recurring
        .offers
        .iter()
        .map(|row| {
            let product = (row.site_id, row.good_id, row.unit_id);
            (product, row.unit_price.micro_units())
        })
        .collect();
    let mut per_batch: BTreeMap<_, i128> = BTreeMap::new();
    for row in &catalog.process_outputs {
        if let Some(&price) = posted.get(&(row.site_id, row.good_id, row.unit_id)) {
            add_cost(
                &mut per_batch,
                row.process_id,
                row.quantity_per_batch,
                price,
            )?;
        }
    }
    over_plans(catalog, state, &per_batch)
}

/// What a reading of the plans counts of a batch's cost.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Counted {
    WagesAndInputs,
    WagesAndServices,
    Services,
}

/// What a batch of each process costs its site in wages and in inputs at what their makers really sold them for. An
/// input the site has no priced row for costs nothing.
///
/// # Errors
/// As `of_sites`.
pub(crate) fn batch_costs(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    sold_for: &SoldFor,
) -> Result<BTreeMap<ProcessId, i128>> {
    costs_of_batches(catalog, state, Counted::WagesAndInputs, sold_for)
}

/// What a batch of each process costs its site, of what is counted.
fn costs_of_batches(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    counted: Counted,
    sold_for: &SoldFor,
) -> Result<BTreeMap<ProcessId, i128>> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Ok(BTreeMap::new());
    };
    if economy.recurring.is_none() {
        return Ok(BTreeMap::new());
    }
    let wages = crate::recurring::spare_money::wages(economy, state.period)?;
    let prices = input_prices_at(catalog, state, sold_for)?;
    let mut per_batch: BTreeMap<_, i128> = BTreeMap::new();
    let sites: BTreeMap<_, SiteId> = catalog
        .process_outputs
        .iter()
        .map(|row| (row.process_id, row.site_id))
        .collect();
    let labour = crate::technique::labour_rows(catalog, state)?;
    for row in labour.iter().filter(|_| counted != Counted::Services) {
        let Some(&site) = sites.get(&row.process_id) else {
            continue;
        };
        let wage = wages.get(&(site, row.unit_id)).copied().unwrap_or(0);
        add_cost(&mut per_batch, row.process_id, row.quantity_per_batch, wage)?;
    }
    for row in catalog.input_coefficients.iter().filter(|row| {
        counted == Counted::WagesAndInputs
            || crate::services::is_service(catalog, row.good_id, row.unit_id)
    }) {
        let Some(&site) = sites.get(&row.process_id) else {
            continue;
        };
        let price = prices
            .get(&(site, row.good_id, row.unit_id))
            .copied()
            .unwrap_or(0);
        add_cost(
            &mut per_batch,
            row.process_id,
            row.quantity_per_batch,
            price,
        )?;
    }
    Ok(per_batch)
}

/// What every site's standing plan costs it in a period, as far as its equipment runs it.
fn of_plans(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    counted: Counted,
) -> Result<BTreeMap<SiteId, i128>> {
    let costs = costs_of_batches(catalog, state, counted, &SoldFor::new())?;
    over_plans(catalog, state, &costs)
}

/// The sum over each site's processes of the batches its standing plan can run in the next period, times what a batch
/// counts for in `per_batch`.
fn over_plans(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    per_batch: &BTreeMap<ProcessId, i128>,
) -> Result<BTreeMap<SiteId, i128>> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Ok(BTreeMap::new());
    };
    let Some(recurring) = economy.recurring.as_ref() else {
        return Ok(BTreeMap::new());
    };
    let next_period = state
        .period
        .checked_add(1)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let plans: BTreeMap<_, u64> = recurring
        .production
        .iter()
        .map(|row| (row.process_id, row.planned_batches))
        .collect();
    let sites: BTreeMap<_, SiteId> = catalog
        .process_outputs
        .iter()
        .map(|row| (row.process_id, row.site_id))
        .collect();
    let mut need: BTreeMap<SiteId, i128> = BTreeMap::new();
    for (&process, &site) in &sites {
        let planned = plans.get(&process).copied().unwrap_or(0);
        let cost = per_batch.get(&process).copied().unwrap_or(0);
        if planned == 0 || cost == 0 {
            continue;
        }
        let capacity =
            crate::capacity::process_available(catalog, state, process, site, next_period)?;
        let entry = need.entry(site).or_insert(0);
        *entry = i128::from(planned.min(capacity))
            .checked_mul(cost)
            .and_then(|cost| entry.checked_add(cost))
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    Ok(need)
}

fn add_cost<K: Ord>(
    costs: &mut BTreeMap<K, i128>,
    key: K,
    quantity: u64,
    price: i128,
) -> Result<()> {
    let entry = costs.entry(key).or_insert(0);
    *entry = i128::from(quantity)
        .checked_mul(price)
        .and_then(|cost| entry.checked_add(cost))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::weighted_price;

    #[test]
    fn the_weighted_price_is_rounded_up() {
        assert_eq!(
            weighted_price(&[(70, 10_000_000), (30, 4_000_000)]),
            Ok(8_200_000)
        );
        assert_eq!(weighted_price(&[(2, 10), (1, 11)]), Ok(11));
        assert_eq!(weighted_price(&[(5, 7_654_321)]), Ok(7_654_321));
    }

    #[test]
    fn rows_without_weight_take_the_largest_price_and_no_row_costs_nothing() {
        assert_eq!(weighted_price(&[(0, 3), (0, 9)]), Ok(9));
        assert_eq!(weighted_price(&[]), Ok(0));
    }
}
