//! A campaign whose rules make and cut ties is saved, loaded and played on to the same result
//! (ADR501 S7).
//!
//! One campaign plays straight through. Another plays to a period, is written to the bytes a
//! checkpoint keeps, and is loaded from them into a fresh session that knows only the opening. From
//! there both play the same periods. Every hash, event and byte has to agree, at every period a
//! player could have saved in.

use babylon_bsl::canonical_ast;
use babylon_bsl::identity_codec::StableBslValue;
use babylon_bsl::rule_pipeline;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::allocator_state::AllocatorState;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::stable_state::StableGraphState;
use babylon_graph::state_hash::CanonicalState;
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::content_digest::ContentDigest;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_kernel::tick_content_hash::RefDigest;
use babylon_practice_contract::OrderedPracticeActionBatch;
use babylon_tick::h3_runtime::MichiganDynamicHexFoundation;
use babylon_tick::material_state::MaterialState;
use babylon_tick::replay_session::{IdentifiedTickReport, ReplayTickError, ReplayTickSession};

#[allow(
    dead_code,
    reason = "the tick integration reuses only the checked loader"
)]
#[path = "../../babylon-persistence/src/michigan_dynamic_hex_foundation.rs"]
mod michigan_dynamic_hex_foundation;

const PERIODS: i64 = 7;

/// Three groups. Two kitchens stand at the opening, and the names put the later one first, so the
/// order of names and the order of making differ.
const WORLD: &str = r"
(scenario ties/saved
  (defvocabulary NodeType (SOCIAL_CLASS))
  (defvocabulary EdgeType (GRUDGE SOLIDARITY))
  (defvocabulary HyperedgeType (KITCHEN STRIKE))
  (deffield social-class/shape int extensive)
  (deffield social-class/heard coefficient extensive)
  (deffield solidarity/tension intensity intensive)
  (deffield strike/period int extensive)
  (deffield kitchen/share coefficient extensive)
  (deffield kitchen/hours int extensive :member NodeType/SOCIAL_CLASS)
  (ceiling EdgeType/SOLIDARITY :ceiling 2)
  (ceiling HyperedgeType/KITCHEN :ceiling 4 :max-members 3)
  (ceiling HyperedgeType/STRIKE :ceiling 3 :max-members 3)
  (node owner NodeType/SOCIAL_CLASS (social-class/shape 1) (social-class/heard 0.0c))
  (node line NodeType/SOCIAL_CLASS (social-class/shape 2) (social-class/heard 0.0c))
  (node dock NodeType/SOCIAL_CLASS (social-class/shape 3) (social-class/heard 0.0c))
  (edge EdgeType/GRUDGE line dock 0.5c)
  (hyperedge zeta HyperedgeType/KITCHEN
    (members (member NodeType/SOCIAL_CLASS line (kitchen/hours 4))))
  (hyperedge-attr zeta kitchen/share 0.1c)
  (hyperedge alpha HyperedgeType/KITCHEN
    (members (member NodeType/SOCIAL_CLASS line (kitchen/hours 1))
             (member NodeType/SOCIAL_CLASS dock (kitchen/hours 6))))
  (hyperedge-attr alpha kitchen/share 0.2c))
";

/// What each period does:
///
/// 1. Every strike older than two periods ends, and says so first, so an event names a tie that is
///    gone by the end of the period.
/// 2. A new strike starts, over everyone the rule finds and not over a list.
/// 3. In period 2 a third kitchen opens, in period 4 the first one of the opening closes, and in
///    period 5 the grudge ends.
/// 4. A pair stands together in odd periods and not in even ones.
/// 5. One group adds up the kitchens' shares in the order the kitchens stand. Binary fractions
///    don't add up the same in every order, so a changed order shows.
const RULES: &str = r#"
(rule social-class/a-strikes-end
  :role mechanic :evidence derived :material-basis "a made-up tie that ends" :fuel 512
  (bindings (binding shape :field social-class/shape) (binding now :tick))
  (when (= shape 2))
  (effects
    (for-each (hyperedges HyperedgeType/STRIKE) :as old
      (guard (< (+ (field-of old strike/period) 2) now)
        (emit EventType/STRIKE_OVER (strike old) (began (field-of old strike/period)))
        (remove-hyperedge old)))))
(rule social-class/b-a-strike-starts
  :role mechanic :evidence derived :material-basis "a made-up tie that starts" :fuel 512
  (bindings (binding shape :field social-class/shape) (binding now :tick))
  (when (= shape 2))
  (effects
    (add-hyperedge HyperedgeType/STRIKE walkout
      (members-where NodeType/SOCIAL_CLASS (nodes NodeType/SOCIAL_CLASS)
        (> (field-of it social-class/shape) 1))
      (strike/period now))))
