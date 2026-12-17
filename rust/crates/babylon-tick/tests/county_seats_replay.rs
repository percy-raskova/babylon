//! The development fixture of the county's seats played through the real BSL/tick boundary
//! (ADR364; elections and government design E.3 to E.5, F.2, F.3 step 8).
//!
//! The fixture (`content/scenarios/national-rebuilt/seated-fixture.toml`, not shipped) opens the
//! Wayne County Commission with the organization holding 10 of its 15 seats. The world is the
//! county review's hand-built staffed county (`support/county_review_fixture.rs`), whose account
//! funds the first workplace, where a crew of the county's roster works at $24 an hour, and which
//! weighs the pay fight so a pay floor can write its rate. Each period runs the organizer's practice
//! and then the county's period through the real rules: the organization moves a bill from its
//! seats in period 1, the body votes it at 2 and the law binds at 3.
//!
//! The order when short (E.6) and an employer's cut under the floor are played on the same
//! fixture's body in `material_world::county_seats_fixture_tests`, where the county has a debt book.

// Shared fixture modules contain helpers used by other integration targets.
#[allow(
    dead_code,
    reason = "the fixture's knobs are used by some of the tests only"
)]
#[path = "support/county_review_fixture.rs"]
mod county_fixture;
#[allow(
    dead_code,
    reason = "the shared fixture module serves other integration targets"
)]
#[path = "../../babylon-persistence/src/michigan_dynamic_hex_foundation.rs"]
mod michigan_dynamic_hex_foundation;
#[allow(
    dead_code,
    reason = "the shared fixture module serves other integration targets"
)]
#[path = "support/organizer_aid_fixture.rs"]
mod organizer_aid_fixture;

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_material_circuit::{
    AccountId, CircuitAccounting, LaborCompensation, MonetaryCircuit, PublicAccountId,
};
use babylon_practice_contract::{
    CountyGovernment, CountyGovernmentTerms, CountyReviewState, LawRegister, LawStatus,
    OrganizerBill, OrganizerChoice, OrganizerElectionTerms, OrganizerOutcome, OrganizerRate,
    PartyTerms,
};
use babylon_tick::material_world::{CountyReviewRegister, MaterialWorldRegister, PayFightRegister};
use serde::Deserialize;

use crate::county_fixture::{Opening, Options, GRANT_MICROS, WAGE_MICROS};
use crate::organizer_aid_fixture::{Session, MATERIAL, PRACTICE, PRODUCTS};

const COUNTY_REVIEW: &str =
    include_str!("../../../../content/scenarios/national/county-review-cycle.bsl");

/// The development fixture: a game policy file beside `game.toml`.
const SEATED_FIXTURE: &str =
    include_str!("../../../../content/scenarios/national-rebuilt/seated-fixture.toml");

