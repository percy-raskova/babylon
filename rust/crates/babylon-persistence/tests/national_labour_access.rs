//! The labour of the regions abroad (ADR392): the game measures what each region sends the country and how its
//! people live, a region breaks away once its movement outweighs what going along leaves them, and a mod shuts a
//! region through the same fields.
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::economic_location::ForeignCounterpart;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_persistence::economic_catalog::{
    self, CapturedEconomicCatalog, EconomicCatalogError, ModRules, SourceArtifactKind,
};
use babylon_persistence::identity::CampaignId;
use babylon_tick::labour_access;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::collections::BTreeMap;
use uuid::Uuid;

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

fn advance(live: &mut MaterialReplaySession<HypergraphStore>) {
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

/// One field of each region's node, by region.
fn read(
    live: &MaterialReplaySession<HypergraphStore>,
    field: &str,
) -> BTreeMap<ForeignCounterpart, u64> {
    let graph = live.graph_session().graph();
    let read = |node, field| {
        whole(
            graph
                .node_attribute(node, field)
                .expect("the region's field"),
        )
    };
    let nodes = graph.nodes(labour_access::REGION);
    let by_code: BTreeMap<_, _> = ForeignCounterpart::ALL
        .into_iter()
        .zip(1..)
        .map(|(region, code)| {
            let node = nodes
                .iter()
                .find(|node| read(**node, labour_access::CODE) == code)
                .expect("a node for each region");
            (region, read(*node, field))
        })
        .collect();
    assert_eq!(nodes.len(), by_code.len());
    by_code
}

/// No change to the game's defines.
const AS_SHIPPED: (&str, &str) = ("[abroad.politics]", "[abroad.politics]");

/// A mod that, in period 2, leaves China a quarter of what it sends and shuts Mexico out, and that lets India's
/// movement grow to half its people in period 3.
const MOD: &str = r#"(rule mod-test/shut-two
  :role mechanic
  :evidence designed
  :material-basis "A test mod: from period 2 China sends the country a quarter and Mexico nothing."
  :fuel 128
  (anchor :after imperial-rent)
  (bindings
    (binding period :tick)
    (binding shipped :field region/shipped-grams)
    (binding code :field region/code))
  (when (and (= period 2) (or (= code 2) (= code 3))))
  (effects
    (update-node self region/limited (set 1))
    (update-node self region/limit-grams (set (if (= code 3) (floor (/ (* shipped 2500) 10000)) 0)))))

(rule mod-test/india-organizes
  :role mechanic
  :evidence designed
  :material-basis "A test mod: in period 2 half of India's people are in its movement."
  :fuel 128
  (anchor :after imperial-rent)
  (bindings
    (binding period :tick)
    (binding persons :field region/persons)
    (binding code :field region/code))
  (when (and (= period 2) (= code 5)))
  (effects
    (update-node self region/members (set (floor (/ persons 2))))))
"#;

fn session(mods: &ModRules) -> MaterialReplaySession<HypergraphStore> {
    capture(AS_SHIPPED, mods)
        .expect("the game with a mod captures")
        .create_foundation(
            ReplaySessionId::try_from("labour/access").expect("a stable name"),
            ReplaySeed::new(319),
        )
        .expect("the foundation")
        .into_session()
        .expect("a typed session")
}

