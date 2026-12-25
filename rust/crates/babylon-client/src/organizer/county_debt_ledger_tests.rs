use babylon_practice_contract::{CountyDebtLedger, CountyDebtOrder};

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
        force_asked_micros: 19_824_965_400_000,
        force_paid_micros: 0,
        protects_next: CountyDebtOrder::Creditors,
        reasons: "threat did not grow; creditors' pressure did not".into(),
    }
}

#[test]
fn the_ledger_reads_what_the_county_owes_sold_paid_and_will_protect_next() {
    let text = super::lines(&ledger());
    for words in [
        "COUNTY DEBT",
        "Receipts of the period that closed · $632.2 million",
        "Owes · $1.3 billion principal · $0.00 arrears · $3.5 million interest charged, due next period",
        "Bonds sold · $30.7 million to 812 businesses",
        "Interest · paid $3.4 million of $3.4 million due",
        "Rate · 3.59 per cent a year · 0 skips in the last 13 periods",
        "Room to borrow · $0.00 (bound: 2 periods of receipts at the last year's average, $1.3 billion, less what it owes) · at its bound",
        "City PD's force · paid $0.00 of $19.8 million",
        "Next period, when short, it pays first · its creditors",
        "Because · threat did not grow; creditors' pressure did not",
    ] {
        assert!(text.contains(words), "{words:?} in\n{text}");
    }
}
