//! The primary count and the standing slate (ADR364 R17 to R19; design B.9.2 to B.9.8, F.3 step
//! 11): who stands where, the August primary, its nominees, the general election they stand in,
//! and the payroll's standing vote, which goes to the organization that holds the body wherever it
//! stands (the owner's ruling of 17 December 2026 on question 5).
//!
//! Every wage, rate, price, hour and count of households below is a fixture of these tests. It is
//! the figure of no county.
use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    Ballot, Band, Body, BodyCount, Candidacy, CountyCrewPay, CountyReviewConfig, CountyReviewCrew,
    CountyReviewGroup, Electorate, EnactingAct, EventId, Filing, FloorStep, GovernmentError,
    GroupKind, HourCharge, LawEffective, LawJurisdiction, LawRegister, LawRow, LawScope, LawValue,
    Lever, Nomination, Nominee, Party, PartyLine, PartyTerms, PayMode, PositionKey, Programme,
    Reach, ReachRow, Road, Roster, RosterGroup, RosterRow, Seat, SeatCount, Slate,
    COUNTY_REVIEW_SCHEMA_VERSION, MICHIGAN_QUALIFYING_PETITION_MINIMUM, WAYNE_COUNTY,
};

const WAYNE: LawJurisdiction = LawJurisdiction::Place(WAYNE_COUNTY);
/// The organization that holds the owners' seats.
const INCUMBENTS: u64 = 900;
/// The player's organization.
const ORGANIZATION: u64 = 7;
/// Three other organizations.
const THIRD: u64 = 31;
const FOURTH: u64 = 44;
const FIFTH: u64 = 55;
const DOLLAR: i128 = 1_000_000;
/// The going wage of the fixture county: an hour is worth 26 dollars.
const GOING_WAGE: i128 = 26 * DOLLAR;
const UNIT_PRICE: i128 = 280 * DOLLAR;
/// The hours one person at work is paid for in a period, at every crew of these tests.
const HOURS: u64 = 100;
const LARGER: PartyLine = PartyLine::LargerParty;
const SMALLER: PartyLine = PartyLine::SmallerParty;

/// Outside the labor force, on no roll: the county pays them nothing.
const NOT_PAID: PositionKey = PositionKey {
    group: 0,
    band: Band::Bottom50,
    crew: None,
    at_work: 0,
    seeking: 0,
    units: 0,
};
/// One relief unit and no work.
const RELIEF: PositionKey = PositionKey {
    units: 1,
    ..NOT_PAID
};
/// One person at work at the clinic, which the county's account funds at 15 dollars an hour.
const CLINIC: PositionKey = PositionKey {
    crew: Some(0),
    at_work: 1,
    ..NOT_PAID
};
/// One person at work at the plant, which the county does not fund.
const PLANT: PositionKey = PositionKey {
    band: Band::Next40,
    crew: Some(1),
    at_work: 1,
    ..NOT_PAID
};

/// A county as a count reads it: in each district 20 households the county does not pay, 10 on
/// relief, 30 at the clinic and 40 at the plant.
struct County {
    config: CountyReviewConfig,
    roster: Roster,
    pay: Vec<CountyCrewPay>,
    free_hours: Vec<u64>,
}

impl County {
    fn electorate(&self) -> Electorate<'_> {
        Electorate {
            config: &self.config,
            roster: &self.roster,
            county_pay: &self.pay,
            free_hours: &self.free_hours,
        }
    }
}

fn usual() -> County {
    let config = CountyReviewConfig {
        schema_version: COUNTY_REVIEW_SCHEMA_VERSION,
        campaign_id: [1; 16],
        actor_id: 9,
        authority_id: [2; 16],
        county: WAYNE_COUNTY,
        administration_label: "Administration".to_owned(),
        claimants_body_label: "Claimants".to_owned(),
        aid_body_label: "Aid".to_owned(),
        public_account_id: [3; 32],
        unit_price_micros: UNIT_PRICE,
        going_wage_micros: GOING_WAGE,
        session_hours: 2,
        bring_hours: 2,
        first_session_period: 1,
        groups: vec![CountyReviewGroup {
            group_id: [1; 32],
            label: "Group 0".to_owned(),
            kind: GroupKind::Ordinary,
            opening_households: 0,
            roll_units: 0,
            has_ownership_income: false,
            receives_mutual_aid: false,
        }],
        crews: (0..2_u8)
            .map(|index| CountyReviewCrew {
                crew_id: [index + 1; 32],
                group: 0,
                site_id: [4; 32],
                unit_id: [5; 32],
                workplace_label: format!("Workplace {index}"),
                pay_mode: PayMode::Wage,
            })
            .collect(),
        content_digest: [8; 32],
        policy_source_digest: [9; 32],
    };
    let positions = [(NOT_PAID, 300), (RELIEF, 150), (CLINIC, 450), (PLANT, 600)];
    let mut rows: Vec<RosterRow> = positions
        .iter()
        .map(|(key, households)| RosterRow {
            key: *key,
            households: *households,
            reached: 0,
        })
        .collect();
    rows.sort_by_key(|row| row.key);
    County {
        config,
        roster: Roster {
            period: 46,
            groups: vec![RosterGroup {
                households: 1_500,
                departed_units: 0,
            }],
            rows,
            away: Vec::new(),
        },
        // The clinic's 450 households of one person at work each, paid HOURS hours a person.
        pay: vec![CountyCrewPay {
            crew: 0,
            hourly_micros: 15 * DOLLAR,
            wages_micros: 15 * DOLLAR * i128::from(HOURS) * 450,
        }],
        free_hours: vec![1_000_000],
    }
}

