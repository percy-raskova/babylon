//! The county's debt ledger (ADR362 R8), for the county screen and the closing report: what it received, what it
//! owes, the bonds it sold and to how many businesses, the interest due and paid, its rate, skips and room, City
//! PD's force asked and paid, and the claim it pays first next period with the readings behind it.
//!
//! This module is pure: it formats the projection the runtime gives and invents nothing.

use std::fmt::Write as _;

use babylon_practice_contract::CountyDebtLedger;

use super::county_debt_panel;
use crate::human_numbers;

/// A rate in basis points as per cent, to two places.
fn per_cent(bps: u32) -> String {
    format!("{}.{:02} per cent a year", bps / 100, bps % 100)
}

/// The ledger's lines.
pub(super) fn lines(ledger: &CountyDebtLedger) -> String {
    let money = human_numbers::money;
    let mut text = String::from("COUNTY DEBT");
    let _ = write!(
        text,
        "\nReceipts of the period that closed · {}",
        money(ledger.receipts_micros)
    );
    let _ = write!(
        text,
        "\nOwes · {} principal · {} arrears · {} interest charged, due next period",
        money(ledger.principal_micros),
        money(ledger.arrears_micros),
        money(ledger.interest_charged_micros)
    );
    let _ = write!(
        text,
        "\nBonds sold · {} to {} businesses",
        money(ledger.sold_micros),
        human_numbers::grouped(u128::from(ledger.lenders))
    );
    if ledger.repaid_micros > 0 {
        let _ = write!(text, " · repaid {}", money(ledger.repaid_micros));
    }
    let _ = write!(
        text,
        "\nInterest · paid {} of {} due",
        money(ledger.service_paid_micros),
        money(ledger.service_due_micros)
    );
    let _ = write!(
        text,
        "\nRate · {} · {} skips in the last 13 periods",
        per_cent(ledger.rate_bps),
        ledger.skips_in_year
    );
    let _ = write!(
        text,
        "\nRoom to borrow · {} (bound: {} periods of receipts at the last year's average, {}, less what it owes)",
        money(ledger.room_micros),
        ledger.bound_periods,
        money(ledger.bound_micros)
    );
    if ledger.room_micros == 0 {
        text.push_str(" · at its bound");
    }
    let _ = write!(
        text,
        "\nCity PD's force · paid {} of {}",
        money(ledger.force_paid_micros),
        money(ledger.force_asked_micros)
    );
    let _ = write!(
        text,
        "\nNext period, when short, it pays first · {}\nBecause · {}",
        county_debt_panel::order_words(ledger.protects_next),
        ledger.reasons
    );
    text
}

#[cfg(test)]
#[path = "county_debt_ledger_tests.rs"]
mod tests;
