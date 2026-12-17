//! Helpers shared by the gallery's tests.

use bevy::input::InputPlugin;
use bevy::prelude::{App, Component, Entity, With};

use super::page;
use super::{GalleryPage, GalleryPlugin};
use crate::kit::test_support;
use crate::kit::KitPlugin;
use crate::theme::{InterfaceThemePlugin, Theme};

/// A headless app with the theme, the kit and the gallery plugins and `which`
/// spawned and laid out through one update.
pub fn page_app(theme: Theme, which: GalleryPage) -> App {
    let mut app = App::new();
    app.insert_resource(theme);
    app.add_plugins((
        InputPlugin,
        InterfaceThemePlugin::headless(),
        KitPlugin,
        GalleryPlugin,
    ));
    test_support::spawn_with(&mut app, |commands, theme, fonts| {
        page::show(commands, theme, fonts, which);
    });
    app.update();
    app
}

/// How many entities carry `C`.
pub fn count<C: Component>(app: &mut App) -> usize {
    app.world_mut()
        .query_filtered::<Entity, With<C>>()
        .iter(app.world())
        .count()
}
