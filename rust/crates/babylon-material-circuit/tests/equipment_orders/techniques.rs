//! The step each process stands at along its mechanization range and how far each industry has opened it
//! (PER-388): sparse rows at the end of the state, written only where there are any, under their own state
//! versions. A process's machine factor is stored with its row.

use super::support::{self, Rules, World};
use babylon_material_circuit::{
    AccountClaim, AccountClaimKind, AccountId, Bill, CircuitAccounting, ClosedMaterialPeriod,
    HistoricalCostBook, IndustryFrontier, InstallationTarget, MaterialCatalog,
    MaterialCircuitError, MaterialCircuitState, PeriodCloseInputs, ProcessGround, ProcessId,
    ProcessTechnique, ProductionCommitment, StaffingPolicy, StaffingPoolBinding, StaffingPoolId,
    StaffingPoolState, StaffingState, StaffingWorkSource,
    MATERIAL_CIRCUIT_BILLS_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_BILLS_TECHNIQUES_STATE_SCHEMA_VERSION, MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES,
    MATERIAL_CIRCUIT_STATE_SCHEMA_VERSION, MATERIAL_CIRCUIT_TECHNIQUES_STATE_SCHEMA_VERSION,
    MAX_HOURS_FACTOR_PPB,
};

/// Where the state's version is written.
const VERSION_AT: usize = MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES.len() + 1;

/// Ten machines with four batches of service left between them run four batches a period at every step of the
/// range, so a state's capacity row stands whatever step its rows name.
fn plain() -> World {
    let mut world = World::new(40);
    world.installed = 10;
    world.service_left = Some(4);
    world
}

fn mechanizing() -> World {
    let mut world = plain();
    world.rules = Rules {
        mechanize: true,
        ..Rules::default()
    };
    world
}

fn version(bytes: &[u8]) -> u16 {
    u16::from_be_bytes(
        bytes[VERSION_AT..VERSION_AT + 2]
            .try_into()
            .expect("two bytes"),
    )
}

/// `state` with these techniques, and its industry open as far as they reach (up to the range's 13 steps).
fn with(state: &MaterialCircuitState, techniques: Vec<ProcessTechnique>) -> MaterialCircuitState {
    let open = techniques
        .iter()
        .map(|row| (row.step + u16::from(row.pending)).min(13))
        .max();
    with_frontier(
        state,
        techniques,
        open.map(|open_steps| frontier(open_steps, 0)),
    )
}

fn with_frontier(
    state: &MaterialCircuitState,
    techniques: Vec<ProcessTechnique>,
    frontier: Option<IndustryFrontier>,
) -> MaterialCircuitState {
    let mut state = state.clone();
    let position = &mut state.capacity_reservations.equipment;
    position.techniques = techniques;
    position.frontiers = frontier.into_iter().collect();
    state
}

fn frontier(open_steps: u16, built_since_open: u64) -> IndustryFrontier {
    IndustryFrontier {
        definition_id: support::definition(),
        open_steps,
        built_since_open,
    }
}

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

/// The bytes of a state's techniques and frontiers as its last tail.
fn tail(state: &MaterialCircuitState) -> Vec<u8> {
    let position = &state.capacity_reservations.equipment;
    let count = |n: usize| u32::try_from(n).expect("few rows").to_be_bytes();
    let mut out = count(position.techniques.len()).to_vec();
    for row in &position.techniques {
        out.extend_from_slice(&row.process_id.as_bytes());
        out.extend_from_slice(&row.step.to_be_bytes());
        out.push(u8::from(row.pending));
        out.extend_from_slice(&row.machine_factor_ppb.to_be_bytes());
        out.extend_from_slice(&row.pending_machine_factor_ppb.to_be_bytes());
    }
    out.extend_from_slice(&count(position.frontiers.len()));
    for row in &position.frontiers {
        out.extend_from_slice(&row.definition_id.as_bytes());
        out.extend_from_slice(&row.open_steps.to_be_bytes());
        out.extend_from_slice(&row.built_since_open.to_be_bytes());
    }
    out.extend_from_slice(&count(position.grounds.len()));
    for row in &position.grounds {
        out.extend_from_slice(&row.process_id.as_bytes());
        out.extend_from_slice(&row.hours_factor_ppb.to_be_bytes());
    }
    out
}

