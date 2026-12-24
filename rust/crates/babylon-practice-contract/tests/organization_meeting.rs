//! Behavior contract for liberal acts and the monthly meeting that answers them (PER-401).

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    ActionMandate, AgendaItem, AgendaItemKey, AssignedWorkObservation, CausalEvent, EventActor,
    EventCause, EventCost, EventId, EventKind, EventLog, EventTarget, GridCell, LiberalAct,
    LiberalActDetail, LiberalActKind, MeetingChoice, MeetingError, MeetingObservations,
    MeetingSitting, MeetingTerms, MemberRole, NodeTag, OrganizationMember, OrganizationMemberId,
    OrganizationRoster, OrganizingActionObservation, PublicRecordObservation, PublicRecordSource,
    SlideRecord,
};

const ORGANIZATION: u64 = 101;
const CAP: u64 = 16;
const PERIOD: u64 = 4;
const STRUGGLE_HOURS: u64 = 3;
const SPLIT_THRESHOLD: u32 = 2;
const DECISION: [u8; 32] = [0xd0; 32];

fn household(byte: u8) -> [u8; 32] {
    [byte; 32]
}

fn member_id(byte: u8) -> OrganizationMemberId {
    OrganizationMemberId::derive(ORGANIZATION, household(byte))
}

fn roster() -> OrganizationRoster {
    let rows = [
        OrganizationMember::new(ORGANIZATION, household(1), 0, MemberRole::Organizer, 8),
        OrganizationMember::new(ORGANIZATION, household(2), 0, MemberRole::Cadre, 4),
        OrganizationMember::new(ORGANIZATION, household(3), 0, MemberRole::Supporter, 2),
    ];
    OrganizationRoster::new(
        ORGANIZATION,
        CAP,
        rows.iter().map(|row| (row.id, row.clone())).collect(),
    )
    .expect("one organizer, distinct households and hours under the cap form a roster")
}

fn tags(slugs: &[&str]) -> BTreeSet<NodeTag> {
    slugs
        .iter()
        .map(|slug| NodeTag::new(slug).expect("the doctrine tags are slugs"))
        .collect()
}

fn all_tags() -> BTreeSet<NodeTag> {
    tags(&["closed-cells", "meeting-binds-members"])
}

/// An evidence act the tick would have recorded for a receipt or record.
fn evidence_event(ordinal: u32) -> CausalEvent {
    CausalEvent {
        kind: EventKind::Act,
        actor: Some(EventActor::Organization(ORGANIZATION)),
        cell: None,
        practice: None,
        target: Some(EventTarget::Actor(EventActor::Organization(ORGANIZATION))),
        site: None,
        causes: vec![EventCause::Decision([0xe0; 32])],
        draws: Vec::new(),
        writes: vec!["evidence".to_owned()],
        cost: EventCost::default(),
        period: PERIOD,
        ordinal,
    }
}

fn evidence_id(ordinal: u32) -> EventId {
    evidence_event(ordinal).event_id()
}

fn shortfall(byte: u8, assigned: u64, delivered: u64, ordinal: u32) -> AssignedWorkObservation {
    AssignedWorkObservation {
        member: member_id(byte),
        commitment: [0x10 + byte; 32],
        assigned_hours: assigned,
        delivery: [0x20 + byte; 32],
        delivered_hours: delivered,
        delivery_event: evidence_id(ordinal),
    }
}

fn loose_record(byte: u8, source: PublicRecordSource, ordinal: u32) -> PublicRecordObservation {
    PublicRecordObservation {
        member: member_id(byte),
        record: [0x30 + byte; 32],
        source,
        record_event: evidence_id(ordinal),
    }
}

fn action(byte: u8, mandate: ActionMandate, ordinal: u32) -> OrganizingActionObservation {
    OrganizingActionObservation {
        member: member_id(byte),
        receipt: [0x40 + byte; 32],
        mandate,
        receipt_event: evidence_id(ordinal),
    }
}

