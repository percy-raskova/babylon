//! Government (ADR364): the rows of law a jurisdiction owns, and the bodies whose seats pass them.
//!
//! Pure values and counting rules. No engine types, no floating point and no unordered table.
//! The elections and government design of 16 December 2026 is the source of every rule.

mod body;
mod law;

pub use body::*;
pub use law::*;
