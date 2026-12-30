//! The fold across mechanization (PER-388): a stepped process records the hours of a batch at the step it stands
//! at, and where a step takes effect at the close its machines' service is remeasured and keeps its hours.

#[allow(
    dead_code,
    reason = "the equipment order world also supports tests this file does not run"
)]
#[path = "../../babylon-material-circuit/tests/equipment_orders/support.rs"]
mod support;

use babylon_material_circuit::{
    EquipmentCohortId, IndustryFrontier, InstallationTarget, MaterialCatalog, MaterialCircuitState,
    MaterialCircuitTransition, ProcessTechnique, ProductionCommitment,
};
use babylon_recorded_labor::{
    Carry, FoldedPeriod, LaborNode, PeriodView, ReceiptView, MICROS_PER_HOUR, MICROS_PER_UNIT,
};
use support::{Rules, World};

/// The cumulative machine factor of a step, as a business whose every step left a machine 8/9 of the batches it
/// ran before would hold it.
fn factor(step: u16) -> u64 {
    (0..step).fold(1_000_000_000, |factor, _| factor * 8_000 / 9_000)
}

fn technique(step: u16, pending: bool) -> ProcessTechnique {
    ProcessTechnique {
        process_id: support::process(),
        step,
        pending,
        machine_factor_ppb: factor(step),
        pending_machine_factor_ppb: if pending { factor(step + 1) } else { 0 },
    }
}

fn frontier(open_steps: u16, built_since_open: u64) -> IndustryFrontier {
    IndustryFrontier {
        definition_id: support::definition(),
        open_steps,
        built_since_open,
    }
}

/// A world under the switch whose batch takes ten hours at step 0.
fn mechanizing(cash: i128) -> World {
    let mut world = World::new(cash);
    world.batch_hours = 10;
    world.rules = Rules {
        mechanize: true,
        ..Rules::default()
    };
    world
}

/// The world's state with the buyer's process standing at `rows`, its industry open as far as they reach, and its
/// capacity row `capacity` batches.
fn standing(world: &World, rows: Vec<ProcessTechnique>, capacity: u64) -> MaterialCircuitState {
    let mut state = world.state();
    let position = &mut state.capacity_reservations.equipment;
    position.frontiers = rows
        .iter()
        .map(|row| row.step + u16::from(row.pending))
        .max()
        .map(|open| frontier(open, 0))
        .into_iter()
        .collect();
    position.techniques = rows;
    state.capacities[0].available_batches = capacity;
    state
}

/// The state with `hours` of labour and a commitment to make `batches` in the period it opens.
fn producing(state: MaterialCircuitState, hours: u64, batches: u64) -> MaterialCircuitState {
    let mut state = support::staffed(state, hours);
    state.production_commitments.push(ProductionCommitment {
        process_id: support::process(),
        site_id: support::buyer(),
        period: state.period,
        planned_batches: batches,
    });
    state
}

fn view<'a>(
    before: &'a MaterialCircuitState,
    closed: &'a MaterialCircuitTransition,
) -> PeriodView<'a> {
    PeriodView {
        period: before.period,
        before,
        after: &closed.state,
        receipts: ReceiptView {
            aid: &closed.aid,
            collections: &closed.collections,
            agency: &[],
            installation: &closed.installation,
            equipment_wear: &closed.equipment_wear,
            maintenance: closed.maintenance.as_ref(),
            production: &closed.production,
            adjustments: &closed.adjustments,
            dispatches: &closed.dispatches,
            losses: &closed.losses,
            arrivals: &closed.arrivals,
            handling: &closed.handling,
            local_fulfillments: &closed.local_fulfillments,
            local_transfers: &closed.local_transfers,
            procurement: &closed.procurement,
            service_outputs: &closed.service_outputs,
            service_performance: &closed.service_performance,
            household_services: &closed.household_services,
            household_wants: &closed.household_wants,
            household_consumption: &closed.household_consumption,
            common_harvests: babylon_material_circuit::common_harvests_of(&closed.orders),
        },
    }
}

/// The period closed from `before` and folded from its opening book.
fn folded(
    catalog: &MaterialCatalog,
    before: &MaterialCircuitState,
    carry: Carry,
) -> (MaterialCircuitTransition, FoldedPeriod) {
    let closed =
        babylon_material_circuit::advance_material_circuit(catalog, before).expect("the close");
    let book =
        babylon_recorded_labor::opening_book(catalog, before, carry).expect("the opening book");
    let folded = babylon_recorded_labor::fold_period(&book, catalog, &view(before, &closed), carry)
        .expect("the fold");
    (closed, folded)
}

/// The hours the fold records as worked in the buyer's process.
fn production_hours(folded: &FoldedPeriod) -> u128 {
    folded
        .edges
        .iter()
        .filter(|edge| {
            edge.destination == LaborNode::process(support::process())
                && matches!(edge.source, LaborNode::Work { .. })
        })
        .map(|edge| edge.basis.recorded_micro_hours)
        .sum()
}

#[test]
fn a_stepped_process_records_fewer_direct_hours_per_batch() {
    // One machine with one batch of service left runs one batch at any step: ten hours at step 0, nine at 1 and
    // floor(10 × 0.81) = 8 at 2.
    for (step, hours) in [(0, 10), (1, 9), (2, 8)] {
        let mut world = mechanizing(1_000);
        world.service_left = Some(1);
        let rows = (step > 0)
            .then(|| technique(step, false))
            .into_iter()
            .collect();
        let before = producing(standing(&world, rows, 1), 100, 1);
        let (closed, folded) = folded(&world.catalog(), &before, Carry::Hours);
        assert_eq!(closed.production[0].produced_batches, 1, "step {step}");
        assert_eq!(
            production_hours(&folded),
            hours * MICROS_PER_HOUR,
            "step {step}"
        );
        assert_eq!(folded.direct, hours * MICROS_PER_HOUR, "step {step}");
    }
}

