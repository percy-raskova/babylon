//! A rule makes a tie and cuts one, through the game's own turn runner (ADR501, §2.8).
//!
//! Every shape loads as its own content set and runs through `babylon_tick::run_once_into`, the
//! entry the CLI driver and the client's engine link call. What this file has to show: a tie made
//! by one rule is there for the next rule of the same turn; a tie that is cut is gone; no form and
//! no order of rules leaves a tie with nobody in it; and a refusal leaves the world as it was.

use babylon_bsl::causal_contract::{EffectSignature, ShapeVerb};
use babylon_bsl::evaluator::Value;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::state_hash::CanonicalState;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_tick::TickReport;

const OWNER: NodeId = NodeId(0);
const LINE: NodeId = NodeId(1);
const DOCK: NodeId = NodeId(2);

/// Three groups, one pair tie, one kitchen that feeds two of them, and room for a few more ties.
const WORLD: &str = r"
(scenario social-class/ties-by-rule
  (defvocabulary NodeType (SOCIAL_CLASS))
  (defvocabulary EdgeType (SOLIDARITY GRUDGE))
  (defvocabulary HyperedgeType (KITCHEN STRIKE))
  (deffield social-class/shape int extensive)
  (deffield solidarity/tension intensity intensive)
  (deffield strike/turns int extensive)
  (deffield kitchen/hours int extensive :member NodeType/SOCIAL_CLASS)
  (ceiling EdgeType/SOLIDARITY :ceiling 3)
  (ceiling HyperedgeType/KITCHEN :ceiling 2 :max-members 3)
  (ceiling HyperedgeType/STRIKE :ceiling 1 :max-members 3)
  (node owner NodeType/SOCIAL_CLASS (social-class/shape 1))
  (node line NodeType/SOCIAL_CLASS (social-class/shape 2))
  (node dock NodeType/SOCIAL_CLASS (social-class/shape 3))
  (edge EdgeType/GRUDGE line dock 0.5c)
  (hyperedge kitchen HyperedgeType/KITCHEN
    (members (member NodeType/SOCIAL_CLASS line (kitchen/hours 4))
             (member NodeType/SOCIAL_CLASS dock (kitchen/hours 6)))))
";

/// The one node whose shape is the largest, and the one whose shape is the smallest.
const DOCK_REF: &str =
    "(select-max (nodes NodeType/SOCIAL_CLASS) (field-of it social-class/shape))";
const OWNER_REF: &str =
    "(select-min (nodes NodeType/SOCIAL_CLASS) (field-of it social-class/shape))";

/// A rule that fires for one group, picked by its shape.
fn rule(name: &str, shape: i64, effects: &str) -> String {
    format!(
        "(rule social-class/{name} :role mechanic :evidence derived \
         :material-basis \"a test of the tie verbs: the groups and their ties are made up\" \
         :fuel 512 (bindings (binding shape :field social-class/shape)) (when (= shape {shape})) \
         (effects {effects}))"
    )
    .replace("DOCK", DOCK_REF)
    .replace("OWNER", OWNER_REF)
}

/// Emit how many ties of each kind stand and how many kitchens the dock is in, as this rule sees
/// them.
fn census(name: &str) -> String {
    rule(
        name,
        1,
        "(emit EventType/CENSUS \
           (pairs (fold count (edges EdgeType/SOLIDARITY) 1)) \
           (kitchens (fold count (hyperedges HyperedgeType/KITCHEN) 1)) \
           (dock-in (fold count (hyperedges-of DOCK HyperedgeType/KITCHEN) 1)))",
    )
}

struct Run {
    graph: HypergraphStore,
    sink: CollectingSink,
    outcome: Result<TickReport, String>,
}

fn run_in(world: &str, rules: &[String]) -> Run {
    let mut graph = HypergraphStore::new();
    let mut sink = CollectingSink::default();
    let outcome = babylon_tick::run_once_into(world, &rules.join("\n"), &mut graph, &mut sink);
    Run {
        graph,
        sink,
        outcome,
    }
}

fn run(rules: &[String]) -> Run {
    run_in(WORLD, rules)
}

