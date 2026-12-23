//! Leaf implementation for the parent module; public paths stay on the parent.

use babylon_bsl::structural_verbs::CollectingSink;

use babylon_graph::allocator_state::AllocatorState;

use babylon_graph::state_hash::CanonicalState;

use babylon_graph::substrate::{GraphSubstrate, NodeId};

use babylon_graph::working_copy::DetachedCopy;

use babylon_tick::TickReport;

/// Accepts either a raw `u64` (the majority shape across existing
/// conformance files, which wrap `NodeId(id)` at the call site) or a
/// [`NodeId`] directly (the `HypergraphStore`-keyed shape), so
/// [`attribute`] below subsumes both without forcing every existing call
/// site to change its id literals.
///
/// A local trait, not `std::convert::Into<NodeId>`: the orphan rule
/// forbids implementing a foreign trait (`Into`) for a foreign type
/// (`NodeId`, defined in `babylon-graph`) from this crate's test code —
/// this trait is local to `babylon-tick`, so the same two impls are legal
/// here where they would not be as a bare `Into<NodeId>` bound.
pub trait IntoNodeId {
    fn into_node_id(self) -> NodeId;
}

impl IntoNodeId for u64 {
    fn into_node_id(self) -> NodeId {
        NodeId(self)
    }
}

impl IntoNodeId for NodeId {
    fn into_node_id(self) -> NodeId {
        self
    }
}

/// Read one `f64` attribute, panicking with the node id and field name on
/// a missing node or an honest-null unread field — the exact
/// `graph.node_attribute(id, field).unwrap_or_else(|e| panic!(...))` idiom
/// repeated across the conformance files (e.g.
/// `dispossession_conformance.rs`). Generic over
/// [`GraphSubstrate`] (the trait `node_attribute` is declared on, taking a
/// [`NodeId`] regardless of the concrete store) so it subsumes both the
/// `MemoryGraph`-keyed and `HypergraphStore`-keyed call sites, and, via
/// [`IntoNodeId`], both id shapes genuinely found.
pub fn attribute<G: GraphSubstrate>(graph: &G, id: impl IntoNodeId, field: &str) -> f64 {
    let id = id.into_node_id();
    graph
        .node_attribute(id, field)
        .unwrap_or_else(|e| panic!("node {id:?} field {field}: {}", e.message))
}

/// Run one scenario+rule pair once, discarding the sink and the
/// [`TickReport`], returning only the substrate — the `fn run() ->
/// MemoryGraph` shape shared byte-for-byte across seven files
/// (`metabolism_conformance.rs`, `metabolism_ceiling_conformance.rs`,
/// `metabolism_ceiling_suppression_conformance.rs`,
/// `metabolism_ratcheted_ceiling_conformance.rs`,
/// `metabolism_rounding_divergence_conformance.rs`,
/// `metabolism_entropy_high_conformance.rs`,
/// `metabolism_entropy_low_conformance.rs`) — the majority shape among the
/// three `run_*` variants genuinely found (the other two below).
pub fn run_conformance<
    G: GraphSubstrate + CanonicalState + AllocatorState + DetachedCopy + Default,
>(
    scenario: &str,
    rule: &str,
) -> G {
    let mut graph = G::default();
    let mut sink = CollectingSink::default();
    babylon_tick::run_once_into(scenario, rule, &mut graph, &mut sink).expect("the pack must run");
    graph
}

/// Run once, keeping the [`CollectingSink`] and discarding the
/// [`TickReport`] — the `fn run() -> (MemoryGraph, CollectingSink)` /
/// `(HypergraphStore, CollectingSink)` shape shared across
/// `dispossession_conformance.rs` and its five sibling
/// `dispossession_*_conformance.rs` files, and
/// `decomposition_conformance.rs`'s own `HypergraphStore` variant.
pub fn run_conformance_with_sink<
    G: GraphSubstrate + CanonicalState + AllocatorState + DetachedCopy + Default,
