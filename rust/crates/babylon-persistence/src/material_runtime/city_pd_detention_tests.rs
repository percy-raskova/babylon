//! City PD's detention act on the real tick of the national campaign (ADR344 R1 to R3,
//! PER-385): the State adopts the node, City PD decides, the length is drawn when the decision
//! resolves, the events are filed, and the register reads the detention back.

use std::collections::BTreeMap;

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_material_circuit::MaterialCatalog;
use babylon_practice_contract::{
    CausalEvent, CityPdDecision, CityPdDetentionRecord, ColdContacts, DecisionKind, Detention,
    DetentionDecisionBody, DetentionSupportBar, DetentionTerms, DocumentableLead, DocumentedLead,
    DocumentedRecord, EventActor, EventCause, EventCost, EventKind, EventPractice, EventTarget,
    ForceKind, HeldDetention, LiberalActKind, MemberRole, OrganizationBook, OrganizationMember,
    OrganizationMemberId, OrganizationRoster, OrganizerChoice, OrganizerStateNodeUse,
    OrganizerTimeBindingMode, OrganizerView, PendingDetention, PeriodEvents, TreeNodeId,
    COLD_CONTACT_PERIODS, DETAIN_KNOWN_ORGANIZERS, DETENTION_LENGTH_SLOT,
    DETENTION_LONGEST_PERIODS, DETENTION_WATCH_PERIODS, FEDERAL_CHARGES, FUSION_CENTER, INFORMANT,
    OBSERVE_PUBLIC_ACTIVITY, WATCH_THE_WORKPLACE,
};
use babylon_tick::material_world::{CityPdRegister, MaterialWorldRegister};
use babylon_tick::replay_session::ReplayCommitDisposition;

use super::city_pd_witness_tests as fixture;
use super::city_pd_witness_tests::Session;
use super::MaterialRuntimeFoundation;
use crate::runtime_session::{ContradictionsPage, SheetAct, SheetActor};
use crate::state_storage::OpeningRegister;

/// Designed for this fixture only, and unlike the shipped terms, so a test that sets them sees
/// its own prices.
pub(super) const TERMS: DetentionTerms = DetentionTerms {
    price: EventCost {
        hours: 24,
        money_micros: 576_000_000,
    },
    support_hourly_micros: 5_000_000,
};

fn member(foundation: &MaterialRuntimeFoundation, household: u8) -> OrganizationMemberId {
    let organizer = foundation.register.organizer_config().expect("organizer");
    OrganizationMemberId::derive(organizer.controlled_actor_id, [household; 32])
}

/// Household 3 ranks first with two leads. Only household 5 acted without giving City PD
/// a new tie, so the detention skips the first member (ADR422 M2).
fn filed_city_pd(foundation: &MaterialRuntimeFoundation) -> CityPdRegister {
    let pd = foundation
        .register
        .city_pd()
        .expect("the national campaign opens with City PD")
        .clone()
        .with_detention(TERMS);
    filed(foundation, pd)
}

