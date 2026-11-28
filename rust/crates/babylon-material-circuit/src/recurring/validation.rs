//! Leaf implementation for the parent module; public paths stay on the parent.

use super::PricePolicy;
use super::RecurringEconomy;
use crate::{
    FinalDemandPrincipalId, GoodId, HouseholdCohort, HouseholdPurchasePolicy, HouseholdWant, UnitId,
};

use crate::{
    AccountId, CircuitAccounting, MaterialCircuitError, MaterialCircuitState, MerchantRole,
    MAX_MATERIAL_CIRCUIT_ROWS,
};

use crate::MaterialCatalog;
use crate::MonetaryCircuit;
use std::collections::{BTreeMap, BTreeSet};
use std::result::Result as StdResult;

pub(crate) type Result<T> = StdResult<T, MaterialCircuitError>;

pub(crate) fn canonicalize(rows: &mut RecurringEconomy) {
    rows.households.sort_by_key(|r| r.principal_id);
    rows.household_stocks
        .sort_by_key(|r| (r.principal_id, r.good_id, r.unit_id));
    rows.household_purchases
        .sort_by_key(|r| (r.principal_id, r.good_id, r.unit_id, r.retailer_site_id));
    rows.offers
        .sort_by_key(|r| (r.site_id, r.good_id, r.unit_id));
    rows.replenishment
        .sort_by_key(|r| (r.buyer_site_id, r.supplier_site_id, r.good_id, r.unit_id));
    rows.production.sort_by_key(|r| r.process_id);
    rows.attendance.sort_by_key(|r| (r.site_id, r.unit_id));
}

pub(crate) fn unique<T, K: Ord>(rows: &[T], key: impl Fn(&T) -> K) -> Result<BTreeSet<K>> {
    let mut keys = BTreeSet::new();
    for row in rows {
        if !keys.insert(key(row)) {
            return Err(MaterialCircuitError::DuplicateRow);
        }
    }
    Ok(keys)
}

pub(crate) fn row_limits(rows: &RecurringEconomy) -> Result<()> {
    if rows.replenishment.len() > crate::MAX_REPLENISHMENT_POLICIES
        || rows.household_purchases.len() > crate::MAX_HOUSEHOLD_NEEDS
    {
        return Err(MaterialCircuitError::RowLimit);
    }
    if [
        rows.households.len(),
        rows.household_stocks.len(),
        rows.offers.len(),
        rows.production.len(),
        rows.attendance.len(),
    ]
    .into_iter()
    .any(|n| n > MAX_MATERIAL_CIRCUIT_ROWS)
    {
        return Err(MaterialCircuitError::RowLimit);
    }
    Ok(())
}

fn admitted_counts(state: &MaterialCircuitState, row: &HouseholdCohort) -> bool {
    row.kind.admits_counts(row.persons, row.households)
        || (row.persons == 0
            && row.households == 0
            && state
                .household_lifecycle()
                .is_some_and(|book| book.position(row.principal_id).is_some()))
}

fn catalog_wants(catalog: &MaterialCatalog) -> &[HouseholdWant] {
    catalog
        .market_clearing
        .as_ref()
        .map_or(&[][..], |policy| policy.household_wants.as_slice())
}

fn want_keys(wants: &[HouseholdWant]) -> BTreeSet<(FinalDemandPrincipalId, GoodId, UnitId)> {
    wants
        .iter()
        .map(|want| (want.principal_id, want.good_id, want.unit_id))
        .collect()
}

/// Every need and want has a cohort and a quantity this period.
fn check_quantities(
    catalog: &MaterialCatalog,
    wants: &[HouseholdWant],
    households: &BTreeMap<FinalDemandPrincipalId, &HouseholdCohort>,
) -> Result<()> {
    for need in &catalog.household_needs {
        let cohort = households
            .get(&need.principal_id)
            .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
        need.required_quantity(cohort)?;
    }
    for want in wants {
        let cohort = households
            .get(&want.principal_id)
            .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
        want.quantity(cohort)?;
    }
    Ok(())
}

