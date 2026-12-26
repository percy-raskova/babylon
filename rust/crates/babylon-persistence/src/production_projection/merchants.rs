//! Committed merchant handling and finite county demand, without allocation.

use super::outbound::{CompletedPeriod, OutboundFact};
use super::ProductionProjectionError;

use crate::production_observation::{
    CompletedProductionFinalDemand, CompletedProductionMerchantHandling,
    ProductionFinalDemandAccount, ProductionFinalDemandOrder, ProductionHandlingCoefficient,
    ProductionMerchantHandlingAccount, ProductionMerchantHandlingOrder,
};

use super::history::FinalOrder;
use super::history::OrderHistory;
use super::outbound;
use crate::michigan_economy;
#[cfg(test)]
use crate::michigan_material::MichiganMaterialCatalog;
use babylon_material_circuit::{
    FinalDemandPrincipalId, GoodId, MaterialCatalog, MaterialCircuitState,
    MerchantHandlingCoefficient, OrderId, OutboundOrderId, SiteId, UnitId,
};
use babylon_tick::material_world::MaterialTickReceipts;
use std::collections::{BTreeMap, BTreeSet};
use std::result::Result as StdResult;

type Result<T> = StdResult<T, ProductionProjectionError>;
type DemandKey = (FinalDemandPrincipalId, GoodId, UnitId);

#[cfg(test)]
pub(super) fn project_merchants(
    catalog: &MichiganMaterialCatalog,
    material_catalog: &MaterialCatalog,
    current: &MaterialCircuitState,
    prior: Option<&MaterialCircuitState>,
    receipt: Option<&MaterialTickReceipts>,
    history: &OrderHistory,
) -> Result<(
    Vec<ProductionMerchantHandlingAccount>,
    Vec<ProductionFinalDemandAccount>,
)> {
    project_with_labels(
        material_catalog,
        current,
        prior,
        receipt,
        history,
        None,
        |g, u| {
            catalog
                .goods()
                .iter()
                .find(|r| r.id() == g && r.unit_id() == u)
                .map(|r| (r.label.clone(), r.unit_key.clone()))
        },
    )
}

pub(super) fn project_with_labels(
    catalog: &MaterialCatalog,
    current: &MaterialCircuitState,
    prior: Option<&MaterialCircuitState>,
    receipt: Option<&MaterialTickReceipts>,
    history: &OrderHistory,
    period: Option<&CompletedPeriod>,
    labels: impl Fn(GoodId, UnitId) -> Option<(String, String)>,
) -> Result<(
    Vec<ProductionMerchantHandlingAccount>,
    Vec<ProductionFinalDemandAccount>,
)> {
    let mut own = None;
    let completed = match (prior, receipt) {
        (None, None) if current.period == 1 => None,
        (Some(prior), Some(receipt)) => Some((
            prior,
            receipt,
            &outbound::completed(period, &mut own, catalog, prior, current, receipt)?.facts,
        )),
        _ => return Err(ProductionProjectionError::History),
    };
    let handling = handling_accounts(
        catalog,
        current,
        completed
            .as_ref()
            .map(|(prior, receipt, facts)| (*prior, *receipt, facts.as_slice())),
    )?;
    let demand = project_final_with_labels(
        catalog,
        current,
        completed
            .as_ref()
            .map(|(prior, _, facts)| (*prior, facts.as_slice())),
        history,
        labels,
    )?;
    Ok((handling, demand))
}

