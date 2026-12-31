//! The table of allowed transitions, row by row, and the cases it refuses.

use bevy::prelude::*;

use super::intent::{Navigate, PopoverKind, TitlePage};
use super::place::Place;
use super::reducer::NavigationRefusals;
use super::snapshot::NavigationSnapshot as At;
use super::state::{ClassesPlate, Launch, MapLevel, Popover, TitleMenu};
use super::support;
use crate::map::UsState;
use crate::observer::ObserverSession;

/// One row of the table: where it starts, the intent, and where it ends.
struct Row {
    label: &'static str,
    from: At,
    intent: Navigate,
    to: At,
}

const fn row(label: &'static str, from: At, intent: Navigate, to: At) -> Row {
    Row {
        label,
        from,
        intent,
        to,
    }
}

/// The plan's table, in its order. The two session rows run with a continuable session.
fn rows() -> Vec<Row> {
    let mut rows = title_rows();
    rows.extend(game_rows());
    rows.extend(interface_tour_rows());
    rows.extend(map_level_rows());
    rows
}

fn state(county: &str) -> UsState {
    UsState::of_county(county).expect("a state")
}

/// The game with this state open on the map.
fn in_state(county: &str) -> At {
    At::in_game().with_map_level(MapLevel::State(state(county)))
}

/// The rows of the map's level.
fn map_level_rows() -> Vec<Row> {
    vec![
        row(
            "OpenState over the country",
            At::in_game(),
            Navigate::OpenState(state("26163")),
            in_state("26163"),
        ),
        row(
            "OpenState from another state",
            in_state("39095"),
            Navigate::OpenState(state("26163")),
            in_state("26163"),
        ),
        row(
            "OpenState in another workspace",
            At::in_game_at(Place::ORGANIZER),
            Navigate::OpenState(state("26163")),
            in_state("26163").at(Place::ORGANIZER),
        ),
        row(
            "CloseState",
            in_state("26163"),
            Navigate::CloseState,
            At::in_game(),
        ),
        row(
            "Show keeps the open state",
            in_state("26163"),
            Navigate::Show(Place::CLASSES),
            in_state("26163").at(Place::CLASSES),
        ),
        row(
            "TogglePause keeps the open state",
            in_state("26163"),
            Navigate::TogglePause,
            At::pause_menu().with_map_level(MapLevel::State(state("26163"))),
        ),
    ]
}

/// The rows of the organizer's interface tour.
fn interface_tour_rows() -> Vec<Row> {
    vec![
        row(
            "ReplayInterfaceTour",
            At::game_settings(),
            Navigate::ReplayInterfaceTour,
            At::in_game(),
        ),
        row(
            "OpenInterfaceTour",
            At::in_game(),
            Navigate::OpenInterfaceTour,
            At::interface_tour(),
        ),
        row(
            "OpenInterfaceTour replaces a popover",
            At::in_game_with_popover(PopoverKind::TimeControls),
            Navigate::OpenInterfaceTour,
            At::interface_tour(),
        ),
        row(
            "CloseInterfaceTour",
            At::interface_tour(),
            Navigate::CloseInterfaceTour,
            At::in_game(),
        ),
        row(
            "TogglePause from the interface tour",
            At::interface_tour(),
            Navigate::TogglePause,
            At::pause_menu(),
        ),
    ]
}