fn parties() -> PartyTerms {
    PartyTerms::new(
        practice_contract::michigan_parties(),
        practice_contract::wayne_county_commission_opening_lines(),
        MICHIGAN_QUALIFYING_PETITION_MINIMUM,
    )
    .expect("the Commission's parties")
}

/// The Commission as the game opens, on its lines: seat 9 on the smaller party's line.
fn opening() -> Body {
    Body::opening_on_lines(
        WAYNE,
        practice_contract::wayne_county_commission_terms(),
        INCUMBENTS,
        1,
        53,
        &parties(),
    )
    .expect("the body opens on its lines")
}

/// `body` with `organization` seated in `number`, won on `line`.
fn seated(body: Body, number: u16, organization: u64, line: Option<PartyLine>) -> Body {
    body.with_seat(Seat {
        body: WAYNE,
        number,
        organization,
        seated_period: 53,
        term_ends_period: 105,
        seated_by: Some(EventId([5; 32])),
        line,
    })
    .expect("the winner is seated")
}

fn michigan() -> LawRegister {
    LawRegister::new(vec![
        practice_contract::michigan_minimum_wage_row(),
        practice_contract::michigan_local_labour_preemption_row(),
        practice_contract::michigan_public_strike_ban_row(),
    ])
    .expect("Michigan's rows form a register")
}

/// A pledge of a pay floor for the county's own workers.
fn county_floor(dollars: i128) -> LawRow {
    LawRow {
        jurisdiction: WAYNE,
        lever: Lever::CountyPayFloor,
        scope: LawScope::CountyFundedWorkplaces,
        value: LawValue::Floor(vec![FloorStep {
            from_period: 55,
            hourly_micros: dollars * DOLLAR,
        }]),
        band: None,
        effective: LawEffective {
            from: 55,
            until: None,
        },
        enacting_act: EnactingAct::Event(EventId([7; 32])),
    }
}

fn nobody() -> Reach {
    Reach::new(Vec::new()).expect("no reach is a reach")
}

/// `households` of one position, in one district.
fn at_doors(seat: u16, key: PositionKey, households: u64) -> Reach {
    Reach::new(vec![ReachRow {
        seat,
        key,
        households,
    }])
    .expect("a canvass in one district")
}

fn slate(organization: u64, bills: Vec<LawRow>, seats: Vec<u16>, reach: Reach) -> Slate {
    let programme = Programme::new(bills).expect("the bills form a programme");
    Slate::new(organization, programme, seats, reach).expect("the slate is well formed")
}

fn filed(organization: u64, seat: u16, road: Road, period: u64) -> Candidacy {
    Candidacy {
        organization,
        seat,
        road,
        filing: Filing::Filed { period },
    }
}

fn ballot(body: &Body, filed: Vec<Candidacy>) -> Ballot {
    Ballot::new(body, Some(&parties()), INCUMBENTS, filed).expect("the ballot is read")
}

fn primaries(
    county: &County,
    body: &Body,
    ballot: &Ballot,
    slates: &[Slate],
) -> practice_contract::PrimaryCount {
    practice_contract::count_primaries(&county.electorate(), body, &michigan(), ballot, slates)
        .expect("the primaries are counted")
}

/// The count of one contest: the primary of `line` for `seat`, or the general where `line` is none.
fn contest(count: &BodyCount, seat: u16, line: Option<PartyLine>) -> &SeatCount {
    count
        .seats
        .iter()
        .find(|counted| counted.seat == seat && counted.primary == line)
        .expect("the contest was counted")
}

/// `(households, reached, kept, switched, without hours)` of one position in one contest.
fn figures(counted: &SeatCount, key: PositionKey) -> (u64, u64, u64, u64, u64) {
    let row = counted
        .rows
        .iter()
        .find(|row| row.key == key)
        .expect("the district holds the position");
    (
        row.households,
        row.reached,
        row.kept,
        row.switched,
        row.without_hours,
    )
}

