//! The god-mode panels of the county's public debt events (ADR362 R8, ADR340).
//!
//! The county's choice shows its menu, its readings at its last change of order and now, the rule, the act it
//! chose and its odds: the ranking's top act at 100 per cent while no model answers. Its payment at a short
//! opening shows the claim it protected, the debt service due and paid, the rate before and after with its
//! formula, and City PD's force asked and paid, its paid hours and the State's nodes that lapsed. A skipped
//! payment and an unpaid force are that payment's outcomes, so their page cites this panel.
//!
//! This module is pure: it reads no resource and no database.

use std::cmp::Ordering;
use std::fmt::Write as _;

use babylon_practice_contract::{
    CountyDebtAct, CountyDebtChoiceBody, CountyDebtFundingBody, CountyDebtOrder,
    CountyDebtReadings, DecisionKind, EventDecision,
};

use crate::human_numbers;

/// The panel of a county debt decision, or `None` for another kind or a body of neither form.
pub(super) fn panel(decision: &EventDecision) -> Option<String> {
    if decision.kind != DecisionKind::CountyDebtDecision {
        return None;
    }
    if let Ok(body) = serde_json::from_slice::<CountyDebtChoiceBody>(&decision.body_json) {
        return Some(choice(&body));
    }
    serde_json::from_slice::<CountyDebtFundingBody>(&decision.body_json)
        .ok()
        .map(|body| payment(&body))
}

fn line(text: &mut String, words: &str) {
    let _ = write!(text, "\n    {words}");
}

pub(super) const fn act_words(act: CountyDebtAct) -> &'static str {
    match act {
        CountyDebtAct::ProtectCreditors => "protect its creditors",
        CountyDebtAct::ProtectForce => "protect City PD's force",
        CountyDebtAct::Wait => "wait",
    }
}

pub(super) const fn order_words(order: CountyDebtOrder) -> &'static str {
    match order {
        CountyDebtOrder::Creditors => "its creditors",
        CountyDebtOrder::Force => "City PD's force",
    }
}

fn change(then: i128, now: i128) -> &'static str {
    match now.cmp(&then) {
        Ordering::Greater => "higher",
        Ordering::Less => "lower",
        Ordering::Equal => "the same",
    }
}

fn readings_lines(text: &mut String, then: &CountyDebtReadings, now: &CountyDebtReadings) {
    let names = [
        "Open cases",
        "Known members",
        "Public acts documented in the last 13 periods",
    ];
    line(text, "City PD's documented threat");
    for ((name, was), is) in names.iter().zip(then.threat).zip(now.threat) {
        let (was, is) = (i128::from(was), i128::from(is));
        line(
            text,
            &format!("  {name} · {was} → {is} · {}", change(was, is)),
        );
    }
    line(text, "Its creditors' pressure");
    let (was, is) = (i128::from(then.skips), i128::from(now.skips));
    line(
        text,
        &format!(
            "  Skips in the last 13 periods · {was} → {is} · {}",
            change(was, is)
        ),
    );
    line(
        text,
        &format!(
            "  Arrears · {} → {} · {}",
            human_numbers::currency_to_cent(then.arrears_micros),
            human_numbers::currency_to_cent(now.arrears_micros),
            change(then.arrears_micros, now.arrears_micros)
        ),
    );
}

fn choice(body: &CountyDebtChoiceBody) -> String {
    let mut text = String::new();
    line(&mut text, "THE COUNTY'S CHOICE");
    line(
        &mut text,
        &format!(
            "Owes · {} · protected · {}",
            human_numbers::currency_to_cent(body.owed_micros),
            order_words(body.before)
        ),
    );
    let menu: Vec<&str> = body.menu.iter().map(|act| act_words(*act)).collect();
    line(&mut text, &format!("Menu · {}", menu.join(" · ")));
    line(&mut text, &body.rule);
    match &body.then {
        Some(then) => {
            line(&mut text, "Readings · at its last change of order → now");
            readings_lines(&mut text, then, &body.now);
            let words = match (body.threat_grew, body.pressure_grew) {
                (true, false) => "Threat grew; creditors' pressure did not.",
                (false, true) => "Creditors' pressure grew; the threat did not.",
                (true, true) => "Both grew.",
                (false, false) => "Neither grew.",
            };
            line(&mut text, words);
        }
        None => {
            line(
                &mut text,
                "Readings · its first session while owing: it remembers them and waits",
            );
            readings_lines(&mut text, &body.now, &body.now);
        }
    }
    line(
        &mut text,
        &format!(
            "Chose · {} · next period it protects {}",
            act_words(body.chosen),
            order_words(body.next)
        ),
    );
    let odds: Vec<String> = body
        .odds
        .iter()
        .map(|odds| format!("{} {} per cent", act_words(odds.act), odds.per_cent))
        .collect();
    line(
        &mut text,
        &format!(
            "Odds · {} (the ranking's top act; no model answers)",
            odds.join(" · ")
        ),
    );
    text
}

fn payment(body: &CountyDebtFundingBody) -> String {
    let mut text = String::new();
    line(&mut text, "THE COUNTY'S PAYMENT WHEN SHORT");
    line(
        &mut text,
        &format!("Protected · {}", order_words(body.protects)),
    );
    line(
        &mut text,
        &format!(
            "Debt service · paid {} of {} due · arrears now {}",
            human_numbers::currency_to_cent(body.service_paid_micros),
            human_numbers::currency_to_cent(body.service_due_micros),
            human_numbers::currency_to_cent(body.arrears_micros)
        ),
    );
    if body.skipped() {
        line(
            &mut text,
            "Skipped: the service due was not paid in full, so this period counts as a skip.",
        );
    }
    line(&mut text, &format!("Rate · {}", body.formula()));
    line(
        &mut text,
        &format!(
            "City PD's force · paid {} of {}",
            human_numbers::currency_to_cent(body.force_paid_micros),
            human_numbers::currency_to_cent(body.force_asked_micros)
        ),
    );
    line(
        &mut text,
        &format!(
            "Paid hours · {} of {} (the State's budget is the force's paid time)",
            human_numbers::grouped(u128::from(body.force_hours_paid)),
            human_numbers::grouped(u128::from(body.force_hours_asked))
        ),
    );
    if body.lapsed_nodes.is_empty() {
        line(&mut text, "Lapsed · no node of the State's tree");
    } else {
        line(
            &mut text,
            &format!("Lapsed · {}", body.lapsed_nodes.join(" · ")),
        );
    }
    text
}

#[cfg(test)]
#[path = "county_debt_panel_tests.rs"]
mod tests;
