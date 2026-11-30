//! The plugin that installs the theme, the fonts and the painting system.

use bevy::prelude::{App, Plugin, Update};

use super::{fonts, themed, Theme};

/// Installs the theme, the fonts and the system that paints themed nodes.
///
/// It inserts [`Theme::play`] when the app has no theme. It embeds the font
/// faces when the app has the asset plugin; without it the fonts are default
/// handles, which headless tests can use.
#[derive(Clone, Copy, Debug, Default)]
pub struct InterfaceThemePlugin;

impl Plugin for InterfaceThemePlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<Theme>() {
            app.insert_resource(Theme::play());
        }
        fonts::install(app);
        app.add_systems(Update, themed::apply_theme);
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
        app.add_plugins(InterfaceThemePlugin);
        assert_eq!(app.world().resource::<Theme>().id(), ThemeId::Play);
        assert!(app.world().get_resource::<InterfaceFonts>().is_some());
    }

    #[test]
    fn the_plugin_keeps_an_existing_theme() {
        let mut app = App::new();
        app.insert_resource(Theme::observer());
        app.add_plugins(InterfaceThemePlugin);
        assert_eq!(app.world().resource::<Theme>().id(), ThemeId::Observer);
    }
}
