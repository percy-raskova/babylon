//! Support shared by the client's integration tests.
//!
//! Sibling test files declare it with `mod support;`. Cargo also discovers
//! `tests/support.rs` as a helper target with no tests of its own.

#[path = "support/live_world.rs"]
mod live_world;

pub use live_world::open_the_live_world;
