//! What the game's graph opens with, held to the settings it is read from: Wayne's landlords and its housing court
//! (ADR430) and the regions abroad (ADR392). A setting can change without a line of this file.

use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog};
use babylon_persistence::identity::CampaignId;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::{homes, labour_access};
use std::collections::BTreeMap;
use std::sync::LazyLock;
use toml::Table;
use uuid::Uuid;

type Live = MaterialReplaySession<HypergraphStore>;

const GAME: &str = include_str!("../../../../content/scenarios/national-rebuilt/game.toml");
const ABROAD: &str = include_str!("../../../../content/scenarios/national-rebuilt/abroad.toml");

/// The game as it opens, built once, with the people of each region abroad.
static OPEN: LazyLock<(BTreeMap<ForeignCounterpart, u64>, Live)> = LazyLock::new(|| {
    let captured = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036)),
    )
    .expect("the national campaign");
    let mut abroad = BTreeMap::new();
    for row in &captured.opening().households {
        if let EconomicLocation::Foreign(region) = row.location {
            *abroad.entry(region).or_default() += row.persons;
        }
    }
    let live = captured
        .create_foundation(
            ReplaySessionId::try_from("opening/graph").expect("a session's name"),
            ReplaySeed::new(319),
        )
        .expect("the country builds the foundation")
        .into_session()
        .expect("a session");
    (abroad, live)
});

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
    let (_, live) = &*OPEN;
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

/// Each region abroad opens held by its own owners or by rulers on a cut, as the settings name them; a movement opens
/// where they open one, with their part of the region's people; and every region has the settings' prices.
#[test]
fn the_regions_abroad_open_with_the_politics_the_settings_give_them() {
    let settings: Table = ABROAD.parse().expect("the settings of the world abroad");
    let politics = settings["abroad"]["politics"].as_table().expect("politics");
    let tuned: Table = GAME.parse().expect("the game's settings");
    let pace = |key: &str| {
        number(
            tuned["pace"][key].as_table().expect("a tuned number"),
            "value",
        )
    };
    let lists = |key: &str, region: ForeignCounterpart| {
        let named = politics[key].as_array().expect("a list of regions");
        named
            .iter()
            .any(|name| name.as_str() == Some(region.as_str()))
    };
    let (abroad, live) = &*OPEN;
    let graph = live.graph_session().graph();
    let nodes = graph.nodes(labour_access::REGION);
    assert_eq!(nodes.len(), ForeignCounterpart::ALL.len());
    let mut movements = 0;
    for region in ForeignCounterpart::ALL {
        let node = nodes
            .iter()
            .find(|node| {
                graph
                    .node_attribute(**node, labour_access::CODE)
                    .is_ok_and(|code| whole(code) == region as i128)
            })
            .expect("the region is on the graph");
        let read = |field| whole(graph.node_attribute(*node, field).expect("a count"));
        let holder = if lists("rulers_on_a_cut", region) {
            2
        } else {
            1
        };
        assert_eq!(read(labour_access::HOLDER), holder, "{region:?}");
        let people = abroad[&region];
        let members = if lists("movements_open", region) {
            movements += 1;
            i128::from(people) * pace("movements_abroad") / 1_000_000
        } else {
            0
        };
        assert!(people > 0);
        assert_eq!(read(labour_access::MEMBERS), members, "{region:?}");
        for (field, setting) in [
            (labour_access::MEMBER_HOURS, "member_hours"),
            (labour_access::RECRUIT_HOURS, "recruit_hours"),
            (labour_access::ARREST_HOURS, "arrest_hours"),
        ] {
            assert_eq!(read(field), number(politics, setting), "{field}");
        }
        assert_eq!(read(labour_access::POLICE_BPS), pace("police_abroad"));
    }
    assert!(movements > 0);
}
