//! Mechanization on reinvestment (PER-388): a business, at its equipment's bound or with machines idle, takes a
//! step along its process's range when the step lowers what a unit costs it and its realized surplus pays for the
//! machines the step needs beyond those it holds. The step is recorded pending and takes effect at a later close once the machines run
//! the plan.

use super::support::{buyer, hours, process, staffed, Rules, World};
use babylon_material_circuit::{
    advance_material_circuit, close_material_period, encode_material_circuit_state,
    MaterialCatalog, MaterialCircuitState, MaterialCircuitTransition, ProcessTechnique,
    StaffingPolicy, StaffingPoolBinding, StaffingPoolId, StaffingPoolState, StaffingState,
    StaffingWorkSource, MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES, MATERIAL_CIRCUIT_STATE_SCHEMA_VERSION,
};

/// One machine of two batches running the plan of two, a batch of ten hours at a wage of 2, machines at `price`
/// and a grant of `grant` as the period's income; the switch on and no ceiling on the machines held.
fn at_its_bound(grant: i128, price: i128) -> World {
    let mut world = World::new(1_000);
    world.replacement_target = 1;
    world.batch_hours = 10;
    world.grant = grant;
    world.makers[0].price = price;
    world.rules = Rules {
        mechanize: true,
        without_ceiling: true,
        ..Rules::default()
    };
    world
}

fn technique(step: u16, pending: bool) -> ProcessTechnique {
    ProcessTechnique {
        process_id: process(),
        step,
        pending,
    }
}

/// The world's state with the buyer's process standing at `row`, its capacity row the batches its cohorts run
/// there.
fn standing(world: &World, row: ProcessTechnique, capacity: u64) -> MaterialCircuitState {
    let mut state = world.state();
    state.capacity_reservations.equipment.techniques = vec![row];
    state.capacities[0].available_batches = capacity;
    state
}

fn closed(catalog: &MaterialCatalog, state: &MaterialCircuitState) -> MaterialCircuitTransition {
    advance_material_circuit(catalog, state).expect("the close")
}

fn techniques(closed: &MaterialCircuitTransition) -> &[ProcessTechnique] {
    &closed.state.capacity_reservations.equipment.techniques
}

#[test]
fn a_business_at_its_bound_with_surplus_records_a_pending_step() {
    // The hour a step saves is worth 2 a batch; the machine's wear rises from 20 / 300 to 20 / 266 a batch. Two
    // machines run the plan at step 1, so the step needs one more, at 20, of the grant's 100.
    let world = at_its_bound(100, 20);
    let closed = closed(&world.catalog(), &world.state());
    assert_eq!(techniques(&closed), [technique(0, true)]);
    // The step does not change the recipe yet; the order aims at the machines of the step.
    assert_eq!(closed.state.capacities[0].available_batches, 2);
    assert_eq!(closed.investment[0].expansion_requested_units, 1);
    let mut off = world;
    off.rules.mechanize = false;
    let without = advance_material_circuit(&off.catalog(), &off.state()).expect("the close");
    assert_eq!(without.investment[0].expansion_requested_units, 0);
}

#[test]
fn a_business_with_idle_machines_and_surplus_steps_when_it_pays() {
    // Three machines run six batches; the plan is three, so the business is under its bound with machines idle.
    // At step 1 the plan needs ceil(3 / 1.777…) = 2 machines, which it holds: the step costs no machine.
    let mut world = at_its_bound(100, 20);
    world.installed = 3;
    world.plan = 3;
    let closed = closed(&world.catalog(), &world.state());
    assert_eq!(techniques(&closed), [technique(0, true)]);
    assert_eq!(closed.investment[0].expansion_requested_units, 0);
}

