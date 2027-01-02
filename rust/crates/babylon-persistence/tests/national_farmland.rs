//! Farmland (ADR440): the game opens every place's farms on land they hold, measures what they make, and the soil
//! that a place's farming wears costs its next harvests more hours.
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_persistence::economic_catalog::{
    self, CapturedEconomicCatalog, EconomicCatalogError, EconomicSiteSeed, ModRules,
    SourceArtifactKind,
};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::national_economy;
use babylon_tick::farmland;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

type Live = MaterialReplaySession<HypergraphStore>;

const CALIFORNIA: u64 = 6;
const MICHIGAN: u64 = 26;
const NEW_MEXICO: u64 = 35;
const LATIN_AMERICA: u64 = farmland::ABROAD + 9;

/// The game's own defines with one change, and the mods after its rules.
fn capture(
    change: (&str, &str),
    mods: &ModRules,
) -> Result<CapturedEconomicCatalog, EconomicCatalogError> {
    let game = economic_catalog::national_game_catalog_input();
    let defines = game
        .sources
        .iter()
        .find(|source| source.kind() == SourceArtifactKind::NationalGamePolicy)
        .expect("the game's defines")
        .bytes();
    let defines = std::str::from_utf8(defines).expect("the defines are text");
    assert!(defines.contains(change.0), "{change:?}");
    CapturedEconomicCatalog::capture_national_campaign_with_mods(
        economic_catalog::national_catalog_input_for(
            defines.replacen(change.0, change.1, 1).as_bytes(),
        )?,
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036)),
        mods,
    )
}

fn session(change: (&str, &str), mods: &ModRules) -> Live {
    capture(change, mods)
        .expect("the game captures")
        .create_foundation(
            ReplaySessionId::try_from("farm/land").expect("a stable name"),
            ReplaySeed::new(319),
        )
        .expect("the foundation")
        .into_session()
        .expect("a typed session")
}

fn advance(live: &mut Live) {
    let actions = babylon_practice_contract::organizer_action_batch(
        live.material()
            .organizer_config()
            .expect("the game's organizer"),
        live.material()
            .organizer_state()
            .expect("current organizer"),
        None,
        live.graph_session().session_identity().clone(),
    )
    .expect("an ordinary organizer period");
    let tick = live.prepare_advance(&actions).expect("a closed period");
    live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
        Ok::<_, &str>(ReplayCommitDisposition::Committed)
    })
    .expect("the period publishes");
}

/// The graph holds a whole number as a binary64; printing it to no decimals gives its exact digits.
fn whole(value: f64) -> u64 {
    format!("{value:.0}").parse().expect("a whole number")
}

fn field(live: &Live, node: NodeId, field: &str) -> u64 {
    let graph = live.graph_session().graph();
    whole(graph.node_attribute(node, field).expect("a land's field"))
}

/// Each land's node by its code.
fn lands(live: &Live) -> BTreeMap<u64, NodeId> {
    let nodes = live.graph_session().graph().nodes(farmland::LAND);
    let lands: BTreeMap<_, _> = nodes
        .iter()
        .map(|node| (field(live, *node, farmland::CODE), *node))
        .collect();
    assert_eq!(lands.len(), nodes.len(), "one land for each code");
    lands
}

/// One field of every land, by code.
fn read(live: &Live, name: &str) -> BTreeMap<u64, u64> {
    lands(live)
        .into_iter()
        .map(|(code, node)| (code, field(live, node, name)))
        .collect()
}

/// Every hours factor that the plans of the next period stand on, once each.
fn planned_factors(live: &Live) -> BTreeSet<u64> {
    let equipment = &live.material().state().capacity_reservations.equipment;
    equipment
        .grounds
        .iter()
        .map(|row| row.hours_factor_ppb)
        .collect()
}

/// A mod that wears Michigan's soil out by half in one period.
const MOD: &str = r#"(rule mod-test/dust
  :role mechanic
  :evidence designed
  :material-basis "A test mod: in period 2 the wind takes half of Michigan's soil."
  :fuel 128
  (anchor :after metabolism)
  (bindings
    (binding period :tick)
    (binding code :field land/code))
  (when (and (= period 1) (= code 26)))
  (effects
    (update-node self land/soil (set 500000000))))
"#;

