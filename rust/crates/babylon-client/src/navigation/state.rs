//! The state types of the tree and the two computed states.

use bevy::prelude::*;

/// The screen the player is on. The default is the warning that opens the client.
#[derive(States, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Screen {
    /// The content warning shown first.
    #[default]
    Warning,
    /// The production introduction.
    Intro,
    /// The title screen. It can hold a loaded campaign.
    Title,
    /// The game over a loaded campaign.
    InGame,
}

/// The page of the title menu. It exists only on [`Screen::Title`].
#[derive(SubStates, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[source(Screen = Screen::Title)]
pub enum TitleMenu {
    /// The home page with New Game, Continue and the other destinations.
    #[default]
    Home,
    /// The list of saved games.
    SavedGames,
    /// The list of observer campaigns.
    Campaigns,
    /// The settings page.
    Settings,
    /// The comparison of two saved games. Back returns to the saved games.
    Comparison,
}

/// Whether the title is starting a campaign. It exists only on [`Screen::Title`].
#[derive(SubStates, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[source(Screen = Screen::Title)]
pub enum Launch {
    /// Nothing is starting.
    #[default]
    Idle,
    /// A campaign was requested and the runtime has not yet answered.
    Pending,
}

/// The overlay over the game world. It exists only on [`Screen::InGame`].
#[derive(SubStates, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[source(Screen = Screen::InGame)]
pub enum Overlay {
    /// No overlay: the world is live.
    #[default]
    None,
    /// The pause menu.
    PauseMenu,
    /// The in-game settings page, reached from the pause menu.
    Settings,
}

/// The popover open over the live world. It exists only while [`Overlay::None`] holds.
#[derive(SubStates, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[source(Overlay = Overlay::None)]
pub enum Popover {
    /// No popover.
    #[default]
    None,
    /// The time controls.
    TimeControls,
    /// The lens picker.
    LensPicker,
    /// The interface tour. The world under it shows and takes no input.
    InterfaceTour,
}

/// Computed: the game world is live, with no overlay over it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WorldLive;

impl ComputedStates for WorldLive {
    type SourceStates = (Screen, Option<Overlay>);

    fn compute((screen, overlay): (Screen, Option<Overlay>)) -> Option<Self> {
        (screen == Screen::InGame && overlay == Some(Overlay::None)).then_some(Self)
    }
}

/// Computed: the title shows the comparison page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Comparing;

impl ComputedStates for Comparing {
    type SourceStates = Option<TitleMenu>;

    fn compute(page: Option<TitleMenu>) -> Option<Self> {
        (page == Some(TitleMenu::Comparison)).then_some(Self)
    }
}
