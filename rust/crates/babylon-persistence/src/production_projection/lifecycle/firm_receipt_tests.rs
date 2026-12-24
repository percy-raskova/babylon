//! What a restocking receipt must hold: the figures its decision used and the price its market cleared at.
use super::period::{self, PeriodOrders};
use crate::production_projection::{recurring_fixture, ProductionProjectionError};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AdjustmentReceipt, GoodId, MaterialCatalog, MaterialCircuitState, OrderId, ProcurementReceipt,
    ReplenishmentPolicy, RestockSizingReceipt, SiteId, UnitId,
};
use babylon_tick::material_world;
use babylon_tick::material_world::{MaterialTickReceipts, MaterialWorldRegister};
use std::collections::{BTreeMap, BTreeSet};

fn policy() -> ReplenishmentPolicy {
    ReplenishmentPolicy {
        buyer_site_id: SiteId::from_bytes([1; 32]),
        supplier_site_id: SiteId::from_bytes([2; 32]),
        good_id: GoodId::from_bytes([3; 32]),
        unit_id: UnitId::from_bytes([4; 32]),
        target_stock: 80,
        maximum_purchase: 40,
        cash_floor: Currency::from_micro_units(0),
    }
}

/// A receipt of the policy with this target, holding ten units with five on the way, that asked `desired`.
fn receipt(target_stock: u64, desired: u64, admitted: u64) -> ProcurementReceipt {
    let policy = policy();
    ProcurementReceipt {
        period: 1,
        order_id: OrderId::from_bytes([9; 32]),
        buyer_site_id: policy.buyer_site_id,
        supplier_site_id: policy.supplier_site_id,
        good_id: policy.good_id,
        unit_id: policy.unit_id,
        on_hand: 10,
        outstanding_inbound: 5,
        target_stock,
        desired_quantity: desired,
        admitted_quantity: admitted,
        unit_price: Currency::from_micro_units(7),
    }
}

fn sizing(target_stock: u64, maximum_purchase: u64, moved_ask: u64) -> RestockSizingReceipt {
    RestockSizingReceipt {
        period: 1,
        order_id: OrderId::from_bytes([9; 32]),
        target_stock,
        maximum_purchase,
        moved_ask,
    }
}

#[test]
fn a_receipt_without_a_sizing_row_holds_the_stored_figures() {
    let policy = policy();
    assert!(period::sized_as_decided(&receipt(80, 40, 0), &policy, None));
    // Another target, more than the row's most, or more than the target leaves to buy.
    assert!(!period::sized_as_decided(&receipt(20, 5, 0), &policy, None));
    assert!(!period::sized_as_decided(
        &receipt(80, 41, 0),
        &policy,
        None
    ));
    let mut full = receipt(80, 40, 0);
    full.on_hand = 60;
    assert!(!period::sized_as_decided(&full, &policy, None));
}

#[test]
fn a_receipt_with_a_sizing_row_holds_the_row_s_figures() {
    let policy = policy();
    let sized = sizing(20, 10, 0);
    assert!(period::sized_as_decided(
        &receipt(20, 5, 0),
        &policy,
        Some(&sized)
    ));
    // The stored target, more than the sized most, or more than the sized target leaves to buy.
    assert!(!period::sized_as_decided(
        &receipt(80, 5, 0),
        &policy,
        Some(&sized)
    ));
    assert!(!period::sized_as_decided(
        &receipt(20, 6, 0),
        &policy,
        Some(&sized)
    ));
    let grown = sizing(200, 100, 0);
    assert!(period::sized_as_decided(
        &receipt(200, 100, 0),
        &policy,
        Some(&grown)
    ));
    assert!(!period::sized_as_decided(
        &receipt(200, 101, 0),
        &policy,
        Some(&grown)
    ));
}

#[test]
fn what_a_row_asked_for_the_other_makers_is_beside_its_own_ask() {
    let policy = policy();
    let moved = sizing(80, 40, 50);
    assert!(period::sized_as_decided(
        &receipt(80, 90, 90),
        &policy,
        Some(&moved)
    ));
    assert!(!period::sized_as_decided(
        &receipt(80, 91, 91),
        &policy,
        Some(&moved)
    ));
    // Less asked than the row says moved to it.
    assert!(!period::sized_as_decided(
        &receipt(80, 49, 0),
        &policy,
        Some(&moved)
    ));
}

#[test]
fn a_sizing_row_that_says_the_stored_figures_and_no_ask_is_refused() {
    let policy = policy();
    let idle = sizing(80, 40, 0);
    assert!(!period::sized_as_decided(
        &receipt(80, 40, 0),
        &policy,
        Some(&idle)
    ));
}