type PurchaseKey = (FinalDemandPrincipalId, GoodId, UnitId);

/// A key with one purchase row has no share rows. A key with several has exactly one share row for each of
/// its rows, and its rows agree on `target_closing_stock`, `maximum_purchase` and `enabled`. No share row
/// belongs to a key that is not bought.
fn check_purchase_shares(
    catalog: &MaterialCatalog,
    purchases: &[HouseholdPurchasePolicy],
) -> Result<()> {
    let mut keys: BTreeMap<PurchaseKey, Vec<&HouseholdPurchasePolicy>> = BTreeMap::new();
    for row in purchases {
        keys.entry((row.principal_id, row.good_id, row.unit_id))
            .or_default()
            .push(row);
    }
    let Some(policy) = &catalog.market_clearing else {
        return if keys.values().all(|rows| rows.len() == 1) {
            Ok(())
        } else {
            Err(MaterialCircuitError::DuplicateRow)
        };
    };
    let mut dealt = 0_usize;
    for (&(principal, good, unit), rows) in &keys {
        let shares = policy.shares_of(principal, good, unit);
        if rows.len() == 1 {
            if !shares.is_empty() {
                return Err(MaterialCircuitError::FinalDemandInvariant);
            }
            continue;
        }
        let mut sellers: Vec<_> = rows.iter().map(|row| row.retailer_site_id).collect();
        sellers.sort_unstable();
        let first = rows[0];
        if shares.iter().map(|row| row.seller_site_id).ne(sellers)
            || rows.iter().any(|row| {
                row.target_closing_stock != first.target_closing_stock
                    || row.maximum_purchase != first.maximum_purchase
                    || row.enabled != first.enabled
            })
        {
            return Err(MaterialCircuitError::FinalDemandInvariant);
        }
        dealt += shares.len();
    }
    if dealt != policy.household_shares.len() {
        return Err(MaterialCircuitError::FinalDemandInvariant);
    }
    Ok(())
}

/// The keys bought. Two rows of one key are two sellers, admitted only where the key has its share rows.
fn purchase_key_set(rows: &[HouseholdPurchasePolicy]) -> Result<BTreeSet<PurchaseKey>> {
    let sellers = unique(rows, |r| {
        (r.principal_id, r.good_id, r.unit_id, r.retailer_site_id)
    })?;
    Ok(sellers
        .into_iter()
        .map(|key| (key.0, key.1, key.2))
        .collect())
}