fn nominee(seat: u16, line: PartyLine, organization: u64) -> Nominee {
    Nominee {
        seat,
        line,
        organization,
    }
}

#[test]
fn the_incumbents_stand_again_without_an_act() {
    let body = opening();
    let standing = ballot(&body, Vec::new());
    assert_eq!(standing.candidacies().len(), 15);
    for candidacy in standing.candidacies() {
        let line = if candidacy.seat == 9 { SMALLER } else { LARGER };
        assert_eq!(
            *candidacy,
            Candidacy {
                organization: INCUMBENTS,
                seat: candidacy.seat,
                road: Road::Primary(line),
                filing: Filing::StandsAgain,
            },
            "the incumbents stand in the primary of the line they hold the seat on"
        );
    }
    let counted = primaries(&usual(), &body, &standing, &[]);
    assert_eq!(counted.count.seats, Vec::new(), "no primary has two slates");
    assert_eq!(counted.count.hour_charges, Vec::new());
    assert_eq!(
        counted.nominees,
        (1..=15)
            .map(|seat| nominee(seat, if seat == 9 { SMALLER } else { LARGER }, INCUMBENTS))
            .collect::<Vec<Nominee>>()
    );
    let lost = seated(body, 3, ORGANIZATION, Some(LARGER));
    let after = ballot(&lost, Vec::new());
    assert!(
        after
            .candidacies()
            .iter()
            .all(|candidacy| candidacy.seat != 3),
        "an organization that holds a seat stands again only by filing, and the incumbents file \
         against it only by an act"
    );
    let unpartisan = Body::opening(
        WAYNE,
        practice_contract::wayne_county_commission_terms(),
        INCUMBENTS,
        1,
        53,
    )
    .expect("the body opens");
    let without = Ballot::new(&unpartisan, None, INCUMBENTS, Vec::new()).expect("a ballot");
    assert!(without
        .candidacies()
        .iter()
        .all(|candidacy| candidacy.road == Road::WithoutAffiliation));
    assert_eq!(
        without.primaries(),
        Vec::new(),
        "without parties no primary is held"
    );
}

#[test]
fn an_organization_stands_once_for_a_seat_in_a_cycle() {
    let body = opening();
    let refused =
        |filings: Vec<Candidacy>| Ballot::new(&body, Some(&parties()), INCUMBENTS, filings).err();
    assert_eq!(
        refused(vec![
            filed(ORGANIZATION, 3, Road::Primary(LARGER), 40),
            filed(ORGANIZATION, 3, Road::WithoutAffiliation, 46),
        ]),
        Some(GovernmentError::CandidacyTwice),
        "MCL 168.695: one line at one election, applied to the organization that names the person"
    );
    assert_eq!(
        refused(vec![
            filed(ORGANIZATION, 3, Road::Primary(LARGER), 40),
            filed(ORGANIZATION, 3, Road::Primary(SMALLER), 41),
        ]),
        Some(GovernmentError::CandidacyTwice)
    );
    assert_eq!(
        refused(vec![filed(INCUMBENTS, 3, Road::Primary(LARGER), 40)]),
        Some(GovernmentError::CandidacyTwice),
        "the incumbents already stand for every seat they hold"
    );
    assert_eq!(
        refused(vec![filed(ORGANIZATION, 16, Road::Primary(LARGER), 40)]),
        Some(GovernmentError::NoSuchSeat)
    );
    for malformed in [
        filed(0, 3, Road::Primary(LARGER), 40),
        filed(ORGANIZATION, 3, Road::Primary(LARGER), 0),
        Candidacy {
            filing: Filing::StandsAgain,
            ..filed(ORGANIZATION, 3, Road::Primary(LARGER), 40)
        },
    ] {
        assert_eq!(
            refused(vec![malformed]),
            Some(GovernmentError::CandidacyNotCanonical),
            "{malformed:?}"
        );
    }
}

