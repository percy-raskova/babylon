//! One node schema for the doctrine and State trees (PER-386, reference
//! section 3.2, acceptance test T6).
//!
//! A tree node changes which acts an actor may take and which tags it carries.
//! It never writes a number into a mechanic: a node's only numbers are its
//! declared adoption cost and upkeep, which are Designed costs of an act, not
//! response shapes (Constitution, Amendment AM). Adopting a node is an act
//! with a causal event. Everything here is a pure value: no graph mutation and
//! no I/O.

mod adoption;
mod catalog;
mod holding;
mod id;
mod node;
mod upkeep;
mod wire;

pub use adoption::*;
pub use catalog::*;
pub use holding::*;
pub use id::*;
pub use node::*;
pub use upkeep::*;
