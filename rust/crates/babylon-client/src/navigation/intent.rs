//! The `Navigate` message: every intent to move in the tree.

use bevy::prelude::*;

use crate::map::UsState;

use super::place::Place;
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
    /// The kind a popover is; `None` for the closed popover and for the interface tour.
    #[must_use]
    pub const fn of(popover: Popover) -> Option<Self> {
        match popover {
            Popover::TimeControls => Some(Self::TimeControls),
            Popover::LensPicker => Some(Self::LensPicker),
            // The tour is not a popover that a control toggles.
            Popover::None | Popover::InterfaceTour => None,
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
    /// The game is entered whether or not the session can continue, as the client did before
    /// the tree existed. Send it only while the comparison page shows.
    ComparisonInvalidated,
    /// Quit: the game shows its pause menu. Elsewhere it changes nothing.
    Quit,
    /// Open this popover over the live world, or close it when it is already open. The
    /// interface tour refuses it.
    TogglePopover(PopoverKind),
    /// Close the popover over the live world. The interface tour refuses it.
    ClosePopover,
    /// Leave the in-game settings for the live world, where the interface tour then replays.
    ReplayInterfaceTour,
    /// Show the interface tour over the live world. It replaces an open popover.
    OpenInterfaceTour,
    /// Close the interface tour.
    CloseInterfaceTour,
    /// Be in this workspace with this rail. Only a game allows it. Entering a workspace
    /// another way gives its rail the default.
    Show(Place),
    /// Open this state on the map, over the country or from another state.
    OpenState(UsState),
    /// Close the state open on the map: the whole country shows again.
    CloseState,
    /// Turn the plate of the class workspace to its next side. Only that workspace, with a live
    /// world, allows it.
    TurnPlate,
    /// Be in the class workspace on the side of its plate that shows what ties a county to other
    /// places. Only a live world allows it.
    ShowTies,
    /// Be at the share market, on the page of one company. Only a live world allows it.
    ShowCompany,
    /// Go from the page of one company back to every company.
    ShowEveryCompany,
    /// The player switches to the other view. The reducer re-keys the session, which pauses
    /// playback and invalidates its reads, and the `Perspective` state follows in that step.
    SwitchPerspective,
}