#[test]
fn a_filing_runs_on_a_line_of_the_games_parties() {
    let body = opening();
    let convention = PartyTerms::new(
        vec![
            Party {
                line: LARGER,
                nominates: Nomination::Primary,
            },
            Party {
                line: SMALLER,
                nominates: Nomination::CaucusOrConvention,
            },
        ],
        practice_contract::wayne_county_commission_opening_lines(),
        MICHIGAN_QUALIFYING_PETITION_MINIMUM,
    )
    .expect("a smaller party that nominates by convention");
    assert_eq!(
        Ballot::new(
            &body,
            Some(&convention),
            INCUMBENTS,
            vec![filed(ORGANIZATION, 3, Road::Primary(SMALLER), 40)],
        )
        .err(),
        Some(GovernmentError::NoPrimaryOnLine),
        "MCL 168.532: a party below 5 per cent nominates by caucus or convention"
    );
    let unpartisan = Body::opening(
        WAYNE,
        practice_contract::wayne_county_commission_terms(),
        INCUMBENTS,
        1,
        53,
    )
    .expect("the body opens");
    assert_eq!(
        Ballot::new(
            &unpartisan,
            None,
            INCUMBENTS,
            vec![filed(ORGANIZATION, 3, Road::Primary(LARGER), 40)],
        )
        .err(),
        Some(GovernmentError::LineNotListed),
        "a game without parties has no line to file on"
    );
    assert_eq!(
        Ballot::new(&body, None, INCUMBENTS, Vec::new()).err(),
        Some(GovernmentError::LineNotListed),
        "a seat held on a line needs the game's parties"
    );
    let two_roads = vec![
        filed(ORGANIZATION, 3, Road::Primary(SMALLER), 40),
        filed(ORGANIZATION, 4, Road::WithoutAffiliation, 47),
    ];
    let mut backwards = two_roads.clone();
    backwards.reverse();
    assert_eq!(
        ballot(&body, two_roads),
        ballot(&body, backwards),
        "one road in one district and another in another; the order filings are given in is no \
         part of the ballot"
    );
}

#[test]
fn a_primary_with_one_slate_is_not_counted_and_names_its_nominee() {
    let county = usual();
    let body = opening();
    let filings = ballot(
        &body,
        vec![filed(ORGANIZATION, 3, Road::Primary(SMALLER), 40)],
    );
    let slates = [slate(
        ORGANIZATION,
        vec![county_floor(20)],
        vec![3],
        at_doors(3, CLINIC, 30),
    )];
    let counted = primaries(&county, &body, &filings, &slates);
    assert_eq!(counted.count.seats, Vec::new());
    assert_eq!(counted.count.hour_charges, Vec::new());
    assert!(counted.nominees.contains(&nominee(3, LARGER, INCUMBENTS)));
    assert!(counted
        .nominees
        .contains(&nominee(3, SMALLER, ORGANIZATION)));
    assert_eq!(counted.nominees.len(), 16);
}

#[test]
fn the_payrolls_standing_vote_goes_to_the_bodys_holder_where_it_stands() {
    assert_eq!(
        practice_contract::payroll_standing_vote(Some(INCUMBENTS), &[ORGANIZATION, INCUMBENTS]),
        Some(INCUMBENTS)
    );
    assert_eq!(
        practice_contract::payroll_standing_vote(Some(INCUMBENTS), &[ORGANIZATION, THIRD]),
        None,
        "where the body's holder does not stand, the standing vote goes to nobody"
    );
    assert_eq!(
        practice_contract::payroll_standing_vote(None, &[ORGANIZATION, INCUMBENTS]),
        None,
        "a body nobody holds pays under no majority's appropriation"
    );
    let county = usual();
    // The organization took seat 3 on the larger party's line; the incumbents still hold the
    // body, and file against the seat in the primary of the line they held it on (B.9.7).
    let body = seated(opening(), 3, ORGANIZATION, Some(LARGER));
    let filings = vec![
        filed(ORGANIZATION, 3, Road::Primary(LARGER), 40),
        filed(INCUMBENTS, 3, Road::Primary(LARGER), 44),
    ];
    let slates = [slate(
        ORGANIZATION,
        vec![county_floor(20)],
        vec![3],
        nobody(),
    )];
    let counted = primaries(&county, &body, &ballot(&body, filings.clone()), &slates);
    let seat = contest(&counted.count, 3, Some(LARGER));
    assert_eq!(
        (
            seat.holder,
            seat.standing,
            seat.votes_for(INCUMBENTS),
            seat.votes_for(ORGANIZATION),
            seat.winner
        ),
        (ORGANIZATION, Some(INCUMBENTS), 40, 0, INCUMBENTS),
        "the payroll votes for whoever holds the county, not for its district's seat (E.9)"
    );
    assert_eq!(figures(seat, RELIEF), (10, 0, 10, 0, 0));
    assert_eq!(figures(seat, CLINIC), (30, 0, 30, 0, 0));
    // With 8 seats the organization holds the body, and the payroll's standing vote is its own
    // wherever it stands (E.10).
    let held = (1..=8).fold(opening(), |body, number| {
        seated(body, number, ORGANIZATION, Some(LARGER))
    });
    assert_eq!(held.held_by(), Ok(Some(ORGANIZATION)));
    let slates = [slate(
        ORGANIZATION,
        vec![county_floor(20)],
        vec![3],
        nobody(),
    )];
    let counted = primaries(&county, &held, &ballot(&held, filings), &slates);
    let seat = contest(&counted.count, 3, Some(LARGER));
    assert_eq!(
        (
            seat.standing,
            seat.votes_for(ORGANIZATION),
            seat.votes_for(INCUMBENTS),
            seat.winner
        ),
        (Some(ORGANIZATION), 40, 0, ORGANIZATION)
    );
    // Where the body's holder does not stand on the ballot, the households the county pays and
    // nobody reached have nothing they can count on, and do not vote.
    let body = seated(opening(), 3, ORGANIZATION, Some(SMALLER));
    let filings = ballot(
        &body,
        vec![
            filed(ORGANIZATION, 3, Road::Primary(SMALLER), 40),
            filed(THIRD, 3, Road::WithoutAffiliation, 46),
        ],
    );
    let slates = [
        slate(ORGANIZATION, Vec::new(), vec![3], nobody()),
        slate(THIRD, Vec::new(), vec![3], nobody()),
    ];
    let counted = primaries(&county, &body, &filings, &slates);
    let general = practice_contract::count_general(
        &county.electorate(),
        &body,
        &michigan(),
        &filings,
        &counted.nominees,
        &slates,
    )
    .expect("the general is counted");
    let seat = contest(&general.count, 3, None);
    assert_eq!(seat.standing, None);
    assert_eq!(
        (
            seat.votes_for(ORGANIZATION),
            seat.votes_for(THIRD),
            seat.winner
        ),
        (0, 0, ORGANIZATION),
        "nobody votes, and a tie keeps the holder"
    );
    assert_eq!(figures(seat, CLINIC), (30, 0, 0, 0, 0));
}