/// `pd` with the two members on file, under the terms its detention record already has.
fn filed(foundation: &MaterialRuntimeFoundation, mut pd: CityPdRegister) -> CityPdRegister {
    let organization = foundation
        .register
        .organizer_config()
        .expect("organizer")
        .controlled_actor_id;
    let record = pd.detention.as_mut().expect("the record just opened");
    record.file = [
        (3, LiberalActKind::LooseTalk, 1),
        (3, LiberalActKind::LooseTalk, 2),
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

pub(super) fn register_with(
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

/// The register with the organizer playing outside the doctrine tree. The shipped campaign plays
/// the tree, where agitation and the strike wait for a declared line (PER-403); tests of City
/// PD's rules agitate from the first period and so play without it.
pub(super) fn without_doctrine(
    foundation: &MaterialRuntimeFoundation,
    register: &MaterialWorldRegister,
) -> MaterialWorldRegister {
    let mut config = register.organizer_config().expect("organizer").clone();
    let mut state = register.organizer_state().expect("state").clone();
    config.doctrine = None;
    state.doctrine = None;
    register
        .clone()
        .with_organizer_resolved(
            &foundation.catalog,
            config,
            state,
            register.organizer_journal().expect("journal").clone(),
            foundation.graph.stable_resolver(),
        )
        .expect("the organizer outside the doctrine tree")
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
    // The shipped campaign authors the act's terms; a campaign whose content does not opens
    // with this register.
    let mut shipped = foundation.register.city_pd().expect("PD").clone();
    shipped.detention = None;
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
            force: None,
        },
        drawn: 1,
        outcome_event: None,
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
}

/// Period 1: the file names two members, so the State adopts the node and City PD decides the
/// detention at the same close. Returns the decision's ranking digest.
fn assert_adoption_and_detain_decision(
    session: &mut Session,
    target: [u8; 32],
    pd_actor: u64,
    price: EventCost,
) -> [u8; 32] {
    // Period 1: the file names two members, so the documented threat has grown since the
    // opening; the State adopts the node, and City PD decides the detention at the same close.
    let first = advance(session);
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
    assert_eq!(intent.target_member_id, target);
    assert_eq!((intent.source_period, intent.resolve_period), (1, 2));
    assert_eq!(intent.price_hours, price.hours);
    assert_eq!(intent.price_micros, price.money_micros);
    assert_eq!(
        pending.ranking.len(),
        2,
        "both filed members could be picked"
    );
    assert_eq!(pending.ranking[1].participant_id, intent.target_member_id);
    assert!(record.held.is_empty(), "the length is not drawn yet");
    intent.ranking_digest
}

/// Period 2: the decision resolves and the length is drawn. Returns the held row and the events.
fn assert_length_drawn_at_resolve(
    session: &mut Session,
    target: [u8; 32],
) -> (HeldDetention, PeriodEvents) {
    // Period 2: the decision resolves and the length is drawn.
    let second = advance(session);
    let pd = session.material().city_pd().expect("PD");
    let record = pd.detention.as_ref().expect("the record");
    let [held] = record.held.as_slice() else {
        panic!("one detention in force: {:?}", record.held);
    };
    let held = *held;
    assert_eq!(held.detention.participant_id, target);
    assert_eq!(held.detention.from_period, 2);
    let graph = session.graph_session();
    let draw = babylon_practice_contract::draw_force_detention_length(
        ForceKind::CityPd,
        graph.session_identity(),
        graph.rng_seed(),
        2,
        target,
    )
    .expect("the draw for the chosen member");
    assert_eq!(
        (held.drawn, held.detention.periods),
        (draw.drawn, draw.periods)
    );
    assert!((1..=DETENTION_LONGEST_PERIODS).contains(&held.detention.periods));
    assert!(held.detention.holds(2).expect("a small period"));

    (held, second)
}

/// The act and its outcome are filed in the resolve period, caused by the earlier decision, which
/// the record names by what City PD decided from and the period the detention began.
fn assert_act_and_outcome_filed(
    second: &PeriodEvents,
    held: &HeldDetention,
    ranking_digest: [u8; 32],
    pd_actor: u64,
    price: EventCost,
) {
    let decision = babylon_practice_contract::detention_event_decision_digest(
        ranking_digest,
        held.detention.from_period,
    );
    let act = second
        .events()
        .iter()
        .find(|event| event.causes == [EventCause::Decision(decision)])
        .expect("the detention act");
    assert_eq!(act.kind, EventKind::Act);
    assert_eq!(act.period, 2);
    assert_eq!(act.actor, Some(EventActor::StateApparatus(pd_actor)));
    assert_eq!(act.practice, Some(EventPractice::TreeNode(detain_node())));
    assert_eq!(
        act.target,
        Some(EventTarget::Member {
            organization: held.detention.organization_id,
            member: held.detention.participant_id,
        })
    );
    assert_eq!(act.cost, price);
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
    assert_eq!(
        held.outcome_event,
        Some(outcome.event_id()),
        "City PD keeps the outcome's identity for the organization's support act to cite"
    );
    let body = second
        .decisions()
        .iter()
        .find(|stored| stored.digest == decision)
        .expect("the decision's body is stored with the act");
    assert_eq!(body.kind, DecisionKind::CityPdDecision);
    assert!(
        String::from_utf8_lossy(&body.body_json).contains("\"ranking\""),
        "the full view can show whom City PD could have picked"
    );
    // The body records the odds the length was drawn from and the length drawn (ADR340 D4).
    let stored: DetentionDecisionBody =
        serde_json::from_slice(&body.body_json).expect("the detention decision's body");
    let [odds] = stored.odds.as_slice() else {
        panic!("one draw, the length: {:?}", stored.odds);
    };
    assert_eq!(odds.validate(), Ok(()));
    assert_eq!(odds.slot, DETENTION_LENGTH_SLOT);
    assert_eq!(odds.drawn, held.detention.periods);
    assert_eq!(
        odds.outcomes
            .iter()
            .map(|row| (row.outcome, row.numerator, row.denominator))
            .collect::<Vec<_>>(),
        (1..=DETENTION_LONGEST_PERIODS)
            .map(|length| (length, 1, DETENTION_LONGEST_PERIODS))
            .collect::<Vec<_>>(),
        "each length at the same chance"
    );
}

/// The register with the detention in force reads back, and the member leaves it once free.
fn assert_register_round_trip_and_release(
    session: &mut Session,
    catalog: &MaterialCatalog,
    target: [u8; 32],
    held: &HeldDetention,
) {
    // The register with the detention in force reads back to the same value and bytes.
    let register = session.material();
    let reopened = MaterialWorldRegister::decode_external_with_resolver(
        catalog,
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
                .any(|row| row.detention.participant_id == target && row.detention.from_period == 2)
        })
    {
        held_until = session.material().completed_tick();
        advance(session);
    }
    assert_eq!(held_until, 2 + held.detention.periods - 1);
}

#[test]
fn the_state_adopts_the_node_then_city_pd_detains_and_the_length_is_drawn_at_resolve() {
    let foundation = fixture::national_foundation("national-city-pd-detention");
    let target = member(&foundation, 5).to_bytes();
    let pd_actor = foundation.register.city_pd().expect("PD").config.actor_id;
    let register = register_with(&foundation, filed_city_pd(&foundation));
    let catalog = foundation.catalog.clone();
    let mut session = fixture::controlled_session(foundation, register, None);

    let ranking_digest =
        assert_adoption_and_detain_decision(&mut session, target, pd_actor, TERMS.price);
    let (held, second) = assert_length_drawn_at_resolve(&mut session, target);
    assert_act_and_outcome_filed(&second, &held, ranking_digest, pd_actor, TERMS.price);
    assert_register_round_trip_and_release(&mut session, &catalog, target, &held);
}

/// The terms the Director approved by card on 2026-12-10 07:27Z, at the shipped ten-trade
/// world's one wage of 24 a paid hour: 8 force hours (192), and support at the going wage.
const SHIPPED_TERMS: DetentionTerms = DetentionTerms {
    price: EventCost {
        hours: 8,
        money_micros: 192_000_000,
    },
    support_hourly_micros: 24_000_000,
};

#[test]
fn the_shipped_campaign_opens_with_the_authored_detention_terms() {
    let foundation = fixture::national_foundation("national-city-pd-shipped-terms");
    let pd = foundation.register.city_pd().expect("PD");
    let record = pd
        .detention
        .as_ref()
        .expect("the shipped campaign plays the act");
    assert_eq!(
        *record,
        babylon_practice_contract::CityPdDetentionRecord::opening(SHIPPED_TERMS),
        "nothing filed, decided or in force as the campaign opens"
    );
    let going_wage = foundation
        .register
        .county_review()
        .expect("the campaign holds the county review")
        .config()
        .going_wage_micros;
    assert_eq!(
        Ok(record.terms),
        DetentionTerms::recommended(&pd.config, going_wage),
        "the authored numbers are the approved ones"
    );
    assert!(pd.state_tree.is_some(), "the act is kept beside the tree");
    // With no member on file the act stays closed, and the campaign plays on.
    let register = foundation.register.clone();
    let mut session = fixture::controlled_session(foundation, register, None);
    for _ in 0..2 {
        advance(&mut session);
        let record = session
            .material()
            .city_pd()
            .and_then(|pd| pd.detention.as_ref())
            .expect("the record stays");
        assert_eq!(record.terms, SHIPPED_TERMS);
        assert!(record.pending.is_none() && record.held.is_empty());
    }
}

/// Support is bail to the county, and the tick gives the organization no funds for it, so the
/// organization absorbs every detention: under the shipped terms the detention is decided,
/// drawn, filed, held for its full drawn length and released, and is never supported.
#[test]
fn an_absorbed_detention_plays_to_its_release_under_the_shipped_terms() {
    let foundation = fixture::national_foundation("national-city-pd-shipped-detention");
    let target = member(&foundation, 5).to_bytes();
    let shipped = foundation.register.city_pd().expect("PD").clone();
    let pd_actor = shipped.config.actor_id;
    let register = register_with(&foundation, filed(&foundation, shipped));
    let catalog = foundation.catalog.clone();
    let mut session = fixture::controlled_session(foundation, register, None);

    let price = SHIPPED_TERMS.price;
    let ranking_digest = assert_adoption_and_detain_decision(&mut session, target, pd_actor, price);
    let (held, second) = assert_length_drawn_at_resolve(&mut session, target);
    assert_eq!(held.detention.supported_at, None);
    assert_act_and_outcome_filed(&second, &held, ranking_digest, pd_actor, price);
    // The release at the full drawn length is the absorbed detention: support ends one early.
    assert_register_round_trip_and_release(&mut session, &catalog, target, &held);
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

/// A household bound to the organizer's campaign other than the organizer's own.
pub(super) fn other_household(foundation: &MaterialRuntimeFoundation) -> [u8; 32] {
    let config = foundation.register.organizer_config().expect("organizer");
    let organizer = foundation
        .register
        .organizer_state()
        .and_then(|state| state.organization.as_ref())
        .expect("the national campaign keeps a book")
        .roster
        .organizer()
        .household;
    let OrganizerTimeBindingMode::Household { bindings } = &config.time_binding else {
        panic!("the national campaign binds the organizer's time to households");
    };
    bindings
        .iter()
        .map(|binding| binding.principal_id)
        .find(|household| *household != organizer)
        .expect("a partner body lives in another household")
}

/// Put `household` on the roster of the session's organization as a supporter since the
/// period just closed, named by `record`, and restore the session on that register.
///
/// A book at period 0 is the opening book, so the supporter joins after the first period, as
/// an invitation would bring it.
pub(super) fn join_named_supporter(session: &mut Session, household: [u8; 32], record: [u8; 32]) {
    let config = session.material().organizer_config().expect("organizer");
    let state = session.material().organizer_state().expect("state");
    let mut supporter = OrganizationMember::new(
        config.controlled_actor_id,
        household,
        state.period,
        MemberRole::Supporter,
        8,
    );
    supporter.named_by = [record].into();
    join(session, supporter);
}

/// Put `member` on the roster of the session's organization, and restore the session on that register.
pub(super) fn join(session: &mut Session, member: OrganizationMember) {
    restore_with_book(session, |_, _, book| {
        let household = member.household;
        book.roster = book
            .roster
            .with_member(member)
            .expect("the household joins the roster");
        book.pending_invitations
            .retain(|row| row.household != household);
    });
}

/// The contradictions page as the session's period closed.
pub(super) fn contradictions_of(session: &Session) -> ContradictionsPage {
    crate::organizer_runtime::contradictions::read(session, None).expect("the page reads")
}

/// Name a supporter of the roster in one more public record, as an act beside the organizer would.
pub(super) fn name_supporter(
    session: &mut Session,
    supporter: OrganizationMemberId,
    record: [u8; 32],
) {
    restore_with_book(session, |organization, _, book| {
        let mut members: BTreeMap<_, _> = book
            .roster
            .members()
            .map(|member| (member.id, member.clone()))
            .collect();
        members
            .get_mut(&supporter)
            .expect("the supporter is on the roster")
            .named_by
            .insert(record);
        book.roster = OrganizationRoster::new(organization, book.roster.hours_cap(), members)
            .expect("the same roster with one more record");
    });
}

/// Change the organization's book at the period just closed, and restore the session on that register.
pub(super) fn restore_with_book(
    session: &mut Session,
    change: impl FnOnce(u64, u64, &mut OrganizationBook),
) {
    let register = session.material().clone();
    let config = register.organizer_config().expect("organizer").clone();
    let mut state = register.organizer_state().expect("state").clone();
    let period = state.period;
    change(
        config.controlled_actor_id,
        period,
        state
            .organization
            .as_mut()
            .expect("the national campaign keeps a book"),
    );
    let resolver = session.graph_session().stable_resolver().clone();
    let catalog = session.catalog().clone();
    let journal = register.organizer_journal().expect("journal").clone();
    let patched = register
        .with_organizer_resolved(&catalog, config, state, journal, &resolver)
        .expect("the organizer with the changed book");
    let graph = babylon_graph::stable_state::encode_stable_graph_state(
        session.graph_session().graph(),
        &resolver,
    )
    .expect("the graph");
    let rows = session
        .graph_session()
        .current_material_state_rows()
        .expect("material rows");
    let registers = session
        .graph_session()
        .world_registers()
        .expect("registers")
        .canonical_bytes()
        .to_vec();
    session
        .restore_full_checkpoint(&graph, &rows, &registers, patched)
        .expect("the session restores on the register with the member");
}

/// Commit one period in which the organizer orders `choice`, and return its events.
pub(super) fn advance_ordering(
    session: &mut Session,
    choice: Option<OrganizerChoice>,
) -> PeriodEvents {
    let commitment = choice.map(|choice| {
        let config = session.material().organizer_config().expect("organizer");
        let state = session.material().organizer_state().expect("state");
        let mut command = fixture::opening_command(config, choice);
        command.expected_period = state.period;
        babylon_practice_contract::admit_organizer(config, state, &command)
            .expect("the order is admitted")
    });
    let prepared = session
        .prepare_advance_with_organizer(
            &fixture::actions(session, commitment.as_ref()),
            commitment.as_ref(),
        )
        .expect("the period prepares");
    let events = prepared.events().clone();
    session
        .commit_prepared_and_publish(&mut CollectingSink::default(), prepared, |_, _| {
            Ok::<_, ()>(ReplayCommitDisposition::Committed)
        })
        .expect("the period commits");
    events
}

/// The organizer's view of the session as it stands.
pub(super) fn organizer_view(session: &Session) -> OrganizerView {
    let snapshot = crate::organizer_runtime::captured_organizer_snapshot(
        session.catalog(),
        session.material(),
        None,
        session.duration(),
    )
    .expect("the organizer's snapshot");
    assert_eq!(
        crate::organizer_runtime::aid_snapshot_matches(
            session.catalog(),
            session.material(),
            &snapshot
        ),
        Ok(true),
        "the register answers for the view it disclosed"
    );
    snapshot.view
}

/// The view in the period `began`, in which City PD first holds `supporter`: the detention and its
/// price are before the next meeting, the ties are cold, and the view names the two nodes of the
/// State's tree City PD has used on the organization and no other.
fn assert_view_of_the_detention(session: &Session, supporter: OrganizationMemberId, began: u64) {
    let view = organizer_view(session);
    let notice = view.meeting.as_ref().expect("the campaign keeps a book");
    let [detention] = notice.detentions.as_slice() else {
        panic!("one detention before the meeting: {:?}", notice.detentions);
    };
    assert_eq!(
        (
            detention.member,
            detention.from_period,
            detention.held,
            detention.meeting_period,
            detention.answer
        ),
        (supporter, began, true, began + 1, None)
    );
    assert_eq!(
        detention.release_period,
        began + detention.periods,
        "no support is paid yet"
    );
    assert_eq!(
        detention.support_micros,
        TERMS.support_hourly_micros * 8,
        "support buys back the supporter's eight hours a period"
    );
    let [cold] = notice.cold.as_slice() else {
        panic!("one member's ties are cold: {:?}", notice.cold);
    };
    assert_eq!(
        (cold.member, cold.from_period, cold.thaw_period),
        (supporter, began, began + COLD_CONTACT_PERIODS)
    );
    let node = |slug: &str| TreeNodeId::new(slug).expect("an authored slug");
    assert_eq!(
        view.state_nodes_used,
        vec![
            OrganizerStateNodeUse {
                node: node(OBSERVE_PUBLIC_ACTIVITY),
                // The venue published City PD's visit of period 2 to the organization.
                first_period: 2,
            },
            OrganizerStateNodeUse {
                node: node(DETAIN_KNOWN_ORGANIZERS),
                first_period: began,
            },
        ],
        "the State holds no node it has not used on the organization here, and the view names two"
    );
}

#[test]
fn the_opening_view_names_no_node_though_the_state_holds_its_root() {
    let foundation = fixture::national_foundation("national-city-pd-opening-view");
    let pd = foundation
        .register
        .city_pd()
        .expect("the national campaign opens with City PD")
        .clone();
    let root = TreeNodeId::new(OBSERVE_PUBLIC_ACTIVITY).expect("an authored slug");
    assert!(
        pd.state_tree
            .as_ref()
            .is_some_and(|record| record.holding.contains(&root)),
        "the State opens holding its root"
    );
    let register = register_with(&foundation, pd);
    let session = fixture::controlled_session(foundation, register, None);
    let view = organizer_view(&session);
    assert!(
        view.state_nodes_used.is_empty(),
        "City PD has not acted on the organization: {:?}",
        view.state_nodes_used
    );
    assert!(!serde_json::to_string(&view)
        .expect("the view serializes")
        .contains("state_nodes_used"));
}

/// The second act gives City PD a reason to detain. Its file and its decision page agree.
fn assert_detention_choice(
    session: &Session,
    record: &CityPdDetentionRecord,
    supporter: OrganizationMemberId,
) {
    assert_eq!(record.watch, None);
    let pending = record
        .pending
        .as_ref()
        .expect("City PD decides the detention once the acts outrun the yield");
    let row = pending.ranking[0];
    assert_eq!(row.participant_id, supporter.to_bytes());
    assert_eq!((row.new_ties, row.new_acts), (1, 2));
    let page = contradictions_of(session);
    assert_eq!(page.documented, pending.ranking);
    assert!(page.owners.is_empty(), "no call stands");
    let city = &page.sheets[0];
    assert_eq!(city.actor, SheetActor::Force(ForceKind::CityPd));
    assert_eq!(city.options[0].act, SheetAct::Wait);
    let chosen: Vec<_> = city.options.iter().filter(|row| row.chosen).collect();
    let [chosen] = chosen.as_slice() else {
        panic!("one act is chosen: {city:?}");
    };
    assert_eq!(
        (chosen.act, chosen.price, chosen.barred),
        (
            SheetAct::Detain {
                member: supporter.to_bytes()
            },
            Some(record.terms.price),
            None
        )
    );
    assert_eq!(page.police, None, "this campaign keeps no class bodies");
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one session walks the contact, the capture, the watch, the detention and the cold ties in causal order"
)]
fn city_pd_watches_a_member_a_captured_record_names_then_detains_after_a_second_act_and_the_ties_go_cold(
) {
    let foundation = fixture::national_foundation("national-city-pd-watch");
    let household = other_household(&foundation);
    let supporter = OrganizationMemberId::derive(
        foundation
            .register
            .organizer_config()
            .expect("organizer")
            .controlled_actor_id,
        household,
    );
    let pd = foundation
        .register
        .city_pd()
        .expect("the national campaign opens with City PD")
        .clone()
        .with_detention(TERMS);
    let register = register_with(&foundation, pd);
    let mut session = fixture::controlled_session(foundation, register, None);
    // The organizer keeps a public contact going every period: a completed visit closes the
    // case it visited, and City PD weighs a member only while a case on the organization is open.
    let contact =
        |session: &mut Session| advance_ordering(session, Some(OrganizerChoice::Reinforce));
    let roster_names = |session: &Session| {
        session
            .material()
            .organizer_state()
            .and_then(|state| state.organization.as_ref())
            .and_then(|book| book.roster.member(supporter))
            .expect("the supporter stays on the roster")
            .named_by
            .clone()
    };
    let record_of = |session: &Session| {
        session
            .material()
            .city_pd()
            .and_then(|pd| pd.detention.clone())
            .expect("the detention record")
    };

    // Period 1: the organizer's contact with the workplace partner completes in public. The
    // national partner's only body is the organizer's own household, so the record names no
    // member; a supporter the record names joins the roster here, as a contact with a member
    // household would leave it.
    contact(&mut session);
    let first_record = fixture::p1_contact_source(session.material());
    assert!(
        session
            .material()
            .organizer_state()
            .and_then(|state| state.organization.as_ref())
            .expect("the book")
            .roster
            .members()
            .all(|member| !member.named_by.contains(&first_record)),
        "the contact shows only the organizer's household, so its record names no member"
    );
    join_named_supporter(&mut session, household, first_record);
    assert!(
        roster_names(&session).contains(&first_record),
        "the public record is in the member's named_by"
    );
    let record = record_of(&session);
    assert!(
        record.records.is_empty() && record.watch.is_none(),
        "City PD has not captured the record yet, so its file documents no one"
    );

    // Period 2: City PD's visit captures the record, so its file documents the member; the
    // State's documented threat has grown, it adopts the node, and City PD watches.
    contact(&mut session);
    let record = record_of(&session);
    let organization_id = session
        .material()
        .organizer_config()
        .expect("organizer")
        .controlled_actor_id;
    let organizer = session
        .material()
        .organizer_state()
        .and_then(|state| state.organization.as_ref())
        .expect("the book")
        .roster
        .organizer()
        .id;
    // The record's digest names the supporter. The receipt it publishes names the organizer,
    // whose household gave the contact its time; the file holds the organizer and never
    // ranks them.
    let mut filed_rows: Vec<_> = [organizer, supporter]
        .into_iter()
        .map(|member| DocumentedRecord {
            member,
            record: first_record,
            organization_id,
            acquired_period: 2,
        })
        .collect();
    filed_rows.sort_by_key(|row| (row.member, row.record));
    assert_eq!(record.records, filed_rows);
    let mut period = 2;
    while record_of(&session).watch.is_none() && record_of(&session).pending.is_none() {
        // The State may need a period before it holds the node that opens the act.
        contact(&mut session);
        period += 1;
        assert!(
            period < 2 + DETENTION_WATCH_PERIODS,
            "the act opens in time"
        );
    }
    // One act beside the organizer led City PD to one person it had not linked to the member.
    let last_watch = period;
    let watched = record_of(&session);
    let watch = watched
        .watch
        .as_ref()
        .unwrap_or_else(|| panic!("City PD watches in period {period}: {watched:?}"));
    assert_eq!(watched.pending, None, "a watching City PD detains no one");
    assert_eq!(watch.period, period);
    let row = watch.ranking[0];
    assert_eq!(row.participant_id, supporter.to_bytes());
    assert_eq!((row.new_ties, row.new_acts), (1, 1));
    assert_eq!(
        contradictions_of(&session).documented,
        watch.ranking,
        "the full view reads what City PD weighed as it watched"
    );

    // The member stands beside the organizer again, and City PD's next visit captures that record: a second act
    // and nobody new.
    let second_record = fixture::contact_source(session.material(), period);
    name_supporter(&mut session, supporter, second_record);
    contact(&mut session);
    let record = record_of(&session);
    assert_detention_choice(&session, &record, supporter);

    // The detention begins the period after, and the member's ties go cold from that period.
    let began = last_watch + 2;
    let events = contact(&mut session);
    let record = record_of(&session);
    let [held] = record.held.as_slice() else {
        panic!("one detention in force: {:?}", record.held);
    };
    assert_eq!(held.detention.participant_id, supporter.to_bytes());
    assert_eq!(held.detention.from_period, began);
    let outcome = held.outcome_event.expect("the outcome is filed");
    assert!(events
        .events()
        .iter()
        .any(|event| event.event_id() == outcome && event.kind == EventKind::Outcome));
    assert_view_of_the_detention(&session, supporter, began);
    let cold = |session: &Session| {
        session
            .material()
            .organizer_state()
            .and_then(|state| state.organization.as_ref())
            .expect("the book")
            .cold
            .clone()
    };
    let row = ColdContacts {
        member: supporter,
        household,
        from_period: began,
    };
    assert_eq!(cold(&session), vec![row]);
    contact(&mut session);
    assert_eq!(cold(&session), vec![row], "cold in the second period");
    contact(&mut session);
    // City PD may hold the member again for an act still in its window, which closes their ties anew.
    assert!(
        !cold(&session).contains(&row),
        "after the third period this detention's ties are open again: {:?}",
        cold(&session)
    );
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one session walks the agitation, its publication, the capture and the file in causal order"
)]
fn city_pd_captures_a_published_agitation_as_a_case_that_documents_the_organizer_alone() {
    use babylon_practice_contract::{
        CityPdCaseSource, CityPdCaseStatus, OrganizerOutcome, PublicVenueRecordKind,
    };

    let foundation = fixture::national_foundation("national-city-pd-agitation");
    let pd = foundation
        .register
        .city_pd()
        .expect("the national campaign opens with City PD")
        .clone()
        .with_detention(TERMS);
    let register = without_doctrine(&foundation, &register_with(&foundation, pd));
    let mut session = fixture::controlled_session(foundation, register, None);
    let site = session
        .material()
        .organizer_config()
        .and_then(|config| config.agitation)
        .expect("the national campaign has agitation terms")
        .workplace_cell;

    // Period 1: the organizer agitates at the workplace's hex, and the venue publishes it.
    advance_ordering(&mut session, Some(OrganizerChoice::Agitate { site }));
    let register = session.material();
    let receipt = register
        .organizer_journal()
        .and_then(|journal| journal.latest())
        .expect("the period's entries")
        .receipts
        .iter()
        .find(|receipt| receipt.outcome == OrganizerOutcome::AgitationHeld)
        .expect("the agitation was held")
        .receipt_id;
    let published: Vec<_> = register
        .public_venue()
        .expect("venue")
        .records
        .iter()
        .filter(|record| record.period == 1)
        .collect();
    let [agitation] = published.as_slice() else {
        panic!("one record of period 1: {published:?}");
    };
    assert_eq!(
        agitation.kind,
        PublicVenueRecordKind::AgitationHeld {
            organizer_receipt_id: receipt,
            site,
        }
    );
    let roster = &register
        .organizer_state()
        .and_then(|state| state.organization.as_ref())
        .expect("the book")
        .roster;
    let organizer = roster.organizer().id;
    assert!(
        roster
            .members()
            .all(|member| member.named_by.contains(&receipt) == (member.id == organizer)),
        "an agitation names the organizer alone"
    );
    assert!(
        roster
            .members()
            .all(|member| !member.named_by.contains(&agitation.source_id)),
        "the venue's record of an agitation names no one by its own digest"
    );
    let pd = register.city_pd().expect("PD");
    assert!(
        pd.state
            .cases
            .iter()
            .all(|case| case.source_id != agitation.source_id),
        "City PD reads a record no earlier than the period after it"
    );
    assert_eq!(pd.detention.as_ref().expect("the record").records, vec![]);
    let agitation = (*agitation).clone();

    // Period 2: City PD's paid visit reads the venue and opens a case on the organization.
    advance_ordering(&mut session, None);
    let register = session.material();
    let pd = register.city_pd().expect("PD");
    let cases: Vec<_> = pd
        .state
        .cases
        .iter()
        .filter(|case| case.source_id == agitation.source_id)
        .collect();
    let [case] = cases.as_slice() else {
        panic!("one case on the agitation: {cases:?}");
    };
    assert_eq!(case.source_kind, CityPdCaseSource::ObservedOrganizerReceipt);
    assert_eq!(case.source_receipt_id, Some(receipt));
    assert_eq!(case.status, CityPdCaseStatus::Open);
    assert_eq!(case.subject_id, agitation.workplace_id);
    assert_eq!((case.observed_period, case.acquired_period), (1, 2));
    assert!(case.case_source_witness_id.is_some());
    let record = pd.detention.as_ref().expect("the record");
    assert_eq!(
        record.records,
        vec![DocumentedRecord {
            member: organizer,
            record: agitation.source_id,
            organization_id: roster_organization(register),
            acquired_period: 2,
        }],
        "the published receipt names the organizer, and the file has the record once"
    );
    assert!(
        record.watch.is_none() && record.pending.is_none(),
        "the organizer is never ranked, so City PD watches and detains no one"
    );

    // A second session of the same campaign reaches the same bytes.
    let replay = {
        let foundation = fixture::national_foundation("national-city-pd-agitation");
        let pd = foundation
            .register
            .city_pd()
            .expect("PD")
            .clone()
            .with_detention(TERMS);
        let register = without_doctrine(&foundation, &register_with(&foundation, pd));
        let mut session = fixture::controlled_session(foundation, register, None);
        advance_ordering(&mut session, Some(OrganizerChoice::Agitate { site }));
        advance_ordering(&mut session, None);
        session.material().canonical_bytes().to_vec()
    };
    assert_eq!(replay, session.material().canonical_bytes());
}

