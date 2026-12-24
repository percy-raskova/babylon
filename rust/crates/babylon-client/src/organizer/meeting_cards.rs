//! The next meeting as cards: one sentence that says how much waits on the organizer's answer, a card for each act
//! and each detention the meeting takes up, with its two answers under it, and a membership card for each member the
//! notice names. The rules stand in boxes over their headings, and what an answer costs stands in one line. How the
//! answers add up stays in the reading below, because it changes with the draft and the cards don't.

use super::meeting;
use super::rule_boxes::{self, Rules};
use super::ui::{self, DetailControls, OrganizerAction};
use super::{board, detention, membership, OrganizerClient, OrganizerInspector};
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::human_numbers;
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use crate::tooltip;
use babylon_interface::kit::card_table as lay_out;
use babylon_interface::kit::{TooltipBodyRequested, TooltipSystems};
use babylon_interface::theme::{
    CardStock, ColorToken, Glyph, InterfaceFonts, PrintedStock, SheetLight, Theme,
};
use babylon_persistence::runtime_session::{MeetingChoice, OrganizationMemberId, OrganizerView};
use babylon_practice_contract::{
    DetentionAnswer, OrganizerDetentionNotice, OrganizerMeetingNotice,
};
use bevy::prelude::*;
use std::collections::BTreeSet;

/// The width of a card: four stand in a row.
const WIDTH: f32 = 229.0;

const RULE: &str = "meeting/rule/";

/// The rules of the meeting, each in a box over its heading.
const RULES: &Rules = &[
    (
        "Struggle",
        &[
            "The meeting takes the act up with the member, and it adds no slide.",
            "It costs organizer-hours, and the meeting struggles while they last. An item past the hours slides.",
            "The hours really free are known when the period resolves.",
        ],
    ),
    (
        "Let slide",
        &[
            "It costs nothing now, and it adds one slide to the member's record.",
            "An item you don't answer slides.",
        ],
    ),
    (
        "How your answers count",
        &[
            "They go with the next ruling you review and confirm.",
            "With no accepted ruling, every item slides and every detention is absorbed.",
        ],
    ),
    (
        "Who our members are",
        &[
            "A member is a whole household group, or a few households who joined at one workplace, one worker each.",
            "Those at work have a card here. A whole group has one when it has slides, an act to answer or a detention.",
        ],
    ),
];

/// One card: its paper, its head, its lines and the answers under it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Card {
    stock: CardStock,
    name: String,
    lines: Vec<(Glyph, String)>,
    answers: Vec<(&'static str, OrganizerAction)>,
}

/// What the board shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Shown {
    lead: String,
    cost: String,
    waiting: Vec<Card>,
    people: Vec<Card>,
}

#[cfg(test)]
impl Shown {
    /// Every word of the board, a card to a line.
    pub(super) fn words(&self) -> String {
        let mut words = vec![self.lead.clone(), self.cost.clone()];
        words.extend(self.waiting.iter().chain(&self.people).map(|card| {
            let lines: Vec<_> = card.lines.iter().map(|(_, line)| line.as_str()).collect();
            format!("{}: {}", card.name, lines.join(" "))
        }));
        words.join("\n")
    }
}

/// The meeting in one sentence: how much of it waits on an answer.
fn lead(client: &OrganizerClient, view: &OrganizerView, notice: &OrganizerMeetingNotice) -> String {
    let meets = view
        .period
        .checked_add(1)
        .map_or_else(|| "the next period".into(), |next| format!("period {next}"));
    let waiting = notice.items.len() + meeting::answerable(notice).count();
    match waiting {
        0 => format!("Nothing needs your answer at the meeting of {meets}."),
        _ if client.commitment.is_some() => {
            format!("Your answers are given. They stand until the meeting of {meets}.")
        }
        1 => format!("One thing needs your answer before the meeting of {meets}."),
        _ => format!("{waiting} things need your answer before the meeting of {meets}."),
    }
}

fn cost(notice: &OrganizerMeetingNotice) -> String {
    format!(
        "{} To struggle over one act takes {} of our organizer's {} hours a period. At {} slides, the meeting names split pressure on a member.",
        membership::strength(notice),
        notice.struggle_hours_per_item,
        notice.hours_available,
        notice.split_threshold
    )
}