#[test]
fn a_household_votes_in_one_primary_at_most_the_one_whose_contest_moves_it_most() {
    let county = usual();
    let body = opening();
    let filings = ballot(
        &body,
        vec![
            filed(ORGANIZATION, 1, Road::Primary(LARGER), 40),
            filed(THIRD, 1, Road::Primary(SMALLER), 40),
            filed(FOURTH, 1, Road::Primary(SMALLER), 41),
        ],
    );
    let with_floor = |dollars: i128| {
        [
            slate(ORGANIZATION, Vec::new(), vec![1], nobody()),
            slate(
                THIRD,
                vec![county_floor(dollars)],
                vec![1],
                at_doors(1, CLINIC, 30),
            ),
            slate(FOURTH, Vec::new(), vec![1], nobody()),
        ]
    };
    let counted = primaries(&county, &body, &filings, &with_floor(20));
    let larger = contest(&counted.count, 1, Some(LARGER));
    let smaller = contest(&counted.count, 1, Some(SMALLER));
    assert_eq!(
        figures(larger, CLINIC),
        (30, 0, 0, 0, 0),
        "the clinic's households gain more in the smaller party's primary than they keep in the \
         larger's (MCL 168.576: one party's ticket)"
    );
    assert_eq!(figures(smaller, CLINIC), (30, 30, 0, 30, 0));
    assert_eq!(
        figures(larger, RELIEF),
        (10, 0, 10, 0, 0),
        "a relief unit is at stake only where the payroll's standing slate stands"
    );
    assert_eq!(figures(smaller, RELIEF), (10, 0, 0, 0, 0));
    assert_eq!(
        (larger.votes_for(INCUMBENTS), smaller.votes_for(THIRD)),
        (10, 30)
    );
    assert_eq!(
        counted.count.hour_charges,
        vec![HourCharge {
            group: 0,
            hours: 40
        }],
        "each household votes once, in one primary"
    );
    assert!(counted.nominees.contains(&nominee(1, LARGER, INCUMBENTS)));
    assert!(counted.nominees.contains(&nominee(1, SMALLER, THIRD)));
    let level = primaries(&county, &body, &filings, &with_floor(15));
    assert_eq!(
        figures(contest(&level.count, 1, Some(LARGER)), CLINIC),
        (30, 0, 30, 0, 0),
        "a floor at the crew's rate moves the clinic as much as the payroll does: of two \
         primaries that move a household alike it takes the larger party's ballot, first on the \
         list"
    );
}

#[test]
fn a_general_with_one_slate_takes_the_seat_without_a_count() {
    let county = usual();
    let body = opening();
    let filings = ballot(
        &body,
        vec![filed(ORGANIZATION, 3, Road::Primary(LARGER), 40)],
    );
    let slates = [slate(
        ORGANIZATION,
        vec![county_floor(20)],
        vec![3],
        at_doors(3, CLINIC, 30),
    )];
    let counted = primaries(&county, &body, &filings, &slates);
    let primary = contest(&counted.count, 3, Some(LARGER));
    assert_eq!(
        (
            primary.votes_for(INCUMBENTS),
            primary.votes_for(ORGANIZATION),
            primary.winner
        ),
        (10, 30, ORGANIZATION),
        "the road through the larger party is decided in August"
    );
    let general = practice_contract::count_general(
        &county.electorate(),
        &body,
        &michigan(),
        &filings,
        &counted.nominees,
        &slates,
    )
    .expect("the general is counted");
    assert_eq!(general.count.seats, Vec::new(), "every seat has one slate");
    assert_eq!(general.count.hour_charges, Vec::new());
    assert_eq!(general.unopposed.len(), 15);
    let third = general
        .unopposed
        .iter()
        .find(|elected| elected.seat == 3)
        .expect("seat 3 is taken");
    assert_eq!(
        (third.organization, third.line),
        (ORGANIZATION, Some(LARGER))
    );
}

