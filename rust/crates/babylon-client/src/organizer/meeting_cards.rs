//! The next meeting as cards: one sentence that says how much waits on the organizer's answer, a card for each act
//! and each detention the meeting takes up, with its two answers under it, and a membership card for each member the
//! notice names. The rules stand in boxes over their headings, and what an answer costs stands in one line. How the
//! answers add up stays in the reading below, because it changes with the draft and the cards don't.

use super::meeting;
use super::rule_boxes::{self, Rules};
use super::sheets::{self, Ink, Sheet, FOUR_IN_A_ROW};
use super::ui::{self, DetailControls, OrganizerAction};
use super::{cadre, detention, membership, OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use crate::tooltip;
use babylon_interface::kit::{TooltipBodyRequested, TooltipSystems};
use babylon_interface::theme::{CardStock, Glyph, InterfaceFonts, Theme};
use babylon_persistence::runtime_session::{MeetingChoice, OrganizationMemberId, OrganizerView};
use babylon_practice_contract::{
    DetentionAnswer, OrganizerDetentionNotice, OrganizerMeetingNotice,
};
use bevy::prelude::*;
use std::collections::BTreeSet;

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
    (
        "How a member becomes cadre",
        &[
            "A year of our own work, 2 hours a period, beside our organizer or somebody who already is cadre, with a strike or a street fight in it.",
            "Name one member. Where they joined with others at work, one household comes out of the crew to learn.",
            "Our organizer and each cadre bring up one member at a time. Whoever is held neither learns nor teaches.",
            "A period with no hours counts only if the next meeting struggles over it.",
        ],
    ),
    (
        "Cadre who work for us full time",
        &[
            "Take a cadre off the job, and from the next period they give us the job's hours. We pay their household what the job paid.",
            "The money comes out of the account that pays strikers. About fifty members' dues feed one.",
            "If a force holds them, we go on paying, for no hours. When they are out they work for us again.",
            "When the account can't cover it, they look for work for a period and go back to the job. They stay cadre.",
        ],
    ),
    (
        "Why members stay",
        &[
            "They stay while we bring them more than a year of their dues. They count strike pay, a raise we're asking for, and a raise we've won while its contract runs.",
            "Staying doesn't mean they're won over. A raise won from the employer also makes going along with things worth more to them.",
        ],
    ),
];

/// What the board shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Shown {
    lead: String,
    cost: String,
    waiting: Vec<Sheet>,
    people: Vec<Sheet>,
}

#[cfg(test)]
impl Shown {
    /// Every word of the board, a card to a line.
    pub(super) fn words(&self) -> String {
        let mut words = vec![self.lead.clone(), self.cost.clone()];
        words.extend(self.waiting.iter().chain(&self.people).map(Sheet::words));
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
        "{} {} To struggle over one act takes {} of our organizer's {} hours a period. At {} slides, the meeting names split pressure on a member.",
        membership::strength(notice),
        cadre::standing(notice),
        notice.struggle_hours_per_item,
        notice.hours_available,
        notice.split_threshold
    )
}

/// The acts and then the detentions the next meeting takes up.
fn waiting(
    client: &OrganizerClient,
    view: &OrganizerView,
    notice: &OrganizerMeetingNotice,
) -> Vec<Sheet> {
    let acts = notice.items.iter().map(|item| Sheet {
        lines: vec![
            (Glyph::People, item.member.party_name()),
            (
                Glyph::Lens,
                format!("The evidence is from period {}.", view.period),
            ),
        ],
        acts: [MeetingChoice::Struggle, MeetingChoice::LetSlide]
            .map(|choice| {
                (
                    meeting::label(choice).into(),
                    OrganizerAction::MeetingAnswer(item.id, choice),
                )
            })
            .to_vec(),
        ..Sheet::named(CardStock::Index, meeting::kind_words(item.kind))
    });
    let taken = meeting::unanswered(notice).map(|taken| taken_card(client, view, taken));
    acts.chain(taken).collect()
}

fn taken_card(
    client: &OrganizerClient,
    view: &OrganizerView,
    taken: &OrganizerDetentionNotice,
) -> Sheet {
    let (support, answers) = if taken.no_support.is_some() {
        (detention::NO_SUPPORT.into(), Vec::new())
    } else if !detention::frees_sooner(taken) {
        (detention::FREE_ANYWAY.into(), Vec::new())
    } else if let Some(short) = meeting::support_short(client, view, taken.member) {
        let offer = detention::support_offer(taken);
        let short = human_numbers::money(short);
        (
            format!("{offer} We can't pay it: we're {short} short."),
            Vec::new(),
        )
    } else {
        (
            detention::support_offer(taken),
            [DetentionAnswer::PaySupport, DetentionAnswer::Absorb]
                .map(|answer| {
                    (
                        meeting::support_label(answer).into(),
                        OrganizerAction::DetentionAnswer(taken.member, answer),
                    )
                })
                .to_vec(),
        )
    };
    Sheet {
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
        acts: answers,
        ..Sheet::named(CardStock::Form, taken.member.party_name())
    }
}

