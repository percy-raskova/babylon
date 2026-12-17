//! Bodies and seats (ADR364 R1, R2): what passes a bill, what overrides a veto, and who holds a
//! seat.
//!
//! The organizations' identities and the seats' periods below are fixtures of these tests. The
//! calendar that gives a seat its periods is a later step.
use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    Body, BodyTerms, EventId, GovernmentError, LawJurisdiction, Seat, VoteShare, MICHIGAN,
    WAYNE_COUNTY, WAYNE_COUNTY_COMMISSION_SEATS, WAYNE_COUNTY_VETO_OVERRIDE_SHARE,
};

const BODY_DOMAIN: &[u8] = b"babylon.government-body.v1\0";
const WAYNE: LawJurisdiction = LawJurisdiction::Place(WAYNE_COUNTY);
/// The organization that holds the owners' seats.
const INCUMBENTS: u64 = 900;
/// The player's organization.
const ORGANIZATION: u64 = 7;

fn commission() -> BodyTerms {
    practice_contract::wayne_county_commission_terms()
}

fn terms(seats: u16) -> BodyTerms {
    BodyTerms {
        seats,
        veto_override: WAYNE_COUNTY_VETO_OVERRIDE_SHARE,
    }
}

/// The Commission as the game opens: every seat held by the incumbents.
fn opening() -> Body {
    Body::opening(WAYNE, commission(), INCUMBENTS, 1, 53).expect("the body opens")
}

/// The opening Commission after `organization` is seated in the first `won` seats.
fn after_winning(organization: u64, won: usize) -> Body {
    let mut body = opening();
    for seat in body.seats.iter_mut().take(won) {
        seat.organization = organization;
        seat.seated_period = 53;
        seat.term_ends_period = 105;
        seat.seated_by = Some(EventId([5; 32]));
    }
    body
}

#[test]
fn eight_of_fifteen_passes() {
    let commission = commission();
    assert_eq!(commission.seats, 15);
    assert_eq!(WAYNE_COUNTY_COMMISSION_SEATS, 15);
    assert_eq!(commission.votes_to_pass(), Ok(8));
    assert_eq!(commission.passes(7), Ok(false));
    assert_eq!(commission.passes(8), Ok(true));
    assert_eq!(commission.passes(15), Ok(true));
    assert_eq!(
        commission.passes(16),
        Err(GovernmentError::VotesExceedSeats),
        "a body has no more votes than seats"
    );
    for (seats, majority) in [(1, 1), (2, 2), (14, 8), (16, 9)] {
        assert_eq!(
            terms(seats).votes_to_pass(),
            Ok(majority),
            "a majority of {seats} seats is worked out, not stored"
        );
    }
}

#[test]
fn overriding_a_veto_needs_ten() {
    let commission = commission();
    assert_eq!(
        commission.veto_override,
        VoteShare {
            numerator: 2,
            denominator: 3
        }
    );
    assert_eq!(commission.votes_to_override(), Ok(10));
    assert_eq!(
        commission.overrides(8),
        Ok(false),
        "a bill that passes with 8 does not survive the veto"
    );
    assert_eq!(commission.overrides(9), Ok(false));
    assert_eq!(commission.overrides(10), Ok(true));
    assert_eq!(
        commission.overrides(16),
        Err(GovernmentError::VotesExceedSeats)
    );
    for (seats, needed) in [(9, 6), (10, 7), (11, 8), (1, 1)] {
        assert_eq!(
            terms(seats).votes_to_override(),
            Ok(needed),
            "two thirds of {seats}, and a part of a vote is a whole vote"
        );
    }
}

#[test]
fn a_seat_is_held_by_an_organization() {
    let body = opening();
    assert_eq!(body.validate(), Ok(()));
    assert_eq!(body.seats.len(), 15);
    for (index, seat) in body.seats.iter().enumerate() {
        assert_eq!(
            usize::from(seat.number),
            index + 1,
            "seats are numbered from 1"
        );
        assert_eq!(
            *seat,
            Seat {
                body: WAYNE,
                number: seat.number,
                organization: INCUMBENTS,
                seated_period: 1,
                term_ends_period: 53,
                seated_by: None,
                line: None,
            },
            "a seat held as the game opens names its organization and no seating event"
        );
    }
    assert_eq!(body.seats_held_by(INCUMBENTS), 15);
    assert_eq!(body.seats_held_by(ORGANIZATION), 0);
    let body = after_winning(ORGANIZATION, 1);
    assert_eq!(body.validate(), Ok(()));
    assert_eq!(body.seats_held_by(ORGANIZATION), 1);
    assert_eq!(body.seats_held_by(INCUMBENTS), 14);
    assert_eq!(body.seats[0].seated_by, Some(EventId([5; 32])));
    let mut vacant = opening();
    vacant.seats[4].organization = 0;
    assert_eq!(
        vacant.validate(),
        Err(GovernmentError::SeatWithoutHolder),
        "every seat names the organization that holds it"
    );
    assert_eq!(
        Body::opening(WAYNE, commission(), 0, 1, 53),
        Err(GovernmentError::SeatWithoutHolder)
    );
}

#[test]
fn a_body_is_held_by_the_organization_that_can_pass_a_bill_alone() {
    assert_eq!(opening().held_by(), Ok(Some(INCUMBENTS)));
    assert_eq!(
        after_winning(ORGANIZATION, 7).held_by(),
        Ok(Some(INCUMBENTS)),
        "with 7 seats the organization passes nothing alone"
    );
    assert_eq!(
        after_winning(ORGANIZATION, 8).held_by(),
        Ok(Some(ORGANIZATION))
    );
    let mut split = after_winning(ORGANIZATION, 7);
    split.seats[14].organization = 31;
    assert_eq!(
        split.held_by(),
        Ok(None),
        "7, 7 and 1: nobody passes a bill alone"
    );
}

