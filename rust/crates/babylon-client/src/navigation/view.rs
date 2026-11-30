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

    /// Whether the title shows the comparison page.
    #[must_use]
    pub fn comparing(&self) -> bool {
        self.comparing.is_some()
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
