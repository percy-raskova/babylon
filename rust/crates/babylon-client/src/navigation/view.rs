//! `Navigation`: the read-only view of the tree for systems.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::god_mode::GodMode;
use super::place::Place;
use super::snapshot::NavigationSnapshot;
use super::state::{
    CirculationRail, ClassesPlate, ClassesRail, Comparing, Launch, MapLevel, MapRail, MarketPlate,
    MarketRail, OrganizerInspector, Overlay, Perspective, Popover, ProductionRail, Screen,
    TitleMenu, Workspace, WorldLive,
};
use crate::map::UsState;

/// A system parameter that answers where the player is. It cannot change the position.
///
/// An answer that does not exist at the position is `None`. The system fails
/// loudly when the app lacks `NavigationPlugin`, because `State<Screen>` is
/// then absent.
#[derive(SystemParam)]
pub struct Navigation<'w> {
    screen: Res<'w, State<Screen>>,
    title_page: Option<Res<'w, State<TitleMenu>>>,
    launch: Option<Res<'w, State<Launch>>>,
    overlay: Option<Res<'w, State<Overlay>>>,
    popover: Option<Res<'w, State<Popover>>>,
    workspace: Option<Res<'w, State<Workspace>>>,
    map_level: Option<Res<'w, State<MapLevel>>>,
    map_rail: Option<Res<'w, State<MapRail>>>,
    production_rail: Option<Res<'w, State<ProductionRail>>>,
    organizer_inspector: Option<Res<'w, State<OrganizerInspector>>>,
    classes_rail: Option<Res<'w, State<ClassesRail>>>,
    circulation_rail: Option<Res<'w, State<CirculationRail>>>,
    market_rail: Option<Res<'w, State<MarketRail>>>,
    classes_plate: Option<Res<'w, State<ClassesPlate>>>,
    market_plate: Option<Res<'w, State<MarketPlate>>>,
    world_live: Option<Res<'w, State<WorldLive>>>,
    comparing: Option<Res<'w, State<Comparing>>>,
    perspective: Res<'w, State<Perspective>>,
    god_mode: Res<'w, GodMode>,
}