>(
    scenario: &str,
    rule: &str,
) -> (G, CollectingSink) {
    let mut graph = G::default();
    let mut sink = CollectingSink::default();
    babylon_tick::run_once_into(scenario, rule, &mut graph, &mut sink).expect("the pack must run");
    (graph, sink)
}

/// Run once, keeping the [`TickReport`] and discarding the
/// [`CollectingSink`] — the third `run_*` variant.
pub fn run_conformance_with_report<
    G: GraphSubstrate + CanonicalState + AllocatorState + DetachedCopy + Default,
>(
    scenario: &str,
    rule: &str,
) -> (G, TickReport) {
    let mut graph = G::default();
    let mut sink = CollectingSink::default();
    let report = babylon_tick::run_once_into(scenario, rule, &mut graph, &mut sink)
        .expect("the pack must run");
    (graph, report)
}

/// One subject's expected value for one field: one row of a pin table.
///
/// A row names its field path, so every pack can use this shape with its own
/// fields.
pub struct ExpectedField {
    pub name: &'static str,
    pub id: u64,
    pub field: &'static str,
    pub value: f64,
}

/// Assert every row of a pin table against a live substrate — the
/// `for e in &EXPECTED { assert_eq!(...) }` idiom's body, over the field name
/// and value that each [`ExpectedField`] row carries.
///
/// **Tolerance policy (CLAUDE.md rule 4): exact, not epsilon.** Every
/// existing pin-table test in this crate asserts `f64` equality with NO
/// tolerance (`dispossession_conformance.rs`'s own doc comment: "against
/// the frozen engine's own numbers, exactly (no tolerance)"), and that is
/// correct rather than sloppy: these are the frozen Python engine's own
/// literals, reproduced through basic IEEE-754 ops only (`+`/`-`/`*`/`/`,
/// no libm transcendentals). `dispossession_conformance.rs`'s header
/// comment states the derivation — a Rust float literal parses to the same
/// nearest-representable `f64` a Python `repr()` printed, so the two
/// languages agree on the LITERAL, and basic arithmetic on agreed literals
/// reproduces the same bit pattern in both languages
/// (`metabolism_rounding_divergence_conformance.rs` asserts this down to
/// the raw bit pattern, `0x3ff6666666666666` vs `...668`). An epsilon here
/// would MASK a real divergence rather than tolerate a benign one, so
/// `assert_eq!` stays exact — matching every call site this generalizes
/// from.
#[allow(
    clippy::float_cmp,
    reason = "fixture attributes carry exact literal values, so bit-exact comparison is the contract"
)]
pub fn assert_expected<G: GraphSubstrate>(graph: &G, expected: &[ExpectedField]) {
    for e in expected {
        assert_eq!(
            attribute(graph, e.id, e.field),
            e.value,
            "{}: {}",
            e.name,
            e.field
        );
    }
}

/// The double-run-compare-hash idiom — `let a = run_once(scenario, rule)
/// .expect("first run"); let b = run_once(scenario, rule).expect("second
/// run"); assert_eq!(a.after, b.after);` — repeated across this crate's
/// conformance suites (e.g. `dispossession_conformance.rs`).
///
/// Returns the first run's [`TickReport`] so callers keep their own
/// trailing assertion — `assert_eq!(report.fired, N)` at some call sites,
/// `assert_ne!(report.before, report.after)` at others, sometimes both with
/// call-site-specific messages. Those diverge genuinely (different rule
/// counts, different "the pack must move state" wording), so this helper
/// extracts only the part that is IDENTICAL everywhere — the double run and
/// the hash comparison — and does not force the rest into one shape.
pub fn assert_deterministic(scenario: &str, rule: &str) -> TickReport {
    let a = babylon_tick::run_once(scenario, rule).expect("first run");
    let b = babylon_tick::run_once(scenario, rule).expect("second run");
    assert_eq!(
        a.after, b.after,
        "two runs of the same scenario+rule must hash to the same post-tick state"
    );
    a
}