/// A mod shuts China and Mexico, and then India's movement outweighs its police: each sends only what is left from
/// the period it acts in, no other region is limited, and the region that broke away changes hands.
#[test]
fn a_region_sends_only_what_a_rule_leaves_from_the_period_it_acts() {
    let mods = ModRules::from_files(vec![("abroad.bsl".into(), MOD.into())])
        .expect("the mod file reads as rules");
    let mut live = session(&mods);
    advance(&mut live);
    let first = read(&live, labour_access::SHIPPED_GRAMS);
    assert!(
        first.values().all(|grams| *grams > 0),
        "every region sends the country goods: {first:?}"
    );
    let limited = read(&live, labour_access::LIMITED);
    assert!(limited.values().all(|on| *on == 0), "{limited:?}");
    let home_before = home(&live);
    // Of 330 million residents about half are at work, and a person's food and clothes cost a period from some
    // tens to some hundreds of dollars.
    assert!(
        (100_000_000..250_000_000).contains(&home_before.0),
        "{home_before:?}"
    );
    assert!(
        (10_000_000..5_000_000_000).contains(&home_before.1),
        "{home_before:?}"
    );

    advance(&mut live);
    let limited = read(&live, labour_access::LIMITED);
    let second = read(&live, labour_access::SHIPPED_GRAMS);
    for (region, on) in limited {
        match region {
            ForeignCounterpart::China => {
                assert_eq!(on, 1);
                let limit = read(&live, labour_access::LIMIT_GRAMS)[&region];
                assert_eq!(limit, first[&region] * 2_500 / 10_000);
                let sent = second[&region];
                assert!(sent > 0 && sent <= limit, "{sent} grams of {limit}");
            }
            ForeignCounterpart::Mexico => {
                assert_eq!(on, 1);
                assert_eq!(second[&region], 0, "the mod shut Mexico out");
            }
            _ => assert_eq!(on, 0, "{region:?} is not limited"),
        }
    }

    // A limited region keeps what stood in its last open period, and an open one goes on being measured.
    let (since, open) = (
        read(&live, labour_access::LIMITED_SINCE),
        read(&live, labour_access::OPEN_GRAMS),
    );
    let (at_work, price) = home(&live);
    for (region, since) in since {
        let kept = [labour_access::OPEN_AT_WORK, labour_access::OPEN_NEEDS_PRICE]
            .map(|field| read(&live, field)[&region]);
        if matches!(
            region,
            ForeignCounterpart::China | ForeignCounterpart::Mexico
        ) {
            assert_eq!((since, open[&region]), (2, first[&region]));
            assert_eq!(kept, [home_before.0, home_before.1]);
            assert!(
                read(&live, labour_access::OPEN_RENT)[&region] > 0,
                "the rent of period 1"
            );
        } else {
            assert_eq!((since, open[&region]), (0, second[&region]));
            assert_eq!(kept, [at_work, price]);
        }
    }

    let holders = read(&live, labour_access::HOLDER);
    assert_eq!(holders[&ForeignCounterpart::India], 2, "rulers on a cut");
    assert_eq!(holders[&ForeignCounterpart::China], 1, "its own owners");
    let given = read(&live, labour_access::HOURS_GIVEN);
    let persons = read(&live, labour_access::PERSONS);
    for (region, hours) in &given {
        // A person gives from some hours a week to a full week's work, over the whole people.
        let each = hours / persons[region].max(1);
        assert!((20..160).contains(&each), "{region:?}: {each} hours");
    }

    advance(&mut live);
    let india = |field| read(&live, field)[&ForeignCounterpart::India];
    assert_eq!(
        india(labour_access::HOLDER),
        3,
        "its working people hold it"
    );
    assert_eq!(india(labour_access::CAUSE), 1, "its own movement tipped it");
    assert_eq!(india(labour_access::LIMITED_SINCE), 3);
    assert_eq!(india(labour_access::SHIPPED_GRAMS), 0);
    let mexico = |live: &_, field| read(live, field)[&ForeignCounterpart::Mexico];
    assert_eq!(
        mexico(&live, labour_access::MEMBERS),
        0,
        "no movement opens in Mexico"
    );
    let sender = india(labour_access::MEMBERS) * 2;

    advance(&mut live);
    let sent = read(&live, labour_access::SENT_HOURS);
    assert_eq!(sent[&ForeignCounterpart::India], sender);
    assert_eq!(sent.values().sum::<u64>(), sender, "one region has won");
    assert_eq!(
        mexico(&live, labour_access::AID_HOURS),
        sender / 5,
        "five movements still fight and share it"
    );
}

/// Left to themselves the regions keep sending: at the opening no movement is near its police, and nothing in the
/// first periods reads the calendar.
#[test]
fn no_region_breaks_away_at_the_opening() {
    let mut live = session(&ModRules::default());
    for _ in 0..3 {
        advance(&mut live);
    }
    let limited = read(&live, labour_access::LIMITED);
    assert!(limited.values().all(|on| *on == 0), "{limited:?}");
    let [members, fielded, police] = [
        labour_access::MEMBERS,
        labour_access::MOVEMENT_HOURS,
        labour_access::POLICE_HOURS,
    ]
    .map(|field| read(&live, field)[&ForeignCounterpart::India]);
    assert!(members > 0 && fielded == members * 2, "{members} {fielded}");
    assert!(police > fielded, "{police} hours of police to {fielded}");
}

/// The counties' people at work and what a person's needed goods cost, as the country's node keeps them.
fn home(live: &MaterialReplaySession<HypergraphStore>) -> (u64, u64) {
    let graph = live.graph_session().graph();
    let countries = graph.nodes(labour_access::COUNTRY);
    let [country] = countries[..] else {
        panic!("one country: {countries:?}");
    };
    let read = |field| whole(graph.node_attribute(country, field).expect("the measure"));
    (
        read(labour_access::AT_WORK),
        read(labour_access::NEEDS_PRICE),
    )
}

/// A table that the rules could not play is refused when the game is captured.
#[test]
fn a_politics_that_cannot_be_played_is_refused() {
    for change in [
        ("recruit_hours = 4", "recruit_hours = 0"),
        ("police_bps = 200", "police_bps = 10001"),
        ("    \"mexico\",\n", "    \"atlantis\",\n"),
        ("    \"mexico\",\n", "    \"india\",\n"),
        (
            "movements_open = [\n",
            "movements_open = [\n    \"china\",\n",
        ),
    ] {
        assert!(capture(change, &ModRules::default()).is_err(), "{change:?}");
    }
}
