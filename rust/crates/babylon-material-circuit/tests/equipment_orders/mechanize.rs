//! Mechanization on reinvestment (PER-388): a business, at its equipment's bound or with machines idle, takes a
//! step along its process's range once its industry has opened it. The step's machine factor is worked out from
//! the business's wage and machine price so the step cuts what a unit costs by the range's 2%; it is taken where it
//! still pays and the business's realized surplus pays for the machines it needs beyond those it holds. The step is
//! recorded pending with its factor and takes effect at a later close once the machines run the plan. An industry
//! opens each next step after it has built a tenth of its opening fleet.

use super::support::{self, Rules, World};
use babylon_material_circuit::{
    IndustryFrontier, InstallationTarget, MaterialCatalog, MaterialCircuitState,
    MaterialCircuitTransition, ProcessTechnique, StaffingPolicy, StaffingPoolBinding,
    StaffingPoolId, StaffingPoolState, StaffingState, StaffingWorkSource,
    MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES, MATERIAL_CIRCUIT_STATE_SCHEMA_VERSION,
};

/// The price of a machine: over its 300 batches of service it wears 20 a batch, as much as the labour of a batch,
/// ten hours at a wage of 2.
const PRICE: i128 = 6_000;

/// The first step's factor: f = W / ((d − g) L + (1 − g) W) = 20 / (0.08 × 20 + 0.98 × 20) = 1 / 1.06, rounded down.
const FIRST: u64 = 943_396_226;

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

fn frontier(open_steps: u16, built_since_open: u64) -> IndustryFrontier {
    IndustryFrontier {
        definition_id: support::definition(),
        open_steps,
        built_since_open,
    }
}

/// A row at `step` and `factor`, with a step pending at `pending` where given.
fn technique(step: u16, factor: u64, pending: Option<u64>) -> ProcessTechnique {
    ProcessTechnique {
        process_id: support::process(),
        step,
        pending: pending.is_some(),
        machine_factor_ppb: factor,
        pending_machine_factor_ppb: pending.unwrap_or(0),
    }
}

/// The world's state with its industry open to `open` steps and the buyer's process standing at `row`, its
/// capacity row the batches its cohorts run there.
fn standing(
    world: &World,
    open: u16,
    row: Option<ProcessTechnique>,
    capacity: Option<u64>,
) -> MaterialCircuitState {
    let mut state = world.state();
    let position = &mut state.capacity_reservations.equipment;
    position.techniques = row.into_iter().collect();
    position.frontiers = vec![frontier(open, 0)];
    if let Some(capacity) = capacity {
        state.capacities[0].available_batches = capacity;
    }
    state
}

/// The world's state with its industry's first step open.
fn opened(world: &World) -> MaterialCircuitState {
    standing(world, 1, None, None)
}

fn closed(catalog: &MaterialCatalog, state: &MaterialCircuitState) -> MaterialCircuitTransition {
    babylon_material_circuit::advance_material_circuit(catalog, state).expect("the close")
}

fn techniques(closed: &MaterialCircuitTransition) -> &[ProcessTechnique] {
    &closed.state.capacity_reservations.equipment.techniques
}

fn frontiers(closed: &MaterialCircuitTransition) -> &[IndustryFrontier] {
    &closed.state.capacity_reservations.equipment.frontiers
}

#[test]
fn a_business_at_its_bound_with_surplus_records_a_pending_step() {
    // At step 1 a machine runs 2 / 1.06 = 1.887 batches: the plan of two needs two machines, one more, at 6,000.
    let world = at_its_bound(PRICE, PRICE);
    let closed = closed(&world.catalog(), &opened(&world));
    assert_eq!(
        techniques(&closed),
        [technique(0, 1_000_000_000, Some(FIRST))]
    );
    // The step does not change the recipe yet; the order aims at the machines of the step.
    assert_eq!(closed.state.capacities[0].available_batches, 2);
    assert_eq!(closed.investment[0].expansion_requested_units, 1);
    let mut off = world;
    off.rules.mechanize = false;
    let without = babylon_material_circuit::advance_material_circuit(&off.catalog(), &off.state())
        .expect("the close");
    assert_eq!(without.investment[0].expansion_requested_units, 0);
}

#[test]
fn no_business_steps_before_its_industry_opens_a_step() {
    let world = at_its_bound(PRICE, PRICE);
    let shut = closed(&world.catalog(), &world.state());
    assert_eq!(techniques(&shut), []);
    assert_eq!(shut.investment[0].expansion_requested_units, 0);
    // At step 1 with only one step open, the next is not considered either, though idle machines would run it free.
    let mut idle = at_its_bound(PRICE, PRICE);
    idle.installed = 3;
    let at_one = standing(&idle, 1, Some(technique(1, FIRST, None)), Some(5));
    assert_eq!(
        techniques(&closed(&idle.catalog(), &at_one)),
        [technique(1, FIRST, None)]
    );
}