#[test]
fn a_step_needs_no_machines_the_business_already_holds() {
    // Three machines run six batches and the plan is four. At step 0 the plan needs two machines and at step 1
    // three: the extra machine is one the business already holds, so a surplus of 19, short of a machine at 20,
    // pays the step.
    let mut world = at_its_bound(19, 20);
    world.installed = 3;
    world.plan = 4;
    let closed = closed(&world.catalog(), &world.state());
    assert_eq!(techniques(&closed), [technique(0, true)]);
    assert_eq!(closed.investment[0].expansion_requested_units, 0);
}

#[test]
fn no_step_when_the_next_unit_cost_is_not_lower() {
    // At 5,000 a machine the wear a step adds, 5,000 / 266 - 5,000 / 300 = 2.13 a batch, is more than the 2 its
    // hour saves; the grant would pay for the machine.
    let world = at_its_bound(10_000, 5_000);
    let closed = closed(&world.catalog(), &world.state());
    assert_eq!(techniques(&closed), []);
    assert_eq!(closed.investment[0].expansion_requested_units, 0);
}

#[test]
fn no_step_when_the_surplus_does_not_pay_the_extra_machines() {
    let short = at_its_bound(19, 20);
    assert_eq!(techniques(&closed(&short.catalog(), &short.state())), []);
    let enough = at_its_bound(20, 20);
    assert_eq!(
        techniques(&closed(&enough.catalog(), &enough.state())),
        [technique(0, true)]
    );
}

#[test]
fn the_step_takes_effect_once_the_fleet_runs_the_plan_and_output_does_not_fall() {
    // One machine runs 1.777… batches at step 1, under the plan of two: the step waits for its machine.
    let one = at_its_bound(0, 20);
    let waiting = closed(&one.catalog(), &standing(&one, technique(0, true), 2));
    assert_eq!(techniques(&waiting), [technique(0, true)]);
    assert_eq!(waiting.state.capacities[0].available_batches, 2);
    // Two machines run three batches at step 1: the step takes effect and the plan of two still runs. Its two
    // machines, idle past the plan, run it at step 2 as well, so the next step costs no machine and is decided at
    // once.
    let mut two = at_its_bound(0, 20);
    two.installed = 2;
    let stepped = closed(&two.catalog(), &standing(&two, technique(0, true), 4));
    assert_eq!(techniques(&stepped), [technique(1, true)]);
    assert_eq!(stepped.state.capacities[0].available_batches, 3);
}

#[test]
fn cohorts_service_is_rescaled_at_the_step() {
    // Two machines with 600 batches of service left: floor(600 × 0.888…) = 533 at step 1, so they live as many
    // periods. Nothing is made in the period, so nothing wears.
    let mut world = at_its_bound(0, 20);
    world.installed = 2;
    let stepped = closed(&world.catalog(), &standing(&world, technique(0, true), 4));
    let cohorts = &stepped.state.capacity_reservations.equipment.cohorts;
    assert_eq!(cohorts.len(), 1);
    assert_eq!(cohorts[0].remaining_service_batches, 533);
}

#[test]
fn one_step_a_period_and_never_past_max_steps() {
    // A step decided is pending: the process stays at step 0 in the period it decides.
    let world = at_its_bound(100, 20);
    let first = closed(&world.catalog(), &world.state());
    assert_eq!(techniques(&first), [technique(0, true)]);
    // A pending step takes effect one step on and no further.
    let mut two = at_its_bound(100, 20);
    two.installed = 2;
    let stepped = closed(&two.catalog(), &standing(&two, technique(0, true), 4));
    assert_eq!(techniques(&stepped)[0].step, 1);
    // At the last step a business at its bound with surplus takes no step: one machine runs no batch there.
    let last = at_its_bound(100, 20);
    let at_last = closed(&last.catalog(), &standing(&last, technique(13, false), 0));
    assert_eq!(techniques(&at_last), [technique(13, false)]);
}

