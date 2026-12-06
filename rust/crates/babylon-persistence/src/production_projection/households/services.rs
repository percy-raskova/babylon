//! Household service needs remain visible without inventing a pantry stock.
use super::{
    lifecycle, EconomicLocation, GoodId, MaterialCircuitState, MaterialTickReceipts,
    ProductionProjectionError, Result, UnitId,
};
use super::{HouseholdNeedChange, ProductionHouseholdKind};
use babylon_material_circuit::AccountId;
use babylon_material_circuit::FinalDemandPrincipalId;
use babylon_material_circuit::MaterialCatalog;
use babylon_material_circuit::SiteId;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionHouseholdServiceAccount {
    pub kind: ProductionHouseholdKind,
    pub demand_principal_id: String,
    pub location: EconomicLocation,
    pub good_id: String,
    pub unit_id: String,
    pub good: String,
    pub unit: String,
    pub household_count: u64,
    pub person_count: u64,
    pub provider_site_ids: Vec<String>,
    pub required_per_period: u64,
    pub completed: Option<CompletedHouseholdService>,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompletedHouseholdService {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub population_basis: Option<HouseholdNeedChange>,
    pub period: u64,
    pub required: u64,
    pub requested: u64,
    pub admitted: u64,
    pub performed: u64,
    pub satisfied: u64,
    pub unmet: u64,
    pub unused: u64,
    pub expired: u64,
}

pub(crate) fn project_with_labels(
    catalog: &MaterialCatalog,
    current: &MaterialCircuitState,
    prior: Option<&MaterialCircuitState>,
    receipt: Option<&MaterialTickReceipts>,
    labels: impl Fn(GoodId, UnitId) -> Option<(String, String)>,
) -> Result<Vec<ProductionHouseholdServiceAccount>> {
    match (prior, receipt) {
        (None, None) if current.period == 1 => {}
        (Some(prior), Some(receipt))
            if prior.period.checked_add(1) == Some(current.period)
                && receipt.resolve_tick == prior.period =>
        {
            super::super::services::validate(catalog, prior, current, receipt)?;
        }
        _ => return Err(ProductionProjectionError::History),
    }
    let Some(r) = lifecycle::recurring(current) else {
        return Ok(Vec::new());
    };
    let kinds = super::super::services::service_kinds(catalog);
    let cohorts: BTreeMap<_, _> = r.households.iter().map(|r| (r.principal_id, r)).collect();
    let principals: BTreeMap<_, _> = current
        .final_demand_principals
        .iter()
        .map(|r| (r.id, r.location))
        .collect();
    // One row a seller: the providers of an account's service are each of its policy rows' sellers.
    let mut policies = BTreeMap::<PurchaseKey, Vec<SiteId>>::new();
    for p in &r.household_purchases {
        policies
            .entry((p.principal_id, p.good_id, p.unit_id))
            .or_default()
            .push(p.retailer_site_id);
    }
    let completed: BTreeMap<_, _> = receipt
        .into_iter()
        .flat_map(|r| &r.household_services)
        .map(|r| ((r.principal_id, r.good_id, r.unit_id), r))
        .collect();
    let mut purchases = purchase_totals(receipt)?;
    let mut result = Vec::new();
    for need in catalog
        .household_needs
        .iter()
        .filter(|r| kinds.contains(&(r.good_id, r.unit_id)))
    {
        let key = (need.principal_id, need.good_id, need.unit_id);
        let cohort = cohorts
            .get(&key.0)
            .ok_or(ProductionProjectionError::State)?;
        let location = *principals
            .get(&key.0)
            .ok_or(ProductionProjectionError::State)?;
        let providers = policies.get(&key).ok_or(ProductionProjectionError::State)?;
        let (good, unit) = labels(key.1, key.2).ok_or(ProductionProjectionError::Content)?;
        let mut purchases = purchases.remove(&key).unwrap_or_default();
        for provider in providers {
            purchases.3.insert(super::digest_hex(&provider.as_bytes()));
        }
        let population_basis = receipt
            .map(|r| HouseholdNeedChange::for_receipt(r, need))
            .transpose()?
            .flatten();
        let done = completed.get(&key).map(|r| CompletedHouseholdService {
            population_basis,
            period: r.period,
            required: r.required_quantity,
            requested: purchases.0,
            admitted: purchases.1,
            performed: r.performed_quantity,
            satisfied: r.satisfied_quantity,
            unmet: r.unmet_quantity,
            unused: r.unused_quantity,
            expired: purchases.2,
        });
        result.push(ProductionHouseholdServiceAccount {
            kind: cohort.kind.into(),
            demand_principal_id: super::digest_hex(&key.0.as_bytes()),
            location,
            good_id: super::digest_hex(&key.1.as_bytes()),
            unit_id: super::digest_hex(&key.2.as_bytes()),
            good,
            unit,
            household_count: cohort.households,
            person_count: cohort.persons,
            provider_site_ids: purchases.3.into_iter().collect(),
            required_per_period: need
                .required_quantity(cohort)
                .map_err(|_| ProductionProjectionError::State)?,
            completed: done,
        });
    }
    Ok(result)
}

type PurchaseTotals = (u64, u64, u64, BTreeSet<String>);
type PurchaseKey = (FinalDemandPrincipalId, GoodId, UnitId);
/// What each household account's need orders of a service asked, were admitted and expired, and the providers
/// that performed for it. A want's order is used at its grant and kept apart from the need's pool (the writer's
/// `services::close` credits a want order's units to the want, not to the need), so the need's receipt performs
/// only its own orders; a want's orders are the stored want rows'.
fn purchase_totals(
    receipt: Option<&MaterialTickReceipts>,
) -> Result<BTreeMap<PurchaseKey, PurchaseTotals>> {
    let wants: BTreeSet<_> = receipt
        .into_iter()
        .flat_map(|r| &r.household_wants)
        .map(|want| want.order_id)
        .collect();
    let mut purchases = BTreeMap::<_, PurchaseTotals>::new();
    for row in receipt.into_iter().flat_map(|r| &r.service_performance) {
        let AccountId::Household(principal) = row.buyer else {
            continue;
        };
        let values = purchases
            .entry((principal, row.good_id, row.unit_id))
            .or_default();
        values
            .3
            .insert(super::digest_hex(&row.provider_site_id.as_bytes()));
        if wants.contains(&row.order_id) {
            continue;
        }
        for (total, value) in [
            (&mut values.0, row.requested_quantity),
            (&mut values.1, row.admitted_quantity),
            (&mut values.2, row.expired_quantity),
        ] {
            *total = total
                .checked_add(value)
                .ok_or(ProductionProjectionError::Arithmetic)?;
        }
    }
    Ok(purchases)
}

#[cfg(test)]
mod tests {
    use super::*;
    use babylon_kernel::currency::Currency;
    use babylon_material_circuit::{
        CircuitAccounting, HouseholdKind, HouseholdWantReceipt, OrderId, ServicePerformanceReceipt,
        WantTier,
    };
    use babylon_tick::material_world;
    use babylon_tick::material_world::MaterialWorldRegister;

    fn performed(
        order_id: OrderId,
        provider: u8,
        admitted: u64,
        expired: u64,
    ) -> ServicePerformanceReceipt {
        ServicePerformanceReceipt {
            period: 1,
            order_id,
            provider_site_id: SiteId::from_bytes([provider; 32]),
            buyer: AccountId::Household(FinalDemandPrincipalId::from_bytes([1; 32])),
            good_id: GoodId::from_bytes([7; 32]),
            unit_id: UnitId::from_bytes([8; 32]),
            requested_quantity: admitted + 1,
            admitted_quantity: admitted,
            performed_quantity: admitted - expired,
            used_quantity: admitted - expired,
            unused_quantity: 0,
            expired_quantity: expired,
            unit_price: Currency::from_micro_units(7),
        }
    }

    #[test]
    fn a_want_s_order_counts_its_provider_but_not_the_need_s_quantities() {
        let principal = FinalDemandPrincipalId::from_bytes([1; 32]);
        let (good, unit) = (GoodId::from_bytes([7; 32]), UnitId::from_bytes([8; 32]));
        let want_order = OrderId::from_bytes([9; 32]);
        let mut receipts = crate::test_support::material_receipts(1);
        receipts.service_performance = vec![
            performed(OrderId::from_bytes([5; 32]), 2, 10, 3),
            performed(want_order, 3, 6, 0),
        ];
        receipts.household_wants = vec![HouseholdWantReceipt {
            period: 1,
            principal_id: principal,
            tier: WantTier::Comfort,
            seller_site_id: SiteId::from_bytes([3; 32]),
            good_id: good,
            unit_id: unit,
            order_id: want_order,
            wanted_quantity: 6,
            bought_quantity: 6,
            posted_price: Currency::from_micro_units(7),
            unit_price: Currency::from_micro_units(7),
        }];
        let totals = purchase_totals(Some(&receipts)).expect("the rows sum without overflow");
        let (requested, admitted, expired, providers) = &totals[&(principal, good, unit)];
        // The need's order alone: asked 11, admitted 10, of which 3 expired, so 7 performed for the need.
        assert_eq!((*requested, *admitted, *expired), (11, 10, 3));
        assert_eq!(providers.len(), 2);
        receipts.household_wants.clear();
        let totals = purchase_totals(Some(&receipts)).expect("the rows sum without overflow");
        assert_eq!(totals[&(principal, good, unit)].1, 16);
    }

    #[test]
    fn collective_resident_services_preserve_actual_receipts_and_zero_households() {
        let (catalog, mut opening) = super::super::super::services_fixture::recurring(
            super::super::super::services_fixture::materials(),
        );
        let CircuitAccounting::Monetary(economy) = &mut opening.accounting else {
            panic!("monetary control");
        };
        let cohort = &mut economy
            .recurring
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .households[0];
        cohort.kind = HouseholdKind::CollectiveResidence;
        cohort.households = 0;
        let opening = MaterialWorldRegister::try_new(&catalog, 0, opening)
            .expect("the authored fixture satisfies the constructor invariants");
        let next = opening
            .prepare_next(&catalog)
            .expect("the fixture prepares the authored state");
        let mut receipts = material_world::decode_material_receipts(next.receipt_bytes())
            .expect("the canonical bytes decode into the declared type");
        let project = |receipts: &MaterialTickReceipts| {
            project_with_labels(
                &catalog,
                next.register().state(),
                Some(opening.state()),
                Some(receipts),
                |_, _| Some(("care".into(), "service-hours".into())),
            )
        };
        let rows = project(&receipts).expect("the fixture projection accepts the authored state");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].kind, ProductionHouseholdKind::CollectiveResidence);
        assert_eq!((rows[0].person_count, rows[0].household_count), (1, 0));
        let done = rows[0]
            .completed
            .as_ref()
            .expect("the fixture set the optional field before this read");
        let actual = &receipts.household_services[0];
        assert_eq!(
            (done.required, done.performed, done.satisfied),
            (
                actual.required_quantity,
                actual.performed_quantity,
                actual.satisfied_quantity
            )
        );
        assert_eq!(done.satisfied + done.unmet, done.required);
        assert_eq!(done.performed + done.expired, done.admitted);
        receipts.household_services[0].required_quantity += 1;
        assert!(project(&receipts).is_err());
    }
}
