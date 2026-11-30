//! `NavigationPlugin`: registers the states, the message and the reducer.

use bevy::ecs::schedule::{common_conditions, ScheduleConfigs};
use bevy::ecs::system::ScheduleSystem;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;

use super::intent::Navigate;
use super::legacy;
use super::reducer::{self, NavigationRefusals, NavigationSet};
use super::state::{Comparing, Launch, Overlay, Popover, Screen, TitleMenu, WorldLive};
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
            .add_sub_state::<TitleMenu>()
            .add_sub_state::<Launch>()
            .add_sub_state::<Overlay>()
            .add_sub_state::<Popover>()
            .add_computed_state::<WorldLive>()
            .add_computed_state::<Comparing>()
            .add_message::<Navigate>()
            .init_resource::<NavigationRefusals>()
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
    /// One point of a frame: the reducer when an intent waits, then the legacy mirror.
    ///
    /// The mirror runs in the same set, after the reducer, with no run condition, so a system
    /// ordered after the point sees the old fields that match the tree.
    fn point(set: NavigationSet) -> ScheduleConfigs<ScheduleSystem> {
        (
            reducer::reduce.run_if(common_conditions::on_message::<Navigate>),
            legacy::mirror,
        )
            .chain()
            .in_set(set)
    }
}
