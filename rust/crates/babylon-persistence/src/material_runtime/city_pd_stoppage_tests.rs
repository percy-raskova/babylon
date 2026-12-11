//! City PD opens a case from a stoppage on the real tick of the national campaign (ADR344 R3,
//! PER-403): the State holds watch-the-workplace, the organization's call stands at a workplace
//! City PD's file links to it, the case and its events are filed, and the organizer's view names
//! the node only once City PD's visit on that case happens where the organization sees it.

use babylon_practice_contract::{
    CityPdCase, CityPdCaseSource, CityPdCaseStatus, CityPdOutcome, DecisionKind, EventActor,
    EventCause, EventCost, EventKind, EventPractice, OrganizerChoice, OrganizerOutcome,
    OrganizerStateNodeUse, OrganizerStrikeTerms, PeriodEvents, StateTreeRecord, TreeNodeId,
    DETAIN_KNOWN_ORGANIZERS, OBSERVE_PUBLIC_ACTIVITY, WATCH_THE_WORKPLACE,
};
use babylon_tick::material_world::MaterialWorldRegister;

use super::city_pd_detention_tests as detention_fixture;
use super::city_pd_witness_tests as fixture;
use super::city_pd_witness_tests::Session;
use super::MaterialRuntimeFoundation;

/// Designed for this fixture only: where the organization's call stands. The national campaign
/// of these tests does not weigh the pay fight, so its capture writes no strike terms.
const STRIKE: OrganizerStrikeTerms = OrganizerStrikeTerms {
    site_id: [0x51; 32],
    unit_id: [0x52; 32],
};

fn node(slug: &str) -> TreeNodeId {
    TreeNodeId::new(slug).expect("an authored slug")
}

/// The State's tree holding the whole line, as the State would after its threat grew twice.
fn whole_line(record: &StateTreeRecord) -> StateTreeRecord {
    let catalog = babylon_practice_contract::state_tree_catalog();
    let mut holding = record.holding.clone();
    for slug in [DETAIN_KNOWN_ORGANIZERS, WATCH_THE_WORKPLACE] {
        holding = babylon_practice_contract::adopt(
            &catalog,
            &holding,
            &node(slug),
            EventCost {
                hours: 100_000,
                money_micros: 1_000_000_000_000,
            },
        )
        .expect("the line adopts in order");
    }
    StateTreeRecord {
        holding,
        memory: record.memory,
    }
}

/// The national opening with City PD's detention file, the State's tree as `tree` leaves it, and
/// an organizer who may call a stoppage.
fn session(name: &str, tree: impl FnOnce(&StateTreeRecord) -> StateTreeRecord) -> Session {
    let foundation: MaterialRuntimeFoundation = fixture::national_foundation(name);
    let mut pd = foundation
        .register
        .city_pd()
        .expect("the national campaign opens with City PD")
        .clone()
        .with_detention(detention_fixture::TERMS);
    pd.state_tree = Some(tree(
        pd.state_tree.as_ref().expect("the campaign plays the tree"),
    ));
    let register = detention_fixture::register_with(&foundation, pd);
    let mut config = register.organizer_config().expect("organizer").clone();
    config.strike = Some(STRIKE);
    let register = register
        .clone()
        .with_organizer_resolved(
            &foundation.catalog,
            config,
            register.organizer_state().expect("state").clone(),
            register.organizer_journal().expect("journal").clone(),
            foundation.graph.stable_resolver(),
        )
        .expect("the organizer with strike terms");
    fixture::controlled_session(foundation, register, None)
}

fn stoppage_cases(register: &MaterialWorldRegister) -> Vec<CityPdCase> {
    register
        .city_pd()
        .expect("PD")
        .state
        .cases
        .iter()
        .filter(|case| case.source_kind == CityPdCaseSource::ObservedStoppage)
        .cloned()
        .collect()
}

/// Agitate at the workplace for two periods, so that City PD's visit of period 2 captures the
/// record of period 1 and its file names the organizer under the organization, then call.
fn agitate_twice_then_call(session: &mut Session) -> PeriodEvents {
    let site = session
        .material()
        .organizer_config()
        .and_then(|config| config.agitation)
        .expect("the national campaign has agitation terms")
        .workplace_cell;
    for _ in 0..2 {
        detention_fixture::advance_ordering(session, Some(OrganizerChoice::Agitate { site }));
    }
    let pd = session.material().city_pd().expect("PD");
    assert!(
        pd.detention
            .as_ref()
            .is_some_and(|record| !record.records.is_empty()),
        "City PD's file names a member of the organization under a record of the workplace"
    );
    assert!(stoppage_cases(session.material()).is_empty());
    let events = detention_fixture::advance_ordering(
        session,
        Some(OrganizerChoice::CallStrike { asked_steps: 1 }),
    );
    assert!(
        session
            .material()
            .organizer_state()
            .is_some_and(|state| state.strike_call.is_some()),
        "the call stands"
    );
    events
}

