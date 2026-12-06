//! The projection of a period where a process has stepped along its mechanization range, or takes a step at its
//! close (PER-388): the hours of its batches at the step it stood at, its machines' wear by the cohorts' shares,
//! a new machine's service at that step, and the cohorts tracked to the close remeasured where the step changed.

use babylon_material_circuit::{
    IndustryFrontier, InstallationTarget, MaterialCatalog, MaterialCircuitState, ProcessTechnique,
    ProductionCommitment,
};
use babylon_tick::material_world::{self, MaterialTickReceipts, MaterialWorldRegister};

use crate::michigan_economy;
use crate::production_observation::ProductionLaborAccount;

#[allow(
    dead_code,
    reason = "the equipment order world also supports tests this file does not run"
)]
#[path = "../../../babylon-material-circuit/tests/equipment_orders/support.rs"]
mod support;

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

/// A world under the switch whose batch takes ten hours at step 0.
fn mechanizing() -> World {
    let mut world = World::new(1_000);
    world.batch_hours = 10;
    world.rules = Rules {
        mechanize: true,
        ..Rules::default()
    };
    world
}

/// The world's state standing at `row`, its capacity row `capacity`, with `hours` of labour and a commitment
/// to make `batches`.
fn opening(
    world: &World,
    row: ProcessTechnique,
    capacity: u64,
    hours: u64,
    batches: u64,
) -> MaterialCircuitState {
    let mut state = world.state();
    let position = &mut state.capacity_reservations.equipment;
    position.techniques = vec![row];
    // The industry has opened the step the row stands at, or the one pending.
    position.frontiers = vec![IndustryFrontier {
        definition_id: support::definition(),
        open_steps: row.step + u16::from(row.pending),
        built_since_open: 0,
    }];
    state.capacities[0].available_batches = capacity;
    let mut state = support::staffed(state, hours);
    state.production_commitments.push(ProductionCommitment {
        process_id: support::process(),
        site_id: support::buyer(),
        period: 1,
        planned_batches: batches,
    });
    state
}

/// The period closed by the register: its opening, its close and its receipts.
fn closed(
    catalog: &MaterialCatalog,
    state: MaterialCircuitState,
) -> (
    MaterialCircuitState,
    MaterialCircuitState,
    MaterialTickReceipts,
) {
    let opening = MaterialWorldRegister::try_new(catalog, state.period - 1, state)
        .expect("the register admits the world");
    let next = opening.prepare_next(catalog).expect("the close");
    (
        opening.state().clone(),
        next.register().state().clone(),
        material_world::decode_material_receipts(next.receipt_bytes())
            .expect("the receipts decode"),
    )
}

/// The hours the buyer's labour used in the period, as the labour accounts project them.
fn used_hours(catalog: &MaterialCatalog, state: MaterialCircuitState) -> u64 {
    let (prior, current, receipt) = closed(catalog, state);
    let accounts: Vec<ProductionLaborAccount> =
        super::labor::project_labor_accounts(catalog, &current, Some(&prior), Some(&receipt))
            .expect("the period projects");
    let (site, unit) = (
        michigan_economy::digest_hex(&support::buyer().as_bytes()),
        michigan_economy::digest_hex(&support::hours().as_bytes()),
    );
    accounts
        .iter()
        .find(|row| row.site_id == site && row.unit_id == unit)
        .and_then(|row| row.completed.as_ref())
        .expect("the buyer's completed labour")
        .used
}

#[test]
fn a_mechanized_period_projects() {
    // Three machines at step 1 run floor(3 × 2 × 0.888…) = 5 batches of nine hours, worn 1, 2 and 2.
    let mut world = mechanizing();
    world.cohorts = vec![(1, 300), (1, 300), (1, 300)];
    world.installed = 3;
    world.replacement_target = 3;
    world.plan = 5;
    let stepped = opening(&world, technique(1, false), 5, 45, 5);
    assert_eq!(used_hours(&world.catalog(), stepped), 45);
    // Two machines make two batches of ten hours while the step is pending and a third is installed in an hour;
    // the step takes effect at the close at its stored factor, each cohort's service remeasured, the new one's 300
    // to 266. The machine installed opens a second step, a tenth of the industry's ten opening machines, but the
    // next step's machines, at the world's cheap labour, cost more than the period's surplus: none is decided.
    let mut world = mechanizing();
    world.installed = 2;
    world.replacement_target = 3;
    world.machines_on_hand = 1;
    world.installation = InstallationTarget::FixedUnits(3);
    world.installation_hours = 1;
    let taking = opening(&world, technique(0, true), 4, 100, 2);
    let (_, current, _) = closed(&world.catalog(), taking.clone());
    assert_eq!(
        current.capacity_reservations.equipment.techniques,
        [technique(1, false)]
    );
    assert_eq!(
        current.capacity_reservations.equipment.frontiers[0].open_steps,
        2
    );
    assert_eq!(used_hours(&world.catalog(), taking), 21);
}
