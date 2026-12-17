//! The county's government in the county's stored state (ADR364; elections and government
//! design, F.3 step 4): the commission as the game opens, the periods its count and its seating
//! fall in, the government kept between periods, and the events of a count and a seating.
use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    BodyCount, CountyCount, CountyElectionCalendar, CountyGovernment, CountyGovernmentTerms,
    CountyLaw, CountyReviewError, CountyReviewState, DecisionKind, EventActor, EventCause,
    EventKind, LawJurisdiction, SeatCount, SlateVotes, GOVERNMENT_OPENING,
};

use super::support;

/// The holder of every seat as the game opens. A fixture: the game derives its own.
const INCUMBENTS: u64 = 900;
/// A challenger. A fixture.
const CHALLENGER: u64 = 7;
/// The county administration that holds the count, by its actor identity. A fixture.
const COUNTY: u64 = 9;

fn terms() -> CountyGovernmentTerms {
    CountyGovernmentTerms {
        county: *b"26163",
        terms: practice_contract::wayne_county_commission_terms(),
        calendar: CountyElectionCalendar::new(GOVERNMENT_OPENING, 2024, 4)
            .expect("the Commission's calendar"),
        incumbents: INCUMBENTS,
    }
}

/// The count of 2028 with the challenger taking seat 3 and the incumbents keeping seat 5.
fn count() -> CountyCount {
    let seat = |seat: u16, holder_votes: u64, challenger_votes: u64, winner: u64| SeatCount {
        seat,
        primary: None,
        holder: INCUMBENTS,
        standing: Some(INCUMBENTS),
        slates: vec![
            SlateVotes {
                organization: INCUMBENTS,
                line: None,
                votes: holder_votes,
            },
            SlateVotes {
                organization: CHALLENGER,
                line: None,
                votes: challenger_votes,
            },
        ],
        rows: Vec::new(),
        winner,
    };
    CountyCount {
        election_year: 2028,
        counted_period: 51,
        seated_period: 53,
        count: BodyCount {
            body: LawJurisdiction::Place(*b"26163"),
            seats: vec![seat(3, 10, 12, CHALLENGER), seat(5, 12, 12, INCUMBENTS)],
            hour_charges: Vec::new(),
        },
    }
}

fn governed(government: CountyGovernment) -> CountyReviewState {
    let (_, state) = support::state_after_contact();
    CountyReviewState {
        government: Some(government),
        ..state
    }
}

#[test]
fn the_commission_opens_held_by_the_incumbents_until_the_first_seating() {
    let body = terms().opening_body().expect("the Commission opens");
    assert_eq!(body.jurisdiction, LawJurisdiction::Place(*b"26163"));
    assert_eq!(body.seats.len(), 15);
    for seat in &body.seats {
        assert_eq!(seat.organization, INCUMBENTS);
        assert_eq!(
            (seat.seated_period, seat.term_ends_period),
            (1, 53),
            "seated on 1 January 2025, the first day of period 1, until the seating of 2029"
        );
        assert_eq!(seat.seated_by, None, "held as the game opens");
    }
    assert_eq!(body.held_by(), Ok(Some(INCUMBENTS)));
}

#[test]
fn the_count_falls_in_period_51_and_the_seating_in_53() {
    let terms = terms();
    for period in [1, 44, 47, 50, 52, 53, 102] {
        assert_eq!(terms.counted_in(period), Ok(None), "no count at {period}");
    }
    let counted = terms
        .counted_in(51)
        .expect("the calendar reads")
        .expect("the general count of 2028");
    assert_eq!((counted.election_year, counted.seated), (2028, 53));
    assert_eq!(
        terms.counted_in(103).map(|cycle| cycle.map(|c| c.seated)),
        Ok(Some(105))
    );
    assert_eq!(
        terms.term_after(counted),
        Ok(105),
        "a seat taken at 53 is held until the seating of 2033"
    );
}