fn roster_organization(register: &MaterialWorldRegister) -> u64 {
    register
        .organizer_config()
        .expect("organizer")
        .controlled_actor_id
}

/// percy's ruling of PER-403: the player sees a node of the State's tree only once City PD has
/// used it on the organization where the organization can see it. A case is City PD's own file.
#[test]
fn the_root_is_dated_from_what_the_organization_saw_and_never_from_a_case_city_pd_keeps() {
    use crate::organizer_runtime::state_nodes;
    use babylon_practice_contract::CityPdCaseSource;

    let foundation = fixture::national_foundation("national-city-pd-seen");
    let pd = foundation
        .register
        .city_pd()
        .expect("the national campaign opens with City PD")
        .clone()
        .with_detention(TERMS);
    let register = without_doctrine(&foundation, &register_with(&foundation, pd));
    let mut session = fixture::controlled_session(foundation, register, None);
    let site = session
        .material()
        .organizer_config()
        .and_then(|config| config.agitation)
        .expect("the national campaign has agitation terms")
        .workplace_cell;
    advance_ordering(&mut session, Some(OrganizerChoice::Agitate { site }));
    advance_ordering(&mut session, None);
    let register = session.material();
    let config = register.organizer_config().expect("organizer");
    let pd = register.city_pd().expect("PD");
    assert!(
        pd.state.cases.iter().any(|case| {
            case.source_kind == CityPdCaseSource::ObservedOrganizerReceipt
                && case.acquired_period == 2
        }),
        "City PD opened a case from the agitation it observed"
    );
    assert_eq!(
        state_nodes::first_seen(config, pd, None),
        Some(2),
        "the venue published City PD's visit of period 2 to the organization"
    );

    // The same file with no visit the organization saw: the case alone names nothing.
    let mut unseen = pd.clone();
    for attempt in &mut unseen.attempts {
        attempt.receipt.player_witness_evidence_id = None;
    }
    assert_eq!(state_nodes::first_seen(config, &unseen, None), None);
    assert_eq!(
        state_nodes::first_seen(config, &unseen, Some(7)),
        Some(7),
        "a detention of a member is in the organization's own record"
    );
    assert_eq!(
        state_nodes::first_seen(config, pd, Some(7)),
        Some(2),
        "the earlier of the two"
    );
}

