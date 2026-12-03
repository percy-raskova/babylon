//! The way into the live world, for an integration test's app.

use babylon_client::navigation::Navigate;
use bevy::prelude::*;

/// Opens the live world the way the player does: through the warning, the introduction and a
/// launch. The app must hold `NavigationPlugin`.
pub fn open_the_live_world(app: &mut App) {
    for intent in [
        Navigate::ContinueWarning,
        Navigate::FinishIntro,
        Navigate::BeginLaunch,
        Navigate::LaunchReady,
    ] {
        app.world_mut().write_message(intent);
        app.update();
    }
}