(rule social-class/c-a-kitchen-opens
  :role mechanic :evidence derived :material-basis "a made-up kitchen that opens" :fuel 512
  (bindings (binding shape :field social-class/shape) (binding now :tick))
  (when (and (= shape 1) (= now 2)))
  (effects
    (add-hyperedge HyperedgeType/KITCHEN third
      (members (member NodeType/SOCIAL_CLASS self (kitchen/hours 9)))
      (kitchen/share 0.3c))))
(rule social-class/d-a-kitchen-closes
  :role mechanic :evidence derived :material-basis "a made-up kitchen that closes" :fuel 512
  (bindings (binding shape :field social-class/shape) (binding now :tick))
  (when (and (= shape 1) (= now 4)))
  (effects
    (remove-hyperedge
      (select-min (hyperedges HyperedgeType/KITCHEN) (field-of it kitchen/share)))))
(rule social-class/e-a-grudge-ends
  :role mechanic :evidence derived :material-basis "a made-up grudge that ends" :fuel 512
  (bindings (binding shape :field social-class/shape) (binding now :tick))
  (when (and (= shape 2) (= now 5)))
  (effects
    (remove-edge EdgeType/GRUDGE self
      (select-max (nodes NodeType/SOCIAL_CLASS) (field-of it social-class/shape)))))
(rule social-class/f-a-pair-comes-and-goes
  :role mechanic :evidence derived :material-basis "a made-up pair" :fuel 512
  (bindings (binding shape :field social-class/shape) (binding odd :tick-in-cycle 2))
  (when (= shape 1))
  (effects
    (guard (= odd 1)
      (add-edge EdgeType/SOLIDARITY self
        (select-max (nodes NodeType/SOCIAL_CLASS) (field-of it social-class/shape))
        :strength 0.25c (solidarity/tension 0.5i)))
    (for-each (neighbors self EdgeType/SOLIDARITY :out NodeType/SOCIAL_CLASS)
      (remove-edge EdgeType/SOLIDARITY self it))))
(rule social-class/g-the-shares-add-up
  :role mechanic :evidence derived :material-basis "a made-up sum in the order the ties stand"
  :fuel 512
  (bindings (binding shape :field social-class/shape))
  (when (= shape 1))
  (effects
    (update-node self social-class/heard
      (set (fold sum (hyperedges HyperedgeType/KITCHEN) (field-of it kitchen/share))))))
"#;

type Session = ReplayTickSession<HypergraphStore>;

fn foundation() -> &'static MichiganDynamicHexFoundation {
    michigan_dynamic_hex_foundation::michigan_dynamic_hex_foundation()
        .expect("the governed foundation must decode once")
}

fn campaign() -> ReplaySessionId {
    ReplaySessionId::try_from("adr501/ties-saved").expect("the fixture value fits")
}

fn open(world: &str, rules: &str) -> Result<Session, ReplayTickError> {
    let forms = rule_pipeline::split_content(rules)
        .expect("the authored content splits into its sections")
        .1
        .into_iter()
        .map(|rule| rule.form)
        .collect::<Vec<_>>();
    let content = ContentDigest {
        defines_hash: [0x2d; 32],
        rules_hash: canonical_ast::rules_hash_of(&forms).expect("the rules have a canonical hash"),
    };
    Session::new(
        world,
        None,
        rules,
        HypergraphStore::new(),
        campaign(),
        ReplaySeed::new(37),
        content,
        RefDigest::from_bytes(foundation().reference_bundle_digest()),
        MaterialState::try_new(foundation()).expect("the authored fixture is sound"),
    )
}

fn opened() -> Session {
    open(WORLD, RULES).expect("the campaign opens")
}

fn play(session: &mut Session) -> IdentifiedTickReport {
    let period = u64::try_from(session.completed_tick() + 1).expect("a period is positive");
    let actions = OrderedPracticeActionBatch::empty(campaign(), period).expect("an empty batch");
    session
        .advance(&mut CollectingSink::default(), &actions)
        .expect("the period plays")
}

/// Write `report` as a checkpoint keeps it and load it into a session that knows the opening alone.
fn saved_and_loaded(period: i64, report: &IdentifiedTickReport) -> Session {
    let graph = StableGraphState::decode(report.result_stable_graph().canonical_bytes())
        .expect("the stored graph decodes");
    let mut loaded = opened();
    loaded
        .restore_full_checkpoint(
            period,
            &graph,
            report.material_state_rows(),
            report.result_registers().canonical_bytes(),
        )
        .expect("the checkpoint loads");
    loaded
}

/// All that a period leaves, down to the numbers the ties are held under.
fn assert_same(left: &Session, right: &Session, saved_at: i64) {
    let hash = |session: &Session| session.graph().state_hash().expect("a sound graph hashes");
    assert_eq!(hash(left), hash(right), "saved in period {saved_at}");
    assert_eq!(
        left.graph().allocator_cursors(),
        right.graph().allocator_cursors()
    );
    assert_eq!(left.stable_resolver(), right.stable_resolver());
}

