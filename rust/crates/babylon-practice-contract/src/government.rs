//! Government (ADR364): the rows of law a jurisdiction owns.
//!
//! Pure values and counting rules. No engine types, no floating point and no unordered table.
//! The elections and government design of 16 December 2026 is the source of every rule.

mod law;

pub use law::*;
