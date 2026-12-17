//! Parties, lines and candidacies (ADR364 R11, R16, R17; design B.9.1, B.9.2, D.2, F.3 step 10):
//! a party is a line and never an organization, a seat carries the line it was won on, the Wayne
//! County Commission opens 14 to 1 by line, the calendar holds the qualifying period and the
//! nominees' news, and Michigan's election law is a set of rows no body can write.
//!
//! The organizations' identities below are fixtures of these tests.
use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    Body, Candidacy, CountyElectionCalendar, ElectionCycle, ElectionLawRow, ElectionRule, Filing,
    GovernmentError, LawJurisdiction, Lever, Nomination, Party, PartyLine, PartyTerms, Road, Seat,
    MICHIGAN, MICHIGAN_QUALIFYING_PETITION_MINIMUM, WAYNE_COUNTY,
};

const BODY_DOMAIN: &[u8] = b"babylon.government-body.v1\0";
const WAYNE: LawJurisdiction = LawJurisdiction::Place(WAYNE_COUNTY);
/// The organization that holds the owners' seats.
const INCUMBENTS: u64 = 900;
/// The player's organization.
const ORGANIZATION: u64 = 7;

/// Michigan's two parties, both nominating at the August primary.
fn parties() -> Vec<Party> {
    practice_contract::michigan_parties()
}

/// The Commission's parties, its lines as the game opens, and the petition's signatures.
fn wayne() -> PartyTerms {
    PartyTerms::new(
        parties(),
        practice_contract::wayne_county_commission_opening_lines(),
        MICHIGAN_QUALIFYING_PETITION_MINIMUM,
    )
    .expect("the Commission's parties")
}

/// The Commission as the game opens, every seat on its line.
fn opening() -> Body {
    Body::opening_on_lines(
        WAYNE,
        practice_contract::wayne_county_commission_terms(),
        INCUMBENTS,
        1,
        53,
        &wayne(),
    )
    .expect("the body opens on its lines")
}

#[test]
fn a_party_is_a_line_with_a_number_a_name_and_a_standing() {
    assert_eq!(
        PartyLine::ALL,
        [PartyLine::LargerParty, PartyLine::SmallerParty]
    );
    for (line, number, slug, name) in [
        (
            PartyLine::LargerParty,
            1,
            "larger_party",
            "the larger party",
        ),
        (
            PartyLine::SmallerParty,
            2,
            "smaller_party",
            "the smaller party",
        ),
    ] {
        assert_eq!(line.number(), number);
        assert_eq!(line.slug(), slug);
        assert_eq!(line.name(), name, "named by kind, never by its real name");
        assert_eq!(slug.parse::<PartyLine>(), Ok(line));
        assert_eq!(line.to_string(), slug);
    }
    assert_eq!(
        parties(),
        vec![
            Party {
                line: PartyLine::LargerParty,
                nominates: Nomination::Primary,
            },
            Party {
                line: PartyLine::SmallerParty,
                nominates: Nomination::Primary,
            },
        ],
        "MCL 168.532: both parties took 5 per cent of the vote for Secretary of State"
    );
}

#[test]
fn an_unknown_line_is_refused_by_name() {
    for slug in ["green_party", "Larger_party", "", "larger party"] {
        assert_eq!(
            slug.parse::<PartyLine>(),
            Err(GovernmentError::LineNotListed),
            "{slug:?}"
        );
    }
    let bytes = practice_contract::encode_body(&opening()).expect("the body encodes");
    let text = String::from_utf8(bytes[BODY_DOMAIN.len()..].to_vec()).expect("JSON text");
    let unknown = text.replacen("\"larger_party\"", "\"green_party\"", 1);
    let mut spelled = BODY_DOMAIN.to_vec();
    spelled.extend_from_slice(unknown.as_bytes());
    assert_eq!(
        practice_contract::decode_body(&spelled),
        Err(GovernmentError::Codec),
        "a line off the list has no bytes"
    );
    let only_the_larger = vec![Party {
        line: PartyLine::LargerParty,
        nominates: Nomination::Primary,
    }];
    assert_eq!(
        PartyTerms::new(
            only_the_larger,
            practice_contract::wayne_county_commission_opening_lines(),
            MICHIGAN_QUALIFYING_PETITION_MINIMUM,
        ),
        Err(GovernmentError::LineNotListed),
        "a seat opens on the line of a party the game holds"
    );
}

