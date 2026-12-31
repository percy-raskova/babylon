//! The organization's support act written as an event of the meeting's period (ADR340, ADR344 R1): the
//! detention outcome of the earlier period it cites, and the refusals of a support with no such outcome.

use babylon_practice_contract::{
    Detention, DetentionAgendaItem, DetentionAnswer, EarlierEvent, EventActor, EventCause,
    EventError, EventId, EventKind, HeldDetention, OrganizerDetentionAnswerBasis,
    OrganizerDetentionAnswerRow, OrganizerMeetingReceipt, PeriodEvents, PeriodEventsError,
};

use crate::city_pd_period_events;

const ORGANIZATION: u64 = 101;
const MEETING: u64 = 5;
const OUTCOME: EventId = EventId([7; 32]);
const SUPPORT: i128 = 144_000_000;

/// A member held from the period before the meeting for three periods.
const fn detention(member: u8) -> Detention {
    Detention {
        participant_id: [member; 32],
        organization_id: ORGANIZATION,
        from_period: MEETING - 1,
        periods: 3,
        supported_at: None,
        force: None,
    }
}

const fn held(member: u8, outcome_event: Option<EventId>) -> HeldDetention {
    HeldDetention {
        detention: detention(member),
        drawn: 2,
        outcome_event,
    }
}

const fn answer(member: u8, answer: DetentionAnswer) -> OrganizerDetentionAnswerRow {
    OrganizerDetentionAnswerRow {
        item: DetentionAgendaItem {
            detention: detention(member),
            meeting_period: MEETING,
            support_micros: SUPPORT,
        },
        answer,
        basis: match answer {
            DetentionAnswer::PaySupport => OrganizerDetentionAnswerBasis::Ordered,
            DetentionAnswer::Absorb => OrganizerDetentionAnswerBasis::NotOrdered,
        },
    }
}

fn meeting(detentions: Vec<OrganizerDetentionAnswerRow>) -> OrganizerMeetingReceipt {
    OrganizerMeetingReceipt {
        members_give: Vec::new(),
        hours_left_over: 0,
        receipt_id: [1; 32],
        period: MEETING,
        decision_digest: [2; 32],
        first_ordinal: 0,
        choices: vec![],
        hours_spent: 0,
        time_use: vec![],
        leads: vec![],
        split_pressures: vec![],
        membership: vec![],
        invitations: vec![],
        assigned_work: vec![],
        acts: vec![],
        detentions,
        member_contacts: vec![],
        learners: vec![],
        full_time: vec![],
    }
}

#[test]
fn the_support_act_cites_the_detention_outcome_of_the_earlier_period() {
    let receipt = meeting(vec![
        answer(3, DetentionAnswer::Absorb),
        answer(5, DetentionAnswer::PaySupport),
    ]);
    let holding = [held(3, Some(EventId([6; 32]))), held(5, Some(OUTCOME))];
    let filed = city_pd_period_events::support_events(&holding, Some(&receipt), MEETING, 4)
        .expect("the support is filed");
    let [act] = filed.events.as_slice() else {
        panic!("one support act, for the one detention the meeting paid: {filed:?}");
    };
    assert_eq!(act.kind, EventKind::Act);
    assert_eq!(act.actor, Some(EventActor::Organization(ORGANIZATION)));
    assert_eq!((act.period, act.ordinal), (MEETING, 4));
    assert_eq!(act.cost.money_micros, SUPPORT);
    assert_eq!(act.causes, [EventCause::Event(OUTCOME)]);
    assert_eq!(
        filed.earlier,
        [EarlierEvent {
            id: OUTCOME,
            period: MEETING - 1,
        }],
        "the cause is an event of the period the detention began in"
    );

    // The period's record admits the act only because it cites the earlier outcome.
    let cited = PeriodEvents::try_new_citing(
        MEETING,
        filed.earlier.iter().copied(),
        filed.events.clone(),
        vec![],
    )
    .expect("the period's record admits a cause from an earlier period");
    assert_eq!(cited.earlier_causes(), [OUTCOME]);
    assert_eq!(
        PeriodEvents::try_new(MEETING, filed.events, vec![]),
        Err(PeriodEventsError::Event(EventError::UnknownCause(OUTCOME))),
        "without the citation the cause names no event the record knows"
    );
}

#[test]
fn a_meeting_that_paid_no_support_files_no_act() {
    let absorbed = meeting(vec![answer(5, DetentionAnswer::Absorb)]);
    let holding = [held(5, Some(OUTCOME))];
    for receipt in [None, Some(&absorbed)] {
        let filed = city_pd_period_events::support_events(&holding, receipt, MEETING, 0)
            .expect("nothing to file");
        assert!(filed.events.is_empty() && filed.earlier.is_empty());
    }
}

#[test]
fn support_for_a_detention_with_no_filed_outcome_is_refused() {
    let paid = meeting(vec![answer(5, DetentionAnswer::PaySupport)]);
    assert_eq!(
        city_pd_period_events::support_events(&[held(5, None)], Some(&paid), MEETING, 0),
        Err(EventError::OutcomeWithoutEventCause),
        "an act with no cause to cite is not filed"
    );
    assert_eq!(
        city_pd_period_events::support_events(&[held(3, Some(OUTCOME))], Some(&paid), MEETING, 0),
        Err(EventError::InputMismatch),
        "City PD does not hold the member the meeting paid for"
    );
    assert_eq!(
        city_pd_period_events::support_events(
            &[held(5, Some(OUTCOME))],
            Some(&paid),
            MEETING + 1,
            0
        ),
        Err(EventError::InputMismatch),
        "the support belongs to the period of its meeting"
    );
}
