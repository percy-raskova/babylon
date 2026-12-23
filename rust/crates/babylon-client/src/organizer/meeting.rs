//! The notice of the organization's next meeting, and the organizer's answer to each agenda item
//! and to each detention of a member.
//!
//! The notice comes from the committed organizer view of the live period. The answers live in
//! the personal draft until a reviewed ruling carries them as the command's meeting order. An
//! item the organizer does not answer slides, and a detention the organizer does not answer is
//! absorbed, as they are when the period resolves.
#[cfg(test)]
use super::ui::ActionButton;
use super::ui::{self, DetailControls, OrganizerAction};
use super::{OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::navigation::GodMode;
use crate::observer::ObserverSession;
use crate::observer_theme as theme;
use babylon_persistence::runtime_session::{
    AgendaItemId, LiberalActKind, MeetingChoice, OrganizationMemberId, OrganizerMeetingNotice,
    OrganizerMeetingNoticeItem, OrganizerMeetingOrder, OrganizerView,
    ORGANIZER_MEETING_ORDER_MAX_ITEMS,
};
use babylon_practice_contract::{DetentionAnswer, OrganizerDetentionNotice};
use bevy::prelude::*;
use std::fmt::Write as _;

/// The title of the reading.
pub(super) const TITLE: &str = "Organization meeting";

/// The label of the control that answers a detention with `answer`.
pub(super) const fn support_label(answer: DetentionAnswer) -> &'static str {
    match answer {
        DetentionAnswer::PaySupport => "Pay support",
        DetentionAnswer::Absorb => "Absorb",
    }
}

/// The label of the control that answers an item with `choice`.
pub(super) const fn label(choice: MeetingChoice) -> &'static str {
    match choice {
        MeetingChoice::Struggle => "Struggle",
        MeetingChoice::LetSlide => "Let slide",
    }
}

/// The kind of a liberal act, as the agenda names it.
const fn kind_words(kind: LiberalActKind) -> &'static str {
    match kind {
        LiberalActKind::SkippedAssignedWork => "Skipped assigned work",
        LiberalActKind::LooseTalk => "Loose talk",
        LiberalActKind::ActedWithoutDecision => "Acted without a decision",
    }
}

/// A member's name on this page: the first four bytes of its identity. The view carries no
/// other name for a member.
pub(super) fn member_words(member: OrganizationMemberId) -> String {
    let bytes = member.to_bytes();
    format!(
        "Member {:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3]
    )
}

/// The notice the organizer can answer now: the session shows the live period of this
/// campaign, and the view of that period carries a notice.
pub(super) fn notice<'a>(
    client: &'a OrganizerClient,
    session: &ObserverSession,
) -> Option<&'a OrganizerMeetingNotice> {
    if client.campaign != Some(*session.campaign.as_uuid())
        || session.viewed_tick != session.durable_tick
    {
        return None;
    }
    let view = client.view.as_ref()?;
    if view.period != session.viewed_tick {
        return None;
    }
    view.meeting.as_ref()
}

/// Whether the board offers the meeting.
pub(super) fn has_entry(client: &OrganizerClient, session: &ObserverSession) -> bool {
    notice(client, session).is_some()
}

fn on_agenda(notice: &OrganizerMeetingNotice, item: AgendaItemId) -> bool {
    notice.items.iter().any(|row| row.id == item)
}

/// The detentions the next meeting answers: those no meeting has answered yet. An order may
/// name only these.
fn unanswered(notice: &OrganizerMeetingNotice) -> impl Iterator<Item = &OrganizerDetentionNotice> {
    notice
        .detentions
        .iter()
        .filter(|taken| taken.answer.is_none())
}

fn awaits_answer(notice: &OrganizerMeetingNotice, member: OrganizationMemberId) -> bool {
    unanswered(notice).any(|taken| taken.member == member)
}

/// The meeting part of a command: the draft's struggled items that the view's agenda holds, and
/// the draft's supported members whose detention the next meeting answers. An answer to an item
/// or a detention of an earlier meeting names nothing on this notice and is left out, so it
/// cannot refuse the command.
pub(super) fn order(client: &OrganizerClient, view: &OrganizerView) -> OrganizerMeetingOrder {
    let (Some(notice), Some(draft)) = (&view.meeting, &client.draft) else {
        return OrganizerMeetingOrder::default();
    };
    OrganizerMeetingOrder {
        struggle: notice
            .items
            .iter()
            .map(|row| row.id)
            .filter(|id| draft.meeting_struggle.contains(id))
            .collect(),
        support: unanswered(notice)
            .map(|taken| taken.member)
            .filter(|member| draft.meeting_support.contains(member))
            .collect(),
    }
}

