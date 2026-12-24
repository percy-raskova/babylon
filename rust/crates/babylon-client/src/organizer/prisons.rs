//! The jails and prisons (ADR450 to ADR452): who is held where, where an uprising stands, and the order that sends the
//! members' hours to the people held in one place or to their families.
//!
//! Two pages and the period's news read one page of the organizer's snapshot, `PrisonsPage`. The first says in a
//! sentence how things stand and shows the few places that need a decision; the second, behind a button, lists every
//! place. Who is held, the officers and an uprising are public. How many are organized inside is not, and neither is
//! how the people held stand against the guards: both pages show them in the full view alone, and at the place where
//! our own members work.
use super::campaign::Control;
use super::prison_tips::Told;
#[cfg(test)]
use super::ui::ActionButton;
use super::ui::{self, DetailControls, OrganizerAction};
use super::{strike_fund, OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::navigation::{GodMode, Navigation, Perspective};
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use babylon_kernel::opposition::{Pole, Reading, Share, Sides};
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

/// The title of the second page, and the label of the button that opens it.
pub(super) const ROLL_TITLE: &str = "Every jail and prison";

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
        OrganizerAction::Inspect(OrganizerInspector::PrisonRoll) => {
            Some(open == OrganizerInspector::Prisons && has_entry(client, session))
        }
        OrganizerAction::Choose(OrganizerChoice::SendToPrison { .. })
            if matches!(
                open,
                OrganizerInspector::Prisons | OrganizerInspector::PrisonRoll
            ) =>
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

/// The people held for each officer at work, in thousandths, to sort by.
fn crowding(row: &PrisonRow) -> u128 {
    (u128::from(row.held) * 1_000)
        .checked_div(row.officers.into())
        .unwrap_or(u128::MAX)
}

/// The rows as the reading and its controls list them: an uprising or its end first, then the most people held for
/// each officer.
fn ordered(page: &PrisonsPage) -> Vec<&PrisonRow> {
    let mut rows: Vec<_> = page.prisons.iter().collect();
    rows.sort_by_key(|row| {
        (
            row.standing != PrisonStanding::Risen,
            row.standing == PrisonStanding::Quiet,
            Reverse(crowding(row)),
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
/// most people, and a count of the rest. Empty where no uprising began, stands or ended in it.
pub(super) fn news(page: &PrisonsPage, notice: Option<&OrganizerPrisonNotice>) -> Vec<String> {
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
    lines
}

/// A share in whole parts of a hundred.
fn in_a_hundred(share: Share) -> String {
    let parts = share.part().checked_mul(100).map_or_else(
        || share.part() / (share.whole() / 100),
        |hundreds| hundreds / share.whole(),
    );
    if parts == 0 && share.part() > 0 {
        "under 1 in 100".into()
    } else {
        format!("{parts} in 100")
    }
}

/// Prisoners against guards over `places`: which side leads, and by how much (ADR361, ADR451 B8). None where nobody
/// is on either side.
fn against_guards(places: impl IntoIterator<Item = Sides>) -> Option<String> {
    let reading = Reading::of(places).ok()??;
    let side = match reading.leading() {
        Some(Pole::A) => "The guards lead",
        Some(Pole::B) => "The prisoners lead",
        None => return Some("Prisoners and guards are level".into()),
    };
    Some(format!("{side}, by {}", in_a_hundred(reading.balance())))
}

/// What the player's own members learn at the place where they work, and the full view everywhere.
fn inside(row: &PrisonRow) -> String {
    let organizing = row.organizing;
    let organized = count(organizing.members);
    let mut text = if row.standing == PrisonStanding::Risen {
        format!(
            "{organized} are organized, and it takes {} to hold it.",
            count(organizing.holds_from)
        )
    } else if organizing.rises_from == 0 {
        format!("{organized} are organized. The officers can hold everyone here by force, so no number would rise.")
    } else {
        format!(
            "{organized} are organized. They can rise from {} and hold it from {}.",
            count(organizing.rises_from),
            count(organizing.holds_from)
        )
    };
    let _ = write!(
        text,
        " {} families stand with them.",
        count(organizing.families)
    );
    if let Some(lead) = against_guards([row.sides()]) {
        let _ = write!(text, " {lead}.");
    }
    text
}

/// Where an uprising at the place stands or how the last one ended, in a line or two. None where there was none.
fn rising(row: &PrisonRow) -> Option<String> {
    match row.standing {
        PrisonStanding::Quiet => None,
        PrisonStanding::Risen => {
            let mut text = format!("Held by its people since period {}.", row.since);
            if row.force_hours > 0 {
                let _ = write!(
                    text,
                    " People outside gave {} hours, and it takes more than {} to win.",
                    count(row.outside_hours),
                    count(row.force_hours)
                );
            }
            Some(text)
        }
        PrisonStanding::Settled => Some(format!("Settled in period {}.", row.since)),
        PrisonStanding::Retaken => Some(format!(
            "Taken back by the State in period {}, {} killed.",
            row.since,
            count(row.dead)
        )),
    }
}

/// Which places a page lists.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Listed {
    /// The few that need a decision.
    Pressing,
    Every,
}

/// The most places the first page lists.
const PRESSING: usize = 4;

/// The rows a page lists: every one, or the place where our members work, then the uprisings that stand, then the
/// most people for each officer.
fn listed(page: &PrisonsPage, ours: Option<u16>, listed: Listed) -> Vec<&PrisonRow> {
    let mut rows = ordered(page);
    if listed == Listed::Pressing {
        rows.sort_by_key(|row| {
            (
                Some(row.prison) != ours,
                row.standing != PrisonStanding::Risen,
                Reverse(crowding(row)),
                row.prison,
            )
        });
        rows.truncate(PRESSING);
    }
    rows
}

/// How things stand in one sentence: the uprisings, then our members' work, then how many are held.
fn lead(page: &PrisonsPage, notice: Option<&OrganizerPrisonNotice>) -> String {
    let risen: Vec<_> = page
        .prisons
        .iter()
        .filter(|row| row.standing == PrisonStanding::Risen)
        .collect();
    match risen.as_slice() {
        [] => {}
        [row] => {
            return format!(
                "The people held at {} have risen and hold it.",
                name(notice, row.prison)
            )
        }
        rows => {
            return format!(
                "The people held in {} places have risen and hold them.",
                rows.len()
            )
        }
    }
    let work = notice.and_then(|notice| notice.work);
    work.map_or_else(
        || {
            "No jail or prison is held by its people, and none of our members works with them."
                .into()
        },
        |work| {
            format!(
                "Our members work with {}.",
                order_words(work, &name(notice, work.prison))
            )
        },
    )
}

fn order_words(work: OrganizerPrisonWork, name: &str) -> String {
    match work.to {
        OrganizerPrisonHours::Study => format!("the people held at {name}"),
        OrganizerPrisonHours::Families => format!("the families of the people held at {name}"),
    }
}

const PAST: &str = "The jails and prisons are read at the live period. Return Live to read them.";
const NONE_HELD: &str = "This campaign's world holds no jail and no prison.";

/// The words over the first page: how things stand, and how many are held. What the rules are is told by its box.
pub(super) fn reading(client: &OrganizerClient, session: &ObserverSession) -> String {
    let Some(view) = strike_fund::live_view(client, session) else {
        return PAST.into();
    };
    let Some(page) = page_at(client, session.viewed_tick) else {
        return NONE_HELD.into();
    };
    let sum = |of: fn(&PrisonRow) -> u64| count(page.prisons.iter().map(of).sum());
    format!(
        "{}\n\n{} people are held in {} places. {} officers are at work, for {} posts.",
        lead(page, view.prison_work.as_ref()),
        sum(|row| row.held),
        page.prisons.len(),
        sum(|row| row.officers),
        sum(|row| row.posts)
    )
}

/// The words over the second page: the order of its list, and in the full view how the prisoners stand against the
/// guards over every place.
pub(super) fn roll(
    client: &OrganizerClient,
    session: &ObserverSession,
    view_shown: Perspective,
    god_mode: GodMode,
) -> String {
    if strike_fund::live_view(client, session).is_none() {
        return PAST.into();
    }
    let Some(page) = page_at(client, session.viewed_tick) else {
        return NONE_HELD.into();
    };
    let mut text =
        "Uprisings come first, then the places with the most people for each officer.".to_owned();
    if full_view(view_shown, god_mode) {
        let sides = || page.prisons.iter().map(PrisonRow::sides);
        if let (Some(lead), Ok(Some(reading))) = (against_guards(sides()), Reading::of(sides())) {
            let _ = write!(
                text,
                "\n\nPrisoners against guards, over every place: {lead}. The gap is {}.",
                in_a_hundred(reading.gap())
            );
        }
    }
    text
}

fn full_view(view_shown: Perspective, god_mode: GodMode) -> bool {
    god_mode == GodMode::On && view_shown == Perspective::FullObserver
}

/// One piece of a page's list, from the top down.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Piece {
    /// A place's name.
    Place(String),
    /// A line about it.
    Words(String),
    /// Orders side by side.
    Orders(Vec<(String, OrganizerChoice)>),
}

/// What is said of one place under its name.
fn place_words(row: &PrisonRow, inside_known: bool, shown: Listed) -> Vec<String> {
    let mut held = format!("{} held, {}.", count(row.held), for_each_officer(row));
    if shown == Listed::Every {
        let came = if row.jail { row.taken } else { row.arrived };
        let _ = write!(
            held,
            " {} of {} posts are filled. {} came in and {} went home.",
            count(row.officers),
            count(row.posts),
            count(came),
            count(row.released)
        );
    }
    let mut words: Vec<_> = rising(row).into_iter().collect();
    words.push(held);
    if inside_known {
        words.push(inside(row));
        let given = row.study_hours.saturating_add(row.family_hours);
        if given > 0 {
            words.push(format!(
                "Our members gave {} hours there last period.",
                count(given)
            ));
        }
    }
    words
}

/// A page's list: the order that calls the members back, then each place with what is known of it and its two orders.
fn pieces(
    client: &OrganizerClient,
    session: &ObserverSession,
    shown: Listed,
    full: bool,
) -> Vec<Piece> {
    let (Some(view), Some(page)) = (
        strike_fund::live_view(client, session),
        page_at(client, session.viewed_tick),
    ) else {
        return Vec::new();
    };
    let notice = view.prison_work.as_ref();
    let standing = notice.and_then(|notice| notice.work);
    let order = |label: String, choice| {
        (
            Control::act(label, choice, refusal(view, choice)).label,
            choice,
        )
    };
    let mut pieces = Vec::new();
    if standing.is_some() {
        pieces.push(Piece::Orders(vec![order(
            "Bring our members back".into(),
            OrganizerChoice::SendToPrison { work: None },
        )]));
    }
    let ours = standing.map(|work| work.prison);
    for row in listed(page, ours, shown) {
        pieces.push(Piece::Place(name(notice, row.prison)));
        pieces.extend(
            place_words(row, full || ours == Some(row.prison), shown)
                .into_iter()
                .map(Piece::Words),
        );
        let orders = [
            (OrganizerPrisonHours::Study, "Study with the people held"),
            (OrganizerPrisonHours::Families, "Work with their families"),
        ]
        .map(|(to, words)| {
            let work = OrganizerPrisonWork {
                prison: row.prison,
                to,
            };
            let label = if standing == Some(work) {
                format!("{words} · our members do this now")
            } else {
                words.to_owned()
            };
            order(label, OrganizerChoice::SendToPrison { work: Some(work) })
        });
        pieces.push(Piece::Orders(orders.into()));
    }
    pieces
}

/// The list of one of the two pages.
#[derive(Component)]
pub(super) struct PrisonRows {
    page: Listed,
    shown: Option<Vec<Piece>>,
}

/// The two pages' lists, empty until a view and a page are held, and under the first the way to the second and to the
/// rules.
pub(super) fn spawn_rows(body: &mut ChildSpawnerCommands) {
    for (inspector, page) in [
        (OrganizerInspector::Prisons, Listed::Pressing),
        (OrganizerInspector::PrisonRoll, Listed::Every),
    ] {
        body.spawn((
            ui::column(),
            DetailControls(inspector),
            PrisonRows { page, shown: None },
        ));
    }
    body.spawn((ui::column(), DetailControls(OrganizerInspector::Prisons)))
        .with_children(|foot| {
            foot.spawn(ui::row()).with_children(|row| {
                ui::button(
                    row,
                    ROLL_TITLE,
                    OrganizerAction::Inspect(OrganizerInspector::PrisonRoll),
                );
            });
            foot.spawn(ui::row()).with_children(|row| {
                for told in Told::ALL {
                    row.spawn((ui::text(told.heading(), 14.0, theme::YELLOW), told.anchor()));
                }
            });
        });
}

fn spawn_pieces(commands: &mut Commands, panel: Entity, pieces: &[Piece]) {
    commands
        .entity(panel)
        .despawn_related::<Children>()
        .with_children(|panel| {
            for piece in pieces {
                match piece {
                    Piece::Place(name) => {
                        panel
                            .spawn(ui::text(name, 18.0, theme::PAPER))
                            .insert(ObserverFontRole::Display);
                    }
                    Piece::Words(words) => {
                        panel.spawn(ui::text(words, 14.0, theme::PAPER));
                    }
                    Piece::Orders(orders) => {
                        panel.spawn(ui::row()).with_children(|row| {
                            for (label, choice) in orders {
                                ui::button(row, label, OrganizerAction::Choose(*choice));
                            }
                        });
                    }
                }
            }
        });
}

/// Rebuilds a list when what it would say changes. Drafting an order changes the draft and not the page, so it
/// rebuilds nothing and the pressed control keeps focus.
pub(super) fn sync_rows(
    client: Res<OrganizerClient>,
    session: Res<ObserverSession>,
    position: Navigation,
    mut panels: Query<(Entity, &mut PrisonRows)>,
    mut commands: Commands,
) {
    let full = full_view(position.perspective(), position.god_mode());
    for (panel, mut rows) in &mut panels {
        let shown = pieces(&client, &session, rows.page, full);
        if rows.shown.as_ref() == Some(&shown) {
            continue;
        }
        spawn_pieces(&mut commands, panel, &shown);
        rows.shown = Some(shown);
    }
}

/// Registers the lists' rebuild.
pub(super) fn install(app: &mut App) {
    app.add_systems(Update, sync_rows.in_set(ObserverSet::Paint));
}

/// The words of one page's list, a line each, and the orders it holds, for a test to read and press.
#[cfg(test)]
pub(super) fn shown(world: &mut World, every: bool) -> (Vec<String>, Vec<OrganizerChoice>) {
    let mut stack: Vec<Entity> = world
        .query::<(Entity, &PrisonRows)>()
        .iter(world)
        .filter(|(_, rows)| (rows.page == Listed::Every) == every)
        .map(|(entity, _)| entity)
        .collect();
    let mut words = Vec::new();
    let mut acts = Vec::new();
    while let Some(entity) = stack.pop() {
        if let Some(ActionButton(OrganizerAction::Choose(choice))) =
            world.get::<ActionButton>(entity)
        {
            acts.push(*choice);
        }
        if let Some(text) = world.get::<Text>(entity) {
            words.push(text.0.clone());
        }
        if let Some(children) = world.get::<Children>(entity) {
            stack.extend(children.iter().rev());
        }
    }
    (words, acts)
}