/// The national opening's City PD with four members on file, best documented first: the members
/// of households 5, 3, 7 and 9; and the State's tree holding every node up to federal charges.
fn three_force_city_pd(foundation: &MaterialRuntimeFoundation) -> CityPdRegister {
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
    record.file = [(5_u8, 3_u8), (3, 2), (7, 1), (9, 1)]
        .into_iter()
        .flat_map(|(household, leads)| (0..leads).map(move |lead| (household, lead)))
        .map(|(household, lead)| DocumentedLead {
            lead: DocumentableLead {
                member: member(foundation, household),
                kind: LiberalActKind::ActedWithoutDecision,
                evidence: [household * 10 + lead; 32],
            },
            organization_id: organization,
            acquired_period: 0,
        })
        .collect();
    record.file.sort_by_key(|row| row.lead);
    let catalog = babylon_practice_contract::state_tree_catalog();
    let tree = pd
        .state_tree
        .as_mut()
        .expect("the national campaign plays the State's tree");
    for slug in [
        DETAIN_KNOWN_ORGANIZERS,
        WATCH_THE_WORKPLACE,
        INFORMANT,
        FUSION_CENTER,
        FEDERAL_CHARGES,
    ] {
        tree.holding = babylon_practice_contract::adopt(
            &catalog,
            &tree.holding,
            &TreeNodeId::new(slug).expect("an authored slug"),
            EventCost {
                hours: 1_000,
                money_micros: 1_000_000_000_000,
            },
        )
        .expect("the node is next in line");
    }
    pd
}