/// The acts and then the detentions the next meeting takes up.
fn waiting(view: &OrganizerView, notice: &OrganizerMeetingNotice) -> Vec<Card> {
    let acts = notice.items.iter().map(|item| Card {
        stock: CardStock::Index,
        name: meeting::kind_words(item.kind).into(),
        lines: vec![
            (Glyph::People, item.member.party_name()),
            (
                Glyph::Lens,
                format!("The evidence is from period {}.", view.period),
            ),
        ],
        answers: [MeetingChoice::Struggle, MeetingChoice::LetSlide]
            .map(|choice| {
                (
                    meeting::label(choice),
                    OrganizerAction::MeetingAnswer(item.id, choice),
                )
            })
            .to_vec(),
    });
    let taken = meeting::unanswered(notice).map(taken_card);
    acts.chain(taken).collect()
}

fn taken_card(taken: &OrganizerDetentionNotice) -> Card {
    let (support, answers) = if taken.no_support.is_some() {
        (detention::NO_SUPPORT.into(), Vec::new())
    } else {
        (
            format!(
                "Support costs {} and frees them one period sooner.",
                human_numbers::money(taken.support_micros)
            ),
            [DetentionAnswer::PaySupport, DetentionAnswer::Absorb]
                .map(|answer| {
                    (
                        meeting::support_label(answer),
                        OrganizerAction::DetentionAnswer(taken.member, answer),
                    )
                })
                .to_vec(),
        )
    };
    Card {
        stock: CardStock::Form,
        name: taken.member.party_name(),
        lines: vec![
            (
                Glyph::Cell,
                format!(
                    "Taken in period {}, and free again in period {}.",
                    taken.from_period, taken.release_period
                ),
            ),
            (Glyph::Coin, support),
        ],
        answers,
    }
}

/// A membership card for each member the notice names: those at work in the order they joined, then the whole groups
/// it names for a slide or a detention.
fn people(view: &OrganizerView, notice: &OrganizerMeetingNotice) -> Vec<Card> {
    let at_work = membership::by_joining(notice);
    let slices: BTreeSet<OrganizationMemberId> = at_work.iter().map(|row| row.member).collect();
    let whole: BTreeSet<OrganizationMemberId> = notice
        .slides
        .iter()
        .map(|row| row.member)
        .chain(notice.items.iter().map(|item| item.member))
        .chain(notice.detentions.iter().map(|taken| taken.member))
        .filter(|member| !slices.contains(member))
        .collect();
    let mut cards: Vec<Card> = at_work
        .into_iter()
        .map(|row| {
            let mut lines = Vec::new();
            if let Some(more) = membership::brought(row) {
                lines.push((Glyph::People, more));
            }
            let place = super::organize_sites::workplace_name(view, membership::workplace(row));
            let trade = place
                .split_once(": ")
                .map_or(place.as_str(), |(_, rest)| rest);
            lines.push((Glyph::Factory, format!("Works at {trade}.")));
            lines.push((
                Glyph::Flag,
                format!("With us since period {}.", row.joined_period),
            ));
            person(row.member, lines, view, notice)
        })
        .collect();
    cards.extend(whole.into_iter().map(|member| {
        let lines = vec![(Glyph::House, "A whole household group.".into())];
        person(member, lines, view, notice)
    }));
    cards
}

/// A member's card: what they are, then the slides on their record and where City PD has them.
fn person(
    member: OrganizationMemberId,
    mut lines: Vec<(Glyph, String)>,
    view: &OrganizerView,
    notice: &OrganizerMeetingNotice,
) -> Card {
    if let Some(row) = notice.slides.iter().find(|row| row.member == member) {
        lines.push((
            Glyph::Scroll,
            format!("{} of {} slides.", row.slides, notice.split_threshold),
        ));
    }
    if notice
        .detentions
        .iter()
        .any(|taken| taken.member == member && taken.held && taken.from_period <= view.period)
    {
        lines.push((Glyph::Cell, "Held now.".into()));
    }
    Card {
        stock: CardStock::Ticket,
        name: member.party_name(),
        lines,
        answers: Vec::new(),
    }
}

