//! `Reach`: the place a system's handlers have reached, asked for with one intent.

use bevy::prelude::MessageWriter;

use super::intent::Navigate;
use super::place::Place;
use super::state::{OrganizerInspector, Workspace};
use super::view::Navigation;

/// The place the handlers of one system have reached in a frame.
///
/// The reducer applies an intent after the system that sent it. A handler that moves the
/// place and then reads it, or a second command of the same frame, reads this value. The
/// system asks for the place once, with [`Self::ask`]. Outside a game no place exists, and
/// every move does nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reach {
    asked: Option<Place>,
    place: Option<Place>,
}

impl Reach {
    /// The reach of a system that starts at the position.
    #[must_use]
    pub fn from(position: &Navigation) -> Self {
        Self::at(position.place())
    }

    /// The reach of a handler that starts at this place.
    #[must_use]
    pub const fn at(place: Option<Place>) -> Self {
        Self {
            asked: place,
            place,
        }
    }

    /// The place reached; `None` outside a game.
    #[must_use]
    pub const fn place(&self) -> Option<Place> {
        self.place
    }

    /// The workspace reached; `None` outside a game.
    #[must_use]
    pub const fn workspace(&self) -> Option<Workspace> {
        match self.place {
            Some(place) => Some(place.workspace()),
            None => None,
        }
    }

    /// The organizer's inspector reached; closed outside the organizer's workspace.
    #[must_use]
    pub const fn inspector(&self) -> OrganizerInspector {
        match self.place {
            Some(Place::Organizer(inspector)) => inspector,
            _ => OrganizerInspector::Closed,
        }
    }

    /// Moves to this place, in a game.
    pub const fn show(&mut self, place: Place) {
        if self.place.is_some() {
            self.place = Some(place);
        }
    }

    /// Opens this inspector in the organizer's workspace, or closes the open one.
    ///
    /// Closing does nothing outside the organizer's workspace, where no inspector is open.
    /// Opening one from another workspace of a game enters the organizer's.
    pub const fn inspect(&mut self, inspector: OrganizerInspector) {
        match (self.place, inspector) {
            (None, _)
            | (Some(Place::Map(_) | Place::Production(_)), OrganizerInspector::Closed) => {}
            (Some(_), inspector) => self.place = Some(Place::Organizer(inspector)),
        }
    }

    /// Sends one `Show` for the place reached, when it differs from the place last asked for.
    pub fn ask(&mut self, navigate: &mut MessageWriter<Navigate>) {
        if self.place != self.asked {
            if let Some(place) = self.place {
                navigate.write(Navigate::Show(place));
            }
            self.asked = self.place;
        }
    }
}
