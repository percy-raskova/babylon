//! Which goods purchase policies owe a household-demand receipt: those whose account holds a stock row.
use super::period::{self, PeriodOrders};
use crate::production_projection::{recurring_fixture, ProductionProjectionError};
use babylon_material_circuit::{CircuitAccounting, MaterialCatalog, MaterialCircuitState};
use babylon_tick::material_world;
use babylon_tick::material_world::{MaterialTickReceipts, MaterialWorldRegister};
use std::collections::{BTreeMap, BTreeSet};

/// The fixture's opening and the receipts of its first close: one account, one stocked product, one policy.
fn closed() -> (MaterialCatalog, MaterialCircuitState, MaterialTickReceipts) {
    let (catalog, state) = recurring_fixture::materials();
    let prior = MaterialWorldRegister::try_new(&catalog, 0, state)
        .expect("the authored fixture satisfies the constructor invariants");
    let next = prior
        .prepare_next(&catalog)
        .expect("the fixture prepares the authored state");
    let receipts = material_world::decode_material_receipts(next.receipt_bytes())
        .expect("the canonical bytes decode into the declared type");
    assert_eq!(receipts.household_demand.len(), 1);
    (catalog, prior.state().clone(), receipts)
}

/// The same opening as the reader would hold it had the account no stock row of the product.
fn without_stock(mut prior: MaterialCircuitState) -> MaterialCircuitState {
    let CircuitAccounting::Monetary(economy) = &mut prior.accounting else {
        panic!("the fixture is monetary");
    };
    economy
        .recurring
        .as_mut()
        .expect("the fixture is recurring")
        .household_stocks
        .clear();
    prior
}

fn admitted(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    receipts: &MaterialTickReceipts,
) -> Result<usize, ProductionProjectionError> {
    let mut orders = PeriodOrders {
        deliveries: BTreeMap::new(),
        final_orders: BTreeMap::new(),
        services: BTreeMap::new(),
        early_retired: BTreeSet::new(),
        after_outbound: BTreeSet::new(),
        expired: BTreeMap::new(),
        shrunk: BTreeMap::new(),
    };
    let mut admissions = BTreeMap::new();
    period::admit_households(catalog, prior, receipts, &mut orders, &mut admissions)?;
    Ok(admissions.len())
}

#[test]
fn a_policy_without_a_stock_row_owes_no_receipt() {
    let (catalog, prior, mut receipts) = closed();
    receipts.household_demand.clear();
    assert_eq!(admitted(&catalog, &without_stock(prior), &receipts), Ok(0));
}

#[test]
fn a_stocked_policy_without_its_receipt_is_refused() {
    let (catalog, prior, mut receipts) = closed();
    assert!(admitted(&catalog, &prior, &receipts).is_ok());
    receipts.household_demand.clear();
    assert_eq!(
        admitted(&catalog, &prior, &receipts),
        Err(ProductionProjectionError::State)
    );
}

#[test]
fn a_receipt_for_a_policy_without_a_stock_row_is_refused() {
    let (catalog, prior, receipts) = closed();
    assert_eq!(
        admitted(&catalog, &without_stock(prior), &receipts),
        Err(ProductionProjectionError::State)
    );
}