/// The organization that holds the seats: the fixture organizer's own actor.
const ORGANIZATION: u64 = 101;
/// The incumbents, who hold every other seat.
const INCUMBENTS: u64 = 900_900;
/// The neighbourhood hex of the game (`[organizer.agitation]`), where a canvass would knock.
const NEIGHBOURHOOD: u64 = 0x0872_ab2c_44ff_ffff;
/// The floor the organization moves: $30 an hour, above the crew's $24.
const FLOOR_MICROS: i128 = 30_000_000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fixture {
    development_opening: DevelopmentOpening,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DevelopmentOpening {
    evidence_class: String,
    admin_debug_exempt: bool,
    organization_seats: Vec<u16>,
}

/// The districts the fixture opens the organization holding.
fn fixture_seats() -> Vec<u16> {
    let fixture: Fixture = toml::from_str(SEATED_FIXTURE).expect("the fixture parses");
    let opening = fixture.development_opening;
    assert_eq!(opening.evidence_class, "Designed");
    assert!(
        opening.admin_debug_exempt,
        "a surface that shows the fixture is marked admin_debug_exempt"
    );
    opening.organization_seats
}

fn rules() -> String {
    format!("{MATERIAL}\n{PRODUCTS}\n{PRACTICE}\n{COUNTY_REVIEW}")
}

/// The Wayne County Commission as the game's `[county_government]` captures it: its 15 seats,
/// its calendar, its fee and its two parties on their opening lines.
fn commission() -> CountyGovernmentTerms {
    CountyGovernmentTerms {
        county: *b"26163",
        terms: babylon_practice_contract::wayne_county_commission_terms(),
        calendar: babylon_practice_contract::CountyElectionCalendar::new(
            babylon_practice_contract::GOVERNMENT_OPENING,
            2024,
            4,
        )
        .expect("the Commission's calendar"),
        incumbents: INCUMBENTS,
        filing_fee_micros: babylon_practice_contract::MICHIGAN_COUNTY_FILING_FEE_MICROS,
        parties: Some(
            PartyTerms::new(
                babylon_practice_contract::michigan_parties(),
                babylon_practice_contract::wayne_county_commission_opening_lines(),
                babylon_practice_contract::MICHIGAN_QUALIFYING_PETITION_MINIMUM,
            )
            .expect("Wayne's party terms"),
        ),
    }
}

/// A session opening with the organization in `seats` of the Commission: the county keeps the
/// body so, and the organization's election book holds the same seats.
fn seated(seats: &[u16]) -> Session {
    let terms = commission();
    let mut body = terms.opening_body().expect("the Commission opens");
    for seat in &mut body.seats {
        if seats.contains(&seat.number) {
            seat.organization = ORGANIZATION;
        }
    }
    let options = Options::default();
    let county = county_fixture::county_register(options);
    let county = CountyReviewRegister::try_new(
        county.config().clone(),
        CountyReviewState {
            government: Some(CountyGovernment::standing(body)),
            ..county.state().clone()
        },
    )
    .expect("the seated county follows its configuration");
    let mut config = county_fixture::organizer_config(options);
    assert_eq!(config.controlled_actor_id, ORGANIZATION);
    config.election = Some(
        OrganizerElectionTerms::of_county(&terms, 1, NEIGHBOURHOOD, terms.filing_fee_micros, 260)
            .expect("the county's election terms"),
    );
    let mut state =
        babylon_practice_contract::initial_organizer_state(&config).expect("the campaign opens");
    let mut held = seats.to_vec();
    held.sort_unstable();
    state.election.as_mut().expect("an election book").seats = held;
    let foundation = michigan_dynamic_hex_foundation::michigan_dynamic_hex_foundation()
        .expect("the Michigan hex foundation builds");
    county_fixture::try_session_opening(
        foundation,
        &rules(),
        options,
        Opening {
            organizer: (config, state),
            county: Some(county),
            pay_fight: Some(PayFightRegister::opening()),
        },
    )
    .expect("the seated fixture opens a session")
    .with_county_government(Some(terms))
    .expect("the Commission is the county's")
}

/// One whole period with `choice`, prepared and committed.
fn period(session: &mut Session, choice: Option<OrganizerChoice>) {
    let accepted = choice.map(|choice| organizer_aid_fixture::commitment(session, choice));
    let candidate = organizer_aid_fixture::prepare(session, accepted.as_ref());
    let mut sink = CollectingSink::default();
    organizer_aid_fixture::commit(session, &mut sink, candidate);
}

/// The organization moves `bill` in period 1, and the body votes it in period 2. A floor it enacts
/// binds from the opening of period 3, whose orders the close of period 2 writes.
fn moved(seats: &[u16], bill: OrganizerBill) -> (Session, Vec<CountyGovernment>) {
    let mut session = seated(seats);
    let mut governments = Vec::new();
    for choice in [Some(OrganizerChoice::MoveBill { bill }), None] {
        period(&mut session, choice);
        governments.push(government(session.material()));
    }
    (session, governments)
}

fn government(register: &MaterialWorldRegister) -> CountyGovernment {
    register
        .county_review()
        .and_then(|county| county.state().government.clone())
        .expect("the county keeps its government")
}

/// The county's law: the rows above it and the rows its body enacted.
fn law(government: &CountyGovernment) -> LawRegister {
    let mut rows = vec![
        babylon_practice_contract::michigan_minimum_wage_row(),
        babylon_practice_contract::michigan_local_labour_preemption_row(),
        babylon_practice_contract::michigan_public_strike_ban_row(),
        babylon_practice_contract::federal_minimum_wage_row(),
    ];
    rows.extend(government.law.enacted.iter().cloned());
    LawRegister::new(rows).expect("the county's register")
}

fn monetary(register: &MaterialWorldRegister) -> &MonetaryCircuit {
    let CircuitAccounting::Monetary(economy) = &register.state().accounting else {
        panic!("the county world is monetary");
    };
    economy
}

/// The grant the county's account pays the first workplace each period.
fn grant(register: &MaterialWorldRegister) -> i128 {
    let account = PublicAccountId::from_bytes(
        county_fixture::county_config(Options::default()).public_account_id,
    );
    monetary(register)
        .financial
        .public_allocations
        .iter()
        .find(|row| {
            row.public_account == account
                && row.recipient == AccountId::Site(organizer_aid_fixture::site(1))
        })
        .expect("the county funds the first workplace")
        .amount_per_period
        .micro_units()
}

/// Each wage row at the first workplace: its rate and its hours on the rolls in the period.
fn workplace_rows(register: &MaterialWorldRegister) -> Vec<(i128, u64)> {
    let economy = monetary(register);
    let period = register.state().period;
    economy
        .employment
        .iter()
        .filter(|terms| terms.site_id == organizer_aid_fixture::site(1))
        .filter_map(|terms| match terms.compensation {
            LaborCompensation::Wage(rate) => Some((
                rate.micro_units(),
                economy
                    .member_labor
                    .iter()
                    .find(|row| row.member_id == terms.member_id && row.period == period)
                    .map_or(0, |row| row.available_hours),
            )),
            _ => None,
        })
        .collect()
}

const fn county_floor() -> OrganizerBill {
    OrganizerBill::CountyPayFloor(OrganizerRate {
        hourly_micros: FLOOR_MICROS,
    })
}

#[test]
fn the_fixture_opens_the_organization_holding_ten_seats_and_moves_a_bill_from_them() {
    let seats = fixture_seats();
    assert_eq!(seats, (1..=10).collect::<Vec<_>>());
    let mut session = seated(&seats);
    let opening = government(session.material());
    assert_eq!(
        opening.body.held_by(),
        Ok(Some(ORGANIZATION)),
        "8 or more seats hold the body"
    );
    assert_eq!(
        opening
            .body
            .seats
            .iter()
            .filter(|seat| seat.organization == ORGANIZATION)
            .count(),
        10
    );
    period(
        &mut session,
        Some(OrganizerChoice::MoveBill {
            bill: county_floor(),
        }),
    );
    let journal = session
        .material()
        .organizer_journal()
        .and_then(|journal| journal.latest())
        .expect("the period's entries");
    assert_eq!(journal.receipts[0].outcome, OrganizerOutcome::BillMoved);
    let motion = government(session.material())
        .law
        .motion
        .expect("the body holds the motion until its vote");
    assert_eq!((motion.moved_period, motion.mover), (1, ORGANIZATION));
}

/// Design E.3: with 8 seats the bill passes and the Executive's veto stands; with 10 it is law,
/// voted and news at N+1 and in force at N+2 (D.3).
#[test]
fn eight_seats_meet_the_veto_and_ten_make_law_in_force_two_periods_after_the_motion() {
    let seats = fixture_seats();
    let (_, eight) = moved(&seats[..8], county_floor());
    let call = eight[1]
        .law
        .roll_call
        .as_ref()
        .expect("the body voted at N+1");
    assert_eq!(call.voted_period, 2);
    assert_eq!((call.roll_call.ayes, call.roll_call.nays), (8, 7));
    assert!(call.roll_call.passed && call.roll_call.vetoed && !call.roll_call.overridden);
    assert_eq!(eight[1].law.enacted, Vec::new(), "the veto stands with 8");

    let (_, ten) = moved(&seats, county_floor());
    let call = ten[1]
        .law
        .roll_call
        .as_ref()
        .expect("the body voted at N+1");
    assert_eq!((call.roll_call.ayes, call.roll_call.nays), (10, 5));
    assert!(
        call.roll_call.vetoed && call.roll_call.overridden,
        "10 override the veto"
    );
    let row = ten[1]
        .law
        .enacted
        .first()
        .expect("the body enacted the floor");
    assert_eq!(row.effective.from, 3, "moved at 1, in force at 3");
    let register = law(&ten[1]);
    assert_eq!(register.status_at(row, 2), Ok(Some(LawStatus::Pending)));
    assert_eq!(register.status_at(row, 3), Ok(Some(LawStatus::InForce)));
}

/// Design E.4: a private pay floor passes with 10 and is void from the day it passes, naming the
/// Michigan row that voids it (2015 PA 105).
#[test]
fn a_private_pay_floor_passes_and_is_void_naming_the_row_above_it() {
    let (_, held) = moved(
        &fixture_seats(),
        OrganizerBill::PrivatePayFloor(OrganizerRate {
            hourly_micros: FLOOR_MICROS,
        }),
    );
    let row = held[1].law.enacted.first().expect("the body enacted it");
    let by = babylon_practice_contract::michigan_local_labour_preemption_row()
        .id()
        .expect("the Michigan row is named");
    for at in [2, 3] {
        assert_eq!(
            law(&held[1]).status_at(row, at),
            Ok(Some(LawStatus::Preempted { by })),
            "period {at}"
        );
    }
}

/// Design E.5: the county's pay floor lifts the rows under it from the period it binds. At the
/// close of the vote the county raises its grant to the workplace by exactly the lifted hours
/// times the rise, and the weighings write the floor as the rate of the opening it binds from.
#[test]
fn the_floor_in_force_raises_the_grant_by_the_exact_sum_and_writes_the_next_rate() {
    let (session, _) = moved(&fixture_seats(), county_floor());
    let before = workplace_rows(session.material());
    assert!(
        !before.is_empty(),
        "the county funds a workplace that pays a wage"
    );
    assert!(before.iter().all(|(rate, _)| *rate == WAGE_MICROS));
    let rise: i128 = before
        .iter()
        .map(|(rate, hours)| i128::from(*hours) * (FLOOR_MICROS - rate))
        .sum();
    assert!(rise > 0, "the crew works hours under the floor");
    assert_eq!(
        grant(session.material()) - GRANT_MICROS,
        rise,
        "the grant rose by exactly the lifted hours times the rise, once"
    );
    let orders = session
        .material()
        .pay_fight()
        .and_then(PayFightRegister::orders)
        .expect("the next opening's orders");
    assert_eq!(orders.period, 3);
    assert!(orders
        .rates
        .iter()
        .any(|order| order.site_id == organizer_aid_fixture::site(1)
            && order.rate.micro_units() == FLOOR_MICROS));

    // The county world does not staff in place, so its close carries no orders and the play
    // stops at the vote: the rate order is applied by the country, whose people look for work in
    // their place (`material_replay`'s close), and an employer's cut is restored at the unit level
    // (`county_seats_fixture_tests`).
}

/// A play is one state: the same fixture and the same bills give the same bytes.
#[test]
fn the_fixture_replays_to_the_same_bytes() {
    let play = || {
        let (session, _) = moved(&fixture_seats(), county_floor());
        (
            session.material().canonical_bytes().to_vec(),
            session.current_world_hash().expect("the world hashes"),
        )
    };
    assert_eq!(play(), play());
}
