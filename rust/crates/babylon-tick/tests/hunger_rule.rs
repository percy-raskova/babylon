//! Who starves (ADR393): `content/scenarios/national/hunger.bsl` on a small world, over the periods.
//!
//! The close leaves the living persons who got no food on the household's node, as `hunger::publish`
//! does; here each period's count is written by hand and the shipped rule decides.

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_tick::hunger::{self, STARVED, WITHOUT_FOOD_BEFORE};

const RULE: &str = include_str!("../../../../content/scenarios/national/hunger.bsl");

/// Run the rule once on a household of 100 persons whose node holds these three counts, and return the
/// starved and those remembered.
fn decide(without: u64, before: u64, starved: u64) -> (u64, u64) {
    let world = format!(
        "(scenario vitality/hunger-rule
  (defvocabulary NodeType (HOUSEHOLD))
  (deffield household/living-persons int extensive)
  (deffield household/without-food int extensive)
  (deffield household/without-food-before int extensive)
  (deffield household/starved int extensive)
  (node home NodeType/HOUSEHOLD (household/living-persons 100) (household/without-food {without})
    (household/without-food-before {before}) (household/starved {starved})))"
    );
    let mut graph = HypergraphStore::new();
    let mut sink = CollectingSink::default();
    babylon_tick::run_once_into(&world, RULE, &mut graph, &mut sink)
        .expect("the world loads and ticks");
    let read = |field| {
        let value = graph
            .node_attribute(NodeId(0), field)
            .unwrap_or_else(|error| panic!("{field}: {}", error.message));
        format!("{value}").parse().expect("a whole count")
    };
    (read(STARVED), read(WITHOUT_FOOD_BEFORE))
}

#[test]
fn a_household_with_half_its_food_shares_it_and_buries_nobody() {
    assert_eq!(decide(50, 0, 0), (0, 0));
    assert_eq!(decide(50, 40, 0), (0, 0));
}

#[test]
fn one_period_without_food_kills_nobody_and_is_remembered() {
    // Food for thirty feeds sixty at half rations, and forty go bare.
    assert_eq!(decide(70, 0, 0), (0, 40));
    assert_eq!(decide(100, 0, 0), (0, 100));
}

#[test]
fn food_in_the_next_period_saves_them() {
    assert_eq!(decide(0, 40, 0), (0, 0));
}

#[test]
fn two_periods_running_kill_the_fewer_of_the_two_counts() {
    // More went bare than before: the forty starve, and the other sixty have gone one period.
    assert_eq!(decide(100, 40, 0), (40, 60));
    // Food for forty feeds eighty at half rations: only the twenty still bare starve.
    assert_eq!(decide(60, 40, 0), (20, 0));
}

#[test]
fn the_dead_are_buried_once() {
    assert_eq!(decide(0, 0, 40), (0, 0));
}

/// A household that never went hungry carries none of the fields, and the rule leaves it so.
#[test]
fn a_household_that_never_went_hungry_stays_unwritten() {
    let world = "(scenario vitality/hunger-rule
  (defvocabulary NodeType (HOUSEHOLD))
  (deffield household/living-persons int extensive)
  (deffield household/without-food int extensive)
  (deffield household/without-food-before int extensive)
  (deffield household/starved int extensive)
  (node fed NodeType/HOUSEHOLD (household/living-persons 100))
  (node short NodeType/HOUSEHOLD (household/living-persons 100) (household/without-food 30))
  (node hungry NodeType/HOUSEHOLD (household/living-persons 100) (household/without-food 70)))";
    let mut graph = HypergraphStore::new();
    let mut sink = CollectingSink::default();
    babylon_tick::run_once_into(world, RULE, &mut graph, &mut sink)
        .expect("the world loads and ticks");
    for field in hunger::FIELDS {
        assert!(graph.node_attribute(NodeId(0), field).is_err(), "{field}");
    }
    assert!(
        graph.node_attribute(NodeId(1), STARVED).is_err(),
        "a shortage that sharing covers writes nothing"
    );
    assert_eq!(graph.node_attribute(NodeId(2), STARVED), Ok(0.0));
    assert_eq!(
        graph.node_attribute(NodeId(2), WITHOUT_FOOD_BEFORE),
        Ok(40.0)
    );
}
