//! The development fixture of the county's seats on the tick's own steps (ADR364; elections and
//! government design E.5, E.6, F.3 step 8): the organization holds the seats the fixture
//! (`content/scenarios/national-rebuilt/seated-fixture.toml`, not shipped) opens it with, moves a
//! bill from them, and the body's law binds two periods later.
//!
//! `tests/county_seats_replay.rs` plays the fixture through a real session up to the vote. Two
//! links of the design's chains need a world that session's county does not have, and play here on
//! the same fixture's body: the order when short in a county with a debt book (E.6), and an
//! employer's cut under the county's floor restored at the next opening (E.5, PF4).

use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    CircuitAccounting, DebtOrder, LaborCompensation, MaterialCircuitState, PublicAccountId,
};
use babylon_practice_contract::{
    Body, CountyDebtOrder, CountyElectionCalendar, CountyGovernment, CountyGovernmentTerms,
    CountyMotion, EnactingAct, EventId, FloorStep, LawEffective, LawJurisdiction, LawRow, LawValue,
    Lever, PerceivedThreat, StateForces, GOVERNMENT_OPENING,
};
use serde::Deserialize;
use std::collections::BTreeSet;

use super::county_debt_bind_tests as bind;
use super::county_law;
use super::county_review_tests;
use super::state_tree_turn;
use super::state_tree_turn::tests as tree_fixture;
use super::tests::agency_control;

const SEATED_FIXTURE: &str =
    include_str!("../../../../../content/scenarios/national-rebuilt/seated-fixture.toml");

