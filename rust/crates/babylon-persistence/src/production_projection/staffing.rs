//! Worker accounts from authenticated adjacent graph states and native event rows.
//! This projection checks receipt/end-point agreement; it never runs hiring policy.

mod members;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod paid_tests;

#[cfg(test)]
mod adjusted_tests;

#[path = "staffing/projection.rs"]
mod projection;

use projection::{integer, Result, Stocks};
pub(crate) use projection::{is_staffing, project_staffing_accounts};

use super::ProductionProjectionError;
