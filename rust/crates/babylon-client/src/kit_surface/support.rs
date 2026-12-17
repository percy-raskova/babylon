//! Test support: an app with the state tree and the kit installed.

use bevy::input::InputPlugin;
use bevy::prelude::{App, IntoScheduleConfigs, MinimalPlugins, Update};

use super::KitClientPlugin;
use crate::navigation::NavigationPlugin;
use crate::observer_io::ObserverSet;

/// A headless app with the state tree and the kit in its headless form.
///
/// It has the observer sets chained as the client does and has run no frame.
/// Spawn a kit tree with the kit's own `spawn_with` helper or a system, then `update`.
pub(crate) fn kit_app() -> App {
    let mut app = App::new();
    app.configure_sets(
        Update,
        (
            ObserverSet::Input,
            ObserverSet::Receive,
            ObserverSet::Install,
            ObserverSet::Paint,
        )
            .chain(),
    )
    .add_plugins((
        MinimalPlugins,
        InputPlugin,
        NavigationPlugin,
        KitClientPlugin::headless(),
    ));
    app
}
