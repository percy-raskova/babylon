//! The plugin the kit's widgets need.

use bevy::input_focus::pointer_focus::PointerFocusPlugin;
use bevy::input_focus::tab_navigation::TabNavigationPlugin;
use bevy::input_focus::{InputDispatchPlugin, InputFocusPlugin};
use bevy::prelude::{App, IntoScheduleConfigs, Plugin, Update};
use bevy::ui_widgets::ButtonPlugin;

use crate::theme::themed;

use super::{key, view_badge};

/// Adds `plugin` unless the app already carries it: Bevy panics on a
/// duplicate plugin, and `DefaultPlugins` already holds most of these.
fn add_if_missing<P: Plugin>(app: &mut App, plugin: P) {
    if !app.is_plugin_added::<P>() {
        app.add_plugins(plugin);
    }
}

/// Installs what the kit's interactive widgets need, then the key's state system.
///
/// The headless button observers, the input focus resources and dispatch, the
/// pointer focus and tab navigation are each added only when the app does not
/// carry them yet, so the plugin works with or without `DefaultPlugins` or
/// `UiWidgetsPlugins`. It does not add the picking plugins that keep `Hovered`
/// up to date: an app that wants hover looks needs `DefaultPlugins`' picking.
/// Add `InterfaceThemePlugin` too; the key reads the `Theme`.
#[derive(Clone, Copy, Debug, Default)]
pub struct KitPlugin;

impl Plugin for KitPlugin {
    fn build(&self, app: &mut App) {
        add_if_missing(app, InputFocusPlugin);
        add_if_missing(app, InputDispatchPlugin);
        add_if_missing(app, PointerFocusPlugin);
        add_if_missing(app, TabNavigationPlugin);
        add_if_missing(app, ButtonPlugin);
        app.add_systems(
            Update,
            (key::apply_key_looks, view_badge::follow_theme).before(themed::apply_theme),
        );
    }
}
