//! `NavigationSnapshot`: a position in the tree as a plain value.

use bevy::prelude::*;

use super::intent::PopoverKind;
use super::place::Place;
use super::state::{
    CirculationRail, ClassesRail, Launch, MapLevel, MapRail, MarketRail, OrganizerInspector,
    Overlay, Popover, ProductionRail, Screen, TitleMenu, Workspace,
};

/// A position in the state tree that a pure function or a test can hold without a Bevy world.
///
/// A position that the tree cannot hold has no constructor. An answer that does
/// not exist at the position is `None`: the title page and the launch mode
/// exist on the title, the overlay and the place in a game, and the popover over a live world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NavigationSnapshot {
    screen: Screen,
    title_page: Option<TitleMenu>,
    launch: Option<Launch>,
    overlay: Option<Overlay>,
    popover: Option<Popover>,
    place: Option<Place>,
    map_level: Option<MapLevel>,
}

impl NavigationSnapshot {
    /// The content warning.
    #[must_use]
    pub const fn warning() -> Self {
        Self::on(Screen::Warning)
    }

    /// The production introduction.
    #[must_use]
    pub const fn intro() -> Self {
        Self::on(Screen::Intro)
    }

    /// The title on this page with this launch mode.
    #[must_use]
    pub const fn title(page: TitleMenu, launch: Launch) -> Self {
        Self {
            title_page: Some(page),
            launch: Some(launch),
            ..Self::on(Screen::Title)
        }
    }

    /// The title's home page with nothing launching.
    #[must_use]
    pub const fn title_home() -> Self {
        Self::title(TitleMenu::Home, Launch::Idle)
    }

    /// The title's home page while a campaign starts.
    #[must_use]
    pub const fn launching() -> Self {
        Self::title(TitleMenu::Home, Launch::Pending)
    }

    /// The game with a live world on the map: no overlay, no popover and no rail but the
    /// inspector.
    #[must_use]
    pub const fn in_game() -> Self {
        Self::in_game_at(Place::MAP)
    }

    /// The game with a live world at this place: no overlay and no popover.
    #[must_use]
    pub const fn in_game_at(place: Place) -> Self {
        Self {
            overlay: Some(Overlay::None),
            popover: Some(Popover::None),
            place: Some(place),
            map_level: Some(MapLevel::Country),
            ..Self::on(Screen::InGame)
        }
    }

    /// This position at another place. A position outside a game has no place and stays as
    /// it is.
    #[must_use]
    pub const fn at(self, place: Place) -> Self {
        match self.place {
            Some(_) => Self {
                place: Some(place),
                ..self
            },
            None => self,
        }
    }

    /// This position with the map at another level. A position outside a game has no level and
    /// stays as it is.
    #[must_use]
    pub const fn with_map_level(self, level: MapLevel) -> Self {
        match self.map_level {
            Some(_) => Self {
                map_level: Some(level),
                ..self
            },
            None => self,
        }
    }

    /// The live world with this popover over it.
    #[must_use]
    pub const fn in_game_with_popover(kind: PopoverKind) -> Self {
        let popover = match kind {
            PopoverKind::TimeControls => Popover::TimeControls,
            PopoverKind::LensPicker => Popover::LensPicker,
        };
        Self {
            popover: Some(popover),
            ..Self::in_game()
        }
    }

    /// The live world with the interface tour over it.
    #[must_use]
    pub const fn interface_tour() -> Self {
        Self {
            popover: Some(Popover::InterfaceTour),
            ..Self::in_game()
        }
    }

    /// The game under the pause menu.
    #[must_use]
    pub const fn pause_menu() -> Self {
        Self::game_under(Overlay::PauseMenu)
    }

    /// The game under the in-game settings.
    #[must_use]
    pub const fn game_settings() -> Self {
        Self::game_under(Overlay::Settings)
    }

    const fn on(screen: Screen) -> Self {
        Self {
            screen,
            title_page: None,
            launch: None,
            overlay: None,
            popover: None,
            place: None,
            map_level: None,
        }
    }

    const fn game_under(overlay: Overlay) -> Self {
        Self {
            overlay: Some(overlay),
            popover: None,
            place: Some(Place::MAP),
            map_level: Some(MapLevel::Country),
            ..Self::on(Screen::InGame)
        }
    }

    /// Reads the position from the states in the world.
    ///
    /// # Panics
    /// Panics when `State<Screen>` is absent: `NavigationPlugin` is missing from the app.
    #[must_use]
    pub(super) fn read(world: &World) -> Self {
        Self::from_parts(
            Self::current::<Screen>(world).expect("NavigationPlugin inserts State<Screen>"),
            Self::current(world),
            Self::current(world),
            Self::current(world),
            Self::current(world),
            Place::from_states(
                Self::current(world),
                Self::current(world),
                Self::current(world),
                Self::current(world),
                Self::current(world),
                Self::current(world),
                Self::current(world),
            ),
            Self::current(world),
        )
    }