/// A membership card for each member the notice names: those at work in the order they joined, then the whole groups
/// it names for a slide or a detention.
fn people(view: &OrganizerView, notice: &OrganizerMeetingNotice) -> Vec<Sheet> {
    let at_work = membership::by_joining(notice);
    let slices: BTreeSet<OrganizationMemberId> = at_work.iter().map(|row| row.member).collect();
    let whole: BTreeSet<OrganizationMemberId> = notice
        .slides
        .iter()
        .map(|row| row.member)
        .chain(notice.items.iter().map(|item| item.member))
        .chain(notice.detentions.iter().map(|taken| taken.member))
        .chain(notice.cadre.iter().map(|row| row.member))
        .chain(notice.learners.iter().map(|row| row.member))
        .chain(notice.can_learn.iter().copied())
        .filter(|member| !slices.contains(member))
        .collect();
    let mut cards: Vec<Sheet> = at_work
        .into_iter()
        .map(|row| {
            let mut lines = Vec::new();
            if let Some(more) = membership::brought(row) {
                lines.push((Glyph::People, more));
            }
            let workplace = membership::workplace(row);
            if membership::lives_there(workplace) {
                lines.push((
                    Glyph::House,
                    "Nobody here is paid. Joined through our care.".into(),
                ));
            } else {
                let place = super::organize_sites::workplace_name(view, workplace);
                let trade = place
                    .split_once(": ")
                    .map_or(place.as_str(), |(_, rest)| rest);
                lines.push((Glyph::Factory, format!("Works at {trade}.")));
            }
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
) -> Sheet {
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
    if let Some(row) = notice.cadre.iter().find(|row| row.member == member) {
        lines.push((
            Glyph::Flag,
            match row.since {
                Some(since) => format!("Cadre since period {since}."),
                None => "Cadre.".into(),
            },
        ));
        lines.extend(
            cadre::job_lines(view, notice, member)
                .into_iter()
                .map(|line| (Glyph::Coin, line)),
        );
    }
    if let Some(row) = notice.learners.iter().find(|row| row.member == member) {
        lines.push((Glyph::Scroll, "Learning to be cadre.".into()));
        lines.extend(
            cadre::missing(row)
                .into_iter()
                .map(|line| (Glyph::Scroll, line)),
        );
    }
    let acts = if notice.can_learn.contains(&member) {
        vec![(cadre::NAME.into(), OrganizerAction::Train(member))]
    } else {
        cadre::job_control(notice, member)
            .map(|label| (label.into(), OrganizerAction::Job(member)))
            .into_iter()
            .collect()
    };
    Sheet {
        ink: Ink::Red,
        lines,
        acts,
        ..Sheet::named(CardStock::Ticket, member.party_name())
    }
}

/// What the board shows of the live period, or `None` where no meeting is held or it is read in the past.
pub(super) fn shown(client: &OrganizerClient, session: &ObserverSession) -> Option<Shown> {
    let notice = meeting::notice(client, session)?;
    let view = client.view.as_ref()?;
    Some(Shown {
        lead: lead(client, view, notice),
        cost: cost(notice),
        waiting: waiting(client, view, notice),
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
        sheets::lay(head, FOUR_IN_A_ROW, &shown.waiting);
    }
    if !shown.people.is_empty() {
        head.spawn(ui::text("Our people", 19.0, theme::PAPER))
            .insert(ObserverFontRole::Display);
        sheets::lay(head, FOUR_IN_A_ROW, &shown.people);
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

/// The words of each card of a member the police hold, with how many answers it offers.
#[cfg(test)]
pub(super) fn taken_cards(
    client: &OrganizerClient,
    session: &ObserverSession,
) -> Vec<(String, usize)> {
    let (Some(notice), Some(view)) = (meeting::notice(client, session), &client.view) else {
        return Vec::new();
    };
    meeting::unanswered(notice)
        .map(|taken| taken_card(client, view, taken))
        .map(|card| (card.words(), card.acts.len()))
        .collect()
}
