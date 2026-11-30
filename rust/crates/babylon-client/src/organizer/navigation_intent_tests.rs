//! The organizer's senders of `ClosePopover`: Organize and the evidence reader.

use super::tests;
use super::{OrganizerAction, OrganizerEvidenceRequested};
use crate::navigation::{support, NavigationPlugin, NavigationSnapshot, PopoverKind};
use bevy::prelude::*;

/// The organizer app with the state tree placed at `position`; the mirror has written the
/// old fields.
fn organizer_at(position: NavigationSnapshot) -> App {
    let (mut app, _, _) = tests::organizer_navigation();
    app.add_plugins(NavigationPlugin);
    support::put_at(&mut app, position);
    app.update();
    app
}

#[test]
fn organize_closes_the_popover_in_a_live_game_and_sends_nothing_under_the_pause_menu() {
    let mut app = organizer_at(NavigationSnapshot::in_game_with_popover(
        PopoverKind::LensPicker,
    ));
    app.world_mut().write_message(OrganizerAction::Open);
    app.update();
    assert_eq!(support::position(&app), NavigationSnapshot::in_game());
    assert_eq!(support::refusals(&app), 0);

    let mut app = organizer_at(NavigationSnapshot::pause_menu());
    app.world_mut().write_message(OrganizerAction::Open);
    app.update();
    assert_eq!(support::position(&app), NavigationSnapshot::pause_menu());
    assert_eq!(support::refusals(&app), 0);
}

#[test]
fn the_evidence_reader_closes_the_popover_in_a_live_game_and_sends_nothing_elsewhere() {
    let mut app = organizer_at(NavigationSnapshot::in_game_with_popover(
        PopoverKind::LensPicker,
    ));
    app.world_mut().trigger(OrganizerEvidenceRequested);
    app.update();
    assert_eq!(support::position(&app), NavigationSnapshot::in_game());
    assert_eq!(support::refusals(&app), 0);

    for position in [
        NavigationSnapshot::pause_menu(),
        NavigationSnapshot::game_settings(),
        NavigationSnapshot::title_home(),
    ] {
        let mut app = organizer_at(position);
        app.world_mut().trigger(OrganizerEvidenceRequested);
        app.update();
        assert_eq!(support::position(&app), position);
        assert_eq!(
            support::refusals(&app),
            0,
            "evidence reader at {position:?}"
        );
    }
}
