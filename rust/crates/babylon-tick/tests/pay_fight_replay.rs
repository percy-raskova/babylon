//! The organizer's call of a stoppage crosses the real BSL/tick boundary into the pay fight's weighings
//! (ADR323 PF10): the call the organization records in its practice is the call the close weighs, at the
//! workplace captured for its members, and the world keeps the book through a checkpoint.

// Shared fixture modules contain helpers used by other integration targets.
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
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    Employer, GaveWay, HouseholdDecision, LaborCompensation, PayFightBook, PayStepCause,
    PayStepReceipt, PeriodOrders, RateOrder, Stoppage, StrikeCall,
};
use babylon_practice_contract::{
    CausalEvent, EventActor, EventCause, EventError, EventKind, EventLog, EventPractice,
    OrganizationContract, OrganizerChoice, OrganizerConfig, OrganizerOrganizationTerms,
    OrganizerOutcome, OrganizerPayCuts, OrganizerStrikeCall, OrganizerStrikeTerms, PeriodEvents,
    PeriodEventsError, PracticeId, StateForces,
};
use babylon_tick::causal_events::{self, ClosedPay};
use babylon_tick::material_replay::MaterialReplayError;
use babylon_tick::material_world::{
    self, MaterialTickReceipts, MaterialWorldRegister, PayCutReceipts, PayFightOutcomes,
    PayFightRegister, StrikeForecastReceipts,
};
use babylon_tick::strike_reading::{self, StrikeEnd};

use crate::organizer_aid_fixture::{Candidate, Session, MATERIAL, PRACTICE, PRODUCTS};

/// The scenario that names the companies. The fixture's workplaces have none.
const SCOPE: &str = "economy/national-world";

fn rules() -> String {
    format!("{MATERIAL}\n{PRODUCTS}\n{PRACTICE}")
}

fn organizer() -> OrganizerConfig {
    let mut config = organizer_aid_fixture::config();
    // The household's hours left after work and provisioning fund a short meeting, not a full contact.
    config.contact_hours = 2;
    config.strike = Some(OrganizerStrikeTerms {
        site_id: organizer_aid_fixture::site(1).as_bytes(),
        unit_id: organizer_aid_fixture::hours().as_bytes(),
    });
    config
}

fn session(pay_fight: Option<PayFightRegister>) -> Session {
    let foundation = michigan_dynamic_hex_foundation::michigan_dynamic_hex_foundation()
        .expect("the Michigan hex foundation builds");
    organizer_aid_fixture::try_session_with_pay_fight(
        foundation,
        &rules(),
        organizer_aid_fixture::authored_materials(false, false, 0),
        organizer(),
        pay_fight,
    )
    .expect("the fixture opens a session")
}

fn prepare(session: &Session, choice: Option<OrganizerChoice>) -> Candidate {
    let accepted = choice.map(|choice| organizer_aid_fixture::commitment(session, choice));
    organizer_aid_fixture::prepare(session, accepted.as_ref())
}

#[test]
fn the_organizers_call_is_weighed_at_its_members_workplace() {
    let session = session(Some(PayFightRegister::opening()));
    let candidate = prepare(
        &session,
        Some(OrganizerChoice::CallStrike {
            asked_steps: 2,
            workplace: None,
        }),
    );
    let register = candidate.material().register();
    assert_eq!(
        register
            .organizer_state()
            .and_then(|state| state.strike_call),
        Some(OrganizerStrikeCall {
            asked_steps: 2,
            called_period: 1,
            workplace: None,
            line: None,
        }),
        "the organization writes what it asks as its own record"
    );
    assert_eq!(
        register
            .organizer_journal()
            .and_then(|journal| journal.periods.last())
            .and_then(|entries| entries.receipts.first())
            .map(|receipt| (receipt.outcome, receipt.hours_spent > 0)),
        Some((OrganizerOutcome::StrikeCalled, true)),
        "the call is a receipt and costs organizer hours"
    );
    let section = register
        .pay_fight()
        .expect("the world keeps the pay fight's section");
    let asks = section.book().asks();
    assert_eq!(
        asks.keys().copied().collect::<Vec<_>>(),
        vec![(
            organizer_aid_fixture::site(1),
            organizer_aid_fixture::hours()
        )],
        "the call is put at the workplace and unit captured for the members, nowhere else"
    );
    assert_eq!(
        asks[&(
            organizer_aid_fixture::site(1),
            organizer_aid_fixture::hours()
        )]
            .since,
        2
    );
}

