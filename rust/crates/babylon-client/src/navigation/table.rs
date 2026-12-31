//! The table of allowed transitions, as code.
//!
//! One arm of [`decide`] is one row of the table in
//! `docs/superpowers/plans/2026-11-29-client-state-tree.md`, in the table's
//! order. The three interface tour intents and the two of the map's level follow it; `docs/agents/client-interface.md`
//! records them. An intent that no arm allows is refused: the function returns `None`.

use super::god_mode::GodMode;
use super::intent::Navigate;
use super::place::Place;
use super::snapshot::NavigationSnapshot;
use super::state::{
    ClassesPlate, Launch, MapLevel, Overlay, Popover, Screen, TitleMenu, Workspace,
};

/// A turn of the plate of a workspace that has more than one side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PlateTurn {
    /// To its next side.
    Next,
    /// To this side of the class plate.
    Side(ClassesPlate),
    /// To one company of the share market.
    Company,
    /// To every company of the share market.
    Everybody,
}

/// The next state values of one allowed transition. A field left `None` stays as Bevy leaves it.
///
/// Entering a state gives its sub-states their defaults, so a move that
/// crosses a parent names only the sub-state values that differ from the
/// defaults (for instance the title's Campaigns page).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Move {
    pub(super) screen: Option<Screen>,
    pub(super) title_page: Option<TitleMenu>,
    pub(super) launch: Option<Launch>,
    pub(super) overlay: Option<Overlay>,
    pub(super) popover: Option<Popover>,
    pub(super) place: Option<Place>,
    pub(super) map_level: Option<MapLevel>,
    /// How the plate of the workspace turns.
    pub(super) plate: Option<PlateTurn>,
    /// Whether the session is keyed to the other view.
    pub(super) switch_view: bool,
}

/// What the table asks of the session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SessionFacts {
    /// The answer of `observer_title::can_continue` for the session.
    pub(super) can_continue: bool,
    /// Whether the campaign is the organizer's, which opens in the organizer's workspace.
    pub(super) organizer: bool,
    /// The global debug setting, which decides whether an organizer campaign may switch view.
    pub(super) god_mode: GodMode,
    /// Whether the session is keyed to the full view now.
    pub(super) full_view: bool,
}

impl Move {
    /// The move that changes nothing.
    const fn stay() -> Self {
        Self {
            screen: None,
            title_page: None,
            launch: None,
            overlay: None,
            popover: None,
            place: None,
            map_level: None,
            plate: None,
            switch_view: false,
        }
    }

    /// Turns the plate to its next side, where the class workspace takes input.
    fn turned_plate(position: NavigationSnapshot) -> Option<Self> {
        let shown = position.workspace() == Some(Workspace::Classes);
        (shown && position.world_takes_input()).then(|| Self {
            plate: Some(PlateTurn::Next),
            ..Self::stay()
        })
    }

    /// Enters the class workspace on this side, or turns its plate to it.
    fn side(position: NavigationSnapshot, side: ClassesPlate) -> Option<Self> {
        let place = (position.workspace() != Some(Workspace::Classes)).then_some(Place::CLASSES);
        position.world_takes_input().then(|| Self {
            place,
            plate: Some(PlateTurn::Side(side)),
            ..Self::stay()
        })
    }

    /// Enters the share market at one company, or turns its page to it.
    fn company(position: NavigationSnapshot) -> Option<Self> {
        let place = (position.workspace() != Some(Workspace::Market)).then_some(Place::MARKET);
        position.world_takes_input().then(|| Self {
            place,
            plate: Some(PlateTurn::Company),
            ..Self::stay()
        })
    }

    /// Turns the share market's page to every company.
    fn every_company(position: NavigationSnapshot) -> Option<Self> {
        let shown = position.workspace() == Some(Workspace::Market);
        (shown && position.world_takes_input()).then(|| Self {
            plate: Some(PlateTurn::Everybody),
            ..Self::stay()
        })
    }

    /// Entering the game: the workspace the campaign opens in, with its rail closed.
    const fn enter_game(session: SessionFacts) -> Self {
        Self {
            place: Some(if session.organizer {
                Place::ORGANIZER
            } else {
                Place::MAP
            }),
            ..Self::screen(Screen::InGame)
        }
    }

