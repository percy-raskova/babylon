//! What an act uses up beside its hours, said before the player picks it (PER-56, ADR410 L11).
//!
//! Organizing and a strike call both spend the readiness agitation raised, and a call may spend our money too: the fund
//! pays the members who walk out. Each figure is the committed view's own.

use super::presentation;
use crate::human_numbers;
use babylon_persistence::runtime_session::{OrganizerChoice, OrganizerView};

/// Our cash as the period opens, where the view reads our account.
pub(super) fn cash(view: &OrganizerView) -> Option<i128> {
    Some(view.strike?.fund?.flows?.cash_micros)
}

/// How many households an act could reach now: one for each unit of readiness that the next fade leaves. None where the
/// campaign has no agitation terms.
fn ready(view: &OrganizerView) -> Option<u32> {
    Some(view.agitation?.workplace_readiness_after_fade)
}

/// Whom organizing would invite now, and what it uses up.
pub(super) fn invites(view: &OrganizerView) -> Option<String> {
    Some(match ready(view)? {
        0 => "Nobody is ready to join us now, so organizing would invite no one. Agitate first: it makes people ready.".into(),
        count => format!(
            "People are ready now, so organizing invites up to {count} {}. Each one uses up 1 readiness of our {count}.",
            if count == 1 { "household" } else { "households" }
        ),
    })
}

/// What organizing at a workplace we haven't looked into leaves out: a contact puts our demand for a raise only where an
/// earlier period's inquiry told us how the place runs (ADR363 R1). None for another act, once we have looked into the
/// place, or where a call of ours stands.
pub(super) fn without_a_demand(
    view: &OrganizerView,
    choice: OrganizerChoice,
) -> Option<&'static str> {
    let OrganizerChoice::OrganizeAt { workplace } = choice else {
        return None;
    };
    let known = view
        .investigated_workplaces
        .iter()
        .any(|row| row.workplace == workplace);
    let called = view
        .strike
        .and_then(|notice| notice.call)
        .is_some_and(|call| call.workplace == Some(workplace));
    (!known && !called).then_some(
        "We haven't looked into it, so we'd ask for no raise there, and people have less reason to join. Investigate it first.",
    )
}

/// What a strike call uses up: the readiness for what it asks, where an ask is picked, and the most our fund could pay.
/// The fund pays from the cash each period opens with, so dues taken before then can go too: the limit is no fixed sum.
pub(super) fn call(view: &OrganizerView, asked_steps: Option<u16>) -> String {
    let readiness = match (ready(view), asked_steps) {
        (None, _) => None,
        (Some(count), None) => Some(format!(
            "Each {} we ask for uses up 1 readiness, and we have {count}.",
            presentation::asked_percent(1)
        )),
        (Some(count), Some(steps)) => Some(format!(
            "It uses up {steps} readiness, and we have {count}."
        )),
    };
    let fund = cash(view).map(|cash| {
        if cash > 0 {
            format!(
                "Our strike fund pays members who walk out for the pay they lose, so a strike could use up all the cash we have by then: {} now, plus any dues that come in.",
                human_numbers::money(cash)
            )
        } else {
            "We have no money now to pay members who walk out. Dues that come in could pay them.".into()
        }
    });
    let words: Vec<String> = readiness.into_iter().chain(fund).collect();
    words.join(" ")
}

/// What `choice` uses up beside its hours, where it uses up anything.
pub(super) fn beside_hours(view: &OrganizerView, choice: OrganizerChoice) -> Option<String> {
    match choice {
        OrganizerChoice::OrganizeAt { .. } => invites(view),
        OrganizerChoice::CallStrike { asked_steps, .. } => {
            Some(call(view, Some(asked_steps))).filter(|words| !words.is_empty())
        }
        _ => None,
    }
}
