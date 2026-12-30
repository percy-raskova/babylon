//! The county's law on the tick (ADR364; elections and government design D.2 to D.6, E.3 to E.5,
//! F.3 step 5): a bill moved at N is voted and news at N+1 and in force at N+2; the roll call is
//! 14 to 1 on one seat, a veto with 8 and law with 10; a private pay floor passes and is void at
//! once; an order in force sets what the county protects and the county's own rule is not called;
//! a county pay floor lifts only the rows under it, raises their workplace's grant by the exact
//! sum, restores an employer's cut at the next opening and runs into the county's debt bind;
//! county relief in force pays each unit of the relief session at its price.

use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, CircuitAccounting, DebtOrder, LaborCompensation, MaterialCatalog,
    MaterialCircuitState, PayFightBook, PeriodOrders, PublicAccountId, PublicTransferTreatment,
    RateOrder, SiteId, UnitId,
};
use babylon_practice_contract::{
    Body, CausalEvent, CountyDebtOrder, CountyElectionCalendar, CountyGovernment,
    CountyGovernmentTerms, CountyLapsedMotion, CountyMotion, CountyReviewConfig, CountyReviewState,
    DecisionKind, EnactingAct, EventActor, EventCause, EventId, EventKind, FloorStep, LapseReason,
    LawEffective, LawJurisdiction, LawRow, LawStatus, LawValue, Lever, PerceivedThreat, ReliefStep,
    StateForces, StreetPolicing, GOVERNMENT_OPENING,
};

use super::county_debt_bind_tests as bind;
use super::county_government_tests;
use super::county_review_execution;
use super::county_review_tests;
use super::pay_fight::{PayFightAsks, PayFightRegister};
use super::tests::agency_control;
use super::{county_law, CountyReviewRegister};
use super::{CountyReviewRegisterError, MaterialWorldError, MaterialWorldRegister};
use crate::causal_events::ClosedPay;

/// The holder of every seat as the game opens. A fixture.
const INCUMBENTS: u64 = 900_900;
/// The organization that moves the bills: the fixture organizer's own actor.
const MOVER: u64 = 101;
/// The county administration, by its actor identity in the fixture configuration.
const COUNTY_ACTOR: u64 = 900;
/// The period a bill is moved in.
const MOVED: u64 = 60;
/// The fixture employer's rate: $24 an hour.
const RATE_MICROS: i128 = 24_000_000;

fn terms() -> CountyGovernmentTerms {
    CountyGovernmentTerms {
        county: *b"26163",
        terms: babylon_practice_contract::wayne_county_commission_terms(),
        calendar: CountyElectionCalendar::new(GOVERNMENT_OPENING, 2024, 4)
            .expect("the Commission's calendar"),
        incumbents: INCUMBENTS,
        filing_fee_micros: babylon_practice_contract::MICHIGAN_COUNTY_FILING_FEE_MICROS,
        parties: None,
    }
}

/// The Commission with the mover seated in the first `won` seats.
fn body_with(won: usize) -> Body {
    let mut body = terms().opening_body().expect("the Commission opens");
    for seat in body.seats.iter_mut().take(won) {
        seat.organization = MOVER;
        seat.seated_period = 53;
        seat.term_ends_period = 105;
    }
    body
}

fn governed(won: usize) -> CountyGovernment {
    CountyGovernment::standing(body_with(won))
}

/// A bill of the county's, moved in `moved` and in force two periods later.
fn bill(lever: Lever, value: LawValue, moved: u64) -> LawRow {
    let from = moved + 2;
    let value = match value {
        LawValue::Floor(steps) => LawValue::Floor(
            steps
                .into_iter()
                .map(|step| FloorStep {
                    from_period: from,
                    ..step
                })
                .collect(),
        ),
        other => other,
    };
    LawRow {
        jurisdiction: LawJurisdiction::Place(*b"26163"),
        lever,
        scope: lever.scope(),
        value,
        band: None,
        effective: LawEffective { from, until: None },
        enacting_act: EnactingAct::Event(EventId([7; 32])),
    }
}

fn floor(lever: Lever, micros: i128, moved: u64) -> LawRow {
    bill(
        lever,
        LawValue::Floor(vec![FloorStep {
            from_period: 0,
            hourly_micros: micros,
        }]),
        moved,
    )
}

fn motion(bill: LawRow, moved: u64) -> CountyMotion {
    CountyMotion {
        moved_period: moved,
        mover: MOVER,
        receipt_id: [7; 32],
        bill,
    }
}

/// The government after `bill` is moved at `MOVED` with the mover in `won` seats, and after the
/// vote of the period after.
fn moved_and_voted(won: usize, bill: LawRow) -> (CountyGovernment, CountyGovernment) {
    let terms = terms();
    let moved = county_law::hold_law(
        Some(&terms),
        Some(governed(won)),
        Some(motion(bill, MOVED)),
        MOVED,
    )
    .expect("the motion is received")
    .expect("a government holds the motion");
    let voted = county_law::hold_law(Some(&terms), Some(moved.clone()), None, MOVED + 1)
        .expect("the body votes")
        .expect("the government stands");
    (moved, voted)
}

fn writes(events: &[CausalEvent]) -> Vec<String> {
    events.iter().map(|event| event.writes.join(",")).collect()
}

#[test]
fn validate_orders_admits_a_rate_order_written_for_a_county_funded_workplace() {
    // The one assumption step 5 rests on (design F.4, K.2): the pay fight's section carries a rate
    // order at the workplace the county's account funds.
    let order = RateOrder {
        site_id: agency_control::site(agency_control::EMPLOYER),
        unit_id: UnitId::from_bytes(county_review_tests::config(1).crews[0].unit_id),
        rate: Currency::from_micro_units(30_000_000),
    };
    let orders = PeriodOrders {
        rates: vec![order],
        ..PeriodOrders::none(3)
    };
    let register = PayFightRegister::try_new(PayFightBook::default(), Some(orders.clone()))
        .expect("a rate order is the weighings' own kind of order");
    assert_eq!(register.orders(), Some(&orders));
}

