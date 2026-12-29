//! A modder's rule joins the captured national rule pack, runs in the live tick, and replays from
//! the captured bytes; a rule the checker or the governance tables refuse never captures. A modder's figures join
//! the captured defines the same way (ADR460).
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_persistence::economic_catalog::{
    self, CapturedEconomicCatalog, EconomicCatalogError, EconomicOpening, ModRules, RulePackReason,
    SourceArtifactKind as Kind,
};
use babylon_persistence::identity::CampaignId;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::collections::BTreeMap;
use uuid::Uuid;
#[path = "fixtures/national_capture.rs"]
mod national_capture;

/// A mechanic a modder adds: each organization records the last period it saw.
const MOD_RULE: &str = r#"(rule mod-test/organization-period
  :role mechanic
  :evidence designed
  :material-basis "A test mod: each organization records the last period it saw."
  :fuel 512
  (anchor :after ooda)
  (bindings
    (binding current-period :tick)
    (binding county :field organization/county-fips))
  (effects
    (update-node self organization/county-fips (set current-period))))
"#;
const FIELD: &str = "organization/county-fips";

fn campaign() -> CampaignId {
    CampaignId::from_uuid(Uuid::from_u128(0x0b51_0001))
}

fn mods(text: &str) -> ModRules {
    ModRules::from_files(vec![(
        "organization-period.bsl".into(),
        text.as_bytes().to_vec(),
    )])
    .expect("the mod file reads as rules")
}

/// Reopen only from the captured bytes: no mods folder takes part.
fn session(bytes: &[u8], digest: [u8; 32]) -> MaterialReplaySession<HypergraphStore> {
    CapturedEconomicCatalog::decode(bytes, digest)
        .expect("the captured catalog reopens")
        .create_foundation(
            ReplaySessionId::try_from("mods/national-rule-pack").expect("stable session"),
            ReplaySeed::new(41),
        )
        .expect("the national foundation")
        .into_session()
        .expect("a typed replay session")
}

/// Close and publish one period; the world hash it publishes.
fn advance(live: &mut MaterialReplaySession<HypergraphStore>) -> [u8; 32] {
    let config = live
        .material()
        .organizer_config()
        .expect("a playable campaign");
    let actions = babylon_practice_contract::organizer_action_batch(
        config,
        live.material()
            .organizer_state()
            .expect("current organizer"),
        None,
        live.graph_session().session_identity().clone(),
    )
    .expect("an ordinary organizer period");
    let tick = live.prepare_advance(&actions).expect("a closed period");
    let hash = tick.identity().result_world_hash();
    live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
        Ok::<_, &str>(ReplayCommitDisposition::Committed)
    })
    .expect("the period publishes");
    hash
}

fn organization_periods(live: &MaterialReplaySession<HypergraphStore>) -> Vec<f64> {
    let graph = live.graph_session().graph();
    graph
        .nodes("ORGANIZATION")
        .into_iter()
        .map(|node| {
            graph
                .node_attribute(node, FIELD)
                .expect("the declared field")
        })
        .collect()
}

#[test]
fn a_mod_rule_is_captured_runs_in_the_live_tick_and_replays_from_the_captured_bytes() {
    let shipped =
        CapturedEconomicCatalog::capture_national_campaign(national_capture::input(), campaign())
            .expect("the shipped campaign captures");
    let modded = CapturedEconomicCatalog::capture_national_campaign_with_mods(
        national_capture::input(),
        campaign(),
        &mods(MOD_RULE),
    )
    .expect("a governed mod captures");

    let shipped_rules = shipped.source(Kind::Rules).expect("shipped rules");
    let mut expected = shipped_rules.to_vec();
    expected.extend_from_slice(b"\n; mod organization-period.bsl\n");
    expected.extend_from_slice(MOD_RULE.as_bytes());
    assert_eq!(
        modded.source(Kind::Rules),
        Some(expected.as_slice()),
        "the captured pack is the shipped rules, then the mod file"
    );
    assert_ne!(
        modded.digest(),
        shipped.digest(),
        "the catalog records the mod"
    );

    let bytes = modded.canonical_bytes().to_vec();
    let mut live = session(&bytes, modded.digest());
    assert!(
        organization_periods(&live)
            .iter()
            .all(|period| period.total_cmp(&1.0).is_ne()),
        "before the first period no organization holds it"
    );
    let first = advance(&mut live);
    let periods = organization_periods(&live);
    assert!(!periods.is_empty(), "the campaign has organizations");
    assert!(
        periods.iter().all(|period| period.total_cmp(&1.0).is_eq()),
        "the mod rule ran in the period and wrote every organization: {periods:?}"
    );

    let mut replay = session(&bytes, modded.digest());
    assert_eq!(
        advance(&mut replay),
        first,
        "replay from the captured bytes closes the same world"
    );
    assert_eq!(organization_periods(&replay), periods);

    let mut unmodded = session(shipped.canonical_bytes(), shipped.digest());
    assert_ne!(
        advance(&mut unmodded),
        first,
        "the mod changes the world it runs in"
    );
}

