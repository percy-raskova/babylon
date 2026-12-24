//! One period's events and decision bodies, as the period commit stores them (PER-381).

use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    CausalEvent, DecisionKind, EarlierEvent, EventActor, EventCause, EventCost, EventDecision,
    EventError, EventId, EventKind, EventTarget, PeriodEvents, PeriodEventsError,
};

const ORDER: [u8; 32] = [9; 32];

fn act(period: u64, ordinal: u32) -> CausalEvent {
    CausalEvent {
        kind: EventKind::Act,
        actor: Some(EventActor::Organization(7)),
        cell: None,
        practice: None,
        target: Some(EventTarget::Actor(EventActor::Organization(7))),
        site: None,
        causes: vec![EventCause::Decision(ORDER)],
        draws: vec![],
        writes: vec![],
        cost: EventCost {
            hours: 4,
            money_micros: 0,
        },
        period,
        ordinal,
    }
}

fn outcome(cause: EventId, period: u64, ordinal: u32) -> CausalEvent {
    CausalEvent {
        kind: EventKind::Outcome,
        actor: None,
        cell: None,
        practice: None,
        target: None,
        site: None,
        causes: vec![EventCause::Event(cause)],
        draws: vec![],
        writes: vec!["organizer/ContactCompleted".to_owned()],
        cost: EventCost::default(),
        period,
        ordinal,
    }
}

/// `event` as a period that cites it names it: by identity and period.
fn recorded(event: &CausalEvent) -> EarlierEvent {
    EarlierEvent {
        id: event.event_id(),
        period: event.period,
    }
}

fn order_body() -> EventDecision {
    EventDecision {
        digest: ORDER,
        kind: DecisionKind::OrganizerCommitment,
        body_json: br#"{"choice":"reinforce"}"#.to_vec(),
    }
}

#[test]
fn a_stored_event_keeps_the_json_its_identity_digests() {
    let event = act(3, 0);
    let json = event.canonical_json();
    let decoded = practice_contract::decode_stored_event(event.event_id(), &json)
        .expect("the stored bytes reproduce the identity");
    assert_eq!(decoded, event, "the stored JSON decodes to the same event");
    assert_eq!(
        EventId::of_canonical_json(&json),
        event.event_id(),
        "the identity is the digest of exactly the stored bytes"
    );
}

#[test]
fn a_tampered_stored_event_is_refused() {
    let event = act(3, 0);
    let json = event.canonical_json();
    let tampered = String::from_utf8(json.clone())
        .expect("event JSON is UTF-8")
        .replace("\"hours\":4", "\"hours\":5")
        .into_bytes();
    assert_ne!(tampered, json, "the tamper changed the bytes");
    assert_eq!(
        practice_contract::decode_stored_event(event.event_id(), &tampered),
        Err(PeriodEventsError::IdMismatch),
        "changed content no longer matches its stored identity"
    );
}

#[test]
fn a_stored_event_in_another_spelling_is_refused() {
    let event = act(3, 0);
    let json = event.canonical_json();
    let mut spaced = b" ".to_vec();
    spaced.extend_from_slice(&json);
    assert_eq!(
        practice_contract::decode_stored_event(EventId::of_canonical_json(&spaced), &spaced),
        Err(PeriodEventsError::Noncanonical),
        "only the canonical spelling is a stored event"
    );
    let garbage = b"{\"kind\":".to_vec();
    assert_eq!(
        practice_contract::decode_stored_event(EventId::of_canonical_json(&garbage), &garbage),
        Err(PeriodEventsError::Malformed),
        "bytes that are not an event are refused"
    );
}

#[test]
fn period_events_hold_a_checked_record_and_the_decisions_it_names() {
    let first = act(5, 0);
    let second = outcome(first.event_id(), 5, 1);
    let record = PeriodEvents::try_new(5, vec![first.clone(), second.clone()], vec![order_body()])
        .expect("an act, its outcome and its order");
    assert_eq!(record.period(), 5, "the record keeps its period");
    assert_eq!(record.events(), [first, second], "append order is kept");
    assert_eq!(
        record.decisions(),
        [order_body()],
        "the named order is kept"
    );
    assert!(
        PeriodEvents::empty(5).events().is_empty(),
        "a period can close with no event"
    );
}

#[test]
fn period_events_refuse_what_the_event_log_refuses() {
    let first = act(5, 0);
    assert_eq!(
        PeriodEvents::try_new(5, vec![first.clone(), first], vec![]),
        Err(PeriodEventsError::Event(EventError::OutOfOrder)),
        "the record is checked by the event log"
    );
}

#[test]
fn period_events_refuse_an_event_of_another_period() {
    assert_eq!(
        PeriodEvents::try_new(5, vec![act(4, 0)], vec![]),
        Err(PeriodEventsError::PeriodMismatch),
        "a period stores only its own events"
    );
}