/// The answer that stands for one member's detention: the accepted ruling's while one is
/// accepted for the period, and the draft's until then.
pub(super) fn support_answer(
    client: &OrganizerClient,
    member: OrganizationMemberId,
) -> DetentionAnswer {
    if let Some(commitment) = &client.commitment {
        return if commitment.command.meeting.support.contains(&member) {
            DetentionAnswer::PaySupport
        } else {
            DetentionAnswer::Absorb
        };
    }
    client
        .draft
        .as_ref()
        .map_or(DetentionAnswer::Absorb, |draft| {
            draft.detention_answer(member)
        })
}

/// The answer that stands for one item: the accepted ruling's while one is accepted for the
/// period, and the draft's until then.
pub(super) fn answer(client: &OrganizerClient, item: AgendaItemId) -> MeetingChoice {
    if let Some(commitment) = &client.commitment {
        return if commitment.command.meeting.struggle.contains(&item) {
            MeetingChoice::Struggle
        } else {
            MeetingChoice::LetSlide
        };
    }
    client
        .draft
        .as_ref()
        .map_or(MeetingChoice::LetSlide, |draft| draft.meeting_answer(item))
}

/// Whether a meeting control is shown now, or `None` for a control that is not the meeting's.
pub(super) fn control_visible(
    action: OrganizerAction,
    client: &OrganizerClient,
    session: &ObserverSession,
    open: OrganizerInspector,
) -> Option<bool> {
    match action {
        OrganizerAction::Inspect(OrganizerInspector::Meeting) => {
            Some(open.lists_boards() && has_entry(client, session))
        }
        OrganizerAction::MeetingAnswer(item, _) => Some(
            open == OrganizerInspector::Meeting
                && notice(client, session).is_some_and(|notice| on_agenda(notice, item)),
        ),
        OrganizerAction::DetentionAnswer(member, _) => Some(
            open == OrganizerInspector::Meeting
                && notice(client, session).is_some_and(|notice| awaits_answer(notice, member)),
        ),
        _ => None,
    }
}

/// Whether the organizer can use a meeting control now. False for a control that is not the
/// meeting's.
pub(super) fn control_enabled(
    action: OrganizerAction,
    client: &OrganizerClient,
    session: &ObserverSession,
) -> bool {
    match action {
        OrganizerAction::MeetingAnswer(item, choice) => {
            answer_enabled(client, session, item, choice)
        }
        OrganizerAction::DetentionAnswer(member, answer) => {
            support_enabled(client, session, member, answer)
        }
        _ => false,
    }
}

/// Records the answer a meeting control gives. False when it cannot be given now, and for a
/// control that is not the meeting's.
pub(super) fn perform(
    action: OrganizerAction,
    client: &mut OrganizerClient,
    session: &ObserverSession,
) -> bool {
    match action {
        OrganizerAction::MeetingAnswer(item, choice) => {
            perform_answer(client, session, item, choice)
        }
        OrganizerAction::DetentionAnswer(member, answer) => {
            perform_support(client, session, member, answer)
        }
        _ => false,
    }
}

/// Whether the organizer can give this answer to a member's detention now. A historical view,
/// a pending request and an accepted ruling all refuse it, and so does a detention a meeting
/// has answered. An order names at most [`ORGANIZER_MEETING_ORDER_MAX_ITEMS`] members.
pub(super) fn support_enabled(
    client: &OrganizerClient,
    session: &ObserverSession,
    member: OrganizationMemberId,
    answer: DetentionAnswer,
) -> bool {
    let (Some(notice), Some(view)) = (notice(client, session), &client.view) else {
        return false;
    };
    if !client.available(session) || client.draft.is_none() || !awaits_answer(notice, member) {
        return false;
    }
    let ordered = order(client, view).support;
    answer == DetentionAnswer::Absorb
        || ordered.contains(&member)
        || ordered.len() < ORGANIZER_MEETING_ORDER_MAX_ITEMS
}

/// Records one answer to a detention in the draft and clears the review, which no longer
/// matches the draft. False when the answer cannot be given now.
fn perform_support(
    client: &mut OrganizerClient,
    session: &ObserverSession,
    member: OrganizationMemberId,
    answer: DetentionAnswer,
) -> bool {
    if !support_enabled(client, session, member, answer) {
        return false;
    }
    let Some(draft) = &mut client.draft else {
        return false;
    };
    draft.answer_detention(member, answer);
    client.clear_review();
    client.message = match answer {
        DetentionAnswer::PaySupport => {
            "Support noted in your draft. It goes with the next ruling you review and confirm."
        }
        DetentionAnswer::Absorb => "We absorb the loss unless a ruling orders support.",
    }
    .into();
    true
}

