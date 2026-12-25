//! Where a rule's writes land, through the real driver
//! (`babylon_tick::run_once_into`) on small inline worlds.
//!
//! These shapes were first proven by rule packs that later rules replaced
//! (`imperial-rent.bsl`, `solidarity.bsl`, `consciousness.bsl` and
//! `organization.bsl`). The language still serves them, so each keeps one
//! fixture here. Every expected value is a dyadic rational and exact.

#![allow(
    clippy::float_cmp,
    reason = "these comparisons pin exact authored f64 values"
)]

use babylon_bsl::evaluator::Value;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::{GraphSubstrate, NodeId};

fn tick(scenario: &str, rules: &str) -> (HypergraphStore, CollectingSink) {
    let mut graph = HypergraphStore::new();
    let mut sink = CollectingSink::default();
    babylon_tick::run_once_into(scenario, rules, &mut graph, &mut sink)
        .expect("the inline world loads and ticks");
    (graph, sink)
}

fn read(graph: &HypergraphStore, node: u64, field: &str) -> f64 {
    graph
        .node_attribute(NodeId(node), field)
        .unwrap_or_else(|error| panic!("node {node} {field}: {}", error.message))
}

/// Two givers, each with an edge to both takers. `giver-a` (id 0) holds 8
/// and `giver-b` (id 1) holds 4.
const GIVERS: &str = r"
(scenario social-class/repeated-writes-e2e
  (defvocabulary NodeType (SOCIAL_CLASS))
  (defvocabulary EdgeType (TRIBUTE))
  (deffield social-class/giver int intensive)
  (deffield social-class/wealth real extensive)
  (deffield social-class/last-heard real extensive)
  (deffield tribute/value-flow real extensive)
  (node giver-a NodeType/SOCIAL_CLASS (social-class/giver 1) (social-class/wealth 8))
  (node giver-b NodeType/SOCIAL_CLASS (social-class/giver 1) (social-class/wealth 4))
  (node taker-a NodeType/SOCIAL_CLASS (social-class/giver 0) (social-class/wealth 1)
    (social-class/last-heard 0))
  (node taker-b NodeType/SOCIAL_CLASS (social-class/giver 0) (social-class/wealth 2)
    (social-class/last-heard 0))
  (edge EdgeType/TRIBUTE giver-a taker-a 1.0c)
  (edge EdgeType/TRIBUTE giver-a taker-b 1.0c)
  (edge EdgeType/TRIBUTE giver-b taker-a 1.0c)
  (edge EdgeType/TRIBUTE giver-b taker-b 1.0c))
";

/// One rule repeats a `set` on `self` once per edge and a `set` on each
/// taker once per giver, beside an `add` and an edge write.
const GIVE: &str = r#"
(rule social-class/give
  :role mechanic :evidence derived :material-basis "repeated set and add targets, self and neighbour"
  :fuel 512
  (bindings
    (binding giver :field social-class/giver)
    (binding wealth :field social-class/wealth)
    (binding kept :expr (* wealth 0.5c))
    (binding given :expr (- wealth kept)))
  (when (= giver 1))
  (effects
    (for-each (neighbors self EdgeType/TRIBUTE :out NodeType/SOCIAL_CLASS)
      (update-node self social-class/wealth (set kept))
      (update-node it social-class/wealth (add given))
      (update-node it social-class/last-heard (set (field-of self social-class/wealth)))
      (update-edge (edge-between EdgeType/TRIBUTE self it) tribute/value-flow (set given))
      (emit EventType/GIVEN (source self) (target it) (amount given)))))
"#;

/// A `set` that one firing repeats lands once with its one value. The
/// binding is read before any write, so a second edge does not take a second
/// cut of the balance: 8 -> 4 and 4 -> 2, not 8 -> 4 -> 2.
#[test]
fn a_set_repeated_per_edge_applies_the_rule_scoped_value_once() {
    let (graph, _) = tick(GIVERS, GIVE);
    assert_eq!(read(&graph, 0, "social-class/wealth"), 4.0);
    assert_eq!(read(&graph, 1, "social-class/wealth"), 2.0);
}

/// `add` from two subjects accumulates; `set` from two subjects keeps the
/// last subject in ascending node id, `giver-b`.
#[test]
fn two_subjects_into_one_node_accumulate_adds_and_keep_the_last_set() {
    let (graph, _) = tick(GIVERS, GIVE);
    assert_eq!(read(&graph, 2, "social-class/wealth"), 7.0, "1 + 4 + 2");
    assert_eq!(read(&graph, 3, "social-class/wealth"), 8.0, "2 + 4 + 2");
    for taker in [2, 3] {
        assert_eq!(read(&graph, taker, "social-class/last-heard"), 4.0);
    }
}

