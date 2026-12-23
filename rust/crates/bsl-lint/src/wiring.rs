//! The wiring registry and its check: `rust/wiring.toml` lists every
//! subsystem with its producer, consumer, observable effect and status, and
//! `bsl-lint wiring` fails when code holds a subsystem the registry does not
//! list or a row claims wiring the game binaries do not reach.

mod check;
mod entries;
mod landed;
mod nation_guard;
mod ratchet;
mod report;
mod source_index;
mod workspace;

pub use check::{run, CHECK};
pub use report::markdown_report;
