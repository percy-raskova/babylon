//! The plugin that installs the theme, the fonts and the painting system.

use bevy::asset::Assets;
use bevy::image::Image;
use bevy::prelude::{App, IntoScheduleConfigs, Plugin, PostUpdate, SystemSet, Update};
use bevy::ui::UiSystems;

use super::cut_images::{self, CutImages};
use super::{card_prints, fonts, themed, CardPrints, Theme};

/// Where the plugin gets its fonts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum FontMode {
    /// Embed the faces and load them through the asset server.
    #[default]
    Embedded,
    /// Use default handles; no asset plugin is needed.
    Headless,
}

/// The sets that order the interface's systems in `Update`.
///
/// `Follow` runs before `Paint`. A system that writes the [`Theme`] resource
/// runs before `InterfaceSystems::Follow`, so the whole interface follows the
/// new theme in the same frame.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, SystemSet)]
pub enum InterfaceSystems {
    /// Systems that change themed tokens or text from state: a key's look, a
    /// badge's form. They set tokens; they do not paint.
    Follow,
    /// The systems that paint themed tokens into Bevy's own components.
    Paint,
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
            FontMode::Embedded => {
                fonts::install_embedded(app);
                card_prints::install_embedded(app);
            }
            FontMode::Headless => {
                fonts::install_headless(app);
                app.init_resource::<CardPrints>();
            }
        }
        app.configure_sets(
            Update,
            InterfaceSystems::Follow.before(InterfaceSystems::Paint),
        );
        app.init_resource::<CutImages>();
        match self.fonts {
            // The game's form runs beside the default plugins, whose image
            // plugin owns `Assets<Image>`; a missing one stops here.
            FontMode::Embedded => {
                app.world().resource::<Assets<Image>>();
            }
            // With no asset plugin, `Assets<Image>` is a plain resource with its
            // own handle provider, so the painting system can add images.
            FontMode::Headless => {
                app.init_resource::<Assets<Image>>();
            }
        }
        app.add_observer(cut_images::paint_frame_on_insert)
            .add_observer(cut_images::paint_shadow_on_insert)
            .add_observer(cut_images::paint_tab_on_insert)
            .add_observer(cut_images::paint_block_on_insert);
        app.add_systems(
            Update,
            (
                themed::apply_theme,
                themed::apply_ramp,
                cut_images::apply_cut_images,
            )
                .in_set(InterfaceSystems::Paint),
        );
        // A block follows the control it stands for, whose painter may run anywhere in `Update`, so it is
        // painted last, before the layout.
        app.add_systems(
            PostUpdate,
            (cut_images::apply_cut_blocks, card_prints::print_sheets)
                .in_set(InterfaceSystems::Paint)
                .before(UiSystems::Prepare),
        );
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
