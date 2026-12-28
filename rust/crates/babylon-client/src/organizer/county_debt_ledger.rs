//! The county's debt ledger (ADR362 R8), for the county screen and the closing report: what it received, what it
//! owes, the bonds it sold and to how many businesses, the interest due and paid, its rate, skips and room, City
//! PD's force asked and paid, and the claim it pays first next period with the readings behind it.
//!
//! This module is pure: it formats the projection the runtime gives and invents nothing.

use std::fmt::Write as _;

use babylon_practice_contract::{CountyDebtLedger, CountyPayments};

use super::county_debt_panel;
use crate::human_numbers;

/// A rate in basis points as per cent, to two places.
fn per_cent(bps: u32) -> String {
    format!("{}.{:02} per cent a year", bps / 100, bps % 100)
}

/// State payments have already been reduced by the share each budget keeps.
fn grant_lines(text: &mut String, paid: &CountyPayments) {
    for (label, amount) in [
        (
            "Unused federal grants returned",
            paid.federal_returned_micros,
        ),
        (
            "Unused state grants sent to other budgets",
            paid.state_returned_micros,
        ),
        (
            "Share of unused state grants received",
            paid.state_received_micros,
        ),
    ] {
        if amount > 0 {
            let _ = write!(text, "\n{label} · {}", human_numbers::money(amount));
        }
    }
}

/// The ledger's lines.
pub(super) fn lines(ledger: &CountyDebtLedger) -> String {
    let money = human_numbers::money;
    let mut text = String::from("COUNTY DEBT");
    let _ = write!(
        text,
        "\nTaxes and ownership payouts · {}",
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
    if let Some(paid) = ledger.payments {
        let _ = write!(
            text,
            "\nPeriod {} · priority spending · paid {} · cut {}\nRelief paid · {}",
            paid.period,
            money(paid.first_paid_micros),
            money(paid.first_cut_micros),
            money(paid.relief_paid_micros)
        );
        grant_lines(&mut text, &paid);
        if paid.force_asked_micros > 0 {
            let _ = write!(
                text,
                "\nCity PD payroll · paid {} of {}",
                money(paid.force_paid_micros),
                money(paid.force_asked_micros)
            );
            if let Some(hours) = paid.force_hours {
                let _ = write!(
                    text,
                    " · {} of {} hours available",
                    human_numbers::grouped(u128::from(hours.paid)),
                    human_numbers::grouped(u128::from(hours.full))
                );
                if hours.paid < hours.full {
                    text.push_str("\nVisits use a separate budget.");
                }
                if hours.office_limited {
                    text.push_str("\nThe workplace covered fewer hours than the county funded.");
                }
            }
        }
    }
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
