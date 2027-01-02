//! A new site takes time (D261230-a-new-site-takes-time): machines past the most a workplace had room for wait until
//! their site is finished, a worn machine is replaced as fast as before, and a business that weighs what a machine
//! earns counts the turns its money waits.

use super::support::{self, Rules, World};
use babylon_material_circuit::{
    AdjustmentReceipt, EquipmentPosition, GrowthTerms, InstallationTarget, MachineSize,
    MaterialCatalog, MaterialCircuitState, MaterialCircuitTransition,
};

/// Two machines, and a plan of six batches that runs three. The third lies on the floor and takes an hour to put in.
fn one_more_than_it_had(site_turns: u16) -> World {
    let mut world = World::new(1_000);
    world.installed = 2;
    world.replacement_target = 2;
    world.plan = 6;
    world.machines_on_hand = 1;
    world.installation = InstallationTarget::ProductionPlan {
        replacement_units: 2,
    };
    world.installation_hours = 1;
    world.site_turns = (site_turns > 0).then_some(site_turns);
    world.periods = 16;
    world
}

fn position(state: &MaterialCircuitState) -> &EquipmentPosition {
    &state.capacity_reservations.equipment
}

fn installed(state: &MaterialCircuitState) -> u64 {
    position(state).cohorts.iter().map(|row| row.units).sum()
}

/// The close of a period with people enough at the buyer.
fn step(catalog: &MaterialCatalog, state: MaterialCircuitState) -> MaterialCircuitTransition {
    babylon_material_circuit::advance_material_circuit(catalog, &support::staffed(state, 100))
        .expect("the close")
}

/// The first period a third machine can run in, of a world that never has more than three.
fn third_runs_from(world: &World) -> u64 {
    let catalog = world.catalog();
    let mut state = world.state();
    for _ in 0..12 {
        state = step(&catalog, state).state;
        if installed(&state) >= 3 {
            return position(&state)
                .cohorts
                .iter()
                .map(|row| row.usable_from_period)
                .max()
                .expect("a machine");
        }
    }
    panic!("the third machine never ran");
}

#[test]
fn a_machine_past_the_room_runs_once_its_site_s_turns_are_up() {
    assert_eq!(third_runs_from(&one_more_than_it_had(0)), 2);
    assert_eq!(third_runs_from(&one_more_than_it_had(1)), 2);
    assert_eq!(third_runs_from(&one_more_than_it_had(4)), 5);
}

#[test]
fn a_machine_on_a_site_is_paid_for_and_counted_but_nobody_works_on_it() {
    let world = one_more_than_it_had(4);
    let catalog = world.catalog();
    let first = step(&catalog, world.state());
    let row = &first.installation[0];
    assert!(row.started && row.units == 1 && row.used_hours == 0);
    assert_eq!(row.closing_carrying, row.materials_capitalized);
    let after = position(&first.state);
    assert_eq!(
        after.rooms,
        [MachineSize {
            process_id: support::process(),
            units: 3
        }]
    );
    assert!(after.pending[0].on_a_new_site());
    // It asks for no other machine: the one on the site is the third.
    let second = step(&catalog, first.state);
    let asked = &second.investment[0];
    assert_eq!(
        (
            asked.replacement_requested_units,
            asked.expansion_requested_units
        ),
        (0, 0)
    );
    assert_eq!(second.installation_decisions[0].requested_units, 0);
}

#[test]
fn a_worn_machine_is_replaced_at_once_while_a_site_is_built() {
    let mut world = one_more_than_it_had(6);
    world.machines_on_hand = 2;
    // One of the two has two periods' service left, so it is gone in the second.
    world.cohorts = vec![(1, 4), (1, 300)];
    let catalog = world.catalog();
    let first = step(&catalog, world.state());
    assert_eq!(installed(&first.state), 2);
    let second = step(&catalog, first.state);
    let row = &second.installation_decisions[0];
    assert_eq!((row.installed_units, row.pending_units), (1, 1));
    assert_eq!((row.target_units, row.started_units), (3, 1));
    assert_eq!(installed(&second.state), 2, "the worn one is replaced");
    let after = position(&second.state);
    assert_eq!(after.rooms[0].units, 3, "and takes no new site");
    assert_eq!(after.pending.len(), 1);
    assert!(after.pending[0].on_a_new_site());
}

