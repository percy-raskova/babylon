use babylon_practice_contract::{
    CountyDebtChoiceBody, CountyDebtFundingBody, CountyDebtOrder, CountyDebtReadings, DecisionKind,
    EventDecision,
};

fn decision<T: serde::Serialize>(digest: [u8; 32], body: &T) -> EventDecision {
    EventDecision::from_body(digest, DecisionKind::CountyDebtDecision, body).expect("a body")
}

#[test]
fn the_choice_page_shows_the_menu_both_readings_the_rule_and_the_odds() {
    let body = CountyDebtChoiceBody::new(
        12,
        1_264_300_000_000_000,
        Some(CountyDebtReadings {
            threat: [1, 0, 5],
            skips: 0,
            arrears_micros: 0,
        }),
        CountyDebtReadings {
            threat: [1, 0, 7],
            skips: 0,
            arrears_micros: 0,
        },
        CountyDebtOrder::Creditors,
        CountyDebtOrder::Force,
    );
    let text = super::panel(&decision(body.digest(), &body)).expect("a panel");
    for words in [
        "THE COUNTY'S CHOICE",
        "Menu · protect its creditors · protect City PD's force · wait",
        "Public acts documented in the last 13 periods · 5 → 7 · higher",
        "Threat grew; creditors' pressure did not.",
        "Chose · protect City PD's force",
        "Odds · protect City PD's force 100 per cent",
    ] {
        assert!(text.contains(words), "{words:?} in {text}");
    }
}

#[test]
fn the_payment_page_shows_the_rate_formula_paid_hours_and_lapsed_nodes() {
    let body = CountyDebtFundingBody {
        period: 13,
        protects: CountyDebtOrder::Creditors,
        service_due_micros: 3_480_000_000_000,
        service_paid_micros: 3_480_000_000_000,
        arrears_micros: 0,
        rate_before_bps: 359,
        rate_after_bps: 359,
        base_rate_bps: 359,
        step_bps: 200,
        highest_rate_bps: 1_800,
        skips_in_year: 0,
        force_asked_micros: 19_824_965_400_000,
        force_paid_micros: 0,
        force_hours_asked: 564_640,
        force_hours_paid: 0,
        lapsed_nodes: vec!["patrol-the-county".into()],
    };
    let text = super::panel(&decision(body.digest(), &body)).expect("a panel");
    for words in [
        "THE COUNTY'S PAYMENT",
        "Protected · its creditors",
        "City PD's force · paid $0.00 of $19,824,965.40",
        "Paid hours · 0 of 564,640",
        "Lapsed · patrol-the-county",
        "rate = min(base + step x skips in the last 13 periods, highest)",
    ] {
        assert!(text.contains(words), "{words:?} in {text}");
    }
}