fn refused(rules: &[String]) -> String {
    let run = run(rules);
    let refusal = run.outcome.expect_err("the rule must be refused");
    assert_eq!(
        run.graph.state_hash().expect("an empty store hashes"),
        HypergraphStore::new()
            .state_hash()
            .expect("so does a new one"),
        "a refused turn publishes nothing"
    );
    assert!(run.sink.events.is_empty(), "and emits nothing");
    refusal
}

/// The law: every tie that stands holds at least one member, and every member is there.
fn assert_nobody_is_missing(graph: &HypergraphStore) {
    for (id, kind, _) in graph.all_hyperedges() {
        let members = graph.members_of(id).expect("a standing tie has members");
        assert!(!members.is_empty(), "{kind} {id:?} was left to nobody");
        assert!(members.iter().all(|member| graph.node_exists(*member)));
    }
    for (kind, from, to, _) in graph.all_edges() {
        assert!(
            graph.node_exists(from) && graph.node_exists(to),
            "{kind} {from:?} to {to:?} lost an end"
        );
    }
}

fn counts(run: &Run) -> Vec<i64> {
    let (_, payload) = run.sink.events.last().expect("the census spoke");
    payload
        .iter()
        .map(|(_, value)| match value {
            Value::Int(n) => *n,
            #[allow(
                clippy::cast_possible_truncation,
                reason = "a small whole count that a fold returned in the binary64 lane"
            )]
            Value::Real(n) => *n as i64,
            other => panic!("a census counts, found {other:?}"),
        })
        .collect()
}

fn shapes(run: &Run) -> Vec<ShapeVerb> {
    let report = run.outcome.as_ref().expect("the turn ran");
    report
        .audit_receipts
        .iter()
        .filter_map(|receipt| match receipt.effect {
            EffectSignature::Shape(verb) => Some(verb),
            _ => None,
        })
        .collect()
}

#[test]
fn a_rule_makes_a_pair_tie_and_the_next_rule_of_the_same_turn_sees_it() {
    let run = run(&[
        rule(
            "a-make",
            1,
            "(add-edge EdgeType/SOLIDARITY self DOCK :strength 0.25c (solidarity/tension 0.5i)) \
             (emit EventType/CENSUS (pairs (fold count (edges EdgeType/SOLIDARITY) 1)))",
        ),
        census("b-count"),
    ]);
    run.outcome.as_ref().expect("the turn ran");
    let first = &run.sink.events[0].1[0].1;
    assert!(
        matches!(first, Value::Int(0)) || matches!(first, Value::Real(n) if *n == 0.0),
        "the rule that makes a tie reads the world before it: {first:?}"
    );
    assert_eq!(counts(&run), [1, 1, 1], "the next rule reads it");
    let read = |field| run.graph.edge_attribute("SOLIDARITY", OWNER, DOCK, field);
    assert_eq!(read("solidarity/strength"), Ok(0.25));
    assert_eq!(read("solidarity/tension"), Ok(0.5));
    assert_eq!(shapes(&run), [ShapeVerb::AddEdge]);
    assert_nobody_is_missing(&run.graph);
}

#[test]
fn a_rule_cuts_a_grudge() {
    let run = run(&[rule("a-cut", 2, "(remove-edge EdgeType/GRUDGE self DOCK)")]);
    assert_eq!(shapes(&run), [ShapeVerb::RemoveEdge]);
    assert_eq!(run.graph.edges("GRUDGE"), []);
    assert_nobody_is_missing(&run.graph);
}

#[test]
fn a_rule_makes_one_tie_that_holds_three_groups() {
    let run = run(&[
        rule(
            "a-kitchen",
            2,
            "(add-hyperedge HyperedgeType/KITCHEN second \
               (members (member NodeType/SOCIAL_CLASS DOCK (kitchen/hours 9)) \
                        (member NodeType/SOCIAL_CLASS self (kitchen/hours 7)) \
                        (member NodeType/SOCIAL_CLASS OWNER (kitchen/hours 1)))) \
             (add-hyperedge HyperedgeType/STRIKE walkout (members self DOCK) (strike/turns 3))",
        ),
        census("b-count"),
    ]);
    assert_eq!(
        shapes(&run),
        [ShapeVerb::AddHyperedge, ShapeVerb::AddHyperedge]
    );
    assert_eq!(counts(&run), [0, 2, 2], "the dock is in both kitchens");
    let kitchens = run.graph.hyperedges("KITCHEN");
    let second = kitchens[1];
    assert_eq!(run.graph.members_of(second), Ok(vec![OWNER, LINE, DOCK]));
    let hours = |member| {
        run.graph
            .membership_attribute(second, member, "kitchen/hours")
    };
    assert_eq!(
        (hours(OWNER), hours(LINE), hours(DOCK)),
        (Ok(1.0), Ok(7.0), Ok(9.0))
    );
    let strike = run.graph.hyperedges("STRIKE")[0];
    assert_eq!(
        run.graph.hyperedge_attribute(strike, "strike/turns"),
        Ok(3.0)
    );
    assert!(
        run.graph
            .all_edges()
            .iter()
            .all(|(kind, ..)| kind == "GRUDGE"),
        "no pairs come of it"
    );
    assert_nobody_is_missing(&run.graph);
}

