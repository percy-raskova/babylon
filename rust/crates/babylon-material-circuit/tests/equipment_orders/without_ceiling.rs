//! Growth: the machines a business aims to hold follow its plan, not the most the opening wrote. The aim itself
//! is tested beside the decision; here, what still bounds an order once the ceiling is set aside.

use super::support::{Rules, World};

/// Two machines installed of two replaced, a plan of six batches, which three machines run, and cash for many.
fn planning_past_its_machines(without_ceiling: bool) -> World {
    let mut world = World::new(1_000);
    world.installed = 2;
    world.plan = 6;
    world.rules = Rules {
        without_ceiling,
        ..Rules::default()
    };
    world
}

#[test]
fn a_business_with_no_earnings_orders_no_machine_past_its_ceiling() {
    // Expansion is paid from a share of earnings: this business has earned nothing, so its budget is none.
    let world = planning_past_its_machines(true);
    let closed =
        babylon_material_circuit::advance_material_circuit(&world.catalog(), &world.state())
            .expect("the close");
    let row = &closed.investment[0];
    assert_eq!(row.captured_plan_batches, 6);
    assert_eq!(row.earnings_budget, super::support::money(0));
    assert_eq!(row.expansion_requested_units, 0);
    assert_eq!(row.admitted_units, 0);
}

#[test]
fn with_the_ceiling_the_same_plan_asks_for_none() {
    let world = planning_past_its_machines(false);
    let closed =
        babylon_material_circuit::advance_material_circuit(&world.catalog(), &world.state())
            .expect("the close");
    let row = &closed.investment[0];
    assert_eq!(row.replacement_requested_units, 0);
    assert_eq!(row.expansion_requested_units, 0);
    assert_eq!(row.admitted_units, 0);
}

/// One machine installed of three replaced up to, the opening's one machine a period, and cash for many.
fn replacing_two(without_ceiling: bool) -> World {
    let mut world = World::new(1_000);
    world.replacement_target = 3;
    world.rules = Rules {
        without_ceiling,
        ..Rules::default()
    };
    world
}

#[test]
fn the_openings_units_a_period_bound_an_order_with_the_ceiling() {
    let world = replacing_two(false);
    let closed =
        babylon_material_circuit::advance_material_circuit(&world.catalog(), &world.state())
            .expect("the close");
    assert_eq!(closed.investment[0].replacement_requested_units, 1);
    assert_eq!(closed.investment[0].admitted_units, 1);
}

#[test]
fn without_the_ceiling_an_order_is_of_all_the_machines_missing() {
    let world = replacing_two(true);
    let closed =
        babylon_material_circuit::advance_material_circuit(&world.catalog(), &world.state())
            .expect("the close");
    assert_eq!(closed.investment[0].replacement_requested_units, 2);
    assert_eq!(closed.investment[0].admitted_units, 2);
}
