//! Machines ordered ahead (PER-370): a purchase decision counts the machines that age out within the next two
//! periods as not held. Every machine ages by its nameplate each period, run or idle (ADR371).

use super::support::{Rules, World};

/// Two machines held of two wanted, with `service_left` batches of service between them, aging four batches a
/// period (two machines at two batches each), a plan of four batches a period, and cash for one machine at a
/// time.
fn wearing(service_left: u64, ahead: Ahead) -> World {
    let mut world = World::new(40);
    world.installed = 2;
    world.replacement_target = 2;
    world.plan = 4;
    world.service_left = Some(service_left);
    world.rules = Rules {
        ahead: ahead == Ahead::Asked,
        ..Rules::default()
    };
    world
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ahead {
    Asked,
    NotAsked,
}

fn replacement_asked(world: &World) -> (u64, u64) {
    let closed =
        babylon_material_circuit::advance_material_circuit(&world.catalog(), &world.state())
            .expect("the close");
    let row = &closed.investment[0];
    (row.replacement_requested_units, row.admitted_units)
}

#[test]
fn machines_whose_service_ends_within_two_periods_are_ordered_before_they_end() {
    // The world has no labor, so the machines stand idle; they still age four batches this period and four in
    // each of the next two, so twelve batches end within the two periods ahead.
    let (requested, admitted) = replacement_asked(&wearing(12, Ahead::Asked));
    assert_eq!(requested, 1, "one machine a period, the policy's most");
    assert_eq!(admitted, 1);
}

#[test]
fn machines_that_outlast_the_two_periods_are_held() {
    let (requested, admitted) = replacement_asked(&wearing(13, Ahead::Asked));
    assert_eq!((requested, admitted), (0, 0));
}

#[test]
fn without_the_flag_machines_are_held_until_they_end() {
    let (requested, admitted) = replacement_asked(&wearing(8, Ahead::NotAsked));
    assert_eq!((requested, admitted), (0, 0));
}

#[test]
fn the_order_ahead_still_waits_for_free_cash() {
    let mut world = wearing(8, Ahead::Asked);
    world.rules.free_cash = true;
    // Four batches at a wage of 2 need 8 a period; 27 leaves 19 free, short of a machine at 20.
    world.cash = 27;
    let (requested, admitted) = replacement_asked(&world);
    assert_eq!((requested, admitted), (1, 0));
    world.cash = 28;
    assert_eq!(replacement_asked(&world), (1, 1));
}