    const fn place(place: Place) -> Self {
        Self {
            place: Some(place),
            ..Self::stay()
        }
    }

    const fn map_level(level: MapLevel) -> Self {
        Self {
            map_level: Some(level),
            ..Self::stay()
        }
    }

    const fn screen(screen: Screen) -> Self {
        Self {
            screen: Some(screen),
            ..Self::stay()
        }
    }

    const fn title_page(page: TitleMenu) -> Self {
        Self {
            title_page: Some(page),
            ..Self::stay()
        }
    }

    const fn launch(launch: Launch) -> Self {
        Self {
            launch: Some(launch),
            ..Self::stay()
        }
    }

    const fn overlay(overlay: Overlay) -> Self {
        Self {
            overlay: Some(overlay),
            ..Self::stay()
        }
    }

    const fn popover(popover: Popover) -> Self {
        Self {
            popover: Some(popover),
            ..Self::stay()
        }
    }
}

/// Decides one intent from one position. `None` means the table refuses it.
///
/// Two rows need whether the session can continue: `ContinueGame` and the pause
/// menu's `TogglePause` back to the world. The three rows that enter the game
/// need whether the campaign is the organizer's. The switch of view needs that and the god
/// mode.
pub(super) fn decide(
    position: NavigationSnapshot,
    session: SessionFacts,
    intent: Navigate,
) -> Option<Move> {
    let session_can_continue = session.can_continue;
    let screen = position.screen();
    let page = position.title_page();
    let launch = position.launch();
    let overlay = position.overlay();
    // The outer match is exhaustive over `Navigate`; the `_ => None` arm inside
    // one intent refuses the positions that no row of that intent allows.
    match intent {
        Navigate::ContinueWarning => match screen {
            Screen::Warning => Some(Move::screen(Screen::Intro)),
            _ => None,
        },
        Navigate::FinishIntro => match screen {
            Screen::Intro => Some(Move::screen(Screen::Title)),
            _ => None,
        },
        Navigate::OpenTitlePage(target) => match (screen, page) {
            (Screen::Title, Some(TitleMenu::Home)) => Some(Move::title_page(target.into())),
            _ => None,
        },
        Navigate::Back => match (screen, page, overlay) {
            (
                Screen::Title,
                Some(TitleMenu::SavedGames | TitleMenu::Campaigns | TitleMenu::Settings),
                _,
            ) => Some(Move::title_page(TitleMenu::Home)),
            (Screen::Title, Some(TitleMenu::Comparison), _) => {
                Some(Move::title_page(TitleMenu::SavedGames))
            }
            (Screen::InGame, _, Some(Overlay::Settings)) => Some(Move::overlay(Overlay::PauseMenu)),
            _ => None,
        },
        Navigate::BeginLaunch => match (screen, launch) {
            (Screen::Title, Some(Launch::Idle)) => Some(Move::launch(Launch::Pending)),
            _ => None,
        },
        Navigate::LaunchReady => match (screen, launch) {
            (Screen::Title, Some(Launch::Pending)) => Some(Move::enter_game(session)),
            _ => None,
        },
        Navigate::LaunchFailed => match (screen, launch) {
            (Screen::Title, Some(Launch::Pending)) => Some(Move::launch(Launch::Idle)),
            _ => None,
        },
        Navigate::ContinueGame => match (screen, page, launch) {
            (Screen::Title, Some(TitleMenu::Home), Some(Launch::Idle)) if session_can_continue => {
                Some(Move::enter_game(session))
            }
            _ => None,
        },
        Navigate::TogglePause => match (screen, overlay) {
            (Screen::InGame, Some(Overlay::None)) => Some(Move::overlay(Overlay::PauseMenu)),
            (Screen::InGame, Some(Overlay::PauseMenu)) if session_can_continue => {
                Some(Move::overlay(Overlay::None))
            }
            _ => None,
        },
        Navigate::OpenGameSettings => match (screen, overlay) {
            (Screen::InGame, Some(Overlay::PauseMenu)) => Some(Move::overlay(Overlay::Settings)),
            _ => None,
        },
        Navigate::MainMenu => match (screen, overlay) {
            (Screen::InGame, Some(Overlay::PauseMenu)) => Some(Move::screen(Screen::Title)),
            _ => None,
        },
        Navigate::ObserverCampaigns => match screen {
            Screen::InGame => Some(Move {
                title_page: Some(TitleMenu::Campaigns),
                ..Move::screen(Screen::Title)
            }),
            _ => None,
        },
        Navigate::Compare => match (screen, page) {
            (Screen::Title, Some(TitleMenu::SavedGames)) => {
                Some(Move::title_page(TitleMenu::Comparison))
            }
            _ => None,
        },
        Navigate::ComparisonInvalidated => match (screen, page) {
            (Screen::Title, Some(TitleMenu::Comparison)) => Some(Move::enter_game(session)),
            _ => None,
        },
        Navigate::Quit => match screen {
            Screen::InGame => Some(Move::overlay(Overlay::PauseMenu)),
            Screen::Warning | Screen::Intro | Screen::Title => Some(Move::stay()),
        },
        Navigate::SwitchPerspective => switch_view(session),
        Navigate::Show(place) => match screen {
            Screen::InGame => Some(Move::place(place)),
            Screen::Warning | Screen::Intro | Screen::Title => None,
        },
        Navigate::OpenState(_) | Navigate::CloseState => map_level(position, intent),
        Navigate::TurnPlate => Move::turned_plate(position),
        Navigate::ShowPlate(side) => Move::side(position, side),
        Navigate::ShowCompany => Move::company(position),
        Navigate::ShowEveryCompany => Move::every_company(position),
        Navigate::TogglePopover(_)
        | Navigate::ClosePopover
        | Navigate::ReplayInterfaceTour
        | Navigate::OpenInterfaceTour
        | Navigate::CloseInterfaceTour => popover(position, intent),
    }
}