#[test]
fn no_motion_and_no_government_keep_no_law() {
    assert_eq!(
        county_law::hold_law(Some(&terms()), None, None, MOVED),
        Ok(None),
        "a play in which no seat moves a bill keeps no government"
    );
    let government = governed(1);
    assert_eq!(
        county_law::hold_law(Some(&terms()), Some(government.clone()), None, MOVED),
        Ok(Some(government)),
        "a government with nothing moved stands as it was"
    );
}

#[test]
fn a_bill_moved_at_n_is_news_at_n_plus_1_and_in_force_at_n_plus_2() {
    let row = floor(Lever::CountyPayFloor, 30_000_000, MOVED);
    let (moved, voted) = moved_and_voted(10, row.clone());
    assert_eq!(moved.law.motion, Some(motion(row.clone(), MOVED)));
    assert_eq!(moved.law.enacted, Vec::new(), "nothing is law at N");
    assert_eq!(voted.law.motion, None);
    let record = voted.law.roll_call.as_ref().expect("the body voted at N+1");
    assert_eq!(record.voted_period, MOVED + 1);
    assert!(record.roll_call.enacted());
    assert_eq!(voted.law.enacted, vec![row]);
    let county = *b"26163";
    for (period, floor) in [(MOVED + 1, None), (MOVED + 2, Some(30_000_000))] {
        assert_eq!(
            county_law::floor_in_force(Some(&voted), county, period),
            Ok(floor),
            "the floor binds from N+2 and not before (period {period})"
        );
    }

    let act = EventId([42; 32]);
    let at_n = county_law::law_events(Some(&moved), MOVED, COUNTY_ACTOR, 3, Some(act))
        .expect("the motion's events");
    assert_eq!(
        writes(&at_n.events),
        vec![format!("county_motion/county_pay_floor/{MOVER}")]
    );
    assert_eq!(at_n.events[0].causes, vec![EventCause::Event(act)]);
    assert_eq!(
        county_law::law_events(Some(&moved), MOVED, COUNTY_ACTOR, 3, None).map(|_| ()),
        Err(babylon_practice_contract::PeriodEventsError::Event(
            babylon_practice_contract::EventError::OutcomeWithoutEventCause
        )),
        "a motion is news only of the act that moved it"
    );

    let at_n1 = county_law::law_events(Some(&voted), MOVED + 1, COUNTY_ACTOR, 0, None)
        .expect("the roll call's events");
    let news = writes(&at_n1.events);
    assert_eq!(news[0], "county_roll_call/county_pay_floor/ayes/10/nays/5");
    assert_eq!(
        news.last().map(String::as_str),
        Some("county_law_enacted/county_pay_floor/pending")
    );
    assert_eq!(at_n1.decisions.len(), 1);
    assert_eq!(at_n1.decisions[0].kind, DecisionKind::CountyRollCall);
    assert_eq!(at_n1.decisions[0].digest, record.digest());

    let at_n2 = county_law::law_events(Some(&voted), MOVED + 2, COUNTY_ACTOR, 0, None)
        .expect("the law's events");
    assert_eq!(
        writes(&at_n2.events),
        vec!["county_law_in_force/county_pay_floor".to_owned()]
    );
    assert_eq!(at_n2.events[0].kind, EventKind::Act);
    assert_eq!(at_n2.decisions[0].kind, DecisionKind::CountyLaw);
    assert_eq!(
        county_law::law_events(Some(&voted), MOVED + 3, COUNTY_ACTOR, 0, None)
            .expect("a quiet period")
            .events
            .len(),
        0,
        "a law is news once, in its first period"
    );
}

/// Design D.3: a bill moved at N whose mover lost every seat at the seating of N+1 lapses at
/// N+1. The body takes no roll call, nothing is enacted, and the county administration says so,
/// citing the motion.
#[test]
fn a_bill_whose_mover_holds_no_seat_at_its_roll_call_lapses() {
    let terms = terms();
    let row = floor(Lever::CountyPayFloor, 30_000_000, MOVED);
    let moved = county_law::hold_law(
        Some(&terms),
        Some(governed(1)),
        Some(motion(row.clone(), MOVED)),
        MOVED,
    )
    .expect("the motion is received")
    .expect("a government holds the motion");
    let unseated = CountyGovernment {
        body: body_with(0),
        ..moved
    };
    let lapsed = county_law::hold_law(Some(&terms), Some(unseated), None, MOVED + 1)
        .expect("a motion without a seat lapses and the period goes on")
        .expect("the government stands");
    let record = CountyLapsedMotion {
        lapsed_period: MOVED + 1,
        motion: motion(row, MOVED),
        reason: LapseReason::MoverHoldsNoSeat,
    };
    assert_eq!(lapsed.law.lapsed, vec![record.clone()]);
    assert_eq!(lapsed.law.motion, None, "nothing waits");
    assert_eq!(lapsed.law.roll_call, None, "the body took no roll call");
    assert_eq!(lapsed.law.enacted, Vec::new(), "nothing is enacted");

    let news = county_law::law_events(Some(&lapsed), MOVED + 1, COUNTY_ACTOR, 2, None)
        .expect("the lapse's events");
    assert_eq!(
        writes(&news.events),
        vec!["county_motion_lapsed/county_pay_floor/mover_holds_no_seat".to_owned()]
    );
    let act = &news.events[0];
    assert_eq!(act.kind, EventKind::Act);
    assert_eq!(act.actor, Some(EventActor::StateApparatus(COUNTY_ACTOR)));
    assert_eq!(act.causes, vec![EventCause::Decision(record.digest())]);
    assert_eq!(news.decisions.len(), 1);
    assert_eq!(news.decisions[0].kind, DecisionKind::CountyMotionLapsed);
    assert_eq!(news.decisions[0].digest, record.digest());
    assert_eq!(
        county_law::law_events(Some(&lapsed), MOVED + 2, COUNTY_ACTOR, 0, None)
            .expect("a quiet period")
            .events
            .len(),
        0,
        "a lapse is news once"
    );
}