/// The forecast of a call (ADR349 R5, R7) is read from the closed world's register and the receipts of the period
/// it closed, at the organization's own workplace, for each ask from one step to the most a call may ask. It is a
/// reading: the register is unchanged, and receipts of another period read nothing.
#[test]
fn the_forecast_of_a_call_is_read_from_the_close_and_changes_nothing() {
    let session = session(Some(PayFightRegister::opening()));
    let candidate = prepare(&session, None);
    let prepared = candidate.material();
    let register = prepared.register();
    let mut receipts = material_world::decode_material_receipts(prepared.receipt_bytes())
        .expect("the period's receipts read back");
    let digest = register.digest();
    let forecast =
        material_world::strike_forecasts(register, &StrikeForecastReceipts::of(&receipts))
            .expect("the forecast");
    assert_eq!(
        register.digest(),
        digest,
        "reading the forecast changes nothing"
    );
    let [own] = forecast.as_slice() else {
        panic!("one workplace where the organization may call, its own: {forecast:?}");
    };
    assert_eq!(Some(own.workplace), organizer().strike);
    assert_eq!(
        own.asks
            .iter()
            .map(|row| row.asked_steps)
            .collect::<Vec<_>>(),
        (1..=babylon_practice_contract::ORGANIZER_MAX_ASKED_STEPS).collect::<Vec<_>>()
    );
    // The fixture pays its four hours at the workplace a micro-unit an hour: the strikers' pay a period is four
    // micro-units, and a step of 250 basis points of that rate rounds down to nothing. So every ask is a year of
    // nothing, nobody stops for it, and no call wins: what the weighings themselves would do.
    assert_eq!(
        (own.rate_micros_per_hour, own.hours, own.strikers_pay_micros),
        (1, 4, 4)
    );
    assert_eq!(own.employer_count_micros, 0, "nothing has been struck");
    assert_eq!(
        own.unstruck_periods, 1,
        "the book holds the one period closed"
    );
    for row in &own.asks {
        assert_eq!(
            (
                row.year_of_ask_micros,
                row.struck_without_fund,
                row.struck_with_fund,
                row.wins_after
            ),
            (0, 0, 0, None),
            "{row:?}"
        );
        assert!(
            row.deciders
                .iter()
                .all(|decider| (decider.out_without_fund, decider.out_with_fund) == (0, 0)),
            "{row:?}"
        );
        assert!(
            row.periods
                .iter()
                .all(|period| period.withheld_hours == 0 && period.count_micros == 0),
            "{row:?}"
        );
    }
    receipts.resolve_tick += 1;
    assert_eq!(
        material_world::strike_forecasts(register, &StrikeForecastReceipts::of(&receipts),),
        Ok(Vec::new()),
        "receipts of another period read nothing"
    );
}

/// The period's receipts with every wage of the workplaces in `raised` twice what the fixture pays, so that the
/// close reads as one that halved it.
fn receipts_of_a_cut(candidate: &Candidate, raised: &[u8]) -> MaterialTickReceipts {
    let mut receipts =
        material_world::decode_material_receipts(candidate.material().receipt_bytes())
            .expect("the period's receipts read back");
    for row in &mut receipts.member_labor_use {
        if raised
            .iter()
            .any(|site| organizer_aid_fixture::site(*site) == row.site_id)
        {
            row.compensation = LaborCompensation::Wage(Currency::from_micro_units(2));
        }
    }
    receipts
}

/// The news of pay cuts is read from the closed world's register and the rates its period was paid at: a cut in the
/// organization's county is a row beside the rate the campaign opened with, the counties' others are counted, and a
/// close that cut nothing says so. Receipts of another period read nothing.
#[test]
fn the_cuts_of_pay_are_read_from_the_close_and_change_nothing() {
    let session = session(Some(PayFightRegister::opening()));
    let opening = material_world::opening_pay(session.material());
    let candidate = prepare(&session, None);
    let register = candidate.material().register();
    let digest = register.digest();
    let read = |receipts: &MaterialTickReceipts| {
        material_world::pay_cuts(register, &PayCutReceipts::of(receipts), &opening)
            .expect("the cuts read")
    };
    assert_eq!(
        read(&receipts_of_a_cut(&candidate, &[])),
        Some(OrganizerPayCuts::default()),
        "the close moved no pay"
    );
    let mut receipts = receipts_of_a_cut(&candidate, &[1, 2]);
    let news = read(&receipts).expect("a world with an organizer and money");
    let [cut] = news.county.as_slice() else {
        panic!("one cut in the organization's county: {news:?}");
    };
    assert_eq!(Some(cut.workplace), organizer().strike);
    assert_eq!(
        (
            cut.old_rate_micros_per_hour,
            cut.new_rate_micros_per_hour,
            cut.opening_rate_micros_per_hour,
            cut.workers
        ),
        (2, 1, 1, 1),
        "the fixture's one person there works its four hours for the lower rate"
    );
    assert_eq!(
        (news.elsewhere_workplaces, news.elsewhere_workers),
        (1, 2),
        "a workplace the campaign does not list as its county's is counted with the country"
    );
    let answers = |news: &OrganizerPayCuts, receipts: &MaterialTickReceipts| {
        material_world::pay_cuts_answer(register, &PayCutReceipts::of(receipts), news)
    };
    assert!(answers(&news, &receipts));
    assert!(
        !answers(
            &OrganizerPayCuts {
                county: Vec::new(),
                ..news.clone()
            },
            &receipts
        ),
        "a disclosure that leaves a cut out is refused"
    );
    assert_eq!(
        register.digest(),
        digest,
        "reading the cuts changes nothing"
    );
    receipts.resolve_tick += 1;
    assert_eq!(
        read(&receipts),
        None,
        "receipts of another period read nothing"
    );
}

