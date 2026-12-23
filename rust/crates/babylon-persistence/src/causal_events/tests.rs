use super::rows;
use super::rows::{CausalEventError, StoredEventRow, MAX_EVENT_JSON_BYTES};
use babylon_practice_contract::{
    CausalEvent, DecisionKind, EventActor, EventCause, EventCost, EventDecision, EventId,
    EventKind, EventTarget, PeriodEvents, PeriodEventsError,
};
use std::collections::BTreeSet;

const PERIOD: u64 = 4;

fn act(ordinal: u32) -> CausalEvent {
    CausalEvent {
        kind: EventKind::Act,
        actor: Some(EventActor::Organization(41)),
        cell: None,
        practice: None,
        target: Some(EventTarget::Actor(EventActor::Organization(41))),
        site: None,
        causes: vec![EventCause::Decision([2; 32])],
        draws: vec![],
        writes: vec![],
        cost: EventCost {
            hours: 3,
            money_micros: 125,
        },
        period: PERIOD,
        ordinal,
    }
}

fn record() -> PeriodEvents {
    let first = act(0);
    let outcome = CausalEvent {
        kind: EventKind::Outcome,
        actor: None,
        target: None,
        causes: vec![EventCause::Event(first.event_id())],
        writes: vec!["organizer/ContactCompleted".to_owned()],
        cost: EventCost::default(),
        ordinal: 1,
        ..first.clone()
    };
    let order = EventDecision {
        digest: [2; 32],
        kind: DecisionKind::OrganizerCommitment,
        body_json: b"{}".to_vec(),
    };
    PeriodEvents::try_new(PERIOD, vec![first, outcome], vec![order])
        .expect("an act, its outcome and its order form a record")
}

#[test]
fn stored_rows_read_back_as_the_same_events() {
    let record = record();
    let rows = rows::encode_event_rows(&record).expect("a small record fits its rows");
    assert_eq!(rows.len(), 2, "one row per event");
    for (row, event) in rows.iter().zip(record.events()) {
        assert_eq!(
            row.ordinal, event.ordinal,
            "the row keeps the event's ordinal"
        );
        assert_eq!(
            row.event_id,
            event.event_id().as_bytes(),
            "the row keeps the event's identity"
        );
        assert_eq!(
            row.event_json,
            event.canonical_json(),
            "the row keeps the exact bytes the identity digests"
        );
    }
    assert_eq!(
        rows::decode_event_rows(PERIOD, &rows).expect("stored rows read back"),
        record.events(),
        "the events reproduce with their identities"
    );
}

#[test]
fn a_tampered_row_is_refused() {
    let mut rows = rows::encode_event_rows(&record()).expect("a small record fits its rows");
    let text = String::from_utf8(rows[0].event_json.clone()).expect("event JSON is UTF-8");
    rows[0].event_json = text.replace("\"hours\":3", "\"hours\":30").into_bytes();
    assert_eq!(
        rows::decode_event_rows(PERIOD, &rows),
        Err(CausalEventError::Stored(PeriodEventsError::IdMismatch)),
        "changed JSON no longer digests to its stored identity"
    );
    let mut rows = rows::encode_event_rows(&record()).expect("a small record fits its rows");
    rows[1].event_id = [0; 32];
    assert_eq!(
        rows::decode_event_rows(PERIOD, &rows),
        Err(CausalEventError::Stored(PeriodEventsError::IdMismatch)),
        "a changed identity no longer matches its JSON"
    );
}

#[test]
fn rows_out_of_their_place_are_refused() {
    let rows = rows::encode_event_rows(&record()).expect("a small record fits its rows");
    assert_eq!(
        rows::decode_event_rows(PERIOD + 1, &rows),
        Err(CausalEventError::Order),
        "an event is read only in the period it closed in"
    );
    let reversed: Vec<StoredEventRow> = rows.iter().rev().cloned().collect();
    assert_eq!(
        rows::decode_event_rows(PERIOD, &reversed),
        Err(CausalEventError::Order),
        "rows read back in append order"
    );
    let mut moved = rows;
    moved[1].ordinal = 7;
    assert_eq!(
        rows::decode_event_rows(PERIOD, &moved),
        Err(CausalEventError::Order),
        "a row's ordinal is its event's ordinal"
    );
}

#[test]
fn an_oversized_event_is_refused_before_storage() {
    let mut big = act(0);
    big.writes = vec!["w".repeat(MAX_EVENT_JSON_BYTES)];
    let record = PeriodEvents::try_new(PERIOD, vec![big], vec![]).expect("the log admits it");
    assert_eq!(
        rows::encode_event_rows(&record),
        Err(CausalEventError::Bounds),
        "the stored JSON stays inside the column bound"
    );
}

#[test]
fn a_cited_earlier_event_that_is_not_stored_is_named() {
    let cited = [EventId([1; 32]), EventId([2; 32]), EventId([3; 32])];
    let all: BTreeSet<EventId> = cited.into_iter().collect();
    assert_eq!(
        rows::first_absent_cause(&cited, &all),
        None,
        "a period whose earlier causes are all stored is admitted"
    );
    assert_eq!(
        rows::first_absent_cause(&[], &BTreeSet::new()),
        None,
        "a period that cites no earlier event needs none stored"
    );
    let without_second: BTreeSet<EventId> = [cited[0], cited[2]].into_iter().collect();
    assert_eq!(
        rows::first_absent_cause(&cited, &without_second),
        Some(cited[1]),
        "the one cause that is not stored is named"
    );
    assert_eq!(
        rows::first_absent_cause(&cited, &BTreeSet::new()),
        Some(cited[0]),
        "of several absent causes the first cited is named"
    );
    assert_eq!(
        CausalEventError::EarlierCauseAbsent(cited[1]).to_string(),
        format!("causal events refused: EarlierCauseAbsent({:?})", cited[1]),
        "the refusal names the missing event"
    );
}

#[test]
fn the_earlier_cause_query_reads_only_the_campaign_before_the_period() {
    let sql = rows::STORED_EARLIER_CAUSES_SQL;
    assert!(
        sql.starts_with("SELECT event_id FROM babylon_state.causal_event_v1 "),
        "the check reads the stored events"
    );
    assert!(
        sql.contains("campaign_id=$1::uuid"),
        "an event of another campaign does not count"
    );
    assert!(
        sql.contains("resolve_tick<$2"),
        "an event of this period or a later one does not count"
    );
    assert!(
        sql.contains("event_id=ANY($3)"),
        "one query answers for every cited event"
    );
}