#[test]
fn a_seat_changes_hands_and_the_other_seats_stand() {
    let seat = |number: u16, organization: u64| Seat {
        body: WAYNE,
        number,
        organization,
        seated_period: 53,
        term_ends_period: 105,
        seated_by: Some(EventId([5; 32])),
        line: None,
    };
    let body = opening()
        .with_seat(seat(3, ORGANIZATION))
        .expect("the winner of seat 3 is seated");
    assert_eq!(body.validate(), Ok(()));
    assert_eq!(body.seats[2], seat(3, ORGANIZATION));
    assert_eq!(body.seats_held_by(ORGANIZATION), 1);
    for (before, after) in opening().seats.iter().zip(&body.seats) {
        if after.number != 3 {
            assert_eq!(
                before, after,
                "seat {}: nobody but the seat counted changes hands",
                after.number
            );
        }
    }
    let mut seated = opening();
    for number in 1..=8 {
        seated = seated
            .with_seat(seat(number, ORGANIZATION))
            .expect("a seat of the body");
    }
    assert_eq!(seated.held_by(), Ok(Some(ORGANIZATION)));
    for number in [0, 16] {
        assert_eq!(
            opening().with_seat(seat(number, ORGANIZATION)),
            Err(GovernmentError::NoSuchSeat),
            "the Commission has seats 1 to 15 and no seat {number}"
        );
    }
    assert_eq!(
        opening().with_seat(seat(3, 0)),
        Err(GovernmentError::SeatWithoutHolder)
    );
    assert_eq!(
        opening().with_seat(Seat {
            body: LawJurisdiction::State(MICHIGAN),
            ..seat(3, ORGANIZATION)
        }),
        Err(GovernmentError::SeatOutsideBody)
    );
    assert_eq!(
        opening().with_seat(Seat {
            term_ends_period: 52,
            ..seat(3, ORGANIZATION)
        }),
        Err(GovernmentError::InvalidSeatTerm)
    );
}

#[test]
fn a_malformed_body_is_refused() {
    let good = opening();
    let mut short = good.clone();
    short.seats.pop();
    assert_eq!(short.validate(), Err(GovernmentError::SeatsNotCanonical));
    let mut misnumbered = good.clone();
    misnumbered.seats.swap(0, 1);
    assert_eq!(
        misnumbered.validate(),
        Err(GovernmentError::SeatsNotCanonical)
    );
    let mut elsewhere = good.clone();
    elsewhere.seats[2].body = LawJurisdiction::State(MICHIGAN);
    assert_eq!(elsewhere.validate(), Err(GovernmentError::SeatOutsideBody));
    let mut backwards = good.clone();
    backwards.seats[2].term_ends_period = 0;
    assert_eq!(backwards.validate(), Err(GovernmentError::InvalidSeatTerm));
    let mut unsupported = good.clone();
    unsupported.schema_version += 1;
    assert_eq!(
        unsupported.validate(),
        Err(GovernmentError::UnsupportedSchema)
    );
    assert_eq!(
        unsupported.held_by(),
        Err(GovernmentError::UnsupportedSchema)
    );
    assert_eq!(
        Body::opening(
            LawJurisdiction::Place(*b"2616x"),
            commission(),
            INCUMBENTS,
            1,
            53
        ),
        Err(GovernmentError::InvalidJurisdiction)
    );
    assert_eq!(terms(0).validate(), Err(GovernmentError::InvalidTerms));
    assert_eq!(terms(0).votes_to_pass(), Err(GovernmentError::InvalidTerms));
    for (numerator, denominator) in [(0, 3), (2, 0), (4, 3)] {
        let terms = BodyTerms {
            seats: 15,
            veto_override: VoteShare {
                numerator,
                denominator,
            },
        };
        assert_eq!(
            terms.votes_to_override(),
            Err(GovernmentError::InvalidTerms),
            "{numerator} of {denominator} is no share of a body"
        );
    }
}

#[test]
fn a_body_has_one_spelling_in_bytes() {
    let body = after_winning(ORGANIZATION, 1);
    let bytes = practice_contract::encode_body(&body).expect("the body encodes");
    assert!(bytes.starts_with(BODY_DOMAIN));
    let text = String::from_utf8_lossy(&bytes);
    assert!(
        text.contains(r#""terms":{"seats":15,"veto_override":{"numerator":2,"denominator":3}}"#),
        "{text}"
    );
    assert_eq!(practice_contract::encode_body(&body), Ok(bytes.clone()));
    assert_eq!(practice_contract::decode_body(&bytes), Ok(body.clone()));
    let mut spaced = BODY_DOMAIN.to_vec();
    spaced.push(b' ');
    spaced.extend_from_slice(&bytes[BODY_DOMAIN.len()..]);
    assert_eq!(
        practice_contract::decode_body(&spaced),
        Err(GovernmentError::NonCanonical)
    );
    assert_eq!(
        practice_contract::decode_law_row(&bytes),
        Err(GovernmentError::Codec),
        "a body's bytes are no row of law"
    );
    let mut vacant = body;
    vacant.seats[4].organization = 0;
    assert_eq!(
        practice_contract::encode_body(&vacant),
        Err(GovernmentError::SeatWithoutHolder),
        "a body that is refused has no bytes"
    );
}
