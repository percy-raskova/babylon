//! `NavigationPlugin`: registers the states, the message and the reducer.

use bevy::ecs::schedule::ScheduleConfigs;
use bevy::ecs::system::ScheduleSystem;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;

use super::god_mode::GodMode;
use super::intent::Navigate;
use super::reducer::{self, NavigationRefusals, NavigationSet};
use super::state::{
    CirculationRail, ClassesPlate, ClassesRail, Comparing, Launch, MapLevel, MapRail, MarketPlate,
    MarketRail, OrganizerInspector, Overlay, Perspective, Popover, ProductionRail, Screen,
    TitleMenu, Workspace, WorldLive,
};
use crate::observer_io::ObserverSet;

/// Registers the state tree, the `Navigate` message and the reducer.
///
/// It adds `StatesPlugin` when the app lacks it: `DefaultPlugins` carries it
/// and `MinimalPlugins` does not. It orders the reducer against
/// `ObserverSet`, so the app configures those sets (as `ObserverIoPlugin`
/// does) for the frame order to hold.
pub struct NavigationPlugin;

impl Plugin for NavigationPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<StatesPlugin>() {
            app.add_plugins(StatesPlugin);
        }
        app.init_state::<Screen>()
            .init_state::<Perspective>()
            .add_sub_state::<TitleMenu>()
            .add_sub_state::<Launch>()
            .add_sub_state::<Overlay>()
            .add_sub_state::<Popover>()
            .add_sub_state::<Workspace>()
            .add_sub_state::<MapLevel>()
            .add_sub_state::<MapRail>()
            .add_sub_state::<ProductionRail>()
            .add_sub_state::<OrganizerInspector>()
            .add_sub_state::<ClassesRail>()
            .add_sub_state::<CirculationRail>()
            .add_sub_state::<MarketRail>()
            .add_sub_state::<ClassesPlate>()
            .add_sub_state::<MarketPlate>()
            .add_computed_state::<WorldLive>()
            .add_computed_state::<Comparing>()
            .add_message::<Navigate>()
            .init_resource::<NavigationRefusals>()
            // The app inserts the start-up value; a test app keeps the default.
            .init_resource::<GodMode>()
            .add_systems(
                Update,
                Self::point(NavigationSet::AfterInput)
                    .after(ObserverSet::Input)
                    .before(ObserverSet::Receive),
            )
            .add_systems(
                Update,
                Self::point(NavigationSet::AfterReceive)
                    .after(ObserverSet::Receive)
                    .before(ObserverSet::Install),
            )
            .add_systems(
                Update,
                Self::point(NavigationSet::AfterInstall)
                    .after(ObserverSet::Install)
                    .before(ObserverSet::Paint),
            );
    }
}

impl NavigationPlugin {
    /// One point of a frame: the reducer, when an intent waits or the view must follow the
    /// session.
    fn point(set: NavigationSet) -> ScheduleConfigs<ScheduleSystem> {
        reducer::reduce.run_if(reducer::due).in_set(set)
    }
}
