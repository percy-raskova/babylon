//! City PD's detention act on the real tick of the national campaign (ADR344 R1 to R3,
//! PER-385): the State adopts the node, City PD decides, the length is drawn when the decision
//! resolves, the events are filed, and the register reads the detention back.

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_practice_contract::{
    CausalEvent, CityPdDecision, DecisionKind, Detention, DetentionTerms, DocumentableLead,
    DocumentedLead, EventActor, EventCause, EventCost, EventKind, EventPractice, HeldDetention,
    LiberalActKind, OrganizationMemberId, PeriodEvents, TreeNodeId, DETAIN_KNOWN_ORGANIZERS,
    DETENTION_LENGTH_SLOT, DETENTION_LONGEST_PERIODS,
};
use babylon_tick::material_world::{CityPdRegister, MaterialWorldRegister};
use babylon_tick::replay_session::ReplayCommitDisposition;

use super::city_pd_witness_tests as fixture;
use super::city_pd_witness_tests::Session;
use super::MaterialRuntimeFoundation;
use crate::state_storage::OpeningRegister;

/// Designed for this fixture only: ADR344 names no price for the act or for support.
const TERMS: DetentionTerms = DetentionTerms {
    price: EventCost {
        hours: 24,
        money_micros: 576_000_000,
    },
    support_micros: 40_000_000,
};

fn member(foundation: &MaterialRuntimeFoundation, household: u8) -> OrganizationMemberId {
    let organizer = foundation.register.organizer_config().expect("organizer");
    OrganizationMemberId::derive(organizer.controlled_actor_id, [household; 32])
}

/// The national opening's City PD, playing the detention act with two members on file: the
/// member of household 5 named by two leads and the member of household 3 by one.
fn filed_city_pd(foundation: &MaterialRuntimeFoundation) -> CityPdRegister {
    let organization = foundation
        .register
        .organizer_config()
        .expect("organizer")
        .controlled_actor_id;
    let mut pd = foundation
        .register
        .city_pd()
        .expect("the national campaign opens with City PD")
        .clone()
        .with_detention(TERMS);
    let record = pd.detention.as_mut().expect("the record just opened");
    record.file = [
        (3, LiberalActKind::LooseTalk, 1),
        (5, LiberalActKind::LooseTalk, 2),
        (5, LiberalActKind::ActedWithoutDecision, 3),
    ]
    .into_iter()
    .map(|(household, kind, evidence)| DocumentedLead {
        lead: DocumentableLead {
            member: member(foundation, household),
            kind,
            evidence: [evidence; 32],
        },
        organization_id: organization,
        acquired_period: 0,
    })
    .collect();
    record.file.sort_by_key(|row| row.lead);
    pd
}

fn register_with(
    foundation: &MaterialRuntimeFoundation,
    pd: CityPdRegister,
) -> MaterialWorldRegister {
    let register = fixture::controlled_register(
        foundation,
        &foundation.catalog,
        foundation.register.state().clone(),
        foundation.register.public_venue().expect("venue").clone(),
    )
    .with_city_pd(&foundation.catalog, pd, foundation.graph.stable_resolver())
    .expect("City PD binds with its detention record");
    fixture::with_county_review(register, foundation, &foundation.catalog)
}

fn advance(session: &mut Session) -> PeriodEvents {
    let prepared = session
        .prepare_advance(&fixture::actions(session, None))
        .expect("the period prepares");
    let events = prepared.events().clone();
    session
        .commit_prepared_and_publish(&mut CollectingSink::default(), prepared, |_, _| {
            Ok::<_, ()>(ReplayCommitDisposition::Committed)
        })
        .expect("the period commits");
    events
}

fn detain_node() -> [u8; 32] {
    let id = TreeNodeId::new(DETAIN_KNOWN_ORGANIZERS).expect("an authored slug");
    babylon_practice_contract::state_tree_catalog()
        .get(&id)
        .expect("the node is in the catalog")
        .identity()
}

fn state_acts(events: &PeriodEvents) -> Vec<&CausalEvent> {
    events
        .events()
        .iter()
        .filter(|event| {
            event.kind == EventKind::Act
                && matches!(event.actor, Some(EventActor::StateApparatus(_)))
        })
        .collect()
}

