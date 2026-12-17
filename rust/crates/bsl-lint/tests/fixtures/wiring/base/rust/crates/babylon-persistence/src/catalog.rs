//! Fixture catalog: the live rule roster and an event producer.

#[path = "catalog/roster.rs"]
mod roster;

pub use roster::ROSTER;

pub struct CausalEvent;

pub fn period_events() -> Vec<CausalEvent> {
    core::record()
}

fn helper_events() -> Vec<CausalEvent> {
    Vec::new()
}