/// The organization that holds the fixture's seats: the fixture organizer's own actor.
const MOVER: u64 = 101;
/// The incumbents, who hold every other seat.
const INCUMBENTS: u64 = 900_900;
/// The period the organization moves its bill: voted at 2, in force at 3.
const MOVED: u64 = 1;
/// The floor the organization moves: $30 an hour, above the employer's $24.
const FLOOR_MICROS: i128 = 30_000_000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fixture {
    development_opening: DevelopmentOpening,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DevelopmentOpening {
    #[serde(rename = "evidence_class")]
    _evidence_class: String,
    #[serde(rename = "admin_debug_exempt")]
    _admin_debug_exempt: bool,
    organization_seats: Vec<u16>,
}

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

/// The Commission as the fixture opens it: the organization in its seats, the incumbents in the
/// rest.
fn seated_body() -> Body {
    let fixture: Fixture = toml::from_str(SEATED_FIXTURE).expect("the fixture parses");
    let seats = fixture.development_opening.organization_seats;
    let mut body = terms().opening_body().expect("the Commission opens");
    for seat in &mut body.seats {
        if seats.contains(&seat.number) {
            seat.organization = MOVER;
        }
    }
    body
}

/// The county's government after the organization moves `value` on `lever` at `MOVED` and the body
/// votes it the period after.
fn enacted(lever: Lever, value: LawValue) -> CountyGovernment {
    let from = MOVED + 2;
    let bill = LawRow {
        jurisdiction: LawJurisdiction::Place(*b"26163"),
        lever,
        scope: lever.scope(),
        value,
        band: None,
        effective: LawEffective { from, until: None },
        enacting_act: EnactingAct::Event(EventId([7; 32])),
    };
    let terms = terms();
    let moved = county_law::hold_law(
        Some(&terms),
        Some(CountyGovernment::standing(seated_body())),
        Some(CountyMotion {
            moved_period: MOVED,
            mover: MOVER,
            receipt_id: [7; 32],
            bill: bill.clone(),
        }),
        MOVED,
    )
    .expect("the motion is received")
    .expect("a government holds it");
    let voted = county_law::hold_law(Some(&terms), Some(moved), None, MOVED + 1)
        .expect("the body votes")
        .expect("the government stands");
    assert_eq!(
        voted.law.enacted,
        vec![bill],
        "the fixture's 10 seats override the veto"
    );
    voted
}

/// One row of a play: the order the county paid in, its rate and skips after, the force's pay, the
/// State's nodes.
type Row = (DebtOrder, u32, u32, i128, usize);

/// Periods 2 to 6 of ADR362's short county while the organization acts in public in periods 2, 3
/// and 4, the county paying in the order `law` holds in force, or by its own rule where none is.
fn play(law: Option<CountyDebtOrder>) -> Vec<Row> {
    let acts = [2, 3, 4];
    let (catalog, mut state) = bind::world();
    let force = tree_fixture::config(1);
    let mut tree = tree_fixture::opening();
    let mut rows = Vec::new();
    for period in 2..=6_u64 {
        let file = tree_fixture::file_after(&acts, period - 1);
        let threat = PerceivedThreat::from_city_pd(&file, 0, period - 1);
        county_law::hold_debt_order(bind::county(), law, Some(threat), &mut state)
            .expect("the county's order is held");
        let protects = bind::debt(&state).protects;
        bind::between_periods_receiving(&mut state, 33);
        state = babylon_material_circuit::advance_material_circuit(&catalog, &state)
            .expect("the period closes")
            .state;
        let (paid, asked) = bind::force_paid(&state);
        tree = state_tree_turn::state_tree_turn_paid(
            &force,
            Some((paid * force.payroll_micros / asked, force.payroll_micros)),
            &StateForces::default(),
            &file,
            &tree,
            0,
            &BTreeSet::new(),
            period,
        )
        .expect("the State's turn")
        .record;
        let after = bind::debt(&state);
        rows.push((
            protects,
            after.rate_bps,
            after.skips_in_year(),
            paid,
            tree.holding.len(),
        ));
    }
    rows
}

/// Design E.6 on the fixture: the body enacts the order when short, creditors first, in force at
/// N+2. While it stands the county's own rule, which turns to protect City PD's force as City PD's
/// documented threat grows, is not called: the short county pays its creditors, leaves City PD's
/// force short of its pay, and the partly paid force keeps only the State's root.
#[test]
fn the_order_in_force_keeps_the_short_county_on_its_creditors_and_city_pd_short() {
    let voted = enacted(
        Lever::OrderWhenShort,
        LawValue::DebtOrder(CountyDebtOrder::Creditors),
    );
    assert_eq!(
        county_law::order_in_force(Some(&voted), MOVED + 1),
        Ok(None)
    );
    let law = county_law::order_in_force(Some(&voted), MOVED + 2).expect("the register reads");
    assert_eq!(law, Some(CountyDebtOrder::Creditors));

    let ruled = play(law);
    let unruled = play(None);
    assert_eq!(
        unruled[2].0,
        DebtOrder::Force,
        "without the row the county turns to City PD as the threat grows: {unruled:?}"
    );
    for (order, rate, skips, paid, nodes) in &ruled {
        assert_eq!(*order, DebtOrder::Creditors, "{ruled:?}");
        assert_eq!((*rate, *skips), (400, 0), "the service is paid: {ruled:?}");
        assert!(
            *paid < bind::dollars(20),
            "City PD's force is short: {ruled:?}"
        );
        assert_eq!(
            *nodes, 1,
            "a partly paid force keeps only the root: {ruled:?}"
        );
    }

    let (_, mut state) = bind::world();
    county_law::hold_debt_order(
        bind::county(),
        law,
        Some(PerceivedThreat::from_city_pd(
            &tree_fixture::file_after(&[2, 3, 4], 5),
            0,
            5,
        )),
        &mut state,
    )
    .expect("the law orders the county");
    assert_eq!(
        bind::debt(&state).memory,
        None,
        "the county's own rule, which remembers its readings at its first choice, was not called"
    );
}

/// The county's closed period 1 in the paid world, where its account funds the employer.
fn closed_world() -> MaterialCircuitState {
    let (catalog, opening) = county_review_tests::plain_register();
    opening
        .with_county_review(
            &catalog,
            county_review_tests::county_with(county_review_tests::config(1)),
            None,
        )
        .expect("the county fits the paid world")
        .prepare_next(&catalog)
        .expect("the closed period prepares")
        .register()
        .state()
        .clone()
}

/// Design E.5 and D.5 on the fixture: the body enacts the county's pay floor, in force at N+2. An
/// employer that cut its pay a step under the floor at a close (PF4) is lifted again: the next
/// opening's rate order restores the floor, and the county's grant rises by the cut hours times the
/// step.
#[test]
fn an_employers_cut_under_the_fixtures_floor_is_restored_at_the_next_opening() {
    let voted = enacted(
        Lever::CountyPayFloor,
        LawValue::Floor(vec![FloorStep {
            from_period: MOVED + 2,
            hourly_micros: FLOOR_MICROS,
        }]),
    );
    let county = *b"26163";
    assert_eq!(
        county_law::floor_in_force(Some(&voted), county, MOVED + 2),
        Ok(Some(FLOOR_MICROS))
    );
    let mut cut = closed_world();
    let employer = agency_control::site(agency_control::EMPLOYER);
    // PF4 cut the employer one step, 250 basis points, under the floor at the close.
    let stepped = FLOOR_MICROS - FLOOR_MICROS * 250 / 10_000;
    let CircuitAccounting::Monetary(economy) = &mut cut.accounting else {
        panic!("the paid world keeps money");
    };
    for terms in &mut economy.employment {
        if terms.site_id == employer {
            if let LaborCompensation::Wage(rate) = &mut terms.compensation {
                *rate = Currency::from_micro_units(stepped);
            }
        }
    }
    let account = PublicAccountId::from_bytes(county_review_tests::config(1).public_account_id);
    let lifts = county_law::floor_lifts(account, FLOOR_MICROS, &cut).expect("the floor reads");
    assert_eq!(lifts.len(), 1, "the cut row is under the floor again");
    assert_eq!(lifts[0].site_id, employer);
    assert!(lifts[0].grant_rise.micro_units() > 0);
    let orders = county_law::floor_orders(None, &lifts, FLOOR_MICROS, MOVED + 3)
        .expect("the orders")
        .expect("an order");
    assert_eq!(
        orders.rates[0].rate.micro_units(),
        FLOOR_MICROS,
        "the next opening restores the floor"
    );
}