fn encoded(catalog: &MaterialCatalog, state: &MaterialCircuitState) -> Vec<u8> {
    babylon_material_circuit::encode_material_circuit_state(catalog, state)
        .expect("the state encodes")
}

#[test]
fn a_state_without_techniques_writes_todays_version_and_bytes() {
    let plain = plain();
    let switch = mechanizing();
    let plain_bytes = encoded(&plain.catalog(), &plain.state());
    let catalog = switch.catalog();
    let bytes = encoded(&catalog, &switch.state());
    assert_eq!(version(&bytes), MATERIAL_CIRCUIT_STATE_SCHEMA_VERSION);
    // Only the catalog digest the header names differs.
    let digest = VERSION_AT + 2;
    assert_eq!(bytes[..digest], plain_bytes[..digest]);
    assert_eq!(bytes[digest..digest + 32], catalog.catalog_digest());
    assert_eq!(bytes[digest + 32..], plain_bytes[digest + 32..]);
}

#[test]
fn each_technique_version_round_trips() {
    let world = mechanizing();
    let catalog = world.catalog();
    let without = encoded(&catalog, &world.state());
    for state in [
        with(&world.state(), vec![technique(1, false)]),
        with(&world.state(), vec![technique(0, true)]),
        with(&world.state(), vec![technique(12, true)]),
        with(&world.state(), vec![technique(13, false)]),
        // An industry that has built machines toward a step and opened none, before any business steps.
        with_frontier(&world.state(), vec![], Some(frontier(0, 3))),
        with_frontier(&world.state(), vec![], Some(frontier(2, 7))),
        with_frontier(
            &world.state(),
            vec![technique(1, true)],
            Some(frontier(5, 1)),
        ),
    ] {
        let bytes = encoded(&catalog, &state);
        assert_eq!(
            version(&bytes),
            MATERIAL_CIRCUIT_TECHNIQUES_STATE_SCHEMA_VERSION
        );
        assert_eq!(MATERIAL_CIRCUIT_TECHNIQUES_STATE_SCHEMA_VERSION, 29);
        let rows_tail = tail(&state);
        assert_eq!(bytes[bytes.len() - rows_tail.len()..], rows_tail[..]);
        assert_eq!(
            bytes[VERSION_AT + 2..bytes.len() - rows_tail.len()],
            without[VERSION_AT + 2..],
            "every other byte is the state's without the rows"
        );
        let decoded = babylon_material_circuit::decode_material_circuit_state(&catalog, &bytes)
            .expect("the state decodes");
        assert_eq!(decoded, state);
        assert_eq!(encoded(&catalog, &decoded), bytes);
    }
}

/// `state` with a bill of $50 the buyer owes the first maker, the maker's asset and the buyer's debt in their
/// retained earnings (PER-393).
fn with_a_bill(state: &MaterialCircuitState) -> MaterialCircuitState {
    let mut state = state.clone();
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("the world is monetary")
    };
    let owed = 50_000_000;
    let mut costs = economy.costs.snapshot();
    for (site, value) in [(support::maker(0), owed), (support::buyer(), -owed)] {
        let row = costs
            .accounts
            .iter_mut()
            .find(|row| row.account == AccountId::Site(site))
            .expect("the site has a capital account");
        row.retained_earnings = support::money(row.retained_earnings.micro_units() + value);
    }
    economy.costs = HistoricalCostBook::from_snapshot(costs).expect("the book opens");
    economy.financial.bills = vec![Bill {
        creditor: support::maker(0),
        debtor: support::buyer(),
        due: support::money(owed),
        overdue: support::money(0),
    }];
    state
}

#[test]
fn a_bill_is_listed_as_its_maker_s_claim_on_its_buyer() {
    let world = mechanizing();
    assert_eq!(world.state().account_claims().expect("the claims"), vec![]);
    assert_eq!(
        with_a_bill(&world.state())
            .account_claims()
            .expect("the claims"),
        vec![AccountClaim {
            kind: AccountClaimKind::Bill,
            creditor: AccountId::Site(support::maker(0)),
            debtor: AccountId::Site(support::buyer()),
            amount: support::money(50_000_000),
        }]
    );
}