/// A step of pay at a workplace of the organization's county is an act of its business in the period's events, and
/// the last of them; a step anywhere else in the country is no event.
#[test]
fn a_step_of_pay_is_an_event_in_the_organizations_county_alone() {
    let session = session(Some(PayFightRegister::opening()));
    let candidate = prepare(&session, None);
    let step = |site: u8, cause| PayStepReceipt {
        period: 1,
        site_id: organizer_aid_fixture::site(site),
        unit_id: organizer_aid_fixture::hours(),
        old_rate: Currency::from_micro_units(40),
        new_rate: Currency::from_micro_units(39),
        cause,
    };
    let events = |steps: &[PayStepReceipt]| {
        causal_events::material_period_events(
            session.material(),
            candidate.material().register(),
            &StateForces::default(),
            None,
            ClosedPay {
                fight: None,
                steps,
                scope: SCOPE,
                workplaces: None,
            },
        )
        .expect("the period keeps its events")
    };
    let without = events(&[]);
    let with = events(&[step(1, PayStepCause::Cut), step(2, PayStepCause::Cut)]);
    let (before, added) = with.events().split_at(without.events().len());
    assert_eq!(
        before,
        without.events(),
        "the steps follow every other event"
    );
    let [act, outcome] = added else {
        panic!("one act and its outcome: {added:?}");
    };
    assert_eq!(
        act.actor,
        Some(EventActor::Business(
            organizer_aid_fixture::site(1).as_bytes()
        ))
    );
    assert_eq!(
        act.practice,
        Some(EventPractice::Practice(PracticeId::CapitalStrike))
    );
    assert_eq!(outcome.writes, vec!["business/pay-step/Cut/40->39"]);
}

/// The fixture's campaign keeping an organization book: its own household group, the roster's organizer, is a
/// member whole and is paid a wage at the fixture's three workplaces.
fn session_with_book() -> Session {
    let foundation = michigan_dynamic_hex_foundation::michigan_dynamic_hex_foundation()
        .expect("the Michigan hex foundation builds");
    let mut config = organizer();
    config.organization = Some(OrganizerOrganizationTerms {
        care: None,
        member_hours_cap: 16,
        member_assignment_hours: 16,
        struggle_hours_per_item: 2,
        split_threshold: 1,
        member_contact_hours: 0,
        member_hours_most: 0,
        member_contact_cost_hours: 0,
        common_land_hours: 0,
    });
    organizer_aid_fixture::try_session_with_pay_fight(
        foundation,
        &rules(),
        organizer_aid_fixture::authored_materials(false, false, 0),
        config,
        Some(PayFightRegister::opening()),
    )
    .expect("the fixture opens a session")
}

/// ADR349 R10: where a household group on the roster whole is paid a wage, the organization has members and may
/// call. The close writes each such workplace besides the organization's own into its book, the forecast reads
/// each, and a call put at one is the weighings' call there.
#[test]
fn the_close_places_the_whole_members_and_the_organization_may_call_where_they_are_paid() {
    let mut live = session_with_book();
    let own = organizer().strike.expect("the call's terms");
    let elsewhere = |site| OrganizerStrikeTerms {
        site_id: organizer_aid_fixture::site(site).as_bytes(),
        unit_id: organizer_aid_fixture::hours().as_bytes(),
    };
    let book = |live: &Session| {
        live.material()
            .organizer_state()
            .and_then(|state| state.organization.clone())
            .expect("the campaign keeps a book")
    };
    assert!(
        book(&live).whole_member_workplaces.is_empty(),
        "the opening places no one: the economy is read at each close"
    );
    let candidate = prepare(&live, None);
    let receipts = material_world::decode_material_receipts(candidate.material().receipt_bytes())
        .expect("the period's receipts read back");
    organizer_aid_fixture::commit(&mut live, &mut CollectingSink::default(), candidate);
    assert_eq!(
        book(&live).whole_member_workplaces,
        vec![elsewhere(2), elsewhere(3)],
        "the organizer's household group is paid at the two other workplaces too"
    );
    let register = live.material();
    let config = register.organizer_config().expect("the organizer");
    let state = register.organizer_state().expect("its state");
    assert_eq!(
        babylon_practice_contract::strike_workplaces(config, state),
        vec![own, elsewhere(2), elsewhere(3)]
    );
    let forecast =
        material_world::strike_forecasts(register, &StrikeForecastReceipts::of(&receipts))
            .expect("the forecast");
    assert_eq!(
        forecast.iter().map(|row| row.workplace).collect::<Vec<_>>(),
        vec![own, elsewhere(2), elsewhere(3)],
        "each workplace where the organization may call has its forecast"
    );
    assert!(forecast.iter().all(|row| row.strikers_pay_micros > 0));
    let call = OrganizerChoice::CallStrike {
        asked_steps: 1,
        workplace: Some(elsewhere(2)),
    };
    let candidate = prepare(&live, Some(call));
    let register = candidate.material().register();
    assert_eq!(
        register
            .organizer_state()
            .and_then(|state| state.strike_call)
            .map(|call| call.workplace),
        Some(Some(elsewhere(2))),
        "the call is admitted where the whole member is paid and stands there"
    );
    assert_eq!(
        register
            .pay_fight()
            .expect("the world weighs the fight")
            .book()
            .asks()
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        vec![(
            organizer_aid_fixture::site(2),
            organizer_aid_fixture::hours()
        )],
        "the weighings ask there, nowhere else"
    );
}