/// Design D.3: a bill moved in the period whose seating took its mover's last seat lapses in that
/// period. The motion is news of the act that moved it, and its lapse follows.
#[test]
fn a_bill_moved_in_the_period_its_mover_lost_every_seat_lapses_at_once() {
    let row = bill(
        Lever::OrderWhenShort,
        LawValue::DebtOrder(CountyDebtOrder::Force),
        MOVED,
    );
    let lapsed = county_law::hold_law(
        Some(&terms()),
        Some(governed(0)),
        Some(motion(row.clone(), MOVED)),
        MOVED,
    )
    .expect("a motion without a seat lapses and the period goes on")
    .expect("the government keeps the lapse");
    let record = CountyLapsedMotion {
        lapsed_period: MOVED,
        motion: motion(row, MOVED),
        reason: LapseReason::MoverHoldsNoSeat,
    };
    assert_eq!(lapsed.law.lapsed, vec![record.clone()]);
    assert_eq!(lapsed.law.motion, None, "nothing waits for the next period");
    assert_eq!(
        county_law::hold_law(Some(&terms()), Some(lapsed.clone()), None, MOVED + 1),
        Ok(Some(lapsed.clone())),
        "no roll call follows a lapse"
    );

    let act = EventId([42; 32]);
    let news = county_law::law_events(Some(&lapsed), MOVED, COUNTY_ACTOR, 3, Some(act))
        .expect("the motion's and the lapse's events");
    assert_eq!(
        writes(&news.events),
        vec![
            format!("county_motion/order_when_short/{MOVER}"),
            "county_motion_lapsed/order_when_short/mover_holds_no_seat".to_owned(),
        ]
    );
    assert_eq!(news.events[0].causes, vec![EventCause::Event(act)]);
    assert_eq!(
        news.events[1].causes,
        vec![EventCause::Decision(record.digest())]
    );
    assert_eq!(
        (news.events[0].ordinal, news.events[1].ordinal),
        (3, 4),
        "the motion, then its lapse"
    );
}

/// The motions a period's law still refuses: another period's, another body's, or one in force at
/// the wrong period. A seat is not among them: without one a motion lapses.
#[test]
fn a_motion_out_of_shape_is_still_refused() {
    let row = floor(Lever::CountyPayFloor, 30_000_000, MOVED);
    let mut elsewhere = row.clone();
    elsewhere.jurisdiction = LawJurisdiction::Place(*b"26125");
    let late = floor(Lever::CountyPayFloor, 30_000_000, MOVED + 1);
    for (bill, moved) in [(row, MOVED - 1), (elsewhere, MOVED), (late, MOVED)] {
        for won in [0, 1] {
            assert_eq!(
                county_law::hold_law(
                    Some(&terms()),
                    Some(governed(won)),
                    Some(motion(bill.clone(), moved)),
                    MOVED,
                ),
                Err(MaterialWorldError::CountyReview(
                    CountyReviewRegisterError::Government
                ))
            );
        }
    }
}

#[test]
fn the_opponents_roll_call_is_14_to_1_and_8_seats_meet_the_veto() {
    let row = floor(Lever::CountyPayFloor, 30_000_000, MOVED);
    let (_, one) = moved_and_voted(1, row.clone());
    let call = &one
        .law
        .roll_call
        .as_ref()
        .expect("the body voted")
        .roll_call;
    assert_eq!((call.ayes, call.nays), (1, 14));
    assert!(!call.passed);
    assert_eq!(one.law.enacted, Vec::new());
    let news = county_law::law_events(Some(&one), MOVED + 1, COUNTY_ACTOR, 0, None)
        .expect("the roll call's events");
    assert_eq!(
        writes(&news.events).last().map(String::as_str),
        Some("county_bill_failed/county_pay_floor")
    );

    let (_, eight) = moved_and_voted(8, row);
    let call = &eight
        .law
        .roll_call
        .as_ref()
        .expect("the body voted")
        .roll_call;
    assert!(call.passed && call.vetoed && !call.overridden);
    assert_eq!(eight.law.enacted, Vec::new(), "the veto stands with 8");
    assert_eq!(
        county_law::floor_in_force(Some(&eight), *b"26163", MOVED + 2),
        Ok(None)
    );
}

#[test]
fn a_private_pay_floor_passes_and_is_void_at_once_naming_the_row_that_voids_it() {
    let row = floor(Lever::PrivatePayFloor, 20_000_000, MOVED);
    let (_, voted) = moved_and_voted(10, row.clone());
    assert_eq!(voted.law.enacted, vec![row], "the body enacts it");
    let by = babylon_practice_contract::michigan_local_labour_preemption_row()
        .id()
        .expect("the Michigan row is named");
    let hex = by.0.iter().fold(String::new(), |mut out, byte| {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
        out
    });
    let at_vote = county_law::law_events(Some(&voted), MOVED + 1, COUNTY_ACTOR, 0, None)
        .expect("the roll call's events");
    assert_eq!(
        writes(&at_vote.events).last(),
        Some(&format!(
            "county_law_enacted/private_pay_floor/preempted/{hex}"
        )),
        "it is void from the day it passes (2015 PA 105)"
    );
    let at_force = county_law::law_events(Some(&voted), MOVED + 2, COUNTY_ACTOR, 0, None)
        .expect("the law's events");
    assert_eq!(
        writes(&at_force.events),
        vec![format!("county_law_preempted/private_pay_floor/{hex}")]
    );
    let register = county_law::register_of(Some(&voted)).expect("the county's register");
    assert_eq!(
        register.status_at(&voted.law.enacted[0], MOVED + 2),
        Ok(Some(LawStatus::Preempted { by }))
    );
}

