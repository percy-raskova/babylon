//! The read-only view, the computed states, and the frame order of the reducer.

use bevy::ecs::system::RunSystemOnce as _;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;

use super::intent::{Navigate, PopoverKind, TitlePage};
use super::place::Place;
use super::plugin::NavigationPlugin;
use super::snapshot::NavigationSnapshot as At;
use super::state::{
    ClassesRail, Comparing, Launch, MapRail, OrganizerInspector, Overlay, Popover, ProductionRail,
    Screen, TitleMenu, Workspace, WorldLive,
};
use super::support;
use super::view::Navigation;
use crate::observer_io::ObserverSet;

/// The computed answers (`WorldLive`, `Comparing`) the tree gives at each position.
///
/// The table is written by hand. A position of [`support::positions`] that it lacks is a failure.
fn expected_answers() -> Vec<(At, bool, bool)> {
    let page = |page| At::title(page, Launch::Idle);
    vec![
        (At::warning(), false, false),
        (At::intro(), false, false),
        (At::title_home(), false, false),
        (At::launching(), false, false),
        (page(TitleMenu::SavedGames), false, false),
        (page(TitleMenu::Campaigns), false, false),
        (page(TitleMenu::Settings), false, false),
        (page(TitleMenu::Comparison), false, true),
        (
            At::title(TitleMenu::SavedGames, Launch::Pending),
            false,
            false,
        ),
        (
            At::title(TitleMenu::Campaigns, Launch::Pending),
            false,
            false,
        ),
        (
            At::title(TitleMenu::Settings, Launch::Pending),
            false,
            false,
        ),
        (
            At::title(TitleMenu::Comparison, Launch::Pending),
            false,
            true,
        ),
        (At::in_game(), true, false),
        (
            At::in_game_with_popover(PopoverKind::TimeControls),
            true,
            false,
        ),
        (
            At::in_game_with_popover(PopoverKind::LensPicker),
            true,
            false,
        ),
        (At::interface_tour(), true, false),
        (At::pause_menu(), false, false),
        (At::game_settings(), false, false),
    ]
}

/// Every position the constructors give, with the computed answers there.
fn positions() -> Vec<(At, bool, bool)> {
    let expected = expected_answers();
    support::positions()
        .into_iter()
        .map(|position| {
            *expected
                .iter()
                .find(|(known, ..)| *known == position)
                .unwrap_or_else(|| panic!("the table of answers lacks {position:?}"))
        })
        .collect()
}

#[test]
fn the_computed_states_exist_exactly_where_their_sources_say() {
    for (target, world_live, comparing) in positions() {
        let mut app = support::navigation_app();
        support::put_at(&mut app, target);
        let world = app.world();
        assert_eq!(
            world.contains_resource::<State<WorldLive>>(),
            world_live,
            "WorldLive at {target:?}"
        );
        assert_eq!(
            world.contains_resource::<State<Comparing>>(),
            comparing,
            "Comparing at {target:?}"
        );
        assert_eq!(
            target.world_live(),
            world_live,
            "snapshot WorldLive at {target:?}"
        );
        assert_eq!(
            target.comparing(),
            comparing,
            "snapshot Comparing at {target:?}"
        );
    }
}

#[test]
fn a_sub_state_exists_only_under_its_parent_value() {
    for (target, ..) in positions() {
        let mut app = support::navigation_app();
        support::put_at(&mut app, target);
        let world = app.world();
        let on_title = target.screen() == Screen::Title;
        let in_game = target.screen() == Screen::InGame;
        assert_eq!(world.contains_resource::<State<TitleMenu>>(), on_title);
        assert_eq!(world.contains_resource::<State<Launch>>(), on_title);
        assert_eq!(world.contains_resource::<State<Overlay>>(), in_game);
        assert_eq!(
            world.contains_resource::<State<Popover>>(),
            target.world_live(),
            "Popover at {target:?}"
        );
        assert_eq!(world.contains_resource::<State<Workspace>>(), in_game);
        assert_eq!(
            world.contains_resource::<State<MapRail>>(),
            target.workspace() == Some(Workspace::Map),
            "MapRail at {target:?}"
        );
        assert_eq!(
            world.contains_resource::<State<ProductionRail>>(),
            target.workspace() == Some(Workspace::Production),
            "ProductionRail at {target:?}"
        );
        assert_eq!(
            world.contains_resource::<State<OrganizerInspector>>(),
            target.workspace() == Some(Workspace::Organizer),
            "OrganizerInspector at {target:?}"
        );
        assert_eq!(
            world.contains_resource::<State<ClassesRail>>(),
            target.workspace() == Some(Workspace::Classes),
            "ClassesRail at {target:?}"
        );
    }
}

