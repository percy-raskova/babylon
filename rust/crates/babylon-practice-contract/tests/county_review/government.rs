//! The county's government in the county's stored state (ADR364; elections and government
//! design, F.3 step 4): the commission as the game opens, the periods its count and its seating
//! fall in, the government kept between periods, and the events of a count and a seating.
use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    BodyCount, CountyCount, CountyElectionCalendar, CountyGovernment, CountyGovernmentTerms,
    CountyReviewError, CountyReviewState, DecisionKind, EventActor, EventCause, EventKind,
    LawJurisdiction, SeatCount, SlateVotes, GOVERNMENT_OPENING,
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
        parties: None,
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
    });
    assert_eq!(
        practice_contract::validate_county_review_state(&config, &state),
        Ok(())
    );
    let bytes = practice_contract::encode_county_review_state(&state).expect("the state encodes");
    let text = String::from_utf8(bytes.clone()).expect("canonical JSON is text");
    assert!(text.contains("\"government\":{\"body\":"));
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