#[test]
fn period_events_refuse_a_decision_no_event_names() {
    let unnamed = EventDecision {
        digest: [3; 32],
        ..order_body()
    };
    assert_eq!(
        PeriodEvents::try_new(5, vec![act(5, 0)], vec![unnamed]),
        Err(PeriodEventsError::UnnamedDecision([3; 32])),
        "a body is kept only for a decision an event names"
    );
    assert_eq!(
        PeriodEvents::try_new(5, vec![act(5, 0)], vec![order_body(), order_body()]),
        Err(PeriodEventsError::DuplicateDecision(ORDER)),
        "a decision has one body"
    );
    let broken = EventDecision {
        body_json: b"{".to_vec(),
        ..order_body()
    };
    assert_eq!(
        PeriodEvents::try_new(5, vec![act(5, 0)], vec![broken]),
        Err(PeriodEventsError::DecisionBody),
        "a body is JSON"
    );
}

#[test]
fn decision_kinds_have_one_stored_word_each() {
    for kind in DecisionKind::ALL {
        assert_eq!(
            kind.as_str().parse::<DecisionKind>(),
            Ok(kind),
            "{kind:?} reads back from its word"
        );
    }
    assert_eq!(
        DecisionKind::OrganizationMembership.as_str(),
        "organization_membership",
        "a household's membership decision has its own word"
    );
    assert_eq!(
        "detention".parse::<DecisionKind>(),
        Err(PeriodEventsError::UnknownDecisionKind),
        "an unknown word is refused"
    );
}

#[test]
fn a_decision_body_is_the_json_of_its_record() {
    #[derive(serde::Serialize)]
    struct Order {
        choice: &'static str,
    }
    let decision = EventDecision::from_body(
        ORDER,
        DecisionKind::OrganizerCommitment,
        &Order {
            choice: "reinforce",
        },
    )
    .expect("a plain record serializes");
    assert_eq!(decision, order_body(), "the body is the record's JSON");
}

#[test]
fn a_period_may_cite_an_event_an_earlier_period_recorded() {
    let called = act(4, 0);
    let later = outcome(called.event_id(), 6, 0);
    assert_eq!(
        PeriodEvents::try_new(6, vec![later.clone()], vec![]),
        Err(PeriodEventsError::Event(EventError::UnknownCause(
            called.event_id()
        ))),
        "a period checked on its own knows no earlier event"
    );
    let record = PeriodEvents::try_new_citing(6, [recorded(&called)], vec![later.clone()], vec![])
        .expect("an outcome of an act an earlier period recorded");
    assert_eq!(
        record.events(),
        std::slice::from_ref(&later),
        "the outcome is kept"
    );
    assert_eq!(
        record.earlier_causes(),
        [called.event_id()],
        "the record names the earlier event it cites, for the commit to check"
    );
    let own = act(6, 0);
    let unused = PeriodEvents::try_new_citing(
        6,
        [recorded(&called)],
        vec![own.clone(), outcome(own.event_id(), 6, 1)],
        vec![order_body()],
    )
    .expect("a period that cites only its own events");
    assert!(
        unused.earlier_causes().is_empty(),
        "an earlier event no cause names is not kept"
    );
    assert_eq!(
        PeriodEvents::try_new_citing(6, [recorded(&act(4, 1))], vec![later], vec![]),
        Err(PeriodEventsError::Event(EventError::UnknownCause(
            called.event_id()
        ))),
        "only the earlier events given may be cited"
    );
}

#[test]
fn an_earlier_cause_must_come_from_an_earlier_period() {
    let same = act(6, 0);
    let after = act(7, 0);
    for cited in [&same, &after] {
        assert_eq!(
            PeriodEvents::try_new_citing(
                6,
                [recorded(cited)],
                vec![outcome(cited.event_id(), 6, 1)],
                vec![]
            ),
            Err(PeriodEventsError::EarlierCauseNotEarlier(cited.event_id())),
            "an event of period {} is not earlier than period 6",
            cited.period
        );
    }
    assert_eq!(
        PeriodEvents::try_new_citing(
            6,
            [recorded(&after)],
            vec![same.clone()],
            vec![order_body()]
        ),
        Err(PeriodEventsError::EarlierCauseNotEarlier(after.event_id())),
        "a later event is refused as earlier even when no cause names it"
    );
}

#[test]
fn an_earlier_cause_may_not_be_one_of_the_periods_own_events() {
    let own = act(6, 1);
    // The caller gives the period's own act as recorded in period 5, so the
    // outcome before it could cite it against the order of the record.
    let smuggled = EarlierEvent {
        id: own.event_id(),
        period: 5,
    };
    assert_eq!(
        PeriodEvents::try_new_citing(
            6,
            [smuggled],
            vec![outcome(own.event_id(), 6, 0), own.clone()],
            vec![order_body()]
        ),
        Err(PeriodEventsError::EarlierCauseInPeriod(own.event_id())),
        "an outcome may not come before the act of its own period that caused it"
    );
    assert_eq!(
        PeriodEvents::try_new_citing(
            6,
            [smuggled],
            vec![own.clone(), outcome(own.event_id(), 6, 2)],
            vec![order_body()]
        ),
        Err(PeriodEventsError::EarlierCauseInPeriod(own.event_id())),
        "an event of the period is not an earlier event, whatever the order"
    );
}
