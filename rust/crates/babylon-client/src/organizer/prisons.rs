//! The jails and prisons (ADR450 to ADR452): who is held where, where an uprising stands, and the order that sends the
//! members' hours to the people held in one place or to their families.
//!
//! The reading and the period's news read one page of the organizer's snapshot, `PrisonsPage`. Who is held, the
//! officers and an uprising are public. How many are organized inside is not: the reading shows it in the full view
//! alone, and at the place where our own members work.
use super::campaign::Control;
#[cfg(test)]
use super::ui::ActionButton;
use super::ui::{self, DetailControls, OrganizerAction};
use super::{strike_fund, OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::navigation::{GodMode, Perspective};
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use babylon_persistence::runtime_session::{OrganizerView, PrisonRow, PrisonStanding, PrisonsPage};
use babylon_practice_contract::{
    OrganizerChoice, OrganizerPrisonHours, OrganizerPrisonNotice, OrganizerPrisonWork,
    OrganizerRefusal,
};
use bevy::prelude::*;
use std::cmp::Reverse;
use std::fmt::Write as _;

/// The title of the reading, and the label of the board's control that opens it.
pub(super) const TITLE: &str = "Jails and prisons";

/// The decision question the reading answers (UI-10).
pub(super) const QUESTION: &str =
    "Who is held, who stands with them, and where do our members' hours do the most?";

/// What the rules say, in the reader's words (ADR450, ADR451).
const HOW: &str = "Public money fills the jails: the police it pays take people in, more of them where more are out of work. The same money pays the officers. Where it falls short, the officers still at work can hold fewer people by force and deliver less of what everyone inside needs, and the people held do better standing together than serving time quietly. When the organized pass that point, they rise, often too few to hold what they take. Where our members give their hours, people inside have a line to the outside and wait until half are organized.\nHalf of the people held have to be organized to hold the place. To win, people outside must give more hours than the State needs to end it by force. Then the State settles: people go home until the officers can serve those who stay. Otherwise the State takes the place back, people die, and the organized are moved to other prisons, where they organize again.";

/// The page the client holds, where it is `period`'s.
pub(super) fn page_at(client: &OrganizerClient, period: u64) -> Option<&PrisonsPage> {
    client.prisons.as_ref().filter(|page| page.period == period)
}

/// Whether the board offers the reading: a page of the live view.
pub(super) fn has_entry(client: &OrganizerClient, session: &ObserverSession) -> bool {
    strike_fund::live_view(client, session).is_some()
        && page_at(client, session.viewed_tick).is_some()
}

/// Whether one of the reading's controls is shown now, or `None` for any other control: the board's control that opens
/// it, and, while it is open, the orders it drafts.
pub(super) fn control_visible(
    action: OrganizerAction,
    client: &OrganizerClient,
    session: &ObserverSession,
    open: OrganizerInspector,
) -> Option<bool> {
    match action {
        OrganizerAction::Inspect(OrganizerInspector::Prisons) => {
            Some(open.lists_boards() && has_entry(client, session))
        }
        OrganizerAction::Choose(OrganizerChoice::SendToPrison { .. })
            if open == OrganizerInspector::Prisons =>
        {
            Some(has_entry(client, session))
        }
        _ => None,
    }
}

/// Why the contract would refuse the order, as far as the view knows. `None` for every other practice.
pub(super) fn refusal(view: &OrganizerView, choice: OrganizerChoice) -> Option<OrganizerRefusal> {
    let OrganizerChoice::SendToPrison { work } = choice else {
        return None;
    };
    let Some(notice) = &view.prison_work else {
        return Some(OrganizerRefusal::PrisonWorkUnavailable);
    };
    match work {
        None => notice
            .work
            .is_none()
            .then_some(OrganizerRefusal::InvalidCommand),
        Some(_) => (!notice.has_members_to_send).then_some(OrganizerRefusal::NoMemberToName),
    }
}

/// The name of a jail or a prison: the campaign's, by its number.
pub(super) fn name(notice: Option<&OrganizerPrisonNotice>, prison: u16) -> String {
    notice
        .and_then(|notice| {
            notice
                .names
                .get(usize::from(prison).checked_sub(1)?)
                .cloned()
        })
        .unwrap_or_else(|| format!("Prison {prison}"))
}

fn count(value: u64) -> String {
    human_numbers::grouped(value.into())
}

fn people(value: u64) -> String {
    format!(
        "{} {}",
        count(value),
        if value == 1 { "person" } else { "people" }
    )
}

/// The people held for each officer at work, to one decimal.
fn for_each_officer(row: &PrisonRow) -> String {
    (u128::from(row.held) * 10)
        .checked_div(row.officers.into())
        .map_or_else(
            || "no officer at work".into(),
            |tenths| format!("{}.{} for each officer", tenths / 10, tenths % 10),
        )
}

/// The rows as the reading and its controls list them: an uprising or its end first, then the most people held for
/// each officer.
fn ordered(page: &PrisonsPage) -> Vec<&PrisonRow> {
    let mut rows: Vec<_> = page.prisons.iter().collect();
    rows.sort_by_key(|row| {
        let crowding = (u128::from(row.held) * 1_000)
            .checked_div(row.officers.into())
            .unwrap_or(u128::MAX);
        (
            row.standing != PrisonStanding::Risen,
            row.standing == PrisonStanding::Quiet,
            Reverse(crowding),
            row.prison,
        )
    });
    rows
}

/// What an uprising came to in the page's period, in a sentence: that it began, stands or ended. None where nothing
/// did. The reading holds its figures.
fn uprising(period: u64, row: &PrisonRow, place: &str) -> Option<String> {
    let began = row.since == period;
    match row.standing {
        PrisonStanding::Risen if began => {
            let holds = if row.organizing.members >= row.organizing.holds_from {
                "enough of them are organized to hold it"
            } else {
                "too few of them are organized to hold it"
            };
            Some(format!(
                "The people held at {place} have risen, and {holds}."
            ))
        }
        PrisonStanding::Risen => Some(format!(
            "The people held at {place} still hold it, and it takes more hours from people outside to win."
        )),
        PrisonStanding::Settled if began => Some(format!(
            "The State has settled with the people held at {place}, and {} went home.",
            people(row.freed)
        )),
        PrisonStanding::Retaken if began => Some(format!(
            "The State has taken {place} back by force and killed {}.",
            people(row.dead)
        )),
        _ => None,
    }
}

/// The most uprisings the period's news tells one by one; it counts the rest.
const TOLD: usize = 3;

/// The period's news from the jails and prisons: the place where our members work first, then the uprisings with the
/// most people, and a count of the rest. None where no uprising began, stands or ended in it.
pub(super) fn news(page: &PrisonsPage, notice: Option<&OrganizerPrisonNotice>) -> Option<String> {
    let ours = notice
        .and_then(|notice| notice.work)
        .map(|work| work.prison);
    let mut rows: Vec<_> = page
        .prisons
        .iter()
        .filter_map(|row| Some((row, uprising(page.period, row, &name(notice, row.prison))?)))
        .collect();
    rows.sort_by_key(|(row, _)| (Some(row.prison) != ours, Reverse(row.rose_with), row.prison));
    let mut lines: Vec<_> = rows
        .iter()
        .take(TOLD)
        .map(|(_, words)| words.clone())
        .collect();
    let rest = rows.get(TOLD..).unwrap_or_default();
    if !rest.is_empty() {
        let places = |standing| {
            rest.iter()
                .filter(|(row, _)| row.standing == standing)
                .count()
        };
        let dead: u64 = rest
            .iter()
            .filter(|(row, _)| row.standing == PrisonStanding::Retaken)
            .map(|(row, _)| row.dead)
            .sum();
        let groups: Vec<_> = [
            (
                places(PrisonStanding::Risen),
                "held by their people".to_owned(),
            ),
            (places(PrisonStanding::Settled), "settled".to_owned()),
            (
                places(PrisonStanding::Retaken),
                format!("taken back by force with {} killed", people(dead)),
            ),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, words)| format!("{count} {words}"))
        .collect();
        lines.push(format!("Elsewhere, {}.", groups.join(", ")));
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

fn place_lines(text: &mut String, row: &PrisonRow, name: &str, inside: bool) {
    let _ = write!(
        text,
        "\n{name} · {} held, {} · {} of {} posts filled",
        count(row.held),
        for_each_officer(row),
        count(row.officers),
        count(row.posts)
    );
    let came = if row.jail {
        format!("{} taken in", count(row.taken))
    } else {
        format!("{} came", count(row.arrived))
    };
    let _ = write!(text, " · {came}, {} went home", count(row.released));
    match row.standing {
        PrisonStanding::Quiet => {}
        PrisonStanding::Risen => {
            let _ = write!(
                text,
                "\n   Held by its people since period {}; {} rose",
                row.since,
                count(row.rose_with)
            );
        }
        PrisonStanding::Settled => {
            let _ = write!(
                text,
                "\n   Settled in period {}, and the searches stop while it holds",
                row.since
            );
        }
        PrisonStanding::Retaken => {
            let _ = write!(
                text,
                "\n   Taken back by the State in period {}, {} killed; those who lived went to other prisons",
                row.since,
                count(row.dead)
            );
        }
    }
    if row.force_hours > 0 {
        let _ = write!(
            text,
            "\n   Hours given by people outside · {}, against {} of force to end it",
            count(row.outside_hours),
            count(row.force_hours)
        );
    }
    if inside {
        let organizing = row.organizing;
        let rises = if organizing.rises_from == 0 {
            "with every post's work done, no number would rise".to_owned()
        } else {
            format!("they rise from {}", count(organizing.rises_from))
        };
        let _ = write!(
            text,
            "\n   Organized inside · {}; {rises}; half, to hold it, is {}\n   Families organized with them · {}",
            count(organizing.members),
            count(organizing.holds_from),
            count(organizing.families)
        );
        let given = row.study_hours.saturating_add(row.family_hours);
        if given > 0 {
            let _ = write!(
                text,
                "\n   Our members' hours there last period · {}",
                count(given)
            );
        }
    }
}

fn order_words(work: OrganizerPrisonWork, name: &str) -> String {
    match work.to {
        OrganizerPrisonHours::Study => format!("study with the people held at {name}"),
        OrganizerPrisonHours::Families => format!("the families of the people held at {name}"),
    }
}

/// The body of the reading.
pub(super) fn reading(
    client: &OrganizerClient,
    session: &ObserverSession,
    view_shown: Perspective,
    god_mode: GodMode,
) -> String {
    let Some(view) = strike_fund::live_view(client, session) else {
        return "The jails and prisons are read at the live period. Return Live to read them."
            .into();
    };
    let Some(page) = page_at(client, session.viewed_tick) else {
        return "This campaign's world holds no jail and no prison.".into();
    };
    let notice = view.prison_work.as_ref();
    let work = notice.and_then(|notice| notice.work);
    let full = god_mode == GodMode::On && view_shown == Perspective::FullObserver;
    let sum = |of: fn(&PrisonRow) -> u64| count(page.prisons.iter().map(of).sum());
    let mut text = format!(
        "{QUESTION}\n\nHELD IN PERIOD {}\n{} people in {} places · {} officers at work for {} posts",
        page.period,
        sum(|row| row.held),
        page.prisons.len(),
        sum(|row| row.officers),
        sum(|row| row.posts)
    );
    text.push_str("\n\nOUR MEMBERS' HOURS\n");
    text.push_str(&work.map_or_else(
        || "They go to their workplaces or to doors, not to a prison.".to_owned(),
        |work| {
            format!(
                "They go to {} until we change the order.",
                order_words(work, &name(notice, work.prison))
            )
        },
    ));
    text.push_str("\n\nEVERY PLACE, UPRISINGS FIRST, THEN THE MOST PEOPLE FOR EACH OFFICER");
    for row in ordered(page) {
        let ours = work.is_some_and(|work| work.prison == row.prison);
        place_lines(&mut text, row, &name(notice, row.prison), full || ours);
    }
    if !full {
        text.push_str(
            "\n\nHow many are organized inside is known only where our own members work.",
        );
    }
    let _ = write!(text, "\n\nHOW IT GOES\n{HOW}");
    text.push_str("\n\nOUR ORDERS\nAn order stands until we change it and takes no organizer's hours. Each one below is drafted for review; nothing is sent until the review.");
    text
}

/// The reading's controls: the order that calls the members back, then the two orders for each place.
fn controls(client: &OrganizerClient, session: &ObserverSession) -> Vec<Control> {
    let (Some(view), Some(page)) = (
        strike_fund::live_view(client, session),
        page_at(client, session.viewed_tick),
    ) else {
        return Vec::new();
    };
    let notice = view.prison_work.as_ref();
    let standing = notice.and_then(|notice| notice.work);
    let act = |label: String, choice| Control::act(label, choice, refusal(view, choice));
    let mut controls = Vec::new();
    if standing.is_some() {
        controls.push(act(
            "Bring the members back to their workplaces".into(),
            OrganizerChoice::SendToPrison { work: None },
        ));
    }
    for row in ordered(page) {
        controls.push(Control::line(name(notice, row.prison)));
        for (to, words) in [
            (OrganizerPrisonHours::Study, "Study with the people held"),
            (OrganizerPrisonHours::Families, "Work with their families"),
        ] {
            let work = OrganizerPrisonWork {
                prison: row.prison,
                to,
            };
            let label = if standing == Some(work) {
                format!("{words} · the order that stands")
            } else {
                words.to_owned()
            };
            controls.push(act(
                label,
                OrganizerChoice::SendToPrison { work: Some(work) },
            ));
        }
    }
    controls
}

/// The panel that holds the reading's controls.
#[derive(Component, Default)]
pub(super) struct PrisonRows {
    shown: Option<Vec<Control>>,
}

/// The panel of controls, empty until a view and a page are held.
pub(super) fn spawn_rows(body: &mut ChildSpawnerCommands) {
    body.spawn((
        ui::column(),
        DetailControls(OrganizerInspector::Prisons),
        PrisonRows::default(),
    ));
}

/// Lays each place's orders side by side under its name.
fn spawn_controls(commands: &mut Commands, panel: Entity, controls: Vec<Control>) {
    commands
        .entity(panel)
        .despawn_related::<Children>()
        .with_children(|panel| {
            let mut controls = controls.into_iter().peekable();
            while let Some(control) = controls.next() {
                let Some(choice) = control.choice else {
                    panel.spawn(ui::text(control.label, 15.0, theme::PAPER));
                    continue;
                };
                let mut orders = vec![(control.label, choice)];
                while let Some(Control {
                    label,
                    choice: Some(choice),
                    ..
                }) = controls.next_if(|next| next.choice.is_some())
                {
                    orders.push((label, choice));
                }
                panel.spawn(ui::row()).with_children(|row| {
                    for (label, choice) in orders {
                        ui::button(row, &label, OrganizerAction::Choose(choice));
                    }
                });
            }
        });
}

/// Rebuilds the controls when what they would say changes. Drafting an order changes the draft and not the page, so it
/// rebuilds nothing and the pressed control keeps focus.
pub(super) fn sync_rows(
    client: Res<OrganizerClient>,
    session: Res<ObserverSession>,
    mut panels: Query<(Entity, &mut PrisonRows)>,
    mut commands: Commands,
) {
    let shown = controls(&client, &session);
    for (panel, mut rows) in &mut panels {
        if rows.shown.as_ref() == Some(&shown) {
            continue;
        }
        rows.shown = Some(shown.clone());
        spawn_controls(&mut commands, panel, shown.clone());
    }
}

/// Registers the controls' rebuild.
pub(super) fn install(app: &mut App) {
    app.add_systems(Update, sync_rows.in_set(ObserverSet::Paint));
}

/// The orders the reading's controls hold, for a test to press.
#[cfg(test)]
pub(super) fn shown_acts(world: &mut World) -> Vec<OrganizerChoice> {
    let mut stack: Vec<Entity> = world
        .query_filtered::<Entity, With<PrisonRows>>()
        .iter(world)
        .collect();
    let mut acts = Vec::new();
    while let Some(entity) = stack.pop() {
        if let Some(ActionButton(OrganizerAction::Choose(choice))) =
            world.get::<ActionButton>(entity)
        {
            acts.push(*choice);
        }
        if let Some(children) = world.get::<Children>(entity) {
            stack.extend(children.iter());
        }
    }
    acts
}