#[test]
fn a_row_sold_units_pays_what_its_market_cleared_at() {
    let policy = policy();
    let seller = (policy.supplier_site_id, policy.good_id, policy.unit_id);
    let posted = Currency::from_micro_units(7);
    let short = Currency::from_micro_units(11);
    let offers = BTreeMap::from([(seller, posted)]);
    let cleared = BTreeMap::from([(seller, short)]);
    let none = BTreeMap::new();
    // Sold nothing: the posted price, short market or not.
    assert_eq!(
        period::restocked_at(&receipt(80, 40, 0), &offers, &cleared),
        Some(&posted)
    );
    // Sold units: the market's price where it was short, the posted price where it was not.
    assert_eq!(
        period::restocked_at(&receipt(80, 40, 3), &offers, &cleared),
        Some(&short)
    );
    assert_eq!(
        period::restocked_at(&receipt(80, 40, 3), &offers, &none),
        Some(&posted)
    );
    // A seller without an offer has no price.
    assert_eq!(
        period::restocked_at(&receipt(80, 40, 3), &none, &cleared),
        None
    );
}

#[test]
fn a_receipt_beside_the_rows_asked_only_what_moved_to_the_buyers_own_target() {
    // The buyer holds 10, 5 are on the way, and its own rows of the good aim at 80: 65 units of room.
    let asked = |row: &ProcurementReceipt, own, sizing: Option<&RestockSizingReceipt>| {
        period::asked_beside_the_rows(row, own, sizing)
    };
    let row = receipt(80, 65, 20);
    let moved = sizing(80, 0, 65);
    assert!(asked(&row, Some(80), Some(&moved)));
    // No sizing row, no row of the buyer's own, another target, or an ask that did not all move.
    assert!(!asked(&row, Some(80), None));
    assert!(!asked(&row, None, Some(&moved)));
    assert!(!asked(&row, Some(90), Some(&moved)));
    assert!(!asked(&row, Some(80), Some(&sizing(80, 0, 64))));
    assert!(!asked(&row, Some(80), Some(&sizing(80, 65, 65))));
    // More than the target leaves, or nothing at all.
    assert!(!asked(
        &receipt(80, 66, 0),
        Some(80),
        Some(&sizing(80, 0, 66))
    ));
    assert!(!asked(
        &receipt(80, 0, 0),
        Some(80),
        Some(&sizing(80, 0, 0))
    ));
}

/// The fixture's opening and the receipts of its first close.
fn closed() -> (MaterialCatalog, MaterialCircuitState, MaterialTickReceipts) {
    let (catalog, state) = recurring_fixture::materials();
    let prior = MaterialWorldRegister::try_new(&catalog, 0, state)
        .expect("the authored fixture satisfies the constructor invariants");
    let next = prior
        .prepare_next(&catalog)
        .expect("the fixture prepares the authored state");
    let receipts = material_world::decode_material_receipts(next.receipt_bytes())
        .expect("the canonical bytes decode into the declared type");
    assert_ne!(receipts.procurement.len(), 0);
    let state = prior.state().clone();
    (catalog, state, receipts)
}

fn admitted(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    receipts: &MaterialTickReceipts,
) -> Result<(), ProductionProjectionError> {
    let mut orders = PeriodOrders {
        deliveries: BTreeMap::new(),
        final_orders: BTreeMap::new(),
        services: BTreeMap::new(),
        early_retired: BTreeSet::new(),
        after_outbound: BTreeSet::new(),
        expired: BTreeMap::new(),
        shrunk: BTreeMap::new(),
    };
    period::admit_firms(catalog, prior, receipts, &mut orders, &mut BTreeMap::new())
}

#[test]
fn a_sizing_row_that_names_no_receipt_or_names_one_twice_is_refused() {
    let (catalog, prior, mut receipts) = closed();
    assert_eq!(admitted(&catalog, &prior, &receipts), Ok(()));
    let first = receipts.procurement[0].clone();
    let row = |order_id| {
        AdjustmentReceipt::RestockSizing(RestockSizingReceipt {
            period: first.period,
            order_id,
            target_stock: first.target_stock,
            maximum_purchase: u64::MAX,
            moved_ask: 0,
        })
    };
    // A row of the receipt that keeps its target and lets it ask more is read with it.
    receipts.adjustments.push(row(first.order_id));
    assert_eq!(admitted(&catalog, &prior, &receipts), Ok(()));
    receipts.adjustments.push(row(first.order_id));
    assert_eq!(
        admitted(&catalog, &prior, &receipts),
        Err(ProductionProjectionError::State)
    );
    receipts.adjustments.pop();
    receipts.adjustments.pop();
    receipts
        .adjustments
        .push(row(OrderId::from_bytes([200; 32])));
    assert_eq!(
        admitted(&catalog, &prior, &receipts),
        Err(ProductionProjectionError::State)
    );
}