/// The node identity of the authored `slug`.
fn node_identity(slug: &str) -> [u8; 32] {
    babylon_practice_contract::state_tree_catalog()
        .get(&TreeNodeId::new(slug).expect("an authored slug"))
        .expect("the node is in the catalog")
        .identity()
}

/// The detention act `actor` filed under the node `slug` in `events`, its outcome and the kind
/// of the decision it names.
fn force_act<'events>(
    events: &'events PeriodEvents,
    actor: u64,
    slug: &str,
) -> (&'events CausalEvent, &'events CausalEvent, DecisionKind) {
    let act = events
        .events()
        .iter()
        .find(|event| {
            event.kind == EventKind::Act
                && event.actor == Some(EventActor::StateApparatus(actor))
                && event.practice == Some(EventPractice::TreeNode(node_identity(slug)))
        })
        .expect("the force's detention act");
    let outcome = events
        .events()
        .iter()
        .find(|event| event.causes == [EventCause::Event(act.event_id())])
        .expect("its outcome");
    let [EventCause::Decision(digest)] = act.causes.as_slice() else {
        panic!("one decision cause");
    };
    let kind = events
        .decisions()
        .iter()
        .find(|decision| decision.digest == *digest)
        .expect("the decision's body")
        .kind;
    (act, outcome, kind)
}

