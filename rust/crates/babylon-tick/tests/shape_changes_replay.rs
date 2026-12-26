//! Rules that change who and what is in the graph, played over periods and reopened.
//!
//! The world is a small one made for this test: an organization founds a local at each workplace where it has
//! enough members, holds it, and dissolves a local whose workplace has emptied.

#[allow(
    dead_code,
    reason = "the tick integration reuses only the checked loader"
)]
#[path = "../../babylon-persistence/src/michigan_dynamic_hex_foundation.rs"]
mod michigan_dynamic_hex_foundation;

use babylon_bsl::canonical_ast;
use babylon_bsl::rule_pipeline;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::allocator_state::AllocatorState;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_state::StableGraphState;
use babylon_graph::state_hash::CanonicalState;
use babylon_kernel::content_digest::ContentDigest;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_kernel::tick_content_hash::RefDigest;
use babylon_practice_contract::OrderedPracticeActionBatch;
use babylon_tick::material_state::MaterialState;
use babylon_tick::replay_session::{IdentifiedTickReport, ReplayTickSession};

const SCENARIO: &str = r"
(scenario organization/shape-changes
  (defvocabulary NodeType (ORGANIZATION TERRITORY))
  (defvocabulary EdgeType (HOLDS ORGANIZES))
  (manifest growth
    (ceiling NodeType/ORGANIZATION :ceiling 4)
    (ceiling EdgeType/HOLDS :ceiling 3)
    (ceiling EdgeType/ORGANIZES :ceiling 3))
  (defenum OrgKind (CIVIL_SOCIETY))
  (deffield organization/kind enum OrgKind)
  (deffield organization/members int extensive)
  (deffield organization/depth int extensive)
  (deffield territory/members int extensive)
  (deffield territory/local int extensive)
  (node movement NodeType/ORGANIZATION
    (organization/kind OrgKind/CIVIL_SOCIETY)
    (organization/members 30)
    (organization/depth 0))
  (node plant NodeType/TERRITORY
    (territory/members 12)
    (territory/local 0))
  (node dock NodeType/TERRITORY
    (territory/members 3)
    (territory/local 0))
  (node mill NodeType/TERRITORY
    (territory/members 13)
    (territory/local 0)))
";

/// Every workplace with ten members or more and no local gets one, held by the movement.
const FOUND: &str = r#"(rule organization/found-locals
  :role mechanic :evidence designed :material-basis "a test world: a local stands where the members are"
  :fuel 256
  (bindings (binding depth :field organization/depth))
  (when (= depth 0))
  (effects
    (for-each (nodes NodeType/TERRITORY) :as shop
      (guard (and (>= (field-of shop territory/members) 10) (= (field-of shop territory/local) 0))
        (add-node NodeType/ORGANIZATION local
          (organization/kind OrgKind/CIVIL_SOCIETY)
          (organization/members (field-of shop territory/members))
          (organization/depth 1))
        (add-edge EdgeType/HOLDS self local :strength 1.0c)
        (add-edge EdgeType/ORGANIZES local shop :strength 1.0c)
        (update-node shop territory/local (set 1))
        (emit EventType/LOCAL_FOUNDED (at shop))))))"#;

/// A workplace loses two members a period.
const LOSE: &str = r#"(rule territory/members-leave
  :role mechanic :evidence designed :material-basis "a test world: members leave a workplace"
  :fuel 64
  (bindings (binding members :field territory/members))
  (when (>= members 2))
  (effects (update-node self territory/members (sub 2))))"#;

/// A local whose workplace has under eight members dissolves, and its ties go with it.
const DISSOLVE: &str = r#"(rule organization/dissolve-locals
  :role mechanic :evidence designed :material-basis "a test world: a local ends when its members have gone"
  :fuel 256
  (bindings
    (binding depth :field organization/depth)
    (binding left :expr
      (fold sum (neighbors self EdgeType/ORGANIZES :out NodeType/TERRITORY)
        (field-of it territory/members))))
  (when (and (= depth 1) (< left 8)))
  (effects
    (emit EventType/LOCAL_DISSOLVED (who self))
    (remove-node self)))"#;

/// The game's own rule for the coalition, on an organization in touch with two others that both agree with it.
const COALITION_SCENARIO: &str = r"
(scenario organization/coalition
  (defvocabulary NodeType (ORGANIZATION))
  (defvocabulary HyperedgeType (COALITION))
  (defvocabulary EdgeType (CONTACT))
  (manifest growth
    (ceiling HyperedgeType/COALITION :ceiling 1 :max-members 3))
  (defenum OrgKind (CIVIL_SOCIETY))
  (deffield organization/kind enum OrgKind)
  (deffield organization/in-agreement int extensive)
  (deffield organization/members int extensive)
  (deffield organization/agreed-for int extensive)
  (node ours NodeType/ORGANIZATION
    (organization/kind OrgKind/CIVIL_SOCIETY)
    (organization/members 4)
    (organization/agreed-for 0))
  (node committee NodeType/ORGANIZATION
    (organization/kind OrgKind/CIVIL_SOCIETY)
    (organization/members 0)
    (organization/in-agreement 1)
    (organization/agreed-for 3))
  (node neighbors NodeType/ORGANIZATION
    (organization/kind OrgKind/CIVIL_SOCIETY)
    (organization/members 0)
    (organization/in-agreement 1)
    (organization/agreed-for 2))
  (edge EdgeType/CONTACT ours committee 1)
  (edge EdgeType/CONTACT ours neighbors 1))