/// One act of each kind, for members 2 (skip, loose talk) and 3 (unmandated action).
fn three_kinds() -> MeetingObservations {
    MeetingObservations {
        assigned_work: vec![shortfall(2, 4, 1, 0)],
        public_records: vec![loose_record(2, PublicRecordSource::ContactConversation, 1)],
        organizing_actions: vec![action(3, ActionMandate::Unmandated, 2)],
    }
}

fn recognize(observations: &MeetingObservations, doctrine: &BTreeSet<NodeTag>) -> Vec<LiberalAct> {
    practice_contract::recognize_liberal_acts(&roster(), observations, doctrine, PERIOD)
        .expect("well-formed observations are recognized")
}

fn agenda(acts: &[LiberalAct]) -> Vec<AgendaItem> {
    practice_contract::record_liberal_acts(acts, 3)
        .expect("acts of one period are recorded")
        .agenda()
        .to_vec()
}

fn terms() -> MeetingTerms {
    MeetingTerms {
        struggle_hours_per_item: STRUGGLE_HOURS,
        split_threshold: SPLIT_THRESHOLD,
    }
}

fn sitting(available: u64) -> MeetingSitting {
    MeetingSitting {
        period: PERIOD + 1,
        first_ordinal: 0,
        decision_digest: DECISION,
        available_organizer_hours: available,
    }
}

fn choose_all(
    items: &[AgendaItem],
    choice: MeetingChoice,
) -> BTreeMap<AgendaItemKey, MeetingChoice> {
    items.iter().map(|item| (item.key(), choice)).collect()
}

// --- Recognition ---------------------------------------------------------------------------

#[test]
fn a_delivery_short_of_assigned_hours_is_skipped_work() {
    let observations = MeetingObservations {
        assigned_work: vec![shortfall(2, 4, 1, 0)],
        ..MeetingObservations::default()
    };
    let acts = recognize(&observations, &BTreeSet::new());
    assert_eq!(
        acts.len(),
        1,
        "one shortfall is one act, whatever the doctrine"
    );
    let act = &acts[0];
    assert_eq!(act.member(), member_id(2));
    assert_eq!(act.kind(), LiberalActKind::SkippedAssignedWork);
    assert_eq!(
        act.evidence(),
        [0x12; 32],
        "the broken commitment is the evidence"
    );
    assert_eq!(act.evidence_event(), evidence_id(0));
    assert_eq!(act.period(), PERIOD);
    assert_eq!(
        *act.detail(),
        LiberalActDetail::SkippedAssignedWork {
            commitment: [0x12; 32],
            delivery: [0x22; 32],
            assigned_hours: 4,
            delivered_hours: 1,
        },
        "the act records assigned, delivered and both digests"
    );
}

#[test]
fn delivering_the_assigned_hours_or_more_is_no_act() {
    let observations = MeetingObservations {
        assigned_work: vec![shortfall(2, 4, 4, 0), shortfall(3, 2, 5, 1)],
        ..MeetingObservations::default()
    };
    assert!(
        recognize(&observations, &all_tags()).is_empty(),
        "only a shortfall is skipped work"
    );
}

#[test]
fn loose_talk_needs_closed_cells_and_a_contact_conversation() {
    let contact = MeetingObservations {
        public_records: vec![loose_record(2, PublicRecordSource::ContactConversation, 0)],
        ..MeetingObservations::default()
    };
    let acts = recognize(&contact, &tags(&["closed-cells"]));
    assert_eq!(acts.len(), 1);
    assert_eq!(acts[0].kind(), LiberalActKind::LooseTalk);
    assert_eq!(acts[0].evidence(), [0x32; 32]);
    assert_eq!(
        *acts[0].detail(),
        LiberalActDetail::LooseTalk { record: [0x32; 32] }
    );

    assert!(
        recognize(&contact, &tags(&["meeting-binds-members"])).is_empty(),
        "without closed cells a named public record is ordinary public organizing"
    );
    let public = MeetingObservations {
        public_records: vec![loose_record(2, PublicRecordSource::PublicOrganizing, 0)],
        ..MeetingObservations::default()
    };
    assert!(
        recognize(&public, &all_tags()).is_empty(),
        "a record of public organizing is not loose talk even under closed cells"
    );
}