impl Navigation<'_> {
    /// The screen.
    #[must_use]
    pub fn screen(&self) -> Screen {
        *self.screen.get()
    }

    /// The view of the campaign. It holds on every screen.
    #[must_use]
    pub fn perspective(&self) -> Perspective {
        *self.perspective.get()
    }

    /// The global debug setting: set at start-up, and changed by the settings page.
    #[must_use]
    pub fn god_mode(&self) -> GodMode {
        *self.god_mode
    }

    /// The title page; `None` off the title.
    #[must_use]
    pub fn title_page(&self) -> Option<TitleMenu> {
        self.title_page.as_ref().map(|state| *state.get())
    }

    /// The launch mode; `None` off the title.
    #[must_use]
    pub fn launch(&self) -> Option<Launch> {
        self.launch.as_ref().map(|state| *state.get())
    }

    /// The overlay; `None` outside a game.
    #[must_use]
    pub fn overlay(&self) -> Option<Overlay> {
        self.overlay.as_ref().map(|state| *state.get())
    }

    /// The popover; `None` unless the game has no overlay.
    #[must_use]
    pub fn popover(&self) -> Option<Popover> {
        self.popover.as_ref().map(|state| *state.get())
    }

    /// The workspace and its rail; `None` outside a game.
    #[must_use]
    pub fn place(&self) -> Option<Place> {
        Place::from_states(
            self.workspace(),
            self.map_rail(),
            self.production_rail(),
            self.organizer_inspector(),
            self.classes_rail(),
            self.circulation_rail(),
            self.market_rail(),
        )
    }

    /// The workspace; `None` outside a game.
    #[must_use]
    pub fn workspace(&self) -> Option<Workspace> {
        self.workspace.as_ref().map(|state| *state.get())
    }

    /// The workspace whose scene the world is drawn as: the workspace in a game, and outside
    /// a game the workspace the campaign opens in.
    ///
    /// The comparison page has no cover, so the world shows around its panel while no
    /// workspace exists. Systems that build or lay out the scene ask this. A system that acts
    /// for the player asks [`Self::workspace`].
    #[must_use]
    pub fn scene(&self, organizer_campaign: bool) -> Workspace {
        self.workspace()
            .unwrap_or(Workspace::opening(organizer_campaign))
    }

    /// How close the map stands; `None` outside a game.
    #[must_use]
    pub fn map_level(&self) -> Option<MapLevel> {
        self.map_level.as_ref().map(|state| *state.get())
    }

    /// The state open on the map; `None` over the whole country and outside a game.
    #[must_use]
    pub fn open_state(&self) -> Option<UsState> {
        self.map_level().and_then(MapLevel::state)
    }

    /// The rail of the map; `None` off the map.
    #[must_use]
    pub fn map_rail(&self) -> Option<MapRail> {
        self.map_rail.as_ref().map(|state| *state.get())
    }

    /// The rail of the production view; `None` outside it.
    #[must_use]
    pub fn production_rail(&self) -> Option<ProductionRail> {
        self.production_rail.as_ref().map(|state| *state.get())
    }

    /// The inspector of the organizer's workspace; `None` outside it.
    #[must_use]
    pub fn organizer_inspector(&self) -> Option<OrganizerInspector> {
        self.organizer_inspector.as_ref().map(|state| *state.get())
    }

    /// The side of the plate the class workspace shows; `None` outside it.
    #[must_use]
    pub fn classes_plate(&self) -> Option<ClassesPlate> {
        self.classes_plate.as_ref().map(|state| *state.get())
    }

    /// What the share market's page stands on; `None` outside it.
    #[must_use]
    pub fn market_plate(&self) -> Option<MarketPlate> {
        self.market_plate.as_ref().map(|state| *state.get())
    }

    /// The rail of the class hypergraph; `None` outside it.
    #[must_use]
    pub fn classes_rail(&self) -> Option<ClassesRail> {
        self.classes_rail.as_ref().map(|state| *state.get())
    }

    /// The rail of the money and the work; `None` outside them.
    #[must_use]
    pub fn circulation_rail(&self) -> Option<CirculationRail> {
        self.circulation_rail.as_ref().map(|state| *state.get())
    }

    /// The rail of the share market; `None` outside it.
    #[must_use]
    pub fn market_rail(&self) -> Option<MarketRail> {
        self.market_rail.as_ref().map(|state| *state.get())
    }

    /// The inspector open in the organizer's workspace; closed outside that workspace.
    #[must_use]
    pub fn inspector(&self) -> OrganizerInspector {
        self.organizer_inspector().unwrap_or_default()
    }

    /// Whether History shows, in the rail of any workspace.
    #[must_use]
    pub fn shows_history(&self) -> bool {
        self.place().is_some_and(Place::shows_history)
    }

    /// Whether the Archive dossier shows on the map.
    #[must_use]
    pub fn shows_dossier(&self) -> bool {
        self.map_rail() == Some(MapRail::Dossier)
    }

    /// Whether the readings of a site show in the production view.
    #[must_use]
    pub fn shows_readings(&self) -> bool {
        self.production_rail() == Some(ProductionRail::Readings)
    }

    /// Whether the world is live: in a game with no overlay.
    #[must_use]
    pub fn world_live(&self) -> bool {
        self.world_live.is_some()
    }

    /// Whether the world is live with no popover over it, in any workspace.
    #[must_use]
    pub fn world_clear(&self) -> bool {
        self.snapshot().world_clear()
    }

    /// Whether the interface tour stands over the live world.
    #[must_use]
    pub fn touring(&self) -> bool {
        self.snapshot().touring()
    }

    /// Whether the live world takes the player's input: live, and not under the interface tour.
    #[must_use]
    pub fn world_takes_input(&self) -> bool {
        self.snapshot().world_takes_input()
    }

    /// Whether the title shows the comparison page.
    #[must_use]
    pub fn comparing(&self) -> bool {
        self.comparing.is_some()
    }

    /// Whether the position moved since the asking system last ran, and on its first run.
    ///
    /// True when any of the twelve state resources this view holds (the screen, the title page,
    /// the launch mode, the overlay, the popover, the workspace, its four rails, the level of the
    /// map and the view of the campaign) changed to
    /// the asking system. The computed
    /// states follow those five, so they add nothing. A refused intent, an accepted intent that
    /// leaves the position where it was, and a frame with no intent do not change a state:
    /// a transition writes a state only when its value differs.
    #[must_use]
    pub fn is_changed(&self) -> bool {
        self.screen.is_changed()
            || state_moved(self.title_page.as_ref())
            || state_moved(self.launch.as_ref())
            || state_moved(self.overlay.as_ref())
            || state_moved(self.popover.as_ref())
            || state_moved(self.workspace.as_ref())
            || state_moved(self.map_level.as_ref())
            || state_moved(self.map_rail.as_ref())
            || state_moved(self.production_rail.as_ref())
            || state_moved(self.organizer_inspector.as_ref())
            || state_moved(self.classes_rail.as_ref())
            || state_moved(self.circulation_rail.as_ref())
            || state_moved(self.market_rail.as_ref())
            || self.perspective.is_changed()
    }

    /// The position as a plain value.
    #[must_use]
    pub fn snapshot(&self) -> NavigationSnapshot {
        NavigationSnapshot::from_parts(
            self.screen(),
            self.title_page(),
            self.launch(),
            self.overlay(),
            self.popover(),
            self.place(),
            self.map_level(),
        )
    }
}

/// Whether a sub-state that exists changed to the asking system; an absent one did not.
fn state_moved<S: States>(state: Option<&Res<State<S>>>) -> bool {
    state.is_some_and(DetectChanges::is_changed)
}
