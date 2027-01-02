//! When the page of the head of the empire is offered, and what it is made from.

use super::Head;
use crate::observer::ObserverSession;
use crate::organizer::ui::OrganizerAction;
use crate::organizer::{abroad, strike_fund, OrganizerClient, OrganizerInspector};

/// The title of the page, and the label of the board's control that opens it.
pub(in crate::organizer) const TITLE: &str = "The head of the empire";

/// What the page shows of the live period.
pub(super) fn head(client: &OrganizerClient, session: &ObserverSession) -> Option<Head> {
    strike_fund::live_view(client, session)?;
    Head::of(abroad::page_at(client, session.viewed_tick)?)
}

/// Whether the board offers the page: a period has closed, and people here were paid in it.
pub(in crate::organizer) fn has_entry(client: &OrganizerClient, session: &ObserverSession) -> bool {
    head(client, session).is_some()
}

/// Whether the board's control for the page is shown now, or `None` for any other control.
pub(in crate::organizer) fn control_visible(
    action: OrganizerAction,
    client: &OrganizerClient,
    session: &ObserverSession,
    open: OrganizerInspector,
) -> Option<bool> {
    (action == OrganizerAction::Inspect(OrganizerInspector::Empire)).then(|| {
        (open.lists_boards() || open == OrganizerInspector::Abroad) && has_entry(client, session)
    })
}

/// The words of the page where it has nothing to draw.
pub(in crate::organizer) fn reading(client: &OrganizerClient, session: &ObserverSession) -> String {
    if has_entry(client, session) {
        String::new()
    } else {
        "Imperial rent is read at the live period, once a period has closed.".into()
    }
}