/// Whether the organizer can give this answer now. A historical view, a pending request and an
/// accepted ruling all refuse it. An order names at most
/// [`ORGANIZER_MEETING_ORDER_MAX_ITEMS`] items.
pub(super) fn answer_enabled(
    client: &OrganizerClient,
    session: &ObserverSession,
    item: AgendaItemId,
    choice: MeetingChoice,
) -> bool {
    let (Some(notice), Some(view)) = (notice(client, session), &client.view) else {
        return false;
    };
    if !client.available(session) || client.draft.is_none() || !on_agenda(notice, item) {
        return false;
    }
    let ordered = order(client, view).struggle;
    choice == MeetingChoice::LetSlide
        || ordered.contains(&item)
        || ordered.len() < ORGANIZER_MEETING_ORDER_MAX_ITEMS
}

/// Records one answer in the draft. The reviewed ruling, if any, no longer matches the draft,
/// so the review is cleared. False when the answer cannot be given now.
fn perform_answer(
    client: &mut OrganizerClient,
    session: &ObserverSession,
    item: AgendaItemId,
    choice: MeetingChoice,
) -> bool {
    if !answer_enabled(client, session, item, choice) {
        return false;
    }
    let Some(draft) = &mut client.draft else {
        return false;
    };
    draft.answer_meeting(item, choice);
    client.clear_review();
    client.message = match choice {
        MeetingChoice::Struggle => {
            "Struggle noted in your draft. It goes with the next ruling you review and confirm."
        }
        MeetingChoice::LetSlide => "The item slides unless a ruling orders struggle over it.",
    }
    .into();
    true
}

/// The reading of the meeting for the viewed period.
///
/// In god mode the reading also gives each kind's recognition rule and each choice's
/// consequence, in the contract's own words. The rule text is what god mode shows as the odds:
/// recognition is a rule over receipts and draws nothing.
pub(super) fn reading(
    client: &OrganizerClient,
    session: &ObserverSession,
    god_mode: GodMode,
) -> String {
    let Some(view) = client
        .view
        .as_ref()
        .filter(|_| client.campaign == Some(*session.campaign.as_uuid()))
    else {
        return "No meeting notice is available.".into();
    };
    let Some(notice) = &view.meeting else {
        return "This campaign keeps no organization book, so no meeting is held.".into();
    };
    if session.viewed_tick != session.durable_tick || view.period != session.viewed_tick {
        return "The meeting notice belongs to the live period. Return Live to read the agenda and answer it.".into();
    }
    let mut text = String::new();
    append_terms(&mut text, view, notice);
    append_slides(&mut text, notice);
    append_agenda(&mut text, client, view, notice);
    append_detentions(&mut text, client, view, notice);
    append_cold(&mut text, notice);
    if god_mode == GodMode::On {
        append_rules(&mut text);
    }
    text
}

fn append_terms(text: &mut String, view: &OrganizerView, notice: &OrganizerMeetingNotice) {
    let meets = view
        .period
        .checked_add(1)
        .map_or_else(|| "the next period".into(), |next| format!("period {next}"));
    let _ = write!(
        text,
        "Meeting in {meets} · notice at period {}\n\nMembers · {}\nOrganizer's standing hours · {} a period\nStruggle over one item · {} organizer-hours\nSplit pressure is named on a member at {} slides\n\nThe hours really free for struggle are known when the period resolves. The meeting struggles while they last, and an ordered item past them slides.",
        view.period,
        super::membership::members(notice),
        notice.hours_available,
        notice.struggle_hours_per_item,
        notice.split_threshold,
    );
}

fn append_slides(text: &mut String, notice: &OrganizerMeetingNotice) {
    text.push_str("\n\nSlides so far");
    if notice.slides.is_empty() {
        text.push_str("\nNo member has a slide.");
    }
    for row in &notice.slides {
        let _ = write!(
            text,
            "\n{} · {} of {} slides",
            member_words(row.member),
            row.slides,
            notice.split_threshold
        );
    }
}

