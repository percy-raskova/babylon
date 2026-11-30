//! The active theme, and the one place a Bevy `Color` is built from numbers.

use bevy::prelude::{Color, Resource};

use super::{ColorToken, ThemeId};

/// How far each ramp band lies from `Crimson` toward `Gold`, in quarters: the
/// three middle bands are the fixed mixes at one, two and three quarters.
const RAMP_BAND_QUARTERS: [u16; 5] = [0, 1, 2, 3, 4];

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

    /// The five bands of the ramp rule, `Crimson` to `Gold`: the two ends are
    /// the tokens and the three between are their fixed quarter mixes.
    ///
    /// # Panics
    ///
    /// Never in practice: a mix of two bytes with weights that sum to four is
    /// at most 255, so the conversion back to a byte cannot fail.
    #[must_use]
    pub fn ramp_bands(&self) -> [Color; 5] {
        let from = ColorToken::Crimson.rgba(self.id);
        let to = ColorToken::Gold.rgba(self.id);
        RAMP_BAND_QUARTERS.map(|quarters| {
            let [red, green, blue, alpha]: [u8; 4] = std::array::from_fn(|channel| {
                let mixed = (u16::from(from[channel]) * (4 - quarters)
                    + u16::from(to[channel]) * quarters
                    + 2)
                    / 4;
                u8::try_from(mixed)
                    .expect("a mix of two bytes with weights summing to 4 never exceeds 255")
            });
            Color::srgba_u8(red, green, blue, alpha)
        })
    }
}

#[cfg(test)]
mod tests {
    use bevy::prelude::Color;

    use super::{ColorToken, Theme};

    /// The expected mix at `quarters` of the way from `from` to `to`, per
    /// channel: `(from * (4 - q) + to * q + 2) / 4`, rounded half up.
    fn quarter_mix(from: [u8; 4], to: [u8; 4], quarters: u16) -> Color {
        let channel = |index: usize| {
            let mixed =
                (u16::from(from[index]) * (4 - quarters) + u16::from(to[index]) * quarters + 2) / 4;
            u8::try_from(mixed)
                .expect("a mix of two bytes with weights summing to 4 never exceeds 255")
        };
        Color::srgba_u8(channel(0), channel(1), channel(2), channel(3))
    }

    #[test]
    fn the_middle_bands_are_the_exact_quarter_mixes_of_the_token_bytes() {
        for theme in [Theme::play(), Theme::observer()] {
            let from = ColorToken::Crimson.rgba(theme.id());
            let to = ColorToken::Gold.rgba(theme.id());
            let bands = theme.ramp_bands();
            for quarters in 1_u16..=3 {
                assert_eq!(
                    bands[usize::from(quarters)],
                    quarter_mix(from, to, quarters),
                    "band {quarters}"
                );
            }
            let midpoint: [u8; 4] = std::array::from_fn(|channel| {
                u8::try_from((u16::from(from[channel]) + u16::from(to[channel])).div_ceil(2))
                    .expect("the midpoint of two bytes never exceeds 255")
            });
            let [red, green, blue, alpha] = midpoint;
            assert_eq!(bands[2], Color::srgba_u8(red, green, blue, alpha));
        }
    }

    #[test]
    fn the_ramp_runs_from_crimson_to_gold_in_quarter_mixes() {
        for theme in [Theme::play(), Theme::observer()] {
            let bands = theme.ramp_bands();
            assert_eq!(bands[0], theme.color(ColorToken::Crimson));
            assert_eq!(bands[4], theme.color(ColorToken::Gold));
            for pair in bands.windows(2) {
                assert_ne!(pair[0], pair[1]);
            }
        }
    }
}