pub(crate) fn validate_households(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    rows: &RecurringEconomy,
) -> Result<()> {
    let household_ids = unique(&rows.households, |r| r.principal_id)?;
    let principals: BTreeMap<_, _> = state
        .final_demand_principals
        .iter()
        .map(|r| (r.id, r))
        .collect();
    let households: BTreeMap<_, _> = rows
        .households
        .iter()
        .map(|r| (r.principal_id, r))
        .collect();
    for row in &rows.households {
        if !admitted_counts(state, row) || !principals.contains_key(&row.principal_id) {
            return Err(MaterialCircuitError::FinalDemandInvariant);
        }
    }
    let stock_keys = unique(&rows.household_stocks, |r| {
        (r.principal_id, r.good_id, r.unit_id)
    })?;
    let need_keys = unique(&catalog.household_needs, |r| {
        (r.principal_id, r.good_id, r.unit_id)
    })?;
    let purchase_keys = purchase_key_set(&rows.household_purchases)?;
    check_purchase_shares(catalog, &rows.household_purchases)?;
    let stored_need_keys: BTreeSet<_> = need_keys
        .iter()
        .filter(|key| !crate::services::is_service(catalog, key.1, key.2))
        .copied()
        .collect();
    let wants = catalog_wants(catalog);
    let want_keys = want_keys(wants);
    let bought_keys: BTreeSet<_> = need_keys.union(&want_keys).copied().collect();
    if stock_keys != stored_need_keys
        || purchase_keys != bought_keys
        || need_keys.iter().map(|key| key.0).collect::<BTreeSet<_>>() != household_ids
        || want_keys.iter().any(|key| !household_ids.contains(&key.0))
    {
        return Err(MaterialCircuitError::FinalDemandInvariant);
    }
    if state.final_demand_orders.iter().any(|order| {
        household_ids.contains(&order.demand_principal_id)
            && !stock_keys.contains(&(order.demand_principal_id, order.good_id, order.unit_id))
    }) {
        return Err(MaterialCircuitError::FinalDemandInvariant);
    }
    check_quantities(catalog, wants, &households)?;
    let offers: BTreeSet<_> = rows
        .offers
        .iter()
        .map(|r| (r.site_id, r.good_id, r.unit_id))
        .collect();
    let merchants: BTreeMap<_, _> = catalog.merchants.iter().map(|r| (r.site_id, r)).collect();
    let handling: BTreeSet<_> = catalog
        .handling_coefficients
        .iter()
        .map(|r| (r.site_id, r.good_id, r.unit_id))
        .collect();
    for policy in &rows.household_purchases {
        if crate::services::is_service(catalog, policy.good_id, policy.unit_id) {
            let connection = crate::ServiceConnection {
                provider_site_id: policy.retailer_site_id,
                buyer: AccountId::Household(policy.principal_id),
                good_id: policy.good_id,
                unit_id: policy.unit_id,
            };
            if policy.target_closing_stock != 0
                || state
                    .service_connections
                    .binary_search(&connection)
                    .is_err()
                || !offers.contains(&(policy.retailer_site_id, policy.good_id, policy.unit_id))
            {
                return Err(MaterialCircuitError::ServiceInvariant);
            }
            continue;
        }
        if policy.target_closing_stock != 0
            && !need_keys.contains(&(policy.principal_id, policy.good_id, policy.unit_id))
        {
            // A want is used at its purchase: it has no pantry and so no stock target.
            return Err(MaterialCircuitError::FinalDemandInvariant);
        }
        let merchant = merchants
            .get(&policy.retailer_site_id)
            .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
        let principal = principals
            .get(&policy.principal_id)
            .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
        let offer_key = (policy.retailer_site_id, policy.good_id, policy.unit_id);
        if merchant.role != MerchantRole::Retail
            || merchant.location != principal.location
            || !offers.contains(&offer_key)
            || !handling.contains(&offer_key)
        {
            return Err(MaterialCircuitError::FinalDemandInvariant);
        }
    }
    Ok(())
}

pub(crate) fn validate_offers(catalog: &MaterialCatalog, rows: &RecurringEconomy) -> Result<()> {
    unique(&rows.offers, |r| (r.site_id, r.good_id, r.unit_id))?;
    let sites: BTreeSet<_> = catalog
        .site_logistics_nodes
        .iter()
        .map(|r| r.site_id)
        .collect();
    let goods: BTreeSet<_> = catalog
        .commodities
        .iter()
        .map(|r| (r.good_id, r.unit_id))
        .collect();
    for offer in &rows.offers {
        if offer.unit_price.micro_units() <= 0
            || !sites.contains(&offer.site_id)
            || !goods.contains(&(offer.good_id, offer.unit_id))
        {
            return Err(MaterialCircuitError::PurchaseInvariant);
        }
        if matches!(offer.pricing, PricePolicy::Fixed)
            && catalog
                .market_clearing
                .as_ref()
                .is_some_and(|policy| policy.place(offer.good_id, offer.unit_id).is_some())
        {
            // A product that clears by price has no seller with a fixed price (P12).
            return Err(MaterialCircuitError::MarketClearingInvariant);
        }
        if let PricePolicy::Responsive {
            minimum,
            maximum,
            step,
            ..
        } = offer.pricing
        {
            if minimum.micro_units() <= 0
                || step.micro_units() <= 0
                || minimum > maximum
                || offer.unit_price < minimum
                || offer.unit_price > maximum
            {
                return Err(MaterialCircuitError::PurchaseInvariant);
            }
        }
    }
    Ok(())
}