fn append_agenda(
    text: &mut String,
    client: &OrganizerClient,
    view: &OrganizerView,
    notice: &OrganizerMeetingNotice,
) {
    if notice.items.is_empty() {
        text.push_str("\n\nAgenda\nNothing is on the agenda of the next meeting.");
        return;
    }
    let struggled = notice
        .items
        .iter()
        .filter(|row| answer(client, row.id) == MeetingChoice::Struggle)
        .count();
    let slid = notice.items.len() - struggled;
    let _ = write!(
        text,
        "\n\nAgenda · {} to answer\nYour answers · struggle over {struggled} · let {slid} slide",
        notice.items.len()
    );
    let hours = u64::try_from(struggled)
        .ok()
        .and_then(|count| count.checked_mul(notice.struggle_hours_per_item));
    if let Some(hours) = hours {
        let _ = write!(
            text,
            " · {hours} of {} standing organizer-hours",
            notice.hours_available
        );
        if hours > notice.hours_available {
            text.push_str(
                "\nThe ordered struggle asks for more than the standing hours. The items past the hours slide.",
            );
        }
    }
    if client.commitment.is_some() {
        text.push_str(
            "\nThe ruling for this period is accepted. The answers it carried stand until the meeting.",
        );
    } else {
        text.push_str(
            "\nAn item you do not answer slides. The answers go with the next ruling you review and confirm. With no accepted ruling, every item slides.",
        );
    }
    let _ = write!(
        text,
        "\nEach item below gives the member, the act and the period of its evidence, which is period {}.",
        view.period
    );
}

/// The words of one detention row: who was taken and for how long, and what support costs.
pub(super) fn detention_row_words(taken: &OrganizerDetentionNotice, period: u64) -> String {
    format!(
        "{}\nSupport costs {} and frees them one period sooner",
        super::detention::taken_words(taken, period),
        human_numbers::currency_to_cent(taken.support_micros)
    )
}

fn append_detentions(
    text: &mut String,
    client: &OrganizerClient,
    view: &OrganizerView,
    notice: &OrganizerMeetingNotice,
) {
    if notice.detentions.is_empty() {
        return;
    }
    let paid: Vec<_> = unanswered(notice)
        .filter(|taken| support_answer(client, taken.member) == DetentionAnswer::PaySupport)
        .collect();
    let waiting = unanswered(notice).count();
    let _ = write!(
        text,
        "\n\nDetentions · {waiting} to answer\nYour answers · pay support for {} · absorb {}",
        paid.len(),
        waiting - paid.len()
    );
    let ordered = paid
        .iter()
        .try_fold(0_i128, |sum, taken| sum.checked_add(taken.support_micros));
    if let Some(ordered) = ordered.filter(|_| !paid.is_empty()) {
        let _ = write!(
            text,
            " · {} of support ordered",
            human_numbers::currency_to_cent(ordered)
        );
    }
    text.push_str(
        "\nA detention you do not answer is absorbed. Support is paid at the meeting from our own money. If the money does not cover it, or the member is already free, the loss is absorbed.",
    );
    for taken in &notice.detentions {
        if taken.answer.is_some() {
            let _ = write!(
                text,
                "\n\n{}\n{}",
                super::detention::taken_words(taken, view.period),
                super::detention::answer_words(taken)
            );
            continue;
        }
        let answer = match support_answer(client, taken.member) {
            DetentionAnswer::PaySupport => "pay support",
            DetentionAnswer::Absorb => "absorb",
        };
        let _ = write!(
            text,
            "\n\n{} · your answer: {answer}",
            detention_row_words(taken, view.period)
        );
    }
}

fn append_cold(text: &mut String, notice: &OrganizerMeetingNotice) {
    if notice.cold.is_empty() {
        return;
    }
    text.push_str("\n\nContacts gone cold");
    for row in &notice.cold {
        let _ = write!(text, "\n{}", super::detention::cold_words(row));
    }
    let _ = write!(text, "\n{}", super::detention::COLD_RULE);
}

fn append_rules(text: &mut String) {
    text.push_str("\n\nGOD MODE · how an act is recognized");
    for kind in [
        LiberalActKind::SkippedAssignedWork,
        LiberalActKind::LooseTalk,
        LiberalActKind::ActedWithoutDecision,
    ] {
        let _ = write!(text, "\n\n{}", kind.rule_text());
    }
    text.push_str("\n\nGOD MODE · what each answer does");
    for choice in [MeetingChoice::Struggle, MeetingChoice::LetSlide] {
        let _ = write!(text, "\n\n{}", choice.consequence_text());
    }
}

/// The words of one agenda row: the member, the kind and the period of the evidence.
///
/// The notice carries no period for an item. The contract admits a book only when every
/// agenda item is raised for the period after the state's, and an item is raised for the
/// period after its act, so the evidence of each item on the notice is of the view's period.
pub(super) fn row_words(item: &OrganizerMeetingNoticeItem, evidence_period: u64) -> String {
    format!(
        "{} · {} · evidence from period {evidence_period}",
        member_words(item.member),
        kind_words(item.kind)
    )
}