/// The live world with no popover, in each workspace.
fn clear_worlds() -> [At; 3] {
    [
        At::in_game(),
        At::in_game_at(Place::PRODUCTION),
        At::in_game_at(Place::ORGANIZER),
    ]
}

#[test]
fn the_world_is_clear_only_at_the_live_world_with_no_popover() {
    for (target, ..) in positions() {
        assert_eq!(
            target.world_clear(),
            clear_worlds().contains(&target),
            "snapshot world_clear at {target:?}"
        );
        let mut app = support::navigation_app();
        support::put_at(&mut app, target);
        let read = app
            .world_mut()
            .run_system_once(|navigation: Navigation| navigation.world_clear())
            .expect("the view reads the states");
        assert_eq!(
            read,
            clear_worlds().contains(&target),
            "view world_clear at {target:?}"
        );
    }
}

fn read_navigation(navigation: Navigation) -> (At, bool, bool) {
    assert_eq!(navigation.screen(), navigation.snapshot().screen());
    assert_eq!(navigation.title_page(), navigation.snapshot().title_page());
    assert_eq!(navigation.launch(), navigation.snapshot().launch());
    assert_eq!(navigation.overlay(), navigation.snapshot().overlay());
    assert_eq!(navigation.popover(), navigation.snapshot().popover());
    (
        navigation.snapshot(),
        navigation.world_live(),
        navigation.comparing(),
    )
}

#[test]
fn the_view_and_the_snapshot_agree_with_the_states_at_every_position() {
    for (target, world_live, comparing) in positions() {
        let mut app = support::navigation_app();
        support::put_at(&mut app, target);
        let read = app
            .world_mut()
            .run_system_once(read_navigation)
            .expect("the view reads the states");
        assert_eq!(read, (target, world_live, comparing), "view at {target:?}");
        assert_eq!(support::position(&app), target);
    }
}

#[test]
fn answers_that_do_not_exist_at_a_position_are_none() {
    let title = At::title_home();
    assert_eq!((title.overlay(), title.popover()), (None, None));
    let paused = At::pause_menu();
    assert_eq!(
        (paused.title_page(), paused.launch(), paused.popover()),
        (None, None, None)
    );
    let warning = At::warning();
    assert_eq!(
        (
            warning.title_page(),
            warning.launch(),
            warning.overlay(),
            warning.popover()
        ),
        (None, None, None, None)
    );
}

/// The frame points at which a probe system records the screen it sees.
#[derive(Resource, Default)]
struct Seen {
    receive: Option<Screen>,
    install: Option<Screen>,
    paint: Option<Screen>,
}

fn send_once(mut sent: Local<bool>, mut intents: MessageWriter<Navigate>) {
    if !*sent {
        *sent = true;
        intents.write(Navigate::ContinueWarning);
    }
}

#[test]
fn an_intent_sent_in_input_is_seen_by_the_systems_after_it_in_the_same_frame() {
    let mut app = support::navigation_app();
    app.init_resource::<Seen>().add_systems(
        Update,
        (
            send_once.in_set(ObserverSet::Input),
            (|navigation: Navigation, mut seen: ResMut<Seen>| {
                seen.receive = Some(navigation.screen());
            })
            .in_set(ObserverSet::Receive),
            (|navigation: Navigation, mut seen: ResMut<Seen>| {
                seen.install = Some(navigation.screen());
            })
            .in_set(ObserverSet::Install),
            (|navigation: Navigation, mut seen: ResMut<Seen>| {
                seen.paint = Some(navigation.screen());
            })
            .in_set(ObserverSet::Paint),
        ),
    );
    app.update();
    let seen = app.world().resource::<Seen>();
    assert_eq!(
        (seen.receive, seen.install, seen.paint),
        (
            Some(Screen::Intro),
            Some(Screen::Intro),
            Some(Screen::Intro)
        )
    );
}