#[test]
fn a_room_once_built_stays() {
    let mut world = one_more_than_it_had(3);
    // Every machine but the new one is worn out by the time the site is finished.
    world.cohorts = vec![(2, 12)];
    world.machines_on_hand = 4;
    let catalog = world.catalog();
    let mut state = world.state();
    for _ in 0..8 {
        state = step(&catalog, state).state;
        assert!(position(&state).rooms.iter().all(|row| row.units == 3));
    }
    // Its plan runs two by now. The room for the third is still there.
    assert_eq!(installed(&state), 2);
    assert_eq!(position(&state).pending.len(), 0);
}

#[test]
fn a_site_that_would_not_earn_the_least_return_is_not_built() {
    let growing = |site_turns: u16, least: u32| {
        let mut world = one_more_than_it_had(site_turns);
        world.machines_on_hand = 0;
        // Its plans run three machines, one past its room.
        world.plan = 6;
        world.output_price = Some(3);
        world.grant = 100;
        world.payout = Some(support::Payout {
            cap: 10_000,
            floor: 0,
        });
        world.rules = Rules {
            without_ceiling: true,
            fund: true,
            saves: true,
            ahead: true,
            growth: Some(GrowthTerms {
                least_yearly_return_bps: least,
                most_let_go_bps: 10_000,
                most_added_bps: 10_000,
                usual_use_bps: 8_000,
            }),
            ..Rules::default()
        };
        let closed = step(&world.catalog(), world.state());
        let earns = closed
            .adjustments
            .iter()
            .find_map(|row| match row {
                AdjustmentReceipt::MoneyUse(row) => Some(row.machine_yearly_bps),
                _ => None,
            })
            .expect("the rule judged it");
        (closed.investment[0].expansion_requested_units, earns)
    };
    let (added, earns) = growing(0, 500);
    assert!(added > 0);
    let earns = u32::try_from(earns).expect("it earns");
    // A machine lasts 150 turns, so 150 more on a site halve what it earns a year.
    assert!(growing(150, earns / 2 - 10).0 > 0);
    assert_eq!(growing(150, earns / 2 + 10).0, 0);
    assert!(growing(0, earns / 2 + 10).0 > 0);
}

#[test]
fn the_rooms_are_kept_with_the_state_and_come_back() {
    let world = one_more_than_it_had(4);
    let catalog = world.catalog();
    let state = step(&catalog, world.state()).state;
    let bytes = babylon_material_circuit::encode_material_circuit_state(&catalog, &state)
        .expect("it writes");
    assert_eq!(
        babylon_material_circuit::decode_material_circuit_state(&catalog, &bytes)
            .expect("it reads"),
        state
    );
    assert_eq!(bytes[bytes.len() - 8..], 3_u64.to_be_bytes());
    // A room with fewer machines than its sites hold, or of a process that builds none, is refused.
    let mut short = state.clone();
    short.capacity_reservations.equipment.rooms[0].units = 0;
    assert!(babylon_material_circuit::encode_material_circuit_state(&catalog, &short).is_err());
    assert!(babylon_material_circuit::encode_material_circuit_state(
        &one_more_than_it_had(0).catalog(),
        &state
    )
    .is_err());
    assert!(babylon_material_circuit::decode_material_circuit_state(
        &catalog,
        &bytes[..bytes.len() - 1]
    )
    .is_err());
}

#[test]
fn a_catalog_with_sites_is_another_and_one_without_keeps_its_bytes() {
    let digest = |turns| one_more_than_it_had(turns).catalog().catalog_digest();
    assert_ne!(digest(0), digest(4));
    assert_ne!(digest(4), digest(5));
}