#[test]
fn equal_calls_close_to_equal_worlds_and_the_book_survives_a_checkpoint() {
    let mut first = session(Some(PayFightRegister::opening()));
    let second = session(Some(PayFightRegister::opening()));
    let choice = Some(OrganizerChoice::CallStrike {
        asked_steps: 1,
        workplace: None,
    });
    let one = prepare(&first, choice);
    let other = prepare(&second, choice);
    assert_eq!(one.identity(), other.identity(), "equal acts, equal close");
    let mut restored = session(Some(PayFightRegister::opening()));
    restored
        .restore_full_checkpoint(
            one.graph_report().result_stable_graph(),
            one.graph_report().material_state_rows(),
            one.graph_report().result_registers().canonical_bytes(),
            MaterialWorldRegister::decode_external(
                first.catalog(),
                one.material().register().canonical_bytes().to_vec(),
            )
            .expect("the stored world reads back"),
        )
        .expect("the checkpoint restores");
    assert_eq!(
        restored.material().pay_fight(),
        one.material().register().pay_fight(),
        "the book reads back from the checkpoint"
    );
    let mut sink = CollectingSink::default();
    organizer_aid_fixture::commit(&mut first, &mut sink, one);
    assert_eq!(
        restored.current_world_hash().expect("restored hash"),
        first.current_world_hash().expect("committed hash"),
        "the restored world is the committed world"
    );
    let next = prepare(&first, None);
    let recovered = prepare(&restored, None);
    assert_eq!(
        next.identity(),
        recovered.identity(),
        "replay after restart"
    );
    assert_eq!(
        next.material().register().pay_fight(),
        recovered.material().register().pay_fight()
    );
}

#[test]
fn a_world_restores_only_with_the_same_switch() {
    let on = session(Some(PayFightRegister::opening()));
    let mut off = session(None);
    let candidate = prepare(&on, None);
    assert!(
        off.restore_full_checkpoint(
            candidate.graph_report().result_stable_graph(),
            candidate.graph_report().material_state_rows(),
            candidate
                .graph_report()
                .result_registers()
                .canonical_bytes(),
            MaterialWorldRegister::decode_external(
                on.catalog(),
                candidate.material().register().canonical_bytes().to_vec(),
            )
            .expect("the stored world reads back"),
        )
        .is_err(),
        "a world that does not weigh the pay fight never adopts one that does"
    );
}

#[test]
fn without_the_switch_a_call_is_only_the_organizations_record() {
    let off = session(None);
    let candidate = prepare(
        &off,
        Some(OrganizerChoice::CallStrike {
            asked_steps: 1,
            workplace: None,
        }),
    );
    let register = candidate.material().register();
    assert!(register.pay_fight().is_none());
    assert!(register
        .organizer_state()
        .and_then(|state| state.strike_call)
        .is_some());
}

#[test]
fn without_a_call_the_switch_changes_only_its_own_section() {
    let on = prepare(&session(Some(PayFightRegister::opening())), None);
    let off = prepare(&session(None), None);
    assert_eq!(
        on.material().register().state(),
        off.material().register().state(),
        "no call, no stoppage: the circuit closes the same"
    );
    // PF7 reads a workplace's own profit, so the book keeps each workplace's profit of the period. It holds
    // nothing else: no ask, no count, and no order for the next period.
    let section = on
        .material()
        .register()
        .pay_fight()
        .expect("the weighed world keeps its section");
    assert_ne!(section, &PayFightRegister::opening());
    assert!(section.book().asks().is_empty(), "no call stands");
    assert_eq!(section.orders(), None, "and nothing is ordered");
}

fn pay_fight_writes(events: &PeriodEvents) -> Vec<&str> {
    events
        .events()
        .iter()
        .flat_map(|event| event.writes.iter())
        .map(String::as_str)
        .filter(|name| name.starts_with("pay-fight/"))
        .collect()
}

fn id(bytes: [u8; 32]) -> String {
    use std::fmt::Write;

    bytes.iter().fold(String::new(), |mut out, byte| {
        write!(out, "{byte:02x}").expect("writing to a string never fails");
        out
    })
}

/// The workplace and unit of the call, as an event names them.
fn place() -> String {
    format!(
        "{}/{}",
        id(organizer_aid_fixture::site(1).as_bytes()),
        id(organizer_aid_fixture::hours().as_bytes())
    )
}

fn household_decides(period: u64, stoppage: Stoppage) -> HouseholdDecision {
    HouseholdDecision {
        period,
        household: organizer_aid_fixture::household(),
        members: None,
        site_id: organizer_aid_fixture::site(1),
        unit_id: organizer_aid_fixture::hours(),
        stoppage,
        cost_within_year: Currency::from_micro_units(0),
        fund_pay: Currency::from_micro_units(0),
        year_of_ask: Currency::from_micro_units(52),
    }
}