/// Each force's act of period 2, filed under the node that opened it with its outcome and its
/// decision's kind, and the held row that keeps the outcome. `actors` are City PD's, the state
/// force's and the federal force's.
fn assert_each_force_filed_its_act(
    events: &PeriodEvents,
    record: &CityPdDetentionRecord,
    actors: [u64; 3],
) {
    let [pd_actor, state_actor, federal_actor] = actors;
    for (actor, slug, kind, prefix) in [
        (
            pd_actor,
            DETAIN_KNOWN_ORGANIZERS,
            DecisionKind::CityPdDecision,
            "city-pd/detained/",
        ),
        (
            state_actor,
            FUSION_CENTER,
            DecisionKind::ForceDecision,
            "state-force/detained/",
        ),
        (
            federal_actor,
            FEDERAL_CHARGES,
            DecisionKind::ForceDecision,
            "federal-force/detained/",
        ),
    ] {
        let (act, outcome, decided) = force_act(events, actor, slug);
        assert_eq!(act.period, 2);
        assert_eq!(decided, kind);
        assert!(
            outcome.writes[0].starts_with(prefix),
            "{:?}",
            outcome.writes
        );
        let row = record
            .held
            .iter()
            .find(|row| row.outcome_event == Some(outcome.event_id()))
            .expect("the held row keeps its own outcome");
        assert_eq!(row.detention.from_period, 2);
    }
}

