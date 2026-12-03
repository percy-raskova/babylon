//! Test support: put an app at a position in the tree, send an intent, read the position.
//!
//! Tests of other modules call these. They live in `navigation/`, so they may
//! write a `NextState` where the rest of the client may not.

use babylon_persistence::identity::CampaignId;
use bevy::prelude::*;
use bevy::state::state::FreelyMutableState;
use bevy::state::state::StateTransition;
use uuid::Uuid;

use super::intent::Navigate;
use super::intent::PopoverKind;
use super::plugin::NavigationPlugin;
use super::reducer::NavigationRefusals;
use super::snapshot::NavigationSnapshot;
use super::state::{Launch, TitleMenu};
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;

/// A headless app with `NavigationPlugin` and the observer sets chained, at the first position
/// (the warning), with its initial transitions applied.
///
/// Add your own plugins and systems to the returned app. Move it with
/// [`put_at`] and [`navigate`].
pub(crate) fn navigation_app() -> App {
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
    .add_plugins(NavigationPlugin);
    app.update();
    app
}

/// A session that the pause menu and the title may continue, as `observer_title::can_continue` reads it.
pub(crate) fn continuable_session() -> ObserverSession {
    let mut session = ObserverSession::new(CampaignId::from_uuid(Uuid::from_u128(1)));
    session.connected_fixture();
    session.ready(0, None);
    session.foundation_digest = Some("admitted".into());
    assert!(
        session.installed(&session.context()),
        "the fixture session installs its own context"
    );
    session
}

/// Every position the tree can hold, each named by a constructor of [`NavigationSnapshot`].
///
/// Eighteen in all: the warning, the introduction, each of the five title pages with each of
/// the two launch modes (`BeginLaunch` has a row from every page), the live game with no
/// popover, with each popover and under the interface tour, the pause menu and in-game settings. Tests walk this list,
/// so that a guard is proved at every position the tree holds.
pub(crate) fn positions() -> Vec<NavigationSnapshot> {
    let mut all = vec![NavigationSnapshot::warning(), NavigationSnapshot::intro()];
    for launch in [Launch::Idle, Launch::Pending] {
        for page in [
            TitleMenu::Home,
            TitleMenu::SavedGames,
            TitleMenu::Campaigns,
            TitleMenu::Settings,
            TitleMenu::Comparison,
        ] {
            all.push(NavigationSnapshot::title(page, launch));
        }
    }
    all.extend([
        NavigationSnapshot::in_game(),
        NavigationSnapshot::in_game_with_popover(PopoverKind::TimeControls),
        NavigationSnapshot::in_game_with_popover(PopoverKind::LensPicker),
        NavigationSnapshot::interface_tour(),
        NavigationSnapshot::pause_menu(),
        NavigationSnapshot::game_settings(),
    ]);
    all
}

/// Adds the state tree to `app` when it lacks it and puts the app at `position`.
///
/// Beyond [`put_at`]: the plugin is added only if absent, and the app's initial state
/// transitions run first, so the states exist and `put_at` moves the app through real
/// transitions. It runs no frame.
pub(crate) fn place_at(app: &mut App, position: NavigationSnapshot) {
    if !app.is_plugin_added::<NavigationPlugin>() {
        app.add_plugins(NavigationPlugin);
    }
    app.world_mut().run_schedule(StateTransition);
    put_at(app, position);
}

/// The position of the app now.
pub(crate) fn position(app: &App) -> NavigationSnapshot {
    NavigationSnapshot::read(app.world())
}

/// Puts the app at `target` through real state transitions, so `OnEnter` and `OnExit` run.
///
/// The move goes in three steps, each a run of `StateTransition`: the screen,
/// then the title page, launch mode and overlay, then the popover. It skips
/// the reducer and its table, so a test can start from any position the tree
/// holds, with or without a session.
///
/// # Panics
/// Panics when the app does not end at `target`.
pub(crate) fn put_at(app: &mut App, target: NavigationSnapshot) {
    let world = app.world_mut();
    set_next(world, Some(target.screen()));
    world.run_schedule(StateTransition);
    set_next(world, target.title_page());
    set_next(world, target.launch());
    set_next(world, target.overlay());
    world.run_schedule(StateTransition);
    set_next(world, target.popover());
    world.run_schedule(StateTransition);
    assert_eq!(
        position(app),
        target,
        "the app did not reach the position put_at asked for"
    );
}

fn set_next<S: FreelyMutableState>(world: &mut World, next: Option<S>) {
    if let Some(state) = next {
        world.resource_mut::<NextState<S>>().set_if_different(state);
    }
}

/// Sends the intent, runs one frame so the reducer applies it, and returns the position.
pub(crate) fn navigate(app: &mut App, intent: Navigate) -> NavigationSnapshot {
    app.world_mut().write_message(intent);
    app.update();
    position(app)
}

/// How many intents the reducer has refused so far.
pub(crate) fn refusals(app: &App) -> u64 {
    app.world().resource::<NavigationRefusals>().count()
}