fn employer_gives_way(period: u64) -> GaveWay {
    GaveWay {
        period,
        employer: Employer::Owners(organizer_aid_fixture::site(1)),
        site_id: organizer_aid_fixture::site(1),
        unit_id: organizer_aid_fixture::hours(),
        count: Currency::from_micro_units(60),
        year_of_ask: Currency::from_micro_units(52),
        rate: Currency::from_micro_units(2),
    }
}

fn the_call() -> StrikeCall {
    StrikeCall {
        site_id: organizer_aid_fixture::site(1),
        unit_id: organizer_aid_fixture::hours(),
        asked_steps: 1,
    }
}

#[test]
fn the_households_decision_is_an_outcome_of_the_call_in_the_period_it_is_put() {
    let session = session(Some(PayFightRegister::opening()));
    let candidate = prepare(
        &session,
        Some(OrganizerChoice::CallStrike {
            asked_steps: 3,
            workplace: None,
        }),
    );
    let events = candidate.events().events();
    assert_eq!(
        events
            .iter()
            .map(|event| (event.kind, event.ordinal))
            .collect::<Vec<_>>(),
        vec![
            (EventKind::Act, 0),
            (EventKind::Outcome, 1),
            (EventKind::Outcome, 2)
        ],
        "the call, its receipt's outcome, then what the close weighed"
    );
    assert_eq!(
        events[0].practice,
        Some(EventPractice::Practice(PracticeId::Strike)),
        "the act is the call"
    );
    // Three steps are the most a call asks, and with no fund a year of them is less than one period's pay:
    // the household weighs the call and works.
    assert_eq!(
        events[2].writes,
        vec![format!(
            "pay-fight/Works/{}/{}",
            place(),
            id(organizer_aid_fixture::household().as_bytes())
        )],
        "the household's decision for the next period is written by workplace, unit and household"
    );
    assert_eq!(
        events[2].causes,
        vec![EventCause::Event(events[0].event_id())],
        "the call caused the decision"
    );
    assert!(
        candidate.events().earlier_causes().is_empty(),
        "the call is an event of this same period"
    );
}

/// The tick's fixture pays no fund, so its household never stops and its employer is never struck. The weighings'
/// outcomes of a strike that wins are therefore given by hand, on the registers of two real periods: the call is
/// put in the first and the employer gives way in the second. Returns the events of each.
fn a_strike_won_over_two_periods() -> (PeriodEvents, PeriodEvents) {
    let mut session = session(Some(PayFightRegister::opening()));
    let accepted = organizer_aid_fixture::commitment(
        &session,
        OrganizerChoice::CallStrike {
            asked_steps: 1,
            workplace: None,
        },
    );
    let called = organizer_aid_fixture::prepare(&session, Some(&accepted));
    let stops = PayFightOutcomes {
        decisions: vec![household_decides(2, Stoppage::Stops)],
        called_period: Some(1),
        ..PayFightOutcomes::default()
    };
    let first = causal_events::material_period_events(
        session.material(),
        called.material().register(),
        &StateForces::default(),
        Some(&accepted),
        ClosedPay {
            fight: Some(&stops),
            steps: &[],
            scope: SCOPE,
            workplaces: None,
        },
    )
    .expect("the period of the call keeps its events");
    let mut sink = CollectingSink::default();
    organizer_aid_fixture::commit(&mut session, &mut sink, called);
    let struck = prepare(&session, None);
    let won = PayFightOutcomes {
        gave_way: vec![employer_gives_way(2)],
        decisions: vec![],
        called_period: Some(1),
        ended: vec![the_call()],
        ..PayFightOutcomes::default()
    };
    let second = causal_events::material_period_events(
        session.material(),
        struck.material().register(),
        &StateForces::default(),
        None,
        ClosedPay {
            fight: Some(&won),
            steps: &[],
            scope: SCOPE,
            workplaces: None,
        },
    )
    .expect("the struck period keeps its events, citing the call of the period before");
    (first, second)
}

#[test]
fn a_called_strike_that_wins_is_one_causal_chain_across_its_periods() {
    let (first, second) = a_strike_won_over_two_periods();
    assert!(
        first.earlier_causes().is_empty(),
        "the period of the call cites only its own events"
    );
    let act = &first.events()[0];
    assert_eq!(
        act.practice,
        Some(EventPractice::Practice(PracticeId::Strike))
    );
    assert_eq!(
        second.earlier_causes(),
        [act.event_id()],
        "the struck period names the act of the earlier period it cites"
    );
    assert_eq!(
        pay_fight_writes(&first),
        vec![format!(
            "pay-fight/Stops/{}/{}",
            place(),
            id(organizer_aid_fixture::household().as_bytes())
        )]
    );
    assert_eq!(
        pay_fight_writes(&second),
        vec![
            format!("pay-fight/GaveWay/{}", place()),
            format!("pay-fight/RateOrder/{}/2", place()),
            format!("pay-fight/CallEnded/{}", place()),
        ],
        "the employer gives way with its rate order, then the won call ends"
    );
    let mut log = EventLog::new();
    let mut chain: Vec<CausalEvent> = Vec::new();
    for event in first.events().iter().chain(second.events()) {
        log.append(event.clone())
            .expect("every cause resolves to an earlier event of the record");
        if event.practice == Some(EventPractice::Practice(PracticeId::Strike))
            || event
                .writes
                .iter()
                .any(|name| name.starts_with("pay-fight/"))
        {
            chain.push(event.clone());
        }
    }
    assert_eq!(
        chain
            .iter()
            .map(|event| (event.period, event.kind))
            .collect::<Vec<_>>(),
        vec![
            (1, EventKind::Act),
            (1, EventKind::Outcome),
            (2, EventKind::Act),
            (2, EventKind::Outcome)
        ],
        "the call, the household stopping, the employer giving way, the call ended"
    );
    for outcome in &chain[1..] {
        assert!(
            outcome.causes.contains(&EventCause::Event(act.event_id())),
            "each answer and outcome of the pay fight is caused by the call"
        );
    }
    assert_eq!(
        chain[3].causes,
        vec![
            EventCause::Event(act.event_id()),
            EventCause::Event(chain[2].event_id())
        ],
        "the call ended because its employer gave way"
    );
}

