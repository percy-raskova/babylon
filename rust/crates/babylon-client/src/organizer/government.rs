//! The Government reading (ADR364; elections and government design G.3, D, L.3): who holds the
//! county, what law is in force over us, and what our seats can do this period.
//!
//! Its cards (`government_cards`) carry what our seats can do, the law the game follows and the county's money. The
//! record under them holds the last roll call seat by seat, the lapses, and the county's ledger, which a seat opens.
//!
//! It reads the government page of the viewed period (`government_read`): the known-only page on
//! the organizer's snapshot, or god mode's full page. A value the page does not hold is stated as
//! not known, by name (UI-07).
use super::government_read;
use super::government_words::{self as words, Names};
use super::ui::OrganizerAction;
use super::{OrganizerClient, OrganizerInspector};
use crate::navigation::{GodMode, Perspective};
use crate::observer::ObserverSession;
use babylon_persistence::national_economy::government::CountyGovernmentPage;
use babylon_practice_contract::OrganizerChoice;

/// The title of the reading, and the label of the board's control that opens it.
pub(super) const TITLE: &str = "Government";

/// The decision question the reading answers (UI-10).
pub(super) const QUESTION: &str =
    "Who holds the county, what law is in force over us, and what can our seats do this period?";

/// Whether the board offers the reading: a government page of the viewed period.
pub(super) fn has_entry(client: &OrganizerClient, session: &ObserverSession) -> bool {
    client.campaign == Some(*session.campaign.as_uuid())
        && client
            .government
            .as_ref()
            .is_some_and(|page| page.period == session.viewed_tick)
}

/// Whether one of the reading's controls is shown now, or `None` for any other control: the
/// board's control that opens it, and, while it is open at the live period, moving a bill.
pub(super) fn control_visible(
    action: OrganizerAction,
    client: &OrganizerClient,
    session: &ObserverSession,
    open: OrganizerInspector,
) -> Option<bool> {
    match action {
        OrganizerAction::Inspect(OrganizerInspector::Government) => {
            Some(open.lists_boards() && has_entry(client, session))
        }
        OrganizerAction::Choose(OrganizerChoice::MoveBill { .. })
            if open == OrganizerInspector::Government =>
        {
            Some(super::strike_fund::live_view(client, session).is_some())
        }
        _ => None,
    }
}

/// The names `page` gives its organizations, with ours as us.
pub(super) fn names<'a>(
    client: &'a OrganizerClient,
    session: &ObserverSession,
    page: &CountyGovernmentPage,
) -> Names<'a> {
    let ours = client.view_in(session).map(|view| view.actor_id);
    Names::of(page, ours, client.county_review.as_ref())
}

/// The record under the cards: which page it is, the commission's votes seat by seat, and the county's ledger line by
/// line, which a seat opens.
pub(super) fn reading(
    client: &OrganizerClient,
    session: &ObserverSession,
    view_shown: Perspective,
    god_mode: GodMode,
) -> String {
    let (page, shown) = match government_read::page(client, session, view_shown, god_mode) {
        Ok(found) => found,
        Err(words) => return words,
    };
    let mut text = format!(
        "THE RECORD · read at period {} · {}",
        page.period,
        shown.badge()
    );
    words::business(&mut text, page, names(client, session, page));
    words::ledger(&mut text, page);
    text
}