#[test]
fn a_low_wage_steps_with_fewer_machines_than_a_high_wage() {
    // A plan of eight batches on four machines. At a wage of 2 the step's machine runs 1.887 batches and the plan
    // needs five; at a wage of 20, labour is ten times the wear and the step's factor is 20 / (16 + 19.6): the plan
    // needs ceil(8 / (2 × 0.5618)) = 8.
    let extra = |wage: i128| {
        let mut world = at_its_bound(1_000_000, PRICE);
        world.installed = 4;
        world.replacement_target = 4;
        world.plan = 8;
        world.wage = wage;
        world.maximum_purchase = 10;
        let closed = closed(&world.catalog(), &opened(&world));
        assert_eq!(techniques(&closed).len(), 1, "wage {wage}");
        (
            techniques(&closed)[0].pending_machine_factor_ppb,
            closed.investment[0].expansion_requested_units,
        )
    };
    assert_eq!(extra(2), (FIRST, 1));
    assert_eq!(extra(20), (561_797_752, 4));
}

#[test]
fn a_business_with_idle_machines_and_surplus_steps_when_it_pays() {
    // Three machines run six batches; the plan is three, so the business is under its bound with machines idle.
    // At step 1 the plan needs ceil(3 / 1.887) = 2 machines, which it holds: the step costs no machine.
    let mut world = at_its_bound(0, PRICE);
    world.installed = 3;
    world.plan = 3;
    let closed = closed(&world.catalog(), &opened(&world));
    assert_eq!(
        techniques(&closed),
        [technique(0, 1_000_000_000, Some(FIRST))]
    );
    assert_eq!(closed.investment[0].expansion_requested_units, 0);
}

#[test]
fn a_step_needs_no_machines_the_business_already_holds() {
    // Three machines run six batches and the plan is four. At step 0 the plan needs two machines and at step 1
    // three: the extra machine is one the business already holds, so a surplus short of a machine pays the step.
    let mut world = at_its_bound(PRICE - 1, PRICE);
    world.installed = 3;
    world.plan = 4;
    let closed = closed(&world.catalog(), &opened(&world));
    assert_eq!(
        techniques(&closed),
        [technique(0, 1_000_000_000, Some(FIRST))]
    );
    assert_eq!(closed.investment[0].expansion_requested_units, 0);
}

#[test]
fn a_batch_whose_hours_cannot_fall_steps_by_running_its_machines_harder() {
    // A batch of one hour stays at one: the 2% the step cuts comes from its machines, each running more batches
    // than before, so the plan needs no more machines.
    let mut world = at_its_bound(0, PRICE);
    world.batch_hours = 1;
    let closed = closed(&world.catalog(), &opened(&world));
    let rows = techniques(&closed);
    assert_eq!(rows.len(), 1);
    assert!(rows[0].pending_machine_factor_ppb > 1_000_000_000);
    assert_eq!(closed.investment[0].expansion_requested_units, 0);
}

#[test]
fn no_step_when_the_surplus_does_not_pay_the_extra_machines() {
    let short = at_its_bound(PRICE - 1, PRICE);
    assert_eq!(techniques(&closed(&short.catalog(), &opened(&short))), []);
    let enough = at_its_bound(PRICE, PRICE);
    assert_eq!(
        techniques(&closed(&enough.catalog(), &opened(&enough))),
        [technique(0, 1_000_000_000, Some(FIRST))]
    );
}

#[test]
fn the_step_takes_effect_with_its_stored_factor_once_the_fleet_runs_the_plan() {
    let pending = technique(0, 1_000_000_000, Some(FIRST));
    // One machine runs 1.887 batches at step 1, under the plan of two: the step waits for its machine.
    let one = at_its_bound(0, PRICE);
    let waiting = closed(&one.catalog(), &standing(&one, 1, Some(pending), Some(2)));
    assert_eq!(techniques(&waiting), [pending]);
    assert_eq!(waiting.state.capacities[0].available_batches, 2);
    // Two machines run floor(3.77) = 3 batches at the stored factor: the step takes effect, the factor becomes the
    // process's and the plan of two still runs.
    let mut two = at_its_bound(0, PRICE);
    two.installed = 2;
    let stepped = closed(&two.catalog(), &standing(&two, 1, Some(pending), Some(4)));
    assert_eq!(techniques(&stepped), [technique(1, FIRST, None)]);
    assert_eq!(stepped.state.capacities[0].available_batches, 3);
    // A stored factor other than the one the business would work out today is the one that runs.
    let heavy = technique(0, 1_000_000_000, Some(500_000_000));
    let stepped = closed(&two.catalog(), &standing(&two, 1, Some(heavy), Some(4)));
    assert_eq!(techniques(&stepped), [technique(1, 500_000_000, None)]);
    assert_eq!(stepped.state.capacities[0].available_batches, 2);
    // With a second step open, its idle machines run the plan at the next step too, so that step is decided at once
    // at a factor worked out from the prices at step 1: nine hours at 2 against wear of 6,000 / (300 × 0.943).
    let next = closed(&two.catalog(), &standing(&two, 2, Some(pending), Some(4)));
    let rows = techniques(&next);
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].step, rows[0].machine_factor_ppb), (1, FIRST));
    assert!(rows[0].pending);
    assert!(rows[0].pending_machine_factor_ppb < FIRST);
}

