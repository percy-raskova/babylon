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

const LOCALS: &str =
    include_str!("../../../../../content/scenarios/national/organization-locals.bsl");

const FIELDS: &str = "
  (defvocabulary EdgeType (CONTACT HOLDS ORGANIZES))
  (manifest growth
    (ceiling NodeType/ORGANIZATION :ceiling 5)
    (ceiling EdgeType/HOLDS :ceiling 2)
    (ceiling EdgeType/ORGANIZES :ceiling 2)
    (ceiling HyperedgeType/STRIKE :ceiling 4 :max-members 3)
    (ceiling HyperedgeType/ROSTER :ceiling 2 :max-members 3)
    (ceiling HyperedgeType/COALITION :ceiling 1 :max-members 3))
  (defenum OrgKind (CIVIL_SOCIETY))
  (deffield organization/kind enum OrgKind)
  (deffield organization/in-agreement int extensive)
  (deffield organization/members int extensive)
  (deffield organization/agreed-for int extensive)
  (deffield organization/county-fips int extensive)
  (deffield business/crew int extensive)";

const PARTNERS: &str = "
  (node ours NodeType/ORGANIZATION
    (organization/kind OrgKind/CIVIL_SOCIETY)
    (organization/county-fips 26163)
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
  (bindings (binding left :field organization/agreed-for :optional :default 0))
  (when (>= left 1))
  (effects
    (update-node self organization/agreed-for (sub 1))
    (guard (= left 1)
      (update-node self organization/in-agreement (set 0)))))"#;

fn country(extra_effect: &str) -> Session {
    country_with(extra_effect, "")
}

fn country_with(extra_effect: &str, more_rules: &str) -> Session {
    let rules = format!(
        r#"{LAPSE}
{COALITION}
{more_rules}
(rule organization/record-hours
  :role mechanic :evidence derived :material-basis "test query for households withholding two hours"
  :fuel 4096
  (anchor :after ooda)
  (bindings
    (binding members :field organization/members)
    (binding holders :expr
      (fold count (neighbors self EdgeType/HOLDS :in NodeType/ORGANIZATION) it)))
  (when (and (> members 0) (= holders 0)))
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

/// Three members work where a strike stands, and one is left when it is over, so the game's own rules found a local
/// at each struck workplace and end it.
const COMING_AND_GOING: &str = r#"(rule business/members-come-and-go
  :role mechanic :evidence designed :material-basis "a test country: a strike brings members and its end loses them"
  :fuel 256
  (anchor :after ooda)
  (bindings
    (binding crew :field business/crew :optional :default 0)
    (binding strikes :expr (fold count (hyperedges-of self HyperedgeType/STRIKE) it)))
  (when (> strikes 0))
  (effects
    (for-each (hyperedges-of self HyperedgeType/STRIKE) :as strike
      (guard (= (field-of strike strike/end) StrikeEnd/STANDING)
        (update-node self business/crew (set 3)))
      (guard (!= (field-of strike strike/end) StrikeEnd/STANDING)
        (update-node self business/crew (set 1))))))"#;

/// How many strikes, coalitions, rosters, locals held and workplaces organized the graph has.
fn shape(session: &Session) -> [usize; 5] {
    let graph = session.graph_session().graph();
    [
        graph.hyperedges("STRIKE").len(),
        graph.hyperedges("COALITION").len(),
        graph.hyperedges("ROSTER").len(),
        graph.edges("HOLDS").len(),
        graph.edges("ORGANIZES").len(),
    ]
}

/// A campaign closed and opened again after every turn has the same people, coalition, strikes, locals and ties as one
/// that was never closed: the same bytes, under the same names, with the same next number to give.
#[test]
fn everything_people_make_together_is_the_same_after_a_reopening_in_every_turn() {
    // The engine owns the count of an organization's own crews. These crews are the test's.
    let locals = LOCALS.replace("business/organized-members", "business/crew");
    let open = || country_with("", &format!("{locals}\n{COMING_AND_GOING}"));
    let mut live = open();
    let mut saved = open();
    let mut shapes = Vec::new();
    for turn in 1..=5 {
        let next = fixture::prepare(&live, None);
        let candidate = fixture::prepare(&saved, None);
        assert_eq!(next.identity(), candidate.identity(), "turn {turn}");
        let mut opened = open();
        let report = candidate.graph_report();
        opened
            .restore_full_checkpoint(
                &StableGraphState::decode(report.result_stable_graph().stored_bytes())
                    .expect("the saved graph decodes"),
                report.material_state_rows(),
                report.result_registers().canonical_bytes(),
                MaterialWorldRegister::decode_external(
                    saved.catalog(),
                    candidate.material().register().canonical_bytes().to_vec(),
                )
                .expect("the saved country decodes"),
            )
            .expect("the save opens");
        saved = opened;
        fixture::commit(&mut live, &mut CollectingSink::default(), next);
        let [played, reopened] = [&live, &saved].map(|session| {
            let graph = session.graph_session();
            (
                session.current_world_hash().expect("a world hash"),
                graph
                    .stable_graph_state()
                    .expect("the graph's saved form")
                    .stored_bytes()
                    .to_vec(),
                graph.graph().allocator_cursors(),
            )
        });
        assert_eq!(played, reopened, "turn {turn}");
        shapes.push(shape(&live));
    }
    let over = [2, 0, 0, 0, 0];
    assert_eq!(
        shapes,
        [[2, 1, 2, 2, 2], [2, 1, 0, 0, 0], over, over, over],
        "made in the first turn, cut in the second and third"
    );
}