/// How the police go after the street (ADR492) is the county's to vote: in force two periods after the motion, for its
/// own county alone, and a later row takes its place.
#[test]
fn a_policing_policy_in_force_is_the_countys_last() {
    let row = |policy, moved| bill(Lever::StreetPolicing, LawValue::Policing(policy), moved);
    let (_, mut voted) = moved_and_voted(10, row(StreetPolicing::ReportedThefts, MOVED));
    let wayne = LawJurisdiction::Place(*b"26163");
    let policy = |held: &CountyGovernment, county, period| {
        county_law::policing_in_force(held, county, period).expect("the register reads")
    };
    assert_eq!(policy(&voted, wayne, MOVED + 1), None);
    assert_eq!(
        policy(&voted, wayne, MOVED + 2),
        Some(StreetPolicing::ReportedThefts)
    );
    assert_eq!(
        policy(&voted, LawJurisdiction::Place(*b"26125"), MOVED + 2),
        None,
        "another county's police go by their own"
    );
    voted
        .law
        .enacted
        .push(row(StreetPolicing::NoJail, MOVED + 5));
    assert_eq!(
        policy(&voted, wayne, MOVED + 6),
        Some(StreetPolicing::ReportedThefts)
    );
    assert_eq!(
        policy(&voted, wayne, MOVED + 7),
        Some(StreetPolicing::NoJail)
    );
}

#[test]
fn an_order_in_force_sets_what_the_county_protects_and_its_own_rule_is_not_called() {
    let row = bill(
        Lever::OrderWhenShort,
        LawValue::DebtOrder(CountyDebtOrder::Force),
        MOVED,
    );
    let (_, voted) = moved_and_voted(10, row);
    assert_eq!(
        county_law::order_in_force(Some(&voted), MOVED + 1),
        Ok(None)
    );
    let order = county_law::order_in_force(Some(&voted), MOVED + 2).expect("the register reads");
    assert_eq!(order, Some(CountyDebtOrder::Force));

    let threat = PerceivedThreat::from_city_pd(&[], 0, MOVED);
    let (_, mut ruled) = bind::world();
    assert_eq!(bind::debt(&ruled).protects, DebtOrder::Creditors);
    assert_eq!(bind::debt(&ruled).memory, None);
    county_law::hold_debt_order(bind::county(), order, Some(threat), &mut ruled)
        .expect("the law orders the county");
    assert_eq!(bind::debt(&ruled).protects, DebtOrder::Force);
    assert_eq!(
        bind::debt(&ruled).memory,
        None,
        "the county's own rule, which remembers its readings at its first choice, was not called"
    );

    let (_, mut chosen) = bind::world();
    county_law::hold_debt_order(bind::county(), None, Some(threat), &mut chosen)
        .expect("the county chooses");
    assert!(
        bind::debt(&chosen).memory.is_some(),
        "with no row in force the county chooses as before"
    );
    assert_eq!(bind::debt(&chosen).protects, DebtOrder::Creditors);
}

/// The closed period 1 of the county's paid world, where the county's account funds the employer.
fn closed_world() -> MaterialCircuitState {
    let (catalog, opening) = county_review_tests::plain_register();
    let opening = opening
        .with_county_review(
            &catalog,
            county_review_tests::county_with(county_review_tests::config(1)),
            None,
        )
        .expect("the county fits the paid world");
    opening
        .prepare_next(&catalog)
        .expect("the closed period prepares")
        .register()
        .state()
        .clone()
}

fn account() -> PublicAccountId {
    PublicAccountId::from_bytes(county_review_tests::config(1).public_account_id)
}

fn employer() -> SiteId {
    agency_control::site(agency_control::EMPLOYER)
}

fn grant(state: &MaterialCircuitState) -> i128 {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the paid world keeps money");
    };
    economy
        .financial
        .public_allocations
        .iter()
        .find(|row| row.public_account == account() && row.recipient == AccountId::Site(employer()))
        .expect("the county funds the employer")
        .amount_per_period
        .micro_units()
}

