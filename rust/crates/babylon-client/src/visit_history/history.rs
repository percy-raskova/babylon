//! Bounded local visit history; runtime projections and authority never enter the stack.

use babylon_persistence::identity::CampaignId;
use bevy::prelude::*;

use crate::circulation::Near;
use crate::classes::day::Level;
use crate::map_economy_lens::MapLens;
use crate::navigation::{ClassesPlate, MapLevel, MarketPlate, PopoverKind, Workspace};
use crate::observer::{ObserverSession, Perspective};
use crate::observer_map3d::MapOrbit;
use crate::observer_ui::{NetworkSector, RoadLayer};
use crate::organizer::navigation::OrganizerRoute;
use crate::production::shared_navigation::ProductionRoute;
use crate::selection::Selection;
use crate::ui::dossier_navigation::ArchiveRoute;

use super::position::SavedPosition;

const HISTORY_LIMIT: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ViewedPeriod {
    Live,
    Historical(u64),
}

impl ViewedPeriod {
    pub(crate) fn for_session(session: &ObserverSession) -> Self {
        if session.viewed_tick == session.durable_tick {
            Self::Live
        } else {
            Self::Historical(session.viewed_tick)
        }
    }

    pub(crate) fn resolve(self, session: &ObserverSession) -> Option<u64> {
        match self {
            Self::Live => Some(session.durable_tick),
            Self::Historical(period) => (period <= session.durable_tick).then_some(period),
        }
    }
}

/// Whether a panel of the shell was showing when a visit was recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Panel {
    Closed,
    Open,
}

impl Panel {
    pub(crate) const fn showing(showing: bool) -> Self {
        if showing {
            Self::Open
        } else {
            Self::Closed
        }
    }

    pub(crate) const fn is_open(self) -> bool {
        matches!(self, Self::Open)
    }
}

/// An open Archive can still be awaiting its first admitted reader result.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum ArchiveVisit {
    Closed,
    Open(Option<ArchiveRoute>),
}

/// Only the visible routes participate in visit identity; panning and lens changes do not.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Route {
    pub(crate) period: ViewedPeriod,
    pub(crate) primary: Option<Workspace>,
    pub(crate) classes: Option<ClassesPlate>,
    pub(crate) market: Option<MarketPlate>,
    pub(crate) map_level: Option<MapLevel>,
    pub(crate) county: Option<String>,
    pub(crate) organizer: Option<OrganizerRoute>,
    pub(crate) production: Option<ProductionRoute>,
    pub(crate) archive: ArchiveVisit,
    pub(crate) popover: Option<PopoverKind>,
    pub(crate) history: Panel,
    pub(crate) evidence: Panel,
    pub(crate) economic_details: Panel,
}

impl Route {
    /// Whether another screen shows here than at `other`: another workspace, or another side of its plate. The game that
    /// opens comes from no screen.
    fn is_another_screen(&self, other: &Self) -> bool {
        let screen = |route: &Self| (route.primary, route.classes, route.market);
        self.primary.is_some() && other.primary.is_some() && screen(self) != screen(other)
    }
}

/// A place in the window with what the player had picked there and how far they looked.
#[derive(Clone)]
pub(crate) struct Visit {
    pub(crate) route: Route,
    pub(crate) picked: Selection,
    /// How far up the player looked at everybody's day.
    pub(crate) day: Option<Level>,
    /// Whether the maps of the money stood close to one place.
    pub(crate) near: Option<Near>,
    pub(crate) lens: MapLens,
    pub(crate) roads: RoadLayer,
    pub(crate) sector: NetworkSector,
    pub(crate) orbit: Option<MapOrbit>,
    pub(crate) position: SavedPosition,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct NavigationScope {
    campaign: CampaignId,
    perspective: Perspective,
    epoch: Option<u64>,
}

/// Accepted handler markers authorize recording, and so does another screen, which only the reducer brings. Another change
/// of a resource alone never does.
#[derive(Resource, Default)]
pub(crate) struct NavigationHistory {
    scope: Option<NavigationScope>,
    pub(crate) origin: Option<Visit>,
    back: Vec<Visit>,
    accepted_route: bool,
    suppress_recording: bool,
    detail_closed: bool,
    pub(crate) restore: Option<Visit>,
}

impl NavigationHistory {
    pub(crate) fn reconcile(&mut self, session: &ObserverSession) -> bool {
        let scope = NavigationScope {
            campaign: session.campaign,
            perspective: session.context().perspective,
            epoch: session.lifecycle_epoch(),
        };
        if self.scope == Some(scope) && session.organizer_enabled {
            return false;
        }
        *self = Self {
            scope: Some(scope),
            ..Self::default()
        };
        true
    }

    pub(crate) fn capture_origin(&mut self, origin: Visit) {
        self.origin = Some(origin);
        self.accepted_route = false;
        self.suppress_recording = false;
        self.detail_closed = false;
    }

    /// Called only after an intentional semantic route passes the owner's admission.
    pub(crate) fn accepted(&mut self) {
        self.accepted_route = true;
        self.restore = None;
    }

    pub(crate) fn has_accepted_route(&self) -> bool {
        self.accepted_route
    }

    pub(crate) fn settle(&mut self, destination: &Visit) {
        if self.detail_closed {
            if self
                .back
                .last()
                .is_some_and(|visit| visit.route == destination.route)
            {
                self.back.pop();
            }
            self.detail_closed = false;
        }
        if self.suppress_recording {
            return;
        }
        let moved = |origin: &Visit| destination.route.is_another_screen(&origin.route);
        if !self.accepted_route && !self.origin.as_ref().is_some_and(moved) {
            return;
        }
        let Some(origin) = self.origin.take() else {
            return;
        };
        if origin.route != destination.route {
            self.push(origin);
        }
        self.accepted_route = false;
    }

    pub(crate) fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub(crate) fn back(&mut self) -> Option<Visit> {
        self.suppress_recording = true;
        self.accepted_route = false;
        self.restore = None;
        self.back.pop()
    }

    /// The visit is on its way back to the screen, over as many frames as its turn takes to load.
    pub(crate) fn restoring(&mut self) {
        self.suppress_recording = true;
    }

    pub(crate) fn closed_detail(&mut self) {
        self.suppress_recording = true;
        self.accepted_route = false;
        self.restore = None;
        self.detail_closed = true;
    }

    pub(crate) fn home_origin(&mut self) {
        if let Some(origin) = self.origin.clone() {
            self.push(origin);
        }
        self.suppress_recording = true;
        self.accepted_route = false;
        self.restore = None;
    }

    fn push(&mut self, visit: Visit) {
        if self
            .back
            .last()
            .is_some_and(|last| last.route == visit.route)
        {
            return;
        }
        if self.back.len() == HISTORY_LIMIT {
            self.back.remove(0);
        }
        self.back.push(visit);
    }
}