#[test]
fn a_state_with_bills_and_techniques_writes_the_rows_after_the_bills() {
    let world = mechanizing();
    let catalog = world.catalog();
    let billed = with_a_bill(&world.state());
    let billed_bytes = encoded(&catalog, &billed);
    assert_eq!(
        version(&billed_bytes),
        MATERIAL_CIRCUIT_BILLS_STATE_SCHEMA_VERSION
    );
    let state = with(&billed, vec![technique(3, true)]);
    let bytes = encoded(&catalog, &state);
    assert_eq!(
        version(&bytes),
        MATERIAL_CIRCUIT_BILLS_TECHNIQUES_STATE_SCHEMA_VERSION
    );
    assert_eq!(MATERIAL_CIRCUIT_BILLS_TECHNIQUES_STATE_SCHEMA_VERSION, 33);
    // Every byte but the version is the billed state's, then the rows as the frame's last tail.
    let rows_tail = tail(&state);
    assert_eq!(bytes[..VERSION_AT], billed_bytes[..VERSION_AT]);
    assert_eq!(
        bytes[VERSION_AT + 2..bytes.len() - rows_tail.len()],
        billed_bytes[VERSION_AT + 2..]
    );
    assert_eq!(bytes[bytes.len() - rows_tail.len()..], rows_tail[..]);
    let decoded = babylon_material_circuit::decode_material_circuit_state(&catalog, &bytes)
        .expect("the state decodes");
    assert_eq!(decoded, state);
    assert_eq!(encoded(&catalog, &decoded), bytes);
    // The billed version without its rows, or the rows' version without its bills, is refused.
    let mut short = bytes.clone();
    short[VERSION_AT..VERSION_AT + 2]
        .copy_from_slice(&MATERIAL_CIRCUIT_BILLS_STATE_SCHEMA_VERSION.to_be_bytes());
    assert!(babylon_material_circuit::decode_material_circuit_state(&catalog, &short).is_err());
    let mut unbilled = bytes;
    unbilled[VERSION_AT..VERSION_AT + 2]
        .copy_from_slice(&MATERIAL_CIRCUIT_TECHNIQUES_STATE_SCHEMA_VERSION.to_be_bytes());
    assert!(babylon_material_circuit::decode_material_circuit_state(&catalog, &unbilled).is_err());
}

#[test]
fn technique_rows_under_a_catalog_without_the_switch_are_refused() {
    let plain = plain();
    for refused in [
        with(&plain.state(), vec![technique(1, false)]),
        with_frontier(&plain.state(), vec![], Some(frontier(0, 1))),
    ] {
        assert_eq!(
            babylon_material_circuit::encode_material_circuit_state(&plain.catalog(), &refused),
            Err(MaterialCircuitError::EquipmentInvariant)
        );
    }
    let world = mechanizing();
    let catalog = world.catalog();
    let mut wrong_factor = technique(0, true);
    wrong_factor.machine_factor_ppb = 999_999_999;
    let mut no_pending_factor = technique(2, true);
    no_pending_factor.pending_machine_factor_ppb = 0;
    let mut stray_pending_factor = technique(2, false);
    stray_pending_factor.pending_machine_factor_ppb = 5;
    let mut no_factor = technique(2, false);
    no_factor.machine_factor_ppb = 0;
    for refused in [
        with(&world.state(), vec![technique(14, false)]),
        with(&world.state(), vec![technique(13, true)]),
        with(
            &world.state(),
            vec![technique(1, false), technique(2, false)],
        ),
        with(&world.state(), vec![wrong_factor]),
        with(&world.state(), vec![no_pending_factor]),
        with(&world.state(), vec![stray_pending_factor]),
        with(&world.state(), vec![no_factor]),
        // A step past those its industry has opened, a pending one past them, or no frontier at all.
        with_frontier(
            &world.state(),
            vec![technique(3, false)],
            Some(frontier(2, 0)),
        ),
        with_frontier(
            &world.state(),
            vec![technique(2, true)],
            Some(frontier(2, 0)),
        ),
        with_frontier(&world.state(), vec![technique(1, false)], None),
        // An industry open past its range's last step.
        with_frontier(&world.state(), vec![], Some(frontier(14, 0))),
    ] {
        assert!(
            babylon_material_circuit::encode_material_circuit_state(&catalog, &refused).is_err(),
            "{:?}",
            refused.capacity_reservations.equipment
        );
    }
    let mut other = technique(1, false);
    other.process_id = ProcessId::from_bytes([2; 32]);
    assert!(
        babylon_material_circuit::encode_material_circuit_state(
            &catalog,
            &with(&world.state(), vec![other])
        )
        .is_err(),
        "a process without a range"
    );
}

