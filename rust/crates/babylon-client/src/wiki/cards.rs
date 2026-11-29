//! One file per card kind; each file owns its read and its composition.
//!
//! The shared seams live in `access`, the leaf module every card reads
//! through: the reader capability selected by the page's declared view, and
//! the published-period identity check that binds each read to the exact
//! committed observation.

mod access;

pub mod business_balance_sheet;
pub mod business_cash_flow;
pub mod business_income;