#[test]
fn a_campaign_with_no_detention_record_keeps_the_register_bytes_it_had() {
    let foundation = fixture::national_foundation("national-city-pd-no-detention");
    let shipped = foundation.register.city_pd().expect("PD").clone();
    assert!(
        shipped.detention.is_none(),
        "no shipped campaign plays the act: ADR344 names no price for it"
    );
    let same = register_with(&foundation, shipped.clone());
    let opened = register_with(&foundation, shipped.with_detention(TERMS));
    assert_ne!(
        same.canonical_bytes(),
        opened.canonical_bytes(),
        "only a register that keeps a detention record writes one"
    );
    // The same world twice writes the same bytes, and a run with no record never grows one.
    let mut session = fixture::controlled_session(foundation, same.clone(), None);
    assert_eq!(session.material().canonical_bytes(), same.canonical_bytes());
    for _ in 0..2 {
        let events = advance(&mut session);
        let pd = session.material().city_pd().expect("PD");
        assert!(pd.detention.is_none());
        assert!(
            events.events().iter().all(|event| event
                .writes
                .iter()
                .all(|write| !write.starts_with("city-pd/detained/"))),
            "no one is detained"
        );
    }
}

#[test]
fn an_opening_register_with_a_detention_in_force_reads_back_and_is_stored() {
    let foundation = fixture::national_foundation("national-city-pd-held-opening");
    let mut pd = filed_city_pd(&foundation);
    let held = HeldDetention {
        detention: Detention {
            participant_id: member(&foundation, 5).to_bytes(),
            organization_id: foundation
                .register
                .organizer_config()
                .expect("organizer")
                .controlled_actor_id,
            from_period: 0,
            periods: 2,
            supported_at: None,
        },
        drawn: 1,
    };
    pd.detention.as_mut().expect("record").held = vec![held];
    let register = register_with(&foundation, pd.clone());
    let reopened = MaterialWorldRegister::decode_external_with_resolver(
        &foundation.catalog,
        register.canonical_bytes().to_vec(),
        foundation.graph.stable_resolver(),
    )
    .expect("the register with a detention in force reads back");
    assert_eq!(reopened, register);
    assert_eq!(reopened.city_pd(), Some(&pd));
    assert_eq!(
        reopened
            .city_pd()
            .and_then(|pd| pd.detention.as_ref())
            .expect("record")
            .held,
        vec![held]
    );
    OpeningRegister::from_opening(&register)
        .expect("the state store accepts City PD's frame with a detention record");
    let evidence =
        babylon_tick::material_world::decode_city_pd_attempt_evidence(register.canonical_bytes())
            .expect("the attempt evidence reads past the tree and the detention record")
            .expect("City PD is present");
    assert_eq!(evidence.attempts.len(), 0);
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one session walks the adoption, the decision, the resolve and the release in causal order"
)]
fn the_state_adopts_the_node_then_city_pd_detains_and_the_length_is_drawn_at_resolve() {
    let foundation = fixture::national_foundation("national-city-pd-detention");
    let best = member(&foundation, 5).to_bytes();
    let pd_actor = foundation.register.city_pd().expect("PD").config.actor_id;
    let register = register_with(&foundation, filed_city_pd(&foundation));
    let catalog = foundation.catalog.clone();
    let mut session = fixture::controlled_session(foundation, register, None);

    // Period 1: the file names two members, so the documented threat has grown since the
    // opening; the State adopts the node, and City PD decides the detention at the same close.
    let first = advance(&mut session);
    let adoptions = state_acts(&first);
    let [adoption] = adoptions.as_slice() else {
        panic!("one State act in period 1: {adoptions:?}");
    };
    assert_eq!(
        adoption.practice,
        Some(EventPractice::TreeNode(detain_node()))
    );
    assert_eq!(adoption.actor, Some(EventActor::StateApparatus(pd_actor)));
    assert!(first
        .decisions()
        .iter()
        .any(|decision| decision.kind == DecisionKind::StateTreeDecision
            && adoption.causes == [EventCause::Decision(decision.digest)]));
    let pd = session.material().city_pd().expect("PD");
    let record = pd.detention.as_ref().expect("the record");
    let pending = record
        .pending
        .as_ref()
        .expect("City PD decided a detention");
    let CityPdDecision::Detain(intent) = &pending.decision.decision else {
        panic!("a detention decision");
    };
    assert_eq!(intent.target_member_id, best);
    assert_eq!((intent.source_period, intent.resolve_period), (1, 2));
    assert_eq!(intent.price_hours, TERMS.price.hours);
    assert_eq!(intent.price_micros, TERMS.price.money_micros);
    assert_eq!(
        pending.ranking.len(),
        2,
        "both filed members could be picked"
    );
    assert!(record.held.is_empty(), "the length is not drawn yet");
    let ranking_digest = intent.ranking_digest;

    // Period 2: the decision resolves and the length is drawn.
    let second = advance(&mut session);
    let pd = session.material().city_pd().expect("PD");
    let record = pd.detention.as_ref().expect("the record");
    let [held] = record.held.as_slice() else {
        panic!("one detention in force: {:?}", record.held);
    };
    let held = *held;
    assert_eq!(held.detention.participant_id, best);
    assert_eq!(held.detention.from_period, 2);
    assert!((1..=DETENTION_LONGEST_PERIODS).contains(&held.detention.periods));
    assert!(held.detention.holds(2).expect("a small period"));

    // The act and its outcome are filed in the period they resolve in, caused by the decision
    // of the period before.
    let act = second
        .events()
        .iter()
        .find(|event| event.causes == [EventCause::Decision(ranking_digest)])
        .expect("the detention act");
    assert_eq!(act.kind, EventKind::Act);
    assert_eq!(act.period, 2);
    assert_eq!(act.actor, Some(EventActor::StateApparatus(pd_actor)));
    assert_eq!(act.practice, Some(EventPractice::TreeNode(detain_node())));
    assert_eq!(act.cost, TERMS.price);
    let outcome = second
        .events()
        .iter()
        .find(|event| event.causes == [EventCause::Event(act.event_id())])
        .expect("the detention outcome");
    assert_eq!(outcome.kind, EventKind::Outcome);
    assert_eq!(outcome.draws.len(), 1);
    assert_eq!(outcome.draws[0].slot, DETENTION_LENGTH_SLOT);
    assert_eq!(outcome.draws[0].value, held.drawn);
    assert!(outcome.writes[0].starts_with("city-pd/detained/"));
    assert!(outcome.writes[0].ends_with(&format!("/{}-periods", held.detention.periods)));
    let body = second
        .decisions()
        .iter()
        .find(|decision| decision.digest == ranking_digest)
        .expect("the decision's body is stored with the act");
    assert_eq!(body.kind, DecisionKind::CityPdDecision);
    assert!(
        String::from_utf8_lossy(&body.body_json).contains("\"ranking\""),
        "the full view can show whom City PD could have picked"
    );

    // The register with the detention in force reads back to the same value and bytes.
    let register = session.material();
    let reopened = MaterialWorldRegister::decode_external_with_resolver(
        &catalog,
        register.canonical_bytes().to_vec(),
        session.graph_session().stable_resolver(),
    )
    .expect("the register reads back");
    assert_eq!(&reopened, register);

    // The member is on the register while held and gone once free.
    let mut held_until = 2;
    while session
        .material()
        .city_pd()
        .and_then(|pd| pd.detention.as_ref())
        .is_some_and(|record| {
            record
                .held
                .iter()
                .any(|row| row.detention.participant_id == best && row.detention.from_period == 2)
        })
    {
        held_until = session.material().completed_tick();
        advance(&mut session);
    }
    assert_eq!(held_until, 2 + held.detention.periods - 1);
}

#[test]
fn a_replay_of_the_same_campaign_draws_the_same_detention() {
    let run = |name: &str| {
        let foundation = fixture::national_foundation(name);
        let register = register_with(&foundation, filed_city_pd(&foundation));
        let mut session = fixture::controlled_session(foundation, register, None);
        advance(&mut session);
        let events = advance(&mut session);
        (session.material().canonical_bytes().to_vec(), events)
    };
    let (first, first_events) = run("national-city-pd-detention-replay");
    let (second, second_events) = run("national-city-pd-detention-replay");
    assert_eq!(first, second);
    assert_eq!(first_events, second_events);
}
