//! Current lossless state17 storage. Canonical engine bytes remain the authority.
//! Storage sections have compiled schemas; no identity position maps are stored.
mod debt;

mod layout;

mod lookup;

mod offers;

mod schema;

mod tail;

#[cfg(test)]
mod tests;

pub use lookup::{IdentityEntry, IdentityKind, TypedLookup};

#[path = "state_storage/register.rs"]
mod register;

#[cfg(test)]
pub(crate) use register::decode_admitted;
pub(crate) use register::{class_hours_frame, restore_register, RestoredRegister};
use register::{columns, rows, MAX_BYTES};
pub(crate) use register::{
    decode_admitted_with_resolver, decode_against_admitted, MAX_STATE_PACKAGE_BYTES,
};
// Task 5 condition (b): `EncodedState` stays reachable at its old state_storage
// path even though this module is private and no in-tree caller names it yet.
#[allow(
    unused_imports,
    reason = "Task 5 condition (b): preserve EncodedState's old module path"
)]
pub use register::{
    encode_lookup, encode_register_with_opening, EncodedState, OpeningRegister, StorageError,
};

use layout::layout;
use schema::Cursor;

/// The sections of a stored package as they are stored: each one's id, mode, raw length and SHA-256, and
/// encoded bytes.
#[cfg(test)]
pub(crate) fn stored_sections(package: &[u8]) -> Vec<(u16, u8, usize, [u8; 32], usize)> {
    let mut cursor = Cursor::new(package);
    cursor
        .take(register::DOMAIN.len() + 32 * 3 + 8 + 4 + 32)
        .expect("the header");
    let count = cursor.number(2).expect("the section count");
    let sections = (0..count)
        .map(|_| {
            let stored = register::stored_section(&mut cursor).expect("a stored section");
            (
                stored.id,
                stored.mode,
                stored.raw_length,
                stored.raw_digest,
                stored.encoded.len(),
            )
        })
        .collect();
    cursor.done().expect("no trailing bytes");
    sections
}
