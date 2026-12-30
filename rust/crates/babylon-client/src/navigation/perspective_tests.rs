//! The view of a campaign as a state: the switch row, the one place the state follows the
//! session, and who may read and write the session's view.

use bevy::prelude::*;

use super::god_mode::GodMode;
use super::intent::Navigate;
use super::reducer::NavigationSet;
use super::snapshot::NavigationSnapshot;
use super::state::{Perspective, Workspace};
use super::support;
use super::view::Navigation;
use crate::observer::ObserverSession;

#[test]
fn the_switch_is_allowed_at_every_position_and_moves_only_the_view() {
    for position in support::positions() {
        let mut app = support::navigation_app();
        app.insert_resource(support::continuable_session());
        support::put_at(&mut app, position);
        assert_eq!(support::perspective(&app), Perspective::FullObserver);
        assert_eq!(
            support::navigate(&mut app, Navigate::SwitchPerspective),
            position,
            "the switch at {position:?}"
        );
        assert_eq!(support::perspective(&app), Perspective::PlayerKnowledge);
        assert_eq!(support::refusals(&app), 0, "the switch at {position:?}");
    }
}

#[test]
fn two_switches_in_one_frame_return_to_the_view_and_invalidate_twice() {
    let mut app = support::navigation_app();
    app.insert_resource(support::continuable_session());
    let generation = app.world().resource::<ObserverSession>().generation;
    app.world_mut().write_message(Navigate::SwitchPerspective);
    app.world_mut().write_message(Navigate::SwitchPerspective);
    app.update();
    assert_eq!(support::perspective(&app), Perspective::FullObserver);
    let session = app.world().resource::<ObserverSession>();
    assert_eq!(session.context().perspective, Perspective::FullObserver);
    assert_eq!(session.generation, generation + 2);
}

#[test]
fn a_world_with_no_session_has_no_view_to_switch() {
    let mut app = support::navigation_app();
    support::navigate(&mut app, Navigate::SwitchPerspective);
    assert_eq!(support::perspective(&app), Perspective::FullObserver);
    assert_eq!(support::refusals(&app), 0);
}

#[test]
fn the_state_follows_a_view_the_session_takes_with_no_intent() {
    let mut app = support::navigation_app();
    app.insert_resource(support::continuable_session());
    app.update();
    for view in [Perspective::PlayerKnowledge, Perspective::FullObserver] {
        app.world_mut()
            .resource_mut::<ObserverSession>()
            .set_perspective(view);
        app.update();
        assert_eq!(support::perspective(&app), view);
    }
}

/// Whether `Navigation::is_changed` answered true in the frame.
#[derive(Resource, Default)]
struct Moved(bool);

fn record(position: Navigation, mut moved: ResMut<Moved>) {
    moved.0 = position.is_changed();
}

#[test]
fn a_change_of_the_view_is_a_change_of_the_position() {
    let mut app = support::navigation_app();
    app.insert_resource(support::continuable_session())
        .init_resource::<Moved>()
        .add_systems(Update, record.after(NavigationSet::AfterInstall));
    app.update();
    app.update();
    assert!(!app.world().resource::<Moved>().0, "a frame with no move");
    support::navigate(&mut app, Navigate::SwitchPerspective);
    assert!(app.world().resource::<Moved>().0, "the switch");
    app.update();
    assert!(!app.world().resource::<Moved>().0);
}

#[test]
fn only_the_reducer_and_the_admission_of_a_campaign_key_the_session_to_a_view() {
    assert_eq!(
        support::production_files_with(&["set_perspective("]),
        [
            "navigation/reducer.rs",
            "observer/session.rs",
            "observer_io/runtime.rs",
        ]
    );
}

/// The session's view is the key of its reads. These files read the key: the reducer, which
/// brings the state after it, and code that asks whether data, a route or a log line belongs
/// to the session's reads. Every other reader asks `Navigation::perspective`.
#[test]
fn the_key_of_the_sessions_reads_is_read_only_by_the_named_files() {
    assert_eq!(
        support::production_files_with(&["context().perspective"]),
        KEY_READERS
    );
}

