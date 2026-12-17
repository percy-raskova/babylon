//! Withdraw the accepted ruling that waits for the next period.
//!
//! An accepted ruling stays fixed until its period commits. Withdrawing it before then deletes it
//! whole, so the player can review and confirm another, and a ruling the next advance refuses
//! never holds the campaign. The control sits on the board beside "Review choice", under the
//! choice marked ACCEPTED.
use super::{OrganizerClient, RequestKind};
use crate::observer::{ObserverSession, SessionPhase};
use babylon_persistence::runtime_session::OrganizerCommitment;

/// Whether the player can withdraw the accepted ruling now: one waits for the period after the
/// live committed one, and no other request or advance is under way.
pub(super) fn enabled(client: &OrganizerClient, session: &ObserverSession) -> bool {
    session.organizer_enabled
        && session.phase == SessionPhase::Ready
        && session.viewed_tick == session.durable_tick
        && !session.quit_requested
        && !session.lifecycle_pending()
        && !session.advance_pending()
        && !session.organizer_control_pending()
        && client.pending.is_none()
        && client.commitment.as_ref().is_some_and(|ruling| {
            session.durable_tick.checked_add(1) == Some(ruling.resolves_period)
        })
}

/// Ask the runtime to withdraw the accepted ruling the player sees.
pub(super) fn request(client: &mut OrganizerClient, session: &mut ObserverSession) {
    if !enabled(client, session) {
        return;
    }
    let command = client
        .commitment
        .as_ref()
        .map(|ruling| ruling.command.clone());
    client.queue(session, RequestKind::Withdraw, command);
}

/// The line the player reads once the runtime has withdrawn `ruling`.
pub(super) fn withdrawn_message(ruling: &OrganizerCommitment) -> String {
    format!(
        "Ruling withdrawn · choose and confirm another to resolve P{}",
        ruling.resolves_period
    )
}

#[cfg(test)]
#[path = "withdraw_tests.rs"]
mod tests;
