//! The count (ADR364 R3 to R6; design B.1 to B.5): the electorate of a district, what a household
//! knows, the one rule, the hours a vote costs, and who takes a seat.
//!
//! Every wage, rate, price, hour and count of households below is a fixture of these tests. It is
//! the figure of no county.
use std::collections::BTreeMap;

use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    AwayRow, Band, Body, BodyCount, CountyCrewPay, CountyDebtOrder, CountyReviewConfig,
    CountyReviewCrew, CountyReviewError, CountyReviewGroup, Electorate, EnactingAct, EventId,
    FloorStep, GovernmentError, GroupKind, HourCharge, HouseholdPay, LawEffective, LawJurisdiction,
    LawRegister, LawRow, LawScope, LawValue, Lever, PayMode, PositionKey, Programme, Reach,
    ReachRow, ReliefStep, Roster, RosterGroup, RosterRow, RowCount, Seat, Slate,
    COMPARISON_PERIODS, COUNTY_REVIEW_SCHEMA_VERSION, MICHIGAN, VOTE_HOURS, WAYNE_COUNTY,
};

const WAYNE: LawJurisdiction = LawJurisdiction::Place(WAYNE_COUNTY);
/// The organization that holds the owners' seats.
const INCUMBENTS: u64 = 900;
/// The player's organization.
const ORGANIZATION: u64 = 7;
/// Another organization.
const THIRD: u64 = 31;
const DOLLAR: i128 = 1_000_000;
/// The going wage of the fixture county: an hour is worth 26 dollars.
const GOING_WAGE: i128 = 26 * DOLLAR;
const UNIT_PRICE: i128 = 280 * DOLLAR;
/// The hours one person at work is paid for in a period, at every crew of these tests.
const HOURS: u64 = 100;
const SEATS: u16 = 15;
const B50: Band = Band::Bottom50;
const N40: Band = Band::Next40;

/// A county as a count reads it.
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

fn config(groups: usize, crew_groups: &[u32]) -> CountyReviewConfig {
    CountyReviewConfig {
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
        groups: (0..groups)
            .map(|index| CountyReviewGroup {
                group_id: [u8::try_from(index).expect("few groups") + 1; 32],
                label: format!("Group {index}"),
                kind: GroupKind::Ordinary,
                opening_households: 0,
                roll_units: 0,
                has_ownership_income: false,
                receives_mutual_aid: false,
            })
            .collect(),
        crews: crew_groups
            .iter()
            .enumerate()
            .map(|(index, group)| CountyReviewCrew {
                crew_id: [u8::try_from(index).expect("few crews") + 1; 32],
                group: *group,
                site_id: [4; 32],
                unit_id: [5; 32],
                workplace_label: format!("Workplace {index}"),
                pay_mode: PayMode::Wage,
            })
            .collect(),
        content_digest: [8; 32],
        policy_source_digest: [9; 32],
    }
}

/// A county from the group of each crew, the households at each position, the hourly rate in
/// dollars of each crew the county's account funds, and each group's free hours.
fn county(
    crew_groups: &[u32],
    positions: &[(PositionKey, u64)],
    funded: &[(u32, i128)],
    free_hours: &[u64],
) -> County {
    let config = config(free_hours.len(), crew_groups);
    let mut groups = vec![
        RosterGroup {
            households: 0,
            departed_units: 0,
        };
        free_hours.len()
    ];
    let mut rows = Vec::new();
    for (key, households) in positions {
        groups[usize::try_from(key.group).expect("a small group")].households += households;
        rows.push(RosterRow {
            key: *key,
            households: *households,
            reached: 0,
        });
    }
    rows.sort_by_key(|row| row.key);
    County {
        config,
        roster: Roster {
            period: 50,
            groups,
            rows,
            away: Vec::new(),
        },
        pay: funded
            .iter()
            .map(|(crew, dollars)| CountyCrewPay {
                crew: *crew,
                hourly_micros: dollars * DOLLAR,
                wages_micros: dollars * DOLLAR * i128::from(HOURS) * people(positions, *crew),
            })
            .collect(),
        free_hours: free_hours.to_vec(),
    }
}

/// The people at work in `crew` at `positions`.
fn people(positions: &[(PositionKey, u64)], crew: u32) -> i128 {
    positions
        .iter()
        .filter(|(key, _)| key.crew == Some(crew))
        .map(|(key, households)| i128::from(key.at_work) * i128::from(*households))
        .sum()
}

/// Outside the labor force, on no roll: the county pays them nothing.
const NOT_PAID: PositionKey = PositionKey {
    group: 0,
    band: B50,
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
    band: N40,
    crew: Some(1),
    at_work: 1,
    ..NOT_PAID
};

/// The county of the table in B.3: in each district 20, 10, 30 and 40 households.
fn usual() -> County {
    county(
        &[0, 0],
        &[(NOT_PAID, 300), (RELIEF, 150), (CLINIC, 450), (PLANT, 600)],
        &[(0, 15)],
        &[1_000_000],
    )
}

fn opening() -> Body {
    Body::opening(
        WAYNE,
        practice_contract::wayne_county_commission_terms(),
        INCUMBENTS,
        1,
        53,
    )
    .expect("the body opens")
}

fn michigan() -> LawRegister {
    LawRegister::new(vec![
        practice_contract::michigan_minimum_wage_row(),
        practice_contract::michigan_local_labour_preemption_row(),
        practice_contract::michigan_public_strike_ban_row(),
    ])
    .expect("Michigan's rows form a register")
}

fn floor_bill(lever: Lever, scope: LawScope, hourly_micros: i128) -> LawRow {
    LawRow {
        jurisdiction: WAYNE,
        lever,
        scope,
        value: LawValue::Floor(vec![FloorStep {
            from_period: 55,
            hourly_micros,
        }]),
        band: None,
        effective: LawEffective {
            from: 55,
            until: None,
        },
        enacting_act: EnactingAct::Event(EventId([7; 32])),
    }
}

/// A pledge of a pay floor for the county's own workers.
fn county_floor(hourly_micros: i128) -> LawRow {
    floor_bill(
        Lever::CountyPayFloor,
        LawScope::CountyFundedWorkplaces,
        hourly_micros,
    )
}

fn all_seats() -> Vec<u16> {
    (1..=SEATS).collect()
}

fn slate(organization: u64, bills: Vec<LawRow>, seats: Vec<u16>, reach: Reach) -> Slate {
    let programme = Programme::new(bills).expect("the bills form a programme");
    Slate::new(organization, programme, seats, reach).expect("the slate is well formed")
}

fn nobody() -> Reach {
    Reach::new(Vec::new()).expect("no reach is a reach")
}

