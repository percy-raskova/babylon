//! Shared helpers for `babylon-tick`'s conformance test suite (theme 6,
//! `docs/superpowers/plans/2026-08-18-bsl-refactor-program.md` §4 Task
//! R2.1).
//!
//! Lives at `tests/support.rs` with the helper bodies in
//! `tests/support/helpers.rs`; sibling test files declare it with
//! `mod support;`. Cargo also discovers `tests/support.rs` as a no-test
//! helper target, so this root carries the helper-target lint allowances.
//!
//! Each item generalizes a shape that several conformance files repeat: a
//! `run_once_into`/`CollectingSink`/`node_attribute` trio, over a
//! `MemoryGraph` or a `HypergraphStore`, keyed by `u64` or `NodeId`. Most of
//! those files still hold their own copy. `support_smoke_conformance.rs` and
//! `metabolism_entropy_high_conformance.rs` use this module.

// This file is both the shared helper module and, because Cargo discovers
// `tests/*.rs`, a standalone helper target with no product API.
#![allow(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    reason = "the panic case is documented on the function; the caller consumes the returned value"
)]

#[path = "support/helpers.rs"]
mod helpers;

pub use helpers::{
    assert_deterministic, assert_expected, attribute, run_conformance, run_conformance_with_report,
    run_conformance_with_sink, ExpectedField,
};
