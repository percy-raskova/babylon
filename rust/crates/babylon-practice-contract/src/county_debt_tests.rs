use super::{
    CountyDebtAct, CountyDebtChoiceBody, CountyDebtFundingBody, CountyDebtOdds, CountyDebtOrder,
    CountyDebtReadings, FORCE_UNPAID, PUBLIC_DEBT_SKIP,
};
use crate::event;
use crate::{DecisionKind, EventCause, EventKind};

fn readings(threat: [u64; 3], skips: u32, arrears: i128) -> CountyDebtReadings {
    CountyDebtReadings {
        threat,
        skips,
        arrears_micros: arrears,
    }
}

#[test]
fn the_county_s_choice_shows_its_menu_readings_rule_and_odds() {
    let body = CountyDebtChoiceBody::new(
        7,
        1_000,
        Some(readings([1, 0, 2], 0, 0)),
        readings([1, 0, 3], 0, 0),
        CountyDebtOrder::Creditors,
        CountyDebtOrder::Force,
    );
    assert_eq!(body.chosen, CountyDebtAct::ProtectForce);
    assert!(body.threat_grew && !body.pressure_grew);
    assert_eq!(body.menu.len(), 3);
    assert_eq!(
        body.odds,
        vec![CountyDebtOdds {
            act: CountyDebtAct::ProtectForce,
            per_cent: 100
        }],
        "the ranking's top act while no model answers"
    );
    let first = CountyDebtChoiceBody::new(
        7,
        1_000,
        None,
        readings([1, 0, 3], 0, 0),
        CountyDebtOrder::Creditors,
        CountyDebtOrder::Creditors,
    );
    assert_eq!(first.chosen, CountyDebtAct::Wait);
    let event = super::county_debt_choice_event(&body, 42, 0).expect("an act");
    assert_eq!(event.kind, EventKind::Act);
    assert_eq!(event.causes, vec![EventCause::Decision(body.digest())]);
    assert_ne!(body.digest(), first.digest());
    assert_eq!(
        "county_debt_decision".parse::<DecisionKind>(),
        Ok(DecisionKind::CountyDebtDecision)
    );
}

#[test]
fn a_short_opening_files_the_county_s_payment_and_its_skip_and_unpaid_force() {
    let body = CountyDebtFundingBody {
        period: 9,
        protects: CountyDebtOrder::Force,
        service_due_micros: 3_000_000,
        service_paid_micros: 0,
        arrears_micros: 3_000_000,
        rate_before_bps: 400,
        rate_after_bps: 600,
        base_rate_bps: 400,
        step_bps: 200,
        highest_rate_bps: 1_800,
        skips_in_year: 1,
        force_asked_micros: 20_000_000,
        force_paid_micros: 10_000_000,
        force_hours_asked: 160,
        force_hours_paid: 80,
        lapsed_nodes: vec!["watch-the-workplace".into()],
    };
    assert!(body.formula().contains("400 + 200 x 1 = 600"));
    let filed = super::county_debt_funding_events(&body, 42, 3).expect("events");
    assert_eq!(filed.len(), 3, "the payment, the skip and the unpaid force");
    assert_eq!(filed[0].kind, EventKind::Act);
    assert!(filed[1..].iter().all(|e| e.kind == EventKind::Outcome
        && e.causes == vec![EventCause::Event(filed[0].event_id())]));
    assert_eq!(filed[1].writes, vec![PUBLIC_DEBT_SKIP.to_owned()]);
    assert_eq!(filed[2].writes, vec![FORCE_UNPAID.to_owned()]);
    event::validate_event_dag(&filed).expect("a valid record");
    let paid = CountyDebtFundingBody {
        service_paid_micros: 3_000_000,
        force_paid_micros: 20_000_000,
        ..body
    };
    assert!(
        super::county_debt_funding_events(&paid, 42, 3)
            .expect("events")
            .is_empty(),
        "a county that paid both claims files nothing"
    );
}

#[test]
fn the_ledger_names_the_readings_behind_the_next_order() {
    let then = readings([1, 0, 5], 0, 0);
    let now = readings([1, 0, 7], 0, 0);
    assert_eq!(
        super::county_debt_reasons(Some(&then), &now),
        "threat grew: documented public acts 5 to 7; creditors' pressure did not"
    );
    let pressed = readings([1, 0, 5], 2, 4_000_000);
    assert_eq!(
        super::county_debt_reasons(Some(&then), &pressed),
        "threat did not grow; creditors' pressure grew: skips 0 to 2, arrears $0 to $4"
    );
    assert_eq!(
        super::county_debt_reasons(None, &now),
        "no readings remembered yet: the county remembers them at its first session while owing"
    );
}
