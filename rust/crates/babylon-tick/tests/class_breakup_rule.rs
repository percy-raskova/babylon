//! The labour aristocracy's losses (ADR394): `content/scenarios/national/class-breakup.bsl` on a small
//! world. The class reading and the fundamental theorem write a class's persons and imperial rent on its
//! body each period; here they are written by hand and the shipped rule compares.

#![allow(
    clippy::float_cmp,
    reason = "these comparisons pin exact authored f64 values"
)]

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::{GraphSubstrate, NodeId};

const RULE: &str = include_str!("../../../../content/scenarios/national/class-breakup.bsl");

const FIELDS: [&str; 4] = [
    "class-body/fell-out",
    "class-body/imperial-rent-lost",
    "class-body/persons-before",
    "class-body/imperial-rent-before",
];

/// Run the rule once on one class's body and return its four fields, `None` where never written.
fn compare(relation: &str, body: &str) -> [Option<f64>; 4] {
    let world = format!(
        "(scenario decomposition/breakup-rule
  (defvocabulary NodeType (CLASS_BODY))
  (defenum ClassRelation (PROLETARIAT LABOUR_ARISTOCRACY))
  (deffield class-body/relation enum ClassRelation)
  (deffield class-body/persons int extensive)
  (deffield class-body/imperial-rent real extensive)
  (deffield class-body/fell-out int extensive)
  (deffield class-body/imperial-rent-lost real extensive)
  (deffield class-body/persons-before int extensive)
  (deffield class-body/imperial-rent-before real extensive)
  (node body NodeType/CLASS_BODY (class-body/relation ClassRelation/{relation}) {body}))"
    );
    let mut graph = HypergraphStore::new();
    let mut sink = CollectingSink::default();
    babylon_tick::run_once_into(&world, RULE, &mut graph, &mut sink)
        .expect("the world loads and ticks");
    FIELDS.map(|field| graph.node_attribute(NodeId(0), field).ok())
}

#[test]
fn the_first_period_remembers_and_loses_nobody() {
    let body = "(class-body/persons 900) (class-body/imperial-rent 5000)";
    assert_eq!(
        compare("LABOUR_ARISTOCRACY", body),
        [Some(0.0), Some(0.0), Some(900.0), Some(5000.0)]
    );
}

#[test]
fn a_fall_in_persons_and_in_rent_is_read_as_the_loss() {
    let body = "(class-body/persons 600) (class-body/imperial-rent 1500)
      (class-body/persons-before 900) (class-body/imperial-rent-before 5000)";
    assert_eq!(
        compare("LABOUR_ARISTOCRACY", body),
        [Some(300.0), Some(3500.0), Some(600.0), Some(1500.0)]
    );
}

#[test]
fn growth_is_no_loss_and_an_old_loss_is_not_shown_again() {
    let grown = "(class-body/persons 950) (class-body/imperial-rent 6000)
      (class-body/persons-before 900) (class-body/imperial-rent-before 5000)";
    assert_eq!(
        compare("LABOUR_ARISTOCRACY", grown),
        [Some(0.0), Some(0.0), Some(950.0), Some(6000.0)]
    );
    let gone = "(class-body/persons 0) (class-body/imperial-rent 0) (class-body/fell-out 300)
      (class-body/imperial-rent-lost 70)
      (class-body/persons-before 0) (class-body/imperial-rent-before 0)";
    assert_eq!(
        compare("LABOUR_ARISTOCRACY", gone),
        [Some(0.0), Some(0.0), Some(0.0), Some(0.0)]
    );
}

#[test]
fn another_class_and_a_place_without_the_class_are_left_unwritten() {
    let body = "(class-body/persons 900) (class-body/imperial-rent 0)";
    assert_eq!(compare("PROLETARIAT", body), [None; 4]);
    let empty = "(class-body/persons 0) (class-body/imperial-rent 0)";
    assert_eq!(compare("LABOUR_ARISTOCRACY", empty), [None; 4]);
}
