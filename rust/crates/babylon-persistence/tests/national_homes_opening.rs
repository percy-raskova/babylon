//! Wayne's landlords and its housing court as the game opens (ADR430), held to the settings they are read from:
//! `[homes]` of `content/scenarios/national-rebuilt/game.toml`. A setting can change without a line of this file.

use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog};
use babylon_persistence::identity::CampaignId;
use babylon_tick::homes;
use std::collections::BTreeMap;
use toml::Table;
use uuid::Uuid;

const GAME: &str = include_str!("../../../../content/scenarios/national-rebuilt/game.toml");

fn number(table: &Table, key: &str) -> i128 {
    table[key].as_integer().expect("a whole number").into()
}

fn yes(table: &Table, key: &str) -> bool {
    table[key].as_bool().expect("yes or no")
}

fn rows<'a>(table: &'a Table, key: &str) -> Vec<&'a Table> {
    table[key]
        .as_array()
        .expect("a list")
        .iter()
        .map(|row| row.as_table().expect("a landlord"))
        .collect()
}

#[test]
fn the_landlords_and_the_court_open_with_what_the_settings_give_them() {
    let settings: Table = GAME.parse().expect("the game's settings");
    let settings = settings["homes"].as_table().expect("the homes");
    let live = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036)),
    )
    .expect("the national campaign")
    .create_foundation(
        ReplaySessionId::try_from("homes/opening").expect("a session's name"),
        ReplaySeed::new(319),
    )
    .expect("the country builds the foundation")
    .into_session()
    .expect("a session");
    let (graph, names) = (
        live.graph_session().graph(),
        live.graph_session().stable_resolver(),
    );
    let count = |node: NodeId, field: &str| graph.node_attribute(node, field).expect("a count");
    let micros = |node: NodeId, field: &str| {
        graph
            .node_attribute_currency(node, field)
            .expect("money")
            .micro_units()
    };

    let [housing_court] = graph.nodes(homes::HOUSING_COURT)[..] else {
        panic!("the county has one housing court");
    };
    for (field, setting) in homes::COURT_COUNTS.into_iter().zip([
        "removals_a_period",
        "rent_share_bps",
        "catch_up_bps",
        "strike_cut_bps",
        "court_periods",
        "lender_periods",
        "meeting_homes",
    ]) {
        assert_eq!(
            whole(count(housing_court, field)),
            number(settings, setting),
            "{field}"
        );
    }

    let landlords: BTreeMap<String, NodeId> = graph
        .nodes(homes::LANDLORD)
        .into_iter()
        .map(|node| match names.node_key(node) {
            Ok(StableElementKey::Node { local_name, .. }) => (local_name.clone(), node),
            other => panic!("a landlord's name: {other:?}"),
        })
        .collect();
    let (companies, pools) = (rows(settings, "landlord"), rows(settings, "pool"));
    assert_eq!(landlords.len(), companies.len() + pools.len());
    for (row, alone) in companies
        .iter()
        .map(|row| (*row, true))
        .chain(pools.iter().map(|row| (*row, false)))
    {
        let key = row["key"].as_str().expect("a key");
        let (_, node) = landlords
            .iter()
            .find(|(name, _)| name.ends_with(key))
            .expect("the landlord is in the county");
        let node = *node;
        assert_eq!(
            count(node, "landlord/company") > 0.0,
            yes(row, "company"),
            "{key}"
        );
        let let_homes = whole(count(node, "landlord/let"));
        if alone {
            let homes = number(row, "homes");
            assert_eq!(whole(count(node, "landlord/homes")), homes, "{key}");
            let to_let = 10_000 - number(settings, "empty_bps");
            assert_eq!(let_homes, homes * to_let / 10_000, "{key}");
        }
        let rent = number(if alone { row } else { settings }, "rent_usd") * 1_000_000;
        assert_eq!(micros(node, "landlord/sitting-rent"), rent, "{key}");
        assert_eq!(micros(node, "landlord/asking-rent"), rent, "{key}");
        let floor = number(settings, "floor_rent_usd") * 1_000_000;
        assert_eq!(micros(node, "landlord/floor-rent"), floor, "{key}");
        let payment = rent * let_homes * number(settings, "mortgage_bps") / 10_000;
        let due = if yes(row, "mortgaged") { payment } else { 0 };
        assert_eq!(micros(node, "landlord/mortgage-due"), due, "{key}");
        let reserve = payment * number(settings, "reserve_periods");
        assert_eq!(micros(node, "landlord/reserve"), reserve, "{key}");
    }

    // An act can name a landlord with a name of its own, and never a row that stands for many small holdings.
    let known = &live
        .material()
        .organizer_config()
        .expect("the game's organization")
        .county_landlords;
    assert_eq!(known.len(), landlords.len());
    for row in known {
        let of_many = pools
            .iter()
            .any(|pool| pool["label"].as_str() == Some(row.label.as_str()));
        assert_eq!(row.many, of_many, "{}", row.label);
    }
}

/// A count as the settings hold it.
fn whole(value: f64) -> i128 {
    format!("{value:.0}").parse().expect("a whole count")
}