#[test]
fn three_forces_detain_in_one_close_file_their_events_and_the_register_reopens() {
    let foundation = fixture::national_foundation("national-three-forces");
    let forces = foundation.forces;
    let state = forces
        .state_police
        .expect("the national campaign carries the state force");
    let federal = forces
        .federal
        .expect("the national campaign carries the federal force");
    let pd_actor = foundation.register.city_pd().expect("PD").config.actor_id;
    let [best, second, third] =
        [5, 3, 7].map(|household| member(&foundation, household).to_bytes());
    let register = register_with(&foundation, three_force_city_pd(&foundation));
    let catalog = foundation.catalog.clone();
    let mut session = fixture::controlled_session(foundation, register, None)
        .with_forces(forces)
        .expect("the session carries the forces");

    // Period 1: no member yields, so each force takes the next member at the same close.
    advance(&mut session);
    let record = session
        .material()
        .city_pd()
        .and_then(|pd| pd.detention.clone())
        .expect("the record");
    let target = |pending: &PendingDetention| {
        let CityPdDecision::Detain(intent) = &pending.decision.decision else {
            panic!("a detention decision");
        };
        (pending.decision.actor_id, intent.target_member_id)
    };
    assert_eq!(record.pending.as_ref().map(target), Some((pd_actor, third)));
    assert_eq!(
        record
            .forces
            .iter()
            .map(|row| (row.force, row.pending.as_ref().map(target)))
            .collect::<Vec<_>>(),
        vec![
            (ForceKind::StatePolice, Some((state.actor_id, second))),
            (ForceKind::Federal, Some((federal.actor_id, best))),
        ]
    );

    // Period 2: the three detentions begin, each an act by its own force.
    let events = advance(&mut session);
    let record = session
        .material()
        .city_pd()
        .and_then(|pd| pd.detention.clone())
        .expect("the record");
    let mut held: Vec<_> = record
        .held
        .iter()
        .map(|row| (row.detention.participant_id, row.detention.force_kind()))
        .collect();
    held.sort_unstable();
    let mut expected = vec![
        (best, ForceKind::Federal),
        (second, ForceKind::StatePolice),
        (third, ForceKind::CityPd),
    ];
    expected.sort_unstable();
    assert_eq!(held, expected);
    assert_each_force_filed_its_act(
        &events,
        &record,
        [pd_actor, state.actor_id, federal.actor_id],
    );

    // The stored game with state and federal detentions in force reopens to the same value.
    let register = session.material();
    let reopened = MaterialWorldRegister::decode_external_with_resolver(
        &catalog,
        register.canonical_bytes().to_vec(),
        session.graph_session().stable_resolver(),
    )
    .expect("the register reads back");
    assert_eq!(&reopened, register);

    assert_view_of_three_forces(&session, [best, second, third]);

    // The organization's next meeting runs with a federal detainee on its agenda, and the
    // view still names each force.
    advance(&mut session);
    assert_eq!(
        organizer_view(&session)
            .state_nodes_used
            .iter()
            .map(|used| used.node.as_str().to_owned())
            .collect::<Vec<_>>(),
        [
            OBSERVE_PUBLIC_ACTIVITY,
            DETAIN_KNOWN_ORGANIZERS,
            FUSION_CENTER,
            FEDERAL_CHARGES
        ]
    );
}

/// The view in period 2, in which the federal force holds `best`, the state force `second` and
/// City PD `third`: each notice names its force and its node, the federal one says no support
/// can be paid, and the view names each force's node from its own detention, in the tree's order.
fn assert_view_of_three_forces(session: &Session, [best, second, third]: [[u8; 32]; 3]) {
    let view = organizer_view(session);
    let notices = &view.meeting.as_ref().expect("the book").detentions;
    let mut shown: Vec<_> = notices
        .iter()
        .map(|notice| {
            (
                notice.member.to_bytes(),
                notice.force_kind(),
                notice.node(),
                notice.no_support,
            )
        })
        .collect();
    shown.sort_unstable_by_key(|row| row.1);
    assert_eq!(
        shown,
        vec![
            (third, ForceKind::CityPd, DETAIN_KNOWN_ORGANIZERS, None),
            (second, ForceKind::StatePolice, FUSION_CENTER, None),
            (
                best,
                ForceKind::Federal,
                FEDERAL_CHARGES,
                Some(DetentionSupportBar::FederalDetention)
            ),
        ]
    );
    assert!(
        notices
            .iter()
            .filter(|notice| notice.force_kind() == ForceKind::Federal)
            .all(|notice| notice.support_micros == 0),
        "no support is priced for a federal detention"
    );
    let node = |slug: &str| TreeNodeId::new(slug).expect("an authored slug");
    assert_eq!(
        view.state_nodes_used[1..],
        [DETAIN_KNOWN_ORGANIZERS, FUSION_CENTER, FEDERAL_CHARGES].map(|slug| {
            OrganizerStateNodeUse {
                node: node(slug),
                first_period: 2,
            }
        }),
        "each force's node, dated from its own detention"
    );
    assert_eq!(view.state_nodes_used[0].node, node(OBSERVE_PUBLIC_ACTIVITY));
}

#[test]
fn the_view_names_the_nodes_in_the_trees_order_with_the_watch_before_the_fusion_center() {
    use crate::organizer_runtime::state_nodes;

    let used = |slug: &str, first_period| OrganizerStateNodeUse {
        node: TreeNodeId::new(slug).expect("an authored slug"),
        first_period,
    };
    // As the view is gathered: the forces' detention nodes, then the root and the watch.
    let mut gathered = vec![
        used(DETAIN_KNOWN_ORGANIZERS, 4),
        used(FUSION_CENTER, 9),
        used(FEDERAL_CHARGES, 12),
        used(OBSERVE_PUBLIC_ACTIVITY, 2),
        used(WATCH_THE_WORKPLACE, 6),
    ];
    state_nodes::in_tree_order(&mut gathered);
    assert_eq!(
        gathered,
        vec![
            used(OBSERVE_PUBLIC_ACTIVITY, 2),
            used(DETAIN_KNOWN_ORGANIZERS, 4),
            used(WATCH_THE_WORKPLACE, 6),
            used(FUSION_CENTER, 9),
            used(FEDERAL_CHARGES, 12),
        ]
    );
    // A campaign City PD alone acts in keeps the order it had.
    let mut city_pd_only = vec![
        used(DETAIN_KNOWN_ORGANIZERS, 4),
        used(OBSERVE_PUBLIC_ACTIVITY, 2),
        used(WATCH_THE_WORKPLACE, 6),
    ];
    state_nodes::in_tree_order(&mut city_pd_only);
    assert_eq!(
        city_pd_only,
        vec![
            used(OBSERVE_PUBLIC_ACTIVITY, 2),
            used(DETAIN_KNOWN_ORGANIZERS, 4),
            used(WATCH_THE_WORKPLACE, 6),
        ]
    );
}