/// The rows from the warning through the title.
fn title_rows() -> Vec<Row> {
    let home = At::title_home();
    vec![
        row(
            "ContinueWarning",
            At::warning(),
            Navigate::ContinueWarning,
            At::intro(),
        ),
        row("FinishIntro", At::intro(), Navigate::FinishIntro, home),
        row(
            "OpenTitlePage SavedGames",
            home,
            Navigate::OpenTitlePage(TitlePage::SavedGames),
            At::title(TitleMenu::SavedGames, Launch::Idle),
        ),
        row(
            "OpenTitlePage Campaigns",
            home,
            Navigate::OpenTitlePage(TitlePage::Campaigns),
            At::title(TitleMenu::Campaigns, Launch::Idle),
        ),
        row(
            "OpenTitlePage Settings",
            home,
            Navigate::OpenTitlePage(TitlePage::Settings),
            At::title(TitleMenu::Settings, Launch::Idle),
        ),
        row(
            "Back from SavedGames",
            At::title(TitleMenu::SavedGames, Launch::Idle),
            Navigate::Back,
            home,
        ),
        row(
            "Back from Campaigns",
            At::title(TitleMenu::Campaigns, Launch::Idle),
            Navigate::Back,
            home,
        ),
        row(
            "Back from Settings",
            At::title(TitleMenu::Settings, Launch::Idle),
            Navigate::Back,
            home,
        ),
        row(
            "Back from Comparison",
            At::title(TitleMenu::Comparison, Launch::Idle),
            Navigate::Back,
            At::title(TitleMenu::SavedGames, Launch::Idle),
        ),
        row(
            "Back from game settings",
            At::game_settings(),
            Navigate::Back,
            At::pause_menu(),
        ),
        row("BeginLaunch", home, Navigate::BeginLaunch, At::launching()),
        row(
            "LaunchReady",
            At::launching(),
            Navigate::LaunchReady,
            At::in_game(),
        ),
        row(
            "LaunchFailed",
            At::launching(),
            Navigate::LaunchFailed,
            home,
        ),
        row("ContinueGame", home, Navigate::ContinueGame, At::in_game()),
    ]
}

/// The rows from the pause menu on, in the table's order.
fn game_rows() -> Vec<Row> {
    let home = At::title_home();
    vec![
        row(
            "TogglePause to the menu",
            At::in_game(),
            Navigate::TogglePause,
            At::pause_menu(),
        ),
        row(
            "TogglePause to the world",
            At::pause_menu(),
            Navigate::TogglePause,
            At::in_game(),
        ),
        row(
            "OpenGameSettings",
            At::pause_menu(),
            Navigate::OpenGameSettings,
            At::game_settings(),
        ),
        row("MainMenu", At::pause_menu(), Navigate::MainMenu, home),
        row(
            "ObserverCampaigns from the world",
            At::in_game(),
            Navigate::ObserverCampaigns,
            At::title(TitleMenu::Campaigns, Launch::Idle),
        ),
        row(
            "ObserverCampaigns from the pause menu",
            At::pause_menu(),
            Navigate::ObserverCampaigns,
            At::title(TitleMenu::Campaigns, Launch::Idle),
        ),
        row(
            "Compare",
            At::title(TitleMenu::SavedGames, Launch::Idle),
            Navigate::Compare,
            At::title(TitleMenu::Comparison, Launch::Idle),
        ),
        row(
            "ComparisonInvalidated",
            At::title(TitleMenu::Comparison, Launch::Idle),
            Navigate::ComparisonInvalidated,
            At::in_game(),
        ),
        row(
            "Quit from the world",
            At::in_game(),
            Navigate::Quit,
            At::pause_menu(),
        ),
        row(
            "Quit from the settings",
            At::game_settings(),
            Navigate::Quit,
            At::pause_menu(),
        ),
        row(
            "TogglePopover opens",
            At::in_game(),
            Navigate::TogglePopover(PopoverKind::TimeControls),
            At::in_game_with_popover(PopoverKind::TimeControls),
        ),
        row(
            "TogglePopover closes",
            At::in_game_with_popover(PopoverKind::LensPicker),
            Navigate::TogglePopover(PopoverKind::LensPicker),
            At::in_game(),
        ),
        row(
            "TogglePopover switches",
            At::in_game_with_popover(PopoverKind::TimeControls),
            Navigate::TogglePopover(PopoverKind::LensPicker),
            At::in_game_with_popover(PopoverKind::LensPicker),
        ),
        row(
            "ClosePopover",
            At::in_game_with_popover(PopoverKind::LensPicker),
            Navigate::ClosePopover,
            At::in_game(),
        ),
    ]
}

#[test]
fn every_row_of_the_table_moves_from_its_from_to_its_to() {
    for row in rows() {
        let mut app = support::navigation_app();
        app.insert_resource(support::continuable_session());
        support::put_at(&mut app, row.from);
        let reached = support::navigate(&mut app, row.intent);
        assert_eq!(
            reached, row.to,
            "row {}: ended at the wrong position",
            row.label
        );
        assert_eq!(
            support::refusals(&app),
            0,
            "row {}: the reducer refused an allowed intent",
            row.label
        );
    }
}