pub(crate) fn validate_firm_policies(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    rows: &RecurringEconomy,
) -> Result<()> {
    unique(&rows.replenishment, |r| {
        (r.buyer_site_id, r.supplier_site_id, r.good_id, r.unit_id)
    })?;
    let routes: BTreeSet<_> = catalog
        .supplier_routes
        .iter()
        .map(|r| (r.buyer_site_id, r.supplier_site_id, r.good_id, r.unit_id))
        .collect();
    let offers: BTreeSet<_> = rows
        .offers
        .iter()
        .map(|r| (r.site_id, r.good_id, r.unit_id))
        .collect();
    for row in &rows.replenishment {
        if row.buyer_site_id == row.supplier_site_id
            || row.cash_floor.micro_units() < 0
            || !routes.contains(&(
                row.buyer_site_id,
                row.supplier_site_id,
                row.good_id,
                row.unit_id,
            ))
            || !offers.contains(&(row.supplier_site_id, row.good_id, row.unit_id))
        {
            return Err(MaterialCircuitError::PurchaseInvariant);
        }
    }
    let processes = unique(&rows.production, |r| r.process_id)?;
    unique(&catalog.process_outputs, |r| {
        (r.site_id, r.good_id, r.unit_id)
    })?;
    let outputs: BTreeMap<_, _> = catalog
        .process_outputs
        .iter()
        .map(|r| (r.process_id, r.site_id))
        .collect();
    if processes != outputs.keys().copied().collect()
        || rows
            .production
            .iter()
            .any(|r| outputs.get(&r.process_id) != Some(&r.site_id))
    {
        return Err(MaterialCircuitError::ProcessInvariant);
    }
    unique(&rows.attendance, |r| (r.site_id, r.unit_id))?;
    if rows.attendance.iter().any(|r| r.period != state.period) {
        return Err(MaterialCircuitError::PeriodInvariant);
    }
    Ok(())
}

/// Validate a canonical opening; intermediate household phases remain detached.
pub(crate) fn validate(catalog: &MaterialCatalog, state: &MaterialCircuitState) -> Result<()> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Ok(());
    };
    let Some(rows) = &economy.recurring else {
        return Ok(());
    };
    row_limits(rows)?;
    let previous = state
        .period
        .checked_sub(1)
        .ok_or(MaterialCircuitError::PeriodInvariant)?;
    if rows.last_household_admission_period != previous
        || rows.last_household_consumption_period != previous
    {
        return Err(MaterialCircuitError::PeriodInvariant);
    }
    validate_households(catalog, state, rows)?;
    validate_offers(catalog, rows)?;
    validate_firm_policies(catalog, state, rows)?;
    for household in &rows.households {
        economy
            .book
            .cash(AccountId::Household(household.principal_id))?;
    }
    validate_attendance(state, economy, rows)
}

pub(crate) fn validate_attendance(
    state: &MaterialCircuitState,
    economy: &MonetaryCircuit,
    rows: &RecurringEconomy,
) -> Result<()> {
    let employment: BTreeSet<_> = economy
        .employment
        .iter()
        .map(|r| (r.site_id, r.unit_id))
        .collect();
    let available: BTreeMap<_, _> = state
        .labor
        .iter()
        .filter(|r| r.period == state.period)
        .map(|r| ((r.site_id, r.unit_id), r.available))
        .collect();
    let required: BTreeSet<_> = employment.iter().chain(available.keys()).copied().collect();
    if rows
        .attendance
        .iter()
        .map(|r| (r.site_id, r.unit_id))
        .collect::<BTreeSet<_>>()
        != required
        || rows.attendance.iter().any(|r| {
            let key = (r.site_id, r.unit_id);
            !employment.contains(&key) && (r.planned_hours != 0 || available.get(&key) != Some(&0))
        })
    {
        return Err(MaterialCircuitError::PayrollInvariant);
    }
    Ok(())
}