/// One group leaves a kitchen: the tie is cut and made again whole, in one effect list.
#[test]
fn a_changed_roster_is_a_cut_and_a_fresh_tie() {
    let run = run(&[
        rule(
            "a-leave",
            2,
            "(for-each (hyperedges HyperedgeType/KITCHEN) :as k \
               (remove-hyperedge k) \
               (add-hyperedge HyperedgeType/KITCHEN smaller \
                 (members (member NodeType/SOCIAL_CLASS self (kitchen/hours 4)))))",
        ),
        census("b-count"),
    ]);
    assert_eq!(
        shapes(&run),
        [ShapeVerb::RemoveHyperedge, ShapeVerb::AddHyperedge]
    );
    assert_eq!(
        counts(&run),
        [0, 1, 0],
        "the dock is out of the kitchen that is left"
    );
    assert_nobody_is_missing(&run.graph);
}

#[test]
fn a_tie_that_holds_many_is_cut_whole() {
    let cut = "(for-each (hyperedges HyperedgeType/KITCHEN) (remove-hyperedge it))";
    let run = run(&[rule("a-raid", 2, cut), census("b-count")]);
    assert_eq!(counts(&run), [0, 0, 0]);
    assert_nobody_is_missing(&run.graph);
}

#[test]
fn no_form_leaves_a_tie_to_nobody() {
    let kitchen = |members: &str| {
        rule(
            "a-kitchen",
            2,
            &format!("(add-hyperedge HyperedgeType/KITCHEN empty (members {members}))"),
        )
    };
    // Nobody at all does not load.
    assert!(refused(&[kitchen("")]).contains("names nobody"));
    // The same group twice is not two groups.
    let line = "(member NodeType/SOCIAL_CLASS self (kitchen/hours 1))";
    let twice = refused(&[kitchen(&format!("{line} {line}"))]);
    assert!(twice.contains("E-EVAL-031"), "{twice}");
    // No verb takes one member out, and no rule removes a group from under its ties.
    let taken = refused(&[rule(
        "a-out",
        2,
        "(for-each (hyperedges HyperedgeType/KITCHEN) :as k (remove-member k self))",
    )]);
    assert!(taken.contains("remove-member"), "{taken}");
    let gone = refused(&[rule("a-gone", 2, "(remove-node self)")]);
    assert!(gone.contains("may not make or remove an element"), "{gone}");
}

#[test]
fn cutting_what_is_not_there_and_making_what_is_are_refused() {
    let absent = refused(&[rule("a-cut", 1, "(remove-edge EdgeType/GRUDGE self DOCK)")]);
    assert!(absent.contains("E-EVAL-031"), "{absent}");
    let make = "(add-edge EdgeType/SOLIDARITY OWNER DOCK :strength 0.25c)";
    let twice = refused(&[rule("a-make", 1, make), rule("b-make", 2, make)]);
    assert!(twice.contains("E-EVAL-031"), "{twice}");
    let cut = "(for-each (hyperedges HyperedgeType/KITCHEN) (remove-hyperedge it))";
    let both = refused(&[rule("a-raid", 2, &format!("{cut} {cut}"))]);
    assert!(both.contains("E-EVAL-031"), "{both}");
}

