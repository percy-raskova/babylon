//! The board's entries for the readings that open from their own control: whether each control
//! is shown, and whether its reading has anything to read. The interface module asks here once
//! for all of them. It also says which readings stay open over a period of the past.
use super::ui::OrganizerAction;
use super::{
    abroad, campaign, closing_report, contact, contradictions, county_vote, detention, doctrine,
    election_notice, empire, ending, government, land, nations, off_the_books, organize_sites,
    prisons, strike_fund, strike_over, strike_sites, tenants, OrganizerClient, OrganizerInspector,
};
use crate::observer::ObserverSession;

/// Whether the control of one of these readings is shown now, or `None` for any other control.
pub(super) fn control_visible(
    action: OrganizerAction,
    client: &OrganizerClient,
    session: &ObserverSession,
    open: OrganizerInspector,
) -> Option<bool> {
    // The cards of what was decided, and those of the government, lead to the boards, which offer their own controls
    // only from the home screen.
    if let OrganizerAction::Inspect(reading) = action {
        if ending::is_page(open) || open == OrganizerInspector::Government {
            // A reading that is not one of these, like the county's ledger, is always there to open.
            return Some(has_entry(reading, client, session).unwrap_or(true));
        }
    }
    closing_report::control_visible(action, session, open)
        .or_else(|| strike_fund::control_visible(action, client, session, open))
        .or_else(|| strike_sites::control_visible(action, client, session, open))
        .or_else(|| organize_sites::control_visible(action, client, session, open))
        .or_else(|| tenants::control_visible(action, client, session, open))
        .or_else(|| off_the_books::control_visible(action, client, session, open))
        .or_else(|| detention::control_visible(action, client, session, open))
        .or_else(|| campaign::control_visible(action, client, session, open))
        .or_else(|| government::control_visible(action, client, session, open))
        .or_else(|| election_notice::control_visible(action, client, session, open))
        .or_else(|| strike_over::control_visible(action, client, session, open))
        .or_else(|| county_vote::control_visible(action, client, session, open))
        .or_else(|| contact::control_visible(action, client, session, open))
        .or_else(|| abroad::control_visible(action, client, session, open))
        .or_else(|| empire::control_visible(action, client, session, open))
        .or_else(|| prisons::control_visible(action, client, session, open))
        .or_else(|| land::control_visible(action, client, session, open))
        .or_else(|| contradictions::control_visible(action, client, session, open))
        .or_else(|| nations::control_visible(action, client, session, open))
}

/// Whether `reading` has something to read now, or `None` for a reading that is not one of these.
pub(super) fn has_entry(
    reading: OrganizerInspector,
    client: &OrganizerClient,
    session: &ObserverSession,
) -> Option<bool> {
    match reading {
        OrganizerInspector::ClosingReport => Some(closing_report::has_entry(session)),
        OrganizerInspector::StrikeFund => Some(strike_fund::has_entry(client, session)),
        OrganizerInspector::StrikeOver => Some(strike_over::has_entry(client, session)),
        OrganizerInspector::CountyVote => Some(county_vote::has_entry(client, session)),
        OrganizerInspector::StrikeSites => Some(strike_sites::has_entry(client, session)),
        OrganizerInspector::OrganizeSites => Some(organize_sites::has_entry(client, session)),
        OrganizerInspector::Tenants => Some(tenants::has_entry(client, session)),
        OrganizerInspector::OffTheBooks => Some(off_the_books::has_entry(client, session)),
        OrganizerInspector::Detention => Some(detention::has_entry(client, session)),
        OrganizerInspector::Doctrine => Some(doctrine::has_entry(client, session)),
        OrganizerInspector::Campaign => Some(campaign::has_entry(client, session)),
        OrganizerInspector::Government => Some(government::has_entry(client, session)),
        OrganizerInspector::Election => Some(election_notice::has_entry(client, session)),
        OrganizerInspector::Contact => Some(contact::has_entry(client, session)),
        OrganizerInspector::Abroad => Some(abroad::has_entry(client, session)),
        OrganizerInspector::Empire => Some(empire::has_entry(client, session)),
        OrganizerInspector::Prisons | OrganizerInspector::PrisonRoll => {
            Some(prisons::has_entry(client, session))
        }
        OrganizerInspector::Land => Some(land::has_entry(client, session)),
        OrganizerInspector::Contradictions => Some(contradictions::has_entry(client, session)),
        OrganizerInspector::Nations => Some(nations::has_entry(client, session)),
        _ => None,
    }
}

/// Whether `action` opens a reading whose control the board shows and hides by its entry.
pub(super) const fn has_own_control(action: OrganizerAction) -> bool {
    matches!(
        action,
        OrganizerAction::Inspect(
            OrganizerInspector::Hearing
                | OrganizerInspector::Meeting
                | OrganizerInspector::ClosingReport
                | OrganizerInspector::StrikeFund
                | OrganizerInspector::StrikeOver
                | OrganizerInspector::CountyVote
                | OrganizerInspector::StrikeSites
                | OrganizerInspector::OrganizeSites
                | OrganizerInspector::Tenants
                | OrganizerInspector::OffTheBooks
                | OrganizerInspector::Detention
                | OrganizerInspector::Campaign
                | OrganizerInspector::Government
                | OrganizerInspector::Election
                | OrganizerInspector::Contact
                | OrganizerInspector::Abroad
                | OrganizerInspector::Empire
                | OrganizerInspector::Prisons
                | OrganizerInspector::PrisonRoll
                | OrganizerInspector::Land
                | OrganizerInspector::Contradictions
                | OrganizerInspector::Nations
        )
    )
}

/// Whether `reading` closes when the player picks a practice in it: the readings whose rows draft one.
pub(super) const fn closes_on_choice(reading: OrganizerInspector) -> bool {
    matches!(
        reading,
        OrganizerInspector::Direction
            | OrganizerInspector::Practices
            | OrganizerInspector::Hearing
            | OrganizerInspector::Doctrine
            | OrganizerInspector::StrikeSites
            | OrganizerInspector::OrganizeSites
            | OrganizerInspector::Tenants
            | OrganizerInspector::OffTheBooks
            | OrganizerInspector::Campaign
            | OrganizerInspector::Government
            | OrganizerInspector::Prisons
            | OrganizerInspector::PrisonRoll
            | OrganizerInspector::CountyRoster
            | OrganizerInspector::Contact
    )
}

/// Whether `reading` stays open while the organizer views a period of the past. Every other
/// reading belongs to the live period.
pub(super) fn in_history(reading: OrganizerInspector) -> bool {
    matches!(
        reading,
        OrganizerInspector::Evidence
            | OrganizerInspector::Receipts
            | OrganizerInspector::Notes
            | OrganizerInspector::Hearing
            | OrganizerInspector::CountyLedger
            | OrganizerInspector::CountyRoster
            | OrganizerInspector::CountySession
            | OrganizerInspector::FoodRun
            | OrganizerInspector::ClosingReport
            | OrganizerInspector::Government
            | OrganizerInspector::Election
            | OrganizerInspector::Events
    )
}
