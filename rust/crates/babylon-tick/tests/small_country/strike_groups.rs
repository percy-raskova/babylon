//! A rule can read who struck in this close while the national coalition changes.
//! The test rosters record a query only. They grant no solidarity or other effect.
use super::{EARLIER, PLANT};
use crate::organizer_aid_fixture as fixture;
use crate::support::{self as country, Additions, Session};
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_circuit_worlds::{Kind, Place, Workplace};
use babylon_graph::allocator_state::AllocatorState;
use babylon_graph::stable_state::StableGraphState;
use babylon_graph::substrate::GraphSubstrate;
use babylon_tick::material_world::MaterialWorldRegister;
use babylon_tick::strike_reading::StrikeEnd;

const SECOND: Workplace = Workplace {
    place: Place::B,
    kind: Kind::Utility,
};
const COALITION: &str =
    include_str!("../../../../../content/scenarios/national/organization-coalition.bsl");

const FIELDS: &str = "
  (defvocabulary EdgeType (CONTACT))
  (manifest growth
    (ceiling HyperedgeType/STRIKE :ceiling 4 :max-members 3)
    (ceiling HyperedgeType/ROSTER :ceiling 2 :max-members 3)
    (ceiling HyperedgeType/COALITION :ceiling 1 :max-members 3))
  (defenum OrgKind (CIVIL_SOCIETY))
  (deffield organization/kind enum OrgKind)
  (deffield organization/in-agreement int extensive)
  (deffield organization/members int extensive)
  (deffield organization/agreed-for int extensive)";

const PARTNERS: &str = "
  (node ours NodeType/ORGANIZATION
    (organization/kind OrgKind/CIVIL_SOCIETY)
    (organization/members 4) (organization/agreed-for 0))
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
  (edge EdgeType/CONTACT ours neighbors 1)
  (hyperedge witness HyperedgeType/PACT (members committee neighbors))";

const LAPSE: &str = r#"(rule organization/agreements-lapse
  :role mechanic :evidence designed :material-basis "test agreements expire"
  :fuel 64
  (bindings (binding left :field organization/agreed-for))
  (when (>= left 1))
  (effects
    (update-node self organization/agreed-for (sub 1))
    (guard (= left 1)
      (update-node self organization/in-agreement (set 0)))))"#;

fn country(extra_effect: &str) -> Session {
    let rules = format!(
        r#"{LAPSE}
{COALITION}
(rule organization/record-hours
  :role mechanic :evidence derived :material-basis "test query for households withholding two hours"
  :fuel 4096
  (anchor :after ooda)
  (bindings (binding members :field organization/members))
  (when (> members 0))
  (effects
    (for-each (hyperedges HyperedgeType/ROSTER) :as old
      (remove-hyperedge old))
    (for-each (hyperedges HyperedgeType/STRIKE) :as strike
      (guard (= (field-of strike strike/end) StrikeEnd/STANDING)
        (add-hyperedge HyperedgeType/ROSTER roster
          (members-where NodeType/HOUSEHOLD (members-of strike HyperedgeType/STRIKE)
            (= (membership-field-of strike it strike/hours) 2)))))
    {extra_effect}))"#
    );
    super::open(
        Some(EARLIER),
        &[PLANT, SECOND],
        Additions {
            node_types: "ORGANIZATION",
            hyperedge_types: "STRIKE COALITION ROSTER PACT",
            fields: FIELDS,
            elements: PARTNERS,
            rules: &rules,
            ..Additions::default()
        },
    )
}