#[test]
fn cohorts_service_is_rescaled_at_the_step() {
    // Two machines with 600 batches of service left. Nothing is made in the period, but they still age four
    // batches at step 0 (ADR371): floor(596 × 0.943…) = 562 at step 1, so they live as many periods.
    let mut world = at_its_bound(0, PRICE);
    world.installed = 2;
    let pending = technique(0, 1_000_000_000, Some(FIRST));
    let stepped = closed(
        &world.catalog(),
        &standing(&world, 1, Some(pending), Some(4)),
    );
    let cohorts = &stepped.state.capacity_reservations.equipment.cohorts;
    assert_eq!(cohorts.len(), 1);
    assert_eq!(cohorts[0].remaining_service_batches, 562);
}

#[test]
fn a_mild_step_lengthens_a_machine_s_service_and_the_next_close_admits_it() {
    // A low wage gives a step whose machine runs fewer batches a period (a factor above one): two machines with
    // 600 batches of service left age four idle at step 0 (ADR371), live as many periods at 1.2 and hold
    // floor(596 × 1.2) = 715, more than their catalog life of 600. The next close reads the cohort at the
    // process's stored factor.
    let mut world = at_its_bound(0, PRICE);
    world.installed = 2;
    let pending = technique(0, 1_000_000_000, Some(1_200_000_000));
    let stepped = closed(
        &world.catalog(),
        &standing(&world, 1, Some(pending), Some(4)),
    );
    assert_eq!(techniques(&stepped), [technique(1, 1_200_000_000, None)]);
    let cohorts = &stepped.state.capacity_reservations.equipment.cohorts;
    assert_eq!(cohorts[0].remaining_service_batches, 715);
    let next = babylon_material_circuit::advance_material_circuit(&world.catalog(), &stepped.state)
        .expect("the next close admits the stepped cohort");
    assert_eq!(techniques(&next)[0].machine_factor_ppb, 1_200_000_000);
}

#[test]
fn one_step_a_period_and_never_past_max_steps() {
    // A step decided is pending: the process stays at step 0 in the period it decides.
    let world = at_its_bound(PRICE, PRICE);
    let first = closed(&world.catalog(), &opened(&world));
    assert_eq!(
        techniques(&first),
        [technique(0, 1_000_000_000, Some(FIRST))]
    );
    // A pending step takes effect one step on and no further.
    let mut two = at_its_bound(PRICE, PRICE);
    two.installed = 2;
    let pending = technique(0, 1_000_000_000, Some(FIRST));
    let stepped = closed(&two.catalog(), &standing(&two, 13, Some(pending), Some(4)));
    assert_eq!(techniques(&stepped)[0].step, 1);
    // At the last step a business at its bound with surplus takes no step.
    let last = at_its_bound(PRICE, PRICE);
    let row = technique(13, 300_000_000, None);
    let at_last = closed(&last.catalog(), &standing(&last, 13, Some(row), Some(0)));
    assert_eq!(techniques(&at_last), [row]);
}

/// A world whose buyer installs one machine on hand in the close, an hour's work, with its industry of `opening`
/// machines at the opening at `frontier`; its installed machine has `service_left` batches of service left where
/// given.
fn building(
    opening: u64,
    frontier: Option<IndustryFrontier>,
    service_left: Option<u64>,
) -> MaterialCircuitTransition {
    let mut world = World::new(1_000);
    world.rules.mechanize = true;
    world.service_left = service_left;
    world.opening_units = opening;
    world.machines_on_hand = 1;
    world.installation = InstallationTarget::FixedUnits(2);
    world.installation_hours = 1;
    let mut state = world.state();
    state.capacity_reservations.equipment.frontiers = frontier.into_iter().collect();
    let closed = babylon_material_circuit::advance_material_circuit(
        &world.catalog(),
        &support::staffed(state, 1),
    )
    .expect("the close");
    assert!(
        closed
            .state
            .capacity_reservations
            .equipment
            .cohorts
            .iter()
            .any(|row| row.usable_from_period == 2),
        "the machine is installed"
    );
    closed
}

