//! The one event schema of records with causes (ADR340, reference section 3.1).
//!
//! An act is a kind of event, and every actor writes acts through the same
//! schema. Each event names its causes, so the record forms a directed acyclic
//! graph of acts and outcomes. The period commit stores each event's canonical
//! JSON as it is, so stored identities reproduce on read.

mod adapters;
mod employer;
mod log;
mod period;
mod target;
mod types;
mod wire;

pub use adapters::*;
pub use employer::*;
pub(crate) use log::validate_shape;
pub use log::*;
pub use period::*;
pub use target::*;
pub use types::*;
