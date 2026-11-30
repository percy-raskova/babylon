//! The `Navigate` message: every intent to move in the tree.

use bevy::prelude::*;

use super::state::{Popover, TitleMenu};

/// A title page that Home opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitlePage {
    /// The list of saved games.
    SavedGames,
    /// The list of observer campaigns.
    Campaigns,
    /// The settings page.
    Settings,
}

impl From<TitlePage> for TitleMenu {
    fn from(page: TitlePage) -> Self {
        match page {
            TitlePage::SavedGames => Self::SavedGames,
            TitlePage::Campaigns => Self::Campaigns,
            TitlePage::Settings => Self::Settings,
        }
    }
}

/// A popover that the live world can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopoverKind {
    /// The time controls.
    TimeControls,
    /// The lens picker.
    LensPicker,
}

impl From<PopoverKind> for Popover {
    fn from(kind: PopoverKind) -> Self {
        match kind {
            PopoverKind::TimeControls => Self::TimeControls,
            PopoverKind::LensPicker => Self::LensPicker,
        }
    }
}

impl PopoverKind {
    /// The kind a popover is; `None` for the closed popover.
    #[must_use]
    pub const fn of(popover: Popover) -> Option<Self> {
        match popover {
            Popover::TimeControls => Some(Self::TimeControls),
            Popover::LensPicker => Some(Self::LensPicker),
            Popover::None => None,
        }
    }
}

/// One intent to move in the state tree.
///
/// The reducer applies the intents of a frame in the order sent. An intent
/// that no row of the table allows from the current position changes nothing
/// and is counted in `NavigationRefusals`.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Navigate {
    /// Leave the warning for the introduction.
    ContinueWarning,
    /// Leave the introduction for the title's home page.
    FinishIntro,
    /// Open a page from the title's home page.
    OpenTitlePage(TitlePage),
    /// Go one step back: a title page to Home, the comparison to the saved games, or in-game
    /// settings to the pause menu.
    Back,
    /// Start a campaign from the title.
    BeginLaunch,
    /// The launch finished and the game starts.
    LaunchReady,
    /// The launch failed and the title returns to idle.
    LaunchFailed,
    /// Return from the title to the loaded game.
    ContinueGame,
    /// Open the pause menu, or close it when the session can continue.
    TogglePause,
    /// Open the in-game settings from the pause menu.
    OpenGameSettings,
    /// Go from the pause menu to the title's home page, keeping the world.
    MainMenu,
    /// Go from the game to the title's campaigns page, keeping the world.
    ObserverCampaigns,
    /// Open the comparison from the saved games.
    Compare,
    /// The comparison closes because the session's context changed under it (a campaign,
    /// perspective, committed period or generation). The title enters the game.
    ///
    /// This keeps today's fall-through: the comparison page cleared its flag and left the menu
    /// closed, so the opening's `advance` entered the game whether or not the session could
    /// continue. It is not a transition the plan's table listed; the controller has reported
    /// it as a finding. Send it only while the comparison page shows.
    ComparisonInvalidated,
    /// Quit: the game shows its pause menu. Elsewhere it changes nothing.
    Quit,
    /// Open this popover over the live world, or close it when it is already open.
    TogglePopover(PopoverKind),
    /// Close the popover over the live world.
    ClosePopover,
}