#[test]
fn party_terms_the_body_cannot_hold_are_refused() {
    let lines = practice_contract::wayne_county_commission_opening_lines;
    let twice = vec![parties()[0], parties()[0]];
    let backwards = vec![parties()[1], parties()[0]];
    for refused in [twice, backwards, Vec::new()] {
        assert_eq!(
            PartyTerms::new(refused, lines(), MICHIGAN_QUALIFYING_PETITION_MINIMUM),
            Err(GovernmentError::PartiesNotCanonical)
        );
    }
    assert_eq!(
        PartyTerms::new(parties(), lines(), 0),
        Err(GovernmentError::InvalidPetition),
        "MCL 168.590: no fee stands in place of the petition, so it has signatures"
    );
    let mut short = lines();
    short.pop();
    let terms = PartyTerms::new(parties(), short, MICHIGAN_QUALIFYING_PETITION_MINIMUM)
        .expect("the terms are of no body yet");
    assert_eq!(
        Body::opening_on_lines(
            WAYNE,
            practice_contract::wayne_county_commission_terms(),
            INCUMBENTS,
            1,
            53,
            &terms,
        ),
        Err(GovernmentError::OpeningLinesShape),
        "one line for each seat"
    );
}

#[test]
fn at_the_opening_district_9_is_on_the_smaller_partys_line_and_the_other_14_on_the_larger() {
    let body = opening();
    assert_eq!(body.validate(), Ok(()));
    for seat in &body.seats {
        let line = if seat.number == 9 {
            PartyLine::SmallerParty
        } else {
            PartyLine::LargerParty
        };
        assert_eq!(
            *seat,
            Seat {
                body: WAYNE,
                number: seat.number,
                organization: INCUMBENTS,
                seated_period: 1,
                term_ends_period: 53,
                seated_by: None,
                line: Some(line),
            },
            "district {}: one organization holds both lines",
            seat.number
        );
    }
    assert_eq!(body.seats_on_line(PartyLine::LargerParty), 14);
    assert_eq!(body.seats_on_line(PartyLine::SmallerParty), 1);
    assert_eq!(body.seats_held_by(INCUMBENTS), 15);
    assert_eq!(body.held_by(), Ok(Some(INCUMBENTS)));
    let lineless = Body::opening(
        WAYNE,
        practice_contract::wayne_county_commission_terms(),
        INCUMBENTS,
        1,
        53,
    )
    .expect("the body opens");
    assert!(
        lineless.seats.iter().all(|seat| seat.line.is_none()),
        "without parties no seat has a line"
    );
}