#[test]
fn a_call_withdrawn_in_the_period_still_causes_what_its_stoppage_won() {
    let mut session = session(Some(PayFightRegister::opening()));
    let called = prepare(
        &session,
        Some(OrganizerChoice::CallStrike {
            asked_steps: 1,
            workplace: None,
        }),
    );
    let act = called.events().events()[0].event_id();
    let mut sink = CollectingSink::default();
    organizer_aid_fixture::commit(&mut session, &mut sink, called);
    let accepted = organizer_aid_fixture::commitment(&session, OrganizerChoice::WithdrawStrike);
    let withdrawn = organizer_aid_fixture::prepare(&session, Some(&accepted));
    assert!(withdrawn
        .material()
        .register()
        .organizer_state()
        .is_some_and(|state| state.strike_call.is_none()));
    let won = PayFightOutcomes {
        gave_way: vec![employer_gives_way(2)],
        ..PayFightOutcomes::default()
    };
    let events = causal_events::material_period_events(
        session.material(),
        withdrawn.material().register(),
        &StateForces::default(),
        Some(&accepted),
        ClosedPay {
            fight: Some(&won),
            steps: &[],
            scope: SCOPE,
            workplaces: None,
        },
    )
    .expect("the call that stood at the opening is the cause");
    assert_eq!(events.earlier_causes(), [act]);
}

#[test]
fn an_outcome_of_the_pay_fight_with_no_call_to_cite_is_refused() {
    let session = session(Some(PayFightRegister::opening()));
    let candidate = prepare(&session, None);
    let stray = PayFightOutcomes {
        decisions: vec![household_decides(2, Stoppage::Stops)],
        ..PayFightOutcomes::default()
    };
    assert_eq!(
        causal_events::material_period_events(
            session.material(),
            candidate.material().register(),
            &StateForces::default(),
            None,
            ClosedPay {
                fight: Some(&stray),
                steps: &[],
                scope: SCOPE,
                workplaces: None,
            },
        )
        .map(|events| events.events().len()),
        Err(PeriodEventsError::Event(
            EventError::OutcomeWithoutEventCause
        )),
        "no outcome is written without the act that caused it"
    );
}

#[test]
fn without_the_switch_or_without_a_call_the_period_has_no_pay_fight_event() {
    let off = prepare(
        &session(None),
        Some(OrganizerChoice::CallStrike {
            asked_steps: 3,
            workplace: None,
        }),
    );
    assert_eq!(
        off.events().events().len(),
        2,
        "a world that does not weigh the fight keeps only the call and its receipt's outcome"
    );
    assert!(
        pay_fight_writes(off.events()).is_empty(),
        "and nothing of the pay fight"
    );
    let quiet = prepare(&session(Some(PayFightRegister::opening())), None);
    assert!(
        pay_fight_writes(quiet.events()).is_empty(),
        "no call, nothing weighed, no event"
    );
}

// --- The strikes on the graph (PER-210) ------------------------------------------------------------

/// The fixture's graph with one strike on it, out at the organization's workplace in the period before the first.
fn a_graph_with_a_strike() -> String {
    let declared = organizer_aid_fixture::SCENARIO.replacen(
        "(scenario organizer/replay",
        "(scenario organizer/replay
  (defvocabulary NodeType (SOCIAL_CLASS BUSINESS HOUSEHOLD))
  (defvocabulary HyperedgeType (STRIKE))
  (manifest strike-room (ceiling HyperedgeType/STRIKE :ceiling 4 :max-members 3))
  (defenum StrikeEnd (STANDING WON CALLED_OFF WENT_BACK))
  (deffield business/went-back int extensive)
  (deffield strike/began int extensive)
  (deffield strike/called int extensive)
  (deffield strike/turns int extensive)
  (deffield strike/end enum StrikeEnd)
  (deffield strike/hours int extensive :member NodeType/HOUSEHOLD)
  (deffield strike/turns-out int extensive :member NodeType/HOUSEHOLD)
  (deffield strike/helped int extensive :member NodeType/HOUSEHOLD)
  (deffield strike/through int extensive :member NodeType/HOUSEHOLD)",
        1,
    );
    let body = declared
        .trim_end()
        .strip_suffix(')')
        .expect("the scenario is one form");
    format!(
        "{body}
  (node home NodeType/HOUSEHOLD)
  (hyperedge walkout HyperedgeType/STRIKE (members consumers-workplace
    (member NodeType/HOUSEHOLD home (strike/hours 4) (strike/turns-out 1) (strike/helped 0) (strike/through 0))))
  (hyperedge-attr walkout strike/began 0)
  (hyperedge-attr walkout strike/called 0)
  (hyperedge-attr walkout strike/turns 1)
  (hyperedge-attr walkout strike/end StrikeEnd/STANDING))"
    )
}