#[test]
fn acting_without_decision_needs_binding_meetings_and_no_mandate() {
    let unmandated = MeetingObservations {
        organizing_actions: vec![action(3, ActionMandate::Unmandated, 0)],
        ..MeetingObservations::default()
    };
    let acts = recognize(&unmandated, &tags(&["meeting-binds-members"]));
    assert_eq!(acts.len(), 1);
    assert_eq!(acts[0].kind(), LiberalActKind::ActedWithoutDecision);
    assert_eq!(acts[0].evidence(), [0x43; 32]);
    assert!(
        recognize(&unmandated, &tags(&["closed-cells"])).is_empty(),
        "without binding meetings there is no decision to act without"
    );

    let mandated = MeetingObservations {
        organizing_actions: vec![
            action(2, ActionMandate::MeetingDecision([0x51; 32]), 0),
            action(3, ActionMandate::AcceptedCommitment([0x52; 32]), 1),
        ],
        ..MeetingObservations::default()
    };
    assert!(
        recognize(&mandated, &all_tags()).is_empty(),
        "an action a decision or an accepted commitment named is not liberal"
    );
}

#[test]
fn recognition_orders_by_member_then_kind_then_evidence_and_ignores_non_members() {
    let mut forward = three_kinds();
    forward.assigned_work.push(shortfall(9, 4, 0, 3));
    forward
        .public_records
        .push(loose_record(9, PublicRecordSource::ContactConversation, 4));
    forward
        .organizing_actions
        .push(action(2, ActionMandate::Unmandated, 5));
    let mut reversed = forward.clone();
    reversed.assigned_work.reverse();
    reversed.public_records.reverse();
    reversed.organizing_actions.reverse();

    let acts = recognize(&forward, &all_tags());
    assert_eq!(
        acts,
        recognize(&reversed, &all_tags()),
        "input order does not change the result"
    );
    assert!(
        acts.iter().all(|act| act.member() != member_id(9)),
        "a household not on the roster is ignored"
    );
    let keys: Vec<AgendaItemKey> = acts.iter().map(LiberalAct::key).collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted, "acts come in (member, kind, evidence) order");
    assert_eq!(
        acts.len(),
        4,
        "three kinds plus member 2's unmandated action"
    );
}

#[test]
fn recognition_refuses_zero_digests_and_repeated_evidence() {
    let mut zero = three_kinds();
    zero.public_records[0].record = [0; 32];
    assert_eq!(
        practice_contract::recognize_liberal_acts(&roster(), &zero, &all_tags(), PERIOD),
        Err(MeetingError::ZeroEvidence)
    );
    let mut repeated = three_kinds();
    repeated.assigned_work.push(shortfall(2, 6, 2, 7));
    assert_eq!(
        practice_contract::recognize_liberal_acts(&roster(), &repeated, &all_tags(), PERIOD),
        Err(MeetingError::DuplicateEvidence),
        "two observations of one commitment cannot both be acts"
    );
}

#[test]
fn rule_texts_state_the_rules() {
    assert!(LiberalActKind::LooseTalk
        .rule_text()
        .contains("closed cells"));
    assert!(LiberalActKind::ActedWithoutDecision
        .rule_text()
        .contains("binding meetings"));
    assert!(LiberalActKind::SkippedAssignedWork
        .rule_text()
        .contains("no public trace"));
    assert!(MeetingChoice::Struggle
        .consequence_text()
        .contains("organizer"));
    assert!(MeetingChoice::LetSlide
        .consequence_text()
        .contains("City PD"));
}

// --- Agenda ----------------------------------------------------------------------------------