fn handling_accounts(
    catalog: &MaterialCatalog,
    current: &MaterialCircuitState,
    completed: Option<(
        &MaterialCircuitState,
        &MaterialTickReceipts,
        &[OutboundFact],
    )>,
) -> Result<Vec<ProductionMerchantHandlingAccount>> {
    let complete_rows = completed
        .map(|(_, receipt, facts)| handling_rows(catalog, receipt, facts))
        .transpose()?;
    // Keep backup routes even before a merchant orders along them (ADR392 B13).
    // Index only the goods a merchant handles.
    let mut suppliers = BTreeMap::new();
    let mut coefficients_by_site = BTreeMap::<_, Vec<_>>::new();
    for row in &catalog.handling_coefficients {
        suppliers.insert((row.site_id, row.good_id, row.unit_id), BTreeSet::new());
        coefficients_by_site
            .entry(row.site_id)
            .or_default()
            .push(row);
    }
    for route in &catalog.supplier_routes {
        let key = (route.buyer_site_id, route.good_id, route.unit_id);
        if let Some(makers) = suppliers.get_mut(&key) {
            makers.insert(route.supplier_site_id);
        }
    }
    catalog
        .merchants
        .iter()
        .map(|merchant| {
            let coefficients = coefficients_by_site
                .get(&merchant.site_id)
                .into_iter()
                .flatten()
                .map(|row| {
                    if row.hours_per_unit == 0 {
                        return Err(ProductionProjectionError::State);
                    }
                    Ok(ProductionHandlingCoefficient {
                        supplier_site_ids: suppliers
                            .remove(&(row.site_id, row.good_id, row.unit_id))
                            .ok_or(ProductionProjectionError::State)?
                            .into_iter()
                            .map(|id| michigan_economy::digest_hex(&id.as_bytes()))
                            .collect(),
                        good_id: michigan_economy::digest_hex(&row.good_id.as_bytes()),
                        unit_id: michigan_economy::digest_hex(&row.unit_id.as_bytes()),
                        grams_per_unit: outbound::mass(catalog, row.good_id, row.unit_id)?,
                        hours_per_unit: row.hours_per_unit,
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            let completed = complete_rows
                .as_ref()
                .map(|all| {
                    let orders = all.get(&merchant.site_id).cloned().unwrap_or_default();
                    let needed_hours = sum(orders.iter().map(|row| row.needed_hours))?;
                    let used_hours = sum(orders.iter().map(|row| row.used_hours))?;
                    let handled_grams = sum(orders
                        .iter()
                        .map(|row| {
                            let coefficient = coefficients
                                .iter()
                                .find(|coefficient| {
                                    coefficient.good_id == row.good_id
                                        && coefficient.unit_id == row.unit_id
                                })
                                .ok_or(ProductionProjectionError::State)?;
                            row.handled_quantity
                                .checked_mul(coefficient.grams_per_unit)
                                .ok_or(ProductionProjectionError::Arithmetic)
                        })
                        .collect::<Result<Vec<_>>>()?)?;
                    Ok(CompletedProductionMerchantHandling {
                        period: current.period - 1,
                        needed_hours,
                        used_hours,
                        handled_grams,
                        orders,
                    })
                })
                .transpose()?;
            Ok(ProductionMerchantHandlingAccount {
                site_id: michigan_economy::digest_hex(&merchant.site_id.as_bytes()),
                capacity_id: michigan_economy::digest_hex(&merchant.capacity_id.as_bytes()),
                labor_unit_id: michigan_economy::digest_hex(&merchant.labor_unit_id.as_bytes()),
                coefficients,
                completed,
            })
        })
        .collect()
}

/// The hours `quantity` units of one order take, as the writer reckons them: `ceil(quantity x hours_per_unit /
/// units)`, where a row handles `units` units in `hours_per_unit` hours. A row of one unit is `quantity x
/// hours_per_unit`. `None` for a row of no units or on overflow.
fn block_hours(coefficient: &MerchantHandlingCoefficient, quantity: u64) -> Option<u64> {
    let total = u128::from(quantity).checked_mul(u128::from(coefficient.hours_per_unit))?;
    let units = u128::from(coefficient.units);
    if units == 0 {
        return None;
    }
    u64::try_from(total.div_ceil(units)).ok()
}

fn handling_rows(
    catalog: &MaterialCatalog,
    receipt: &MaterialTickReceipts,
    facts: &[OutboundFact],
) -> Result<BTreeMap<SiteId, Vec<ProductionMerchantHandlingOrder>>> {
    let merchants: BTreeSet<_> = catalog.merchants.iter().map(|row| row.site_id).collect();
    let mut expected = BTreeMap::new();
    for fact in facts.iter().filter(|fact| merchants.contains(&fact.site)) {
        if expected.insert((fact.site, fact.id), fact).is_some() {
            return Err(ProductionProjectionError::State);
        }
    }
    let mut coefficients = BTreeMap::new();
    for row in &catalog.handling_coefficients {
        if coefficients
            .insert((row.site_id, row.good_id, row.unit_id), row)
            .is_some()
        {
            return Err(ProductionProjectionError::State);
        }
    }
    let mut result = BTreeMap::<SiteId, Vec<ProductionMerchantHandlingOrder>>::new();
    for row in &receipt.handling {
        let fact = expected
            .remove(&(row.site_id, row.order))
            .ok_or(ProductionProjectionError::State)?;
        let coefficient = coefficients
            .get(&(row.site_id, fact.good, fact.unit))
            .ok_or(ProductionProjectionError::State)?;
        if coefficient.hours_per_unit == 0
            || row.handled_quantity != fact.quantity
            || row.handled_quantity > row.feasible_quantity
            || row.feasible_quantity > fact.requested
            || block_hours(coefficient, row.feasible_quantity) != Some(row.needed_hours)
            || block_hours(coefficient, row.handled_quantity) != Some(row.used_hours)
        {
            return Err(ProductionProjectionError::State);
        }
        let (id, kind) = outbound::identity(row.order)?;
        result
            .entry(row.site_id)
            .or_default()
            .push(ProductionMerchantHandlingOrder {
                order_id: michigan_economy::digest_hex(&id.as_bytes()),
                kind,
                good_id: michigan_economy::digest_hex(&fact.good.as_bytes()),
                unit_id: michigan_economy::digest_hex(&fact.unit.as_bytes()),
                requested: fact.requested,
                feasible_quantity: row.feasible_quantity,
                handled_quantity: row.handled_quantity,
                needed_hours: row.needed_hours,
                used_hours: row.used_hours,
                remaining_unshipped: fact.remaining,
            });
    }
    if !expected.is_empty() {
        return Err(ProductionProjectionError::State);
    }
    for rows in result.values_mut() {
        rows.sort_unstable();
    }
    Ok(result)
}

pub(super) fn project_final_with_labels(
    catalog: &MaterialCatalog,
    current: &MaterialCircuitState,
    completed: Option<(&MaterialCircuitState, &[OutboundFact])>,
    history: &OrderHistory,
    labels: impl Fn(GoodId, UnitId) -> Option<(String, String)>,
) -> Result<Vec<ProductionFinalDemandAccount>> {
    let mut groups = BTreeMap::<DemandKey, Vec<_>>::new();
    for row in history.final_orders.values() {
        let order = &row.order;
        groups
            .entry((order.demand_principal_id, order.good_id, order.unit_id))
            .or_default()
            .push(row);
    }
    for key in history.retired_final.keys() {
        groups.entry(*key).or_default();
    }
    let mut configured = BTreeMap::<DemandKey, BTreeSet<SiteId>>::new();
    if let Some(rows) = super::lifecycle::recurring(current) {
        let services = super::services::service_kinds(catalog);
        for policy in &rows.household_purchases {
            if services.contains(&(policy.good_id, policy.unit_id)) {
                continue;
            }
            let key = (policy.principal_id, policy.good_id, policy.unit_id);
            groups.entry(key).or_default();
            configured
                .entry(key)
                .or_default()
                .insert(policy.retailer_site_id);
        }
    }
    let actual = active_final_orders(current, history)?;
    let principals: BTreeMap<_, _> = current
        .final_demand_principals
        .iter()
        .map(|row| (row.id, row))
        .collect();
    let inventory: BTreeMap<_, _> = current
        .inventory
        .iter()
        .map(|row| ((row.site_id, row.good_id, row.unit_id), row.quantity))
        .collect();
    let quantities: BTreeMap<_, _> = completed
        .into_iter()
        .flat_map(|(_, facts)| facts.iter())
        .filter_map(|fact| match fact.id {
            OutboundOrderId::LocalFinalDemand(id) => Some((id, fact.quantity)),
            OutboundOrderId::Delivery(_) | OutboundOrderId::Service(_) => None,
        })
        .collect();
    let latest: BTreeSet<_> = quantities.keys().copied().collect();
    groups
        .into_iter()
        .map(|(key @ (principal, good, unit), orders)| {
            let county = principals
                .get(&principal)
                .ok_or(ProductionProjectionError::State)?;
            let (good_label, unit_label) =
                labels(good, unit).ok_or(ProductionProjectionError::Content)?;
            let retired = history.retired_final.get(&key).cloned().unwrap_or_default();
            let mut retailers = configured.remove(&key).unwrap_or_default();
            retailers.extend(retired.retailers);
            retailers.extend(orders.iter().map(|row| row.order.retailer_site_id));
            let ordered =
                sum(std::iter::once(retired.ordered)
                    .chain(orders.iter().map(|row| row.order.ordered)))?;
            let fulfilled = sum(std::iter::once(retired.fulfilled)
                .chain(orders.iter().map(|row| row.order.fulfilled)))?;
            let expired =
                sum(std::iter::once(retired.expired).chain(orders.iter().map(|row| row.expired)))?;
            let outstanding = ordered
                .checked_sub(fulfilled)
                .and_then(|value| value.checked_sub(expired))
                .ok_or(ProductionProjectionError::State)?;
            let retail_stock_on_hand = sum(retailers
                .iter()
                .map(|site| inventory.get(&(*site, good, unit)).copied().unwrap_or(0)))?;
            let completed = completed
                .map(|(prior, _)| completed_final(prior.period, fulfilled, &orders, &quantities))
                .transpose()?;
            Ok(ProductionFinalDemandAccount {
                demand_principal_id: michigan_economy::digest_hex(&principal.as_bytes()),
                location: county.location,
                good_id: michigan_economy::digest_hex(&good.as_bytes()),
                unit_id: michigan_economy::digest_hex(&unit.as_bytes()),
                good: good_label,
                unit: unit_label,
                ordered,
                fulfilled,
                expired,
                outstanding,
                retail_stock_on_hand,
                retailer_site_ids: retailers
                    .iter()
                    .map(|id| michigan_economy::digest_hex(&id.as_bytes()))
                    .collect(),
                total_order_count: u64::try_from(orders.len())
                    .ok()
                    .and_then(|count| count.checked_add(retired.count))
                    .ok_or(ProductionProjectionError::Arithmetic)?,
                orders: listed_orders(&orders, &actual, &latest)?,
                completed,
            })
        })
        .collect()
}

fn active_final_orders(
    current: &MaterialCircuitState,
    history: &OrderHistory,
) -> Result<BTreeSet<OrderId>> {
    let actual: BTreeMap<_, _> = current
        .final_demand_orders
        .iter()
        .map(|row| (row.order_id, row))
        .collect();
    for (id, row) in &actual {
        if history
            .final_orders
            .get(id)
            .is_none_or(|known| known.order != **row || known.expired != 0)
        {
            return Err(ProductionProjectionError::State);
        }
    }
    for (id, known) in &history.final_orders {
        let done = known
            .order
            .fulfilled
            .checked_add(known.expired)
            .ok_or(ProductionProjectionError::Arithmetic)?;
        if done > known.order.ordered || (done < known.order.ordered && !actual.contains_key(id)) {
            return Err(ProductionProjectionError::State);
        }
    }
    Ok(actual.into_keys().collect())
}

fn completed_final(
    period: u64,
    fulfilled: u64,
    orders: &[&FinalOrder],
    quantities: &BTreeMap<OrderId, u64>,
) -> Result<CompletedProductionFinalDemand> {
    let newly_fulfilled = sum(orders
        .iter()
        .map(|row| quantities.get(&row.order.order_id).copied().unwrap_or(0)))?;
    let opening_fulfilled = fulfilled
        .checked_sub(newly_fulfilled)
        .ok_or(ProductionProjectionError::State)?;
    Ok(CompletedProductionFinalDemand {
        period,
        opening_fulfilled,
        newly_fulfilled,
        closing_fulfilled: fulfilled,
    })
}

fn listed_orders(
    orders: &[&FinalOrder],
    actual: &BTreeSet<OrderId>,
    latest: &BTreeSet<OrderId>,
) -> Result<Vec<ProductionFinalDemandOrder>> {
    orders
        .iter()
        .filter(|known| {
            actual.contains(&known.order.order_id) || latest.contains(&known.order.order_id)
        })
        .map(|known| {
            let row = &known.order;
            Ok(ProductionFinalDemandOrder {
                order_id: michigan_economy::digest_hex(&row.order_id.as_bytes()),
                retailer_site_id: michigan_economy::digest_hex(&row.retailer_site_id.as_bytes()),
                ordered: row.ordered,
                fulfilled: row.fulfilled,
                expired: known.expired,
                outstanding: row
                    .ordered
                    .checked_sub(row.fulfilled)
                    .and_then(|value| value.checked_sub(known.expired))
                    .ok_or(ProductionProjectionError::State)?,
            })
        })
        .collect()
}

fn sum(values: impl IntoIterator<Item = u64>) -> Result<u64> {
    values.into_iter().try_fold(0_u64, |sum, value| {
        sum.checked_add(value)
            .ok_or(ProductionProjectionError::Arithmetic)
    })
}

#[cfg(test)]
mod tests {
    use super::block_hours;
    use babylon_material_circuit::{GoodId, MerchantHandlingCoefficient, SiteId, UnitId};

    fn row(hours_per_unit: u64, units: u64) -> MerchantHandlingCoefficient {
        MerchantHandlingCoefficient {
            site_id: SiteId::from_bytes([1; 32]),
            good_id: GoodId::from_bytes([2; 32]),
            unit_id: UnitId::from_bytes([3; 32]),
            hours_per_unit,
            units,
        }
    }

    #[test]
    fn a_shop_knows_its_suppliers_before_the_first_dispatch() {
        let (catalog, state) = crate::production_projection::recurring_fixture::materials();
        let accounts = super::handling_accounts(&catalog, &state, None).expect("the shop opens");
        let makers = &accounts[0].coefficients[0].supplier_site_ids;
        assert_eq!(
            makers,
            &[crate::michigan_economy::digest_hex(
                &catalog.supplier_routes[1].supplier_site_id.as_bytes()
            )]
        );
    }

    #[test]
    fn an_order_takes_the_hours_of_its_blocks_rounded_up() {
        // A row of one unit: three hours a unit.
        assert_eq!(block_hours(&row(3, 1), 7), Some(21));
        // Five hours handle 52 units: 52 units take 5 hours, 53 take 6, none take none.
        assert_eq!(block_hours(&row(5, 52), 52), Some(5));
        assert_eq!(block_hours(&row(5, 52), 53), Some(6));
        assert_eq!(block_hours(&row(5, 52), 0), Some(0));
        // A row of no units is refused.
        assert_eq!(block_hours(&row(5, 0), 1), None);
    }
}