fn send_in_receive(mut sent: Local<bool>, mut intents: MessageWriter<Navigate>) {
    if !*sent {
        *sent = true;
        intents.write(Navigate::ContinueWarning);
    }
}

#[test]
fn an_intent_sent_in_receive_is_seen_in_install_and_paint_but_not_in_receive() {
    let mut app = support::navigation_app();
    app.init_resource::<Seen>().add_systems(
        Update,
        (
            send_in_receive.in_set(ObserverSet::Receive),
            (|navigation: Navigation, mut seen: ResMut<Seen>| {
                seen.receive = Some(navigation.screen());
            })
            .in_set(ObserverSet::Receive)
            .after(send_in_receive),
            (|navigation: Navigation, mut seen: ResMut<Seen>| {
                seen.install = Some(navigation.screen());
            })
            .in_set(ObserverSet::Install),
            (|navigation: Navigation, mut seen: ResMut<Seen>| {
                seen.paint = Some(navigation.screen());
            })
            .in_set(ObserverSet::Paint),
        ),
    );
    app.update();
    let seen = app.world().resource::<Seen>();
    assert_eq!(
        (seen.receive, seen.install, seen.paint),
        (
            Some(Screen::Warning),
            Some(Screen::Intro),
            Some(Screen::Intro)
        )
    );
}

fn send_launch_in_input(mut sent: Local<bool>, mut intents: MessageWriter<Navigate>) {
    if !*sent {
        *sent = true;
        intents.write(Navigate::BeginLaunch);
    }
}

#[test]
fn an_intent_is_applied_once_although_the_reducer_runs_three_times_a_frame() {
    let mut app = support::navigation_app();
    support::put_at(&mut app, At::title_home());
    app.add_systems(Update, send_launch_in_input.in_set(ObserverSet::Input));
    app.update();
    assert_eq!(support::position(&app), At::launching());
    assert_eq!(
        support::refusals(&app),
        0,
        "a second application would refuse BeginLaunch from Pending"
    );
    app.update();
    app.update();
    assert_eq!(
        support::refusals(&app),
        0,
        "the drained intent came back in a later frame"
    );
}

#[test]
fn the_plugin_builds_beside_a_states_plugin_that_the_app_already_has() {
    let mut app = App::new();
    app.add_plugins(StatesPlugin).add_plugins(NavigationPlugin);
    app.update();
    assert_eq!(support::position(&app), At::warning());
}

/// What `Navigation::is_changed` answered at each frame of a probe system.
#[derive(Resource, Default)]
struct Signals(Vec<bool>);

fn record_signal(position: Navigation, mut signals: ResMut<Signals>) {
    signals.0.push(position.is_changed());
}

/// A navigation app with a probe that records the signal each frame, at the paint point.
fn probed_app() -> App {
    let mut app = support::navigation_app();
    app.init_resource::<Signals>()
        .insert_resource(support::continuable_session())
        .add_systems(Update, record_signal.in_set(ObserverSet::Paint));
    app
}

/// Runs one frame and answers what the probe saw in it.
fn frame_signal(app: &mut App) -> bool {
    app.update();
    *app.world()
        .resource::<Signals>()
        .0
        .last()
        .expect("the probe ran this frame")
}

/// Moves the app with a real intent and answers what the probe saw in that frame.
///
/// The app first settles for two frames, the second of which must be quiet, so the answer is the
/// move's own and not left over from an earlier move or from the probe's first run.
fn signal_of_move(app: &mut App, intent: Navigate) -> bool {
    frame_signal(app);
    assert!(!frame_signal(app), "the app settles before the move");
    let before = support::refusals(app);
    let moved_to = support::navigate(app, intent);
    assert_eq!(
        support::refusals(app),
        before,
        "{intent:?} was refused at {moved_to:?}"
    );
    *app.world()
        .resource::<Signals>()
        .0
        .last()
        .expect("probe ran")
}

#[test]
fn the_signal_is_true_on_the_first_run_and_false_on_a_later_frame_with_no_intent() {
    let mut app = probed_app();
    assert!(frame_signal(&mut app), "the first run of a system");
    assert!(!frame_signal(&mut app), "a frame with no intent");
    assert!(!frame_signal(&mut app), "and another");
}

