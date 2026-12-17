//! The pay fight's outcomes written as events of the period (ADR340, ADR323): the order they take, what each
//! names as written, and the causes they cite.

use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    CompanyId, Employer, FinalDemandPrincipalId, GaveWay, HouseholdDecision, SiteId, Stoppage,
    StrikeCall, UnitId,
};
use babylon_practice_contract::{EventCause, EventError, EventId, EventKind, EventLog};

use crate::causal_events;
use crate::material_world::PayFightOutcomes;

const PERIOD: u64 = 6;
const CALL: EventId = EventId([7; 32]);

fn site(id: u8) -> SiteId {
    SiteId::from_bytes([id; 32])
}

fn unit() -> UnitId {
    UnitId::from_bytes([0x90; 32])
}

fn money(micros: i128) -> Currency {
    Currency::from_micro_units(micros)
}

fn gave_way(site_id: SiteId, employer: Employer) -> GaveWay {
    GaveWay {
        period: PERIOD,
        employer,
        site_id,
        unit_id: unit(),
        count: money(5),
        year_of_ask: money(4),
        rate: money(26_000_000),
    }
}

fn decision(site_id: SiteId, household: u8, stoppage: Stoppage) -> HouseholdDecision {
    HouseholdDecision {
        period: PERIOD + 1,
        household: FinalDemandPrincipalId::from_bytes([household; 32]),
        members: None,
        site_id,
        unit_id: unit(),
        stoppage,
        cost_within_year: money(0),
        fund_pay: money(0),
        year_of_ask: money(3),
    }
}

fn call(site_id: SiteId) -> StrikeCall {
    StrikeCall {
        site_id,
        unit_id: unit(),
        asked_steps: 1,
    }
}

fn hex(byte: u8) -> String {
    format!("{byte:02x}").repeat(32)
}

fn written(outcomes: &PayFightOutcomes) -> Vec<Vec<String>> {
    causal_events::pay_fight_events(outcomes, CALL, PERIOD, 4)
        .expect("the outcomes are events")
        .into_iter()
        .map(|event| event.writes)
        .collect()
}

#[test]
fn a_close_that_decided_nothing_has_no_pay_fight_event() {
    assert_eq!(
        causal_events::pay_fight_events(&PayFightOutcomes::default(), CALL, PERIOD, 0),
        Ok(vec![]),
        "no weighing, no event"
    );
}

#[test]
fn an_employer_that_gave_way_is_an_outcome_of_the_call_with_its_rate_order() {
    let outcomes = PayFightOutcomes {
        gave_way: vec![gave_way(
            site(2),
            Employer::Company(CompanyId::from_bytes([0xc1; 32])),
        )],
        ..PayFightOutcomes::default()
    };
    let events = causal_events::pay_fight_events(&outcomes, CALL, PERIOD, 4)
        .expect("the outcome is an event");
    assert_eq!(events.len(), 1);
    let event = &events[0];
    assert_eq!(event.kind, EventKind::Outcome);
    assert_eq!((event.period, event.ordinal), (PERIOD, 4));
    assert_eq!(
        event.causes,
        vec![EventCause::Event(CALL)],
        "the call caused it"
    );
    assert_eq!(
        event.writes,
        vec![
            format!(
                "pay-fight/GaveWay/{}/{}/Company/{}",
                hex(2),
                hex(0x90),
                hex(0xc1)
            ),
            format!("pay-fight/RateOrder/{}/{}/26000000", hex(2), hex(0x90)),
        ],
        "it names who gave way where, and the rate order written for the next period"
    );
    assert_eq!(
        written(&PayFightOutcomes {
            gave_way: vec![gave_way(site(2), Employer::Owners(site(2)))],
            ..PayFightOutcomes::default()
        })[0][0],
        format!("pay-fight/GaveWay/{}/{}/Owners", hex(2), hex(0x90)),
        "a workplace no company owns answers through its owners"
    );
}

