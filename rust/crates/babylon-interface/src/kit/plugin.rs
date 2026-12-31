//! The plugin the kit's widgets need.

use bevy::input_focus::pointer_focus::PointerFocusPlugin;
use bevy::input_focus::tab_navigation::TabNavigationPlugin;
use bevy::input_focus::{InputDispatchPlugin, InputFocusPlugin};
use bevy::prelude::Time;
use bevy::prelude::{App, IntoScheduleConfigs, Plugin, PostUpdate, Update};
use bevy::ui::UiSystems;
use bevy::ui_widgets::ButtonPlugin;

use crate::theme::{InterfaceSystems, InterfaceThemePlugin};

use super::card_motion::{self, Motion};
use super::tooltip::{
    self, TooltipBodyRequested, TooltipPageRequested, TooltipSettings, TooltipState, TooltipSystems,
};
use super::{cut_part, dialog, imperial_rent, key, link, menu_list, table_row, view_badge};

/// Adds `plugin` unless the app already carries it: Bevy panics on a
/// duplicate plugin, and `DefaultPlugins` already holds most of these.
fn add_if_missing<P: Plugin>(app: &mut App, plugin: P) {
    if !app.is_plugin_added::<P>() {
        app.add_plugins(plugin);
    }
}

/// Installs what the kit's interactive widgets need, then the kit's follow systems.
///
/// Add it after `DefaultPlugins` (or, in a test, the plugins that stand for it)
/// and after [`InterfaceThemePlugin`]: its systems read the `Theme` resource and
/// run in [`InterfaceSystems::Follow`], a set that plugin configures, so
/// building without it panics with a message that says so.
///
/// Keyboard focus: a widget carries a `TabIndex` only. The page root, or an
/// overlay's plate, owns the `TabGroup`. A key outside a tab group cannot take
/// keyboard focus, because tab navigation finds no group to walk.
///
/// The headless button observers, the input focus resources and dispatch, the
/// pointer focus and tab navigation are each added only when the app does not
/// carry them yet, so the plugin works with or without `DefaultPlugins` or
/// `UiWidgetsPlugins`. It does not add the picking plugins that keep `Hovered`
/// up to date: an app that wants hover looks needs `DefaultPlugins`' picking.
#[derive(Clone, Copy, Debug, Default)]
pub struct KitPlugin;

impl Plugin for KitPlugin {
    fn build(&self, app: &mut App) {
        assert!(
            app.is_plugin_added::<InterfaceThemePlugin>(),
            "KitPlugin needs the theme: add InterfaceThemePlugin before KitPlugin"
        );
        add_if_missing(app, InputFocusPlugin);
        add_if_missing(app, InputDispatchPlugin);
        add_if_missing(app, PointerFocusPlugin);
        add_if_missing(app, TabNavigationPlugin);
        add_if_missing(app, ButtonPlugin);
        app.add_observer(menu_list::walk_menu_list)
            .add_observer(dialog::answer_escape)
            .add_observer(dialog::stop_acquire_focus_at_dialog)
            .add_observer(menu_list::select_activated_row)
            .add_observer(menu_list::disable_unavailable_row)
            .add_observer(menu_list::enable_available_row)
            .add_observer(tooltip::request_page_on_click);
        app.add_message::<TooltipBodyRequested>()
            .add_message::<TooltipPageRequested>()
            .init_resource::<TooltipState>()
            .init_resource::<TooltipSettings>()
            .configure_sets(
                Update,
                (TooltipSystems::Step, TooltipSystems::Place)
                    .chain()
                    .before(InterfaceSystems::Follow),
            )
            .add_systems(
                Update,
                (
                    tooltip::step_tooltips.in_set(TooltipSystems::Step),
                    tooltip::place_tooltips.in_set(TooltipSystems::Place),
                ),
            );
        app.init_resource::<Motion>()
            .init_resource::<Time>()
            .add_systems(
                Update,
                card_motion::move_cards.after(InterfaceSystems::Follow),
            );
        imperial_rent::install(app);
        // The keeper writes `InputFocus` and `InputFocusVisible`, which the follow
        // systems read: it runs before them, so a restored focus shows in the same update.
        app.add_systems(
            Update,
            dialog::keep_focus_in_dialog.before(InterfaceSystems::Follow),
        );
        app.add_systems(
            Update,
            (
                cut_part::follow_part_state,
                dialog::follow_dialog_status,
                key::apply_key_looks,
                link::apply_link_looks,
                menu_list::follow_menu_lists,
                table_row::apply_row_looks,
                view_badge::follow_theme,
            )
                .in_set(InterfaceSystems::Follow),
        );
        app.add_systems(
            PostUpdate,
            link::keep_lines_whole.after(UiSystems::PostLayout),
        );
    }
}

#[cfg(test)]
mod tests {
    use bevy::input::InputPlugin;
    use bevy::prelude::{
        App, BackgroundColor, Entity, IntoScheduleConfigs, ResMut, Text, TextColor, Update,
    };

    use super::KitPlugin;
    use crate::kit::test_support;
    use crate::kit::view_badge;
    use crate::theme::{ColorToken, InterfaceSystems, InterfaceThemePlugin, Theme};

    /// Writes the observer theme on every update.
    fn switch_to_observer(mut theme: ResMut<Theme>) {
        *theme = Theme::observer();
    }

    #[test]
    fn a_system_ordered_before_follow_has_its_theme_painted_in_the_same_update() {
        let mut app = App::new();
        app.add_plugins((InputPlugin, InterfaceThemePlugin::headless(), KitPlugin));
        let badge = test_support::spawn_with(&mut app, view_badge::view_badge);
        app.update();
        app.add_systems(Update, switch_to_observer.before(InterfaceSystems::Follow));
        app.update();
        let observer = Theme::observer();
        let world = app.world();
        assert_eq!(
            world.entity(badge).get::<BackgroundColor>().map(|c| c.0),
            Some(observer.color(ColorToken::Gold))
        );
        let words: Option<Entity> = test_support::descendants(world, badge)
            .into_iter()
            .find(|entity| world.entity(*entity).contains::<Text>());
        assert_eq!(
            words.and_then(|entity| world.entity(entity).get::<Text>().map(|t| t.0.clone())),
            Some("FULL VIEW".to_owned())
        );
        assert_eq!(
            words.and_then(|entity| world.entity(entity).get::<TextColor>().map(|c| c.0)),
            Some(observer.color(ColorToken::OnGold))
        );
    }

    #[test]
    #[should_panic(expected = "add InterfaceThemePlugin before KitPlugin")]
    fn the_kit_plugin_without_the_theme_plugin_panics() {
        let mut app = App::new();
        app.add_plugins(KitPlugin);
    }
}