#[test]
fn a_campaign_saved_in_any_period_plays_on_to_the_same_result() {
    let mut straight = opened();
    let mut reports = Vec::new();
    let mut graphs = vec![straight.stable_graph_state().expect("the opening encodes")];
    for _ in 0..PERIODS {
        reports.push(play(&mut straight));
        graphs.push(straight.stable_graph_state().expect("the graph encodes"));
    }
    for (saved_at, report) in (1..).zip(&reports) {
        let mut loaded = saved_and_loaded(saved_at, report);
        for expected in reports
            .iter()
            .skip(usize::try_from(saved_at).expect("a small count"))
        {
            let actual = play(&mut loaded);
            let period = loaded.completed_tick();
            assert_eq!(
                actual.tick_content_hash(),
                expected.tick_content_hash(),
                "saved in period {saved_at}, played to {period}"
            );
            assert_eq!(actual.report().world_after, expected.report().world_after);
            assert_eq!(
                actual.successful_event_batch(),
                expected.successful_event_batch()
            );
            let graph = loaded.stable_graph_state().expect("the graph encodes");
            let index = usize::try_from(period).expect("a small count");
            assert_eq!(graph.canonical_bytes(), graphs[index].canonical_bytes());
        }
        assert_same(&loaded, &straight, saved_at);
    }
}

/// The periods do what the world above says they do, or the test before this proves little.
#[test]
fn the_periods_make_and_cut_ties_of_both_kinds() {
    let mut session = opened();
    let names = |session: &Session, kind: &str| -> Vec<String> {
        session
            .graph()
            .hyperedges(kind)
            .into_iter()
            .map(|id| match session.stable_resolver().hyperedge_key(id) {
                Ok(StableElementKey::Hyperedge { local_name, .. }) => local_name.clone(),
                other => panic!("a tie without a name: {other:?}"),
            })
            .collect()
    };
    let mut pairs = Vec::new();
    let mut ended = Vec::new();
    for period in 1..=PERIODS {
        let report = play(&mut session);
        pairs.push(session.graph().edges("SOLIDARITY").len());
        for event in report.successful_event_batch().events() {
            let strike = event.fields().iter().find(|(name, _)| name == "strike");
            let Some((
                _,
                StableBslValue::Hyperedge(StableElementKey::Hyperedge { local_name, .. }),
            )) = strike
            else {
                panic!("the event names the strike: {event:?}");
            };
            ended.push(local_name.clone());
        }
        if period == 2 {
            assert_eq!(
                names(&session, "KITCHEN"),
                ["zeta", "alpha", "made-0000000002-000001"]
            );
        }
    }
    assert_eq!(pairs, [1, 0, 1, 0, 1, 0, 1]);
    assert_eq!(
        names(&session, "KITCHEN"),
        ["alpha", "made-0000000002-000001"]
    );
    assert_eq!(session.graph().edges("GRUDGE"), []);
    assert_eq!(
        names(&session, "STRIKE"),
        [
            "made-0000000005-000000",
            "made-0000000006-000000",
            "made-0000000007-000000"
        ]
    );
    assert_eq!(
        ended,
        [
            "made-0000000001-000000",
            "made-0000000002-000000",
            "made-0000000003-000000",
            "made-0000000004-000000"
        ],
        "a strike that ended is still named in the news of the period that ended it"
    );
}

/// Content whose rules make no tie still refuses a graph with other ties than its own.
#[test]
fn a_campaign_whose_rules_change_no_tie_refuses_a_graph_with_other_ties() {
    let mut straight = opened();
    let report = play(&mut straight);
    let still = RULES
        .split("(rule ")
        .find(|rule| rule.starts_with("social-class/g-"))
        .map(|rule| format!("(rule {rule}"))
        .expect("the rule that only adds up");
    let mut other = open(WORLD, &still).expect("the campaign opens");
    let refusal = other
        .restore_full_checkpoint(
            1,
            report.result_stable_graph(),
            report.material_state_rows(),
            report.result_registers().canonical_bytes(),
        )
        .expect_err("the ties are not the opening's, and nothing here could have changed them");
    assert!(matches!(refusal, ReplayTickError::Stable(_)), "{refusal:?}");
}

#[test]
fn a_scenario_may_not_name_a_tie_as_rules_do() {
    let world = WORLD.replace("zeta", "made-0000000001-000000");
    let refusal = open(&world, RULES)
        .err()
        .expect("the name could come back on another tie")
        .to_string();
    assert!(refusal.contains("made-0000000001-000000"), "{refusal}");
}