/// `edge-between` writes the edge from `self` to `it`, and the payload
/// carries both ends as node references in subject, then neighbour, order.
#[test]
fn each_edge_is_written_and_reported_once_with_both_ends() {
    let (graph, sink) = tick(GIVERS, GIVE);
    let flows = [(0, 2, 4.0), (0, 3, 4.0), (1, 2, 2.0), (1, 3, 2.0)];
    for (from, to, flow) in flows {
        assert_eq!(
            graph
                .edge_attribute("TRIBUTE", NodeId(from), NodeId(to), "tribute/value-flow")
                .expect("the rule wrote every edge"),
            flow
        );
    }
    let expected = flows.map(|(from, to, flow)| {
        (
            "GIVEN".to_owned(),
            vec![
                ("source".to_owned(), Value::NodeRef(NodeId(from))),
                ("target".to_owned(), Value::NodeRef(NodeId(to))),
                ("amount".to_owned(), Value::Real(flow)),
            ],
        )
    });
    assert_eq!(sink.events, expected);
}

/// A scored `select-max` picks its write target by the score. A constant
/// score would pick the lower id, the decoy.
#[test]
fn a_scored_select_max_writes_its_winner_over_a_lower_id_decoy() {
    let (graph, _) = tick(
        r"
(scenario social-class/scored-target-e2e
  (defvocabulary NodeType (SOCIAL_CLASS INSTITUTION))
  (deffield social-class/active int intensive)
  (deffield institution/carrier int extensive)
  (deffield institution/pool real extensive)
  (node decoy NodeType/INSTITUTION (institution/carrier 0) (institution/pool 0))
  (node carrier NodeType/INSTITUTION (institution/carrier 1) (institution/pool 0))
  (node worker NodeType/SOCIAL_CLASS (social-class/active 1)))
",
        r#"
(rule social-class/credit-the-carrier
  :role mechanic :evidence derived :material-basis "a scored select-max as a write target"
  :fuel 64
  (bindings (binding active :field social-class/active))
  (when (= active 1))
  (effects
    (update-node
      (select-max (nodes NodeType/INSTITUTION) (field-of it institution/carrier))
      institution/pool
      (add 3))))
"#,
    );
    assert_eq!(read(&graph, 0, "institution/pool"), 0.0, "the decoy");
    assert_eq!(read(&graph, 1, "institution/pool"), 3.0, "the carrier");
}

/// An absent field reads its declared default, never a stored value: the
/// first rule sees 0 and places the anchored class, the second rule sees
/// that write in the same tick, and the class without an anchor stays
/// absent and reads as an error.
#[test]
fn an_absent_field_reads_its_default_until_an_earlier_rule_writes_it() {
    let (graph, _) = tick(
        r"
(scenario social-class/absent-field-e2e
  (defvocabulary NodeType (SOCIAL_CLASS))
  (deffield social-class/anchored int intensive)
  (deffield social-class/share probability intensive)
  (deffield social-class/doubled probability intensive)
  (node anchored NodeType/SOCIAL_CLASS (social-class/anchored 1))
  (node adrift NodeType/SOCIAL_CLASS (social-class/anchored 0)))
",
        r#"
(rule social-class/a-place
  :role mechanic :evidence derived :material-basis "an absent probability field reads its default"
  :fuel 64
  (bindings
    (binding anchored :field social-class/anchored)
    (binding share :field social-class/share :optional :default 0.0p))
  (when (and (= anchored 1) (= share 0)))
  (effects (update-node self social-class/share (set 0.25p))))
(rule social-class/b-double
  :role mechanic :evidence derived :material-basis "a later rule reads the earlier write"
  :fuel 64
  (bindings (binding share :field social-class/share :optional :default 0.0p))
  (when (> share 0))
  (effects (update-node self social-class/doubled (set (+ share share)))))
"#,
    );
    assert_eq!(read(&graph, 0, "social-class/share"), 0.25);
    assert_eq!(read(&graph, 0, "social-class/doubled"), 0.5);
    for field in ["social-class/share", "social-class/doubled"] {
        assert!(graph.node_attribute(NodeId(1), field).is_err(), "{field}");
    }
}