/// Every household of the county knows the programme.
fn everybody(county: &County) -> Reach {
    let rows: Vec<(PositionKey, u64)> = county
        .roster
        .rows
        .iter()
        .map(|row| (row.key, row.households))
        .collect();
    Reach::county_wide(SEATS, &rows).expect("a reach of every household")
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

fn count_under(
    county: &County,
    body: &Body,
    register: &LawRegister,
    slates: &[Slate],
) -> Result<BodyCount, GovernmentError> {
    practice_contract::count_body(&county.electorate(), body, register, slates)
}

fn count(county: &County, slates: &[Slate]) -> BodyCount {
    count_under(county, &opening(), &michigan(), slates).expect("the count is held")
}

/// The count of one position in one district.
fn row(count: &BodyCount, seat: u16, key: PositionKey) -> RowCount {
    let seat_count = count
        .seats
        .iter()
        .find(|counted| counted.seat == seat)
        .expect("the seat was counted");
    *seat_count
        .rows
        .iter()
        .find(|row| row.key == key)
        .expect("the district holds the position")
}

/// `(households, reached, kept, switched, without hours)`.
fn figures(row: RowCount) -> (u64, u64, u64, u64, u64) {
    (
        row.households,
        row.reached,
        row.kept,
        row.switched,
        row.without_hours,
    )
}

/// Every vote for a challenger, over the seats counted.
fn switched(count: &BodyCount) -> u64 {
    count
        .seats
        .iter()
        .flat_map(|seat| &seat.rows)
        .map(|row| row.switched)
        .sum()
}

#[test]
fn a_vote_costs_one_hour_and_a_comparison_runs_a_year() {
    assert_eq!(VOTE_HOURS, 1);
    assert_eq!(COMPARISON_PERIODS, 13);
}

#[test]
fn a_household_the_county_does_not_pay_and_nobody_reached_does_not_vote() {
    let held = count(
        &usual(),
        &[slate(
            ORGANIZATION,
            vec![county_floor(20 * DOLLAR)],
            all_seats(),
            nobody(),
        )],
    );
    assert_eq!(
        figures(row(&held, 1, NOT_PAID)),
        (20, 0, 0, 0, 0),
        "nothing in its books comes from the county under either slate"
    );
    assert_eq!(
        figures(row(&held, 1, PLANT)),
        (40, 0, 0, 0, 0),
        "pay from a workplace the county does not fund is no pay from the county"
    );
}

#[test]
fn a_household_the_county_pays_and_nobody_reached_votes_for_the_holder() {
    let held = count(
        &usual(),
        &[slate(
            ORGANIZATION,
            vec![county_floor(20 * DOLLAR)],
            all_seats(),
            nobody(),
        )],
    );
    assert_eq!(
        figures(row(&held, 1, RELIEF)),
        (10, 0, 10, 0, 0),
        "a relief unit is something, and the unknown slate offers nothing it can count"
    );
    assert_eq!(figures(row(&held, 1, CLINIC)), (30, 0, 30, 0, 0));
    for seat in &held.seats {
        assert_eq!(
            (
                seat.votes_for(INCUMBENTS),
                seat.votes_for(ORGANIZATION),
                seat.winner
            ),
            (40, 0, INCUMBENTS),
            "seat {}: the county's own payroll is the holder's standing vote",
            seat.seat
        );
    }
}

#[test]
fn a_reached_household_the_programme_pays_more_votes_for_the_challenger() {
    let county = usual();
    let held = count(
        &county,
        &[slate(
            ORGANIZATION,
            vec![county_floor(20 * DOLLAR)],
            all_seats(),
            everybody(&county),
        )],
    );
    assert_eq!(
        figures(row(&held, 1, CLINIC)),
        (30, 30, 0, 30, 0),
        "five dollars more for 100 hours in each of 13 periods is worth more than an hour"
    );
    assert_eq!(held.seats[0].winner, ORGANIZATION);
    // 2 cents more an hour for 100 hours in each of 13 periods is 26 dollars: the hour exactly.
    let an_hour = slate(
        ORGANIZATION,
        vec![county_floor(15 * DOLLAR + 20_000)],
        all_seats(),
        everybody(&county),
    );
    assert_eq!(
        figures(row(&count(&county, &[an_hour]), 1, CLINIC)),
        (30, 30, 0, 0, 0),
        "a gain worth the hour and no more moves nobody"
    );
    let more_than_an_hour = slate(
        ORGANIZATION,
        vec![county_floor(15 * DOLLAR + 20_001)],
        all_seats(),
        everybody(&county),
    );
    assert_eq!(
        figures(row(&count(&county, &[more_than_an_hour]), 1, CLINIC)),
        (30, 30, 0, 30, 0)
    );
}

#[test]
fn a_reached_household_the_programme_changes_nothing_for_does_not_vote() {
    let county = usual();
    let held = count(
        &county,
        &[slate(
            ORGANIZATION,
            vec![county_floor(20 * DOLLAR)],
            all_seats(),
            everybody(&county),
        )],
    );
    assert_eq!(
        figures(row(&held, 1, RELIEF)),
        (10, 10, 0, 0, 0),
        "a pay floor leaves a relief unit as it was: nothing is at stake"
    );
    assert_eq!(figures(row(&held, 1, NOT_PAID)), (20, 20, 0, 0, 0));
    assert_eq!(figures(row(&held, 1, PLANT)), (40, 40, 0, 0, 0));
    let under_the_rate = slate(
        ORGANIZATION,
        vec![county_floor(14 * DOLLAR)],
        all_seats(),
        everybody(&county),
    );
    assert_eq!(
        figures(row(&count(&county, &[under_the_rate]), 1, CLINIC)),
        (30, 30, 0, 0, 0),
        "a floor under the crew's rate lifts nobody"
    );
}

#[test]
fn a_household_a_programme_costs_votes_for_the_holder_when_the_loss_is_worth_the_hour() {
    // No lever of the slice lowers a household's county income, so the rule is asked directly:
    // what each slate would leave in the household's books, the holder first.
    let rule = |worths: &[i128]| practice_contract::household_vote(worths, GOING_WAGE);
    assert_eq!(
        rule(&[100 * DOLLAR, 60 * DOLLAR]),
        Ok(Some(0)),
        "a loss of 40 dollars is worth more than the hour"
    );
    assert_eq!(
        rule(&[100 * DOLLAR, 80 * DOLLAR]),
        Ok(None),
        "a loss of 20 dollars is not"
    );
    assert_eq!(rule(&[100 * DOLLAR, 126 * DOLLAR]), Ok(None));
    assert_eq!(rule(&[100 * DOLLAR, 126 * DOLLAR + 1]), Ok(Some(1)));
    assert_eq!(
        rule(&[100 * DOLLAR, 150 * DOLLAR, 140 * DOLLAR]),
        Ok(None),
        "the largest must exceed the next, whichever slate the next is"
    );
    assert_eq!(
        rule(&[100 * DOLLAR, 150 * DOLLAR, 110 * DOLLAR]),
        Ok(Some(1))
    );
    assert_eq!(rule(&[100 * DOLLAR]), Ok(None), "one slate is no choice");
    assert_eq!(
        rule(&[i128::MAX, i128::MIN]),
        Err(GovernmentError::Arithmetic)
    );
}

#[test]
fn a_preempted_pledge_moves_no_vote() {
    let county = usual();
    let with = |bills: Vec<LawRow>, register: &LawRegister| {
        let slates = [slate(ORGANIZATION, bills, all_seats(), everybody(&county))];
        count_under(&county, &opening(), register, &slates).expect("the count is held")
    };
    let no_pledge = with(Vec::new(), &michigan());
    assert_eq!(switched(&no_pledge), 0);
    let ordinance = floor_bill(Lever::PrivatePayFloor, LawScope::Employers, 20 * DOLLAR);
    assert_eq!(
        with(vec![ordinance], &michigan()),
        no_pledge,
        "a wage floor for private employers is void under Michigan's row, and no household gains"
    );
    assert_eq!(
        switched(&with(vec![county_floor(20 * DOLLAR)], &michigan())),
        450
    );
    // A row of no law: it forbids a county the floor for its own workers.
    let forbidding = LawRegister::new(vec![LawRow {
        jurisdiction: LawJurisdiction::State(MICHIGAN),
        lever: Lever::LocalLabourPreemption,
        scope: LawScope::LocalGovernmentalBodies,
        value: LawValue::Preempts(vec![Lever::CountyPayFloor]),
        band: None,
        effective: LawEffective {
            from: 1,
            until: None,
        },
        enacting_act: EnactingAct::Observed("a fixture of this test".to_owned()),
    }])
    .expect("the row forms a register");
    assert_eq!(
        with(vec![county_floor(20 * DOLLAR)], &forbidding),
        no_pledge,
        "the same pledge moves nobody where a row above forbids it"
    );
}

#[test]
fn the_slate_with_the_most_votes_takes_the_seat_and_a_tie_keeps_the_holder() {
    let county = usual();
    let canvass = |households: u64| {
        let slates = [slate(
            ORGANIZATION,
            vec![county_floor(20 * DOLLAR)],
            all_seats(),
            at_doors(1, CLINIC, households),
        )];
        count(&county, &slates)
    };
    let tied = canvass(20);
    assert_eq!(figures(row(&tied, 1, CLINIC)), (30, 20, 10, 20, 0));
    assert_eq!(
        (
            tied.seats[0].votes_for(INCUMBENTS),
            tied.seats[0].votes_for(ORGANIZATION),
            tied.seats[0].winner
        ),
        (20, 20, INCUMBENTS),
        "20 to keep and 20 to switch: the holder keeps the seat"
    );
    let won = canvass(21);
    assert_eq!(
        (
            won.seats[0].votes_for(INCUMBENTS),
            won.seats[0].votes_for(ORGANIZATION),
            won.seats[0].winner
        ),
        (19, 21, ORGANIZATION)
    );
    for seat in &won.seats[1..] {
        assert_eq!(
            (
                seat.votes_for(INCUMBENTS),
                seat.votes_for(ORGANIZATION),
                seat.winner
            ),
            (40, 0, INCUMBENTS),
            "seat {}: a canvass lands in its own district and in no other",
            seat.seat
        );
    }
    let seated = opening()
        .with_seat(Seat {
            body: WAYNE,
            number: won.seats[0].seat,
            organization: won.seats[0].winner,
            seated_period: 53,
            term_ends_period: 105,
            seated_by: Some(EventId([5; 32])),
            line: None,
        })
        .expect("the winner is seated");
    assert_eq!(seated.seats_held_by(ORGANIZATION), 1);
    assert_eq!(seated.seats_held_by(INCUMBENTS), 14);
}

#[test]
fn a_seat_nobody_challenges_is_not_counted() {
    let county = usual();
    let held = count(
        &county,
        &[slate(
            ORGANIZATION,
            vec![county_floor(20 * DOLLAR)],
            vec![3],
            nobody(),
        )],
    );
    assert_eq!(
        held.seats
            .iter()
            .map(|seat| seat.seat)
            .collect::<Vec<u16>>(),
        vec![3],
        "only the seat that was filed for is counted"
    );
    assert_eq!(
        (held.seats[0].holder, held.seats[0].standing),
        (INCUMBENTS, Some(INCUMBENTS))
    );
    assert_eq!(
        held.seats[0]
            .slates
            .iter()
            .map(|slate| (slate.organization, slate.line))
            .collect::<Vec<_>>(),
        vec![(INCUMBENTS, None), (ORGANIZATION, None)],
        "the holder stands again, and the challenger without a line"
    );
    assert_eq!(
        held.hour_charges,
        vec![HourCharge {
            group: 0,
            hours: 40
        }],
        "nobody votes, and nobody spends an hour, where no seat is contested"
    );
    let undeclared = count(&county, &[]);
    assert_eq!(undeclared.seats, Vec::new());
    assert_eq!(undeclared.hour_charges, Vec::new());
    let unfiled = count(
        &county,
        &[slate(ORGANIZATION, Vec::new(), Vec::new(), nobody())],
    );
    assert_eq!(
        unfiled, undeclared,
        "a campaign that files for no seat contests none"
    );
}

/// The owner's ruling of 17 December 2026 on the design's question 5 (B.9.5, H.5): the households
/// the county pays, and that no slate on their ballot has reached, vote for the organization that
/// holds the body, wherever it stands, and not for the holder of their district's seat.
#[test]
fn the_households_the_county_pays_keep_whoever_holds_the_body() {
    let county = usual();
    let seated = |body: Body, number: u16| {
        body.with_seat(Seat {
            body: WAYNE,
            number,
            organization: ORGANIZATION,
            seated_period: 53,
            term_ends_period: 105,
            seated_by: Some(EventId([5; 32])),
            line: None,
        })
        .expect("the organization is seated")
    };
    let body = seated(opening(), 2);
    assert_eq!(body.held_by(), Ok(Some(INCUMBENTS)));
    let challenge = [slate(INCUMBENTS, Vec::new(), vec![2], nobody())];
    let held = count_under(&county, &body, &michigan(), &challenge).expect("the count is held");
    assert_eq!(
        (
            held.seats[0].holder,
            held.seats[0].standing,
            held.seats[0].votes_for(INCUMBENTS),
            held.seats[0].votes_for(ORGANIZATION),
            held.seats[0].winner
        ),
        (ORGANIZATION, Some(INCUMBENTS), 40, 0, INCUMBENTS),
        "the payroll votes for the body's holder, which files against the seat it lost"
    );
    let body_held = (1..=8).fold(opening(), seated);
    assert_eq!(body_held.held_by(), Ok(Some(ORGANIZATION)));
    let held =
        count_under(&county, &body_held, &michigan(), &challenge).expect("the count is held");
    assert_eq!(
        (
            held.seats[0].standing,
            held.seats[0].votes_for(ORGANIZATION),
            held.seats[0].winner
        ),
        (Some(ORGANIZATION), 40, ORGANIZATION),
        "with 8 seats the payroll's standing vote is the organization's own"
    );
}

/// Design B.9.4: a seat's ballot holds every slate that stands for it. Reach is counted slate by
/// slate, so two slates may stand where their reach falls on different households.
#[test]
fn a_seat_two_slates_challenge_is_counted() {
    let county = usual();
    let slates = [
        slate(
            ORGANIZATION,
            vec![county_floor(20 * DOLLAR)],
            vec![1],
            at_doors(1, CLINIC, 21),
        ),
        slate(
            THIRD,
            vec![county_floor(20 * DOLLAR)],
            vec![1],
            at_doors(1, RELIEF, 10),
        ),
    ];
    let held = count(&county, &slates);
    let seat = &held.seats[0];
    assert_eq!(
        seat.slates
            .iter()
            .map(|slate| slate.organization)
            .collect::<Vec<u64>>(),
        vec![INCUMBENTS, ORGANIZATION, THIRD],
        "the holder first, then by filing and number: the order a tie is decided in"
    );
    assert_eq!(
        (
            seat.votes_for(INCUMBENTS),
            seat.votes_for(ORGANIZATION),
            seat.votes_for(THIRD),
            seat.winner
        ),
        (9, 21, 0, ORGANIZATION)
    );
    assert_eq!(
        figures(row(&held, 1, RELIEF)),
        (10, 10, 0, 0, 0),
        "a programme that leaves a relief unit as it was puts nothing at stake"
    );
    assert_eq!(figures(row(&held, 1, CLINIC)), (30, 21, 9, 21, 0));
}

#[test]
fn the_fifteenth_split_is_exact_and_remainders_follow_seat_order() {
    let share = |households: u64, seat: u16| {
        practice_contract::district_share(households, SEATS, seat).expect("a seat of the body")
    };
    for households in [0, 1, 7, 14, 15, 16, 47, 450, 1_793_561, u64::MAX] {
        let shares: Vec<u64> = (1..=SEATS).map(|seat| share(households, seat)).collect();
        let total: u128 = shares.iter().map(|share| u128::from(*share)).sum();
        assert_eq!(
            total,
            u128::from(households),
            "the fifteen districts hold every household of {households} once"
        );
        let over = usize::try_from(households % 15).expect("a remainder under 15");
        for (index, held) in shares.iter().enumerate() {
            assert_eq!(
                *held,
                households / 15 + u64::from(index < over),
                "{households} households, seat {}: the remainder goes to the first {over} seats",
                index + 1
            );
        }
    }
    assert_eq!(
        practice_contract::district_share(47, SEATS, 0),
        Err(GovernmentError::NoSuchSeat)
    );
    assert_eq!(
        practice_contract::district_share(47, SEATS, 16),
        Err(GovernmentError::NoSuchSeat)
    );
    assert_eq!(
        practice_contract::district_share(47, 0, 1),
        Err(GovernmentError::InvalidTerms)
    );
}

#[test]
fn a_district_holds_its_fifteenth_of_each_row_and_of_each_reach() {
    let county = county(&[0], &[(RELIEF, 7), (CLINIC, 47)], &[(0, 15)], &[1_000_000]);
    let reach = Reach::county_wide(SEATS, &[(CLINIC, 22)]).expect("22 households reached");
    assert_eq!(
        reach
            .rows
            .iter()
            .map(|row| (row.seat, row.households))
            .collect::<Vec<(u16, u64)>>(),
        (1..=15_u16)
            .map(|seat| (seat, if seat <= 7 { 2 } else { 1 }))
            .collect::<Vec<(u16, u64)>>(),
        "a reach at a workplace falls one fifteenth in each district, the remainder in seat order"
    );
    let held = count(
        &county,
        &[slate(
            ORGANIZATION,
            vec![county_floor(20 * DOLLAR)],
            all_seats(),
            reach,
        )],
    );
    assert_eq!(figures(row(&held, 1, CLINIC)), (4, 2, 2, 2, 0));
    assert_eq!(figures(row(&held, 2, CLINIC)), (4, 2, 2, 2, 0));
    assert_eq!(figures(row(&held, 3, CLINIC)), (3, 2, 1, 2, 0));
    assert_eq!(figures(row(&held, 8, CLINIC)), (3, 1, 2, 1, 0));
    assert_eq!(figures(row(&held, 7, RELIEF)), (1, 0, 1, 0, 0));
    assert_eq!(
        held.seats[7]
            .rows
            .iter()
            .map(|row| row.key)
            .collect::<Vec<PositionKey>>(),
        vec![CLINIC],
        "seat 8 holds no household of a row of 7, and counts no such row"
    );
    let households: u64 = held
        .seats
        .iter()
        .flat_map(|seat| &seat.rows)
        .map(|row| row.households)
        .sum();
    assert_eq!(households, 54, "every household is in one district");
}

/// One group short of hours and one with hours to spare.
fn short_of_hours() -> County {
    let garage = PositionKey {
        group: 1,
        crew: Some(1),
        ..CLINIC
    };
    county(
        &[0, 1],
        &[(RELIEF, 150), (CLINIC, 450), (garage, 150)],
        &[(0, 15), (1, 15)],
        &[25, 1_000],
    )
}

#[test]
fn hours_are_charged_and_votes_stop_when_a_groups_hours_run_out() {
    let county = short_of_hours();
    let garage = county.roster.rows[2].key;
    let reach = Reach::county_wide(SEATS, &[(CLINIC, 450)]).expect("the clinic is reached");
    let held = count(
        &county,
        &[slate(
            ORGANIZATION,
            vec![county_floor(20 * DOLLAR)],
            vec![1, 2],
            reach,
        )],
    );
    assert_eq!(
        figures(row(&held, 1, RELIEF)),
        (10, 0, 10, 0, 0),
        "the first row of the first seat counted has its hours"
    );
    assert_eq!(
        figures(row(&held, 1, CLINIC)),
        (30, 30, 0, 15, 15),
        "15 hours are left for 30 households that would vote"
    );
    assert_eq!(
        figures(row(&held, 2, RELIEF)),
        (10, 0, 0, 0, 10),
        "the group's hours ran out in seat 1: nobody of it votes after that"
    );
    assert_eq!(figures(row(&held, 2, CLINIC)), (30, 30, 0, 0, 30));
    assert_eq!(
        figures(row(&held, 2, garage)),
        (10, 0, 10, 0, 0),
        "another group's hours are its own"
    );
    assert_eq!(
        held.hour_charges,
        vec![
            HourCharge {
                group: 0,
                hours: 25
            },
            HourCharge {
                group: 1,
                hours: 20
            },
        ],
        "one hour for each vote admitted"
    );
    assert_eq!(
        (
            held.seats[0].votes_for(INCUMBENTS),
            held.seats[0].votes_for(ORGANIZATION)
        ),
        (20, 15)
    );
    assert_eq!(
        (
            held.seats[1].votes_for(INCUMBENTS),
            held.seats[1].votes_for(ORGANIZATION)
        ),
        (10, 0)
    );
}

#[test]
fn hours_that_run_out_inside_a_row_are_shared_by_those_who_would_vote() {
    let cut = |households: u64, reached: u64, hours: u64| {
        let county = county(&[0], &[(CLINIC, households)], &[(0, 15)], &[hours]);
        let slates = [slate(
            ORGANIZATION,
            vec![county_floor(20 * DOLLAR)],
            vec![1],
            at_doors(1, CLINIC, reached),
        )];
        let held = count(&county, &slates);
        assert_eq!(held.hour_charges, vec![HourCharge { group: 0, hours }]);
        figures(row(&held, 1, CLINIC))
    };
    assert_eq!(
        cut(450, 12, 15),
        (30, 12, 9, 6, 15),
        "15 hours for 18 to keep and 12 to switch: in proportion"
    );
    assert_eq!(
        cut(30, 1, 1),
        (2, 1, 1, 0, 1),
        "an exact tie goes to the household nobody reached, as the roster's splits do"
    );
}

/// Two people at work at the clinic.
const CLINIC_TWO: PositionKey = PositionKey {
    at_work: 2,
    ..CLINIC
};

#[test]
fn an_uneven_crew_is_shared_exactly_among_its_people_in_the_rosters_order() {
    // Seven people at the clinic: three households of one, then two of two. The period paid 705
    // whole hours at 15 dollars and 6 millionths of a dollar more.
    let county = county(
        &[0, 0],
        &[(NOT_PAID, 4), (CLINIC, 3), (CLINIC_TWO, 2), (PLANT, 5)],
        &[(0, 15)],
        &[1_000_000],
    );
    let pay = CountyCrewPay {
        crew: 0,
        hourly_micros: 15 * DOLLAR,
        wages_micros: 15 * DOLLAR * 705 + 6,
    };
    let shares = practice_contract::county_pay_shares(&county.roster, &pay)
        .expect("the clinic's pay is shared");
    // 705 hours for 7 people is 100 each and 5 left over, and 6 millionths is 0 each and 6 left
    // over: the first five people in the roster's order are paid an hour more, the first six a
    // millionth more.
    assert_eq!(
        shares,
        vec![
            HouseholdPay {
                key: CLINIC,
                households: 3,
                hours: 101,
                wages_micros: 15 * DOLLAR * 101 + 1,
            },
            HouseholdPay {
                key: CLINIC_TWO,
                households: 1,
                hours: 202,
                wages_micros: 15 * DOLLAR * 202 + 2,
            },
            HouseholdPay {
                key: CLINIC_TWO,
                households: 1,
                hours: 200,
                wages_micros: 15 * DOLLAR * 200 + 1,
            },
        ],
        "the shares follow the roster: its rows in order, and in a row its households in order"
    );
    let paid: i128 = shares
        .iter()
        .map(|run| i128::from(run.households) * run.wages_micros)
        .sum();
    assert_eq!(
        paid, pay.wages_micros,
        "the shares add up to the crew's wages exactly"
    );
    let hours: u64 = shares.iter().map(|run| run.households * run.hours).sum();
    assert_eq!(hours, 705, "and its whole hours exactly");
    for run in &shares {
        let at_work = u64::from(run.key.at_work);
        assert!(
            (100 * at_work..=101 * at_work).contains(&run.hours),
            "a person's hours are the crew's share or one more: {run:?}"
        );
    }
    let even = CountyCrewPay {
        wages_micros: 15 * DOLLAR * 700,
        ..pay
    };
    assert_eq!(
        practice_contract::county_pay_shares(&county.roster, &even)
            .expect("an even crew is shared")
            .iter()
            .map(|run| (run.households, run.hours))
            .collect::<Vec<_>>(),
        vec![(3, 100), (2, 200)],
        "hours that divide among the people give one run a row"
    );
}

#[test]
fn households_of_one_row_paid_an_hour_apart_vote_apart() {
    // 105 households of one person at the clinic, seven in each district, paid 100 hours each and
    // the first ten people in the roster's order an hour more: district 1's seven and the first
    // three of district 2's.
    let mut county = county(
        &[0, 0],
        &[(NOT_PAID, 15), (CLINIC, 105)],
        &[(0, 15)],
        &[1_000_000],
    );
    county.pay[0].wages_micros += 10 * 15 * DOLLAR;
    // 2 cents more an hour for 100 hours in each of 13 periods is the hour exactly, and moves
    // nobody; for 101 hours it is more than the hour.
    let floor = vec![county_floor(15 * DOLLAR + 20_000)];
    let held = count(
        &county,
        &[slate(
            ORGANIZATION,
            floor.clone(),
            all_seats(),
            everybody(&county),
        )],
    );
    assert_eq!(figures(row(&held, 1, CLINIC)), (7, 7, 0, 7, 0));
    assert_eq!(
        figures(row(&held, 2, CLINIC)),
        (7, 7, 0, 3, 0),
        "the three paid the hour more switch, the four paid the share alone stay home"
    );
    assert_eq!(figures(row(&held, 3, CLINIC)), (7, 7, 0, 0, 0));
    // A canvass of five of district 2's seven: the two nobody reached come first in the
    // district's order, and they are paid the hour more, as is the first reached.
    let canvassed = count(
        &county,
        &[slate(
            ORGANIZATION,
            floor,
            all_seats(),
            at_doors(2, CLINIC, 5),
        )],
    );
    assert_eq!(
        figures(row(&canvassed, 2, CLINIC)),
        (7, 5, 2, 1, 0),
        "two nobody reached keep the holder; one of the five reached switches"
    );
}

/// Five crews the county funds, 150 households at each, at these hourly rates in dollars.
fn ladder_county(rates: [i128; 5]) -> County {
    let crews: Vec<u32> = (0..5).collect();
    let positions: Vec<(PositionKey, u64)> = crews
        .iter()
        .map(|crew| {
            (
                PositionKey {
                    crew: Some(*crew),
                    ..CLINIC
                },
                150,
            )
        })
        .collect();
    let funded: Vec<(u32, i128)> = crews.iter().copied().zip(rates).collect();
    county(&[0; 5], &positions, &funded, &[1_000_000])
}

/// The households that vote for a challenger whose programme everybody knows, at each floor of
/// a ladder from 13 to 23 dollars.
fn up_the_ladder(county: &County) -> Vec<u64> {
    [13, 15, 17, 19, 21, 23]
        .into_iter()
        .map(|floor: i128| {
            let slates = [slate(
                ORGANIZATION,
                vec![county_floor(floor * DOLLAR)],
                all_seats(),
                everybody(county),
            )];
            switched(&count(county, &slates))
        })
        .collect()
}

/// The mutation test of Amendment AM (design B.5).
#[test]
fn uniform_crew_rates_give_a_step_and_the_real_spread_a_rise_row_by_row() {
    let spread = up_the_ladder(&ladder_county([14, 16, 18, 20, 22]));
    let uniform = up_the_ladder(&ladder_county([18; 5]));
    assert_eq!(
        uniform,
        vec![0, 0, 0, 750, 750, 750],
        "one rate: a floor under it admits nobody and a floor above it admits every reached \
         household at once"
    );
    assert_eq!(
        spread,
        vec![0, 150, 300, 450, 600, 750],
        "rates that differ: each floor of the ladder admits one more row"
    );
    assert_ne!(
        uniform, spread,
        "the shape of the count comes from the spread of the rows: a count that is the same \
         with and without the spread reads no household's own rate"
    );
}

/// A county and two slates given in two orders that mean the same.
fn two_orders() -> (County, Vec<Slate>, Vec<Slate>) {
    let county = usual();
    let order = LawRow {
        jurisdiction: WAYNE,
        lever: Lever::OrderWhenShort,
        scope: LawScope::CountyDebtBook,
        value: LawValue::DebtOrder(CountyDebtOrder::Creditors),
        band: None,
        effective: LawEffective {
            from: 55,
            until: None,
        },
        enacting_act: EnactingAct::Event(EventId([6; 32])),
    };
    let doors = vec![
        ReachRow {
            seat: 1,
            key: CLINIC,
            households: 21,
        },
        ReachRow {
            seat: 2,
            key: CLINIC,
            households: 4,
        },
        ReachRow {
            seat: 2,
            key: RELIEF,
            households: 3,
        },
    ];
    let first = vec![
        slate(
            ORGANIZATION,
            vec![county_floor(20 * DOLLAR), order.clone()],
            vec![1, 2],
            Reach::new(doors.clone()).expect("a reach"),
        ),
        slate(THIRD, Vec::new(), vec![3], nobody()),
    ];
    let second = vec![
        slate(THIRD, Vec::new(), vec![3], nobody()),
        slate(
            ORGANIZATION,
            vec![order, county_floor(20 * DOLLAR)],
            vec![2, 1],
            Reach::new(doors.into_iter().rev().collect()).expect("a reach"),
        ),
    ];
    (county, first, second)
}

#[test]
fn one_state_gives_one_count() {
    let (county, first, second) = two_orders();
    let bytes = |count: &BodyCount| serde_json::to_vec(count).expect("a count is plain data");
    let held = count(&county, &first);
    assert_eq!(
        held.seats
            .iter()
            .map(|seat| seat.winner)
            .collect::<Vec<u64>>(),
        vec![ORGANIZATION, INCUMBENTS, INCUMBENTS]
    );
    let again = count(&county, &first);
    assert_eq!(again, held);
    assert_eq!(
        bytes(&again),
        bytes(&held),
        "the same state gives the same bytes"
    );
    let reordered = count(&county, &second);
    assert_eq!(
        bytes(&reordered),
        bytes(&held),
        "the order slates, seats, bills and reach rows are given in is no part of the state"
    );
    assert_eq!(first[0], second[1]);
}

/// The first refusal of a count of the usual county, with one thing changed.
fn refusal(
    change: impl FnOnce(&mut County),
    slates: impl FnOnce(&County) -> Vec<Slate>,
) -> Option<GovernmentError> {
    let mut county = usual();
    change(&mut county);
    let slates = slates(&county);
    count_under(&county, &opening(), &michigan(), &slates).err()
}

fn filed(county: &County) -> Vec<Slate> {
    vec![slate(
        ORGANIZATION,
        vec![county_floor(20 * DOLLAR)],
        all_seats(),
        everybody(county),
    )]
}

#[test]
fn an_electorate_the_count_cannot_read_is_refused() {
    assert_eq!(refusal(|_| {}, filed), None);
    assert_eq!(
        refusal(|county| county.roster.rows.swap(0, 1), filed),
        Some(GovernmentError::Electorate(
            CountyReviewError::RosterNotCanonical
        ))
    );
    assert_eq!(
        refusal(|county| county.config.county = *b"26125", filed),
        Some(GovernmentError::ElectorateOutsideBody)
    );
    assert_eq!(
        refusal(|county| county.free_hours.push(5), filed),
        Some(GovernmentError::FreeHoursShape)
    );
    let pay = |crew: u32, hourly_micros: i128, wages_micros: i128| CountyCrewPay {
        crew,
        hourly_micros,
        wages_micros,
    };
    let wages = 15 * DOLLAR * i128::from(HOURS);
    for (rows, refused) in [
        (
            vec![pay(1, 15 * DOLLAR, wages), pay(0, 15 * DOLLAR, wages)],
            GovernmentError::CountyPayNotCanonical,
        ),
        (
            vec![pay(0, 15 * DOLLAR, wages), pay(0, 16 * DOLLAR, wages)],
            GovernmentError::CountyPayNotCanonical,
        ),
        (
            vec![pay(2, 15 * DOLLAR, wages)],
            GovernmentError::CountyPayNotCanonical,
        ),
        (
            vec![pay(0, 15 * DOLLAR, 0)],
            GovernmentError::CountyPayNotCanonical,
        ),
        (vec![pay(0, 0, wages)], GovernmentError::InvalidRate),
    ] {
        assert_eq!(
            refusal(|county| county.pay = rows, filed),
            Some(refused),
            "the county's pay rows are one for each funded crew, in order, with a rate and wages"
        );
    }
    assert_eq!(
        refusal(
            |county| county.pay = vec![pay(1, 15 * DOLLAR, wages)],
            filed
        ),
        None,
        "the plant's people are at work, so its pay has someone to share it"
    );
    assert_eq!(
        refusal(
            |county| {
                let mut idle = county.config.crews[1].clone();
                idle.crew_id = [9; 32];
                idle.workplace_label = "Idle workplace".to_owned();
                county.config.crews.push(idle);
                county.pay = vec![pay(2, 15 * DOLLAR, wages)];
            },
            filed
        ),
        Some(GovernmentError::CountyPayNotCanonical),
        "a crew the roster holds nobody at work in has nobody to share its pay"
    );
    assert_eq!(
        refusal(
            |county| county.config.crews[0].pay_mode = PayMode::WorkingOwner,
            filed
        ),
        Some(GovernmentError::CountyPayNotCanonical),
        "a crew that is paid no wage has no rate"
    );
}

/// One person at work at the school, a third crew.
const SCHOOL: PositionKey = PositionKey {
    crew: Some(2),
    at_work: 1,
    ..NOT_PAID
};
/// One person at work at the shop, a fourth crew, which the county does not fund.
const SHOP: PositionKey = PositionKey {
    band: N40,
    crew: Some(3),
    at_work: 1,
    ..NOT_PAID
};

/// `at_work` people of the crew `home` at work with the crew `host`.
const fn away(home: u32, host: u32, at_work: u64) -> AwayRow {
    AwayRow {
        home,
        host,
        at_work,
        seeking: 0,
    }
}

/// What the county paid `crew` at `dollars` an hour: `hours` whole hours and `micros` more.
fn crew_pay(crew: u32, dollars: i128, hours: i128, micros: i128) -> CountyCrewPay {
    CountyCrewPay {
        crew,
        hourly_micros: dollars * DOLLAR,
        wages_micros: dollars * DOLLAR * hours + micros,
    }
}

/// What the runs of `shares` were paid in all, and for how many whole hours.
fn paid_in_all(shares: &[HouseholdPay]) -> (i128, u64) {
    (
        shares
            .iter()
            .map(|run| i128::from(run.households) * run.wages_micros)
            .sum(),
        shares.iter().map(|run| run.households * run.hours).sum(),
    )
}

/// What the rows of each home crew were paid of `shares`: the crew, its whole hours and its wages.
fn by_home(shares: &[HouseholdPay]) -> Vec<(u32, u64, i128)> {
    let mut homes: BTreeMap<u32, (u64, i128)> = BTreeMap::new();
    for run in shares {
        let home = homes
            .entry(run.key.crew.expect("a paid row has a crew"))
            .or_default();
        home.0 += run.households * run.hours;
        home.1 += i128::from(run.households) * run.wages_micros;
    }
    homes
        .into_iter()
        .map(|(crew, (hours, wages))| (crew, hours, wages))
        .collect()
}

/// The households of each home crew's rows that `shares` pay anything.
fn households_paid(shares: &[HouseholdPay]) -> Vec<(u32, u64)> {
    let mut homes: BTreeMap<u32, u64> = BTreeMap::new();
    for run in shares.iter().filter(|run| run.wages_micros > 0) {
        *homes
            .entry(run.key.crew.expect("a paid row has a crew"))
            .or_default() += run.households;
    }
    homes.into_iter().collect()
}

/// Two people at work at the plant.
const PLANT_TWO: PositionKey = PositionKey {
    at_work: 2,
    ..PLANT
};

#[test]
fn the_pay_of_people_away_lands_on_one_household_for_each_of_them() {
    // The clinic (funded at 15 dollars) has fifteen households of one person; the school (funded
    // at 20 dollars) has no row of its own. The plant's 75 households of one person are five in
    // each district. Three of its people are away at the clinic and four at the school.
    let mut plant_away = county(
        &[0, 0, 0],
        &[(NOT_PAID, 15), (CLINIC, 15), (PLANT, 75)],
        &[(0, 15)],
        &[1_000_000],
    );
    plant_away.roster.away = vec![away(1, 0, 3), away(1, 2, 4)];
    plant_away.pay = vec![crew_pay(0, 15, 1_805, 0), crew_pay(2, 20, 400, 3)];
    let clinic = practice_contract::county_pay_shares(&plant_away.roster, &plant_away.pay[0])
        .expect("the clinic's pay is placed");
    let school = practice_contract::county_pay_shares(&plant_away.roster, &plant_away.pay[1])
        .expect("the school's pay is placed");
    // The clinic's 1,805 hours in eighteenths are 1,504.17 to its own and 300.83 to the plant's,
    // the hour left over to the plant's. Its 301 hours go to as many of the plant's people as
    // are away at the clinic, the first three in the roster's order, 100 each and the first an
    // hour more; the school's 400 hours and 3 millionths to the next four, 100 hours each and the
    // first three a millionth more. A person away is one household's earner.
    let plant = |shares: &[HouseholdPay]| -> Vec<HouseholdPay> {
        shares
            .iter()
            .filter(|run| run.key == PLANT)
            .copied()
            .collect()
    };
    assert_eq!(
        plant(&clinic),
        vec![
            HouseholdPay {
                key: PLANT,
                households: 1,
                hours: 101,
                wages_micros: 15 * DOLLAR * 101,
            },
            HouseholdPay {
                key: PLANT,
                households: 2,
                hours: 100,
                wages_micros: 15 * DOLLAR * 100,
            },
        ],
        "the plant's three people away at the clinic are three households' pay"
    );
    assert_eq!(
        plant(&school),
        vec![
            HouseholdPay {
                key: PLANT,
                households: 3,
                hours: 100,
                wages_micros: 20 * DOLLAR * 100 + 1,
            },
            HouseholdPay {
                key: PLANT,
                households: 1,
                hours: 100,
                wages_micros: 20 * DOLLAR * 100,
            },
        ],
        "and its four away at the school four more"
    );
    assert_eq!(households_paid(&clinic), vec![(0, 15), (1, 3)]);
    assert_eq!(households_paid(&school), vec![(1, 4)]);
    for (pay, shares) in plant_away.pay.iter().zip([&clinic, &school]) {
        let hours = u64::try_from(pay.wages_micros / pay.hourly_micros).expect("whole hours");
        assert_eq!(
            paid_in_all(shares),
            (pay.wages_micros, hours),
            "crew {}: nothing of its pay is dropped",
            pay.crew
        );
    }
    // Nobody reached: a household the county pays keeps the holder, and one it pays nothing does
    // not vote. The plant's seven paid households are the first in the roster's order: district
    // 1's five and district 2's first two.
    let held = count(
        &plant_away,
        &[slate(
            ORGANIZATION,
            vec![county_floor(20 * DOLLAR)],
            all_seats(),
            nobody(),
        )],
    );
    assert_eq!(figures(row(&held, 1, PLANT)), (5, 0, 5, 0, 0));
    assert_eq!(figures(row(&held, 2, PLANT)), (5, 0, 2, 0, 0));
    for seat in 3..=SEATS {
        assert_eq!(
            figures(row(&held, seat, PLANT)),
            (5, 0, 0, 0, 0),
            "district {seat}: no person of the plant away is paid here"
        );
    }
}

#[test]
fn a_person_away_adds_at_most_one_household() {
    // Households of two: three of the plant's people away at the clinic are the first
    // household's two and the second's one.
    let mut pairs = county(
        &[0, 0],
        &[(NOT_PAID, 15), (CLINIC, 15), (PLANT_TWO, 15)],
        &[(0, 15)],
        &[1_000_000],
    );
    pairs.roster.away = vec![away(1, 0, 3)];
    let pay = crew_pay(0, 15, 1_800, 0);
    let shares =
        practice_contract::county_pay_shares(&pairs.roster, &pay).expect("the pay is placed");
    assert_eq!(
        shares
            .iter()
            .filter(|run| run.key == PLANT_TWO)
            .map(|run| (run.households, run.hours))
            .collect::<Vec<_>>(),
        vec![(1, 200), (1, 100)],
        "each person away adds at most one household"
    );
    assert_eq!(paid_in_all(&shares), (pay.wages_micros, 1_800));
}

#[test]
fn the_pay_of_people_away_at_a_funded_crew_is_placed_with_their_home_crews_rows() {
    // The clinic's three households of one person, and two of the plant's people away at the
    // clinic: the engine counts five at work there. The period paid the clinic 503 whole hours
    // at 15 dollars and 7 millionths of a dollar more.
    let mut county = county(
        &[0, 0],
        &[(NOT_PAID, 4), (CLINIC, 3), (PLANT, 5)],
        &[(0, 15)],
        &[1_000_000],
    );
    county.roster.away = vec![away(1, 0, 2)];
    let pay = crew_pay(0, 15, 503, 7);
    let shares = practice_contract::county_pay_shares(&county.roster, &pay)
        .expect("the clinic's pay is placed");
    // By largest remainder, three parts in five to the clinic's own people and two to the
    // plant's: 503 hours is 301.8 and 201.2, so 302 and 201, and 7 millionths is 4.2 and 2.8,
    // so 4 and 3. The clinic's 302 hours and 4 millionths are shared among the people of its
    // rows in the roster's order, its 3; the plant's 201 hours and 3 millionths among as many
    // of the plant's people as are away at the clinic, its first 2. Its other 3 households are
    // paid nothing of it.
    assert_eq!(
        shares,
        vec![
            HouseholdPay {
                key: CLINIC,
                households: 1,
                hours: 101,
                wages_micros: 15 * DOLLAR * 101 + 2,
            },
            HouseholdPay {
                key: CLINIC,
                households: 1,
                hours: 101,
                wages_micros: 15 * DOLLAR * 101 + 1,
            },
            HouseholdPay {
                key: CLINIC,
                households: 1,
                hours: 100,
                wages_micros: 15 * DOLLAR * 100 + 1,
            },
            HouseholdPay {
                key: PLANT,
                households: 1,
                hours: 101,
                wages_micros: 15 * DOLLAR * 101 + 2,
            },
            HouseholdPay {
                key: PLANT,
                households: 1,
                hours: 100,
                wages_micros: 15 * DOLLAR * 100 + 1,
            },
        ],
        "the plant's people away are paid as the clinic's people are, and the pay is their \
         households', under the plant's rows, as the County Review's session places away wages"
    );
    assert_eq!(
        paid_in_all(&shares),
        (pay.wages_micros, 503),
        "nothing of the clinic's pay is dropped"
    );
    let at = |home: u32, host: u32| {
        move |county: &mut County| county.roster.away = vec![away(home, host, 1)]
    };
    assert_eq!(
        refusal(at(1, 0), filed),
        None,
        "the count reads households whose people work away at a crew the county funds"
    );
    assert_eq!(
        refusal(at(0, 1), filed),
        None,
        "and households of a crew the county funds whose people work away"
    );
    let private = |county: &mut County| {
        county.config.crews.push(CountyReviewCrew {
            crew_id: [3; 32],
            workplace_label: "Workplace 2".to_owned(),
            ..county.config.crews[1].clone()
        });
        at(1, 2)(county);
    };
    assert_eq!(
        refusal(private, filed),
        None,
        "people away between two crews the county does not fund are no county income either way"
    );
}

#[test]
fn a_crew_whose_people_are_all_away_is_paid_to_their_home_crews_rows() {
    // The school, which the county funds at 15 dollars, has no row of its own: its five people
    // at work are two of the clinic's and three of the plant's.
    let mut county = county(
        &[0, 0, 0],
        &[(NOT_PAID, 15), (CLINIC, 15), (PLANT, 30)],
        &[(0, 15)],
        &[1_000_000],
    );
    county.roster.away = vec![away(0, 2, 2), away(1, 2, 3)];
    let school = crew_pay(2, 15, 517, 0);
    county.pay = vec![crew_pay(0, 15, 1_300, 0), school];
    let shares = practice_contract::county_pay_shares(&county.roster, &school)
        .expect("a crew with nobody on the roster under it is paid to its people's homes");
    // 517 hours in fifths is 206.8 to the clinic's rows and 310.2 to the plant's: the hour left
    // over goes to the larger remainder.
    assert_eq!(
        by_home(&shares),
        vec![(0, 207, 15 * DOLLAR * 207), (1, 310, 15 * DOLLAR * 310)],
        "the school has no row, and its whole pay is placed with its people's home crews"
    );
    assert_eq!(paid_in_all(&shares), (school.wages_micros, 517));
    assert_eq!(
        households_paid(&shares),
        vec![(0, 2), (1, 3)],
        "each home crew's part goes to as many of its households as it has people at the school"
    );
    let held = count(
        &county,
        &[slate(
            ORGANIZATION,
            vec![county_floor(20 * DOLLAR)],
            all_seats(),
            nobody(),
        )],
    );
    // The plant's 30 households are two in each district: its three people at the school are
    // district 1's two households and district 2's first.
    assert_eq!(
        figures(row(&held, 1, PLANT)),
        (2, 0, 2, 0, 0),
        "the plant's households are paid by the county at the school, and keep the holder"
    );
    assert_eq!(figures(row(&held, 2, PLANT)), (2, 0, 1, 0, 0));
    assert_eq!(
        figures(row(&held, 3, PLANT)),
        (2, 0, 0, 0, 0),
        "a plant household with nobody at the school is paid nothing by the county"
    );
}

#[test]
fn every_funded_crews_wages_are_placed_in_full_wherever_its_people_live() {
    // The clinic (funded at 15 dollars), the plant, the school (funded at 20 dollars) and the
    // shop, with people away every way: the clinic's at the school and at the shop, the
    // plant's and the school's at the clinic, the shop's at the school.
    let mut county = county(
        &[0, 0, 0, 0],
        &[
            (NOT_PAID, 3),
            (CLINIC, 7),
            (CLINIC_TWO, 4),
            (SCHOOL, 6),
            (PLANT, 9),
            (SHOP, 5),
        ],
        &[(0, 15), (2, 20)],
        &[1_000_000],
    );
    county.roster.away = vec![
        away(0, 2, 2),
        away(0, 3, 1),
        away(1, 0, 3),
        away(2, 0, 1),
        away(3, 2, 2),
    ];
    county.pay = vec![crew_pay(0, 15, 1_601, 13), crew_pay(2, 20, 901, 19)];
    let clinic = practice_contract::county_pay_shares(&county.roster, &county.pay[0])
        .expect("the clinic's pay is placed");
    let school = practice_contract::county_pay_shares(&county.roster, &county.pay[1])
        .expect("the school's pay is placed");
    // The clinic: 12 of its own present, 3 of the plant's and 1 of the school's, so 1,601 hours
    // in sixteenths is 1,200.75, 300.19 and 100.06, the hour left to the clinic's own; and 13
    // millionths is 9.75, 2.44 and 0.81, the two left to the school's and the clinic's own.
    assert_eq!(
        by_home(&clinic),
        vec![
            (0, 1_201, 15 * DOLLAR * 1_201 + 10),
            (1, 300, 15 * DOLLAR * 300 + 2),
            (2, 100, 15 * DOLLAR * 100 + 1),
        ]
    );
    // The school: 5 of its own present, 2 of the clinic's and 2 of the shop's, so 901 hours in
    // ninths is 500.56, 200.22 and 200.22, and 19 millionths is 10.56, 4.22 and 4.22.
    assert_eq!(
        by_home(&school),
        vec![
            (0, 200, 20 * DOLLAR * 200 + 4),
            (2, 501, 20 * DOLLAR * 501 + 11),
            (3, 200, 20 * DOLLAR * 200 + 4),
        ]
    );
    for (pay, shares) in county.pay.iter().zip([&clinic, &school]) {
        let hours = u64::try_from(pay.wages_micros / pay.hourly_micros).expect("whole hours");
        assert_eq!(
            paid_in_all(shares),
            (pay.wages_micros, hours),
            "crew {}: the shares add up to its wages and its whole hours exactly",
            pay.crew
        );
    }
    // A crew's own part is shared among every person its rows hold at work, and each home crew's
    // part among as many of its people as are away there, one household each: the plant's 3 and
    // the school's 1 at the clinic, the clinic's 2 and the shop's 2 at the school. A home crew's
    // people away are its first people in the roster's order, host by host: the clinic's 2 at
    // the school are its first two, and its 1 at the shop the next.
    assert_eq!(households_paid(&clinic), vec![(0, 11), (1, 3), (2, 1)]);
    assert_eq!(households_paid(&school), vec![(0, 2), (2, 6), (3, 2)]);
    let held = count(
        &county,
        &[slate(
            ORGANIZATION,
            vec![county_floor(20 * DOLLAR)],
            all_seats(),
            nobody(),
        )],
    );
    assert_eq!(
        figures(row(&held, 1, SHOP)),
        (1, 0, 1, 0, 0),
        "a household of a crew the county does not fund, paid through its people at the school"
    );
    assert_eq!(
        figures(row(&held, 3, SHOP)),
        (1, 0, 0, 0, 0),
        "the shop's third household has nobody at the school"
    );
}

#[test]
fn a_household_paid_at_home_and_away_is_read_once_with_both() {
    // Fifteen households of one person at the clinic, one in each district; two of its people
    // are away at the school, which has no row of its own. Both are funded at 15 dollars. The
    // clinic's 1,300 hours among its 15 people are 86 each and the first ten an hour more; the
    // school's 215 go to the two away, the clinic's first two people, 108 and 107. So the
    // households of districts 1 and 2 are paid 195 and 194 hours, of 3 to 10, 87, and of 11 to
    // 15, 86.
    let mut county = county(
        &[0, 0, 0],
        &[(NOT_PAID, 15), (CLINIC, 15)],
        &[(0, 15)],
        &[1_000_000],
    );
    county.roster.away = vec![away(0, 2, 2)];
    let clinic = crew_pay(0, 15, 1_300, 0);
    let school = crew_pay(2, 15, 215, 0);
    county.pay = vec![clinic, school];
    // A cent and a half more an hour, for both crews' hours, in each of 13 periods: more than the
    // hour for more than 133 hours, so for 195 or 194 hours, and not for 108 or 87.
    let floor = || vec![county_floor(15 * DOLLAR + 15_000)];
    let switched_under = |county: &County| {
        let held = count(
            county,
            &[slate(ORGANIZATION, floor(), all_seats(), everybody(county))],
        );
        (1..=SEATS)
            .map(|seat| figures(row(&held, seat, CLINIC)))
            .collect::<Vec<_>>()
    };
    let both = switched_under(&county);
    for (seat, figures) in (1..=SEATS).zip(&both) {
        assert_eq!(
            *figures,
            (1, 1, 0, u64::from(seat <= 2), 0),
            "district {seat}: the household is counted once, with its pay from both crews"
        );
    }
    county.pay = vec![clinic];
    assert!(
        switched_under(&county).iter().all(|figures| figures.3 == 0),
        "86 or 87 hours from the clinic alone are not worth the hour"
    );
    county.pay = vec![school];
    assert!(
        switched_under(&county).iter().all(|figures| figures.3 == 0),
        "nor 108 hours from the school alone"
    );
}

#[test]
fn a_ballot_the_count_cannot_read_is_refused() {
    let floor = || vec![county_floor(20 * DOLLAR)];
    let with = |slates: Vec<Slate>| refusal(|_| {}, |_| slates);
    assert_eq!(
        with(vec![slate(ORGANIZATION, floor(), vec![16], nobody())]),
        Some(GovernmentError::NoSuchSeat)
    );
    assert_eq!(
        with(vec![
            slate(ORGANIZATION, floor(), vec![1], nobody()),
            slate(ORGANIZATION, floor(), vec![2], nobody()),
        ]),
        Some(GovernmentError::SlateGivenTwice),
        "an organization has one slate"
    );
    assert_eq!(
        with(vec![
            slate(ORGANIZATION, floor(), vec![1, 2], at_doors(2, CLINIC, 5)),
            slate(THIRD, floor(), vec![2], at_doors(2, CLINIC, 5)),
        ]),
        Some(GovernmentError::ReachOfTwoSlates),
        "reach is counted slate by slate: it cannot say which households know both programmes"
    );
    assert_eq!(
        with(vec![slate(INCUMBENTS, floor(), vec![1], nobody())]),
        Some(GovernmentError::SlateHoldsSeat)
    );
    let michigans = practice_contract::michigan_public_strike_ban_row();
    assert_eq!(
        with(vec![slate(
            ORGANIZATION,
            vec![michigans],
            vec![1],
            nobody()
        )]),
        Some(GovernmentError::BillOutsideBody),
        "a county's slate pledges the county's rows"
    );
    assert_eq!(
        with(vec![slate(
            ORGANIZATION,
            floor(),
            vec![1],
            at_doors(1, CLINIC, 31)
        )]),
        Some(GovernmentError::ReachExceedsHouseholds),
        "district 1 holds 30 households of the clinic's row"
    );
    let nowhere = PositionKey { units: 9, ..CLINIC };
    assert_eq!(
        with(vec![slate(
            ORGANIZATION,
            floor(),
            vec![1],
            at_doors(1, nowhere, 1)
        )]),
        Some(GovernmentError::ReachOutsideRoster)
    );
    assert_eq!(
        with(vec![slate(
            ORGANIZATION,
            floor(),
            vec![1],
            at_doors(16, CLINIC, 1)
        )]),
        Some(GovernmentError::NoSuchSeat)
    );
}

#[test]
fn a_slate_a_programme_and_a_reach_have_one_spelling() {
    let programme = Programme::new(vec![county_floor(20 * DOLLAR)]).expect("a programme");
    assert_eq!(
        Programme::new(vec![county_floor(20 * DOLLAR), county_floor(20 * DOLLAR)]),
        Err(GovernmentError::ProgrammeNotCanonical),
        "a bill is pledged once"
    );
    let mut unsorted = Programme::new(vec![
        county_floor(20 * DOLLAR),
        floor_bill(Lever::PrivatePayFloor, LawScope::Employers, 20 * DOLLAR),
    ])
    .expect("a programme");
    unsorted.bills.swap(0, 1);
    assert_eq!(
        unsorted.validate(),
        Err(GovernmentError::ProgrammeNotCanonical)
    );
    assert_eq!(
        Programme::new(vec![county_floor(0)]),
        Err(GovernmentError::InvalidRate),
        "a bill is a row of law, and is refused as one"
    );
    assert_eq!(
        Slate::new(0, programme.clone(), vec![1], nobody()),
        Err(GovernmentError::SlateNotCanonical),
        "a slate is an organization's"
    );
    assert_eq!(
        Slate::new(ORGANIZATION, programme.clone(), vec![1, 1], nobody()),
        Err(GovernmentError::SlateNotCanonical),
        "a seat is filed for once"
    );
    let mut backwards = Slate::new(ORGANIZATION, programme, vec![2, 1], nobody()).expect("a slate");
    assert_eq!(backwards.seats, vec![1, 2]);
    backwards.seats.swap(0, 1);
    assert_eq!(
        backwards.validate(),
        Err(GovernmentError::SlateNotCanonical)
    );
    let summed = Reach::new(vec![
        ReachRow {
            seat: 2,
            key: CLINIC,
            households: 4,
        },
        ReachRow {
            seat: 1,
            key: CLINIC,
            households: 0,
        },
        ReachRow {
            seat: 2,
            key: CLINIC,
            households: 5,
        },
    ])
    .expect("a reach");
    assert_eq!(
        summed.rows,
        vec![ReachRow {
            seat: 2,
            key: CLINIC,
            households: 9,
        }],
        "households reached twice over in one district and position add up, and none is no row"
    );
    let mut empty = summed.clone();
    empty.rows[0].households = 0;
    assert_eq!(empty.validate(), Err(GovernmentError::ReachNotCanonical));
    assert_eq!(
        Reach::new(vec![
            ReachRow {
                seat: 1,
                key: CLINIC,
                households: u64::MAX,
            },
            ReachRow {
                seat: 1,
                key: CLINIC,
                households: 1,
            },
        ]),
        Err(GovernmentError::Arithmetic)
    );
}

/// A pledge of county relief: what one unit pays a period from the seating's in-force period.
fn county_relief(unit_micros: i128) -> LawRow {
    LawRow {
        jurisdiction: WAYNE,
        lever: Lever::CountyRelief,
        scope: LawScope::ReliefRoll,
        value: LawValue::ReliefUnit(vec![ReliefStep {
            from_period: 55,
            unit_micros,
        }]),
        band: None,
        effective: LawEffective {
            from: 55,
            until: None,
        },
        enacting_act: EnactingAct::Event(EventId([7; 32])),
    }
}

/// The Director's ruling of 19 December 2026 ("Yes, winnable"): a programme of county relief
/// moves a reached household on its own books. Under it a unit pays the pledged price, so a
/// household on the relief roll that the campaign reached gains its units times the rise for a
/// year, and votes for the challenger when that is worth more than the hour. A household that
/// holds no unit gains nothing, and a pledge under the unit price lifts nobody.
#[test]
fn a_reached_household_on_relief_votes_for_county_relief_that_pays_its_unit_more() {
    let county = usual();
    let held = count(
        &county,
        &[slate(
            ORGANIZATION,
            vec![county_relief(UNIT_PRICE + 20 * DOLLAR)],
            all_seats(),
            everybody(&county),
        )],
    );
    assert_eq!(
        figures(row(&held, 1, RELIEF)),
        (10, 10, 0, 10, 0),
        "20 dollars more a unit in each of 13 periods is worth more than an hour"
    );
    assert_eq!(
        figures(row(&held, 1, CLINIC)),
        (30, 30, 0, 0, 0),
        "relief leaves a household with no unit as it was: nothing is at stake"
    );
    assert_eq!(figures(row(&held, 1, NOT_PAID)), (20, 20, 0, 0, 0));
    for seat in &held.seats {
        assert_eq!(
            (
                seat.votes_for(INCUMBENTS),
                seat.votes_for(ORGANIZATION),
                seat.winner
            ),
            (0, 10, ORGANIZATION),
            "seat {}: the relief roll the campaign reached takes the seat",
            seat.seat
        );
    }
    // 2 dollars more a unit in each of 13 periods is 26 dollars: the hour exactly.
    let an_hour = slate(
        ORGANIZATION,
        vec![county_relief(UNIT_PRICE + 2 * DOLLAR)],
        all_seats(),
        everybody(&county),
    );
    assert_eq!(
        figures(row(&count(&county, &[an_hour]), 1, RELIEF)),
        (10, 10, 0, 0, 0),
        "a gain worth the hour and no more moves nobody"
    );
    let under_the_price = slate(
        ORGANIZATION,
        vec![county_relief(UNIT_PRICE - DOLLAR)],
        all_seats(),
        everybody(&county),
    );
    assert_eq!(
        figures(row(&count(&county, &[under_the_price]), 1, RELIEF)),
        (10, 10, 0, 0, 0),
        "a pledge under the unit price lifts nobody"
    );
}

/// The Director's ruling of 23 December 2026 ("Yes, promises count"): a relief promise wins votes once the county
/// has stopped paying. A county whose account pays no crew and no unit in the period that closed holds the same
/// count over its relief roll: a unit is worth the price in force, paid or not, and the promised rise is won in full.
#[test]
fn a_relief_promise_wins_votes_where_the_county_has_stopped_paying() {
    let paying = usual();
    let mut stopped = usual();
    stopped.pay.clear();
    let promise = |county: &County| {
        slate(
            ORGANIZATION,
            vec![county_relief(UNIT_PRICE + 20 * DOLLAR)],
            all_seats(),
            everybody(county),
        )
    };
    let held = count(&stopped, &[promise(&stopped)]);
    assert_eq!(
        row(&held, 1, RELIEF),
        row(&count(&paying, &[promise(&paying)]), 1, RELIEF),
        "what the county paid last period does not move the relief roll's count"
    );
    assert_eq!(figures(row(&held, 1, RELIEF)), (10, 10, 0, 10, 0));
    for seat in &held.seats {
        assert_eq!(
            (seat.votes_for(ORGANIZATION), seat.winner),
            (10, ORGANIZATION),
            "seat {}: the promise takes the seat",
            seat.seat
        );
    }
}

/// The race is won by reach, and lost without it: relief reaching some of the roll moves those
/// it reached, and the payroll and the relief roll the campaign did not reach keep the holder.
#[test]
fn county_relief_wins_a_seat_only_where_the_campaign_reached_more_than_it_left() {
    let county = usual();
    // District 1 holds 10 households on relief and 30 on the county's payroll.
    let reached = |households| {
        slate(
            ORGANIZATION,
            vec![
                county_floor(20 * DOLLAR),
                county_relief(UNIT_PRICE + 20 * DOLLAR),
            ],
            vec![1],
            Reach::new(vec![
                ReachRow {
                    seat: 1,
                    key: CLINIC,
                    households,
                },
                ReachRow {
                    seat: 1,
                    key: RELIEF,
                    households: households / 3,
                },
            ])
            .expect("a canvass of district 1"),
        )
    };
    let won = count(&county, &[reached(21)]);
    assert_eq!(
        (
            won.seats[0].votes_for(INCUMBENTS),
            won.seats[0].votes_for(ORGANIZATION),
            won.seats[0].winner
        ),
        (9 + 3, 21 + 7, ORGANIZATION)
    );
    let lost = count(&county, &[reached(12)]);
    assert_eq!(
        (
            lost.seats[0].votes_for(INCUMBENTS),
            lost.seats[0].votes_for(ORGANIZATION),
            lost.seats[0].winner
        ),
        (18 + 6, 12 + 4, INCUMBENTS)
    );
}