#[test]
fn the_events_keep_the_weighings_order_whatever_order_the_rows_come_in() {
    let outcomes = PayFightOutcomes {
        gave_way: vec![
            gave_way(site(3), Employer::Owners(site(3))),
            gave_way(site(1), Employer::Owners(site(1))),
        ],
        decisions: vec![
            decision(site(2), 9, Stoppage::Works),
            decision(site(2), 4, Stoppage::Stops),
            decision(site(1), 8, Stoppage::Stops),
        ],
        called_period: Some(4),
        ended: Some(call(site(3))),
    };
    let events = causal_events::pay_fight_events(&outcomes, CALL, PERIOD, 4)
        .expect("the outcomes are events");
    let names: Vec<&str> = events
        .iter()
        .map(|event| event.writes[0].as_str())
        .collect();
    assert_eq!(
        names,
        vec![
            format!("pay-fight/GaveWay/{}/{}/Owners", hex(1), hex(0x90)),
            format!("pay-fight/GaveWay/{}/{}/Owners", hex(3), hex(0x90)),
            format!("pay-fight/CallEnded/{}/{}", hex(3), hex(0x90)),
            format!("pay-fight/Stops/{}/{}/{}", hex(1), hex(0x90), hex(8)),
            format!("pay-fight/Stops/{}/{}/{}", hex(2), hex(0x90), hex(4)),
            format!("pay-fight/Works/{}/{}/{}", hex(2), hex(0x90), hex(9)),
        ],
        "employers by workplace, then the call ended, then households by workplace and household"
    );
    assert_eq!(
        events.iter().map(|event| event.ordinal).collect::<Vec<_>>(),
        vec![4, 5, 6, 7, 8, 9],
        "the ordinals follow on from the one given"
    );
    assert_eq!(
        events[2].causes,
        vec![
            EventCause::Event(CALL),
            EventCause::Event(events[1].event_id())
        ],
        "the call ended because it was put and because its employer gave way"
    );
    let mut log = EventLog::continuing([CALL]);
    for event in events {
        assert_eq!(event.kind, EventKind::Outcome);
        log.append(event)
            .expect("each cause is the call or an earlier event of the period");
    }
}

#[test]
fn rows_that_are_not_this_closes_are_refused() {
    let mut late = gave_way(site(1), Employer::Owners(site(1)));
    late.period = PERIOD + 1;
    assert_eq!(
        causal_events::pay_fight_events(
            &PayFightOutcomes {
                gave_way: vec![late],
                ..PayFightOutcomes::default()
            },
            CALL,
            PERIOD,
            0
        ),
        Err(EventError::InputMismatch),
        "an employer gives way at the close it is weighed in"
    );
    let mut stale = decision(site(1), 8, Stoppage::Stops);
    stale.period = PERIOD;
    assert_eq!(
        causal_events::pay_fight_events(
            &PayFightOutcomes {
                decisions: vec![stale],
                ..PayFightOutcomes::default()
            },
            CALL,
            PERIOD,
            0
        ),
        Err(EventError::InputMismatch),
        "a household decides for the period after the close"
    );
    assert_eq!(
        causal_events::pay_fight_events(
            &PayFightOutcomes {
                ended: Some(call(site(1))),
                ..PayFightOutcomes::default()
            },
            CALL,
            PERIOD,
            0
        ),
        Err(EventError::InputMismatch),
        "a call ends as won only where its employer gave way"
    );
    assert_eq!(
        causal_events::pay_fight_events(
            &PayFightOutcomes {
                decisions: vec![
                    decision(site(1), 8, Stoppage::Stops),
                    decision(site(1), 9, Stoppage::Stops),
                ],
                ..PayFightOutcomes::default()
            },
            CALL,
            PERIOD,
            u32::MAX
        )
        .map(|events| events.len()),
        Err(EventError::Arithmetic),
        "the ordinals never wrap"
    );
}
