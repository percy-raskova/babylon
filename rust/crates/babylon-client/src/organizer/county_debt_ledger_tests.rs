use babylon_practice_contract::{
    CountyDebtLedger, CountyDebtOrder, CountyForceHours, CountyPayments,
};

fn ledger() -> CountyDebtLedger {
    CountyDebtLedger {
        receipts_micros: 632_150_000_000_000,
        principal_micros: 1_264_300_000_000_000,
        arrears_micros: 0,
        interest_charged_micros: 3_480_000_000_000,
        sold_micros: 30_700_000_000_000,
        lenders: 812,
        service_due_micros: 3_400_000_000_000,
        service_paid_micros: 3_400_000_000_000,
        repaid_micros: 0,
        rate_bps: 359,
        skips_in_year: 0,
        bound_periods: 2,
        bound_micros: 1_264_300_000_000_000,
        room_micros: 0,
        payments: Some(CountyPayments {
            period: 12,
            first_paid_micros: 32_000_000,
            first_cut_micros: 19_824_965_400_000,
            relief_paid_micros: 0,
            federal_returned_micros: 0,
            state_returned_micros: 0,
            state_received_micros: 0,
            force_asked_micros: 19_824_965_400_000,
            force_paid_micros: 0,
            force_hours: Some(CountyForceHours {
                full: 1_600,
                paid: 0,
                office_limited: false,
            }),
        }),
        protects_next: CountyDebtOrder::Creditors,
        reasons: "threat did not grow; creditors' pressure did not".into(),
    }
}

#[test]
fn the_ledger_reads_what_the_county_owes_sold_paid_and_will_protect_next() {
    let text = super::lines(&ledger());
    for words in [
        "COUNTY DEBT",
        "Taxes and ownership payouts · $632.2 million",
        "Owes · $1.3 billion principal · $0.00 arrears · $3.5 million interest charged, due next period",
        "Bonds sold · $30.7 million to 812 businesses",
        "Interest · paid $3.4 million of $3.4 million due",
        "Rate · 3.59 per cent a year · 0 skips in the last 13 periods",
        "Room to borrow · $0.00 (bound: 2 periods of receipts at the last year's average, $1.3 billion, less what it owes) · at its bound",
        "Period 12 · priority spending · paid $32.00 · cut $19.8 million",
        "Relief paid · $0.00",
        "City PD payroll · paid $0.00 of $19.8 million · 0 of 1,600 hours available",
        "Visits use a separate budget.",
        "Next period, when short, it pays first · its creditors",
        "Because · threat did not grow; creditors' pressure did not",
    ] {
        assert!(text.contains(words), "{words:?} in\n{text}");
    }
}

#[test]
fn the_ledger_distinguishes_unused_grants_sent_and_received() {
    let mut county = ledger();
    assert!(!super::lines(&county).contains("grants"));
    let paid = county.payments.as_mut().expect("a close");
    paid.federal_returned_micros = 23_000_000;
    paid.state_returned_micros = 40_000_000;
    let outgoing = super::lines(&county);
    assert!(outgoing.contains("Unused federal grants returned · $23.00"));
    assert!(outgoing.contains("Unused state grants sent to other budgets · $40.00"));
    assert!(!outgoing.contains("grants received"));
    let paid = county.payments.as_mut().expect("a close");
    paid.state_returned_micros = 0;
    paid.state_received_micros = 14_000_000;
    let incoming = super::lines(&county);
    assert!(incoming.contains("Share of unused state grants received · $14.00"));
    assert!(!incoming.contains("grants sent"));
}

#[test]
fn the_office_can_fall_short_even_with_full_county_funding() {
    let mut county = ledger();
    let paid = county.payments.as_mut().expect("a close");
    paid.force_paid_micros = paid.force_asked_micros;
    paid.first_paid_micros = paid.force_asked_micros;
    paid.first_cut_micros = 0;
    paid.relief_paid_micros = 51_000_000;
    paid.force_hours = Some(CountyForceHours {
        full: 1_600,
        paid: 1_200,
        office_limited: true,
    });
    let text = super::lines(&county);
    assert!(text.contains("Relief paid · $51.00"));
    assert!(text.contains(
        "City PD payroll · paid $19.8 million of $19.8 million · 1,200 of 1,600 hours available"
    ));
    assert!(text.contains("The workplace covered fewer hours than the county funded."));
    county.payments = None;
    let opening = super::lines(&county);
    assert!(!opening.contains("Relief paid"));
    assert!(!opening.contains("City PD payroll"));
}
