//! The read-only view, the computed states, and the frame order of the reducer.

use bevy::ecs::system::RunSystemOnce as _;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;

use super::intent::{Navigate, PopoverKind};
use super::plugin::NavigationPlugin;
use super::snapshot::NavigationSnapshot as At;
use super::state::{Comparing, Launch, Overlay, Popover, Screen, TitleMenu, WorldLive};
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
    }
}

#[test]
fn the_world_is_clear_only_at_the_live_world_with_no_popover() {
    for (target, ..) in positions() {
        assert_eq!(
            target.world_clear(),
            target == At::in_game(),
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
            target == At::in_game(),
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
