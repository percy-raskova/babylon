//! `Place`: a workspace with its rail, as one value.

use super::state::{
    CirculationRail, ClassesRail, MapRail, MarketRail, OrganizerInspector, ProductionRail,
    Workspace,
};

/// Where the player is inside the game: one workspace and the rail open in it.
///
/// A rail belongs to its workspace, so a place cannot name the rail of another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    /// The map with this rail.
    Map(MapRail),
    /// The production view with this rail.
    Production(ProductionRail),
    /// The organizer's workspace with this inspector.
    Organizer(OrganizerInspector),
    /// The class hypergraph with this rail.
    Classes(ClassesRail),
    /// The money and the work of the country with this rail.
    Circulation(CirculationRail),
    /// The share market with this rail.
    Market(MarketRail),
}

impl Place {
    /// The map with its inspector: where a campaign that is not the organizer's opens.
    pub const MAP: Self = Self::Map(MapRail::Inspector);
    /// The production view with no rail.
    pub const PRODUCTION: Self = Self::Production(ProductionRail::Closed);
    /// The organizer's workspace with no inspector: where an organizer campaign opens.
    pub const ORGANIZER: Self = Self::Organizer(OrganizerInspector::Closed);
    /// The class hypergraph with no rail.
    pub const CLASSES: Self = Self::Classes(ClassesRail::Closed);
    /// The money and the work of the country with no rail.
    pub const CIRCULATION: Self = Self::Circulation(CirculationRail::Closed);
    /// The share market with no rail.
    pub const MARKET: Self = Self::Market(MarketRail::Closed);

    /// The workspace of this place.
    #[must_use]
    pub const fn workspace(self) -> Workspace {
        match self {
            Self::Map(_) => Workspace::Map,
            Self::Production(_) => Workspace::Production,
            Self::Organizer(_) => Workspace::Organizer,
            Self::Classes(_) => Workspace::Classes,
            Self::Circulation(_) => Workspace::Circulation,
            Self::Market(_) => Workspace::Market,
        }
    }

    /// The workspace with the rail it has when it is entered.
    #[must_use]
    pub const fn entering(workspace: Workspace) -> Self {
        match workspace {
            Workspace::Map => Self::MAP,
            Workspace::Production => Self::PRODUCTION,
            Workspace::Organizer => Self::ORGANIZER,
            Workspace::Classes => Self::CLASSES,
            Workspace::Circulation => Self::CIRCULATION,
            Workspace::Market => Self::MARKET,
        }
    }

    /// Whether History shows: each workspace has it as a value of its rail.
    #[must_use]
    pub const fn shows_history(self) -> bool {
        matches!(
            self,
            Self::Map(MapRail::History)
                | Self::Production(ProductionRail::History)
                | Self::Organizer(OrganizerInspector::History)
                | Self::Classes(ClassesRail::History)
                | Self::Circulation(CirculationRail::History)
                | Self::Market(MarketRail::History)
        )
    }

    /// Whether the Archive dossier shows. Only the map has it.
    #[must_use]
    pub const fn shows_dossier(self) -> bool {
        matches!(self, Self::Map(MapRail::Dossier))
    }

    /// Whether the readings of a site show. Only the production view has them.
    #[must_use]
    pub const fn shows_readings(self) -> bool {
        matches!(self, Self::Production(ProductionRail::Readings))
    }

    /// This workspace with History in its rail.
    #[must_use]
    pub const fn with_history(self) -> Self {
        match self {
            Self::Map(_) => Self::Map(MapRail::History),
            Self::Production(_) => Self::Production(ProductionRail::History),
            Self::Organizer(_) => Self::Organizer(OrganizerInspector::History),
            Self::Classes(_) => Self::Classes(ClassesRail::History),
            Self::Circulation(_) => Self::Circulation(CirculationRail::History),
            Self::Market(_) => Self::Market(MarketRail::History),
        }
    }

    /// This place with its rail closed when the rail `shows`, and this place otherwise.
    const fn closed_when(self, shows: bool) -> Self {
        if shows {
            Self::entering(self.workspace())
        } else {
            self
        }
    }

    /// This place with History closed. Another rail stays.
    #[must_use]
    pub const fn without_history(self) -> Self {
        self.closed_when(self.shows_history())
    }

    /// This place with the Archive dossier closed. Another rail stays.
    #[must_use]
    pub const fn without_dossier(self) -> Self {
        self.closed_when(self.shows_dossier())
    }

    /// This place with the readings closed. Another rail stays.
    #[must_use]
    pub const fn without_readings(self) -> Self {
        self.closed_when(self.shows_readings())
    }

    /// Joins the answers that the states hold. `None` outside a game.
    ///
    /// # Panics
    /// Panics when a workspace exists without its rail: the tree cannot hold that.
    #[must_use]
    pub(super) fn from_states(
        workspace: Option<Workspace>,
        map_rail: Option<MapRail>,
        production_rail: Option<ProductionRail>,
        inspector: Option<OrganizerInspector>,
        classes_rail: Option<ClassesRail>,
        circulation_rail: Option<CirculationRail>,
        market_rail: Option<MarketRail>,
    ) -> Option<Self> {
        Some(match workspace? {
            Workspace::Map => Self::Map(map_rail.expect("the map has its rail")),
            Workspace::Production => {
                Self::Production(production_rail.expect("the production view has its rail"))
            }
            Workspace::Organizer => {
                Self::Organizer(inspector.expect("the organizer's workspace has its inspector"))
            }
            Workspace::Classes => {
                Self::Classes(classes_rail.expect("the class hypergraph has its rail"))
            }
            Workspace::Circulation => {
                Self::Circulation(circulation_rail.expect("the circulation has its rail"))
            }
            Workspace::Market => Self::Market(market_rail.expect("the market has its rail")),
        })
    }
}
