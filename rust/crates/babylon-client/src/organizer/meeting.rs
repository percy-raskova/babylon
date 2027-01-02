//! The notice of the organization's next meeting, and the organizer's answer to each agenda item
//! and to each detention of a member.
//!
//! The notice comes from the committed organizer view of the live period. The answers live in
//! the personal draft until a reviewed ruling carries them as the command's meeting order. An
//! item the organizer does not answer slides, and a detention the organizer does not answer is
//! absorbed, as they are when the period resolves.
#[cfg(test)]
use super::ui::ActionButton;
use super::ui::OrganizerAction;
use super::{OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::navigation::GodMode;
use crate::observer::ObserverSession;
use babylon_persistence::runtime_session::{
    AgendaItemId, LiberalActKind, MeetingChoice, OrganizationMemberId, OrganizerMeetingNotice,
    OrganizerMeetingOrder, OrganizerView, ORGANIZER_MEETING_ORDER_MAX_ITEMS,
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
pub(super) const fn kind_words(kind: LiberalActKind) -> &'static str {
    match kind {
        LiberalActKind::SkippedAssignedWork => "Skipped assigned work",
        LiberalActKind::LooseTalk => "Loose talk",
        LiberalActKind::ActedWithoutDecision => "Acted without a decision",
    }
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
pub(super) fn unanswered(
    notice: &OrganizerMeetingNotice,
) -> impl Iterator<Item = &OrganizerDetentionNotice> {
    notice
        .detentions
        .iter()
        .filter(|taken| taken.answer.is_none())
}

/// The unanswered detentions the organizer has a choice about. The meeting can only absorb one
/// whose force allows no support (ADR347 C.7), or who is free by then.
pub(super) fn answerable(
    notice: &OrganizerMeetingNotice,
) -> impl Iterator<Item = &OrganizerDetentionNotice> {
    unanswered(notice)
        .filter(|taken| taken.no_support.is_none() && super::detention::frees_sooner(taken))
}

fn awaits_answer(notice: &OrganizerMeetingNotice, member: OrganizationMemberId) -> bool {
    answerable(notice).any(|taken| taken.member == member)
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
        support: answerable(notice)
            .map(|taken| taken.member)
            .filter(|member| draft.meeting_support.contains(member))
            .collect(),
        train: draft
            .meeting_train
            .filter(|member| notice.can_learn.contains(member)),
        full_time: draft
            .meeting_full_time
            .iter()
            .copied()
            .filter(|member| notice.can_go_full_time.contains(member))
            .collect(),
        back_to_work: draft
            .meeting_back_to_work
            .iter()
            .copied()
            .filter(|member| super::cadre::works_full_time(notice, *member))
            .collect(),
        members_give: super::members_hours::order(client, view)
            .into_iter()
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

/// The member who begins a year of work toward cadre at the next meeting: the accepted ruling's while one is accepted for
/// the period, and the draft's until then.
pub(super) fn named_to_learn(client: &OrganizerClient) -> Option<OrganizationMemberId> {
    match &client.commitment {
        Some(commitment) => commitment.command.meeting.train,
        None => client.draft.as_ref()?.meeting_train,
    }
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
        OrganizerAction::Train(member) => Some(
            open == OrganizerInspector::Meeting
                && notice(client, session).is_some_and(|notice| notice.can_learn.contains(&member)),
        ),
        OrganizerAction::Job(member) => Some(
            open == OrganizerInspector::Meeting
                && notice(client, session)
                    .is_some_and(|notice| super::cadre::job_control(notice, member).is_some()),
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
        OrganizerAction::Train(member) => train_enabled(client, session, member),
        OrganizerAction::Job(member) => job_enabled(client, session, member),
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
        OrganizerAction::Train(member) => perform_train(client, session, member),
        OrganizerAction::Job(member) => perform_job(client, session, member),
        _ => false,
    }
}

/// Whether the organizer can name this member to learn now, or take the name back.
pub(super) fn train_enabled(
    client: &OrganizerClient,
    session: &ObserverSession,
    member: OrganizationMemberId,
) -> bool {
    client.available(session)
        && client.draft.is_some()
        && notice(client, session).is_some_and(|notice| notice.can_learn.contains(&member))
}

/// Names the member in the draft in place of anyone named before, or takes the name back where the draft holds it. The
/// reviewed ruling, if any, no longer matches the draft, so the review is cleared.
fn perform_train(
    client: &mut OrganizerClient,
    session: &ObserverSession,
    member: OrganizationMemberId,
) -> bool {
    if !train_enabled(client, session, member) {
        return false;
    }
    let Some(draft) = &mut client.draft else {
        return false;
    };
    draft.meeting_train = (draft.meeting_train != Some(member)).then_some(member);
    let named = draft.meeting_train.is_some();
    client.clear_review();
    client.message = if named {
        "Named in your draft. The year of work begins with the next ruling you review and confirm."
    } else {
        "Nobody is named to learn."
    }
    .into();
    true
}

/// Whether the organizer can take this cadre off the job, or send them back to work, or take either back.
fn job_enabled(
    client: &OrganizerClient,
    session: &ObserverSession,
    member: OrganizationMemberId,
) -> bool {
    client.available(session)
        && client.draft.is_some()
        && notice(client, session)
            .is_some_and(|notice| super::cadre::job_control(notice, member).is_some())
}

/// Puts the change of the cadre's job in the draft, or takes it out where the draft holds it. The review, if any, no
/// longer matches the draft and is cleared.
fn perform_job(
    client: &mut OrganizerClient,
    session: &ObserverSession,
    member: OrganizationMemberId,
) -> bool {
    if !job_enabled(client, session, member) {
        return false;
    }
    let sends_back =
        notice(client, session).is_some_and(|notice| super::cadre::works_full_time(notice, member));
    let Some(draft) = &mut client.draft else {
        return false;
    };
    let named = if sends_back {
        &mut draft.meeting_back_to_work
    } else {
        &mut draft.meeting_full_time
    };
    let added = named.insert(member);
    if !added {
        named.remove(&member);
    }
    client.clear_review();
    client.message = match (added, sends_back) {
        (false, _) => "Taken out of your draft. Their job stays as it is.",
        (true, false) => {
            "In your draft. They leave the job when the next ruling you review and confirm plays out."
        }
        (true, true) => {
            "In your draft. After the next ruling you confirm, they spend a period looking for work."
        }
    }
    .into();
    true
}

/// Whether the change of a cadre's job stands: in the accepted ruling while one is accepted for the period, and in the
/// draft until then.
fn job_changes(client: &OrganizerClient, member: OrganizationMemberId) -> bool {
    if let Some(commitment) = &client.commitment {
        let order = &commitment.command.meeting;
        return order.full_time.contains(&member) || order.back_to_work.contains(&member);
    }
    client.draft.as_ref().is_some_and(|draft| {
        draft.meeting_full_time.contains(&member) || draft.meeting_back_to_work.contains(&member)
    })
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
        || (ordered.len() < ORGANIZER_MEETING_ORDER_MAX_ITEMS
            && support_short(client, view, member).is_none())
}

/// How much we are short of to pay support for `member`, beside the support already ordered: the meeting pays from the
/// cash we hold as the period opens. None where it is covered, or where the view doesn't read our account.
pub(super) fn support_short(
    client: &OrganizerClient,
    view: &OrganizerView,
    member: OrganizationMemberId,
) -> Option<i128> {
    let cash = super::act_costs::cash(view)?.max(0);
    let ordered = answerable(view.meeting.as_ref()?)
        .filter(|taken| {
            taken.member == member
                || support_answer(client, taken.member) == DetentionAnswer::PaySupport
        })
        .try_fold(0_i128, |sum, taken| sum.checked_add(taken.support_micros))?;
    ordered.checked_sub(cash).filter(|short| *short > 0)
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

/// The reading of the meeting for the viewed period: the locals, the coalition, and how the
/// answers on the cards add up.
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
    let mut text = format!(
        "{}\n{}\n\n",
        super::membership::locals(view, &client.locals),
        super::membership::coalition(view, &client.allies)
    );
    append_agenda(&mut text, client, notice);
    append_detentions(&mut text, client, view, notice);
    append_cold(&mut text, notice);
    append_learning(&mut text, client, notice);
    if let Some(line) = super::members_hours::plan_line(client) {
        let _ = write!(text, "\n\n{line}");
    }
    if god_mode == GodMode::On {
        append_rules(&mut text);
    }
    text
}

fn append_agenda(text: &mut String, client: &OrganizerClient, notice: &OrganizerMeetingNotice) {
    if notice.items.is_empty() {
        text.push_str("No act of a member is raised at the next meeting.");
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
        "Agenda · {} to answer\nYour answers · struggle over {struggled} · let {slid} slide",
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
    let paid: Vec<_> = answerable(notice)
        .filter(|taken| support_answer(client, taken.member) == DetentionAnswer::PaySupport)
        .collect();
    let waiting = answerable(notice).count();
    let _ = write!(text, "\n\nDetentions · {waiting} to answer");
    if waiting > 0 {
        let _ = write!(
            text,
            "\nYour answers · pay support for {} · absorb {}",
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
                human_numbers::money(ordered)
            );
        }
        text.push_str(
            "\nA detention you do not answer is absorbed. Support is paid at the meeting from our own money. If the money does not cover it, or the member is already free, the loss is absorbed.",
        );
    }
    for taken in notice
        .detentions
        .iter()
        .filter(|taken| taken.answer.is_some())
    {
        let _ = write!(
            text,
            "\n\n{}\n{}",
            super::detention::taken_words(taken, view.period),
            super::detention::answer_words(taken)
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

fn append_learning(text: &mut String, client: &OrganizerClient, notice: &OrganizerMeetingNotice) {
    let _ = write!(text, "\n\n{}", super::cadre::standing(notice));
    for row in &notice.learners {
        let _ = write!(
            text,
            "\n{}: {}",
            row.member.party_name(),
            super::cadre::missing(row).join(" ")
        );
    }
    if let Some(member) = named_to_learn(client) {
        let _ = write!(
            text,
            "\n{} is named to begin at the next meeting.",
            member.party_name()
        );
    }
    if let Some(line) = client
        .view
        .as_ref()
        .and_then(|view| super::cadre::upkeep(view, notice, |member| job_changes(client, member)))
    {
        let _ = write!(text, "\n{line}");
    }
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

/// Whether the control shows the answer that stands for its item or its member's detention.
pub(super) fn control_selected(action: OrganizerAction, client: &OrganizerClient) -> bool {
    match action {
        OrganizerAction::MeetingAnswer(item, choice) => answer(client, item) == choice,
        OrganizerAction::DetentionAnswer(member, answer) => {
            support_answer(client, member) == answer
        }
        OrganizerAction::Train(member) => named_to_learn(client) == Some(member),
        OrganizerAction::Job(member) => job_changes(client, member),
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