/// Named elements keep an outer query's element in reach of an inner one:
/// a place is shared only when a member of the subject lives in it.
#[test]
fn a_named_outer_element_is_read_inside_a_nested_exists() {
    let (graph, _) = tick(
        r"
(scenario organization/nested-query-e2e
  (defvocabulary NodeType (ORGANIZATION SOCIAL_CLASS TERRITORY))
  (defvocabulary EdgeType (PRESENCE MEMBERSHIP TENANCY))
  (deffield organization/active int intensive)
  (deffield territory/shared int intensive)
  (node committee NodeType/ORGANIZATION (organization/active 1))
  (node tenants NodeType/SOCIAL_CLASS)
  (node home NodeType/TERRITORY (territory/shared 9))
  (node elsewhere NodeType/TERRITORY (territory/shared 9))
  (edge EdgeType/PRESENCE committee home 1.0c)
  (edge EdgeType/PRESENCE committee elsewhere 1.0c)
  (edge EdgeType/MEMBERSHIP committee tenants 1.0c)
  (edge EdgeType/TENANCY tenants home 1.0c))
",
        r#"
(rule organization/mark-shared-places
  :role mechanic :evidence derived :material-basis "nested queries with named elements"
  :fuel 512
  (bindings (binding active :field organization/active))
  (when (not (= active 0)))
  (effects
    (for-each (neighbors self EdgeType/PRESENCE :out NodeType/TERRITORY) :as place
      (update-node place territory/shared
        (set
          (if (exists (neighbors self EdgeType/MEMBERSHIP :out NodeType/SOCIAL_CLASS) :as member
                (exists (neighbors member EdgeType/TENANCY :out NodeType/TERRITORY)
                  (= it place)))
              1
              0))))))
"#,
    );
    assert_eq!(read(&graph, 2, "territory/shared"), 1.0, "a member's home");
    assert_eq!(read(&graph, 3, "territory/shared"), 0.0, "no member there");
}

/// A later rule reads the edge field that an earlier rule wrote in the same
/// tick, in a fold inside a binding and again in a guard: two of the three
/// places are open, so each of the two gets half.
#[test]
fn an_edge_write_is_read_by_a_later_rule_in_the_same_tick() {
    let (graph, _) = tick(
        r"
(scenario organization/edge-relay-e2e
  (defvocabulary NodeType (ORGANIZATION TERRITORY))
  (defvocabulary EdgeType (PRESENCE))
  (deffield organization/active int intensive)
  (deffield territory/open int intensive)
  (deffield territory/share real extensive)
  (deffield presence/branch int extensive)
  (node committee NodeType/ORGANIZATION (organization/active 1))
  (node north NodeType/TERRITORY (territory/open 1) (territory/share 0))
  (node south NodeType/TERRITORY (territory/open 1) (territory/share 0))
  (node shut NodeType/TERRITORY (territory/open 0) (territory/share 0))
  (edge EdgeType/PRESENCE committee north 1.0c)
  (edge EdgeType/PRESENCE committee south 1.0c)
  (edge EdgeType/PRESENCE committee shut 1.0c))
",
        r#"
(rule organization/a-mark-branches
  :role mechanic :evidence derived :material-basis "an edge field written for a later rule"
  :fuel 256
  (bindings (binding active :field organization/active))
  (when (= active 1))
  (effects
    (for-each (neighbors self EdgeType/PRESENCE :out NodeType/TERRITORY)
      (update-edge (edge-between EdgeType/PRESENCE self it) presence/branch
        (set (if (= (field-of it territory/open) 1) 1 0))))))
(rule organization/b-share-between-branches
  :role mechanic :evidence derived :material-basis "the edge field read back in the same tick"
  :fuel 256
  (bindings
    (binding active :field organization/active)
    (binding branches :expr
      (fold sum (neighbors self EdgeType/PRESENCE :out NodeType/TERRITORY) :as place
        (field-of (edge-between EdgeType/PRESENCE self place) presence/branch))))
  (when (and (= active 1) (> branches 0)))
  (effects
    (for-each (neighbors self EdgeType/PRESENCE :out NodeType/TERRITORY)
      (guard (= (field-of (edge-between EdgeType/PRESENCE self it) presence/branch) 1)
        (update-node it territory/share (add (/ 1 branches)))))))
"#,
    );
    for (place, share) in [(1, 0.5), (2, 0.5), (3, 0.0)] {
        assert_eq!(read(&graph, place, "territory/share"), share, "{place}");
    }
}