fn struck_session(rule: &str) -> Result<Session, MaterialReplayError> {
    let foundation = michigan_dynamic_hex_foundation::michigan_dynamic_hex_foundation()
        .expect("the Michigan hex foundation builds");
    organizer_aid_fixture::try_session_in(
        &a_graph_with_a_strike(),
        foundation,
        &format!("{}\n{rule}", rules()),
        organizer_aid_fixture::authored_materials(false, false, 0),
        organizer(),
        Some(PayFightRegister::opening()),
    )
}

fn rule_at_a_workplace(effects: &str) -> String {
    format!(
        "(rule social-class/of-strikes :role mechanic :evidence derived
           :material-basis \"a test of who may write a strike\" :fuel 4096
           (anchor :after ooda)
           (bindings (binding before :field business/previous-unretained-labor-hours))
           (when (>= before 0))
           (effects {effects}))"
    )
}

fn at_each_strike_here(effect: &str) -> String {
    rule_at_a_workplace(&format!(
        "(for-each (hyperedges-of self HyperedgeType/STRIKE) :as strike {effect})"
    ))
}

/// A strike that nobody is out in any more is ended by the engine, and a rule of the same period reads how: this
/// one writes 1 on a workplace whose people went back.
#[test]
fn a_rule_reads_how_a_strike_ended_in_the_period_the_engine_writes_it() {
    let rule = at_each_strike_here(
        "(guard (= (field-of strike strike/end) StrikeEnd/WENT_BACK) \
           (update-node self business/went-back (set 1)))",
    );
    let mut session = struck_session(&rule).expect("a rule may read a strike");
    let candidate = prepare(&session, None);
    let mut restored = struck_session(&rule).expect("the same rule opens the checkpoint");
    restored
        .restore_full_checkpoint(
            candidate.graph_report().result_stable_graph(),
            candidate.graph_report().material_state_rows(),
            candidate
                .graph_report()
                .result_registers()
                .canonical_bytes(),
            MaterialWorldRegister::decode_external(
                session.catalog(),
                candidate.material().register().canonical_bytes().to_vec(),
            )
            .expect("the stored world reads back"),
        )
        .expect("the checkpoint restores");
    organizer_aid_fixture::commit(&mut session, &mut CollectingSink::default(), candidate);
    let read = |session: &Session| {
        let graph = session.graph_session().graph();
        let node = |name| {
            session
                .graph_session()
                .stable_resolver()
                .node_handle_by_local_name(name)
                .expect("the fixture names its nodes")
        };
        // This opening tie is named by the scenario. No allocator position is part of the fixture.
        let strike = session
            .graph_session()
            .stable_resolver()
            .hyperedge_handle_by_local_name("walkout")
            .expect("the opening strike keeps its stable name");
        assert_eq!(graph.hyperedges("STRIKE"), vec![strike]);
        [
            graph.hyperedge_attribute(strike, "strike/end"),
            graph.hyperedge_attribute(strike, "strike/turns"),
            graph.membership_attribute(strike, node("home"), "strike/hours"),
            graph.node_attribute(node("consumers-workplace"), "business/went-back"),
        ]
    };
    // The fourth name declared is WENT_BACK: nobody called this strike.
    assert_eq!(read(&session), [Ok(3.0), Ok(1.0), Ok(4.0), Ok(1.0)]);
    assert_eq!(read(&restored), read(&session));
    assert_eq!(
        restored.current_world_hash().expect("restored hash"),
        session.current_world_hash().expect("committed hash")
    );
    assert_eq!(
        prepare(&restored, None).identity(),
        prepare(&session, None).identity(),
        "the same strike record leads to the same next period"
    );
}