/// Each wage row at the employer: its rate and its hours on the rolls in the state's period.
fn employer_rows(state: &MaterialCircuitState) -> Vec<(i128, u64)> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the paid world keeps money");
    };
    economy
        .employment
        .iter()
        .filter(|terms| terms.site_id == employer())
        .filter_map(|terms| match terms.compensation {
            LaborCompensation::Wage(rate) => Some((
                rate.micro_units(),
                economy
                    .member_labor
                    .iter()
                    .find(|row| row.member_id == terms.member_id && row.period == state.period)
                    .map_or(0, |row| row.available_hours),
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn the_floor_lifts_only_rows_under_it_and_the_grant_rises_by_the_exact_sum() {
    let state = closed_world();
    let rows = employer_rows(&state);
    assert!(
        !rows.is_empty(),
        "the county funds a workplace that pays a wage"
    );
    assert!(rows.iter().all(|(rate, _)| *rate == RATE_MICROS));
    let hours: u64 = rows.iter().map(|(_, hours)| hours).sum();
    assert!(hours > 0, "the employer has hours on the rolls");

    assert_eq!(
        county_law::floor_lifts(account(), RATE_MICROS, &state),
        Ok(Vec::new()),
        "a floor at the rate lifts nobody"
    );
    assert_eq!(
        county_law::floor_lifts(account(), 20_000_000, &state),
        Ok(Vec::new()),
        "a floor under the rate lifts nobody"
    );
    let floor = 30_000_000;
    let lifts = county_law::floor_lifts(account(), floor, &state).expect("the floor reads");
    assert_eq!(lifts.len(), 1, "one workplace and unit is under the floor");
    let rise = i128::from(hours) * (floor - RATE_MICROS);
    assert_eq!(lifts[0].site_id, employer());
    assert_eq!(lifts[0].grant_rise.micro_units(), rise);

    let mut raised = state.clone();
    let before = grant(&raised);
    county_law::raise_grants(account(), &lifts, &mut raised).expect("the grants rise");
    assert_eq!(
        grant(&raised) - before,
        rise,
        "the grant rises by exactly the lifted hours times the rise"
    );
    let orders = county_law::floor_orders(None, &lifts, floor, 2).expect("the orders");
    assert_eq!(
        orders.map(|orders| orders.rates),
        Some(vec![RateOrder {
            site_id: employer(),
            unit_id: lifts[0].unit_id,
            rate: Currency::from_micro_units(floor),
        }])
    );
    assert_eq!(
        county_law::floor_orders(None, &[], floor, 2),
        Ok(None),
        "no lift writes no order"
    );
}

#[test]
fn an_employers_cut_is_restored_at_the_next_opening_and_the_weighings_rate_composes_by_the_higher()
{
    let floor = 30_000_000;
    let mut cut = closed_world();
    // PF4 cut the employer one step (250 basis points) under the floor at the close.
    let stepped = floor - floor * 250 / 10_000;
    let CircuitAccounting::Monetary(economy) = &mut cut.accounting else {
        panic!("the paid world keeps money");
    };
    for terms in &mut economy.employment {
        if terms.site_id == employer() {
            if let LaborCompensation::Wage(rate) = &mut terms.compensation {
                *rate = Currency::from_micro_units(stepped);
            }
        }
    }
    let lifts = county_law::floor_lifts(account(), floor, &cut).expect("the floor reads");
    assert_eq!(lifts.len(), 1, "the cut row is under the floor again");
    let orders = county_law::floor_orders(None, &lifts, floor, 2)
        .expect("the orders")
        .expect("an order");
    assert_eq!(
        orders.rates[0].rate.micro_units(),
        floor,
        "the next opening restores the floor"
    );

    let unit = lifts[0].unit_id;
    let higher = RateOrder {
        site_id: employer(),
        unit_id: unit,
        rate: Currency::from_micro_units(floor + 1),
    };
    let lower = RateOrder {
        rate: Currency::from_micro_units(floor - 1),
        ..higher
    };
    for (weighed, kept) in [(higher, floor + 1), (lower, floor)] {
        let orders = PeriodOrders {
            rates: vec![weighed],
            ..PeriodOrders::none(2)
        };
        let merged = county_law::floor_orders(Some(orders), &lifts, floor, 2)
            .expect("the orders merge")
            .expect("an order");
        assert_eq!(merged.rates.len(), 1, "one order a workplace and unit");
        assert_eq!(merged.rates[0].rate.micro_units(), kept);
    }
}

#[test]
fn the_raise_meets_the_county_debt_bind_and_the_county_is_short_sooner() {
    // The county of ADR362's bind, receiving 45 dollars a period against its rows (40: City PD's
    // visit 5, the grant 10, City PD's force 20, relief 5) and its service (3, growing): it pays
    // everything. The floor raises the grant at the first opening after the vote (design E.5).
    const RECEIPTS: i128 = 45;
    // Each period's relief paid and City PD's force paid, of what each asked.
    let play = |raise: i128| {
        let (catalog, mut state) = bind::world();
        if raise > 0 {
            let lift = county_law::FloorLift {
                site_id: bind::site(),
                unit_id: UnitId::from_bytes([6; 32]),
                grant_rise: Currency::from_micro_units(bind::dollars(raise)),
            };
            county_law::raise_grants(bind::county(), &[lift], &mut state).expect("the grant rises");
        }
        let mut paid = Vec::new();
        for _ in 2..=4 {
            bind::between_periods_receiving(&mut state, RECEIPTS);
            // The cap is held to the rows, as the county's step holds it.
            bind::economy_mut(&mut state).financial.public_budgets[0].period_cap =
                Currency::from_micro_units(bind::dollars(40 + raise));
            let relief = |state: &MaterialCircuitState| {
                bind::economy(state)
                    .book
                    .cash(AccountId::Household(bind::household()))
                    .expect("the household keeps cash")
                    .micro_units()
            };
            let before = relief(&state);
            state = babylon_material_circuit::advance_material_circuit(&catalog, &state)
                .expect("the period closes")
                .state;
            paid.push((relief(&state) - before, bind::force_paid(&state).0));
        }
        paid
    };
    let (relief, force) = (bind::dollars(5), bind::dollars(20));
    assert_eq!(
        play(0),
        vec![(relief, force); 3],
        "without the row the county pays every row in every period"
    );
    let raised = play(5);
    assert!(
        raised[0].0 < relief && raised[0].1 == force,
        "with the row the county is short at the first opening, and the cut falls first on \
         relief: {raised:?}"
    );
    let deeper = play(10);
    assert!(
        deeper[0].0 == 0 && deeper[0].1 < force,
        "a deeper raise cuts relief whole and then the claim it does not protect, City PD's \
         force under creditors first: {deeper:?}"
    );
}

/// The paid world opening period 1 with the mover in 10 seats and a county pay floor of
/// `floor` moved at period 0: voted at 1, in force at 2.
fn governed_opening(floor: i128) -> (MaterialCatalog, MaterialWorldRegister, LawRow) {
    governed_opening_with(10, floor)
}

/// The paid world opening period 1 with the mover in `won` seats and a county pay floor of
/// `floor` moved at period 0.
fn governed_opening_with(
    won: usize,
    floor: i128,
) -> (MaterialCatalog, MaterialWorldRegister, LawRow) {
    let row = LawRow {
        effective: LawEffective {
            from: 2,
            until: None,
        },
        value: LawValue::Floor(vec![FloorStep {
            from_period: 2,
            hourly_micros: floor,
        }]),
        ..floor_row()
    };
    let county = county_review_tests::config(1);
    let mut government = governed(won);
    government.law.motion = Some(CountyMotion {
        moved_period: 0,
        mover: MOVER,
        receipt_id: [7; 32],
        bill: row.clone(),
    });
    let state = CountyReviewState {
        government: Some(government),
        ..county_review_tests::state_for(&county)
    };
    let (catalog, opening) = county_review_tests::plain_register();
    let opening = opening
        .with_county_review(
            &catalog,
            CountyReviewRegister::try_new(county, state)
                .expect("the governed state follows its configuration"),
            None,
        )
        .expect("the county fits the paid world");
    (catalog, opening, row)
}

#[test]
fn the_county_holds_its_floor_through_its_own_period_and_the_weighings_write_the_rate() {
    let floor = 30_000_000;
    let county = county_review_tests::config(1);
    let resolver = county_review_tests::resolver();
    let (catalog, opening, row) = governed_opening(floor);

    // A world that does not weigh the pay fight cannot carry the floor's rate.
    let mut unweighed = opening.prepare_next(&catalog).expect("the period closes");
    let (config, organizer, journal) = county_review_tests::organizer_for(&county);
    unweighed
        .set_organizer(
            &catalog,
            config.clone(),
            organizer.clone(),
            journal.clone(),
            &resolver,
        )
        .expect("the organizer binds");
    assert_eq!(
        county_review_execution::resolve(&mut unweighed, &catalog, &resolver, Some(&terms())),
        Err(MaterialWorldError::CountyReview(
            CountyReviewRegisterError::PayFloorWithoutOrders
        ))
    );

    let opening = opening
        .with_pay_fight(&catalog, PayFightRegister::opening(), None)
        .expect("the world weighs the pay fight");
    let mut prepared = opening.prepare_next(&catalog).expect("the period closes");
    prepared
        .set_organizer(&catalog, config, organizer, journal, &resolver)
        .expect("the organizer binds");
    let before = grant(prepared.register().state());
    let rows = employer_rows(prepared.register().state());
    county_review_execution::resolve(&mut prepared, &catalog, &resolver, Some(&terms()))
        .expect("the county's period resolves");
    // The period's events carry the roll call, citing it as the body's decision.
    let events = crate::causal_events::material_period_events(
        &opening,
        prepared.register(),
        &StateForces::default(),
        None,
        ClosedPay::default(),
    )
    .expect("the period's events are well formed");
    let roll_call = events
        .events()
        .iter()
        .find(|event| {
            event
                .writes
                .iter()
                .any(|write| write.starts_with("county_roll_call/"))
        })
        .expect("the roll call is news in the period of the vote");
    assert_eq!(
        roll_call.writes,
        vec!["county_roll_call/county_pay_floor/ayes/10/nays/5".to_owned()]
    );
    assert!(events
        .decisions()
        .iter()
        .any(|decision| decision.kind == DecisionKind::CountyRollCall));
    let government = prepared
        .register()
        .county_review()
        .and_then(|county| county.state().government.clone())
        .expect("the county keeps its government");
    assert_eq!(
        government.law.enacted,
        vec![row],
        "voted at 1, in force at 2"
    );
    let rise: i128 = rows
        .iter()
        .map(|(rate, hours)| i128::from(*hours) * (floor - rate))
        .sum();
    assert_eq!(grant(prepared.register().state()) - before, rise);
    prepared
        .weigh_pay_fight(&catalog, &PayFightAsks::default(), None, &[], &resolver)
        .expect("the close is weighed");
    let orders = prepared
        .register()
        .pay_fight()
        .and_then(PayFightRegister::orders)
        .expect("the next period's orders");
    assert_eq!(orders.period, 2);
    assert_eq!(
        orders
            .rates
            .iter()
            .map(|order| (order.site_id, order.rate.micro_units()))
            .collect::<Vec<_>>(),
        vec![(employer(), floor)]
    );
}

fn floor_row() -> LawRow {
    floor(Lever::CountyPayFloor, 30_000_000, MOVED)
}

/// Design D.3 on the tick: the county's period whose body holds no seat of the mover of the bill
/// waiting for its vote closes. The bill lapses, the county keeps nothing of it as law, and the
/// period's events carry the lapse as the county's act citing it.
#[test]
fn the_countys_period_closes_when_the_mover_holds_no_seat_at_the_roll_call() {
    let county = county_review_tests::config(1);
    let (catalog, opening, row) = governed_opening_with(0, 30_000_000);
    let opening = opening
        .with_pay_fight(&catalog, PayFightRegister::opening(), None)
        .expect("the world weighs the pay fight");
    let mut prepared = opening.prepare_next(&catalog).expect("the period closes");
    let (config, organizer, journal) = county_review_tests::organizer_for(&county);
    prepared
        .set_organizer(
            &catalog,
            config,
            organizer,
            journal,
            &county_review_tests::resolver(),
        )
        .expect("the organizer binds");
    let before = grant(prepared.register().state());
    county_review_execution::resolve(
        &mut prepared,
        &catalog,
        &county_review_tests::resolver(),
        Some(&terms()),
    )
    .expect("the county's period closes with the bill lapsed");
    let government = prepared
        .register()
        .county_review()
        .and_then(|county| county.state().government.clone())
        .expect("the county keeps its government");
    assert_eq!(government.law.roll_call, None);
    assert_eq!(government.law.enacted, Vec::new());
    assert_eq!(
        government
            .law
            .lapsed
            .iter()
            .map(|lapse| (lapse.lapsed_period, lapse.motion.bill.clone()))
            .collect::<Vec<_>>(),
        vec![(1, row)]
    );
    assert_eq!(grant(prepared.register().state()), before, "no floor lifts");
    let events = crate::causal_events::material_period_events(
        &opening,
        prepared.register(),
        &StateForces::default(),
        None,
        ClosedPay::default(),
    )
    .expect("the period's events are well formed");
    let lapse = events
        .events()
        .iter()
        .find(|event| {
            event
                .writes
                .iter()
                .any(|write| write.starts_with("county_motion_lapsed/"))
        })
        .expect("the lapse is news in the period of the roll call it did not get");
    assert_eq!(
        lapse.writes,
        vec!["county_motion_lapsed/county_pay_floor/mover_holds_no_seat".to_owned()]
    );
    assert!(events.events().iter().all(|event| !event
        .writes
        .iter()
        .any(|write| write.starts_with("county_roll_call"))));
    assert!(events
        .decisions()
        .iter()
        .any(|decision| decision.kind == DecisionKind::CountyMotionLapsed));
}

/// County relief of `unit_micros` a unit, enacted and in force from period `from`.
fn relief_row(unit_micros: i128, from: u64) -> LawRow {
    LawRow {
        jurisdiction: LawJurisdiction::Place(*b"26163"),
        lever: Lever::CountyRelief,
        scope: Lever::CountyRelief.scope(),
        value: LawValue::ReliefUnit(vec![ReliefStep {
            from_period: from,
            unit_micros,
        }]),
        band: None,
        effective: LawEffective { from, until: None },
        enacting_act: EnactingAct::Event(EventId([7; 32])),
    }
}

/// The Director's ruling of 19 December 2026 ("Yes, winnable"), on the tick: while a row of county
/// relief is in force, the county's relief session of the period pays each unit at the row's price,
/// so the lines it announces carry the raise; before the row is in force, or under a row below the
/// unit price, the county keeps its configuration and every byte.
#[test]
fn county_relief_in_force_pays_each_unit_of_the_session_at_its_price() {
    let (config, state, facts) = county_government_tests::period(57);
    let price = config.unit_price_micros;
    let mut government = governed(8);
    government.law.enacted = vec![relief_row(price * 2, 57)];
    let held = Some(&government);
    assert_eq!(
        county_law::relief_in_force(held, config.county, 57),
        Ok(Some(price * 2))
    );
    assert_eq!(
        county_law::relief_in_force(held, config.county, 56),
        Ok(None)
    );
    assert!(matches!(
        county_law::relief_config(&config, held, 56).expect("the register reads"),
        std::borrow::Cow::Borrowed(_)
    ));
    let mut under = governed(8);
    under.law.enacted = vec![relief_row(price - 1, 57)];
    assert!(matches!(
        county_law::relief_config(&config, Some(&under), 57).expect("the register reads"),
        std::borrow::Cow::Borrowed(_)
    ));

    let raised = county_law::relief_config(&config, held, 57).expect("the register reads");
    assert_eq!(raised.unit_price_micros, price * 2);
    let session = |config: &CountyReviewConfig| {
        county_review_execution::hold_period(config, &state, &facts, None)
            .expect("the county's period is held")
            .session
            .expect("a session is held")
            .record
    };
    let before = session(&config);
    let after = session(&raised);
    assert!(!before.lines.is_empty(), "the fixture's roll pays relief");
    assert_eq!(
        after.roll_total_micros,
        before.roll_total_micros * 2,
        "the roll's units are priced at the law's price"
    );
    for (record, unit) in [(&before, price), (&after, price * 2)] {
        for line in &record.lines {
            assert_eq!(
                line.amount_micros,
                i128::from(line.units) * unit,
                "every unit a line pays is paid at the price in force"
            );
        }
    }
}

/// A slate files for each of the seats it contests on a county pay floor.
fn floor_campaign(
    state: &CountyReviewState,
    seats: u16,
) -> (
    babylon_practice_contract::Slate,
    Vec<babylon_practice_contract::Candidacy>,
    LawRow,
) {
    use babylon_practice_contract::{Candidacy, Filing, Programme, Reach, Road, Slate};
    let rows: Vec<_> = state
        .roster
        .rows
        .iter()
        .map(|row| (row.key, row.households))
        .collect();
    let bill = floor(Lever::CountyPayFloor, 30_000_000, 54);
    let campaign = Slate::new(
        MOVER,
        Programme::new(vec![bill.clone()]).expect("the county floor"),
        (1..=seats).collect(),
        Reach::county_wide(terms().terms.seats, &rows).expect("the workforce knows the slate"),
    )
    .expect("file a slate");
    let filed: Vec<_> = campaign
        .seats
        .iter()
        .map(|&seat| Candidacy {
            organization: MOVER,
            seat,
            road: Road::WithoutAffiliation,
            filing: Filing::Filed { period: 40 },
        })
        .collect();
    (campaign, filed, bill)
}

/// Each district knows the floor the slate stands on. Close the
/// government's steps through the same count and seating, with the electorate and
/// its wages held fixed. The motion is made from a seat already held at opening.
fn election_and_motion(seats: u16, reopen: &[u64]) -> CountyGovernment {
    use babylon_practice_contract::{CountyCrewPay, OpeningCrew};
    let terms = terms();
    let (mut config, mut state, mut facts) = county_government_tests::period(1);
    config.groups[0].opening_households = 30;
    config.groups[0].roll_units = 0;
    state.roster = babylon_practice_contract::opening_roster(
        &config,
        &[OpeningCrew {
            crew: 0,
            at_work: 30,
            seeking: 0,
        }],
        &[],
    )
    .expect("a paid workforce across all districts");
    let (campaign, filed, bill) = floor_campaign(&state, seats);
    facts.groups[0].free_hours = 30;
    for at in 1..=56 {
        facts.period = at;
        let held = super::county_government::hold_government(
            Some(&terms),
            &config,
            &state,
            &facts,
            &[],
            if at == 40 { &filed } else { &[] },
            std::slice::from_ref(&campaign),
            || {
                Ok(vec![CountyCrewPay {
                    crew: 0,
                    hourly_micros: RATE_MICROS,
                    wages_micros: 30 * 160 * RATE_MICROS,
                }])
            },
        )
        .expect("the county counts and seats");
        state.government = county_law::hold_law(
            Some(&terms),
            held.government,
            (at == 54).then(|| motion(bill.clone(), at)),
            at,
        )
        .expect("the county hears the floor");
        if at < 40 {
            continue;
        }
        let government = state.government.as_ref().expect("the filed slate");
        assert_eq!(
            government.body.seats_held_by(MOVER),
            if at < 53 { 0 } else { usize::from(seats) }
        );
        if at == 51 {
            let pending = government
                .waiting
                .as_ref()
                .expect("await the January seating");
            assert_eq!((pending.counted_period, pending.seated_period), (51, 53));
            assert_eq!(pending.count.seats.len(), usize::from(seats));
            assert!(
                pending.count.seats.iter().all(|seat| seat.winner == MOVER),
                "{:?}",
                pending.count.seats
            );
            let votes: u64 = pending
                .count
                .seats
                .iter()
                .flat_map(|seat| &seat.slates)
                .map(|line| line.votes)
                .sum();
            assert!(votes >= u64::from(seats));
            assert_eq!(held.votes.iter().map(|row| row.hours).sum::<u64>(), votes);
        } else {
            assert_eq!(held.votes, Vec::new());
        }
        if at == 54 {
            assert_eq!(government.law.motion, Some(motion(bill.clone(), at)));
        }
        if at == 55 {
            let record = government.law.roll_call.as_ref().expect("the vote");
            assert_eq!(record.voted_period, 55);
            let call = &record.roll_call;
            assert_eq!((call.ayes, call.nays), (seats, 15 - seats));
            assert!(call.passed && call.vetoed);
            assert_eq!(call.overridden, seats >= 10);
        }
        if at <= 55 {
            assert_eq!(
                county_law::floor_in_force(Some(government), terms.county, at),
                Ok(None)
            );
        }
        if reopen.contains(&at) {
            let bytes =
                babylon_practice_contract::encode_county_review_state(&state).expect("save");
            state = babylon_practice_contract::decode_county_review_state(&bytes).expect("reopen");
        }
    }
    state.government.expect("the county remains")
}

#[test]
fn a_floor_won_at_the_polls_still_needs_ten_seats_to_survive_the_veto() {
    let eight = election_and_motion(8, &[51, 52, 53, 54, 55]);
    assert_eq!(
        county_law::floor_in_force(Some(&eight), terms().county, 56),
        Ok(None)
    );
    assert_eq!(eight.law.enacted, Vec::new());
    let ten = election_and_motion(10, &[51, 52, 53, 54, 55]);
    assert_eq!(ten, election_and_motion(10, &[]));
    let rate = county_law::floor_in_force(Some(&ten), terms().county, 56)
        .expect("the register")
        .expect("the law is in force");
    assert_eq!(rate, 30_000_000);
    // Apply the elected floor to the existing funded-workplace fixture.
    let mut workplace = closed_world();
    let hours: u64 = employer_rows(&workplace).iter().map(|(_, h)| *h).sum();
    let before = grant(&workplace);
    let lifts = county_law::floor_lifts(account(), rate, &workplace).expect("the funded workplace");
    county_law::raise_grants(account(), &lifts, &mut workplace).expect("the grant rises");
    assert!(hours > 0);
    assert_eq!(
        grant(&workplace) - before,
        i128::from(hours) * (rate - RATE_MICROS)
    );
}

#[test]
fn the_county_floor_lifts_the_municipal_office_and_its_funding_once() {
    let mut state = closed_world();
    let before = grant(&state);
    let office = PublicAccountId::from_bytes([249; 32]);
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("money")
    };
    let rows = &mut economy.financial.public_allocations;
    let row = rows
        .iter_mut()
        .find(|r| r.public_account == account() && r.recipient == AccountId::Site(employer()))
        .expect("the funded workplace");
    let mut transfer = row.clone();
    row.public_account = office;
    transfer.treatment = PublicTransferTreatment::CityOfficeGrant;
    transfer.recipient = AccountId::Public(office);
    rows.push(transfer);
    let lifts = county_law::floor_lifts(account(), 30_000_000, &state).expect("the county's floor");
    assert_eq!(lifts.len(), 1);
    let expected = before + lifts[0].grant_rise.micro_units();
    assert!(expected > before);
    county_law::raise_grants(account(), &lifts, &mut state).expect("both legs rise");
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("money")
    };
    let amounts: Vec<_> = economy
        .financial
        .public_allocations
        .iter()
        .filter(|r| r.public_account == office || r.recipient == AccountId::Public(office))
        .map(|r| r.amount_per_period.micro_units())
        .collect();
    assert_eq!(amounts, [expected, expected]);
}

/// The county's vote is news with every first-class row it pays, changed or not, in a budget period only and only
/// where a row changed (ADR331 G8).
#[test]
fn the_countys_vote_names_each_first_class_row_as_it_was_and_as_it_is_set() {
    use crate::county_budget_period_events;

    let config = county_review_tests::config(1);
    let before = closed_world();
    let was = grant(&before);
    assert_eq!(
        county_budget_period_events::vote_of(&config, 13, &before, &before),
        Ok(None)
    );
    let mut after = before.clone();
    let CircuitAccounting::Monetary(economy) = &mut after.accounting else {
        panic!("money")
    };
    for row in &mut economy.financial.public_allocations {
        if row.public_account == account() && row.recipient == AccountId::Site(employer()) {
            row.amount_per_period = Currency::from_micro_units(was + 7);
        }
    }
    assert_eq!(
        county_budget_period_events::vote_of(&config, 12, &before, &after),
        Ok(None)
    );
    let vote = county_budget_period_events::vote_of(&config, 13, &before, &after)
        .expect("a year on")
        .expect("a vote");
    assert_eq!((vote.period, vote.next_vote), (13, 26));
    let changed: Vec<_> = vote
        .rows
        .iter()
        .filter(|row| row.before_micros != row.after_micros)
        .map(|row| (row.before_micros, row.after_micros))
        .collect();
    assert_eq!(changed, [(was, was + 7)]);
    assert!(vote.rows.iter().all(|row| !row.label.is_empty()));
}