#[test]
fn a_step_zero_row_that_is_not_pending_is_noncanonical() {
    let world = mechanizing();
    let catalog = world.catalog();
    let bytes = encoded(&catalog, &with(&world.state(), vec![technique(1, false)]));
    // The technique's row ends 50 bytes before the frame, its frontiers' count and row and the grounds'
    // count after it: its step, pending mark and factors are its last 19 bytes. A row at step 0, the catalog's factor and nothing pending.
    let mut zero = bytes.clone();
    let step = zero.len() - 50 - 19;
    zero[step..step + 2].copy_from_slice(&0_u16.to_be_bytes());
    zero[step + 3..step + 11].copy_from_slice(&1_000_000_000_u64.to_be_bytes());
    assert_eq!(
        babylon_material_circuit::decode_material_circuit_state(&catalog, &zero).map(|_| ()),
        Err(MaterialCircuitError::WireNoncanonical)
    );
    // Encoding such a row leaves it out: a step of 0 and nothing pending is the catalog's technique. So is a
    // frontier with no step open and nothing built.
    assert_eq!(
        encoded(
            &catalog,
            &with_frontier(
                &world.state(),
                vec![technique(0, false)],
                Some(frontier(0, 0))
            )
        ),
        encoded(&catalog, &world.state())
    );
    // A version that names rows the frame does not carry, or a frame with rows its version does not name.
    let mut unnamed = bytes.clone();
    unnamed[VERSION_AT..VERSION_AT + 2]
        .copy_from_slice(&MATERIAL_CIRCUIT_STATE_SCHEMA_VERSION.to_be_bytes());
    assert!(babylon_material_circuit::decode_material_circuit_state(&catalog, &unnamed).is_err());
    let mut empty = encoded(&catalog, &world.state());
    empty[VERSION_AT..VERSION_AT + 2]
        .copy_from_slice(&MATERIAL_CIRCUIT_TECHNIQUES_STATE_SCHEMA_VERSION.to_be_bytes());
    assert!(babylon_material_circuit::decode_material_circuit_state(&catalog, &empty).is_err());
    empty.extend_from_slice(&[0; 12]);
    assert_eq!(
        babylon_material_circuit::decode_material_circuit_state(&catalog, &empty).map(|_| ()),
        Err(MaterialCircuitError::WireVersion),
        "no rows is today's version"
    );
}

/// A mechanizing world whose batch takes ten hours at step 0, at `step`: its one machine has three batches of
/// service left and ages two in the period, run or idle (ADR371), so it has one batch to run the next period at any
/// step; cash for its wages, and a free cash rule to read its need.
fn ten_hour_batches(step: u16) -> (MaterialCatalog, MaterialCircuitState) {
    let mut world = mechanizing();
    world.installed = 1;
    world.cash = 1_000;
    world.batch_hours = 10;
    world.service_left = Some(3);
    world.output_buffer = 5;
    world.rules.free_cash = true;
    let mut state = with(
        &world.state(),
        (step > 0)
            .then(|| technique(step, false))
            .into_iter()
            .collect(),
    );
    // The machine runs two batches at step 0 and floor(2 × 0.888…) = 1 at a step on.
    state.capacities[0].available_batches = if step == 0 { 2 } else { 1 };
    (world.catalog(), state)
}

/// The world's one staffing pool: the buyer's labour, for its process's production and installation.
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

/// The hours the closed period asks of the buyer's production for the next.
fn production_hours(catalog: &MaterialCatalog, state: &MaterialCircuitState) -> u64 {
    let closed =
        babylon_material_circuit::close_material_period(catalog, state).expect("the close");
    asked(catalog, &closed)
}

fn asked(catalog: &MaterialCatalog, closed: &ClosedMaterialPeriod) -> u64 {
    let bindings: Vec<_> = pool(0)
        .pools()
        .iter()
        .map(|row| row.binding().clone())
        .collect();
    closed
        .staffing_requests(catalog, &bindings)
        .expect("the requests")
        .into_iter()
        .find(|row| row.work_source() == StaffingWorkSource::Production(support::process()))
        .expect("the production request")
        .hours()
}