#[test]
fn a_state_without_a_government_keeps_its_bytes() {
    let (config, state) = support::state_after_contact();
    assert_eq!(state.government, None);
    let bytes = practice_contract::encode_county_review_state(&state).expect("the state encodes");
    let text = String::from_utf8(bytes.clone()).expect("canonical JSON is text");
    assert!(
        !text.contains("government"),
        "a state with no government writes no field for it"
    );
    assert!(
        text.ends_with("}}"),
        "the last session closes the state, as before"
    );
    assert_eq!(
        practice_contract::decode_county_review_state(&bytes),
        Ok(state.clone())
    );
    assert_eq!(
        practice_contract::validate_county_review_state(&config, &state),
        Ok(())
    );
}

#[test]
fn a_state_with_a_government_round_trips() {
    let (config, _) = support::state_after_contact();
    let body = terms().opening_body().expect("the Commission opens");
    let state = governed(CountyGovernment {
        body,
        waiting: Some(count()),
        law: CountyLaw::default(),
    });
    assert_eq!(
        practice_contract::validate_county_review_state(&config, &state),
        Ok(())
    );
    let bytes = practice_contract::encode_county_review_state(&state).expect("the state encodes");
    let text = String::from_utf8(bytes.clone()).expect("canonical JSON is text");
    assert!(text.contains("\"government\":{\"body\":"));
    assert!(
        !text.contains("\"law\""),
        "a government whose body moved nothing writes no law"
    );
    assert_eq!(
        practice_contract::decode_county_review_state(&bytes),
        Ok(state)
    );
}

#[test]
fn a_government_the_county_does_not_hold_is_refused() {
    let (config, _) = support::state_after_contact();
    let other = CountyGovernmentTerms {
        county: *b"26125",
        ..terms()
    };
    let state = governed(CountyGovernment {
        body: other.opening_body().expect("Oakland's body opens"),
        waiting: None,
        law: CountyLaw::default(),
    });
    assert_eq!(
        practice_contract::validate_county_review_state(&config, &state),
        Err(CountyReviewError::GovernmentShape)
    );
    let mut waiting = count();
    waiting.seated_period = 51;
    let state = governed(CountyGovernment {
        body: terms().opening_body().expect("the Commission opens"),
        waiting: Some(waiting),
        law: CountyLaw::default(),
    });
    assert_eq!(
        practice_contract::validate_county_review_state(&config, &state),
        Err(CountyReviewError::GovernmentShape),
        "a count is seated after it is taken"
    );
    let mut waiting = count();
    waiting.count.seats[0].seat = 16;
    let state = governed(CountyGovernment {
        body: terms().opening_body().expect("the Commission opens"),
        waiting: Some(waiting),
        law: CountyLaw::default(),
    });
    assert_eq!(
        practice_contract::validate_county_review_state(&config, &state),
        Err(CountyReviewError::GovernmentShape),
        "a count of a seat the body does not have"
    );
}

#[test]
fn a_count_is_an_act_of_the_county_and_each_seat_its_outcome() {
    let count = count();
    let events =
        practice_contract::county_count_events(&count, COUNTY, 4).expect("the count's events");
    assert_eq!(events.len(), 3, "the count, then one outcome a seat");
    let act = &events[0];
    assert_eq!(act.kind, EventKind::Act);
    assert_eq!(act.actor, Some(EventActor::StateApparatus(COUNTY)));
    assert_eq!(act.causes, vec![EventCause::Decision(count.digest())]);
    assert_eq!((act.period, act.ordinal), (51, 4));
    assert_eq!(
        act.writes,
        vec!["county_count/2028".to_owned()],
        "the count names its election"
    );
    for (event, ordinal) in events[1..].iter().zip(5..) {
        assert_eq!(event.kind, EventKind::Outcome);
        assert_eq!(event.causes, vec![EventCause::Event(act.event_id())]);
        assert_eq!((event.period, event.ordinal), (51, ordinal));
    }
    assert_eq!(
        events[1].writes,
        vec![format!(
            "county_seat_counted/3/slate/{INCUMBENTS}/10/slate/{CHALLENGER}/12/winner/{CHALLENGER}"
        )]
    );
    assert_eq!(
        events[2].writes,
        vec![format!(
            "county_seat_counted/5/slate/{INCUMBENTS}/12/slate/{CHALLENGER}/12/winner/{INCUMBENTS}"
        )],
        "a tie keeps the holder"
    );
    assert_eq!(
        "county_election".parse::<DecisionKind>(),
        Ok(DecisionKind::CountyElection)
    );
}

