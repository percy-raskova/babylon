//! Who is owed food stamps, and how much (ADR404): `content/scenarios/national/food-stamps.bsl` on a small world.
//!
//! The close leaves each county household's needs, income and savings on its node, as `food_stamps::publish`
//! does; here the evidence is written by hand and the shipped rule decides.

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_tick::food_stamps::{
    CHILDREN, COVERED, FOOD_COST, INCOME, NEEDS_COST, OUT_OF_WORK, SAVINGS, STAMPS,
};
use std::fmt::Write as _;

const RULE: &str = include_str!("../../../../content/scenarios/national/food-stamps.bsl");
const FIELDS: &str = "(defvocabulary NodeType (HOUSEHOLD))
  (deffield household/living-persons int extensive)
  (deffield household/homes int extensive)
  (deffield household/needs-cost int extensive)
  (deffield household/food-cost int extensive)
  (deffield household/income int extensive)
  (deffield household/savings int extensive)
  (deffield household/children int extensive)
  (deffield household/out-of-work int extensive)
  (deffield household/food-stamps real extensive)
  (deffield household/food-stamps-persons int extensive)";

/// A household of 100 persons in 40 homes whose needs cost $1,000, $600 of it food, with no income, no
/// savings, 20 children and nobody out of work, but for the fields given.
fn household(changed: &[(&str, u64)]) -> HypergraphStore {
    let mut row = String::from("(household/living-persons 100) (household/homes 40)");
    for (field, usual) in [
        (NEEDS_COST, 1_000),
        (FOOD_COST, 600),
        (INCOME, 0),
        (SAVINGS, 0),
        (CHILDREN, 20),
        (OUT_OF_WORK, 0),
    ] {
        let value = changed
            .iter()
            .find(|(name, _)| *name == field)
            .map_or(usual, |(_, value)| *value);
        write!(row, " ({field} {value})").expect("a string takes text");
    }
    for (field, value) in changed.iter().filter(|(name, _)| *name == STAMPS) {
        write!(row, " ({field} {value})").expect("a string takes text");
    }
    ticked(&format!("(node home NodeType/HOUSEHOLD {row})"))
}

fn ticked(node: &str) -> HypergraphStore {
    let world = format!("(scenario vitality/food-stamps-rule {FIELDS} {node})");
    let mut graph = HypergraphStore::new();
    babylon_tick::run_once_into(&world, RULE, &mut graph, &mut CollectingSink::default())
        .expect("the world loads and ticks");
    graph
}

/// The dollars owed and the persons covered; none where the rule wrote nothing.
fn owed(changed: &[(&str, u64)]) -> Option<(f64, f64)> {
    let graph = household(changed);
    let read = |field| graph.node_attribute(NodeId(0), field).ok();
    read(STAMPS).map(|dollars| (dollars, read(COVERED).expect("written together")))
}

#[test]
fn a_household_is_owed_what_it_lacks_up_to_its_food() {
    assert_eq!(owed(&[]), Some((600.0, 100.0)), "no income: its food whole");
    assert_eq!(owed(&[(INCOME, 400)]), Some((600.0, 100.0)));
    assert_eq!(owed(&[(INCOME, 700)]), Some((300.0, 100.0)));
    assert_eq!(owed(&[(INCOME, 999)]), Some((1.0, 100.0)));
}

#[test]
fn a_household_whose_income_covers_its_needs_is_owed_nothing() {
    assert_eq!(owed(&[(INCOME, 1_000)]), None);
    assert_eq!(owed(&[(INCOME, 5_000)]), None);
}

/// The federal limit: 3,000 dollars a home, so 120,000 over forty.
#[test]
fn savings_over_the_limit_end_it() {
    assert_eq!(owed(&[(SAVINGS, 120_000)]), Some((600.0, 100.0)));
    assert_eq!(owed(&[(SAVINGS, 120_001)]), None);
}

#[test]
fn a_jobless_adult_past_the_limit_is_covered_only_for_a_child() {
    assert_eq!(owed(&[(OUT_OF_WORK, 20)]), Some((600.0, 100.0)));
    assert_eq!(owed(&[(OUT_OF_WORK, 45)]), Some((450.0, 75.0)));
    assert_eq!(
        owed(&[(OUT_OF_WORK, 100), (CHILDREN, 0)]),
        None,
        "nobody is covered"
    );
}

/// What was owed ends when the need does, and a household never owed anything stays unwritten.
#[test]
fn the_debt_ends_with_the_need() {
    assert_eq!(owed(&[(INCOME, 1_000), (STAMPS, 250)]), Some((0.0, 0.0)));
    let graph =
        ticked("(node home NodeType/HOUSEHOLD (household/living-persons 0) (household/homes 0))");
    for field in [STAMPS, COVERED, NEEDS_COST] {
        assert!(graph.node_attribute(NodeId(0), field).is_err(), "{field}");
    }
}