#[test]
fn every_place_with_farms_opens_on_land_that_they_hold_whole() {
    let live = session(AS_SHIPPED, &ModRules::default());
    let graph = live.graph_session().graph();
    let lands = lands(&live);
    // Forty-nine states, the Caribbean and the twelve regions abroad.
    assert_eq!(lands.len(), 62, "{:?}", lands.keys());
    let holdings = graph.hyperedges(farmland::HOLDING);
    assert_eq!(holdings.len(), lands.len());
    let mut farms = 0;
    for holding in holdings {
        let members = graph.members_of(holding).expect("the holding's members");
        let (land, holders): (Vec<_>, Vec<_>) = members
            .into_iter()
            .partition(|node| graph.node_type_of(*node) == Ok(farmland::LAND));
        let [land] = land[..] else {
            panic!("one land to a holding: {land:?}");
        };
        let held: u64 = holders
            .iter()
            .map(|farm| {
                whole(
                    graph
                        .membership_attribute(holding, *farm, farmland::ACRES_HELD)
                        .expect("the farm's acres"),
                )
            })
            .sum();
        assert_eq!(
            held,
            field(&live, land, farmland::ACRES),
            "all of it is held"
        );
        farms += holders.len();
    }
    // Whoever plans to grow food holds land, but where the record has no farmland: Alaska, the capital and the islands
    // of the Pacific.
    let food = national_economy::commodity_good_id("food");
    let catalog = capture(AS_SHIPPED, &ModRules::default()).expect("the game captures");
    let opening = catalog.opening();
    let recipes: BTreeSet<_> = opening
        .recipes
        .iter()
        .filter(|recipe| recipe.output.good_id == food)
        .map(|recipe| recipe.id)
        .collect();
    let grows = |site: &&EconomicSiteSeed| {
        site.processes
            .iter()
            .any(|process| recipes.contains(&process.recipe) && process.planned_batches > 0)
    };
    let (landed, landless): (Vec<_>, Vec<_>) = opening
        .sites
        .iter()
        .filter(grows)
        .map(|site| site.location)
        .partition(|at| farmland::land_code(*at).is_some_and(|code| lands.contains_key(&code)));
    assert_eq!(farms, landed.len());
    for at in landless {
        let at = at.to_string();
        let known = ["county:02", "county:11", "dependency:"];
        assert!(known.iter().any(|place| at.starts_with(place)), "{at}");
    }
}

/// No change to the game's defines.
const AS_SHIPPED: (&str, &str) = ("[land]", "[land]");

#[test]
fn hard_worked_soil_costs_the_next_harvest_more_hours() {
    let mut live = session(AS_SHIPPED, &ModRules::default());
    advance(&mut live);
    let one = 1_000_000_000;
    // Nothing was worked before the first period, so it wears nothing; what it made is measured.
    assert!(read(&live, farmland::SOIL)
        .values()
        .all(|soil| *soil == one));
    let made = read(&live, farmland::MADE);
    assert!(made.values().all(|units| *units > 0), "{made:?}");
    let sent = read(&live, farmland::SENT_ABROAD);
    assert!(
        sent[&LATIN_AMERICA] > 0,
        "the country buys its food: {sent:?}"
    );
    assert!(sent.iter().all(|(code, units)| *units <= made[code]));

    advance(&mut live);
    let soil = read(&live, farmland::SOIL);
    let factor = read(&live, farmland::HOURS_FACTOR);
    // New Mexico loses 23.06 tons an acre a year and Michigan 2.73, of the 1,000 in a plough layer.
    assert!(soil[&NEW_MEXICO] < one - 1_000_000, "{soil:?}");
    assert!(soil[&MICHIGAN] > one - 300_000, "{soil:?}");
    assert!(
        soil.values().all(|soil| *soil < one),
        "every place's farms wear the soil faster than it forms: {soil:?}"
    );
    assert!(factor[&NEW_MEXICO] > factor[&MICHIGAN]);
    // California's farms pump 908 millionths of its well water in a period of the opening's work and 573 come back;
    // Michigan's stock of it is nowhere published, so nothing is taken from it (ADR511).
    let wells = read(&live, farmland::WELLS);
    assert!(
        (one - 700_000..one - 100_000).contains(&wells[&CALIFORNIA]),
        "{wells:?}"
    );
    assert_eq!(wells[&MICHIGAN], one);
    let tons = read(&live, farmland::TONS_LOST);
    // The survey's 4.74 tons an acre of 364 million acres is 1.7 billion tons a year, about 133 million a period.
    let home: u64 = tons
        .iter()
        .filter(|(code, _)| **code < farmland::ABROAD)
        .map(|(_, tons)| tons)
        .sum();
    assert!((100_000_000..150_000_000).contains(&home), "{home}");
    let others = read(&live, farmland::TONS_LOST_FOR_OTHERS);
    assert!(others[&LATIN_AMERICA] > 0 && others.iter().all(|(code, lost)| *lost <= tons[code]));
    // Every farm on worn soil plans its next batches at the hours its land asks.
    let asked: BTreeSet<_> = factor
        .into_values()
        .filter(|factor| *factor != one)
        .collect();
    assert_eq!(planned_factors(&live), asked);
}

#[test]
fn a_mod_can_wear_a_place_out() {
    let mods = ModRules::from_files(vec![("dust.bsl".into(), MOD.into())])
        .expect("the mod file reads as rules");
    let mut live = session(AS_SHIPPED, &mods);
    for _ in 0..3 {
        advance(&mut live);
    }
    let factor = read(&live, farmland::HOURS_FACTOR);
    // Half the soil: the harvest is 3.4% lower, and the farm's 0.362 of the hours grow for it.
    assert!(
        (1_012_000_000..1_014_000_000).contains(&factor[&MICHIGAN]),
        "{factor:?}"
    );
}

/// A table that no soil could follow is refused when the game is captured.
#[test]
fn land_that_cannot_be_worked_is_refused() {
    for change in [
        ("farm_share_bps = 3620", "farm_share_bps = 10001"),
        ("yield_loss_bps = 681", "yield_loss_bps = 10000"),
        ("pace_ppb = 16272", "pace_ppb = 1000000001"),
        ("place = \"26\"", "place = \"99\""),
        ("place = \"26\"", "place = \"27\""),
        ("acres = 7897500", "acres = 0"),
        ("wells_loss_bps = 2512\n", ""),
        ("wells_loss_bps = 2512", "wells_loss_bps = 10000"),
    ] {
        assert!(capture(change, &ModRules::default()).is_err(), "{change:?}");
    }
}
