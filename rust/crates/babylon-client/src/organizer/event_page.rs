//! The words of one period's event page (ADR340): the period's events, and for an event the
//! causes the record names, as text.
//!
//! The page answers one question: what happened this period, who did it, and after what?
//!
//! The Director ruled on 2026-12-03 that in god mode an event's page shows everything. So in
//! god mode a decision shows its stored body, which holds what the actor decided from, and an
//! event shows its draws and the identities the record keeps. Outside god mode the page
//! follows the events design: it links who did what after what and what it cost, and it shows
//! no formula and no reason for a choice (E16). A decision is then only its kind.
//!
//! This module is pure: it reads no resource and no database.

use std::fmt::Write as _;

use babylon_persistence::CampaignNames;
use babylon_practice_contract::{
    CausalEvent, DecisionKind, EventActor, EventCause, EventDecision, EventId, EventKind,
    EventPractice, EventTarget, COUNTY_BUDGET_VOTED, COUNTY_DEBT_ORDER, COUNTY_DEBT_PAYMENT,
    EMPLOYER_BOUGHT_MACHINES, EMPLOYER_CLOSED_WORKPLACE, EMPLOYER_GAVE_WAY, EMPLOYER_MECHANIZED,
    EMPLOYER_RAISED_PAY, EMPLOYER_REFUSED, EMPLOYER_REOPENED_WORKPLACE, FORCE_UNPAID,
    PUBLIC_DEBT_SKIP,
};
use serde_json::Value;

use super::decision_panel;
use crate::human_numbers;
use crate::navigation::GodMode;

/// One period's events in append order and the decision bodies that were read for them.
///
/// A committed period is read back as events and, one by one, the bodies its causes name, so
/// the page takes these parts and not the period's own record. A cause can name a body that is
/// not here, or an event of an earlier period, and the page says so. An event holds ids, and
/// `names` holds the campaign's name for each (ADR420).
#[derive(Clone, Copy, Debug)]
pub(crate) struct PeriodRecord<'a> {
    pub(crate) period: u64,
    pub(crate) events: &'a [CausalEvent],
    pub(crate) decisions: &'a [EventDecision],
    pub(crate) names: &'a CampaignNames,
}

/// The page: the list of the period's events, then the causes of the event `selected` names,
/// or of every event when none is selected.
pub(crate) fn page(record: &PeriodRecord<'_>, selected: Option<u32>, god_mode: GodMode) -> String {
    if record.events.is_empty() {
        return format!("No event was recorded in period {}.", record.period);
    }
    let mut text = list(record, god_mode);
    if let Some(ordinal) = selected {
        let detail = event_detail(record, ordinal, god_mode)
            .unwrap_or_else(|| format!("Period {} holds no event #{ordinal}.", record.period));
        let _ = write!(text, "\n\nSelected event\n{detail}");
    } else {
        text.push_str("\n\nEach event and what it came after");
        for event in record.events {
            let _ = write!(text, "\n\n{}", detail_of(record, event, god_mode));
        }
    }
    text
}

/// The list: a heading, what the page shows in this mode, and one line for each event.
pub(crate) fn list(record: &PeriodRecord<'_>, god_mode: GodMode) -> String {
    let mut text = format!(
        "Events of period {} · {} recorded\n{}",
        record.period,
        record.events.len(),
        match god_mode {
            GodMode::On => "GOD MODE · decision bodies, draws and identities are shown.",
            GodMode::Off =>
                "The record links who did what after what, and what it cost. It shows no formula and never says why an actor chose.",
        }
    );
    for event in record.events {
        let _ = write!(text, "\n{}", line(event, record.names, god_mode));
    }
    text
}

/// One event with its causes as text, or `None` when the period holds no event `ordinal`.
pub(crate) fn event_detail(
    record: &PeriodRecord<'_>,
    ordinal: u32,
    god_mode: GodMode,
) -> Option<String> {
    record
        .events
        .iter()
        .find(|event| event.ordinal == ordinal)
        .map(|event| detail_of(record, event, god_mode))
}