/// Nothing but the engine says who struck. A rule that could make a strike, or write what one says, does not open;
/// one that cuts a strike loses its whole period.
#[test]
fn no_rule_writes_a_strike() {
    let refused_at_opening = [
        at_each_strike_here("(update-hyperedge strike strike/turns (set 9))"),
        at_each_strike_here(
            "(for-each (members-of strike HyperedgeType/STRIKE) :as one \
               (guard (!= one self) (update-membership strike one strike/hours (set 9))))",
        ),
    ];
    for rule in refused_at_opening {
        let refusal = struck_session(&rule)
            .map(|_| ())
            .expect_err("a rule that writes a strike is refused");
        assert!(
            format!("{refusal:?}").contains("StrikeOwner"),
            "{refusal:?}"
        );
    }
    // D230 refuses a rule minting any payload-bearing type before material ownership is checked.
    let forged = rule_at_a_workplace(
        "(add-hyperedge HyperedgeType/STRIKE another \
               (members (member NodeType/BUSINESS self) (member NodeType/HOUSEHOLD \
                 (select-max (nodes NodeType/HOUSEHOLD) 1) (strike/hours 1) (strike/turns-out 1) (strike/helped 0) (strike/through 0))) \
               (strike/began 1) (strike/turns 1) (strike/end StrikeEnd/WON))",
    );
    let refusal = struck_session(&forged)
        .map(|_| ())
        .expect_err("a rule cannot mint a strike with a fabricated payload");
    assert!(
        format!("{refusal:?}").contains("add-hyperedge STRIKE: its members carry strike/"),
        "{refusal:?}"
    );
    let session = struck_session(&at_each_strike_here("(remove-hyperedge strike)"))
        .expect("a rule may cut ties, and which is known only when it runs");
    let before = session.current_world_hash().expect("opening hash");
    let refusal = organizer_aid_fixture::try_prepare(&session, None)
        .map(|_| ())
        .expect_err("the period that cuts a strike is refused");
    assert!(
        format!("{refusal:?}").contains("StrikeOwner"),
        "{refusal:?}"
    );
    assert_eq!(
        session.current_world_hash().expect("unchanged world"),
        before
    );
    assert_eq!(session.completed_tick(), 0);
}

/// How a strike ended is what the register holds as the next period opens.
#[test]
fn how_a_strike_ended_is_read_from_the_register() {
    let place = organizer_aid_fixture::site(1);
    let mut live = session(Some(PayFightRegister::opening()));
    let called = prepare(
        &live,
        Some(OrganizerChoice::CallStrike {
            asked_steps: 1,
            workplace: None,
        }),
    );
    organizer_aid_fixture::commit(&mut live, &mut CollectingSink::default(), called);
    assert_eq!(
        strike_reading::how_it_ended(live.material(), place, 2),
        StrikeEnd::WentBack,
        "the call stands, so the people went back on their own"
    );
    let withdrawn = prepare(&live, Some(OrganizerChoice::WithdrawStrike));
    organizer_aid_fixture::commit(&mut live, &mut CollectingSink::default(), withdrawn);
    assert_eq!(
        strike_reading::how_it_ended(live.material(), place, 3),
        StrikeEnd::CalledOff
    );
    assert_eq!(
        strike_reading::how_it_ended(live.material(), organizer_aid_fixture::site(2), 3),
        StrikeEnd::WentBack,
        "the withdrawal belongs only to the workplace where the call stood"
    );
    // The employer gave way at the same close: the rise it wrote counts, not our withdrawal.
    let mut orders = PeriodOrders::none(3);
    orders.rates.push(RateOrder {
        site_id: place,
        unit_id: organizer_aid_fixture::hours(),
        rate: Currency::from_micro_units(2),
    });
    let conceded = live
        .material()
        .clone()
        .with_pay_fight(
            live.catalog(),
            PayFightRegister::try_new(PayFightBook::default(), Some(orders))
                .expect("the section holds a rate"),
            None,
        )
        .expect("the register holds the rise");
    assert_eq!(
        strike_reading::how_it_ended(&conceded, place, 3),
        StrikeEnd::Won
    );
}

#[test]
fn an_employer_that_gave_way_is_read_from_the_contract_or_the_order_it_left() {
    let place = organizer_aid_fixture::site(1);
    let unit = organizer_aid_fixture::hours();
    let mut opened = session_with_book();
    let closed = prepare(&opened, None);
    organizer_aid_fixture::commit(&mut opened, &mut CollectingSink::default(), closed);
    let register = opened.material();
    let journal = register.organizer_journal().expect("its journal").clone();
    let config = register.organizer_config().expect("the organizer").clone();
    let mut state = register.organizer_state().expect("its state").clone();
    state
        .organization
        .as_mut()
        .expect("the campaign keeps a book")
        .contracts
        .push(
            OrganizationContract::won(place.as_bytes(), unit.as_bytes(), 2, 2)
                .expect("a contract of one term"),
        );
    let won = register
        .clone()
        .with_organizer(opened.catalog(), config, state, journal)
        .expect("the register holds the contract");
    let ended = |period| strike_reading::how_it_ended(&won, place, period);
    assert_eq!(ended(2), StrikeEnd::Won);
    assert_eq!(
        ended(3),
        StrikeEnd::WentBack,
        "a contract tells of the win that made it, not of a later strike"
    );
    // A world whose organization keeps no contracts: the order that raises the rate is the record.
    let mut orders = PeriodOrders::none(1);
    orders.rates.push(RateOrder {
        site_id: place,
        unit_id: unit,
        rate: Currency::from_micro_units(2),
    });
    let raised = session(Some(
        PayFightRegister::try_new(PayFightBook::default(), Some(orders))
            .expect("the section holds a rate"),
    ));
    assert_eq!(
        strike_reading::how_it_ended(raised.material(), place, 1),
        StrikeEnd::Won
    );
    assert_eq!(
        strike_reading::how_it_ended(raised.material(), place, 2),
        StrikeEnd::WentBack,
        "a raise cannot count as winning a second strike"
    );
    assert_eq!(
        strike_reading::how_it_ended(raised.material(), organizer_aid_fixture::site(2), 1),
        StrikeEnd::WentBack
    );
}
