//! Semantic action accents with separate disabled, selected and pointer states.

use super::ui::OrganizerAction;
use babylon_interface::theme::{CardStock, ColorToken, Glyph};
use babylon_persistence::runtime_session::OrganizerChoice;

pub(super) fn choice(choice: OrganizerChoice) -> ColorToken {
    match choice {
        OrganizerChoice::Inquiry(_) => ColorToken::EvDerived,
        OrganizerChoice::Reinforce
        | OrganizerChoice::OrganizeAt { .. }
        | OrganizerChoice::MeetTenants { .. }
        | OrganizerChoice::MeetOwners { .. }
        | OrganizerChoice::StandAtDoors { .. }
        | OrganizerChoice::TakeIn
        | OrganizerChoice::CallRentStrike { .. }
        | OrganizerChoice::Agitate { .. }
        | OrganizerChoice::Engage(_)
        | OrganizerChoice::DeclareDoctrine { .. }
        | OrganizerChoice::DeclareCampaign { .. }
        | OrganizerChoice::FileCandidacy { .. }
        | OrganizerChoice::Canvass { .. }
        | OrganizerChoice::MoveBill { .. }
        | OrganizerChoice::InviteToHearing(_)
        | OrganizerChoice::ReviewContact(_)
        | OrganizerChoice::CallStrike { .. } => ColorToken::Violet,
        OrganizerChoice::Collect | OrganizerChoice::LocalAid | OrganizerChoice::RemoteAid => {
            ColorToken::EvObserved
        }
        OrganizerChoice::Hold
        | OrganizerChoice::PauseStanding
        | OrganizerChoice::ResumeStanding
        | OrganizerChoice::WithdrawStrike
        | OrganizerChoice::EndRentStrike { .. }
        | OrganizerChoice::SendMembers { .. }
        | OrganizerChoice::SendToPrison { .. } => ColorToken::Chrome3,
    }
}

/// The glyph of a practice: what is done, told without a word.
pub(super) const fn glyph(choice: OrganizerChoice) -> Glyph {
    match choice {
        OrganizerChoice::Inquiry(_) => Glyph::Lens,
        OrganizerChoice::Reinforce
        | OrganizerChoice::OrganizeAt { .. }
        | OrganizerChoice::ReviewContact(_) => Glyph::People,
        OrganizerChoice::Agitate { .. } => Glyph::Megaphone,
        OrganizerChoice::Engage(_) => Glyph::Barricade,
        OrganizerChoice::DeclareDoctrine { .. } => Glyph::Book,
        OrganizerChoice::DeclareCampaign { .. } => Glyph::Flag,
        OrganizerChoice::FileCandidacy { .. } => Glyph::BallotBox,
        OrganizerChoice::Canvass { .. } | OrganizerChoice::StandAtDoors { .. } => Glyph::Door,
        OrganizerChoice::MoveBill { .. } => Glyph::Scroll,
        OrganizerChoice::InviteToHearing(_) => Glyph::Microphone,
        OrganizerChoice::MeetTenants { .. }
        | OrganizerChoice::MeetOwners { .. }
        | OrganizerChoice::TakeIn => Glyph::House,
        OrganizerChoice::CallStrike { .. } | OrganizerChoice::CallRentStrike { .. } => {
            Glyph::BrokenGear
        }
        OrganizerChoice::Collect => Glyph::Tin,
        OrganizerChoice::LocalAid => Glyph::Bowl,
        OrganizerChoice::RemoteAid => Glyph::Crate,
        OrganizerChoice::Hold => Glyph::Hourglass,
        OrganizerChoice::PauseStanding => Glyph::Pause,
        OrganizerChoice::ResumeStanding => Glyph::Resume,
        OrganizerChoice::WithdrawStrike | OrganizerChoice::EndRentStrike { .. } => Glyph::TurnBack,
        OrganizerChoice::SendMembers { .. } | OrganizerChoice::SendToPrison { .. } => Glyph::Escort,
    }
}

/// What the card of a practice is printed on: what we find out is written on an index card, what goes
/// before a body of the State is drawn up as a bill, what goes to the street is a handbill, a line we
/// study is a pamphlet, and the rest of the work is a ticket.
pub(super) const fn stock(choice: OrganizerChoice) -> CardStock {
    match choice {
        OrganizerChoice::Inquiry(_) | OrganizerChoice::ReviewContact(_) => CardStock::Index,
        OrganizerChoice::DeclareCampaign { .. }
        | OrganizerChoice::FileCandidacy { .. }
        | OrganizerChoice::MoveBill { .. } => CardStock::Bill,
        OrganizerChoice::Agitate { .. } | OrganizerChoice::Engage(_) => CardStock::Handbill,
        OrganizerChoice::DeclareDoctrine { .. } => CardStock::Pamphlet,
        _ => CardStock::Ticket,
    }
}

pub(super) fn accent(action: OrganizerAction) -> ColorToken {
    match action {
        OrganizerAction::Choose(selected) => choice(selected),
        OrganizerAction::Confirm | OrganizerAction::Review => ColorToken::EvObserved,
        OrganizerAction::Advance | OrganizerAction::KeepPlaying => ColorToken::Gold,
        _ => ColorToken::Chrome3,
    }
}
