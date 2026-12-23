//! Two independent rule files run in one content set.
//!
//! The governed phase schedule orders the rules, not the file order and not
//! the rule-id bytes: `vitality` runs before `lifecycle` although `l` sorts
//! before `v`. Every expected value is a dyadic rational and exact.

#![allow(
    clippy::float_cmp,
    reason = "these comparisons pin exact authored f64 values"
)]

use babylon_bsl::evaluator::Value;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_tick::diagnostic::RuleDiagnosticSession;
use babylon_tick::TickReport;

const SCENARIO: &str = include_str!("fixtures/engine_two_files.bscn");
const FIRST_PHASE: &str = include_str!("fixtures/engine_two_files_vitality.bsl");
const LATER_PHASE: &str = include_str!("fixtures/engine_two_files_lifecycle.bsl");

fn tick(rules: &str) -> (TickReport, HypergraphStore, CollectingSink) {
    let mut graph = HypergraphStore::new();
    let mut sink = CollectingSink::default();
    let report = babylon_tick::run_once_into(SCENARIO, rules, &mut graph, &mut sink)
        .expect("the two files load and tick as one set");
    (report, graph, sink)
}

fn read(graph: &HypergraphStore, node: u64, field: &str) -> f64 {
    graph
        .node_attribute(NodeId(node), field)
        .unwrap_or_else(|error| panic!("node {node} {field}: {}", error.message))
}

#[test]
fn the_phase_schedule_orders_two_files_and_each_writes_its_own_subjects() {
    let (report, graph, sink) = tick(&format!("{LATER_PHASE}\n{FIRST_PHASE}"));
    assert_eq!(
        report.per_rule_fired,
        [
            ("vitality/z-spend".to_owned(), 1),
            ("lifecycle/a-grow".to_owned(), 2)
        ]
    );
    assert_eq!(read(&graph, 0, "territory/stock"), 10.0);
    assert_eq!(read(&graph, 0, "territory/stock-per-hand"), 2.5);
    assert_eq!(read(&graph, 2, "social-class/wealth"), 15.5);
    assert_eq!(read(&graph, 3, "social-class/wealth"), 2.0, "not active");
    assert_eq!(
        sink.events,
        [(
            "NEED_PAID".to_owned(),
            vec![
                ("subject".to_owned(), Value::NodeRef(NodeId(2))),
                ("wealth-before".to_owned(), Value::Real(16.0)),
            ],
        )]
    );
}

/// A division that the taken branch of an `if` does not reach is not run, so
/// a place without hands does not abort the tick.
#[test]
fn a_division_by_zero_in_the_branch_not_taken_does_not_abort_the_tick() {
    let (_, graph, _) = tick(&format!("{FIRST_PHASE}\n{LATER_PHASE}"));
    assert_eq!(read(&graph, 1, "territory/hands"), 0.0);
    assert_eq!(read(&graph, 1, "territory/stock-per-hand"), 0.0);
}

/// Section 4.2 and D16: file order is never observable. The whole report is
/// the same, the resolved rule order included.
#[test]
fn file_order_is_never_observable() {
    let (forward, ..) = tick(&format!("{FIRST_PHASE}\n{LATER_PHASE}"));
    let (reversed, ..) = tick(&format!("{LATER_PHASE}\n{FIRST_PHASE}"));
    assert_eq!(forward.before, reversed.before);
    assert_eq!(forward.after, reversed.after);
    assert_eq!(forward.fired, reversed.fired);
    assert_eq!(forward.per_rule_fired, reversed.per_rule_fired);
}

/// The second tick reads what the first left. `floor` reads the binding, not
/// the field that the same rule writes beside it: 8, 10, 12.5, then 12.
#[test]
fn a_session_carries_both_files_from_tick_to_tick() {
    let mut session = RuleDiagnosticSession::new(
        SCENARIO,
        None,
        &format!("{FIRST_PHASE}\n{LATER_PHASE}"),
        HypergraphStore::new(),
        ReplaySessionId::try_from("two-rule-files").expect("literal is non-empty"),
        ReplaySeed::new(0),
    )
    .expect("the session loads both files");
    let mut sink = CollectingSink::default();
    session.advance(&mut sink).expect("tick 1");
    session.advance(&mut sink).expect("tick 2");
    assert_eq!(read(session.graph(), 0, "territory/stock"), 12.5);
    assert_eq!(read(session.graph(), 0, "territory/whole-stock"), 12.0);
    assert_eq!(read(session.graph(), 2, "social-class/wealth"), 15.0);
    assert_eq!(sink.events.len(), 2, "one event for each tick");
}

/// `E-LOAD-010`: a mistyped coefficient fails at load and is named, before
/// any subject runs.
#[test]
fn a_rule_that_reads_an_undeclared_coefficient_is_refused_at_load() {
    let mistyped = FIRST_PHASE.replace(":const vitality/need", ":const vitality/nead");
    let error = babylon_tick::run_once(SCENARIO, &mistyped)
        .expect_err("a mistyped coefficient must not load");
    assert!(error.contains("vitality/nead"), "{error}");
}
