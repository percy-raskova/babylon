//! The plugin that installs the theme, the fonts and the painting system.

use bevy::prelude::{App, Plugin, Update};

use super::{fonts, themed, Theme};

/// Where the plugin gets its fonts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum FontMode {
    /// Embed the faces and load them through the asset server.
    #[default]
    Embedded,
    /// Use default handles; no asset plugin is needed.
    Headless,
}

/// Installs the theme, the fonts and the system that paints themed nodes.
///
/// `InterfaceThemePlugin::default()` is the game's form. It embeds the font
/// faces and needs the asset plugin added first: a wrong plugin order stops at
/// start-up with Bevy's own missing-resource message, so text never silently
/// loses its font. [`InterfaceThemePlugin::headless`] is for tests and tools
/// with no asset plugin. Both insert [`Theme::play`] when the app has no theme.
#[derive(Clone, Copy, Debug, Default)]
pub struct InterfaceThemePlugin {
    fonts: FontMode,
}

impl InterfaceThemePlugin {
    /// The form for tests and tools without an asset plugin. It inserts default
    /// font handles and never reads the asset server; text built from them
    /// shows no real font.
    #[must_use]
    pub const fn headless() -> Self {
        Self {
            fonts: FontMode::Headless,
        }
    }
}

impl Plugin for InterfaceThemePlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<Theme>() {
            app.insert_resource(Theme::play());
        }
        match self.fonts {
            FontMode::Embedded => fonts::install_embedded(app),
            FontMode::Headless => fonts::install_headless(app),
        }
        app.add_systems(Update, (themed::apply_theme, themed::apply_ramp));
    }
}

#[cfg(test)]
mod tests {
    use bevy::prelude::App;

    use super::{InterfaceThemePlugin, Theme};
    use crate::theme::{InterfaceFonts, ThemeId};

    #[test]
    fn the_plugin_inserts_the_play_theme_when_none_exists() {
        let mut app = App::new();
        app.add_plugins(InterfaceThemePlugin::headless());
        assert_eq!(app.world().resource::<Theme>().id(), ThemeId::Play);
        assert!(app.world().get_resource::<InterfaceFonts>().is_some());
    }

    #[test]
    fn the_plugin_keeps_an_existing_theme() {
        let mut app = App::new();
        app.insert_resource(Theme::observer());
        app.add_plugins(InterfaceThemePlugin::headless());
        assert_eq!(app.world().resource::<Theme>().id(), ThemeId::Observer);
    }
}
