//! The step each process stands at along its mechanization range (PER-388): sparse rows at the end of the state,
//! written only where there are any, under their own state versions.

use super::support::{process, Rules, World};
use babylon_material_circuit::{
    decode_material_circuit_state, encode_material_circuit_state, MaterialCatalog,
    MaterialCircuitError, MaterialCircuitState, ProcessTechnique,
    MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES, MATERIAL_CIRCUIT_STATE_SCHEMA_VERSION,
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
        assert_eq!(MATERIAL_CIRCUIT_TECHNIQUES_STATE_SCHEMA_VERSION, 27);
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