#[test]
fn an_industry_opens_a_step_after_building_its_unlock_share() {
    // Twenty machines at the opening: the industry opens a step each time it builds two. The first machine it
    // installs counts one.
    assert_eq!(frontiers(&building(20, None, None)), [frontier(0, 1)]);
    // The second opens the first step, and the count starts again.
    assert_eq!(
        frontiers(&building(20, Some(frontier(0, 1)), None)),
        [frontier(1, 0)]
    );
    // Ten at the opening: one machine is a tenth.
    assert_eq!(
        frontiers(&building(10, Some(frontier(3, 0)), None)),
        [frontier(4, 0)]
    );
}

#[test]
fn an_industry_opens_at_most_one_step_a_close_and_none_past_its_range() {
    // Seven machines built and an eighth: four times the share of two, but one step a close, the rest carried.
    assert_eq!(
        frontiers(&building(20, Some(frontier(2, 7)), None)),
        [frontier(3, 6)]
    );
    // At the range's last step the industry opens no more; its count stands.
    assert_eq!(
        frontiers(&building(20, Some(frontier(13, 5)), None)),
        [frontier(13, 6)]
    );
}

#[test]
fn replacements_count_toward_the_next_step() {
    // The installed machine has one batch of service left: the machine installed in the close replaces it, and
    // counts like any other.
    assert_eq!(frontiers(&building(20, None, Some(1))), [frontier(0, 1)]);
    assert_eq!(
        frontiers(&building(10, Some(frontier(0, 0)), Some(1))),
        [frontier(1, 0)]
    );
}

/// The buyer's labour pool of `employed` people of one hour, for its process's production and installation.
fn pool(employed: u64) -> StaffingState {
    let binding = StaffingPoolBinding::try_new(
        StaffingPoolId::from_bytes([1; 32]),
        support::buyer(),
        support::hours(),
        employed,
        StaffingPolicy::one_period(1).expect("a policy"),
        vec![
            StaffingWorkSource::Production(support::process()),
            StaffingWorkSource::Installation(support::process()),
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
        let mut world = at_its_bound(0, PRICE);
        world.installed = 2;
        world.output_buffer = 2;
        let mut state = world.state();
        if let Some(row) = row {
            state = standing(&world, 1, Some(row), Some(4));
        }
        let catalog = world.catalog();
        let closed =
            babylon_material_circuit::close_material_period(&catalog, &support::staffed(state, 20))
                .expect("the close");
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
    assert_eq!(
        separations(Some(technique(0, 1_000_000_000, Some(FIRST)))),
        (2, 2)
    );
}

#[test]
fn the_step_is_paid_before_rise_from_one_surplus() {
    // With accumulation from surplus too: the step's machine is paid first from the grant, and the rest reaches
    // for whole machines. A grant of one machine pays the step and nothing more; one of two pays the step and one
    // more.
    for (grant, expansion) in [(PRICE, 1), (2 * PRICE, 2)] {
        let mut world = at_its_bound(grant, PRICE);
        world.rules.from_surplus = true;
        let closed = closed(&world.catalog(), &opened(&world));
        assert_eq!(
            techniques(&closed),
            [technique(0, 1_000_000_000, Some(FIRST))],
            "grant {grant}"
        );
        assert_eq!(
            closed.investment[0].expansion_requested_units, expansion,
            "grant {grant}"
        );
    }
}

#[test]
fn without_the_switch_every_byte_is_the_same() {
    // A close where no step is open is the same with the switch and without it, but for the catalog digest the
    // state names.
    let on = at_its_bound(10 * PRICE, PRICE);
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
        babylon_material_circuit::encode_material_circuit_state(catalog, state)
            .expect("the state encodes")
    };
    let (a, b) = (
        bytes(&on.catalog(), &with.state),
        bytes(&off.catalog(), &without.state),
    );
    assert_eq!(a[..digest], b[..digest]);
    assert_eq!(a[digest + 32..], b[digest + 32..]);
    // Without the switch a business that a step would pay takes none, and its state writes today's version.
    let mut paying = at_its_bound(PRICE, PRICE);
    paying.rules.mechanize = false;
    let closed = closed(&paying.catalog(), &paying.state());
    assert_eq!(techniques(&closed), []);
    let written = bytes(&paying.catalog(), &closed.state);
    assert_eq!(
        u16::from_be_bytes([written[digest - 2], written[digest - 1]]),
        MATERIAL_CIRCUIT_STATE_SCHEMA_VERSION
    );
}
