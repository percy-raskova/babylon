//! The plugin that installs the kit in the client, and the start-up warm-up plate.

use babylon_interface::kit::plate::{self, BodyPadding, PlateSpec};
use babylon_interface::kit::{ramp_rule, KitPlugin, PartState};
use babylon_interface::theme::{InterfaceFonts, InterfaceSystems, InterfaceThemePlugin, Theme};
use bevy::prelude::{
    App, Commands, GlobalZIndex, IntoScheduleConfigs, Node, Plugin, PositionType, Res, Startup,
    Update, Val,
};
use bevy::state::state_scoped::DespawnOnExit;

use super::declare::{self, KitSurface};
use crate::decision_surface::SurfaceId;
use crate::navigation::{NavigationSet, Screen};
use crate::observer_io::ObserverSet;
use crate::perspective_theme;

/// The title in the warm-up plate. The warning screen covers it, so no player reads it.
const WARM_UP_TITLE: &str = "Warm-up";

/// Installs the theme and the kit in the client, and declares the kit trees it spawns.
///
/// `KitClientPlugin::default()` is the game's form: it goes after `DefaultPlugins` and
/// before the shell's plugins. `KitClientPlugin::headless` is for tests with no asset
/// plugin. At start-up it spawns one small titled plate below every other root, so the
/// pipelines of a sliced frame, a shadow and a gradient are warm before the first screen
/// that shows a cut part; it leaves with the warning screen. The plate holds a sliced frame,
/// a cut shadow, a nameplate tab and, in its body, a ramp rule (a gradient).
#[derive(Clone, Copy, Debug, Default)]
pub struct KitClientPlugin {
    theme: InterfaceThemePlugin,
}

impl KitClientPlugin {
    /// The form for tests: the theme in its headless form, with no asset plugin.
    #[cfg(test)]
    #[must_use]
    pub const fn headless() -> Self {
        Self {
            theme: InterfaceThemePlugin::headless(),
        }
    }
}

impl Plugin for KitClientPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((self.theme, KitPlugin));
        crate::ui::block::install(app);
        app.configure_sets(
            Update,
            InterfaceSystems::Follow
                .after(ObserverSet::Paint)
                .after(NavigationSet::AfterInstall),
        );
        app.add_systems(
            Update,
            declare::declare_kit_trees
                .after(NavigationSet::AfterInstall)
                .after(ObserverSet::Paint)
                .before(InterfaceSystems::Follow),
        );
        app.add_systems(
            Update,
            perspective_theme::follow_view
                .after(NavigationSet::AfterInstall)
                .before(InterfaceSystems::Follow),
        );
        // The warning covers the plate. A window that starts past it would show the plate.
        app.add_systems(
            Startup,
            spawn_warm_up.run_if(bevy::prelude::in_state(Screen::Warning)),
        );
    }
}

/// Spawns the warm-up plate at the window's top left, below every other root.
fn spawn_warm_up(mut commands: Commands, theme: Res<Theme>, fonts: Res<InterfaceFonts>) {
    let slots = plate::plate(
        &mut commands,
        &theme,
        &fonts,
        PlateSpec {
            title: Some(WARM_UP_TITLE),
            state: PartState::Neutral,
            body: BodyPadding::Padded,
            footer: false,
        },
    );
    let rule = ramp_rule::ramp_rule(&mut commands, &theme);
    commands.entity(slots.body).add_child(rule);
    commands
        .entity(slots.root)
        .entry::<Node>()
        .and_modify(|mut node| {
            node.position_type = PositionType::Absolute;
            node.left = Val::Px(0.0);
            node.top = Val::Px(0.0);
        });
    commands.entity(slots.root).insert((
        KitSurface(SurfaceId::TitleLockup),
        DespawnOnExit(Screen::Warning),
        GlobalZIndex(-1),
    ));
}

#[cfg(test)]
mod tests {
    use babylon_interface::kit::{Plate, RampRule};
    use bevy::prelude::{App, Entity, GlobalZIndex, Text, With};

    use crate::decision_surface::{DeclaredSurface, SurfaceId};
    use crate::kit_surface::support;
    use crate::navigation::support as navigation_support;
    use crate::navigation::NavigationSnapshot;

    #[test]
    fn the_warm_up_plate_exists_on_the_warning_and_is_gone_on_the_intro() {
        let mut app = support::kit_app();
        app.update();
        let plates: Vec<Entity> = app
            .world_mut()
            .query_filtered::<Entity, With<Plate>>()
            .iter(app.world())
            .collect();
        assert_eq!(plates.len(), 1, "one warm-up plate on the warning");
        let root = plates[0];
        assert_eq!(
            app.world().entity(root).get::<GlobalZIndex>(),
            Some(&GlobalZIndex(-1))
        );
        let ramps = |app: &mut App| {
            app.world_mut()
                .query_filtered::<Entity, With<RampRule>>()
                .iter(app.world())
                .count()
        };
        assert_eq!(ramps(&mut app), 1, "one ramp rule in the warm-up plate");
        let titles = app
            .world_mut()
            .query_filtered::<&DeclaredSurface, With<Text>>()
            .iter(app.world())
            .map(|declared| declared.id)
            .collect::<Vec<_>>();
        assert_eq!(titles, [SurfaceId::TitleLockup]);
        assert_eq!(
            navigation_support::position(&app),
            NavigationSnapshot::warning()
        );

        navigation_support::put_at(&mut app, NavigationSnapshot::intro());
        assert!(app.world().get_entity(root).is_err(), "gone on the intro");
        assert_eq!(ramps(&mut app), 0, "no ramp rule on the intro");
    }
}