    /// Joins the answers that the states hold, as the view and the reader read them.
    #[must_use]
    pub(super) const fn from_parts(
        screen: Screen,
        title_page: Option<TitleMenu>,
        launch: Option<Launch>,
        overlay: Option<Overlay>,
        popover: Option<Popover>,
        place: Option<Place>,
        map_level: Option<MapLevel>,
    ) -> Self {
        Self {
            screen,
            title_page,
            launch,
            overlay,
            popover,
            place,
            map_level,
        }
    }

    fn current<S: States + Copy>(world: &World) -> Option<S> {
        world.get_resource::<State<S>>().map(|state| *state.get())
    }

    /// The screen.
    #[must_use]
    pub const fn screen(self) -> Screen {
        self.screen
    }

    /// The title page; `None` off the title.
    #[must_use]
    pub const fn title_page(self) -> Option<TitleMenu> {
        self.title_page
    }

    /// The launch mode; `None` off the title.
    #[must_use]
    pub const fn launch(self) -> Option<Launch> {
        self.launch
    }

    /// The overlay; `None` outside a game.
    #[must_use]
    pub const fn overlay(self) -> Option<Overlay> {
        self.overlay
    }

    /// The popover; `None` unless the game has no overlay.
    #[must_use]
    pub const fn popover(self) -> Option<Popover> {
        self.popover
    }

    /// The workspace and its rail; `None` outside a game.
    #[must_use]
    pub const fn place(self) -> Option<Place> {
        self.place
    }

    /// The workspace; `None` outside a game.
    #[must_use]
    pub const fn workspace(self) -> Option<Workspace> {
        match self.place {
            Some(place) => Some(place.workspace()),
            None => None,
        }
    }

    /// How close the map stands; `None` outside a game.
    #[must_use]
    pub const fn map_level(self) -> Option<MapLevel> {
        self.map_level
    }

    /// The rail of the map; `None` off the map.
    #[must_use]
    pub const fn map_rail(self) -> Option<MapRail> {
        match self.place {
            Some(Place::Map(rail)) => Some(rail),
            _ => None,
        }
    }

    /// The rail of the production view; `None` outside it.
    #[must_use]
    pub const fn production_rail(self) -> Option<ProductionRail> {
        match self.place {
            Some(Place::Production(rail)) => Some(rail),
            _ => None,
        }
    }

    /// The inspector of the organizer's workspace; `None` outside it.
    #[must_use]
    pub const fn organizer_inspector(self) -> Option<OrganizerInspector> {
        match self.place {
            Some(Place::Organizer(inspector)) => Some(inspector),
            _ => None,
        }
    }

    /// The rail of the class hypergraph; `None` outside it.
    #[must_use]
    pub const fn classes_rail(self) -> Option<ClassesRail> {
        match self.place {
            Some(Place::Classes(rail)) => Some(rail),
            _ => None,
        }
    }

    /// The rail of the money and the work; `None` outside them.
    #[must_use]
    pub const fn circulation_rail(self) -> Option<CirculationRail> {
        match self.place {
            Some(Place::Circulation(rail)) => Some(rail),
            _ => None,
        }
    }

    /// The rail of the share market; `None` outside it.
    #[must_use]
    pub const fn market_rail(self) -> Option<MarketRail> {
        match self.place {
            Some(Place::Market(rail)) => Some(rail),
            _ => None,
        }
    }

    /// The inspector open in the organizer's workspace; closed outside that workspace.
    #[must_use]
    pub const fn inspector(self) -> OrganizerInspector {
        match self.place {
            Some(Place::Organizer(inspector)) => inspector,
            _ => OrganizerInspector::Closed,
        }
    }

    /// Whether History shows, in the rail of any workspace.
    #[must_use]
    pub const fn shows_history(self) -> bool {
        matches!(self.place, Some(place) if place.shows_history())
    }

    /// Whether the Archive dossier shows on the map.
    #[must_use]
    pub const fn shows_dossier(self) -> bool {
        matches!(self.place, Some(place) if place.shows_dossier())
    }

    /// Whether the readings of a site show in the production view.
    #[must_use]
    pub const fn shows_readings(self) -> bool {
        matches!(self.place, Some(place) if place.shows_readings())
    }

    /// Whether the world is live: in a game with no overlay.
    #[must_use]
    pub fn world_live(self) -> bool {
        self.screen == Screen::InGame && self.overlay == Some(Overlay::None)
    }

    /// Whether the world is live with no popover over it, in any workspace.
    #[must_use]
    pub fn world_clear(self) -> bool {
        self.world_live() && self.popover == Some(Popover::None)
    }

    /// Whether the interface tour stands over the live world.
    #[must_use]
    pub fn touring(self) -> bool {
        self.popover == Some(Popover::InterfaceTour)
    }

    /// Whether the live world takes the player's input: live, and not under the interface tour.
    #[must_use]
    pub fn world_takes_input(self) -> bool {
        self.world_live() && !self.touring()
    }

    /// Whether the title shows the comparison page.
    #[must_use]
    pub fn comparing(self) -> bool {
        self.title_page == Some(TitleMenu::Comparison)
    }
}