";

/// An agreement holds for so many periods, then lapses.
const LAPSE: &str = r#"(rule organization/agreements-lapse
  :role mechanic :evidence designed :material-basis "a test world: agreements lapse"
  :fuel 64
  (bindings
    (binding left :field organization/agreed-for))
  (when (>= left 1))
  (effects
    (update-node self organization/agreed-for (sub 1))
    (guard (= left 1)
      (update-node self organization/in-agreement (set 0)))))"#;

fn session(name: &str) -> ReplayTickSession<HypergraphStore> {
    session_of(name, SCENARIO, &format!("{FOUND}\n{LOSE}\n{DISSOLVE}"))
}

fn session_of(name: &str, scenario: &str, rules: &str) -> ReplayTickSession<HypergraphStore> {
    let foundation = michigan_dynamic_hex_foundation::michigan_dynamic_hex_foundation()
        .expect("the checked foundation loads");
    let forms = rule_pipeline::split_content(rules)
        .expect("the rules split")
        .1
        .into_iter()
        .map(|rule| rule.form)
        .collect::<Vec<_>>();
    let content = ContentDigest {
        defines_hash: [0x2d; 32],
        rules_hash: canonical_ast::rules_hash_of(&forms).expect("the rules hash"),
    };
    ReplayTickSession::new(
        scenario,
        None,
        rules,
        HypergraphStore::new(),
        ReplaySessionId::try_from(name).expect("a session name"),
        ReplaySeed::new(11),
        content,
        RefDigest::from_bytes(foundation.reference_bundle_digest()),
        MaterialState::try_new(foundation).expect("the foundation is whole"),
    )
    .expect("the world loads")
}

fn play(session: &mut ReplayTickSession<HypergraphStore>) -> IdentifiedTickReport {
    let period = u64::try_from(session.completed_tick() + 1).expect("a small period");
    let actions = OrderedPracticeActionBatch::empty(session.session_identity().clone(), period)
        .expect("an empty batch");
    session
        .advance(&mut CollectingSink::default(), &actions)
        .expect("the period plays")
}

fn organizations(session: &ReplayTickSession<HypergraphStore>) -> Vec<String> {
    let state = session.stable_graph_state().expect("the graph encodes");
    state
        .rows()
        .nodes()
        .iter()
        .filter(|(_, node_type)| node_type == "ORGANIZATION")
        .map(|(name, _)| name.clone())
        .collect()
}

/// The holds and the workplaces organized, as (type, from, to).
fn ties(session: &ReplayTickSession<HypergraphStore>) -> Vec<(String, String, String)> {
    let state = session.stable_graph_state().expect("the graph encodes");
    state
        .rows()
        .edges()
        .iter()
        .map(|(edge_type, from, to, _)| (edge_type.clone(), from.clone(), to.clone()))
        .collect()
}

fn tie(edge_type: &str, from: &str, to: &str) -> (String, String, String) {
    (edge_type.to_owned(), from.to_owned(), to.to_owned())
}

#[test]
fn an_organization_founds_locals_and_a_local_ends_when_its_members_have_gone() {
    let mut session = session("shape/founded");
    play(&mut session);
    assert_eq!(
        organizations(&session),
        ["local-m4", "local-m5", "movement"],
        "the plant and the mill have ten members or more, the dock has not"
    );
    assert_eq!(
        ties(&session),
        [
            tie("HOLDS", "movement", "local-m4"),
            tie("HOLDS", "movement", "local-m5"),
            tie("ORGANIZES", "local-m4", "plant"),
            tie("ORGANIZES", "local-m5", "mill"),
        ]
    );
    // The plant opens at 12 and the mill at 13; each loses two a period, before the founding rule reads it.
    for _ in 2..=3 {
        play(&mut session);
    }
    assert_eq!(organizations(&session), ["movement"]);
    assert_eq!(ties(&session), []);
    assert_eq!(
        session.graph().allocator_cursors().next_node,
        6,
        "the names of the two locals are spent"
    );
}

