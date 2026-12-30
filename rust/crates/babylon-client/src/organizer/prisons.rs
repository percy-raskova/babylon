//! The jails and prisons (ADR450 to ADR452): who is held where, where an uprising stands, and the order that sends the
//! members' hours to the people held in one place or to their families.
//!
//! Two boards of cards and the period's news read one page of the organizer's snapshot, `PrisonsPage`. The first says in
//! a sentence how things stand and lays a card for each of the few places that need a decision; the second, behind a
//! button, lays one for every place. Who is held, the officers and an uprising are public. How many are organized
//! inside is not, and neither is how the people held stand against the guards: both boards show them in the full view
//! alone, and at the place where our own members work.
use super::rule_boxes::{self, Rules};
use super::sheets::{self, Ink, Sheet, FOUR_IN_A_ROW};
#[cfg(test)]
use super::ui::ActionButton;
use super::ui::{self, DetailControls, OrganizerAction};
use super::{presentation, strike_fund, OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::navigation::{GodMode, Navigation, Perspective};
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use crate::tooltip;
use babylon_interface::kit::{TooltipBodyRequested, TooltipSystems};
use babylon_interface::theme::{CardStock, Glyph, InterfaceFonts, Theme};
use babylon_kernel::opposition::{Pole, Reading, Share, Sides};
use babylon_persistence::runtime_session::{OrganizerView, PrisonRow, PrisonStanding, PrisonsPage};
use babylon_practice_contract::{
    OrganizerChoice, OrganizerMemberHours, OrganizerPrisonHours, OrganizerPrisonNotice,
    OrganizerPrisonWork, OrganizerRefusal,
};
use bevy::prelude::*;
use std::cmp::Reverse;
use std::fmt::Write as _;

/// The title of the reading, and the label of the board's control that opens it.
pub(super) const TITLE: &str = "Jails and prisons";

/// The title of the second page, and the label of the button that opens it.
pub(super) const ROLL_TITLE: &str = "Every jail and prison";

/// The decision question the board answers (UI-10).
pub(super) const QUESTION: &str =
    "Who is held, who stands with them, and where do our members' hours do the most?";

const RULE: &str = "prisons/rule/";

/// What the rules say, each in a box over its heading (ADR450, ADR451).
const RULES: &Rules = &[
    (
        "Why people rise",
        &[
            "Public money pays for the police who take people in and for the officers who hold them.",
            "Where it falls short, fewer officers hold the same people and deliver less of what they need.",
            "People rise once standing together carries more of them through than serving time quietly.",
        ],
    ),
    (
        "How an uprising ends",
        &[
            "Half of the people held have to be organized to hold the place.",
            "To win, people outside must give more hours than the State needs to end it by force. Then the State settles, and people go home.",
            "Otherwise the State takes it back and people die. The organized who live are moved to other prisons and organize again.",
        ],
    ),
    (
        "What our hours do",
        &[
            "Study organizes people inside. Work with families brings the hours outside that an uprising needs to win.",
            "Officers break organizing up, so it grows fastest where the most people are held for each officer.",
            "Where our members work, people have a line to the outside and wait until half are organized.",
            "An order stands until we change it. How many are organized is known only where our members work.",
        ],
    ),
    (
        "Prisoners against guards",
        &[
            "On one side stand the people held who are organized. On the other stands the most who could be with the guards still on top.",
            "Where the prisoners lead, they can rise, or can hold what they took.",
            "The gap adds up how far apart the two sides are at every place. It is only measured: the rules read each place by itself.",
        ],
    ),
];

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

/// The line on the review of an order for the members' hours that names the order it ends, since the hours go one way
/// at a time. Empty where it ends none.
pub(super) fn order_ended(view: &OrganizerView, choice: OrganizerChoice) -> String {
    let (to, to_prison) = match choice {
        OrganizerChoice::SendMembers { to } => (Some(to), None),
        OrganizerChoice::SendToPrison { work: Some(work) } => (None, Some(work)),
        // Bringing them back says already which order it ends.
        _ => return String::new(),
    };
    let notice = view.prison_work.as_ref();
    let ended = if let Some(work) = notice.and_then(|notice| notice.work) {
        (to_prison != Some(work)).then(|| match work.to {
            OrganizerPrisonHours::Study => {
                format!("with the people held at {}", name(notice, work.prison))
            }
            OrganizerPrisonHours::Families => {
                format!(
                    "with the families of the people held at {}",
                    name(notice, work.prison)
                )
            }
        })
    } else {
        let tending = view.common_land.is_some_and(|land| land.ordered);
        let striking = view.strike_help.as_ref().and_then(|help| help.sent_to);
        if tending {
            (to != Some(OrganizerMemberHours::CommonLand)).then(|| "on common land".into())
        } else if view.care.is_some_and(|care| care.ordered) {
            (to != Some(OrganizerMemberHours::Care))
                .then(|| "for people who go without care".into())
        } else {
            striking
                .filter(|place| to != Some(OrganizerMemberHours::Strike(*place)))
                .map(|place| {
                    format!(
                        "for the strike at {}",
                        super::strike_sites::place_name(view, place)
                    )
                })
        }
    };
    ended.map_or_else(String::new, |work| {
        format!("\nThis order ends their work {work}")
    })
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
fn inside(row: &PrisonRow) -> Vec<(Glyph, String)> {
    let organizing = row.organizing;
    let organized = count(organizing.members);
    let members = if row.standing == PrisonStanding::Risen {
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
    let mut lines = vec![(Glyph::Barricade, members)];
    if let Some(lead) = against_guards([row.sides()]) {
        lines.push((Glyph::Eye, format!("{lead}.")));
    }
    lines.push((
        Glyph::House,
        format!("{} families stand with them.", count(organizing.families)),
    ));
    lines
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

/// The figures under the first board: how many are held, and by how many officers. Its sentence and cards stand above.
pub(super) fn reading(client: &OrganizerClient, session: &ObserverSession) -> String {
    if strike_fund::live_view(client, session).is_none() {
        return PAST.into();
    }
    let Some(page) = page_at(client, session.viewed_tick) else {
        return NONE_HELD.into();
    };
    let sum = |of: fn(&PrisonRow) -> u64| count(page.prisons.iter().map(of).sum());
    format!(
        "{} people are held in {} places. {} officers are at work, for {} posts.",
        sum(|row| row.held),
        page.prisons.len(),
        sum(|row| row.officers),
        sum(|row| row.posts)
    )
}

/// The words under the second board: the order of its cards, and in the full view how the prisoners stand against the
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

/// What a board shows.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Shown {
    lead: String,
    cards: Vec<Sheet>,
}

/// What the boards read of the live period.
struct Prisons<'a> {
    view: &'a OrganizerView,
    page: &'a PrisonsPage,
    notice: Option<&'a OrganizerPrisonNotice>,
    /// The order that stands.
    work: Option<OrganizerPrisonWork>,
    /// Whether the full view shows, where nothing is withheld.
    full: bool,
}

impl Prisons<'_> {
    /// Puts the order under the card, or on the card why it would be refused.
    fn offer(&self, card: &mut Sheet, label: &str, work: Option<OrganizerPrisonWork>) {
        let choice = OrganizerChoice::SendToPrison { work };
        let Some(refusal) = refusal(self.view, choice) else {
            card.acts
                .push((label.into(), OrganizerAction::Choose(choice)));
            return;
        };
        let why = (Glyph::Lock, presentation::refusal(refusal).into());
        if !card.lines.contains(&why) {
            card.lines.push(why);
        }
    }

    /// One place: what is known of it, and the orders that send our members there or call them back.
    fn card(&self, row: &PrisonRow, listed: Listed) -> Sheet {
        let ours = self
            .work
            .filter(|work| work.prison == row.prison)
            .map(|work| work.to);
        let mut card = Sheet::named(CardStock::Form, name(self.notice, row.prison));
        if ours.is_some() || row.standing == PrisonStanding::Risen {
            card.ink = Ink::Red;
        }
        card.lines
            .extend(rising(row).map(|words| (Glyph::Flag, words)));
        card.lines.push((
            Glyph::Cell,
            format!("{} held, {}.", count(row.held), for_each_officer(row)),
        ));
        if listed == Listed::Every {
            card.lines.extend(moves(row));
        }
        if self.full || ours.is_some() {
            card.lines.extend(inside(row));
        }
        card.lines
            .extend(ours.map(|to| (Glyph::Escort, given(row, to))));
        for (to, words) in [
            (OrganizerPrisonHours::Study, "Study inside"),
            (OrganizerPrisonHours::Families, "Work with families"),
        ] {
            if ours != Some(to) {
                let prison = row.prison;
                self.offer(&mut card, words, Some(OrganizerPrisonWork { prison, to }));
            }
        }
        if ours.is_some() {
            self.offer(&mut card, "Bring them back", None);
        }
        card
    }

    fn shown(&self, which: Listed) -> Shown {
        Shown {
            lead: lead(self.page, self.notice),
            cards: listed(self.page, self.work.map(|work| work.prison), which)
                .into_iter()
                .map(|row| self.card(row, which))
                .collect(),
        }
    }
}

/// Who works at the place, and who came and went in the period.
fn moves(row: &PrisonRow) -> [(Glyph, String); 2] {
    let came = if row.jail { row.taken } else { row.arrived };
    [
        (
            Glyph::Shield,
            format!(
                "{} of {} officers' posts are filled.",
                count(row.officers),
                count(row.posts)
            ),
        ),
        (
            Glyph::Door,
            format!(
                "{} came in and {} went home.",
                count(came),
                count(row.released)
            ),
        ),
    ]
}

/// What our members do at the place, and the hours they gave in the period.
fn given(row: &PrisonRow, to: OrganizerPrisonHours) -> String {
    let with = match to {
        OrganizerPrisonHours::Study => "study with the people held",
        OrganizerPrisonHours::Families => "work with their families",
    };
    match row.study_hours.saturating_add(row.family_hours) {
        0 => format!("Our members {with}."),
        hours => format!(
            "Our members {with}. They gave {} hours last period.",
            count(hours)
        ),
    }
}

/// What a board shows of the live period, or `None` where the world holds no prison.
fn shown_of(
    client: &OrganizerClient,
    session: &ObserverSession,
    listed: Listed,
    full: bool,
) -> Option<Shown> {
    let view = strike_fund::live_view(client, session)?;
    let page = page_at(client, session.viewed_tick)?;
    let notice = view.prison_work.as_ref();
    let prisons = Prisons {
        view,
        page,
        notice,
        work: notice.and_then(|notice| notice.work),
        full,
    };
    Some(prisons.shown(listed))
}

/// One of the two boards, laid again when what it shows changes. Drafting an order changes the draft and not the page,
/// so it lays nothing again and the pressed control keeps focus.
#[derive(Component)]
pub(super) struct Head {
    listed: Listed,
    laid: Option<Shown>,
}

/// Spawns the two boards above the reading, empty, once.
pub(super) fn spawn(body: &mut ChildSpawnerCommands) {
    for (inspector, listed) in [
        (OrganizerInspector::Prisons, Listed::Pressing),
        (OrganizerInspector::PrisonRoll, Listed::Every),
    ] {
        body.spawn((
            ui::column(),
            DetailControls(inspector),
            Head { listed, laid: None },
        ));
    }
}

fn lay(
    position: Navigation,
    (client, session): (Res<OrganizerClient>, Res<ObserverSession>),
    mut heads: Query<(Entity, &mut Head)>,
    mut commands: Commands,
) {
    let full = full_view(position.perspective(), position.god_mode());
    for (entity, mut head) in &mut heads {
        let shown = shown_of(&client, &session, head.listed, full);
        if head.laid == shown {
            continue;
        }
        let listed = head.listed;
        commands
            .entity(entity)
            .despawn_related::<Children>()
            .with_children(|board| {
                if let Some(shown) = &shown {
                    lay_board(board, listed, shown);
                }
            });
        head.laid = shown;
    }
}

fn lay_board(board: &mut ChildSpawnerCommands, listed: Listed, shown: &Shown) {
    if listed == Listed::Pressing {
        board.spawn(ui::text(QUESTION, 14.0, theme::GRAY));
        board
            .spawn(ui::text(&shown.lead, 25.0, theme::PAPER))
            .insert(ObserverFontRole::Display);
        rule_boxes::headings(board, RULE, RULES);
    }
    sheets::lay(board, FOUR_IN_A_ROW, &shown.cards);
    if listed == Listed::Pressing {
        board.spawn(ui::row()).with_children(|row| {
            ui::button(
                row,
                ROLL_TITLE,
                OrganizerAction::Inspect(OrganizerInspector::PrisonRoll),
            );
        });
    }
}

fn fill_bodies(
    mut commands: Commands,
    mut requests: MessageReader<TooltipBodyRequested>,
    theme: Res<Theme>,
    fonts: Res<InterfaceFonts>,
) {
    for request in requests.read() {
        if let Some(composed) = rule_boxes::told(&request.key, RULE, RULES) {
            tooltip::spawn_body(&mut commands, *theme, &fonts, request.body, &composed);
        }
    }
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Update, lay.in_set(ObserverSet::Paint));
}

/// Fills the boxes over the rules' headings, where the client shows any.
pub(super) fn install_tips(app: &mut App) {
    tooltip::install(app);
    app.add_systems(Update, fill_bodies.after(TooltipSystems::Step));
}

/// The words of one board, a line each, and the orders it holds, for a test to read and press.
#[cfg(test)]
pub(super) fn shown(world: &mut World, every: bool) -> (Vec<String>, Vec<OrganizerChoice>) {
    let mut stack: Vec<Entity> = world
        .query::<(Entity, &Head)>()
        .iter(world)
        .filter(|(_, head)| (head.listed == Listed::Every) == every)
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