const KEY_READERS: [&str; 15] = [
    "class_graph/read.rs",
    "navigation/reducer.rs",
    "observer_controls.rs",
    "observer_io/qualification/advance.rs",
    "observer_io/qualification/proof.rs",
    "observer_io/runtime.rs",
    "observer_ui.rs",
    "organizer/qualification_input.rs",
    "production/accounting/worker.rs",
    "production/navigation.rs",
    "production/view.rs",
    "session_log.rs",
    "turn_money.rs",
    "visit_history/history.rs",
    "wiki/page.rs",
];

/// The scene workspace `Navigation::scene` answered in the frame, for each kind of campaign.
#[derive(Resource, Default)]
struct Scenes(Option<(Workspace, Workspace)>);

fn record_scenes(position: Navigation, mut scenes: ResMut<Scenes>) {
    scenes.0 = Some((position.scene(false), position.scene(true)));
}

#[test]
fn outside_a_game_the_scene_is_the_workspace_the_campaign_opens_in() {
    let mut app = support::navigation_app();
    app.init_resource::<Scenes>()
        .add_systems(Update, record_scenes.after(NavigationSet::AfterInstall));
    for position in support::positions() {
        support::put_at(&mut app, position);
        app.update();
        let expected = match position.workspace() {
            Some(workspace) => (workspace, workspace),
            None => (Workspace::Map, Workspace::Organizer),
        };
        assert_eq!(app.world().resource::<Scenes>().0, Some(expected));
    }
    for place in support::places() {
        support::put_at(&mut app, NavigationSnapshot::in_game_at(place));
        app.update();
        let workspace = place.workspace();
        assert_eq!(
            app.world().resource::<Scenes>().0,
            Some((workspace, workspace))
        );
    }
}

/// An organizer campaign as admission leaves it: keyed to the organization's earned knowledge.
fn organizer_session() -> ObserverSession {
    let mut session = support::continuable_session();
    session.organizer_enabled = true;
    session.set_perspective(Perspective::PlayerKnowledge);
    session
}

#[test]
fn in_god_mode_an_organizer_campaign_switches_to_the_full_view_and_back() {
    let mut app = support::navigation_app();
    assert_eq!(*app.world().resource::<GodMode>(), GodMode::On);
    app.insert_resource(organizer_session());
    app.update();
    assert_eq!(support::perspective(&app), Perspective::PlayerKnowledge);
    support::navigate(&mut app, Navigate::SwitchPerspective);
    assert_eq!(support::perspective(&app), Perspective::FullObserver);
    support::navigate(&mut app, Navigate::SwitchPerspective);
    assert_eq!(support::perspective(&app), Perspective::PlayerKnowledge);
    assert_eq!(support::refusals(&app), 0);
}

#[test]
fn out_of_god_mode_the_table_refuses_an_organizer_campaign_the_full_view() {
    let mut app = support::navigation_app();
    app.insert_resource(GodMode::Off)
        .insert_resource(organizer_session());
    app.update();
    support::navigate(&mut app, Navigate::SwitchPerspective);
    assert_eq!(support::perspective(&app), Perspective::PlayerKnowledge);
    assert_eq!(
        app.world()
            .resource::<ObserverSession>()
            .context()
            .perspective,
        Perspective::PlayerKnowledge
    );
    assert_eq!(support::refusals(&app), 1);
}

#[test]
fn turning_god_mode_off_lets_an_organizer_campaign_leave_the_full_view_but_not_return() {
    let mut app = support::navigation_app();
    app.insert_resource(organizer_session());
    app.update();
    support::navigate(&mut app, Navigate::SwitchPerspective);
    assert_eq!(support::perspective(&app), Perspective::FullObserver);
    app.insert_resource(GodMode::Off);
    support::navigate(&mut app, Navigate::SwitchPerspective);
    assert_eq!(
        support::perspective(&app),
        Perspective::PlayerKnowledge,
        "the switch back to the earned knowledge is allowed out of god mode"
    );
    support::navigate(&mut app, Navigate::SwitchPerspective);
    assert_eq!(support::perspective(&app), Perspective::PlayerKnowledge);
    assert_eq!(support::refusals(&app), 1, "the full view stays refused");
}

#[test]
fn out_of_god_mode_an_observer_campaign_still_switches_view() {
    let mut app = support::navigation_app();
    app.insert_resource(GodMode::Off)
        .insert_resource(support::continuable_session());
    support::navigate(&mut app, Navigate::SwitchPerspective);
    assert_eq!(support::perspective(&app), Perspective::PlayerKnowledge);
    assert_eq!(support::refusals(&app), 0);
}