#[test]
fn a_tie_keeps_the_holder_and_otherwise_goes_to_the_first_filed_then_the_lower_number() {
    let county = usual();
    let body = opening();
    let canvass = |households: u64| {
        let filings = ballot(
            &body,
            vec![filed(ORGANIZATION, 3, Road::Primary(LARGER), 40)],
        );
        let slates = [slate(
            ORGANIZATION,
            vec![county_floor(20)],
            vec![3],
            at_doors(3, CLINIC, households),
        )];
        primaries(&county, &body, &filings, &slates)
    };
    let tied = canvass(20);
    let seat = contest(&tied.count, 3, Some(LARGER));
    assert_eq!(
        (
            seat.votes_for(INCUMBENTS),
            seat.votes_for(ORGANIZATION),
            seat.winner
        ),
        (20, 20, INCUMBENTS),
        "a tie keeps the holder"
    );
    let won = canvass(21);
    assert_eq!(contest(&won.count, 3, Some(LARGER)).winner, ORGANIZATION);
    let without_the_holder = |third_filed: u64| {
        let filings = ballot(
            &body,
            vec![
                filed(ORGANIZATION, 3, Road::Primary(SMALLER), 40),
                filed(THIRD, 3, Road::Primary(SMALLER), third_filed),
            ],
        );
        let slates = [
            slate(ORGANIZATION, Vec::new(), vec![3], nobody()),
            slate(THIRD, Vec::new(), vec![3], nobody()),
        ];
        let counted = primaries(&county, &body, &filings, &slates);
        contest(&counted.count, 3, Some(SMALLER)).winner
    };
    assert_eq!(
        without_the_holder(39),
        THIRD,
        "where the holder does not stand, the slate that filed first"
    );
    assert_eq!(without_the_holder(41), ORGANIZATION);
    assert_eq!(
        without_the_holder(40),
        ORGANIZATION,
        "filed in one period: the lower organization number"
    );
}

/// What a count says with every label taken off: for each contest, its seat, holder, standing
/// slate, each slate's votes by organization, its rows and its winner.
fn unlabelled(count: &BodyCount) -> Vec<String> {
    count
        .seats
        .iter()
        .map(|seat| {
            let votes: Vec<(u64, u64)> = seat
                .slates
                .iter()
                .map(|slate| (slate.organization, slate.votes))
                .collect();
            format!(
                "{} {} {:?} {votes:?} {:?} {} {:?}",
                seat.seat, seat.holder, seat.standing, seat.rows, seat.winner, count.hour_charges
            )
        })
        .collect()
}

/// The slate of the line test: the organization's floor, known to 21 of the clinic's 30
/// households in district 3.
fn canvassed() -> [Slate; 1] {
    [slate(
        ORGANIZATION,
        vec![county_floor(20)],
        vec![3],
        at_doors(3, CLINIC, 21),
    )]
}

/// The Commission opened with every seat on `lines`, and the organization's filing for seat 3 on
/// `road`.
fn filed_on(lines: Option<[PartyLine; 15]>, road: Road) -> (Body, Ballot) {
    let commission = practice_contract::wayne_county_commission_terms();
    let Some(lines) = lines else {
        let body = Body::opening(WAYNE, commission, INCUMBENTS, 1, 53).expect("the body opens");
        let filings = Ballot::new(
            &body,
            None,
            INCUMBENTS,
            vec![filed(ORGANIZATION, 3, road, 40)],
        )
        .expect("the ballot");
        return (body, filings);
    };
    let terms = PartyTerms::new(
        practice_contract::michigan_parties(),
        lines.to_vec(),
        MICHIGAN_QUALIFYING_PETITION_MINIMUM,
    )
    .expect("the parties");
    let body = Body::opening_on_lines(WAYNE, commission, INCUMBENTS, 1, 53, &terms)
        .expect("the body opens");
    let filings = Ballot::new(
        &body,
        Some(&terms),
        INCUMBENTS,
        vec![filed(ORGANIZATION, 3, road, 40)],
    )
    .expect("the ballot");
    (body, filings)
}