#[test]
fn a_step_remeasures_cohorts_and_keeps_their_hours() {
    // Two machines with 600 batches of service left stand idle and still age four (ADR371), releasing four opening
    // units to unused service; then they take the pending step at its stored factor at the close:
    // floor(596 × 0.888…) = 529 batches, carrying the 596 opening units they still hold. Their industry has opened
    // no second step.
    let mut world = mechanizing(0);
    world.installed = 2;
    let before = standing(&world, vec![technique(0, true)], 4);
    let (closed, folded) = folded(&world.catalog(), &before, Carry::OpeningUnits);
    assert_eq!(
        closed.state.capacity_reservations.equipment.techniques,
        [technique(1, false)]
    );
    let node = LaborNode::equipment(EquipmentCohortId::from_bytes([1; 32]));
    let cohort = folded.closing[&node];
    assert_eq!(cohort.quantity, 529);
    assert_eq!(cohort.basis.recorded_micro_hours, 596 * MICROS_PER_UNIT);
    assert_eq!(folded.released, 4 * MICROS_PER_UNIT);
    assert_eq!(
        folded.closing_recorded + folded.released,
        folded.opening_recorded
    );
}

#[test]
fn the_fold_conserves_hours_across_a_step() {
    // Two machines make the plan of two batches at step 0 and a third, on hand, is installed in an hour; at the
    // close the pending step takes effect over all three at its stored factor, the new one's 300 batches remeasured
    // to 266. The machine installed opens the industry's second step, a tenth of its ten machines at the opening.
    let mut world = mechanizing(1_000);
    world.installed = 2;
    world.replacement_target = 3;
    world.machines_on_hand = 1;
    world.installation = InstallationTarget::FixedUnits(3);
    world.installation_hours = 1;
    let before = producing(standing(&world, vec![technique(0, true)], 4), 100, 2);
    for carry in [Carry::Hours, Carry::OpeningUnits] {
        let (closed, folded) = folded(&world.catalog(), &before, carry);
        let position = &closed.state.capacity_reservations.equipment;
        assert_eq!(position.techniques[0].step, 1);
        assert_eq!(position.techniques[0].machine_factor_ppb, factor(1));
        assert_eq!(position.frontiers, [frontier(2, 0)]);
        assert_eq!(closed.production[0].produced_batches, 2);
        let new = closed
            .state
            .capacity_reservations
            .equipment
            .cohorts
            .iter()
            .find(|row| row.usable_from_period == 2)
            .expect("the new cohort");
        assert_eq!(new.remaining_service_batches, 266);
        assert_eq!(
            folded.opening_recorded + folded.direct,
            folded.closing_recorded + folded.released
        );
        if carry == Carry::Hours {
            // Twenty hours of the two batches and the hour of installing.
            assert_eq!(folded.direct, 21 * MICROS_PER_HOUR);
            let installed = folded.closing
                [&LaborNode::equipment(EquipmentCohortId::from_bytes(new.id.as_bytes()))];
            assert_eq!(installed.quantity, 266);
            assert_eq!(installed.basis.recorded_micro_hours, MICROS_PER_HOUR);
        }
    }
}

/// The hours of machines the fold carries into the buyer's process.
fn machine_hours(folded: &FoldedPeriod) -> u128 {
    folded
        .edges
        .iter()
        .filter(|edge| {
            edge.destination == LaborNode::process(support::process())
                && matches!(edge.source, LaborNode::Equipment { .. })
        })
        .map(|edge| edge.basis.recorded_micro_hours)
        .sum()
}

/// Capital I ch. 25: a business that mechanizes sets more dead labour in motion with each hour of living labour.
/// Two machines run flat out, as they stood and a step on, and the stepped ones give up more of what their makers
/// put in them to each hour worked. Nothing here says what that does to the rate of profit: that is read, never
/// asserted.
#[test]
fn mechanizing_raises_the_composition() {
    let mut read = Vec::new();
    for (rows, batches) in [(vec![], 4), (vec![technique(0, true)], 3)] {
        let mut world = mechanizing(1_000);
        world.installed = 2;
        let catalog = world.catalog();
        let first = standing(&world, rows, 4);
        // The opening machines' hours are read in opening units, the period's work in hours: two books of the
        // same two periods.
        let [machines, work] = [Carry::OpeningUnits, Carry::Hours].map(|carry| {
            let (closed, one) = folded(&catalog, &first, carry);
            let second = producing(closed.state, 100, batches);
            let closed = babylon_material_circuit::advance_material_circuit(&catalog, &second)
                .expect("the second close");
            assert_eq!(closed.production[0].produced_batches, batches);
            let two = babylon_recorded_labor::fold_period(
                &one.closing,
                &catalog,
                &view(&second, &closed),
                carry,
            )
            .expect("the second fold");
            assert_eq!(
                two.opening_recorded + two.direct,
                two.closing_recorded + two.released,
                "no hour is lost or made"
            );
            two
        });
        read.push((machine_hours(&machines), production_hours(&work)));
    }
    let [(plain_c, plain_l), (stepped_c, stepped_l)] = read[..] else {
        panic!("two worlds are read");
    };
    assert!(
        stepped_l < plain_l,
        "a step takes fewer hours of work: {stepped_l} against {plain_l}"
    );
    assert!(
        stepped_c * plain_l > plain_c * stepped_l,
        "machines to living labour: {stepped_c}/{stepped_l} against {plain_c}/{plain_l}"
    );
}
