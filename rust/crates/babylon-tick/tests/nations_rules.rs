//! The nationalism guard and the settler program (ADR480): `content/scenarios/national/nations.bsl` on a small
//! world. The nations step counts each nation's hours and the classes' imperial rent; here they are written by
//! hand and the shipped rules decide.

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_tick::nations::{CUT, LIBERATION_HOURS};

const RULES: &str = include_str!("../../../../content/scenarios/national/nations.bsl");
const FIELDS: &str =
    include_str!("../../../../content/scenarios/national/structure-nations-fields.bscn");

fn ticked(nodes: &str) -> HypergraphStore {
    let world = format!(
        "(scenario nation/rules
           (defvocabulary NodeType (NATION_BODY SETTLER_PROGRAM HOUSEHOLD))
           (defvocabulary HyperedgeType (NATION))
           {FIELDS}
           {nodes})"
    );
    let mut graph = HypergraphStore::new();
    babylon_tick::run_once_into(&world, RULES, &mut graph, &mut CollectingSink::default())
        .expect("the world loads and ticks");
    graph
}

fn read(graph: &HypergraphStore, node: u32, field: &str) -> f64 {
    graph
        .node_attribute(NodeId(node.into()), field)
        .expect("the rule wrote it")
}

/// R1.1 of ADR367: the same hours, spent against the same police, are national liberation for a people held down
/// here and are not for the nation that holds them.
#[test]
fn hours_against_the_oppressor_count_by_whom_they_are_spent_against() {
    let body = |name: &str, oppressed: u8, hours: u32| {
        format!(
            "(node {name} NodeType/NATION_BODY (nation-body/oppressed {oppressed})
               (nation-body/hours-against {hours}))"
        )
    };
    let graph = ticked(&[body("one", 1, 40), body("two", 0, 40), body("three", 1, 0)].join("\n"));
    let hours = [0, 1, 2].map(|node| read(&graph, node, LIBERATION_HOURS));
    assert_eq!(
        hours,
        [40.0, 0.0, 0.0],
        "nothing counts because it is national"
    );
}

/// The part of the relief the program takes next, from what it takes now, the rent now and the rent before a region
/// broke away, 0 while none has.
fn cut(now: u32, rent: u32, lost: u32) -> f64 {
    let graph = ticked(&format!(
        "(node program NodeType/SETTLER_PROGRAM (settler-program/cut-bps {now})
           (settler-program/step-bps 1000) (settler-program/rent {rent})
           (settler-program/lost-rent {lost}))"
    ));
    read(&graph, 0, CUT)
}

#[test]
fn the_program_takes_only_once_a_region_is_lost_and_the_rent_with_it() {
    assert_eq!(cut(0, 100, 0), 0.0, "no region has broken away");
    assert_eq!(cut(0, 500, 500), 0.0, "the rent has not fallen");
    assert_eq!(cut(0, 499, 500), 1_000.0);
}

#[test]
fn it_goes_step_by_step_up_to_all_of_the_relief_and_back_again() {
    assert_eq!(cut(4_000, 300, 500), 5_000.0);
    assert_eq!(cut(9_500, 300, 500), 10_000.0);
    assert_eq!(cut(10_000, 300, 500), 10_000.0);
    assert_eq!(cut(4_000, 600, 500), 3_000.0);
    assert_eq!(cut(400, 600, 500), 0.0);
}