#[test]
fn each_act_is_an_outcome_and_an_agenda_item_of_the_next_period() {
    let acts = recognize(&three_kinds(), &all_tags());
    let record =
        practice_contract::record_liberal_acts(&acts, 3).expect("acts of one period are recorded");
    assert_eq!(record.events().len(), acts.len());
    assert_eq!(record.agenda().len(), acts.len());
    for ((event, item), act) in record.events().iter().zip(record.agenda()).zip(&acts) {
        assert_eq!(event.kind, EventKind::Outcome);
        assert_eq!(event.actor, None);
        assert_eq!(event.writes, vec!["liberal_act".to_owned()]);
        assert_eq!(event.causes, vec![EventCause::Event(act.evidence_event())]);
        assert_eq!(event.period, PERIOD, "the act closes in its own period");
        assert_eq!(item.act(), act);
        assert_eq!(item.act_event(), event.event_id());
        assert_eq!(
            item.raised_period(),
            PERIOD + 1,
            "raised at the next meeting"
        );
    }
    let ordinals: Vec<u32> = record.events().iter().map(|event| event.ordinal).collect();
    assert_eq!(ordinals, vec![3, 4, 5]);
}

#[test]
fn recording_refuses_mixed_periods_and_ordinal_overflow() {
    let acts = recognize(&three_kinds(), &all_tags());
    let later = practice_contract::recognize_liberal_acts(
        &roster(),
        &MeetingObservations {
            assigned_work: vec![shortfall(3, 4, 0, 9)],
            ..MeetingObservations::default()
        },
        &BTreeSet::new(),
        PERIOD + 1,
    )
    .expect("one shortfall is recognized");
    let mixed: Vec<LiberalAct> = acts.iter().chain(&later).cloned().collect();
    assert_eq!(
        practice_contract::record_liberal_acts(&mixed, 0).err(),
        Some(MeetingError::MixedPeriods)
    );
    assert_eq!(
        practice_contract::record_liberal_acts(&acts, u32::MAX - 1).err(),
        Some(MeetingError::Arithmetic)
    );
}

// --- Meeting ---------------------------------------------------------------------------------

#[test]
fn every_item_needs_exactly_one_choice() {
    let items = agenda(&recognize(&three_kinds(), &all_tags()));
    let mut missing = choose_all(&items, MeetingChoice::LetSlide);
    missing.remove(&items[1].key());
    assert_eq!(
        practice_contract::hold_meeting(
            &roster(),
            &items,
            &missing,
            terms(),
            &SlideRecord::new(),
            &sitting(99)
        )
        .err(),
        Some(MeetingError::MissingChoice)
    );
    let mut extra = choose_all(&items, MeetingChoice::LetSlide);
    extra.insert(
        AgendaItemKey {
            member: member_id(3),
            kind: LiberalActKind::LooseTalk,
            evidence: [0x77; 32],
        },
        MeetingChoice::Struggle,
    );
    assert_eq!(
        practice_contract::hold_meeting(
            &roster(),
            &items,
            &extra,
            terms(),
            &SlideRecord::new(),
            &sitting(99)
        )
        .err(),
        Some(MeetingError::ExtraChoice)
    );
}

#[test]
fn struggle_beyond_the_organizer_hours_is_refused() {
    let items = agenda(&recognize(&three_kinds(), &all_tags()));
    let all_struggle = choose_all(&items, MeetingChoice::Struggle);
    let needed = STRUGGLE_HOURS * 3;
    assert_eq!(
        practice_contract::hold_meeting(
            &roster(),
            &items,
            &all_struggle,
            terms(),
            &SlideRecord::new(),
            &sitting(needed - 1)
        )
        .err(),
        Some(MeetingError::Unaffordable {
            needed,
            available: needed - 1
        }),
        "the player must let some slide"
    );
    let resolution = practice_contract::hold_meeting(
        &roster(),
        &items,
        &all_struggle,
        terms(),
        &SlideRecord::new(),
        &sitting(needed),
    )
    .expect("exactly the available hours are affordable");
    assert_eq!(resolution.hours_spent, needed);
    assert!(resolution.leads.is_empty(), "struggle leaves no lead");
    assert_eq!(
        resolution.split_pressures.len(),
        0,
        "struggle adds no slide, so no split pressure"
    );
    assert_eq!(resolution.slide_record, SlideRecord::new());
}

