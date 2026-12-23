//! The hyperedge verbs in one pipeline, through the real driver: a register
//! resets every community, members add to their own communities, later rules
//! read those sums in the same tick, and a class multiplies in one factor
//! for each of its communities.
//!
//! The retired pack `community.bsl` first proved these shapes. Every value
//! but the logarithm is a dyadic rational and exact.

#![allow(
    clippy::float_cmp,
    reason = "these comparisons pin exact authored f64 values"
)]

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::{GraphSubstrate, HyperedgeId, NodeId};
use babylon_graph::working_copy::DetachedCopy;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_tick::diagnostic::RuleDiagnosticSession;

const SCENARIO: &str = include_str!("fixtures/engine_hyperedges.bscn");
const RULES: &str = include_str!("fixtures/engine_hyperedges.bsl");

const WIDE: u64 = 0;
const NARROW: u64 = 1;

fn after(ticks: usize) -> HypergraphStore {
    let mut session = RuleDiagnosticSession::new(
        SCENARIO,
        None,
        RULES,
        HypergraphStore::new(),
        ReplaySessionId::try_from("hyperedge-accumulate").expect("literal is non-empty"),
        ReplaySeed::new(0),
    )
    .expect("the hyperedge fixture loads");
    let mut sink = CollectingSink::default();
    for _ in 0..ticks {
        session.advance(&mut sink).expect("the hyperedge tick");
    }
    session.graph().detached_copy()
}

fn community(graph: &HypergraphStore, id: u64, field: &str) -> f64 {
    graph
        .hyperedge_attribute(HyperedgeId(id), field)
        .unwrap_or_else(|error| panic!("community {id} {field}: {}", error.message))
}

#[test]
fn members_add_to_their_own_communities_and_a_later_rule_reads_the_sums() {
    let graph = after(1);
    // The class that is not active is a member of both and counts in neither.
    assert_eq!(community(&graph, WIDE, "community/member-count"), 2.0);
    assert_eq!(community(&graph, WIDE, "community/weight-sum"), 1.0);
    assert_eq!(community(&graph, WIDE, "community/mean-weight"), 0.5);
    assert_eq!(community(&graph, NARROW, "community/member-count"), 1.0);
    assert_eq!(community(&graph, NARROW, "community/mean-weight"), 0.75);
}

#[test]
fn an_enum_member_lands_on_a_hyperedge_as_its_ordinal() {
    let graph = after(1);
    assert_eq!(community(&graph, WIDE, "community/lead"), 0.0, "SPLIT");
    assert_eq!(community(&graph, NARROW, "community/lead"), 1.0, "ALONE");
}

/// `log` is the pinned kernel function: 0.5 ln 0.5 to the bit.
#[test]
fn a_declared_log_runs_over_a_value_written_earlier_in_the_tick() {
    let term = community(&after(1), WIDE, "community/entropy-term");
    assert_eq!(term.to_bits(), (-0.346_573_590_279_972_64_f64).to_bits());
}

/// `scale` composes once for each membership, after the reset of an earlier
/// rule at the same rank: 1 x 0.5 x 0.75.
#[test]
fn a_node_factor_is_the_product_over_its_communities() {
    let graph = after(1);
    for (class, factor) in [(1, 0.375), (2, 0.5), (3, 1.0)] {
        let read = graph
            .node_attribute(NodeId(class), "social-class/cost-factor")
            .expect("every class has a factor");
        assert_eq!(read, factor, "class {class}");
    }
}

/// Reset values do not compound over ticks; the heat, which no rule resets,
/// halves every tick.
#[test]
fn a_reset_sum_repeats_and_an_unreset_one_carries_over_ticks() {
    let graph = after(3);
    assert_eq!(community(&graph, WIDE, "community/weight-sum"), 1.0);
    assert_eq!(community(&graph, WIDE, "community/heat"), 0.0625);
    assert_eq!(community(&graph, NARROW, "community/heat"), 0.03125);
    let factor = graph
        .node_attribute(NodeId(1), "social-class/cost-factor")
        .expect("alpha has a factor");
    assert_eq!(factor, 0.375);
}
