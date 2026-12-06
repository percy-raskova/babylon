//! The step each process stands at along its mechanization range (PER-388): sparse rows at the end of the state,
//! written only where there are any, under their own state versions.

use super::support::{buyer, hours, process, Rules, World};
use babylon_material_circuit::{
    advance_material_circuit, close_material_period, decode_material_circuit_state,
    encode_material_circuit_state, AccountId, CircuitAccounting, MaterialCatalog,
    MaterialCircuitError, MaterialCircuitState, ProcessTechnique, ProductionCommitment,
    StaffingPolicy, StaffingPoolBinding, StaffingPoolId, StaffingPoolState, StaffingState,
    StaffingWorkSource, MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES, MATERIAL_CIRCUIT_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_TECHNIQUES_STATE_SCHEMA_VERSION,
};

/// Where the state's version is written.
const VERSION_AT: usize = MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES.len() + 1;

fn mechanizing() -> World {
    let mut world = World::new(40);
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

fn with(state: &MaterialCircuitState, techniques: Vec<ProcessTechnique>) -> MaterialCircuitState {
    let mut state = state.clone();
    state.capacity_reservations.equipment.techniques = techniques;
    state
}

fn technique(step: u16, pending: bool) -> ProcessTechnique {
    ProcessTechnique {
        process_id: process(),
        step,
        pending,
    }
}

/// The bytes of the rows as the state's last tail.
fn tail(rows: &[ProcessTechnique]) -> Vec<u8> {
    let mut out = u32::try_from(rows.len())
        .expect("few rows")
        .to_be_bytes()
        .to_vec();
    for row in rows {
        out.extend_from_slice(&row.process_id.as_bytes());
        out.extend_from_slice(&row.step.to_be_bytes());
        out.push(u8::from(row.pending));
    }
    out
}

fn encoded(catalog: &MaterialCatalog, state: &MaterialCircuitState) -> Vec<u8> {
    encode_material_circuit_state(catalog, state).expect("the state encodes")
}

#[test]
fn a_state_without_techniques_writes_todays_version_and_bytes() {
    let plain = World::new(40);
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
    for rows in [
        vec![technique(1, false)],
        vec![technique(0, true)],
        vec![technique(12, true)],
        vec![technique(13, false)],
    ] {
        let state = with(&world.state(), rows.clone());
        let bytes = encoded(&catalog, &state);
        assert_eq!(
            version(&bytes),
            MATERIAL_CIRCUIT_TECHNIQUES_STATE_SCHEMA_VERSION
        );
        assert_eq!(MATERIAL_CIRCUIT_TECHNIQUES_STATE_SCHEMA_VERSION, 29);
        let rows_tail = tail(&rows);
        assert_eq!(bytes[bytes.len() - rows_tail.len()..], rows_tail[..]);
        assert_eq!(
            bytes[VERSION_AT + 2..bytes.len() - rows_tail.len()],
            without[VERSION_AT + 2..],
            "every other byte is the state's without the rows"
        );
        let decoded = decode_material_circuit_state(&catalog, &bytes).expect("the state decodes");
        assert_eq!(decoded, state);
        assert_eq!(encoded(&catalog, &decoded), bytes);
    }
}

#[test]
fn technique_rows_under_a_catalog_without_the_switch_are_refused() {
    let plain = World::new(40);
    assert_eq!(
        encode_material_circuit_state(
            &plain.catalog(),
            &with(&plain.state(), vec![technique(1, false)])
        ),
        Err(MaterialCircuitError::EquipmentInvariant)
    );
    let world = mechanizing();
    let catalog = world.catalog();
    for refused in [
        vec![technique(14, false)],
        vec![technique(13, true)],
        vec![technique(1, false), technique(2, false)],
    ] {
        assert!(
            encode_material_circuit_state(&catalog, &with(&world.state(), refused.clone()))
                .is_err(),
            "{refused:?}"
        );
    }
    let mut other = technique(1, false);
    other.process_id = babylon_material_circuit::ProcessId::from_bytes([2; 32]);
    assert_eq!(
        encode_material_circuit_state(&catalog, &with(&world.state(), vec![other])),
        Err(MaterialCircuitError::EquipmentInvariant),
        "a process without a range"
    );
}

#[test]
fn a_step_zero_row_that_is_not_pending_is_noncanonical() {
    let world = mechanizing();
    let catalog = world.catalog();
    let bytes = encoded(&catalog, &with(&world.state(), vec![technique(1, false)]));
    let mut zero = bytes.clone();
    let step = zero.len() - 3;
    zero[step..step + 2].copy_from_slice(&0_u16.to_be_bytes());
    assert_eq!(
        decode_material_circuit_state(&catalog, &zero).map(|_| ()),
        Err(MaterialCircuitError::WireNoncanonical)
    );
    // Encoding such a row leaves it out: a step of 0 and nothing pending is the catalog's technique.
    assert_eq!(
        encoded(&catalog, &with(&world.state(), vec![technique(0, false)])),
        encoded(&catalog, &world.state())
    );
    // A version that names rows the frame does not carry, or a frame with rows its version does not name.
    let mut unnamed = bytes.clone();
    unnamed[VERSION_AT..VERSION_AT + 2]
        .copy_from_slice(&MATERIAL_CIRCUIT_STATE_SCHEMA_VERSION.to_be_bytes());
    assert!(decode_material_circuit_state(&catalog, &unnamed).is_err());
    let mut empty = encoded(&catalog, &world.state());
    empty[VERSION_AT..VERSION_AT + 2]
        .copy_from_slice(&MATERIAL_CIRCUIT_TECHNIQUES_STATE_SCHEMA_VERSION.to_be_bytes());
    assert!(decode_material_circuit_state(&catalog, &empty).is_err());
    empty.extend_from_slice(&0_u32.to_be_bytes());
    assert_eq!(
        decode_material_circuit_state(&catalog, &empty).map(|_| ()),
        Err(MaterialCircuitError::WireVersion),
        "no rows is today's version"
    );
}

/// A mechanizing world whose batch takes ten hours at step 0, at `step`: its one machine has one batch of service
/// left, so it runs one batch a period at any step; cash for its wages, and a free cash rule to read its need.
fn ten_hour_batches(step: u16) -> (MaterialCatalog, MaterialCircuitState) {
    let mut world = mechanizing();
    world.cash = 1_000;
    world.batch_hours = 10;
    world.service_left = Some(1);
    world.output_buffer = 5;
    world.rules.free_cash = true;
    let mut state = with(
        &world.state(),
        (step > 0)
            .then(|| technique(step, false))
            .into_iter()
            .collect(),
    );
    state.capacities[0].available_batches = 1;
    (world.catalog(), state)
}

/// The world's one staffing pool: the buyer's labour, for its process's production and installation.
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

/// The hours the closed period asks of the buyer's production for the next.
fn production_hours(catalog: &MaterialCatalog, state: &MaterialCircuitState) -> u64 {
    let closed = close_material_period(catalog, state).expect("the close");
    let bindings: Vec<_> = pool(0)
        .pools()
        .iter()
        .map(|row| row.binding().clone())
        .collect();
    closed
        .staffing_requests(catalog, &bindings)
        .expect("the requests")
        .into_iter()
        .find(|row| row.work_source() == StaffingWorkSource::Production(process()))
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
        let (catalog, mut state) = ten_hour_batches(step);
        state.labor[0].available = 100;
        let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
            panic!("the world has money");
        };
        economy.member_labor[0].available_hours = 100;
        economy
            .recurring
            .as_mut()
            .expect("the world's recurring rows")
            .attendance[0]
            .planned_hours = 100;
        state.production_commitments.push(ProductionCommitment {
            process_id: process(),
            site_id: buyer(),
            period: 1,
            planned_batches: 1,
        });
        let closed = advance_material_circuit(&catalog, &state).expect("the close");
        assert_eq!(closed.production[0].produced_batches, 1);
        closed
            .income
            .iter()
            .find(|row| row.account == AccountId::Site(buyer()))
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
        advance_material_circuit(&catalog, &state)
            .expect("the close")
            .investment[0]
            .free_cash
            .micro_units()
    };
    // Cash of 1,000 less the need of one batch: ten hours at 2, then nine.
    assert_eq!(free_cash(0), 980);
    assert_eq!(free_cash(1), 982);
}