#[test]
fn the_dissolved_local_is_named_in_its_own_periods_record() {
    let mut session = session("shape/named");
    let founded = play(&mut session);
    assert_eq!(founded.report().committed_events.len(), 2);
    let mut dissolved = Vec::new();
    for _ in 2..=3 {
        dissolved.extend(play(&mut session).report().committed_events.clone());
    }
    assert_eq!(dissolved.len(), 2, "one record for each local that ended");
}

#[test]
fn a_campaign_reopened_at_any_period_plays_on_as_the_one_that_never_closed() {
    let mut played = session("shape/reopened");
    let mut saves = Vec::new();
    let mut hashes = Vec::new();
    for _ in 0..4 {
        let report = play(&mut played);
        hashes.push(*report.tick_content_hash().as_bytes());
        saves.push((
            played.completed_tick(),
            played.stable_graph_state().expect("the graph encodes"),
            played
                .current_material_state_rows()
                .expect("the material rows"),
            played.world_registers().expect("the registers"),
        ));
    }
    for (tick, graph, material, registers) in &saves {
        let decoded = StableGraphState::decode(graph.stored_bytes()).expect("the save decodes");
        let mut reopened = session("shape/reopened");
        reopened
            .restore_full_checkpoint(*tick, &decoded, material, registers.canonical_bytes())
            .expect("the save reopens");
        assert_eq!(reopened.stable_graph_state().as_ref(), Ok(graph));
        let done = usize::try_from(*tick).expect("a small period");
        for hash in &hashes[done..] {
            assert_eq!(play(&mut reopened).tick_content_hash().as_bytes(), hash);
        }
        assert_eq!(reopened.graph().state_hash(), played.graph().state_hash());
        assert_eq!(
            reopened.graph().allocator_cursors(),
            played.graph().allocator_cursors()
        );
    }
}

fn coalition(session: &ReplayTickSession<HypergraphStore>) -> Vec<Vec<String>> {
    let state = session.stable_graph_state().expect("the graph encodes");
    state
        .rows()
        .hyperedges()
        .iter()
        .map(|(_, _, members)| members.clone())
        .collect()
}

#[test]
fn a_coalition_is_the_partners_whose_agreements_hold_and_ends_with_the_last_of_them() {
    let rules = format!(
        "{LAPSE}\n{}",
        include_str!("../../../../content/scenarios/national/organization-coalition.bsl"),
    );
    let mut session = session_of("shape/coalition", COALITION_SCENARIO, &rules);
    play(&mut session);
    assert_eq!(coalition(&session), [["committee", "neighbors", "ours"]]);
    play(&mut session);
    assert_eq!(coalition(&session), [["committee", "ours"]]);
    play(&mut session);
    assert_eq!(coalition(&session), [[""; 0]; 0]);
}

#[test]
fn a_query_roster_reopens_and_follows_the_agreements_that_remain() {
    // Rebuild the group from the current agreements each period. Include the organizer
    // in a live coalition and stop creating ties once the last agreement lapses.
    let rules = format!(
        r#"{LAPSE}
(rule organization/roster
  :role mechanic :evidence designed :material-basis "a test world: only current agreements count"
  :fuel 1000
  (anchor :after ooda)
  (bindings (binding members :field organization/members))
  (when (> members 0))
  (effects
    (for-each (hyperedges-of self HyperedgeType/COALITION) :as old
      (remove-hyperedge old))
    (guard (exists (neighbors self EdgeType/CONTACT :out NodeType/ORGANIZATION)
             (= (field-of it organization/in-agreement) 1))
      (add-hyperedge HyperedgeType/COALITION coalition
        (members-where NodeType/ORGANIZATION (nodes NodeType/ORGANIZATION) :as partner
          (or (= partner self) (= (field-of partner organization/in-agreement) 1)))))))"#
    );
    let open = || session_of("shape/queried", COALITION_SCENARIO, &rules);
    let mut original = open();
    play(&mut original);
    assert_eq!(coalition(&original), [["committee", "neighbors", "ours"]]);

    let saved = original.stable_graph_state().expect("the graph encodes");
    let decoded = StableGraphState::decode(saved.stored_bytes()).expect("the graph decodes");
    let mut resumed = open();
    resumed
        .restore_full_checkpoint(
            original.completed_tick(),
            &decoded,
            &original
                .current_material_state_rows()
                .expect("material rows"),
            original
                .world_registers()
                .expect("registers")
                .canonical_bytes(),
        )
        .expect("the query roster reopens");
    assert_eq!(resumed.stable_graph_state().as_ref(), Ok(&saved));
    for expected in [vec![vec!["committee", "ours"]], vec![]] {
        let next = play(&mut original);
        let replay = play(&mut resumed);
        assert_eq!(coalition(&resumed), expected);
        assert_eq!(replay.tick_content_hash(), next.tick_content_hash());
        assert_eq!(resumed.graph().state_hash(), original.graph().state_hash());
        assert_eq!(
            resumed.graph().allocator_cursors(),
            original.graph().allocator_cursors()
        );
    }
}