/// The fuel proof multiplies by how many ties there can be, so a type fills up and never spills.
#[test]
fn a_type_of_tie_fills_up_and_a_cut_makes_room_again() {
    let strike = |name: &str| {
        format!("(add-hyperedge HyperedgeType/STRIKE {name} (members self) (strike/turns 1))")
    };
    let full = refused(&[rule(
        "a-two",
        2,
        &format!("{} {}", strike("one"), strike("two")),
    )]);
    assert!(
        full.contains("HyperedgeType/STRIKE is full: 1 of 1"),
        "{full}"
    );
    let swap = run(&[
        rule("a-one", 2, &strike("one")),
        rule(
            "b-swap",
            2,
            &format!(
                "(for-each (hyperedges HyperedgeType/STRIKE) (remove-hyperedge it)) {}",
                strike("two")
            ),
        ),
    ]);
    swap.outcome.as_ref().expect("a cut gives its place back");
    assert_eq!(swap.graph.hyperedges("STRIKE").len(), 1);
}

#[test]
fn a_type_of_tie_with_no_room_declared_cannot_be_made() {
    let no_room = WORLD.replace(
        "(ceiling HyperedgeType/STRIKE :ceiling 1 :max-members 3)",
        "",
    );
    let strike = "(add-hyperedge HyperedgeType/STRIKE one (members self) (strike/turns 1))";
    let refusal = run_in(&no_room, &[rule("a-one", 2, strike)])
        .outcome
        .expect_err("a tie nothing bounds is refused");
    assert!(refusal.contains("E-LOAD-04"), "{refusal}");
    // GRUDGE has one tie and no declared room, so its ceiling is that one.
    let grudge = refused(&[rule(
        "a-one",
        1,
        "(add-edge EdgeType/GRUDGE self DOCK :strength 0.5c)",
    )]);
    assert!(
        grudge.contains("EdgeType/GRUDGE is full: 1 of 1"),
        "{grudge}"
    );
    let small = WORLD.replace(
        "(ceiling HyperedgeType/KITCHEN :ceiling 2 :max-members 3)",
        "(ceiling HyperedgeType/KITCHEN :ceiling 2 :max-members 1)",
    );
    let refusal = run_in(&small, &[census("a-count")])
        .outcome
        .expect_err("a scenario may not open over its own room");
    assert!(refusal.contains("E-LOAD-041"), "{refusal}");
}

/// What a tie starts with is checked when the rule loads, before any turn runs.
#[test]
fn a_malformed_tie_does_not_load() {
    let cases = [
        (
            "(add-edge EdgeType/SOLIDARITY self DOCK 0.25c)",
            ":strength",
        ),
        (
            "(add-edge EdgeType/SOLIDARITY self DOCK :strength 0.25c (solidarity/strength 0.5c))",
            "E-PARSE-041",
        ),
        (
            "(add-edge EdgeType/SOLIDARITY self DOCK :strength 0.25c (strike/turns 1))",
            "E-TYPE-014",
        ),
        (
            "(add-hyperedge HyperedgeType/KITCHEN more (members self))",
            "E-LOAD-047",
        ),
        (
            "(add-hyperedge HyperedgeType/KITCHEN more (members (member NodeType/SOCIAL_CLASS self)))",
            "E-LOAD-047",
        ),
        (
            "(add-hyperedge HyperedgeType/STRIKE shape (members self))",
            "E-PARSE-022",
        ),
        (
            "(for-each (nodes NodeType/SOCIAL_CLASS) \
               (add-hyperedge HyperedgeType/STRIKE four (members self DOCK OWNER it)))",
            "E-LOAD-042",
        ),
    ];
    for (effect, expected) in cases {
        let refusal = refused(&[rule("a-bad", 2, effect)]);
        assert!(refusal.contains(expected), "{effect}\n  gave: {refusal}");
    }
}

/// The same turn, twice, is the same world to the byte, ties and names included.
#[test]
fn ties_made_by_rule_replay_exactly() {
    let rules = [
        rule(
            "a-make",
            2,
            "(remove-edge EdgeType/GRUDGE self DOCK) \
             (add-edge EdgeType/SOLIDARITY self DOCK :strength 0.75c) \
             (add-hyperedge HyperedgeType/STRIKE walkout (members DOCK self) (strike/turns 1))",
        ),
        census("b-count"),
    ];
    let (first, second) = (run(&rules), run(&rules));
    let after = |run: &Run| run.outcome.as_ref().expect("the turn ran").world_after;
    assert_eq!(after(&first), after(&second));
    assert_eq!(first.sink.events, second.sink.events);
}
