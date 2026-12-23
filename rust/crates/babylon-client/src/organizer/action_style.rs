//! Semantic action accents with separate disabled, selected and pointer states.

use super::resource_hud;
use super::ui::OrganizerAction;
use crate::observer_theme as theme;
use babylon_persistence::runtime_session::OrganizerChoice;
use bevy::prelude::Color;

pub(super) fn choice(choice: OrganizerChoice) -> Color {
    match choice {
        OrganizerChoice::Inquiry(_) => resource_hud::CYAN,
        OrganizerChoice::Reinforce
        | OrganizerChoice::OrganizeAt { .. }
        | OrganizerChoice::MeetTenants { .. }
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
        | OrganizerChoice::CallStrike { .. } => resource_hud::VIOLET,
        OrganizerChoice::Collect | OrganizerChoice::LocalAid | OrganizerChoice::RemoteAid => {
            resource_hud::GREEN
        }
        OrganizerChoice::Hold
        | OrganizerChoice::PauseStanding
        | OrganizerChoice::ResumeStanding
        | OrganizerChoice::WithdrawStrike
        | OrganizerChoice::EndRentStrike { .. }
        | OrganizerChoice::SendMembers { .. } => theme::GRAY,
    }
}

pub(super) fn accent(action: OrganizerAction) -> Color {
    match action {
        OrganizerAction::Choose(selected) => choice(selected),
        OrganizerAction::Confirm | OrganizerAction::Review => resource_hud::GREEN,
        OrganizerAction::Advance | OrganizerAction::KeepPlaying => resource_hud::GOLD,
        _ => theme::GRAY,
    }
}