/// The general election after the primaries, with the Commission on `lines` and the organization
/// on `road`.
fn general_on(lines: Option<[PartyLine; 15]>, road: Road) -> practice_contract::GeneralCount {
    let county = usual();
    let (body, filings) = filed_on(lines, road);
    let counted = primaries(&county, &body, &filings, &canvassed());
    practice_contract::count_general(
        &county.electorate(),
        &body,
        &michigan(),
        &filings,
        &counted.nominees,
        &canvassed(),
    )
    .expect("the general")
}

/// Design B.9.8, the line test: give every slate of a count another party's line, or none. The
/// count must not change, because no household's vote follows a label. Here the general: the
/// incumbents as one line's nominee, the organization on the other or on none.
#[test]
fn relabelling_every_slates_line_leaves_the_count_unchanged() {
    let larger = Some([LARGER; 15]);
    let smaller = Some([SMALLER; 15]);
    let reference = general_on(larger, Road::Primary(SMALLER));
    let seat = contest(&reference.count, 3, None);
    assert_eq!(
        (
            seat.votes_for(INCUMBENTS),
            seat.votes_for(ORGANIZATION),
            seat.winner
        ),
        (19, 21, ORGANIZATION)
    );
    for (lines, road) in [
        (smaller, Road::Primary(LARGER)),
        (larger, Road::WithoutAffiliation),
        (smaller, Road::WithoutAffiliation),
    ] {
        let relabelled = general_on(lines, road);
        assert_eq!(
            unlabelled(&relabelled.count),
            unlabelled(&reference.count),
            "{road:?} against the incumbents on {lines:?}"
        );
        assert_ne!(relabelled.count, reference.count, "only the labels differ");
    }
    assert_eq!(
        unlabelled(&general_on(None, Road::WithoutAffiliation).count),
        unlabelled(&reference.count),
        "a game without parties counts the same"
    );
}

/// The line test in August: the organization in the primary of the line the incumbents hold the
/// seat on, whichever line that is.
#[test]
fn relabelling_every_slates_line_leaves_the_primary_unchanged() {
    let county = usual();
    let primary_on = |lines: [PartyLine; 15], line: PartyLine| {
        let (body, filings) = filed_on(Some(lines), Road::Primary(line));
        primaries(&county, &body, &filings, &canvassed())
    };
    let reference = primary_on([LARGER; 15], LARGER);
    let relabelled = primary_on([SMALLER; 15], SMALLER);
    assert_eq!(unlabelled(&relabelled.count), unlabelled(&reference.count));
    assert_ne!(relabelled.count, reference.count, "only the labels differ");
    assert_eq!(
        contest(&reference.count, 3, Some(LARGER)).winner,
        ORGANIZATION
    );
}

#[test]
fn a_primarys_hours_are_its_own_and_the_generals_are_its_own() {
    let county = usual();
    let body = opening();
    let filings = ballot(
        &body,
        vec![filed(ORGANIZATION, 3, Road::Primary(SMALLER), 40)],
    );
    let slates = [slate(
        ORGANIZATION,
        vec![county_floor(20)],
        vec![3],
        at_doors(3, CLINIC, 21),
    )];
    let counted = primaries(&county, &body, &filings, &slates);
    assert_eq!(
        counted.count.hour_charges,
        Vec::new(),
        "neither primary of seat 3 has two slates, so nobody spends an hour in August"
    );
    let general = practice_contract::count_general(
        &county.electorate(),
        &body,
        &michigan(),
        &filings,
        &counted.nominees,
        &slates,
    )
    .expect("the general");
    assert_eq!(
        general.count.hour_charges,
        vec![HourCharge {
            group: 0,
            hours: 40
        }],
        "the general's votes cost the general's hours"
    );
    let contested = ballot(
        &body,
        vec![filed(ORGANIZATION, 3, Road::Primary(LARGER), 40)],
    );
    let counted = primaries(&county, &body, &contested, &slates);
    assert_eq!(
        counted.count.hour_charges,
        vec![HourCharge {
            group: 0,
            hours: 40
        }],
        "the primary's votes cost the primary's hours, charged in its period by the caller"
    );
    let mut short = usual();
    short.free_hours = vec![25];
    let cut = primaries(&short, &body, &contested, &slates);
    assert_eq!(
        cut.count.hour_charges,
        vec![HourCharge {
            group: 0,
            hours: 25
        }],
        "votes stop when the group's hours run out"
    );
    assert_eq!(
        figures(contest(&cut.count, 3, Some(LARGER)), PLANT),
        (40, 0, 0, 0, 0)
    );
}