#[test]
fn the_seating_cites_the_count_it_seats() {
    let count = count();
    let events =
        practice_contract::county_seating_events(&count, COUNTY, 0).expect("the seating's events");
    assert_eq!(
        events.len(),
        3,
        "the seating, then one outcome a counted seat"
    );
    let act = &events[0];
    assert_eq!(act.kind, EventKind::Act);
    assert_eq!(act.actor, Some(EventActor::StateApparatus(COUNTY)));
    assert_eq!(
        act.causes,
        vec![EventCause::Decision(count.digest())],
        "the seating's decision is the count it seats"
    );
    assert_eq!((act.period, act.ordinal), (53, 0));
    assert_eq!(act.writes, vec!["county_seating/2028".to_owned()]);
    assert_eq!(
        events[1].writes,
        vec![format!("county_seat_taken/3/{CHALLENGER}")]
    );
    assert_eq!(
        events[2].writes,
        vec![format!("county_seat_taken/5/{INCUMBENTS}")]
    );
    for event in &events[1..] {
        assert_eq!(event.causes, vec![EventCause::Event(act.event_id())]);
        assert_eq!(event.period, 53);
    }
}

#[test]
fn a_counts_digest_follows_its_content() {
    let count = count();
    assert_eq!(count.digest(), count.clone().digest());
    let mut other = count.clone();
    other.count.seats[0].slates[1].votes += 1;
    assert_ne!(other.digest(), count.digest());
}

/// The challenger's bills, moved by its receipt `[7; 32]` in period 53 and in force from 55.
fn bill(
    lever: practice_contract::Lever,
    value: practice_contract::LawValue,
) -> practice_contract::LawRow {
    practice_contract::LawRow {
        jurisdiction: LawJurisdiction::Place(*b"26163"),
        lever,
        scope: lever.scope(),
        value,
        band: None,
        effective: practice_contract::LawEffective {
            from: 55,
            until: None,
        },
        enacting_act: practice_contract::EnactingAct::Event(practice_contract::EventId([7; 32])),
    }
}

fn floor(lever: practice_contract::Lever, dollars: i128) -> practice_contract::LawRow {
    bill(
        lever,
        practice_contract::LawValue::Floor(vec![practice_contract::FloorStep {
            from_period: 55,
            hourly_micros: dollars * 1_000_000,
        }]),
    )
}

/// The Commission with the challenger seated in the first `won` seats.
fn body_with(won: usize) -> practice_contract::Body {
    let mut body = terms().opening_body().expect("the Commission opens");
    for seat in body.seats.iter_mut().take(won) {
        seat.organization = CHALLENGER;
        seat.seated_period = 53;
        seat.term_ends_period = 105;
    }
    body
}

fn motion(bill: practice_contract::LawRow) -> practice_contract::CountyMotion {
    practice_contract::CountyMotion {
        moved_period: 53,
        mover: CHALLENGER,
        receipt_id: [7; 32],
        bill,
    }
}

/// The roll call of period 54 on `bill`, moved at 53, with the challenger in `won` seats.
fn voted(won: usize, bill: practice_contract::LawRow) -> practice_contract::CountyRollCall {
    let body = body_with(won);
    practice_contract::CountyRollCall {
        voted_period: 54,
        roll_call: body
            .roll_call(&bill, CHALLENGER, INCUMBENTS)
            .expect("the body votes"),
        motion: motion(bill),
    }
}