#[test]
fn a_meeting_refuses_items_not_due_or_of_non_members_and_zero_terms() {
    let items = agenda(&recognize(&three_kinds(), &all_tags()));
    let choices = choose_all(&items, MeetingChoice::LetSlide);
    let mut early = sitting(0);
    early.period = PERIOD;
    assert_eq!(
        practice_contract::hold_meeting(
            &roster(),
            &items,
            &choices,
            terms(),
            &SlideRecord::new(),
            &early
        )
        .err(),
        Some(MeetingError::ItemNotDue)
    );
    let smaller = roster()
        .without_member(member_id(3))
        .expect("a cadre or supporter can leave");
    assert_eq!(
        practice_contract::hold_meeting(
            &smaller,
            &items,
            &choices,
            terms(),
            &SlideRecord::new(),
            &sitting(0)
        )
        .err(),
        Some(MeetingError::UnknownMember)
    );
    let doubled: Vec<AgendaItem> = items.iter().chain(&items).cloned().collect();
    assert_eq!(
        practice_contract::hold_meeting(
            &roster(),
            &doubled,
            &choices,
            terms(),
            &SlideRecord::new(),
            &sitting(0)
        )
        .err(),
        Some(MeetingError::DuplicateItem)
    );
    let mut free = terms();
    free.struggle_hours_per_item = 0;
    assert_eq!(
        practice_contract::hold_meeting(
            &roster(),
            &items,
            &choices,
            free,
            &SlideRecord::new(),
            &sitting(0)
        )
        .err(),
        Some(MeetingError::ZeroStruggleHours)
    );
    let mut never = terms();
    never.split_threshold = 0;
    assert_eq!(
        practice_contract::hold_meeting(
            &roster(),
            &items,
            &choices,
            never,
            &SlideRecord::new(),
            &sitting(0)
        )
        .err(),
        Some(MeetingError::ZeroSplitThreshold)
    );
    let mut undecided = sitting(0);
    undecided.decision_digest = [0; 32];
    assert_eq!(
        practice_contract::hold_meeting(
            &roster(),
            &items,
            &choices,
            terms(),
            &SlideRecord::new(),
            &undecided
        )
        .err(),
        Some(MeetingError::ZeroDecision)
    );
}

#[test]
fn letting_slide_leaves_leads_only_for_public_traces() {
    let acts = recognize(&three_kinds(), &all_tags());
    let items = agenda(&acts);
    let resolution = practice_contract::hold_meeting(
        &roster(),
        &items,
        &choose_all(&items, MeetingChoice::LetSlide),
        terms(),
        &SlideRecord::new(),
        &sitting(0),
    )
    .expect("letting slide costs nothing");
    assert_eq!(resolution.hours_spent, 0);
    let mut lead_kinds: Vec<LiberalActKind> =
        resolution.leads.iter().map(|lead| lead.kind).collect();
    lead_kinds.sort();
    assert_eq!(
        lead_kinds,
        vec![
            LiberalActKind::LooseTalk,
            LiberalActKind::ActedWithoutDecision
        ],
        "skipped work leaves no public trace, so no lead"
    );
    for lead in &resolution.leads {
        let act = acts
            .iter()
            .find(|act| act.kind() == lead.kind)
            .expect("each lead comes from a slid act");
        assert_eq!(lead.member, act.member());
        assert_eq!(lead.evidence, act.evidence());
    }
    assert_eq!(resolution.slide_record.slides(member_id(2)), 2);
    assert_eq!(resolution.slide_record.slides(member_id(3)), 1);
}

