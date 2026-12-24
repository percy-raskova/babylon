//! The jails and prisons of the game (ADR450 to ADR452): who is held at the opening, everyone counted once as they come
//! and go, and what public money and the people out of work do to them.
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_persistence::economic_catalog::{
    self, CapturedEconomicCatalog, EconomicCatalogError, ModRules, SourceArtifactKind,
};
use babylon_persistence::identity::CampaignId;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::prisons::PRISON;
use babylon_tick::replay_session::ReplayCommitDisposition;
use uuid::Uuid;

type Live = MaterialReplaySession<HypergraphStore>;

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
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7450)),
        mods,
    )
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

/// One field of each prison's node, the jail first.
fn read(live: &Live, field: &str) -> Vec<u64> {
    let graph = live.graph_session().graph();
    let read = |node, field: &str| {
        whole(
            graph
                .node_attribute(node, &format!("prison/{field}"))
                .expect("the prison's field"),
        )
    };
    let mut rows: Vec<_> = graph
        .nodes(PRISON)
        .into_iter()
        .map(|node| (read(node, "code"), read(node, field)))
        .collect();
    rows.sort_unstable();
    rows.into_iter().map(|(_, value)| value).collect()
}

fn sum(live: &Live, field: &str) -> u64 {
    read(live, field).iter().sum()
}

/// No change to the game's defines.
const AS_SHIPPED: (&str, &str) = ("[prisons]", "[prisons]");

/// Wayne's jail and the State's 26 prisons hold the people the public counts give, and three periods later everyone who
/// came or went is accounted for. The engine measured the public hours and the people out of work that the rules read.
#[test]
fn the_game_holds_the_people_the_counts_give_and_loses_none() {
    let mut live = capture(AS_SHIPPED, &ModRules::default())
        .expect("the game captures")
        .create_foundation(
            ReplaySessionId::try_from("prisons/held").expect("a stable name"),
            ReplaySeed::new(319),
        )
        .expect("the foundation")
        .into_session()
        .expect("a typed session");
    let held = read(&live, "held");
    assert_eq!((held.len(), held[0]), (27, 1_481));
    assert_eq!(held[1..].iter().sum::<u64>(), 32_411);
    assert_eq!(read(&live, "share-to")[26], 10_000);
    for period in 1..=3 {
        let before = sum(&live, "held") + sum(&live, "moved");
        advance(&mut live);
        let came = sum(&live, "taken") + sum(&live, "elsewhere");
        let left = sum(&live, "released") + sum(&live, "freed") + sum(&live, "dead");
        assert_eq!(
            sum(&live, "held") + sum(&live, "moved"),
            before + came - left,
            "period {period}"
        );
        println!(
            "PRISONS {period}: held {}, taken {}, released {}, organized {}, public hours {:?}, street hours {:?}",
            sum(&live, "held"),
            sum(&live, "taken"),
            sum(&live, "released"),
            sum(&live, "members"),
            &read(&live, "public-hours")[..2],
            &read(&live, "street-hours")[..2],
        );
    }
    // The county pays for its jail and the State for its prisons, so the State's hours hold the county's.
    let public = read(&live, "public-hours");
    assert!(public[0] > 0 && public[1] > public[0], "{public:?}");
    // Only Wayne County has a street economy (ADR490), and it stands in the State's hours too.
    let street = read(&live, "street-hours");
    assert!(street[0] > 0 && street[1] == street[0], "{street:?}");
    assert_eq!(
        read(&live, "standing"),
        [0; 27],
        "none rises at the opening"
    );
}

/// Defines whose prisons cannot be played are refused when the campaign is captured.
#[test]
fn prisons_that_cannot_be_played_are_refused() {
    for change in [
        ("officers = 750", "officers = 926"),
        ("held = 1481", "held = 0"),
        ("hold_bps = 5000", "hold_bps = 10001"),
        (
            "recruit_hours = 4\nsearch_hours",
            "recruit_hours = 0\nsearch_hours",
        ),
        ("key = \"baraga\"", "key = \"alger\""),
    ] {
        assert!(capture(change, &ModRules::default()).is_err(), "{change:?}");
    }
}
