//! What one landlord decides from its own books: `content/scenarios/national/homes.bsl`, one landlord and one
//! period at a time.

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use std::fmt::Write as _;

const RULES: &str = include_str!("../../../../../content/scenarios/national/homes.bsl");
const FIELDS: &str =
    include_str!("../../../../../content/scenarios/national/structure-homes-fields.bscn");
const DOLLAR: i128 = 1_000_000;

/// A property company of 100 homes at $1,000 a period, both asked and paid, with the five empty ones that people
/// moving leave, that owes nothing and has nobody behind, but for the counts and the dollars given; after one period of its rules.
fn landlord(counts: &[(&str, u64)], dollars: &[(&str, u64)]) -> HypergraphStore {
    let mut row = String::new();
    let usual = [
        ("landlord/company", 1),
        ("landlord/homes", 100),
        ("landlord/late", 0),
        ("landlord/striking", 0),
        ("landlord/stood-empty", 5),
        ("landlord/turned-away", 0),
        ("landlord/files", 0),
        ("landlord/gives-way", 0),
        ("landlord/buys", 0),
        ("landlord/homes-for-sale", 0),
    ];
    let money = [
        ("landlord/asking-rent", 1_000),
        ("landlord/sitting-rent", 1_000),
        ("landlord/floor-rent", 200),
        ("landlord/mean-owed", 0),
        ("landlord/mortgage-due", 0),
        ("landlord/cash", 0),
        ("landlord/home-price", 0),
        ("landlord/home-worth", 0),
    ];
    for (rows, given, unit) in [(&usual[..], counts, ""), (&money[..], dollars, "$")] {
        assert!(given
            .iter()
            .all(|(field, _)| rows.iter().any(|(name, _)| name == field)));
        for (field, value) in rows {
            let value = given
                .iter()
                .find(|(name, _)| name == field)
                .map_or(value, |(_, value)| value);
            write!(row, " ({field} {value}{unit})").expect("a string takes text");
        }
    }
    let world = format!(
        "(scenario homes/one-landlord (defvocabulary NodeType (HOUSEHOLD LANDLORD HOUSING_COURT HOME_MARKET))
  (defvocabulary HyperedgeType (TENANCY HOLDERS MORTGAGE HOME_LOAN))
  {FIELDS}
  (node landlord NodeType/LANDLORD {row}))"
    );
    let mut graph = HypergraphStore::new();
    babylon_tick::run_once_into(&world, RULES, &mut graph, &mut CollectingSink::default())
        .expect("the landlord decides");
    graph
}

fn micros(graph: &HypergraphStore, field: &str) -> i128 {
    graph
        .node_attribute_currency(NodeId(0), field)
        .expect("a rent")
        .micro_units()
}

fn decided(graph: &HypergraphStore, field: &str) -> bool {
    graph.node_attribute(NodeId(0), field).expect("a decision") > 0.0
}

fn asking(counts: &[(&str, u64)], dollars: &[(&str, u64)]) -> i128 {
    micros(&landlord(counts, dollars), "landlord/asking-rent")
}

/// Four to six of a hundred homes stand empty when tenants move at the usual pace, so the seventh is one too many,
/// and with three the landlord asks more (ADR431).
#[test]
fn a_landlord_asks_less_for_homes_that_stay_empty_and_more_after_it_turned_someone_away() {
    assert_eq!(asking(&[("landlord/stood-empty", 3)], &[]), 1_010 * DOLLAR);
    assert_eq!(asking(&[("landlord/stood-empty", 4)], &[]), 1_000 * DOLLAR);
    assert_eq!(asking(&[("landlord/stood-empty", 6)], &[]), 1_000 * DOLLAR);
    assert_eq!(asking(&[("landlord/stood-empty", 7)], &[]), 990 * DOLLAR);
    assert_eq!(asking(&[("landlord/turned-away", 1)], &[]), 1_010 * DOLLAR);
    let floor = [("landlord/floor-rent", 995)];
    assert_eq!(asking(&[("landlord/stood-empty", 7)], &floor), 995 * DOLLAR);
}

/// One empty home is the usual one, however few a landlord has.
#[test]
fn an_owner_of_a_few_homes_lowers_nothing_for_one_empty_home() {
    let few = |stood_empty| {
        asking(
            &[("landlord/homes", 4), ("landlord/stood-empty", stood_empty)],
            &[],
        )
    };
    assert_eq!(few(1), 1_000 * DOLLAR);
    assert_eq!(few(2), 990 * DOLLAR);
}

#[test]
fn a_company_raises_a_rent_within_a_year_and_a_rent_falls_only_for_the_next_tenant() {
    let sitting = |company, paid| {
        let books = landlord(
            &[("landlord/company", company)],
            &[
                ("landlord/asking-rent", 1_650),
                ("landlord/sitting-rent", paid),
            ],
        );
        micros(&books, "landlord/sitting-rent")
    };
    assert_eq!(sitting(1, 1_000), 1_050 * DOLLAR, "a thirteenth of the way");
    assert_eq!(sitting(0, 1_000), 1_010 * DOLLAR, "one tenancy in 65");
    assert_eq!(
        sitting(1, 2_300),
        2_290 * DOLLAR,
        "a rent falls for the next tenant alone"
    );
    assert_eq!(sitting(1, 1_650), 1_650 * DOLLAR);
}

#[test]
fn no_rent_moves_while_the_tenants_strike() {
    let books = landlord(
        &[("landlord/striking", 5)],
        &[("landlord/asking-rent", 1_650)],
    );
    assert_eq!(micros(&books, "landlord/sitting-rent"), 1_000 * DOLLAR);
}

/// An owner of a few homes files once the mean arrears pass a period's rent and the $2,610 an eviction costs.
#[test]
fn a_company_files_at_once_and_an_owner_when_it_pays() {
    let files = |company, late, owed| {
        let books = landlord(
            &[("landlord/company", company), ("landlord/late", late)],
            &[("landlord/mean-owed", owed)],
        );
        decided(&books, "landlord/files")
    };
    assert!(files(1, 1, 1));
    assert!(!files(1, 0, 0), "nobody is behind");
    assert!(!files(0, 1, 3_610));
    assert!(files(0, 1, 3_611));
}

#[test]
fn a_landlord_gives_way_when_it_cannot_pay_its_lender() {
    let gives_way = |striking, due, cash| {
        let books = landlord(
            &[("landlord/striking", striking)],
            &[("landlord/mortgage-due", due), ("landlord/cash", cash)],
        );
        decided(&books, "landlord/gives-way")
    };
    assert!(gives_way(1, 501, 500));
    assert!(!gives_way(1, 500, 500), "it can pay once more");
    assert!(!gives_way(1, 0, 0), "it owes nobody");
    assert!(!gives_way(0, 501, 500), "there is no strike to give way to");
}