fn detail_of(record: &PeriodRecord<'_>, event: &CausalEvent, god_mode: GodMode) -> String {
    let mut text = line(event, record.names, god_mode);
    if god_mode == GodMode::On {
        let _ = write!(text, "\n  event {}", short(event.event_id().as_bytes()));
        for draw in &event.draws {
            let _ = write!(text, "\n  draw {} · {}", draw.slot, draw.value);
        }
    }
    for cause in &event.causes {
        match cause {
            EventCause::Event(id) => append_cited_event(&mut text, record, *id, god_mode),
            EventCause::Decision(digest) => append_decision(&mut text, record, *digest, god_mode),
        }
    }
    text
}

/// A cited event by its summary. An event of an earlier period is named as that.
fn append_cited_event(
    text: &mut String,
    record: &PeriodRecord<'_>,
    id: EventId,
    god_mode: GodMode,
) {
    match record.events.iter().find(|event| event.event_id() == id) {
        Some(cited) => {
            let _ = write!(
                text,
                "\n  after #{} · {}",
                cited.ordinal,
                summary(cited, record.names, god_mode)
            );
        }
        None => text.push_str("\n  after an event of an earlier period"),
    }
    if god_mode == GodMode::On {
        let _ = write!(text, " · event {}", short(id.as_bytes()));
    }
}

/// A decision by its kind and, in god mode only, its stored body: the typed panel of a body that
/// has one, or else the body's fields.
fn append_decision(
    text: &mut String,
    record: &PeriodRecord<'_>,
    digest: [u8; 32],
    god_mode: GodMode,
) {
    let decision = record
        .decisions
        .iter()
        .find(|decision| decision.digest == digest);
    let words = decision.map_or("a decision whose record was not read", |decision| {
        kind_words(decision.kind)
    });
    let _ = write!(text, "\n  decided by {words}");
    if god_mode == GodMode::Off {
        // A voted budget is a public record (ADR330 T6), so its rows open to everybody.
        if let Some(vote) = decision.and_then(super::county_budget_panel::panel) {
            text.push_str(&vote);
        }
        return;
    }
    let _ = write!(text, " · decision {}", short(digest));
    let Some(decision) = decision else {
        text.push_str("\n    The decision's body was not read.");
        return;
    };
    if let Some(panel) = decision_panel::panel(decision) {
        text.push_str(&panel);
        return;
    }
    match serde_json::from_slice::<Value>(&decision.body_json) {
        Ok(body) => append_fields(text, "", &body),
        Err(_) => text.push_str("\n    The decision's body is not JSON."),
    }
}

const fn kind_words(kind: DecisionKind) -> &'static str {
    match kind {
        DecisionKind::OrganizationMembership => "a household's own decision on its membership",
        DecisionKind::OrganizerCommitment => "an accepted organizer order",
        DecisionKind::OrganizerStandingWork => "standing work that no order of the period named",
        DecisionKind::CityPdDecision => "City PD's decision on whom to visit, watch or detain",
        DecisionKind::StateTreeDecision => "the State's decision on its next tree node",
        DecisionKind::ForceDecision => {
            "the state or federal force's decision on whom to watch or detain"
        }
        DecisionKind::LandlordDecision => "the landlord, on its tenants and its own books",
        DecisionKind::CountyBudgetVote => "the county's vote on its budget for the year",
        DecisionKind::CountyDebtDecision => "the county's decision on its order when short",
        DecisionKind::CountyElection => {
            "the households' votes in the county's election, seat by seat"
        }
        DecisionKind::CountyFiling => {
            "the incumbents' filing against the seats another organization holds"
        }
        DecisionKind::CountyRollCall => "the county body's vote on a bill, seat by seat",
        DecisionKind::CountyLaw => "a row of the county's law in its first period",
        DecisionKind::CountyMotionLapsed => {
            "a bill that lapsed without a roll call, its mover holding no seat"
        }
    }
}

/// Every field of a decision body, one line each, by its path in the body.
fn append_fields(text: &mut String, path: &str, value: &Value) {
    match value {
        Value::Object(fields) => {
            for (key, field) in fields {
                let inner = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                append_fields(text, &inner, field);
            }
        }
        Value::Array(items) => append_items(text, path, items),
        Value::String(word) => append_field(text, path, word),
        Value::Null => append_field(text, path, "none"),
        scalar => append_field(text, path, &scalar.to_string()),
    }
}

