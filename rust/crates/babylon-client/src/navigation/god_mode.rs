//! `GodMode`: the one global debug setting that widens which views the player can reach.

use bevy::prelude::*;

/// Whether the player may reach the full view in every campaign.
///
/// The Director ruled on 2026-12-03 that development runs in god mode, so the default is
/// [`GodMode::On`]. The client sets it at start-up from `--god-mode` or `BABYLON_GOD_MODE`,
/// else from `[debug] god_mode` in the player's settings file, and the settings page's God
/// mode row changes it at once. It is a resource and not a state: no move of the tree changes
/// it. It is presentation only. No campaign request, tick input, save or hash reads it.
///
/// God mode widens which views are reachable. It never mixes them: a page still shows one
/// view (rule UI-09 of `docs/agents/client-interface.md`).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GodMode {
    /// Every campaign may switch to the full view, an organizer campaign included.
    #[default]
    On,
    /// An organizer campaign keeps the organization's earned knowledge, as in play.
    Off,
}

impl GodMode {
    /// The word for each value on the command line and in the environment.
    pub const WORDS: [(&'static str, Self); 2] = [("on", Self::On), ("off", Self::Off)];

    /// The value a word names, or `None` for a word that names none.
    #[must_use]
    pub fn from_word(word: &str) -> Option<Self> {
        Self::WORDS
            .iter()
            .find(|(name, _)| *name == word)
            .map(|(_, value)| *value)
    }

    /// Whether an organizer campaign may switch to the full view.
    #[must_use]
    pub const fn opens_full_view_to_organizer(self) -> bool {
        matches!(self, Self::On)
    }
}

#[cfg(test)]
mod tests {
    use super::GodMode;

    #[test]
    fn god_mode_is_on_by_default() {
        assert_eq!(GodMode::default(), GodMode::On);
    }

    #[test]
    fn each_word_names_one_value_and_no_other_word_names_any() {
        assert_eq!(GodMode::from_word("on"), Some(GodMode::On));
        assert_eq!(GodMode::from_word("off"), Some(GodMode::Off));
        for word in ["", "On", "OFF", "true", "1", "yes"] {
            assert_eq!(GodMode::from_word(word), None, "{word:?}");
        }
    }
}
