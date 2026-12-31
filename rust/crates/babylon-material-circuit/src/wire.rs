//! Canonical current routed-material state bytes for restart and replay.

mod accounting;

mod catalog;

mod aid;

mod capacity;

mod debt;

mod equipment;

mod financial;

mod household_time;
mod lifecycle;

mod recurring;

#[cfg(test)]
mod row_limits_tests;

mod services;

mod share_market;

mod valuation;

#[path = "wire/state.rs"]
mod state;

#[cfg(test)]
pub(crate) use catalog::bytes as catalog_definition_bytes;
#[cfg(test)]
pub(crate) use catalog::MATERIAL_CATALOG_DOMAIN_BYTES;
pub(crate) use state::catalog_bytes;
pub(crate) use state::Cursor;
pub use state::{
    admit_in_place, admit_material_circuit_state, decode_material_circuit_state,
    decode_material_circuit_state_for_encoding, encode_admitted_circuit_state,
    encode_material_circuit_state, material_circuit_state_digest, sort_circuit_state,
    DecodedMaterialCircuitState, MATERIAL_CIRCUIT_BILLS_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_BILLS_TECHNIQUES_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_FIRST_DEBT_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_LIFECYCLE_BILLS_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_LIFECYCLE_BILLS_TECHNIQUES_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_LIFECYCLE_PUBLIC_PROGRAMS_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_LIFECYCLE_PUBLIC_PROGRAMS_TECHNIQUES_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_LIFECYCLE_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_LIFECYCLE_TECHNIQUES_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_PUBLIC_PROGRAMS_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_PUBLIC_PROGRAMS_TECHNIQUES_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_ROOMS_STATE_SCHEMA_VERSIONS,
    MATERIAL_CIRCUIT_SHARE_MARKET_STATE_SCHEMA_VERSIONS,
    MATERIAL_CIRCUIT_SIZES_STATE_SCHEMA_VERSIONS, MATERIAL_CIRCUIT_SOURCE_SHA256,
    MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES, MATERIAL_CIRCUIT_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_TECHNIQUES_STATE_SCHEMA_VERSION, MATERIAL_CIRCUIT_YEARS_STATE_SCHEMA_VERSIONS,
};
use state::{
    append_bounded_rows, append_rows, decode_bounded_rows, decode_rows, try_append_bounded_rows,
};
#[cfg(test)]
use state::{
    append_inventory, decode_input_coefficients, decode_inventory, decode_stage_capacities,
    decode_supplier_routes,
};