#[test]
fn a_stepped_process_asks_fewer_hours_per_batch() {
    // One batch of ten hours; a step cuts a tenth: nine, then floor(10 × 0.81) = 8.
    for (step, hours) in [(0, 10), (1, 9), (2, 8)] {
        let (catalog, state) = ten_hour_batches(step);
        assert_eq!(production_hours(&catalog, &state), hours, "step {step}");
    }
}

#[test]
fn a_stepped_batch_books_the_wages_of_its_hours() {
    let capitalized = |step| {
        let (catalog, state) = ten_hour_batches(step);
        let mut state = support::staffed(state, 100);
        state.production_commitments.push(ProductionCommitment {
            process_id: support::process(),
            site_id: support::buyer(),
            period: 1,
            planned_batches: 1,
        });
        let closed = babylon_material_circuit::advance_material_circuit(&catalog, &state)
            .expect("the close");
        assert_eq!(closed.production[0].produced_batches, 1);
        closed
            .income
            .iter()
            .find(|row| row.account == AccountId::Site(support::buyer()))
            .expect("the buyer's income")
            .statement
            .productive_labor_capitalized
            .micro_units()
    };
    // A batch of ten hours at a wage of 2, then of nine.
    assert_eq!(capitalized(0), 20);
    assert_eq!(capitalized(1), 18);
}

#[test]
fn the_need_counts_stepped_hours() {
    let free_cash = |step| {
        let (catalog, state) = ten_hour_batches(step);
        babylon_material_circuit::advance_material_circuit(&catalog, &state)
            .expect("the close")
            .investment[0]
            .free_cash
            .micro_units()
    };
    // Cash of 1,000 less the need of one batch: ten hours at 2, then nine.
    assert_eq!(free_cash(0), 980);
    assert_eq!(free_cash(1), 982);
}

/// A mechanizing world at `step` with the installed cohorts given, and its capacity row the batches they run at
/// that step.
fn fleet(world: &mut World, step: u16, capacity: u64) -> (MaterialCatalog, MaterialCircuitState) {
    world.rules.mechanize = true;
    let mut state = with(
        &world.state(),
        (step > 0)
            .then(|| technique(step, false))
            .into_iter()
            .collect(),
    );
    state.capacities[0].available_batches = capacity;
    (world.catalog(), state)
}

#[test]
fn a_stepped_fleet_runs_fewer_batches() {
    // Two machines of two batches: four a period at step 0, floor(4 × 0.888…) = 3 at step 1.
    for (step, batches) in [(0, 4), (1, 3)] {
        let mut world = World::new(40);
        world.installed = 2;
        let (catalog, state) = fleet(&mut world, step, batches);
        let closed = babylon_material_circuit::advance_material_circuit(&catalog, &state)
            .expect("the close");
        assert_eq!(
            closed.state.capacities[0].available_batches, batches,
            "step {step}"
        );
    }
}

#[test]
fn every_cohort_ages_its_nameplate_whatever_the_process_runs() {
    // Three cohorts of one machine at step 1 each run 1.777… batches: the process runs floor(5.33) = 5, and each
    // cohort ages its nameplate rounded up, ceil(1.777…) = 2, run or idle (ADR371).
    let mut world = World::new(1_000);
    world.cohorts = vec![(1, 300), (1, 300), (1, 300)];
    world.installed = 3;
    world.replacement_target = 3;
    world.plan = 5;
    let (catalog, state) = fleet(&mut world, 1, 5);
    let mut state = support::staffed(state, 5);
    state.production_commitments.push(ProductionCommitment {
        process_id: support::process(),
        site_id: support::buyer(),
        period: 1,
        planned_batches: 5,
    });
    let closed =
        babylon_material_circuit::advance_material_circuit(&catalog, &state).expect("the close");
    assert_eq!(closed.production[0].produced_batches, 5);
    let aged: Vec<u64> = closed
        .equipment_wear
        .iter()
        .map(|row| row.aged_batches)
        .collect();
    assert_eq!(aged, vec![2, 2, 2]);
}

