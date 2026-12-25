//! Period-local order witnesses, including admissions absent from both snapshots.
//! These joins authenticate receipts; they do not allocate, plan, or replay work.
mod equipment_pay;
mod input_shares;

mod investment;

mod services;

mod unsent;

mod wants;

#[cfg(test)]
mod service_receipt_tests;

#[cfg(test)]
mod investment_receipt_tests;

#[cfg(test)]
mod want_receipt_tests;

#[cfg(test)]
mod firm_receipt_tests;

#[cfg(test)]
mod household_receipt_tests;

#[path = "lifecycle/period.rs"]
mod period;

pub(super) use period::{join, recurring};
use period::{monetary, offer_index, shrink, Result};
pub(crate) use period::{validate_joined, validate_period, PeriodOrders};

use super::ProductionProjectionError;