#[test]
fn quit_changes_nothing_off_the_game_and_is_not_a_refusal() {
    for from in [
        At::warning(),
        At::intro(),
        At::title_home(),
        At::launching(),
    ] {
        let mut app = support::navigation_app();
        support::put_at(&mut app, from);
        assert_eq!(support::navigate(&mut app, Navigate::Quit), from);
        assert_eq!(
            support::refusals(&app),
            0,
            "Quit from {from:?} is a row of the table"
        );
    }
}

/// Each intent from a position that no row of the table gives it.
fn refused_cases() -> Vec<(Navigate, At)> {
    let saved = At::title(TitleMenu::SavedGames, Launch::Idle);
    vec![
        (Navigate::ContinueWarning, At::title_home()),
        (Navigate::FinishIntro, At::warning()),
        (Navigate::OpenTitlePage(TitlePage::Settings), saved),
        (Navigate::Back, At::title_home()),
        (Navigate::Back, At::warning()),
        (Navigate::Back, At::pause_menu()),
        (Navigate::Back, At::in_game()),
        (Navigate::BeginLaunch, At::launching()),
        (Navigate::BeginLaunch, At::in_game()),
        (Navigate::LaunchReady, At::title_home()),
        (Navigate::LaunchFailed, At::title_home()),
        (Navigate::ContinueGame, At::launching()),
        (Navigate::ContinueGame, saved),
        (Navigate::ContinueGame, At::pause_menu()),
        (Navigate::TogglePause, At::title_home()),
        (Navigate::TogglePause, At::game_settings()),
        (Navigate::OpenGameSettings, At::in_game()),
        (Navigate::OpenGameSettings, At::game_settings()),
        (Navigate::MainMenu, At::in_game()),
        (Navigate::MainMenu, At::game_settings()),
        (Navigate::ObserverCampaigns, At::title_home()),
        (Navigate::Compare, At::title_home()),
        (Navigate::Compare, At::in_game()),
        (Navigate::ComparisonInvalidated, saved),
        (Navigate::ComparisonInvalidated, At::in_game()),
        (
            Navigate::TogglePopover(PopoverKind::LensPicker),
            At::pause_menu(),
        ),
        (
            Navigate::TogglePopover(PopoverKind::LensPicker),
            At::title_home(),
        ),
        (Navigate::ClosePopover, At::pause_menu()),
        (Navigate::ClosePopover, At::title_home()),
        (
            Navigate::TogglePopover(PopoverKind::TimeControls),
            At::interface_tour(),
        ),
        (Navigate::ClosePopover, At::interface_tour()),
        (Navigate::ReplayInterfaceTour, At::pause_menu()),
        (Navigate::ReplayInterfaceTour, At::in_game()),
        (Navigate::OpenInterfaceTour, At::pause_menu()),
        (Navigate::OpenInterfaceTour, At::title_home()),
        (Navigate::CloseInterfaceTour, At::in_game()),
        (
            Navigate::CloseInterfaceTour,
            At::in_game_with_popover(PopoverKind::LensPicker),
        ),
        (Navigate::CloseInterfaceTour, At::pause_menu()),
        (Navigate::OpenState(state("26163")), At::title_home()),
        (Navigate::OpenState(state("26163")), At::pause_menu()),
        (Navigate::OpenState(state("26163")), At::interface_tour()),
        (Navigate::CloseState, At::in_game()),
        (
            Navigate::CloseState,
            At::pause_menu().with_map_level(MapLevel::State(state("26163"))),
        ),
        // The plate that turns over belongs to the class workspace.
        (Navigate::TurnPlate, At::in_game()),
        (Navigate::TurnPlate, At::pause_menu()),
        (Navigate::TurnPlate, At::title_home()),
        (Navigate::ShowPlate(ClassesPlate::Ties), At::pause_menu()),
        (Navigate::ShowPlate(ClassesPlate::Ties), At::title_home()),
        (Navigate::ShowPlate(ClassesPlate::Day), At::pause_menu()),
        (Navigate::ShowCompany, At::pause_menu()),
        (Navigate::ShowCompany, At::title_home()),
        (Navigate::ShowEveryCompany, At::in_game()),
        (Navigate::ShowEveryCompany, At::title_home()),
    ]
}