#[test]
fn a_mod_rule_with_an_ungoverned_effect_is_refused_with_its_file() {
    let intent = MOD_RULE.replacen(":role mechanic", ":role intent", 1);
    let refused = CapturedEconomicCatalog::capture_national_campaign_with_mods(
        national_capture::input(),
        campaign(),
        &mods(&intent),
    )
    .expect_err("an intent with no allowance row");
    let EconomicCatalogError::RulePack(refusal) = &refused else {
        panic!("a rule pack refusal, found {refused:?}");
    };
    assert_eq!(refusal.reason, RulePackReason::Checker);
    assert_eq!(refusal.code, Some("E-LOAD-060"));
    assert_eq!(refusal.mod_file.as_deref(), Some("organization-period.bsl"));
    let message = refused.to_string();
    assert!(
        message.contains("mod-test/organization-period")
            && message.contains("organization-period.bsl"),
        "the message names the rule and its file: {message}"
    );
}

/// What the workplaces of each trade hold as the country opens, in the goods' own units together.
fn opening_shelves(opening: &EconomicOpening) -> BTreeMap<EconomicFunction, u128> {
    let mut shelves = BTreeMap::new();
    for site in &opening.sites {
        let held = shelves.entry(site.function).or_default();
        for stock in &site.opening_stock {
            *held += u128::from(stock.amount.quantity);
        }
    }
    shelves
}

#[test]
fn a_mods_figures_open_the_game_and_reopen_from_the_captured_bytes() {
    let capture = |mods: &ModRules| {
        CapturedEconomicCatalog::capture_national_campaign_with_mods(
            economic_catalog::national_game_catalog_input(),
            campaign(),
            mods,
        )
        .expect("the game captures")
    };
    let text = "[stocks_by_trade]\n\
                supplies_bps = { food = 30000 }\n\
                finished_bps = { food = 9000 }\n";
    let file = ("full-larders.toml".to_owned(), text.as_bytes().to_vec());
    let mods = ModRules::from_files(vec![file]).expect("the figures read");
    let shipped = capture(&ModRules::none());
    let modded = capture(&mods);

    let defines = |catalog: &CapturedEconomicCatalog| {
        catalog
            .source(Kind::NationalGamePolicy)
            .expect("the captured defines")
            .to_vec()
    };
    assert!(
        defines(&modded).starts_with(&defines(&shipped)),
        "the game's own defines stand, and the mod's figures follow them"
    );
    let before = opening_shelves(shipped.opening());
    let after = opening_shelves(modded.opening());
    for (trade, held) in &before {
        let modded = after[trade];
        if *trade == EconomicFunction::Food {
            assert!(modded > *held, "food keeps more: {modded} against {held}");
        } else {
            assert_eq!(modded, *held, "{trade:?} keeps what it kept");
        }
    }

    // Each of the two figures fills the shelves by itself, and both together fill them furthest.
    let food = |shelves: &BTreeMap<EconomicFunction, u128>| shelves[&EconomicFunction::Food];
    for row in [
        "supplies_bps = { food = 30000 }",
        "finished_bps = { food = 9000 }",
    ] {
        let text = format!("[stocks_by_trade]\n{row}\n");
        let file = ("one-figure.toml".to_owned(), text.into_bytes());
        let one = ModRules::from_files(vec![file]).expect("the figure reads");
        let alone = food(&opening_shelves(capture(&one).opening()));
        assert!(
            food(&before) < alone && alone < food(&after),
            "{row}: {alone} against {} and {}",
            food(&before),
            food(&after)
        );
    }

    // No mods folder takes part in the reopening.
    let reopened = CapturedEconomicCatalog::decode(modded.canonical_bytes(), modded.digest())
        .expect("the captured catalog reopens");
    assert_eq!(opening_shelves(reopened.opening()), after);
}