#[test]
fn split_pressure_is_named_when_slides_reach_the_threshold() {
    let items = agenda(&recognize(&three_kinds(), &all_tags()));
    let resolution = practice_contract::hold_meeting(
        &roster(),
        &items,
        &choose_all(&items, MeetingChoice::LetSlide),
        terms(),
        &SlideRecord::new(),
        &sitting(0),
    )
    .expect("letting slide costs nothing");
    assert_eq!(resolution.split_pressures.len(), 1);
    assert_eq!(resolution.split_pressures[0].member, member_id(2));
    assert_eq!(resolution.split_pressures[0].slides, SPLIT_THRESHOLD);

    // Member 3 had one slide; one more at a later meeting reaches the threshold.
    let next_acts = practice_contract::recognize_liberal_acts(
        &roster(),
        &MeetingObservations {
            organizing_actions: vec![OrganizingActionObservation {
                receipt: [0x99; 32],
                ..action(3, ActionMandate::Unmandated, 0)
            }],
            ..MeetingObservations::default()
        },
        &all_tags(),
        PERIOD + 1,
    )
    .expect("one action is recognized");
    let next_items = practice_contract::record_liberal_acts(&next_acts, 0)
        .expect("one act is recorded")
        .agenda()
        .to_vec();
    let mut next_sitting = sitting(0);
    next_sitting.period = PERIOD + 2;
    let next = practice_contract::hold_meeting(
        &roster(),
        &next_items,
        &choose_all(&next_items, MeetingChoice::LetSlide),
        terms(),
        &resolution.slide_record,
        &next_sitting,
    )
    .expect("a later meeting reads the earlier slides");
    assert_eq!(next.split_pressures.len(), 1);
    assert_eq!(next.split_pressures[0].member, member_id(3));
    assert_eq!(next.split_pressures[0].slides, 2);
}

#[test]
fn sliding_the_same_evidence_twice_is_refused() {
    let items = agenda(&recognize(&three_kinds(), &all_tags()));
    let choices = choose_all(&items, MeetingChoice::LetSlide);
    let first = practice_contract::hold_meeting(
        &roster(),
        &items,
        &choices,
        terms(),
        &SlideRecord::new(),
        &sitting(0),
    )
    .expect("letting slide costs nothing");
    assert_eq!(
        practice_contract::hold_meeting(
            &roster(),
            &items,
            &choices,
            terms(),
            &first.slide_record,
            &sitting(0)
        )
        .err(),
        Some(MeetingError::AlreadySlid)
    );
}

#[test]
fn meeting_choices_are_organization_acts_in_the_build_organization_cell() {
    let items = agenda(&recognize(&three_kinds(), &all_tags()));
    let mut choices = choose_all(&items, MeetingChoice::LetSlide);
    choices.insert(items[0].key(), MeetingChoice::Struggle);
    let resolution = practice_contract::hold_meeting(
        &roster(),
        &items,
        &choices,
        terms(),
        &SlideRecord::new(),
        &sitting(9),
    )
    .expect("one struggle is affordable");
    assert_eq!(resolution.events.len(), items.len());
    for (event, item) in resolution.events.iter().zip(&items) {
        assert_eq!(event.kind, EventKind::Act);
        assert_eq!(event.actor, Some(EventActor::Organization(ORGANIZATION)));
        assert_eq!(
            event.target,
            Some(EventTarget::Member {
                organization: ORGANIZATION,
                member: item.key().member.to_bytes(),
            }),
            "the member whose act the item is"
        );
        assert_eq!(
            event.cell,
            Some(GridCell {
                row: GridCell::ROW_BUILD_ORGANIZATION,
                column: GridCell::COLUMN_ORGANIZATION,
            })
        );
        assert_eq!(event.practice, None);
        assert_eq!(
            event.causes,
            vec![
                EventCause::Event(item.act_event()),
                EventCause::Decision(DECISION)
            ]
        );
        assert_eq!(event.period, PERIOD + 1);
        let struggled = choices[&item.key()] == MeetingChoice::Struggle;
        assert_eq!(
            event.writes,
            vec![if struggled { "struggled" } else { "let_slide" }.to_owned()]
        );
        assert_eq!(
            event.cost,
            EventCost {
                hours: if struggled { STRUGGLE_HOURS } else { 0 },
                money_micros: 0,
            }
        );
    }
    let ordinals: Vec<u32> = resolution
        .events
        .iter()
        .map(|event| event.ordinal)
        .collect();
    assert_eq!(ordinals, vec![0, 1, 2]);
    let mut overflow = sitting(9);
    overflow.first_ordinal = u32::MAX - 1;
    assert_eq!(
        practice_contract::hold_meeting(
            &roster(),
            &items,
            &choices,
            terms(),
            &SlideRecord::new(),
            &overflow
        )
        .err(),
        Some(MeetingError::Arithmetic)
    );
}

