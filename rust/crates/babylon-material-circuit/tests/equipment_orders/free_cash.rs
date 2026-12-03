//! Part 3: an equipment order is bounded by the buyer's cash above its need of a period.

use super::support::{self, Rules, World};

fn asking(cash: i128) -> World {
    let mut world = World::new(cash);
    world.rules = Rules {
        free_cash: true,
        ..Rules::default()
    };
    world
}

#[test]
fn cash_above_the_need_of_a_period_buys_a_machine() {
    // Two batches of one hour at a wage of 2 need 4; a machine costs 20.
    let world = asking(24);
    let closed =
        babylon_material_circuit::advance_material_circuit(&world.catalog(), &world.state())
            .expect("the close");
    let row = &closed.investment[0];
    assert_eq!(row.replacement_requested_units, 1);
    assert_eq!(row.free_cash, support::money(20));
    assert_eq!(row.admitted_units, 1);
    assert_eq!(closed.state.orders.len(), 1);
    assert_eq!(support::cash(&closed.state, support::buyer()), 4);
}

#[test]
fn an_order_waits_until_the_free_cash_reaches_one_machine() {
    let world = asking(23);
    let closed =
        babylon_material_circuit::advance_material_circuit(&world.catalog(), &world.state())
            .expect("the close");
    let row = &closed.investment[0];
    assert_eq!(row.replacement_requested_units, 1);
    assert_eq!(row.free_cash, support::money(19));
    assert_eq!(row.admitted_units, 0);
    assert_eq!(closed.state.orders.len(), 0);
    assert_eq!(support::cash(&closed.state, support::buyer()), 23);
    // The machine is asked again at the next close. Nobody ordered the buyer's product, so its next plan is
    // of no batch and needs nothing: the same cash is now free and buys the machine.
    let next = babylon_material_circuit::advance_material_circuit(&world.catalog(), &closed.state)
        .expect("the next close");
    assert_eq!(next.investment[0].replacement_requested_units, 1);
    assert_eq!(next.investment[0].free_cash, support::money(23));
    assert_eq!(next.investment[0].admitted_units, 1);
}

#[test]
fn without_the_flag_the_same_cash_buys_as_before() {
    let world = World::new(23);
    let closed =
        babylon_material_circuit::advance_material_circuit(&world.catalog(), &world.state())
            .expect("the close");
    let row = &closed.investment[0];
    assert_eq!(row.free_cash, support::money(23));
    assert_eq!(row.admitted_units, 1);
    assert_eq!(support::cash(&closed.state, support::buyer()), 3);
}

#[test]
fn the_need_counts_no_more_batches_than_the_equipment_runs() {
    // A plan of ten batches on one machine that runs two: the need stays 4.
    let mut world = asking(24);
    world.plan = 10;
    let closed =
        babylon_material_circuit::advance_material_circuit(&world.catalog(), &world.state())
            .expect("the close");
    assert_eq!(closed.investment[0].free_cash, support::money(20));
    assert_eq!(closed.investment[0].admitted_units, 1);
}
