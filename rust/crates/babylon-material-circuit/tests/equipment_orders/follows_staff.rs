//! Machines follow the staff (PER-378): a business orders no more machines than its people can work. A batch
//! takes one hour and a machine serves two batches a period, so two hours of staff work one machine.

use super::support::{Rules, World};

/// One machine installed of three replaced up to, the ceilings set aside, cash for many, and `hours` of staff.
fn replacing(hours: u64, follows_staff: bool) -> World {
    let mut world = World::new(1_000);
    world.replacement_target = 3;
    world.staff_hours = hours;
    world.rules = Rules {
        without_ceiling: true,
        follows_staff,
        ..Rules::default()
    };
    world
}

fn asked(world: &World) -> (u64, u64, u64) {
    let closed =
        babylon_material_circuit::advance_material_circuit(&world.catalog(), &world.state())
            .expect("the close");
    let row = &closed.investment[0];
    (
        row.replacement_requested_units,
        row.expansion_requested_units,
        row.admitted_units,
    )
}

#[test]
fn a_staff_that_works_the_machines_it_holds_replaces_none() {
    // Two hours work the one machine installed: none of the two missing is asked for.
    assert_eq!(asked(&replacing(2, true)), (0, 0, 0));
}

#[test]
fn a_staff_that_works_two_machines_replaces_one() {
    // Four hours work two machines: one of the two missing is asked for.
    assert_eq!(asked(&replacing(4, true)), (1, 0, 1));
}

#[test]
fn without_the_flag_every_machine_missing_is_asked_for() {
    assert_eq!(asked(&replacing(2, false)), (2, 0, 2));
}

#[test]
fn the_batches_the_staff_works_are_rounded_up_to_whole_machines() {
    // Three hours work three batches, a machine and a half: two machines, so one of the two missing is asked for.
    assert_eq!(asked(&replacing(3, true)), (1, 0, 1));
}