fn append_items(text: &mut String, path: &str, items: &[Value]) {
    if items.is_empty() {
        append_field(text, path, "none");
    } else if let Some(identity) = identity_hex(items) {
        append_field(text, path, &identity);
    } else {
        for (index, item) in items.iter().enumerate() {
            append_fields(text, &format!("{path}[{index}]"), item);
        }
    }
}

fn append_field(text: &mut String, path: &str, value: &str) {
    let _ = write!(text, "\n    {path} · {value}");
}

/// The hex of a 16-byte or 32-byte identity that the body holds as a list of bytes.
fn identity_hex(items: &[Value]) -> Option<String> {
    if !matches!(items.len(), 16 | 32) {
        return None;
    }
    let mut hex = String::with_capacity(items.len() * 2);
    for item in items {
        let byte = item.as_u64().and_then(|byte| u8::try_from(byte).ok())?;
        let _ = write!(hex, "{byte:02x}");
    }
    Some(hex)
}

/// One line of the list: the ordinal, the summary, and what the event wrote and cost. The code of its site is an
/// identity, so only god mode shows it.
fn line(event: &CausalEvent, names: &CampaignNames, god_mode: GodMode) -> String {
    let mut text = format!("#{} · {}", event.ordinal, summary(event, names, god_mode));
    if event.kind == EventKind::Act {
        if let Some(cell) = event.cell {
            if let (Some(row), Some(column)) = (cell.row_label(), cell.column_label()) {
                let _ = write!(text, " · {row} / {column}");
            }
        }
        if let (Some(site), GodMode::On) = (event.site, god_mode) {
            let _ = write!(text, " · site {site:x}");
        }
        if !event.writes.is_empty() {
            let _ = write!(text, " · wrote {}", written(event, god_mode));
        }
        let _ = write!(
            text,
            " · {} hours · {}",
            event.cost.hours,
            human_numbers::money(event.cost.money_micros)
        );
    }
    text
}

/// What an event wrote. A whole identity inside a name is a code, so only god mode shows it.
fn written(event: &CausalEvent, god_mode: GodMode) -> String {
    let is_code =
        |part: &&str| part.len() == 64 && part.bytes().all(|byte| byte.is_ascii_hexdigit());
    let names = event.writes.iter().map(|name| match god_mode {
        GodMode::On => name.clone(),
        GodMode::Off => {
            let parts: Vec<_> = name.split('/').filter(|part| !is_code(part)).collect();
            parts.join("/")
        }
    });
    names.collect::<Vec<_>>().join(", ")
}

/// The words a cause cites an event by: who acted, what the act was and to whom or what, or what
/// an outcome wrote.
fn summary(event: &CausalEvent, names: &CampaignNames, god_mode: GodMode) -> String {
    match event.kind {
        EventKind::Act => {
            let mut text = format!(
                "Act · {} · {}",
                event.actor.map_or_else(
                    || "no actor".into(),
                    |actor| actor_words(actor, names, god_mode)
                ),
                act_words(event, god_mode)
            );
            if let Some(target) = target_words(event, names, god_mode) {
                let _ = write!(text, " · {target}");
            }
            text
        }
        EventKind::Outcome if event.writes.is_empty() => "Outcome · wrote nothing named".into(),
        EventKind::Outcome if county_debt_words(event).is_some() => {
            format!("Outcome · {}", county_debt_words(event).unwrap_or_default())
        }
        EventKind::Outcome => format!("Outcome · wrote {}", written(event, god_mode)),
    }
}

/// The words of the county's public debt events (ADR362 R8), by what they wrote.
fn county_debt_words(event: &CausalEvent) -> Option<&'static str> {
    let wrote = |name: &str| event.writes.iter().any(|w| w == name);
    if wrote(COUNTY_DEBT_ORDER) {
        Some("the county chooses which claim it pays first when short")
    } else if wrote(COUNTY_DEBT_PAYMENT) {
        Some("the county pays in its order when short")
    } else if wrote(PUBLIC_DEBT_SKIP) {
        Some("the county skipped its debt service")
    } else if wrote(FORCE_UNPAID) {
        Some("City PD's force was paid less than it asked")
    } else {
        None
    }
}

