//! `Navigation`: the read-only view of the tree for systems.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::snapshot::NavigationSnapshot;
use super::state::{Comparing, Launch, Overlay, Popover, Screen, TitleMenu, WorldLive};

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
    world_live: Option<Res<'w, State<WorldLive>>>,
    comparing: Option<Res<'w, State<Comparing>>>,
}

impl Navigation<'_> {
    /// The screen.
    #[must_use]
    pub fn screen(&self) -> Screen {
        *self.screen.get()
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

    /// Whether the world is live: in a game with no overlay.
    #[must_use]
    pub fn world_live(&self) -> bool {
        self.world_live.is_some()
    }

    /// Whether the world is live with no popover over it: the position `in_game()` names.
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
    /// True when any of the five state resources this view holds (the screen, the title page,
    /// the launch mode, the overlay and the popover) changed to the asking system. The computed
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
        )
    }
}

/// Whether a sub-state that exists changed to the asking system; an absent one did not.
fn state_moved<S: States>(state: Option<&Res<State<S>>>) -> bool {
    state.is_some_and(DetectChanges::is_changed)
}
