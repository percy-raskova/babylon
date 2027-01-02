//! Test support: put an app at a position in the tree, send an intent, read the position.
//!
//! Tests of other modules call these. They live in `navigation/`, so they may
//! write a `NextState` where the rest of the client may not.

use std::fs;
use std::path::Path;

use babylon_persistence::identity::CampaignId;
use bevy::prelude::*;
use bevy::state::state::FreelyMutableState;
use bevy::state::state::StateTransition;
use uuid::Uuid;

use super::intent::Navigate;
use super::intent::PopoverKind;
use super::place::Place;
use super::plugin::NavigationPlugin;
use super::reducer::{self, NavigationRefusals};
use super::snapshot::NavigationSnapshot;
use super::state::{
    CirculationRail, ClassesRail, Launch, MapRail, MarketRail, OrganizerInspector, Perspective,
    ProductionRail, TitleMenu, Workspace,
};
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
/// so that a guard is proved at every position the tree holds. Every game position here is
/// on the map with its inspector; [`places`] lists the places of a game.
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

/// The places of a game that tests walk: each workspace with its rail closed, with History
/// and with one or two other values of its rail.
pub(crate) fn places() -> Vec<Place> {
    vec![
        Place::MAP,
        Place::Map(MapRail::Dossier),
        Place::Map(MapRail::History),
        Place::PRODUCTION,
        Place::Production(ProductionRail::Readings),
        Place::Production(ProductionRail::History),
        Place::ORGANIZER,
        Place::Organizer(OrganizerInspector::Evidence),
        Place::Organizer(OrganizerInspector::FoodRun),
        Place::Organizer(OrganizerInspector::History),
        Place::CLASSES,
        Place::Classes(ClassesRail::History),
        Place::CIRCULATION,
        Place::Circulation(CirculationRail::History),
        Place::MARKET,
        Place::Market(MarketRail::History),
    ]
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

/// As [`place_at`], and a game keeps the place it has, as [`put_at_keeping_place`] says.
pub(crate) fn place_at_keeping_place(app: &mut App, position: NavigationSnapshot) {
    if !app.is_plugin_added::<NavigationPlugin>() {
        app.add_plugins(NavigationPlugin);
    }
    app.world_mut().run_schedule(StateTransition);
    put_at_keeping_place(app, position);
}

/// Puts the app at `target` and keeps the place of the game it is in.
///
/// The constructors of [`NavigationSnapshot`] put a game on the map. A test of another
/// workspace walks the screens, overlays and popovers with them and stays in its workspace.
pub(crate) fn put_at_keeping_place(app: &mut App, target: NavigationSnapshot) {
    let target = position(app)
        .place()
        .map_or(target, |place| target.at(place));
    put_at(app, target);
}

/// The position of the app now.
pub(crate) fn position(app: &App) -> NavigationSnapshot {
    NavigationSnapshot::read(app.world())
}

/// Puts the app at `target` through real state transitions, so `OnEnter` and `OnExit` run.
///
/// The move goes in steps, each a run of `StateTransition`: the screen, then the
/// title page, launch mode, overlay and workspace, then the rail, then the popover. It skips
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
    set_next(world, target.workspace());
    set_next(world, target.map_level());
    world.run_schedule(StateTransition);
    set_next(world, target.map_rail());
    set_next(world, target.production_rail());
    set_next(world, target.organizer_inspector());
    set_next(world, target.classes_rail());
    set_next(world, target.circulation_rail());
    set_next(world, target.market_rail());
    world.run_schedule(StateTransition);
    set_next(world, target.popover());
    world.run_schedule(StateTransition);
    // A fixture keys its session before it places the app; the state follows as in a frame.
    reducer::follow_session(world);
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

/// Puts an app that is in a game at `place`, through real state transitions, and keeps the
/// rest of its position.
///
/// # Panics
/// Panics when the app is not in a game.
pub(crate) fn show(app: &mut App, place: Place) {
    assert!(position(app).place().is_some(), "only a game has a place");
    let target = position(app).at(place);
    put_at(app, target);
}

/// Puts an app at `place`, with the state tree added when the app lacks it: a game moves to
/// the place and keeps the rest of its position, and any other position becomes the live
/// game at the place.
pub(crate) fn open(app: &mut App, place: Place) {
    if !app.is_plugin_added::<NavigationPlugin>() {
        app.add_plugins(NavigationPlugin);
    }
    app.world_mut().run_schedule(StateTransition);
    if position(app).place().is_some() {
        show(app, place);
    } else {
        put_at(app, NavigationSnapshot::in_game_at(place));
    }
}

/// The place of the game the app is in. An app outside a game, or one with no state tree,
/// gives the map: `open` then puts it in the live game.
fn game_place(app: &App) -> Place {
    if app.is_plugin_added::<NavigationPlugin>() {
        position(app).place().unwrap_or(Place::MAP)
    } else {
        Place::MAP
    }
}

/// Opens History in the workspace the app is in, as [`open`] does a place.
pub(crate) fn open_history(app: &mut App) {
    let place = game_place(app).with_history();
    open(app, place);
}

/// Closes History where it shows and keeps the rest of the position.
pub(crate) fn close_history(app: &mut App) {
    let place = game_place(app).without_history();
    open(app, place);
}

/// Opens the Archive dossier on the map, as [`open`] does a place.
pub(crate) fn open_dossier(app: &mut App) {
    open(app, Place::Map(MapRail::Dossier));
}

/// Closes the Archive dossier where it shows and keeps the rest of the position.
pub(crate) fn close_dossier(app: &mut App) {
    let place = game_place(app).without_dossier();
    open(app, place);
}

/// Opens the readings in the production view, as [`open`] does a place.
pub(crate) fn open_readings(app: &mut App) {
    open(app, Place::Production(ProductionRail::Readings));
}

/// Closes the readings where they show and keeps the rest of the position.
pub(crate) fn close_readings(app: &mut App) {
    let place = game_place(app).without_readings();
    open(app, place);
}

/// The view of the app now.
pub(crate) fn perspective(app: &App) -> Perspective {
    *app.world().resource::<State<Perspective>>().get()
}

/// Puts the app in `view`, with the state tree added when the app lacks it.
///
/// It keys the session to the view with no pause and no invalidation, when the app has a
/// session, and moves the state. It runs no frame.
pub(crate) fn view(app: &mut App, view: Perspective) {
    if !app.is_plugin_added::<NavigationPlugin>() {
        app.add_plugins(NavigationPlugin);
    }
    let world = app.world_mut();
    world.run_schedule(StateTransition);
    if let Some(mut session) = world.get_resource_mut::<ObserverSession>() {
        session.key_view(view);
    }
    set_next(world, Some(view));
    world.run_schedule(StateTransition);
}

/// The workspace of a world; `None` outside a game.
pub(crate) fn workspace_in(world: &World) -> Option<Workspace> {
    NavigationSnapshot::read(world).workspace()
}

/// The organizer's inspector of a world; closed outside the organizer's workspace.
pub(crate) fn inspector_in(world: &World) -> OrganizerInspector {
    NavigationSnapshot::read(world).inspector()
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

/// The text of a source file before its inline test module, which is the last item of a file.
fn production_part(text: &str) -> &str {
    let mut end = text.len();
    for (at, _) in text.match_indices("#[cfg(test)]\n") {
        let item = text[at..].lines().nth(1).unwrap_or_default();
        let item = item.trim_start_matches("pub(crate) ");
        let item = item.trim_start_matches("pub(super) ");
        if item.starts_with("mod ") && item.ends_with('{') {
            end = at;
            break;
        }
    }
    &text[..end]
}

/// The production text of every source file of the client: each file under `src` up to its
/// inline test module, with its path from `src`. Files that hold only tests are left out.
pub(crate) fn production_sources() -> Vec<(String, String)> {
    fn walk(directory: &Path, root: &Path, found: &mut Vec<(String, String)>) {
        for entry in fs::read_dir(directory).expect("the source directory reads") {
            let path = entry.expect("the entry reads").path();
            if path.is_dir() {
                walk(&path, root, found);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                let name = path
                    .strip_prefix(root)
                    .expect("the file is under the root")
                    .to_string_lossy()
                    .replace('\\', "/");
                if name.ends_with("tests.rs") || name.ends_with("support.rs") {
                    continue;
                }
                let text = fs::read_to_string(&path).expect("the source reads");
                found.push((name, production_part(&text).to_owned()));
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    walk(&root, &root, &mut found);
    assert!(found.len() > 100, "the walk found the client's sources");
    found
}

/// The files of [`production_sources`] whose production text holds any of `forms`, sorted.
pub(crate) fn production_files_with(forms: &[&str]) -> Vec<String> {
    let mut files: Vec<String> = production_sources()
        .into_iter()
        .filter(|(_, text)| forms.iter().any(|form| text.contains(form)))
        .map(|(name, _)| name)
        .collect();
    files.sort();
    files
}