#[test]
fn an_opening_register_with_state_and_federal_detentions_in_force_is_stored() {
    let foundation = fixture::national_foundation("national-three-forces-opening");
    let organization = foundation
        .register
        .organizer_config()
        .expect("organizer")
        .controlled_actor_id;
    let mut pd = three_force_city_pd(&foundation);
    let held = |household: u8, force: Option<ForceKind>, drawn: u64| HeldDetention {
        detention: Detention {
            participant_id: member(&foundation, household).to_bytes(),
            organization_id: organization,
            from_period: 0,
            periods: babylon_practice_contract::exact_length(
                force.map_or(
                    DETENTION_LONGEST_PERIODS,
                    ForceKind::longest_detention_periods,
                ),
                drawn,
            )
            .expect("an accepted draw"),
            supported_at: None,
            force,
        },
        drawn,
        outcome_event: None,
    };
    let mut rows = vec![
        held(5, Some(ForceKind::Federal), 10),
        held(3, Some(ForceKind::StatePolice), 1),
    ];
    rows.sort_by_key(|row| row.detention.participant_id);
    pd.detention.as_mut().expect("record").held = rows.clone();
    let register = register_with(&foundation, pd);
    let reopened = MaterialWorldRegister::decode_external_with_resolver(
        &foundation.catalog,
        register.canonical_bytes().to_vec(),
        foundation.graph.stable_resolver(),
    )
    .expect("the register with the forces' detentions reads back");
    assert_eq!(reopened, register);
    assert_eq!(
        reopened
            .city_pd()
            .and_then(|pd| pd.detention.as_ref())
            .expect("record")
            .held,
        rows
    );
    OpeningRegister::from_opening(&register)
        .expect("the state store accepts City PD's frame with the forces' detentions");
}

/// A campaign whose first period publishes nothing: City PD's first paid visit finds nothing new,
/// so the opening case stays open, City PD returns the next period, and it documents the agitation
/// the organizer holds after that first visit.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one session walks the quiet period, the empty visit, the agitation and the return in causal order"
)]
fn city_pd_returns_after_a_visit_that_found_nothing_and_documents_the_later_agitation() {
    use babylon_material_circuit::AgencyAttendanceOutcome;
    use babylon_practice_contract::{
        CityPdCaseSource, CityPdCaseStatus, CityPdOutcome, OrganizerOutcome, PublicVenueRecordKind,
    };

    let foundation = fixture::national_foundation("national-city-pd-revisit");
    let pd = foundation
        .register
        .city_pd()
        .expect("the national campaign opens with City PD")
        .clone()
        .with_detention(TERMS);
    let opening_case = {
        let [case] = pd.state.cases.as_slice() else {
            panic!("the campaign opens with one case: {:?}", pd.state.cases);
        };
        case.case_id
    };
    let register = without_doctrine(&foundation, &register_with(&foundation, pd));
    let mut session = fixture::controlled_session(foundation, register, None);
    let site = session
        .material()
        .organizer_config()
        .and_then(|config| config.agitation)
        .expect("the national campaign has agitation terms")
        .workplace_cell;

    // Period 1: the organizer orders nothing, and the venue publishes nothing of the organizer's.
    advance_ordering(&mut session, None);
    assert!(
        !session
            .material()
            .public_venue()
            .expect("venue")
            .records
            .iter()
            .any(|record| matches!(
                record.kind,
                PublicVenueRecordKind::ContactCompleted { .. }
                    | PublicVenueRecordKind::AgitationHeld { .. }
            )),
        "the first period publishes nothing a visit could document"
    );

    // Period 2: City PD's paid visit finds nothing new, and the organizer agitates.
    advance_ordering(&mut session, Some(OrganizerChoice::Agitate { site }));
    let register = session.material();
    let pd = register.city_pd().expect("PD");
    let [visit] = pd.attempts.as_slice() else {
        panic!("one visit by period 2: {:?}", pd.attempts);
    };
    assert_eq!(visit.funding.outcome, AgencyAttendanceOutcome::Paid);
    assert_eq!(visit.receipt.outcome, CityPdOutcome::Completed);
    assert_eq!(visit.receipt.case_id, opening_case);
    assert_eq!(visit.receipt.acquired_public_fact_ids, [] as [[u8; 32]; 0]);
    assert!(
        pd.state
            .cases
            .iter()
            .any(|case| case.case_id == opening_case && case.status == CityPdCaseStatus::Open),
        "a visit that documents nothing new leaves its case open"
    );
    let CityPdDecision::Selected(intent) = &pd
        .state
        .last_decision
        .as_ref()
        .expect("the decision for period 3")
        .decision
    else {
        panic!("City PD returns to the case it still holds open");
    };
    assert_eq!((intent.case_id, intent.resolve_period), (opening_case, 3));
    let receipt = register
        .organizer_journal()
        .and_then(|journal| journal.latest())
        .expect("the period's entries")
        .receipts
        .iter()
        .find(|receipt| receipt.outcome == OrganizerOutcome::AgitationHeld)
        .expect("the agitation was held")
        .receipt_id;
    let agitation = register
        .public_venue()
        .expect("venue")
        .records
        .iter()
        .find(|record| {
            record.period == 2 && matches!(record.kind, PublicVenueRecordKind::AgitationHeld { .. })
        })
        .expect("the venue publishes the agitation of period 2")
        .source_id;

    // Period 3: City PD returns, documents the agitation, and closes the case that found it.
    advance_ordering(&mut session, None);
    let register = session.material();
    let pd = register.city_pd().expect("PD");
    let [_, revisit] = pd.attempts.as_slice() else {
        panic!("a second visit in period 3: {:?}", pd.attempts);
    };
    assert_eq!(revisit.receipt.outcome, CityPdOutcome::Completed);
    assert_eq!(
        (revisit.receipt.case_id, revisit.receipt.resolve_period),
        (opening_case, 3)
    );
    assert_eq!(revisit.receipt.acquired_public_fact_ids, [agitation]);
    let status = |case_id| {
        pd.state
            .cases
            .iter()
            .find(|case| case.case_id == case_id)
            .map(|case| case.status.clone())
    };
    assert_eq!(
        status(opening_case),
        Some(CityPdCaseStatus::Closed),
        "the visit that documented the agitation closes its case"
    );
    let case = pd
        .state
        .cases
        .iter()
        .find(|case| case.source_id == agitation)
        .expect("a case on the agitation");
    assert_eq!(pd.state.cases.len(), 2, "{:?}", pd.state.cases);
    assert_eq!(case.status, CityPdCaseStatus::Open);
    assert_eq!(case.source_kind, CityPdCaseSource::ObservedOrganizerReceipt);
    assert_eq!(case.source_receipt_id, Some(receipt));
    assert_eq!((case.observed_period, case.acquired_period), (2, 3));
    let organizer = register
        .organizer_state()
        .and_then(|state| state.organization.as_ref())
        .expect("the book")
        .roster
        .organizer()
        .id;
    assert_eq!(
        pd.detention.as_ref().expect("the record").records,
        vec![DocumentedRecord {
            member: organizer,
            record: agitation,
            organization_id: roster_organization(register),
            acquired_period: 3,
        }],
        "City PD's file names the organizer from the agitation it documented"
    );
}