/// What the board shows of the live period, or `None` where no meeting is held or it is read in the past.
pub(super) fn shown(client: &OrganizerClient, session: &ObserverSession) -> Option<Shown> {
    let notice = meeting::notice(client, session)?;
    let view = client.view.as_ref()?;
    Some(Shown {
        lead: lead(client, view, notice),
        cost: cost(notice),
        waiting: waiting(view, notice),
        people: people(view, notice),
    })
}

/// The board, laid again when what it shows changes. An answer changes the draft and not the notice, so it lays
/// nothing again and the pressed control keeps focus.
#[derive(Component, Default)]
pub(super) struct Head {
    laid: Option<Shown>,
}

/// Spawns the empty board above the reading, once.
pub(super) fn spawn(body: &mut ChildSpawnerCommands) {
    body.spawn((
        ui::column(),
        DetailControls(OrganizerInspector::Meeting),
        Head::default(),
    ));
}

fn lay(
    client: Res<OrganizerClient>,
    session: Res<ObserverSession>,
    mut heads: Query<(Entity, &mut Head)>,
    mut commands: Commands,
) {
    if heads.is_empty() || !(client.is_changed() || session.is_changed()) {
        return;
    }
    let shown = shown(&client, &session);
    for (entity, mut head) in &mut heads {
        if head.laid == shown {
            continue;
        }
        head.laid.clone_from(&shown);
        commands
            .entity(entity)
            .despawn_related::<Children>()
            .with_children(|head| {
                if let Some(shown) = &shown {
                    lay_head(head, shown);
                }
            });
    }
}

fn lay_head(head: &mut ChildSpawnerCommands, shown: &Shown) {
    head.spawn(ui::text(&shown.lead, 25.0, theme::PAPER))
        .insert(ObserverFontRole::Display);
    rule_boxes::headings(head, RULE, RULES);
    head.spawn(ui::text(&shown.cost, 14.0, theme::GRAY));
    if !shown.waiting.is_empty() {
        lay_cards(head, &shown.waiting);
    }
    if !shown.people.is_empty() {
        head.spawn(ui::text("Our people", 19.0, theme::PAPER))
            .insert(ObserverFontRole::Display);
        lay_cards(head, &shown.people);
    }
}

fn lay_cards(head: &mut ChildSpawnerCommands, cards: &[Card]) {
    head.spawn(ui::row()).with_children(|row| {
        for card in cards {
            row.spawn(lay_out::wide(lay_out::file(6.0), WIDTH))
                .with_children(|place| lay_card(place, card));
        }
    });
}

fn lay_card(place: &mut ChildSpawnerCommands, card: &Card) {
    place
        .spawn((
            lay_out::printed(lay_out::upright(lay_out::file(6.0), 120.0), card.stock),
            PrintedStock {
                stock: card.stock,
                light: SheetLight::Lit,
            },
            Name::new(card.name.clone()),
            DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
        ))
        .with_children(|sheet| {
            let ink = if card.stock == CardStock::Ticket {
                theme::play(ColorToken::PrintRed)
            } else {
                theme::PRINT
            };
            sheet
                .spawn(ui::text(&card.name, 17.0, ink))
                .insert(ObserverFontRole::Display);
            for (glyph, line) in &card.lines {
                sheet.spawn(lay_out::rank(6.0)).with_children(|row| {
                    row.spawn(board::glyph(*glyph, 20.0));
                    row.spawn(lay_out::filling(lay_out::file(0.0)))
                        .with_child(ui::text(line, 13.0, theme::PRINT));
                });
            }
        });
    if !card.answers.is_empty() {
        place.spawn(ui::row()).with_children(|answers| {
            for (label, action) in &card.answers {
                ui::button(answers, label, *action);
            }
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

/// Fills the boxes, where the client shows any.
pub(super) fn install_tips(app: &mut App) {
    tooltip::install(app);
    app.add_systems(Update, fill_bodies.after(TooltipSystems::Step));
}
