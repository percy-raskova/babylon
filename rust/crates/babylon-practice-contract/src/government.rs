//! Government (ADR364): the rows of law a jurisdiction owns, the bodies whose seats pass them, and
//! the count that fills the seats.
//!
//! Pure values and counting rules. No engine types, no floating point and no unordered table.
//! The elections and government design of 16 December 2026 is the source of every rule.

mod ballot;
mod body;
mod calendar;
mod election;
mod law;
mod party;
mod pay_share;
mod primary;

pub use ballot::*;
pub use body::*;
pub use calendar::*;
pub use election::*;
pub use law::*;
pub use party::*;
pub use pay_share::{county_pay_shares, HouseholdPay};
pub use primary::*;