#[test]
fn a_seats_line_is_in_its_canonical_bytes() {
    let body = opening();
    let bytes = practice_contract::encode_body(&body).expect("the body encodes");
    let text = String::from_utf8_lossy(&bytes);
    assert!(
        text.contains(r#""number":9,"organization":900,"seated_period":1,"term_ends_period":53,"seated_by":null,"line":"smaller_party"}"#),
        "{text}"
    );
    assert_eq!(practice_contract::decode_body(&bytes), Ok(body.clone()));
    let won = body
        .clone()
        .with_seat(Seat {
            organization: ORGANIZATION,
            line: None,
            ..body.seats[2]
        })
        .expect("a seat won without party affiliation");
    let won_bytes = practice_contract::encode_body(&won).expect("the body encodes");
    assert_ne!(won_bytes, bytes, "the line a seat was won on is part of it");
    let text = String::from_utf8_lossy(&won_bytes);
    assert!(
        text.contains(r#""number":3,"organization":7,"seated_period":1,"term_ends_period":53,"seated_by":null}"#),
        "a seat won on no line writes no line: {text}"
    );
    assert_eq!(practice_contract::decode_body(&won_bytes), Ok(won));
    let lineless = Body::opening(
        WAYNE,
        practice_contract::wayne_county_commission_terms(),
        INCUMBENTS,
        1,
        53,
    )
    .expect("the body opens");
    let text = String::from_utf8_lossy(
        &practice_contract::encode_body(&lineless).expect("the body encodes"),
    )
    .into_owned();
    assert!(!text.contains("line"), "{text}");
}

#[test]
fn a_candidacy_names_its_road() {
    let filed = Candidacy {
        organization: ORGANIZATION,
        seat: 3,
        road: Road::Primary(PartyLine::LargerParty),
        filing: Filing::Filed { period: 40 },
    };
    assert_eq!(filed.road.line(), Some(PartyLine::LargerParty));
    assert_eq!(Road::WithoutAffiliation.line(), None);
    assert!(
        Filing::StandsAgain < Filing::Filed { period: 1 },
        "a holder standing again stood before any filing"
    );
    let text = serde_json::to_string(&filed).expect("a candidacy is plain data");
    assert_eq!(
        text,
        r#"{"organization":7,"seat":3,"road":{"primary":"larger_party"},"filing":{"filed":{"period":40}}}"#
    );
    let unaffiliated = Candidacy {
        road: Road::WithoutAffiliation,
        filing: Filing::StandsAgain,
        ..filed
    };
    assert_eq!(
        serde_json::to_string(&unaffiliated).expect("a candidacy is plain data"),
        r#"{"organization":7,"seat":3,"road":"without_affiliation","filing":"stands_again"}"#
    );
}

/// MCL 168.590c: a qualifying petition closes at 4 p.m. on the 110th day before the general
/// election. Worked by hand: 20 July 2028, 15 July 2032, 17 July 2036, 19 July 2040, 21 July 2044.
#[test]
fn qualifying_petitions_close_on_the_110th_day_before_the_general_election() {
    let date = |year, month, day| {
        practice_contract::CivilDate::new(year, month, day).expect("a day of the calendar")
    };
    for (year, closes) in [
        (2028, date(2028, 7, 20)),
        (2032, date(2032, 7, 15)),
        (2036, date(2036, 7, 17)),
        (2040, date(2040, 7, 19)),
        (2044, date(2044, 7, 21)),
    ] {
        assert_eq!(
            practice_contract::michigan_qualifying_deadline(year),
            Ok(closes)
        );
    }
}

/// Design B.7: filing 44, qualifying 47, the primary 47, its nominees news at 48, the count 51
/// and the seating 53 in 2028; the four later cycles in their periods.
#[test]
fn the_calendar_holds_the_qualifying_period_and_the_nominees_news() {
    let calendar = CountyElectionCalendar::new(practice_contract::GOVERNMENT_OPENING, 2024, 4)
        .expect("the terms");
    let cycle = calendar.cycle(2028).expect("the 2028 cycle");
    assert_eq!(
        (
            cycle.filing_closes,
            cycle.qualifying_closes,
            cycle.primary,
            cycle.nominees_news,
            cycle.count,
            cycle.seated
        ),
        (44, 47, 47, 48, 51, 53)
    );
    let cycles = calendar.cycles_through(260).expect("the calendar");
    let expected = [
        (2028, 44, 47, 47, 48, 51, 53),
        (2032, 96, 99, 99, 100, 103, 105),
        (2036, 148, 151, 152, 153, 155, 157),
        (2040, 200, 203, 204, 205, 207, 209),
        (2044, 252, 256, 256, 257, 259, 261),
    ]
    .map(
        |(
            election_year,
            filing_closes,
            qualifying_closes,
            primary,
            nominees_news,
            count,
            seated,
        )| {
            ElectionCycle {
                election_year,
                filing_closes,
                qualifying_closes,
                primary,
                nominees_news,
                count,
                seated,
            }
        },
    );
    assert_eq!(cycles, expected.to_vec());
    for cycle in &cycles {
        assert!(
            cycle.qualifying_closes <= cycle.primary,
            "{}: petitions are checked before the primary is counted",
            cycle.election_year
        );
        assert_eq!(cycle.nominees_news, cycle.primary + 1, "news at N+1");
    }
}

#[test]
fn each_election_law_row_carries_its_source_and_no_body_can_write_it() {
    let rows = practice_contract::michigan_election_law_rows();
    let rules: Vec<ElectionRule> = rows.iter().map(ElectionLawRow::rule).collect();
    assert_eq!(
        rules,
        vec![
            ElectionRule::PartisanOffice,
            ElectionRule::OnePartysTicketInAPrimary,
            ElectionRule::OneLineAtOneElection,
            ElectionRule::NewPartyOnlyStatewide,
        ]
    );
    for (row, source) in
        rows.iter()
            .zip(["MCL 46.411", "MCL 168.576", "MCL 168.695", "MCL 168.685"])
    {
        assert_eq!(row.jurisdiction(), LawJurisdiction::State(MICHIGAN));
        assert!(
            row.source().starts_with(source),
            "{:?} names its source: {}",
            row.rule(),
            row.source()
        );
        assert_eq!(
            row.rule().slug().parse::<Lever>(),
            Err(GovernmentError::LeverNotListed),
            "{:?} is no lever, so no bill can carry it",
            row.rule()
        );
        assert!(
            !row.rule().is_written_by_a_body(),
            "{:?}: the road to change it is the Legislature, closed (D.4)",
            row.rule()
        );
    }
    assert_eq!(
        practice_contract::new_party_road_closed_by(),
        ElectionRule::NewPartyOnlyStatewide,
        "the road of a new party shows as closed, with its row"
    );
}
