//! Accumulation: a process at its equipment's bound that sold what it made aims past its plan by the machines
//! its site's net income of the period pays for. The conditions and the reckoning are tested beside the
//! decision; here, that a business with no income of the period reaches for nothing.

use super::support::{Rules, World};

/// One machine installed of one replaced, a plan of the two batches it runs, and cash for many machines.
fn at_its_bound(from_surplus: bool) -> World {
    let mut world = World::new(1_000);
    world.replacement_target = 1;
    world.rules = Rules {
        from_surplus,
        ..Rules::default()
    };
    world
}

#[test]
fn a_business_with_no_income_of_the_period_reaches_for_no_machine() {
    // Cash is not surplus: the business sold nothing in the period, so its net income pays for no machine.
    let world = at_its_bound(true);
    let closed =
        babylon_material_circuit::advance_material_circuit(&world.catalog(), &world.state())
            .expect("the close");
    let row = &closed.investment[0];
    assert_eq!(row.captured_plan_batches, 2);
    assert_eq!(row.expansion_requested_units, 0);
    assert_eq!(row.admitted_units, 0);
}

#[test]
fn the_flag_alone_changes_no_receipt_of_such_a_close() {
    let with = at_its_bound(true);
    let without = at_its_bound(false);
    let closed = |world: &World| {
        babylon_material_circuit::advance_material_circuit(&world.catalog(), &world.state())
            .expect("the close")
    };
    assert_eq!(closed(&with).investment, closed(&without).investment);
    assert_eq!(
        closed(&with).installation_decisions,
        closed(&without).installation_decisions
    );
}