#[test]
fn one_state_gives_one_count_of_the_primaries() {
    let county = usual();
    let body = opening();
    let filings = vec![
        filed(ORGANIZATION, 1, Road::Primary(LARGER), 40),
        filed(THIRD, 2, Road::Primary(LARGER), 41),
        filed(ORGANIZATION, 2, Road::WithoutAffiliation, 46),
    ];
    let first = [
        slate(
            ORGANIZATION,
            vec![county_floor(20)],
            vec![1, 2],
            Reach::new(vec![
                ReachRow {
                    seat: 1,
                    key: CLINIC,
                    households: 25,
                },
                ReachRow {
                    seat: 2,
                    key: CLINIC,
                    households: 4,
                },
            ])
            .expect("a reach"),
        ),
        slate(
            THIRD,
            vec![county_floor(18)],
            vec![2],
            at_doors(2, RELIEF, 3),
        ),
    ];
    let mut second = first.clone();
    second.reverse();
    let mut reversed = filings.clone();
    reversed.reverse();
    let held = primaries(&county, &body, &ballot(&body, filings.clone()), &first);
    let again = primaries(&county, &body, &ballot(&body, reversed), &second);
    let bytes = |counted: &practice_contract::PrimaryCount| {
        serde_json::to_vec(counted).expect("a count is plain data")
    };
    assert_eq!(bytes(&again), bytes(&held));
    assert_eq!(
        held.count
            .seats
            .iter()
            .map(|seat| (seat.seat, seat.primary, seat.winner))
            .collect::<Vec<_>>(),
        vec![
            (1, Some(LARGER), ORGANIZATION),
            (2, Some(LARGER), INCUMBENTS)
        ]
    );
}

#[test]
fn a_ballot_the_primary_cannot_read_is_refused() {
    let county = usual();
    let body = opening();
    let filings = ballot(
        &body,
        vec![
            filed(ORGANIZATION, 1, Road::Primary(LARGER), 40),
            filed(THIRD, 1, Road::Primary(SMALLER), 40),
            filed(FOURTH, 1, Road::Primary(SMALLER), 41),
        ],
    );
    let count = |slates: &[Slate]| {
        practice_contract::count_primaries(
            &county.electorate(),
            &body,
            &michigan(),
            &filings,
            slates,
        )
        .err()
    };
    assert_eq!(
        count(&[slate(ORGANIZATION, Vec::new(), vec![1, 2], nobody())]),
        Some(GovernmentError::SlateNotOnBallot),
        "a slate's seats are the seats its organization filed for"
    );
    assert_eq!(
        count(&[slate(FIFTH, Vec::new(), vec![1], nobody())]),
        Some(GovernmentError::SlateNotOnBallot),
        "a slate of an organization that filed for nothing"
    );
    assert_eq!(
        count(&[
            slate(ORGANIZATION, Vec::new(), vec![1], nobody()),
            slate(ORGANIZATION, Vec::new(), vec![1], nobody()),
        ]),
        Some(GovernmentError::SlateGivenTwice)
    );
    assert_eq!(
        count(&[
            slate(ORGANIZATION, Vec::new(), vec![1], at_doors(1, CLINIC, 3)),
            slate(THIRD, Vec::new(), vec![1], at_doors(1, CLINIC, 3)),
        ]),
        Some(GovernmentError::ReachOfTwoSlates),
        "two slates of one seat's ballots reached one position in its district"
    );

    assert_eq!(
        count(&[
            slate(ORGANIZATION, Vec::new(), vec![1], at_doors(1, CLINIC, 3)),
            slate(THIRD, Vec::new(), vec![1], at_doors(1, RELIEF, 3)),
        ]),
        None
    );
    let general = |nominees: &[Nominee]| {
        practice_contract::count_general(
            &county.electorate(),
            &body,
            &michigan(),
            &filings,
            nominees,
            &[],
        )
        .err()
    };
    let mut nominees: Vec<Nominee> = (1..=15)
        .map(|seat| nominee(seat, if seat == 9 { SMALLER } else { LARGER }, INCUMBENTS))
        .collect();
    nominees.push(nominee(1, SMALLER, THIRD));
    nominees.sort_by_key(|nominee| (nominee.seat, nominee.line));
    assert_eq!(general(&nominees), None);
    let mut stranger = nominees.clone();
    stranger[0].organization = FOURTH;
    assert_eq!(
        general(&stranger),
        Some(GovernmentError::NomineesNotOfBallot),
        "a nominee stood in its line's primary"
    );
    let mut missing = nominees.clone();
    missing.remove(1);
    assert_eq!(
        general(&missing),
        Some(GovernmentError::NomineesNotOfBallot),
        "every primary of the ballot names its nominee"
    );
    let mut twice = nominees;
    twice.push(nominee(1, LARGER, ORGANIZATION));
    assert_eq!(
        general(&twice),
        Some(GovernmentError::NomineesNotOfBallot),
        "a line has one nominee for a seat"
    );
}