#[test]
fn a_government_keeps_its_motion_its_roll_call_and_its_law() {
    let (config, _) = support::state_after_contact();
    let county_floor = floor(practice_contract::Lever::CountyPayFloor, 30);
    let law = CountyLaw {
        motion: Some(practice_contract::CountyMotion {
            moved_period: 54,
            ..motion(floor(practice_contract::Lever::PrivatePayFloor, 20))
        }),
        roll_call: Some(voted(10, county_floor.clone())),
        enacted: vec![county_floor],
    };
    assert!(!law.is_empty());
    assert!(CountyLaw::default().is_empty());
    let state = governed(CountyGovernment {
        body: body_with(10),
        waiting: None,
        law,
    });
    assert_eq!(
        practice_contract::validate_county_review_state(&config, &state),
        Ok(())
    );
    let bytes = practice_contract::encode_county_review_state(&state).expect("the state encodes");
    let text = String::from_utf8(bytes.clone()).expect("canonical JSON is text");
    assert!(text.contains("\"law\":{\"motion\":"), "{text}");
    assert_eq!(
        practice_contract::decode_county_review_state(&bytes),
        Ok(state)
    );
}

#[test]
fn a_law_the_county_cannot_hold_is_refused() {
    let (config, _) = support::state_after_contact();
    let state = |law: CountyLaw| {
        governed(CountyGovernment {
            body: body_with(10),
            waiting: None,
            law,
        })
    };
    let mut michigan = floor(practice_contract::Lever::CountyPayFloor, 30);
    michigan.jurisdiction = LawJurisdiction::Place(*b"26125");
    for law in [
        CountyLaw {
            motion: Some(motion(michigan.clone())),
            ..CountyLaw::default()
        },
        CountyLaw {
            enacted: vec![michigan],
            ..CountyLaw::default()
        },
        CountyLaw {
            enacted: vec![
                floor(practice_contract::Lever::PrivatePayFloor, 20),
                floor(practice_contract::Lever::CountyPayFloor, 30),
            ],
            ..CountyLaw::default()
        },
    ] {
        assert_eq!(
            practice_contract::validate_county_review_state(&config, &state(law)),
            Err(CountyReviewError::GovernmentShape)
        );
    }
}

#[test]
fn a_motion_is_news_of_the_act_that_moved_it() {
    let act = practice_contract::EventId([42; 32]);
    let events = practice_contract::county_motion_events(
        &motion(floor(practice_contract::Lever::CountyPayFloor, 30)),
        act,
        6,
    )
    .expect("the motion's events");
    assert_eq!(events.len(), 1);
    let event = &events[0];
    assert_eq!(event.kind, EventKind::Outcome);
    assert_eq!(event.causes, vec![EventCause::Event(act)]);
    assert_eq!((event.period, event.ordinal), (53, 6));
    assert_eq!(
        event.writes,
        vec![format!("county_motion/county_pay_floor/{CHALLENGER}")]
    );
}

#[test]
fn a_roll_call_is_an_act_of_the_body_and_each_seats_vote_its_outcome() {
    let record = voted(1, floor(practice_contract::Lever::CountyPayFloor, 30));
    let events = practice_contract::county_roll_call_events(&record, None, COUNTY, 2)
        .expect("the roll call's events");
    let act = &events[0];
    assert_eq!(act.kind, EventKind::Act);
    assert_eq!(act.actor, Some(EventActor::StateApparatus(COUNTY)));
    assert_eq!(act.causes, vec![EventCause::Decision(record.digest())]);
    assert_eq!((act.period, act.ordinal), (54, 2));
    assert_eq!(
        act.writes,
        vec!["county_roll_call/county_pay_floor/ayes/1/nays/14".to_owned()],
        "the opponents' roll call: 14 to 1"
    );
    let writes: Vec<String> = events[1..]
        .iter()
        .map(|event| event.writes.join(","))
        .collect();
    assert_eq!(writes.len(), 16, "one vote a seat, then the result");
    assert_eq!(
        writes[0],
        format!("county_roll_call_vote/1/{CHALLENGER}/aye")
    );
    assert_eq!(
        writes[1],
        format!("county_roll_call_vote/2/{INCUMBENTS}/nay")
    );
    assert_eq!(writes[15], "county_bill_failed/county_pay_floor");
    for event in &events[1..] {
        assert_eq!(event.kind, EventKind::Outcome);
        assert_eq!(event.causes, vec![EventCause::Event(act.event_id())]);
    }
    assert_eq!(
        "county_roll_call".parse::<DecisionKind>(),
        Ok(DecisionKind::CountyRollCall)
    );
    assert_eq!(
        "county_law".parse::<DecisionKind>(),
        Ok(DecisionKind::CountyLaw)
    );
}