#[test]
fn every_event_validates_in_one_log_in_order() {
    let acts = recognize(&three_kinds(), &all_tags());
    let record =
        practice_contract::record_liberal_acts(&acts, 3).expect("acts of one period are recorded");
    let items = record.agenda().to_vec();
    let resolution = practice_contract::hold_meeting(
        &roster(),
        &items,
        &choose_all(&items, MeetingChoice::LetSlide),
        terms(),
        &SlideRecord::new(),
        &sitting(0),
    )
    .expect("letting slide costs nothing");
    let mut log = EventLog::new();
    for ordinal in 0..3 {
        log.append(evidence_event(ordinal))
            .expect("the evidence acts come first");
    }
    for event in record.events().iter().chain(&resolution.events) {
        log.append(event.clone())
            .expect("each liberal act and each choice follows its causes");
    }
    assert_eq!(log.len(), 3 + 3 + 3);
}

#[test]
fn a_meeting_leaves_its_inputs_unchanged() {
    let items = agenda(&recognize(&three_kinds(), &all_tags()));
    let prior = practice_contract::hold_meeting(
        &roster(),
        &items[..1],
        &choose_all(&items[..1], MeetingChoice::LetSlide),
        terms(),
        &SlideRecord::new(),
        &sitting(0),
    )
    .expect("letting slide costs nothing")
    .slide_record;
    let before = prior.clone();
    let rest = &items[1..];
    let resolution = practice_contract::hold_meeting(
        &roster(),
        rest,
        &choose_all(rest, MeetingChoice::LetSlide),
        terms(),
        &prior,
        &sitting(0),
    )
    .expect("letting slide costs nothing");
    assert_eq!(prior, before, "the earlier slide record is not changed");
    assert_ne!(
        resolution.slide_record, prior,
        "the meeting returns a new record"
    );
    assert_eq!(
        resolution
            .slide_record
            .evidence(member_id(2))
            .collect::<Vec<_>>()
            .len(),
        2
    );
}

#[test]
fn agenda_item_id_is_the_domain_framed_digest_of_its_key() {
    let key = AgendaItemKey {
        member: member_id(2),
        kind: LiberalActKind::LooseTalk,
        evidence: [0x77; 32],
    };
    let mut input = b"babylon.org-agenda-item.v1".to_vec();
    input.push(0);
    input.extend_from_slice(&key.member.to_bytes());
    input.push(1);
    input.extend_from_slice(&key.evidence);
    assert_eq!(
        practice_contract::AgendaItemId::of(&key).to_bytes(),
        babylon_kernel::content_digest::sha256_of(&input),
        "the identity is SHA-256 over domain, zero, member, kind code and evidence"
    );
    for other in [
        AgendaItemKey {
            member: member_id(3),
            ..key
        },
        AgendaItemKey {
            kind: LiberalActKind::ActedWithoutDecision,
            ..key
        },
        AgendaItemKey {
            evidence: [0x78; 32],
            ..key
        },
    ] {
        assert_ne!(
            practice_contract::AgendaItemId::of(&other),
            practice_contract::AgendaItemId::of(&key),
            "every field of the key separates the identity"
        );
    }
}