/// The switch of view. The view is a root state: the switch is allowed at every position. Out
/// of god mode an organizer campaign keeps the organization's earned knowledge: it cannot
/// switch to the full view, and a full view it holds when god mode is turned off may switch
/// back.
const fn switch_view(session: SessionFacts) -> Option<Move> {
    if session.organizer && !session.full_view && !session.god_mode.opens_full_view_to_organizer() {
        return None;
    }
    Some(Move {
        switch_view: true,
        ..Move::stay()
    })
}

/// The map's level rows. A state opens over the live world, over the country or from another state,
/// in any workspace: a county chosen elsewhere opens its state on the map. Only an open state closes.
fn map_level(position: NavigationSnapshot, intent: Navigate) -> Option<Move> {
    if !position.world_takes_input() {
        return None;
    }
    match (intent, position.map_level()?) {
        (Navigate::OpenState(state), _) => Some(Move::map_level(MapLevel::State(state))),
        (Navigate::CloseState, MapLevel::State(_)) => Some(Move::map_level(MapLevel::Country)),
        _ => None,
    }
}

/// The popover rows. The organizer's interface tour is a popover of the live world, and
/// while it shows no other popover opens or closes it.
fn popover(position: NavigationSnapshot, intent: Navigate) -> Option<Move> {
    let in_game = position.screen() == Screen::InGame;
    let world = in_game && position.overlay() == Some(Overlay::None);
    match intent {
        Navigate::TogglePopover(kind) if world && !position.touring() => {
            let kind = Popover::from(kind);
            Some(Move::popover(if position.popover() == Some(kind) {
                Popover::None
            } else {
                kind
            }))
        }
        Navigate::ClosePopover if world && !position.touring() => {
            Some(Move::popover(Popover::None))
        }
        Navigate::ReplayInterfaceTour
            if in_game && position.overlay() == Some(Overlay::Settings) =>
        {
            Some(Move::overlay(Overlay::None))
        }
        Navigate::OpenInterfaceTour if world => Some(Move::popover(Popover::InterfaceTour)),
        Navigate::CloseInterfaceTour if position.touring() => Some(Move::popover(Popover::None)),
        _ => None,
    }
}