#[test]
fn a_veto_and_its_override_are_news_with_the_bills_status() {
    let tail = |won: usize, status: Option<practice_contract::LawStatus>| {
        let record = voted(won, floor(practice_contract::Lever::CountyPayFloor, 30));
        let events = practice_contract::county_roll_call_events(&record, status, COUNTY, 0)
            .expect("the roll call's events");
        events[16..]
            .iter()
            .map(|event| event.writes.join(","))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        tail(8, None),
        vec![
            "county_bill_passed/county_pay_floor".to_owned(),
            "county_veto/county_pay_floor".to_owned(),
        ],
        "8 seats pass it and the Executive vetoes it"
    );
    assert_eq!(
        tail(10, Some(practice_contract::LawStatus::Pending)),
        vec![
            "county_bill_passed/county_pay_floor".to_owned(),
            "county_veto/county_pay_floor".to_owned(),
            "county_veto_overridden/county_pay_floor".to_owned(),
            "county_law_enacted/county_pay_floor/pending".to_owned(),
        ]
    );
    let by = practice_contract::michigan_local_labour_preemption_row()
        .id()
        .expect("the Michigan row is named");
    let record = voted(10, floor(practice_contract::Lever::PrivatePayFloor, 20));
    let events = practice_contract::county_roll_call_events(
        &record,
        Some(practice_contract::LawStatus::Preempted { by }),
        COUNTY,
        0,
    )
    .expect("the roll call's events");
    let last = events.last().expect("the bill's status");
    assert_eq!(
        last.writes,
        vec![format!(
            "county_law_enacted/private_pay_floor/preempted/{}",
            hex(&by.0)
        )],
        "a private pay floor passes and is void at once, naming the row that voids it"
    );
}

#[test]
fn a_law_in_force_is_an_act_of_the_county_citing_the_row() {
    let row = floor(practice_contract::Lever::CountyPayFloor, 30);
    let events = practice_contract::county_law_events(
        &row,
        practice_contract::LawStatus::InForce,
        COUNTY,
        55,
        3,
    )
    .expect("the law's events");
    assert_eq!(events.len(), 1);
    let act = &events[0];
    assert_eq!(act.kind, EventKind::Act);
    assert_eq!(act.actor, Some(EventActor::StateApparatus(COUNTY)));
    assert_eq!(
        act.causes,
        vec![EventCause::Decision(row.id().expect("the row is named").0)]
    );
    assert_eq!((act.period, act.ordinal), (55, 3));
    assert_eq!(
        act.writes,
        vec!["county_law_in_force/county_pay_floor".to_owned()]
    );
    let by = practice_contract::michigan_local_labour_preemption_row()
        .id()
        .expect("the Michigan row is named");
    let void = practice_contract::county_law_events(
        &floor(practice_contract::Lever::PrivatePayFloor, 20),
        practice_contract::LawStatus::Preempted { by },
        COUNTY,
        55,
        0,
    )
    .expect("the law's events");
    assert_eq!(
        void[0].writes,
        vec![format!(
            "county_law_preempted/private_pay_floor/{}",
            hex(&by.0)
        )]
    );
}

#[test]
fn a_roll_calls_digest_follows_its_content() {
    let record = voted(10, floor(practice_contract::Lever::CountyPayFloor, 30));
    assert_eq!(record.digest(), record.clone().digest());
    let other = voted(9, floor(practice_contract::Lever::CountyPayFloor, 30));
    assert_ne!(other.digest(), record.digest());
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}