#[test]
fn an_intent_that_no_row_allows_changes_nothing_and_is_counted() {
    for (intent, from) in refused_cases() {
        let mut app = support::navigation_app();
        app.insert_resource(support::continuable_session());
        support::put_at(&mut app, from);
        assert_eq!(
            support::navigate(&mut app, intent),
            from,
            "{intent:?} moved from {from:?}"
        );
        assert_eq!(
            support::refusals(&app),
            1,
            "{intent:?} from {from:?} was not counted once"
        );
        let last = app
            .world()
            .resource::<NavigationRefusals>()
            .last()
            .expect("a refusal records itself");
        assert_eq!((last.intent, last.position), (intent, from));
    }
}

#[test]
fn the_two_session_rows_need_a_session_that_can_continue() {
    for (from, intent) in [
        (At::title_home(), Navigate::ContinueGame),
        (At::pause_menu(), Navigate::TogglePause),
    ] {
        let mut without = support::navigation_app();
        support::put_at(&mut without, from);
        assert_eq!(
            support::navigate(&mut without, intent),
            from,
            "no session: {intent:?}"
        );
        assert_eq!(support::refusals(&without), 1);

        let mut quitting = support::navigation_app();
        let mut session = support::continuable_session();
        session.quit_requested = true;
        quitting.insert_resource(session);
        support::put_at(&mut quitting, from);
        assert_eq!(
            support::navigate(&mut quitting, intent),
            from,
            "quit requested: {intent:?}"
        );
        assert_eq!(support::refusals(&quitting), 1);

        let mut ready = support::navigation_app();
        ready.insert_resource(support::continuable_session());
        support::put_at(&mut ready, from);
        assert_ne!(
            support::navigate(&mut ready, intent),
            from,
            "continuable session: {intent:?}"
        );
        assert_eq!(support::refusals(&ready), 0);
        let session = ready.world().resource::<ObserverSession>();
        assert!(crate::observer_title::can_continue(session));
    }
}

#[test]
fn entering_an_overlay_resets_the_popover() {
    for overlay_intent in [Navigate::TogglePause, Navigate::Quit] {
        let mut app = support::navigation_app();
        app.insert_resource(support::continuable_session());
        support::put_at(
            &mut app,
            At::in_game_with_popover(PopoverKind::TimeControls),
        );
        let under = support::navigate(&mut app, overlay_intent);
        assert_eq!(under, At::pause_menu());
        assert_eq!(under.popover(), None, "no popover exists under an overlay");
        let back = support::navigate(&mut app, Navigate::TogglePause);
        assert_eq!(
            back.popover(),
            Some(Popover::None),
            "{overlay_intent:?} left a popover"
        );
    }
}

#[test]
fn leaving_the_title_and_returning_gives_home_and_idle() {
    let mut app = support::navigation_app();
    app.insert_resource(support::continuable_session());
    support::put_at(&mut app, At::title(TitleMenu::Settings, Launch::Pending));
    support::navigate(&mut app, Navigate::LaunchReady);
    support::navigate(&mut app, Navigate::TogglePause);
    assert_eq!(
        support::navigate(&mut app, Navigate::MainMenu),
        At::title_home()
    );

    support::put_at(&mut app, At::title(TitleMenu::Comparison, Launch::Pending));
    support::put_at(&mut app, At::in_game());
    let back = support::navigate(&mut app, Navigate::ObserverCampaigns);
    assert_eq!(back, At::title(TitleMenu::Campaigns, Launch::Idle));
    assert_eq!(
        support::navigate(&mut app, Navigate::Back),
        At::title_home()
    );
}

#[test]
fn intents_of_one_frame_apply_in_the_order_sent_each_from_the_position_it_leaves() {
    let mut app = support::navigation_app();
    app.world_mut().write_message(Navigate::ContinueWarning);
    app.world_mut().write_message(Navigate::FinishIntro);
    app.world_mut().write_message(Navigate::BeginLaunch);
    app.world_mut().write_message(Navigate::LaunchReady);
    app.world_mut().write_message(Navigate::Quit);
    app.update();
    assert_eq!(support::position(&app), At::pause_menu());
    assert_eq!(support::refusals(&app), 0);
}