#[test]
fn a_state_that_does_not_hold_the_node_opens_no_case_from_the_call() {
    let mut session = session("national-city-pd-stoppage-unheld", StateTreeRecord::clone);
    agitate_twice_then_call(&mut session);
    assert!(
        !session
            .material()
            .city_pd()
            .and_then(|pd| pd.state_tree.as_ref())
            .expect("the tree")
            .holding
            .contains(&node(WATCH_THE_WORKPLACE))
            || stoppage_cases(session.material()).is_empty(),
        "a node the State adopted at this close opens cases from the next period"
    );
    assert!(stoppage_cases(session.material()).is_empty());
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one session walks the call, the case, its events, the visit and the view in causal order"
)]
fn the_call_opens_a_case_with_its_events_and_the_view_names_the_node_from_the_visit_it_saw() {
    let mut session = session("national-city-pd-stoppage", whole_line);
    let events = agitate_twice_then_call(&mut session);
    let called = session.material().completed_tick();

    // The case: one, open, on the workplace, observed and acquired in the period of the call.
    let [case] = stoppage_cases(session.material())
        .try_into()
        .expect("one case from the one call");
    let config = session.material().organizer_config().expect("organizer");
    assert_eq!(case.subject_id, config.workplace_id);
    assert_eq!(case.status, CityPdCaseStatus::Open);
    assert_eq!(
        (case.observed_period, case.acquired_period),
        (called, called)
    );

    // Its events: City PD's act in the node, after the organization's act that put the call
    // and its own decision, then the outcome that names the case.
    let call_act = events
        .events()
        .iter()
        .find(|event| {
            event.kind == EventKind::Act
                && matches!(event.actor, Some(EventActor::Organization(_)))
                && event.practice
                    == Some(EventPractice::Practice(
                        babylon_practice_contract::PracticeId::Strike,
                    ))
        })
        .expect("the organization's act that put the call");
    let watch = babylon_practice_contract::state_tree_catalog()
        .get(&node(WATCH_THE_WORKPLACE))
        .expect("the node")
        .identity();
    let act = events
        .events()
        .iter()
        .find(|event| event.practice == Some(EventPractice::TreeNode(watch)))
        .expect("City PD's act of opening the case");
    assert!(matches!(act.actor, Some(EventActor::StateApparatus(_))));
    let [EventCause::Event(cited), EventCause::Decision(digest)] = act.causes.as_slice() else {
        panic!("the call, then the decision: {:?}", act.causes);
    };
    assert_eq!(*cited, call_act.event_id());
    let decision = events
        .decisions()
        .iter()
        .find(|decision| decision.digest == *digest)
        .expect("the decision's body is filed");
    assert_eq!(decision.kind, DecisionKind::CityPdDecision);
    let body: serde_json::Value =
        serde_json::from_slice(&decision.body_json).expect("the body is JSON");
    assert_eq!(body["node"], WATCH_THE_WORKPLACE);
    assert!(body["linked_by"]
        .as_array()
        .is_some_and(|rows| !rows.is_empty()));
    let outcome = events
        .events()
        .iter()
        .find(|event| event.causes == vec![EventCause::Event(act.event_id())])
        .expect("the outcome of the act");
    assert!(outcome.writes[0].starts_with("city-pd/case-opened-from-stoppage/"));
    assert!(session
        .material()
        .organizer_journal()
        .expect("journal")
        .periods
        .iter()
        .any(|entry| entry
            .receipts
            .iter()
            .any(|receipt| receipt.outcome == OrganizerOutcome::StrikeCalled)));

    // The register reads back whole with the case.
    let register = session.material();
    let read = MaterialWorldRegister::decode_external_with_resolver(
        session.catalog(),
        register.canonical_bytes().to_vec(),
        session.graph_session().stable_resolver(),
    )
    .expect("the register with a stoppage case decodes");
    assert_eq!(read.canonical_bytes(), register.canonical_bytes());

    // The case alone is City PD's own file: the view does not name the node.
    let named = |session: &Session| -> Vec<OrganizerStateNodeUse> {
        detention_fixture::organizer_view(session)
            .state_nodes_used
            .into_iter()
            .filter(|used| used.node == node(WATCH_THE_WORKPLACE))
            .collect()
    };
    assert_eq!(named(&session), vec![], "a private case names nothing");

    // The call stands; it has its case, so no second case opens. City PD visits on its open
    // cases, one a period; the organization sees the visit on the stoppage case at the workplace.
    let mut seen = None;
    for _ in 0..6 {
        detention_fixture::advance_ordering(&mut session, None);
        assert_eq!(stoppage_cases(session.material()).len(), 1);
        let pd = session.material().city_pd().expect("PD");
        seen = pd
            .attempts
            .iter()
            .find(|attempt| {
                attempt.receipt.case_id == case.case_id
                    && attempt.receipt.outcome == CityPdOutcome::Completed
                    && attempt.receipt.player_witness_evidence_id.is_some()
            })
            .map(|attempt| attempt.receipt.resolve_period);
        if seen.is_some() {
            break;
        }
        assert_eq!(named(&session), vec![], "no visit on the case yet");
    }
    let seen = seen.expect("City PD visited on the stoppage case within six periods");
    assert!(seen > called);
    assert_eq!(
        named(&session),
        vec![OrganizerStateNodeUse {
            node: node(WATCH_THE_WORKPLACE),
            first_period: seen,
        }],
        "dated from the visit the organization saw, not from the case"
    );
    let view = detention_fixture::organizer_view(&session);
    let order: Vec<_> = view
        .state_nodes_used
        .iter()
        .map(|used| used.node.as_str().to_owned())
        .collect();
    assert_eq!(
        order.first().map(String::as_str),
        Some(OBSERVE_PUBLIC_ACTIVITY)
    );
    assert_eq!(order.last().map(String::as_str), Some(WATCH_THE_WORKPLACE));
}