/// The buyer's labour pool of `employed` people of one hour, for its process's production and installation.
fn pool(employed: u64) -> StaffingState {
    let binding = StaffingPoolBinding::try_new(
        StaffingPoolId::from_bytes([1; 32]),
        buyer(),
        hours(),
        employed,
        StaffingPolicy::one_period(1).expect("a policy"),
        vec![
            StaffingWorkSource::Production(process()),
            StaffingWorkSource::Installation(process()),
        ],
    )
    .expect("a binding");
    StaffingState::try_new(
        1,
        vec![StaffingPoolState::try_new(binding, employed, 0, 0).expect("a pool")],
    )
    .expect("a staffing state")
}

#[test]
fn the_step_releases_workers_to_the_reserve() {
    // Twenty people work the plan of two batches of ten hours. Where the step takes effect the next plan of two
    // batches asks nine hours each: two people go to the reserve.
    let separations = |row: Option<ProcessTechnique>| {
        let mut world = at_its_bound(0, 20);
        world.installed = 2;
        world.output_buffer = 2;
        let mut state = world.state();
        if let Some(row) = row {
            state = standing(&world, row, 4);
        }
        let catalog = world.catalog();
        let closed = close_material_period(&catalog, &staffed(state, 20)).expect("the close");
        let people = pool(20);
        let bindings: Vec<_> = people
            .pools()
            .iter()
            .map(|row| row.binding().clone())
            .collect();
        let requests = closed
            .staffing_requests(&catalog, &bindings)
            .expect("the requests");
        let next =
            babylon_material_circuit::advance_staffing(&people, &requests).expect("staffing");
        (
            next.receipts()[0].separations(),
            next.receipts()[0].closing_reserve(),
        )
    };
    assert_eq!(separations(None), (0, 0));
    assert_eq!(separations(Some(technique(0, true))), (2, 2));
}

#[test]
fn the_step_is_paid_before_rise_from_one_surplus() {
    // With accumulation from surplus too: the step's machine is paid first from the grant, and the rest reaches
    // for whole machines. A grant of 20 pays the step and nothing more; one of 40 pays the step and one more.
    for (grant, expansion) in [(20, 1), (40, 2)] {
        let mut world = at_its_bound(grant, 20);
        world.rules.from_surplus = true;
        let closed = closed(&world.catalog(), &world.state());
        assert_eq!(techniques(&closed), [technique(0, true)], "grant {grant}");
        assert_eq!(
            closed.investment[0].expansion_requested_units, expansion,
            "grant {grant}"
        );
    }
}

#[test]
fn without_the_switch_every_byte_is_the_same() {
    // A close where no step pays is the same with the switch and without it, but for the catalog digest the state
    // names.
    let on = at_its_bound(10_000, 5_000);
    let mut off = on.clone();
    off.rules.mechanize = false;
    let (with, without) = (
        closed(&on.catalog(), &on.state()),
        closed(&off.catalog(), &off.state()),
    );
    assert_eq!(with.investment, without.investment);
    assert_eq!(with.installation_decisions, without.installation_decisions);
    assert_eq!(with.money_transfers, without.money_transfers);
    assert_eq!(with.income, without.income);
    let digest = MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES.len() + 3;
    let bytes = |catalog: &MaterialCatalog, state: &MaterialCircuitState| {
        encode_material_circuit_state(catalog, state).expect("the state encodes")
    };
    let (a, b) = (
        bytes(&on.catalog(), &with.state),
        bytes(&off.catalog(), &without.state),
    );
    assert_eq!(a[..digest], b[..digest]);
    assert_eq!(a[digest + 32..], b[digest + 32..]);
    // Without the switch a business that a step would pay takes none, and its state writes today's version.
    let mut paying = at_its_bound(100, 20);
    paying.rules.mechanize = false;
    let closed = closed(&paying.catalog(), &paying.state());
    assert_eq!(techniques(&closed), []);
    let written = bytes(&paying.catalog(), &closed.state);
    assert_eq!(
        u16::from_be_bytes([written[digest - 2], written[digest - 1]]),
        MATERIAL_CIRCUIT_STATE_SCHEMA_VERSION
    );
}
