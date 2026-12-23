//! The labour of the regions abroad (ADR392): the game measures what each region sends the country, and the
//! rule `imperial-rent/labour-access` cuts a region off in the period the scenario names.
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

/// The game's own defines with the rows of `[[abroad.labour_loss]]` after them.
fn capture(losses: &str, mods: &ModRules) -> Result<CapturedEconomicCatalog, EconomicCatalogError> {
    let game = economic_catalog::national_game_catalog_input();
    let mut defines = game
        .sources
        .iter()
        .find(|source| source.kind() == SourceArtifactKind::NationalGamePolicy)
        .expect("the game's defines")
        .bytes()
        .to_vec();
    defines.push(b'\n');
    defines.extend_from_slice(losses.as_bytes());
    CapturedEconomicCatalog::capture_national_campaign_with_mods(
        economic_catalog::national_catalog_input_for(&defines)?,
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

/// A mod that shuts Mexico out in period 2 through the same two fields.
const MOD: &str = r#"(rule mod-test/shut-mexico-out
  :role mechanic
  :evidence designed
  :material-basis "A test mod: from period 2 Mexico sends the country nothing."
  :fuel 64
  (anchor :after imperial-rent)
  (bindings
    (binding period :tick)
    (binding code :field region/code))
  (when (and (= period 2) (= code 2)))
  (effects
    (update-node self region/limited (set 1))
    (update-node self region/limit-grams (set 0))))
"#;

/// China's labour is lost in period 2 but for a quarter: it sends at most a quarter of what it sent in period 1.
/// A mod shuts Mexico out in the same period, and no other region is limited.
#[test]
fn a_region_sends_only_what_a_rule_leaves_from_the_period_it_acts() {
    let mods = ModRules::from_files(vec![("shut-mexico-out.bsl".into(), MOD.into())])
        .expect("the mod file reads as rules");
    let loss = "[[abroad.labour_loss]]\nregion = \"china\"\nperiod = 2\nkept_bps = 2500\n";
    let mut live = capture(loss, &mods)
        .expect("the game with a loss and a mod captures")
        .create_foundation(
            ReplaySessionId::try_from("labour/access").expect("a stable name"),
            ReplaySeed::new(319),
        )
        .expect("the foundation")
        .into_session()
        .expect("a typed session");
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

/// A row that the rule could not play is refused when the game is captured.
#[test]
fn a_loss_that_cannot_be_played_is_refused() {
    for (region, period, kept) in [
        ("atlantis", 2, 0),
        ("china", 1, 0),
        ("china", 0, 0),
        ("china", 2, 10_000),
    ] {
        let row = format!(
            "[[abroad.labour_loss]]\nregion = \"{region}\"\nperiod = {period}\nkept_bps = {kept}\n"
        );
        assert!(capture(&row, &ModRules::default()).is_err(), "{row}");
    }
    let row = "[[abroad.labour_loss]]\nregion = \"china\"\nperiod = 2\nkept_bps = 0\n";
    assert!(
        capture(&row.repeat(2), &ModRules::default()).is_err(),
        "one row a region"
    );
}