#[test]
fn the_signal_is_true_after_a_screen_change() {
    let mut app = probed_app();
    assert!(signal_of_move(&mut app, Navigate::ContinueWarning));
    assert!(
        !frame_signal(&mut app),
        "the move is over on the next frame"
    );
}

#[test]
fn the_signal_is_true_after_a_title_page_change() {
    let mut app = probed_app();
    support::put_at(&mut app, At::title_home());
    assert!(signal_of_move(
        &mut app,
        Navigate::OpenTitlePage(TitlePage::Campaigns)
    ));
    assert!(signal_of_move(&mut app, Navigate::Back));
}

#[test]
fn the_signal_is_true_after_the_launch_mode_changes() {
    let mut app = probed_app();
    support::put_at(&mut app, At::title_home());
    assert!(signal_of_move(&mut app, Navigate::BeginLaunch));
    assert!(signal_of_move(&mut app, Navigate::LaunchFailed));
}

#[test]
fn the_signal_is_true_after_an_overlay_opens_and_closes() {
    let mut app = probed_app();
    support::put_at(&mut app, At::in_game());
    assert!(signal_of_move(&mut app, Navigate::TogglePause));
    assert_eq!(support::position(&app), At::pause_menu());
    assert!(signal_of_move(&mut app, Navigate::OpenGameSettings));
    assert!(signal_of_move(&mut app, Navigate::Back));
    assert!(signal_of_move(&mut app, Navigate::TogglePause));
    assert_eq!(support::position(&app), At::in_game());
}

#[test]
fn the_signal_is_true_after_a_popover_opens_and_closes() {
    let mut app = probed_app();
    support::put_at(&mut app, At::in_game());
    assert!(signal_of_move(
        &mut app,
        Navigate::TogglePopover(PopoverKind::TimeControls)
    ));
    assert!(signal_of_move(
        &mut app,
        Navigate::TogglePopover(PopoverKind::LensPicker)
    ));
    assert!(signal_of_move(&mut app, Navigate::ClosePopover));
    assert_eq!(support::position(&app), At::in_game());
}

#[test]
fn the_signal_is_true_when_the_game_is_left_for_the_title_and_when_the_title_is_left_for_the_game()
{
    let mut app = probed_app();
    support::put_at(&mut app, At::pause_menu());
    assert!(signal_of_move(&mut app, Navigate::MainMenu));
    assert_eq!(support::position(&app), At::title_home());
    assert!(signal_of_move(&mut app, Navigate::ContinueGame));
    assert_eq!(support::position(&app), At::in_game());
    assert!(signal_of_move(&mut app, Navigate::ObserverCampaigns));
    assert!(signal_of_move(&mut app, Navigate::Back));
    support::put_at(&mut app, At::launching());
    assert!(signal_of_move(&mut app, Navigate::LaunchReady));
    assert_eq!(support::position(&app), At::in_game());
}

#[test]
fn the_signal_is_false_after_a_refused_intent() {
    let mut app = probed_app();
    assert!(!signal_is_stale_after(&mut app));
    let before = support::refusals(&app);
    support::navigate(&mut app, Navigate::FinishIntro);
    assert_eq!(support::refusals(&app), before + 1, "the table refuses it");
    assert!(!*app.world().resource::<Signals>().0.last().expect("ran"));
}

/// Settles the first-run signal and answers whether a further frame still signals.
fn signal_is_stale_after(app: &mut App) -> bool {
    frame_signal(app);
    frame_signal(app)
}

#[test]
fn the_signal_is_false_after_an_accepted_intent_that_leaves_the_position() {
    let mut app = probed_app();
    support::put_at(&mut app, At::title_home());
    let before = support::refusals(&app);
    assert!(!signal_is_stale_after(&mut app));
    assert_eq!(
        support::navigate(&mut app, Navigate::Quit),
        At::title_home(),
        "Quit on the title changes nothing"
    );
    assert_eq!(support::refusals(&app), before, "and is not refused");
    assert!(!*app.world().resource::<Signals>().0.last().expect("ran"));

    support::put_at(&mut app, At::in_game());
    frame_signal(&mut app);
    assert!(!frame_signal(&mut app));
    assert_eq!(
        support::navigate(&mut app, Navigate::ClosePopover),
        At::in_game()
    );
    assert_eq!(support::refusals(&app), before, "ClosePopover is accepted");
    assert!(!*app.world().resource::<Signals>().0.last().expect("ran"));
}
