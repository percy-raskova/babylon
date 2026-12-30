//! City PD's detention of a member, as the organization's own record shows it (ADR344 R1,
//! PER-403).
//!
//! A detention that begins in the live period pauses play and opens this reading once. It says
//! who was taken, for how long, and whose contacts went cold and until when. It reads only the
//! committed organizer view of the live period, and it gives no sign of whom City PD watches:
//! the view carries none.
use super::ending::Opened;
use super::meeting;
use super::ui::OrganizerAction;
use super::{OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::navigation::{Navigation, Workspace};
use crate::observer::ObserverSession;
use babylon_persistence::runtime_session::{OrganizerMeetingNotice, OrganizerView};
use babylon_practice_contract::{
    DetentionAnswer, OrganizerColdContactsNotice, OrganizerDetentionNotice,
};
use bevy::prelude::*;
use std::fmt::Write as _;
use uuid::Uuid;

/// The title of the reading, and the label of the board's control that reopens it.
pub(super) const TITLE: &str = "City PD detention";

/// The decision question the reading answers (UI-10).
pub(super) const QUESTION: &str = "What did we lose, for how long?";

/// Whether the board offers the reading: the live notice names a detention or cold contacts.
pub(super) fn has_entry(client: &OrganizerClient, session: &ObserverSession) -> bool {
    meeting::notice(client, session)
        .is_some_and(|notice| !notice.detentions.is_empty() || !notice.cold.is_empty())
}

/// Whether the board's control for the reading is shown now, or `None` for any other control.
pub(super) fn control_visible(
    action: OrganizerAction,
    client: &OrganizerClient,
    session: &ObserverSession,
    open: OrganizerInspector,
) -> Option<bool> {
    (action == OrganizerAction::Inspect(OrganizerInspector::Detention))
        .then(|| open.lists_boards() && has_entry(client, session))
}

fn detentions(view: &OrganizerView) -> &[OrganizerDetentionNotice] {
    view.meeting
        .as_ref()
        .map_or(&[], |notice| notice.detentions.as_slice())
}

/// Whether `next`, the view of the live period `period`, shows a detention that begins in that
/// period and that `previous`, the view the organizer last read, did not show.
pub(super) fn is_new(previous: Option<&OrganizerView>, next: &OrganizerView, period: u64) -> bool {
    detentions(next).iter().any(|taken| {
        taken.from_period == period
            && !previous
                .into_iter()
                .flat_map(detentions)
                .any(|seen| (seen.member, seen.from_period) == (taken.member, taken.from_period))
    })
}

/// What the message line says when a new detention pauses play.
pub(super) fn pause_message(view: Option<&OrganizerView>, period: u64) -> String {
    format!(
        "Play paused: City PD detained {} in period {period}. Read the City PD detention notice.",
        taken_in(view, period)
    )
}

/// How many of our members were taken in `period`: "one of our members", "2 of our members".
pub(super) fn taken_in(view: Option<&OrganizerView>, period: u64) -> String {
    let count = view
        .into_iter()
        .flat_map(detentions)
        .filter(|taken| taken.from_period == period)
        .count();
    match count {
        0 | 1 => "one of our members".into(),
        many => format!("{} of our members", human_numbers::grouped(many as u128)),
    }
}

fn counted_members(count: usize) -> String {
    format!(
        "{} {}",
        human_numbers::grouped(count as u128),
        if count == 1 { "member" } else { "members" }
    )
}

/// Where a detention stands in `period`: how much longer the member is held, and the first
/// period they are free.
fn standing(taken: &OrganizerDetentionNotice, period: u64) -> String {
    if taken.held {
        let left = taken.release_period.saturating_sub(period);
        format!(
            "held for {left} more {}, counting this one · free again in period {}",
            if left == 1 { "period" } else { "periods" },
            taken.release_period
        )
    } else if period < taken.from_period {
        format!(
            "held from period {} · free again in period {}",
            taken.from_period, taken.release_period
        )
    } else {
        format!("free again since period {}", taken.release_period)
    }
}

/// One detention: who was taken, from which period, for how much longer, and the release.
pub(super) fn taken_words(taken: &OrganizerDetentionNotice, period: u64) -> String {
    format!(
        "{} · taken in period {} · {}",
        taken.member.party_name(),
        taken.from_period,
        standing(taken, period)
    )
}

/// Why nothing can be paid for a member in federal custody (ADR347 C.7).
pub(super) const NO_SUPPORT: &str =
    "A federal court holds them, and no money can free them sooner. The meeting can only absorb the loss.";

/// What support costs for a member who had no hours to give: the price is their hours at the force's rate.
pub(super) const FREE_SUPPORT: &str = "support costs nothing, because they had no hours to give us";

/// Whether support could still free the member sooner: one free again by the meeting that answers gains nothing.
pub(super) const fn frees_sooner(taken: &OrganizerDetentionNotice) -> bool {
    taken.release_period > taken.meeting_period
}

/// Why support would change nothing.
pub(super) const FREE_ANYWAY: &str =
    "They're free again by our next meeting, so there's nothing to pay for.";

/// What support does and what it costs, on the meeting's card.
pub(super) fn support_offer(taken: &OrganizerDetentionNotice) -> String {
    if taken.support_micros == 0 {
        return "Support frees them one period sooner and costs nothing, because they had no hours to give us.".into();
    }
    format!(
        "Support costs {} and frees them one period sooner.",
        human_numbers::money(taken.support_micros)
    )
}

/// What the meeting does or did about one detention, with the price of support.
pub(super) fn answer_words(taken: &OrganizerDetentionNotice) -> String {
    let price = human_numbers::money(taken.support_micros);
    match taken.answer {
        None if taken.no_support.is_some() => NO_SUPPORT.into(),
        None if !frees_sooner(taken) => FREE_ANYWAY.into(),
        None if taken.support_micros == 0 => format!(
            "The meeting of period {} answers it: {FREE_SUPPORT}, and it frees them one period sooner.",
            taken.meeting_period
        ),
        None => format!(
            "The meeting of period {} answers it: pay support of {price} to free them one period sooner, or absorb the loss.",
            taken.meeting_period
        ),
        Some(DetentionAnswer::PaySupport) if taken.support_micros == 0 => format!(
            "The meeting of period {} gave support, which freed them one period sooner.",
            taken.meeting_period
        ),
        Some(DetentionAnswer::PaySupport) => format!(
            "The meeting of period {} paid support of {price}, which freed them one period sooner.",
            taken.meeting_period
        ),
        Some(DetentionAnswer::Absorb) => format!(
            "The meeting of period {} absorbed the loss and paid nothing.",
            taken.meeting_period
        ),
    }
}

/// One member's cold contacts: whose, through which household, since when and until when. The
/// view has no name for a household, so the line says only that it is one.
pub(super) fn cold_words(row: &OrganizerColdContactsNotice) -> String {
    format!(
        "{} · one household · quiet since period {} · open again in period {}",
        row.member.party_name(),
        row.from_period,
        row.thaw_period
    )
}

/// What cold contacts cost, in the contract's terms.
pub(super) const COLD_RULE: &str = "While a member's contacts are quiet, we get no hours through that household for a visit or another practice, even if the member is free sooner.";

fn append_taken(text: &mut String, notice: &OrganizerMeetingNotice, period: u64) {
    if notice.detentions.is_empty() {
        text.push_str("TAKEN\nCity PD holds none of our members.\n");
        return;
    }
    let _ = writeln!(text, "TAKEN · {}", counted_members(notice.detentions.len()));
    for taken in &notice.detentions {
        let _ = writeln!(
            text,
            "{}\n{}",
            taken_words(taken, period),
            answer_words(taken)
        );
    }
    text.push_str("A member City PD holds gives the organization no hours.\n");
}

fn append_cold(text: &mut String, notice: &OrganizerMeetingNotice) {
    if notice.cold.is_empty() {
        text.push_str("\nCONTACTS GONE COLD\nNo member's contacts are quiet.");
        return;
    }
    let _ = write!(
        text,
        "\nCONTACTS GONE COLD · {}",
        counted_members(notice.cold.len())
    );
    for row in &notice.cold {
        let _ = write!(text, "\n{}", cold_words(row));
    }
    let _ = write!(text, "\n{COLD_RULE}");
}

/// The body of the reading.
pub(super) fn reading(client: &OrganizerClient, session: &ObserverSession) -> String {
    let Some(view) = client
        .view
        .as_ref()
        .filter(|_| client.campaign == Some(*session.campaign.as_uuid()))
    else {
        return "No detention notice is available.".into();
    };
    let Some(notice) = &view.meeting else {
        return "This campaign keeps no organization book, so the view carries no detention of a member.".into();
    };
    if meeting::notice(client, session).is_none() {
        return "The detention notice belongs to the live period. Return Live to read it.".into();
    }
    if notice.detentions.is_empty() && notice.cold.is_empty() {
        return "City PD holds none of our members, and no member's contacts are quiet.".into();
    }
    let mut text = format!("{QUESTION}\n\n{TITLE} · read at period {}\n\n", view.period);
    append_taken(&mut text, notice, view.period);
    append_cold(&mut text, notice);
    text
}

/// Opens the notice once for a live period in which a detention begins, through the board's
/// own action.
///
/// The campaign and period it opened for are remembered when the reading shows, so a notice
/// the player closes stays closed.
pub(super) fn open_when_detained(
    client: Res<OrganizerClient>,
    session: Res<ObserverSession>,
    position: Navigation,
    decided: Res<Opened>,
    mut opened_for: Local<Option<(Uuid, u64)>>,
    mut actions: MessageWriter<OrganizerAction>,
) {
    // What was won or lost is read before what the police did in the same turn.
    if decided.is_due(&client, &session) {
        return;
    }
    let Some(notice) = meeting::notice(&client, &session) else {
        return;
    };
    let period = session.durable_tick;
    if !notice
        .detentions
        .iter()
        .any(|taken| taken.from_period == period)
    {
        return;
    }
    let key = (*session.campaign.as_uuid(), period);
    if *opened_for == Some(key) {
        return;
    }
    if position.inspector() == OrganizerInspector::Detention {
        *opened_for = Some(key);
    } else if position.world_live()
        && !position.touring()
        && position.workspace() == Some(Workspace::Organizer)
        && position.inspector() == OrganizerInspector::Closed
    {
        actions.write(OrganizerAction::Inspect(OrganizerInspector::Detention));
    }
}