#[test]
fn a_new_cohort_gets_the_stepped_service() {
    // A machine on hand is installed in an hour and is usable next period: its service is 300 at step 0 and
    // floor(300 × 0.888…) = 266 at step 1, so it lives as many periods at either step.
    for (step, service) in [(0, 300), (1, 266)] {
        let mut world = World::new(1_000);
        world.machines_on_hand = 1;
        world.installation = InstallationTarget::FixedUnits(2);
        world.installation_hours = 1;
        let (catalog, state) = fleet(&mut world, step, if step == 0 { 2 } else { 1 });
        let closed = babylon_material_circuit::advance_material_circuit(
            &catalog,
            &support::staffed(state, 1),
        )
        .expect("the close");
        let cohorts = &closed.state.capacity_reservations.equipment.cohorts;
        assert_eq!(cohorts.len(), 2, "step {step}");
        let new = cohorts
            .iter()
            .find(|row| row.usable_from_period == 2)
            .expect("the new cohort");
        assert_eq!(new.remaining_service_batches, service, "step {step}");
    }
}

#[test]
fn a_pending_step_aims_the_installation_at_the_new_rate() {
    // A plan of two batches needs one machine of two batches at step 0, and two at step 1, where one runs 1.777….
    for (row, target) in [(None, 1), (Some(technique(0, true)), 2)] {
        let mut world = World::new(1_000);
        world.installation = InstallationTarget::ProductionPlan {
            replacement_units: 0,
        };
        world.rules.mechanize = true;
        let state = with(&world.state(), row.into_iter().collect());
        let closed = babylon_material_circuit::advance_material_circuit(&world.catalog(), &state)
            .expect("the close");
        assert_eq!(
            closed.installation_decisions[0].target_units, target,
            "{row:?}"
        );
    }
}

fn ground(hours_factor_ppb: u64) -> ProcessGround {
    ProcessGround {
        process_id: support::process(),
        hours_factor_ppb,
    }
}

/// `state` with its process on this ground.
fn on(state: &MaterialCircuitState, row: ProcessGround) -> MaterialCircuitState {
    let mut state = state.clone();
    state.capacity_reservations.equipment.grounds = vec![row];
    state
}

#[test]
fn a_state_with_worn_ground_round_trips_in_any_catalog() {
    // Ground needs no mechanization: a farm wears its soil whether or not its industry has a range.
    for world in [plain(), mechanizing()] {
        let catalog = world.catalog();
        let state = on(&world.state(), ground(1_250_000_000));
        let bytes = encoded(&catalog, &state);
        assert_eq!(
            version(&bytes),
            MATERIAL_CIRCUIT_TECHNIQUES_STATE_SCHEMA_VERSION
        );
        assert_eq!(bytes[bytes.len() - tail(&state).len()..], tail(&state)[..]);
        assert_eq!(
            babylon_material_circuit::decode_material_circuit_state(&catalog, &bytes),
            Ok(state)
        );
        // Ground as it opened says nothing and is not written.
        assert_eq!(
            encoded(&catalog, &on(&world.state(), ground(1_000_000_000))),
            encoded(&catalog, &world.state())
        );
        for refused in [0, MAX_HOURS_FACTOR_PPB + 1] {
            assert_eq!(
                babylon_material_circuit::encode_material_circuit_state(
                    &catalog,
                    &on(&world.state(), ground(refused))
                ),
                Err(MaterialCircuitError::ProcessInvariant)
            );
        }
    }
}

#[test]
fn worn_ground_asks_more_hours_per_batch() {
    let (catalog, state) = ten_hour_batches(0);
    assert_eq!(production_hours(&catalog, &state), 10);
    for (factor, hours) in [(1_300_000_000, 13), (2_000_000_000, 20)] {
        assert_eq!(
            production_hours(&catalog, &on(&state, ground(factor))),
            hours
        );
    }
    // On a step and worn ground at once: nine hours, half as many again, to the nearest.
    let (catalog, state) = ten_hour_batches(1);
    assert_eq!(
        production_hours(&catalog, &on(&state, ground(1_500_000_000))),
        14
    );
}

#[test]
fn the_ground_a_close_is_given_is_the_next_period_s() {
    let (catalog, state) = ten_hour_batches(0);
    let closing = |grounds| {
        babylon_material_circuit::close_material_period_with_inputs(
            &catalog,
            &state,
            &PeriodCloseInputs {
                grounds,
                ..PeriodCloseInputs::none()
            },
        )
        .expect("the close")
    };
    let rows = [ground(1_300_000_000)];
    let worn = closing(Some(&rows));
    assert_eq!(asked(&catalog, &closing(None)), 10);
    assert_eq!(
        asked(&catalog, &worn),
        13,
        "the next period's plan reads it"
    );
}
