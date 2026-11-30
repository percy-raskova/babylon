//! The active theme, and the one place a Bevy `Color` is built from numbers.

use bevy::prelude::{Color, Resource};

use super::{ColorToken, ThemeId};

/// The active colour theme of the interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Resource)]
pub struct Theme {
    id: ThemeId,
}

impl Theme {
    /// The player's theme.
    #[must_use]
    pub const fn play() -> Self {
        Self { id: ThemeId::Play }
    }

    /// The observer's theme.
    #[must_use]
    pub const fn observer() -> Self {
        Self {
            id: ThemeId::Observer,
        }
    }

    /// Which theme this is.
    #[must_use]
    pub const fn id(&self) -> ThemeId {
        self.id
    }

    /// The Bevy colour of a token in this theme.
    #[must_use]
    pub fn color(&self, token: ColorToken) -> Color {
        let [red, green, blue, alpha] = token.rgba(self.id);
        Color::srgba_u8(red, green, blue, alpha)
    }
}