fn check(session: &Session, end: StrikeEnd, allies: &[&str]) -> Vec<String> {
    let graph = session.graph_session().graph();
    let resolver = session.graph_session().stable_resolver();
    let node = |name: String| {
        resolver
            .node_handle_by_local_name(&name)
            .expect("a named member")
    };
    let mut participants = Vec::new();
    let mut names = Vec::new();
    let walkouts = session
        .graph_session()
        .latest_walkouts()
        .expect("the workplace totals");
    assert_eq!(walkouts.len(), 2);
    assert_eq!(graph.hyperedges("STRIKE").len(), 2);
    for workplace in [PLANT, SECOND] {
        let business = node(country::workplace_name(workplace));
        let walkout = walkouts[&business];
        assert_eq!(walkout.hours, if workplace == PLANT { 6 } else { 2 });
        assert_eq!(walkout.end, end);
        assert_eq!(walkout.turns, if workplace == PLANT { 2 } else { 1 });
        let member = node(country::household_name(workplace.workers()));
        let strike = graph
            .hyperedges("STRIKE")
            .into_iter()
            .find(|tie| {
                graph
                    .members_of(*tie)
                    .expect("a strike")
                    .contains(&business)
            })
            .expect("each workplace has a strike");
        let name = format!("strike-m{}", strike.0);
        assert_eq!(resolver.hyperedge_handle_by_local_name(&name), Ok(strike));
        names.push(name);
        assert_eq!(
            graph.membership_attribute(strike, member, "strike/hours"),
            Ok(2.0)
        );
        if workplace == PLANT {
            let earlier = node(country::household_name(EARLIER.workers()));
            assert_eq!(
                graph.membership_attribute(strike, earlier, "strike/hours"),
                Ok(4.0)
            );
        }
        assert_eq!(
            graph.hyperedge_attribute(strike, "strike/end"),
            Ok(f64::from(end as u8))
        );
        if end == StrikeEnd::Standing {
            participants.push(vec![member]);
        }
    }
    let groups = |kind: &str| {
        let mut sets = graph
            .hyperedges(kind)
            .into_iter()
            .map(|tie| graph.members_of(tie).expect("a roster"))
            .collect::<Vec<_>>();
        sets.sort();
        sets
    };
    participants.sort();
    assert_eq!(groups("ROSTER"), participants);
    let mut coalition = allies
        .iter()
        .map(|name| node((*name).to_owned()))
        .collect::<Vec<_>>();
    coalition.sort_unstable();
    let expected = if allies.is_empty() {
        vec![]
    } else {
        vec![coalition]
    };
    assert_eq!(groups("COALITION"), expected);
    names
}

#[test]
fn live_strike_memberships_and_a_changing_coalition_replay_together() {
    let mut live = country("");
    let mut resumed = country("");
    let candidate = fixture::prepare(&live, None);
    let report = candidate.graph_report();
    let decoded = StableGraphState::decode(report.result_stable_graph().stored_bytes())
        .expect("decode a checkpoint");
    resumed
        .restore_full_checkpoint(
            &decoded,
            report.material_state_rows(),
            report.result_registers().canonical_bytes(),
            MaterialWorldRegister::decode_external(
                live.catalog(),
                candidate.material().register().canonical_bytes().to_vec(),
            )
            .expect("the country decodes"),
        )
        .expect("the checkpoint reopens");
    fixture::commit(&mut live, &mut CollectingSink::default(), candidate);
    let allies = &["ours", "committee", "neighbors"];
    let names = check(&live, StrikeEnd::Standing, allies);
    assert_eq!(check(&resumed, StrikeEnd::Standing, allies), names);
    for partners in [&["ours", "committee"][..], &[]] {
        let next = fixture::prepare(&live, None);
        let replay = fixture::prepare(&resumed, None);
        assert_eq!(next.identity(), replay.identity());
        fixture::commit(&mut live, &mut CollectingSink::default(), next);
        fixture::commit(&mut resumed, &mut CollectingSink::default(), replay);
        assert_eq!(check(&live, StrikeEnd::WentBack, partners), names);
        assert_eq!(check(&resumed, StrikeEnd::WentBack, partners), names);
        assert_eq!(
            live.current_world_hash().expect("live hash"),
            resumed.current_world_hash().expect("replayed hash")
        );
        assert_eq!(
            live.graph_session().graph().allocator_cursors(),
            resumed.graph_session().graph().allocator_cursors()
        );
    }
}

#[test]
fn a_native_replacement_does_not_hide_a_rule_cutting_a_protected_group() {
    // "walkout" sorts before "witness". A missing strike must not mask the later name.
    for (kind, reason) in [
        ("STRIKE", "StrikeOwner"),
        ("PACT", "witness opened with the world"),
    ] {
        let session = country(&format!(
            "(for-each (hyperedges HyperedgeType/{kind}) :as tie (remove-hyperedge tie))"
        ));
        let before = session.current_world_hash().expect("opening hash");
        let cursors = session.graph_session().graph().allocator_cursors();
        let refusal = fixture::try_prepare(&session, None)
            .map(|_| ())
            .expect_err("a protected group cannot be cut");
        assert!(format!("{refusal:?}").contains(reason), "{refusal:?}");
        assert_eq!(session.current_world_hash().expect("opening hash"), before);
        assert_eq!(session.graph_session().graph().allocator_cursors(), cursors);
        assert_eq!(session.completed_tick(), 0);
    }
}