/// The agenda the rows on screen were built from.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ShownAgenda {
    period: u64,
    items: Vec<OrganizerMeetingNoticeItem>,
    /// The detentions the next meeting answers.
    detentions: Vec<OrganizerDetentionNotice>,
}

/// The panel that holds one row for each agenda item, and the agenda its rows show.
#[derive(Component, Default)]
pub(super) struct MeetingRows {
    shown: Option<ShownAgenda>,
}

/// The panel of agenda rows, empty until the first notice arrives.
pub(super) fn spawn_rows(body: &mut ChildSpawnerCommands) {
    body.spawn((
        ui::column(),
        DetailControls(OrganizerInspector::Meeting),
        MeetingRows::default(),
    ));
}

/// Rebuilds the agenda rows when the committed notice names other items. An answer changes
/// the draft and not the notice, so it rebuilds nothing and the pressed control keeps focus.
pub(super) fn sync_rows(
    client: Res<OrganizerClient>,
    mut panels: Query<(Entity, &mut MeetingRows)>,
    mut commands: Commands,
) {
    let agenda = client.view.as_ref().and_then(|view| {
        view.meeting.as_ref().map(|notice| ShownAgenda {
            period: view.period,
            items: notice.items.clone(),
            detentions: unanswered(notice).copied().collect(),
        })
    });
    for (panel, mut rows) in &mut panels {
        if rows.shown == agenda {
            continue;
        }
        rows.shown.clone_from(&agenda);
        commands
            .entity(panel)
            .despawn_related::<Children>()
            .with_children(|panel| {
                let Some(agenda) = &agenda else {
                    return;
                };
                for item in &agenda.items {
                    spawn_row(panel, item, agenda.period);
                }
                for taken in &agenda.detentions {
                    spawn_detention_row(panel, taken, agenda.period);
                }
            });
    }
}

fn spawn_row(panel: &mut ChildSpawnerCommands, item: &OrganizerMeetingNoticeItem, period: u64) {
    panel.spawn(ui::column()).with_children(|entry| {
        entry.spawn(ui::text(row_words(item, period), 15.0, theme::PAPER));
        entry.spawn(ui::row()).with_children(|answers| {
            for choice in [MeetingChoice::Struggle, MeetingChoice::LetSlide] {
                ui::button(
                    answers,
                    label(choice),
                    OrganizerAction::MeetingAnswer(item.id, choice),
                );
            }
        });
    });
}

fn spawn_detention_row(
    panel: &mut ChildSpawnerCommands,
    taken: &OrganizerDetentionNotice,
    period: u64,
) {
    panel.spawn(ui::column()).with_children(|entry| {
        entry.spawn(ui::text(
            detention_row_words(taken, period),
            15.0,
            theme::PAPER,
        ));
        entry.spawn(ui::row()).with_children(|answers| {
            for answer in [DetentionAnswer::PaySupport, DetentionAnswer::Absorb] {
                ui::button(
                    answers,
                    support_label(answer),
                    OrganizerAction::DetentionAnswer(taken.member, answer),
                );
            }
        });
    });
}

/// Whether the control shows the answer that stands for its item or its member's detention.
pub(super) fn control_selected(action: OrganizerAction, client: &OrganizerClient) -> bool {
    match action {
        OrganizerAction::MeetingAnswer(item, choice) => answer(client, item) == choice,
        OrganizerAction::DetentionAnswer(member, answer) => {
            support_answer(client, member) == answer
        }
        _ => false,
    }
}

/// The detention controls on screen, for a test to press.
#[cfg(test)]
pub(super) fn shown_support(world: &mut World) -> Vec<(OrganizationMemberId, DetentionAnswer)> {
    world
        .query::<&ActionButton>()
        .iter(world)
        .filter_map(|button| match button.0 {
            OrganizerAction::DetentionAnswer(member, answer) => Some((member, answer)),
            _ => None,
        })
        .collect()
}

/// The meeting controls on screen, for a test to press.
#[cfg(test)]
pub(super) fn shown_answers(world: &mut World) -> Vec<(AgendaItemId, MeetingChoice)> {
    world
        .query::<&ActionButton>()
        .iter(world)
        .filter_map(|button| match button.0 {
            OrganizerAction::MeetingAnswer(item, choice) => Some((item, choice)),
            _ => None,
        })
        .collect()
}
