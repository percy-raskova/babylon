//! One committed period's causal events and the decision bodies they name.
//!
//! The material commit writes them in the marker transaction, before the
//! marker. Each event row keeps the event's canonical JSON exactly, so the
//! full observer recomputes every identity on read and refuses a mismatch.
//! The known-preview reader holds no grant on them.

mod reader;
mod rows;
#[cfg(test)]
mod tests;

pub use reader::{CommittedEventDecision, CommittedPeriodEvents};
pub(crate) use rows::VIEWS;
pub use rows::{
    decode_event_rows, encode_event_rows, insert_period_events, CausalEventError, StoredEventRow,
};
