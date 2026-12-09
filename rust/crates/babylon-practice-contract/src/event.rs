//! The one event schema of records with causes (ADR340, reference section 3.1).
//!
//! An act is a kind of event, and every actor writes acts through the same
//! schema. Each event names its causes, so the record forms a directed acyclic
//! graph of acts and outcomes. This module is an in-memory projection only: it
//! persists nothing and registers no wire schema.

mod adapters;
mod log;
mod types;
mod wire;

pub use adapters::*;
pub(crate) use log::validate_shape;
pub use log::*;
pub use types::*;