/// An actor by the name its campaign knows it by, or by its id where the campaign names none. The owners of a workplace
/// that no company owns go by the workplace's name. A code is an identity, so only god mode shows one, here and in the
/// words of a target and an act.
fn actor_words(actor: EventActor, names: &CampaignNames, god_mode: GodMode) -> String {
    names.actor(actor).map_or_else(
        || match actor {
            EventActor::Organization(id) => format!("Organization {id}"),
            EventActor::Business(id) => match (names.site(id), god_mode) {
                (Some(name), _) => format!("The owners of {name}"),
                (None, GodMode::On) => format!("The owners of workplace {}", short(id)),
                (None, GodMode::Off) => "A business".into(),
            },
            EventActor::StateApparatus(id) => format!("State apparatus {id}"),
        },
        Into::into,
    )
}

/// To whom or what an act was done, or none for an act on the actor itself.
fn target_words(event: &CausalEvent, names: &CampaignNames, god_mode: GodMode) -> Option<String> {
    let code = |what: &str, id| match god_mode {
        GodMode::On => format!("{what} {}", short(id)),
        GodMode::Off => format!("a {what}"),
    };
    Some(match event.target? {
        EventTarget::Actor(actor) if Some(actor) == event.actor => return None,
        EventTarget::Actor(actor) => format!("to {}", actor_words(actor, names, god_mode)),
        EventTarget::Member {
            organization,
            member,
        } => format!(
            "to {} of {}",
            code("member", member),
            actor_words(EventActor::Organization(organization), names, god_mode)
        ),
        EventTarget::Households if event.site.is_some() => "to the households there".into(),
        EventTarget::Households => "to the county's households".into(),
        EventTarget::Workplace { site_id, unit_id } => format!(
            "at {}",
            names
                .workplace(site_id, unit_id)
                .map_or_else(|| code("workplace", site_id), Into::into)
        ),
    })
}

/// What an act was, by its practice or by what it wrote.
fn act_words(event: &CausalEvent, god_mode: GodMode) -> String {
    if event.writes.iter().any(|name| name == COUNTY_BUDGET_VOTED) {
        return "votes its budget for the year".into();
    }
    if let Some(words) = county_debt_words(event).or_else(|| employer_words(event)) {
        return words.into();
    }
    if let Some(words) = super::tenants::landlord_words(event) {
        return words;
    }
    match event.practice {
        Some(EventPractice::Practice(practice)) => practice.label().into(),
        Some(EventPractice::TreeNode(node)) => match (event.on_itself(), god_mode) {
            (true, GodMode::On) => format!("adopts tree node {}", short(node)),
            (false, GodMode::On) => format!("acts by tree node {}", short(node)),
            (true, GodMode::Off) => "adopts a line of doctrine".into(),
            (false, GodMode::Off) => "acts by a line of doctrine".into(),
        },
        None if is_visit(event) => "a visit".into(),
        None => "an act outside the grid".into(),
    }
}

/// What an employer's act did, by what it wrote, or none for any other act and for a cut of pay, which
/// is a practice of its own.
fn employer_words(event: &CausalEvent) -> Option<&'static str> {
    [
        (EMPLOYER_GAVE_WAY, "gives way to the strike"),
        (EMPLOYER_REFUSED, "refuses what the strike asks"),
        (EMPLOYER_RAISED_PAY, "raises pay"),
        (EMPLOYER_CLOSED_WORKPLACE, "closes the workplace"),
        (EMPLOYER_REOPENED_WORKPLACE, "opens the workplace again"),
        (EMPLOYER_BOUGHT_MACHINES, "orders machines"),
        (
            EMPLOYER_MECHANIZED,
            "chooses machines that need fewer hours",
        ),
    ]
    .into_iter()
    .find(|(write, _)| event.writes.iter().any(|name| name.starts_with(write)))
    .map(|(_, words)| words)
}

/// Whether an act is City PD's visit: a State act on a workplace that no tree node opened.
fn is_visit(event: &CausalEvent) -> bool {
    matches!(event.actor, Some(EventActor::StateApparatus(_)))
        && matches!(event.target, Some(EventTarget::Workplace { .. }))
        && event.practice.is_none()
}

/// The first four bytes of an identity, as the meeting reading names a member.
fn short(bytes: [u8; 32]) -> String {
    format!(
        "{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3]
    )
}

#[cfg(test)]
#[path = "event_page_tests.rs"]
mod tests;