#[test]
fn meeting_values_round_trip_through_serde() {
    let acts = recognize(&three_kinds(), &all_tags());
    let items = agenda(&acts);
    let resolution = practice_contract::hold_meeting(
        &roster(),
        &items,
        &choose_all(&items, MeetingChoice::LetSlide),
        terms(),
        &SlideRecord::new(),
        &sitting(0),
    )
    .expect("sliding every item costs no hours");
    let acts_json = serde_json::to_string(&acts).expect("acts serialize");
    assert_eq!(
        serde_json::from_str::<Vec<LiberalAct>>(&acts_json).expect("acts read back"),
        acts,
        "a recognized act reads back exactly"
    );
    let items_json = serde_json::to_string(&items).expect("items serialize");
    assert_eq!(
        serde_json::from_str::<Vec<AgendaItem>>(&items_json).expect("items read back"),
        items,
        "an agenda item reads back exactly"
    );
    let record_json = serde_json::to_string(&resolution.slide_record).expect("record serializes");
    assert_eq!(
        serde_json::from_str::<SlideRecord>(&record_json).expect("record reads back"),
        resolution.slide_record,
        "a slide record reads back exactly"
    );
    assert!(
        !resolution.leads.is_empty(),
        "the fixture slides a public trace"
    );
    let leads_json = serde_json::to_string(&resolution.leads).expect("leads serialize");
    assert_eq!(
        serde_json::from_str::<Vec<practice_contract::DocumentableLead>>(&leads_json)
            .expect("leads read back"),
        resolution.leads,
        "a lead reads back exactly"
    );
    let pressures = vec![practice_contract::SplitPressure {
        member: member_id(2),
        slides: 3,
    }];
    let pressures_json = serde_json::to_string(&pressures).expect("pressures serialize");
    assert_eq!(
        serde_json::from_str::<Vec<practice_contract::SplitPressure>>(&pressures_json)
            .expect("pressures read back"),
        pressures,
        "a split pressure reads back exactly"
    );
    assert_eq!(
        serde_json::to_string(&[MeetingChoice::Struggle, MeetingChoice::LetSlide])
            .expect("choices serialize"),
        r#"["struggle","let_slide"]"#,
        "choices are written as snake-case words"
    );
}

#[test]
fn meeting_wire_forms_refuse_what_no_rule_could_have_written() {
    let acts = recognize(&three_kinds(), &all_tags());
    let items = agenda(&acts);
    let item = serde_json::to_value(&items[0]).expect("an item serializes");

    let mut unknown = item.clone();
    unknown["surprise"] = serde_json::json!(1);
    assert!(
        serde_json::from_value::<AgendaItem>(unknown).is_err(),
        "an unknown field is refused"
    );

    let mut late = item.clone();
    late["raised_period"] = serde_json::json!(PERIOD + 2);
    assert!(
        serde_json::from_value::<AgendaItem>(late).is_err(),
        "an item is raised exactly one period after its act"
    );

    let skipped = acts
        .iter()
        .find(|act| act.kind() == LiberalActKind::SkippedAssignedWork)
        .expect("the fixture skips work");
    let mut delivered = serde_json::to_value(skipped).expect("an act serializes");
    let assigned = delivered["detail"]["assigned_hours"].clone();
    delivered["detail"]["delivered_hours"] = assigned;
    assert!(
        serde_json::from_value::<LiberalAct>(delivered).is_err(),
        "delivering the assigned hours is no act"
    );

    let mut zero = serde_json::to_value(skipped).expect("an act serializes");
    zero["detail"]["commitment"] = serde_json::json!(vec![0_u8; 32]);
    assert!(
        serde_json::from_value::<LiberalAct>(zero).is_err(),
        "a zero evidence digest is refused"
    );

    let member = serde_json::to_value(member_id(2)).expect("a member id serializes");
    let row =
        |evidence: Vec<[u8; 32]>| serde_json::json!({ "member": member, "evidence": evidence });
    for (rows, why) in [
        (vec![row(vec![])], "a member with no slide has no row"),
        (
            vec![row(vec![[2; 32], [1; 32]])],
            "evidence is in ascending order",
        ),
        (
            vec![row(vec![[0; 32]])],
            "a zero evidence digest is refused",
        ),
        (
            vec![row(vec![[1; 32]]), row(vec![[2; 32]])],
            "a member has one row",
        ),
    ] {
        assert!(
            serde_json::from_value::<SlideRecord>(serde_json::json!({ "slides": rows })).is_err(),
            "{why}"
        );
    }
}
