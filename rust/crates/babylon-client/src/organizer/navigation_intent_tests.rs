//! The organizer's senders of `ClosePopover`: Organize and the evidence reader.

use super::tests;
use super::{OrganizerAction, OrganizerEvidenceRequested};
use crate::navigation::Place;
use crate::navigation::{support, NavigationSnapshot, OrganizerInspector, PopoverKind};
use bevy::prelude::*;

/// The organizer app with the state tree placed at `position`.
fn organizer_at(position: NavigationSnapshot) -> App {
    let (mut app, _, _) = tests::organizer_navigation();
    support::put_at_keeping_place(&mut app, position);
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
    assert_eq!(
        support::position(&app),
        NavigationSnapshot::in_game_at(Place::ORGANIZER)
    );
    assert_eq!(support::refusals(&app), 0);

    let mut app = organizer_at(NavigationSnapshot::pause_menu());
    app.world_mut().write_message(OrganizerAction::Open);
    app.update();
    // The workspace under the menu is the organizer's; the menu stays and no popover intent is sent.
    assert_eq!(
        support::position(&app),
        NavigationSnapshot::pause_menu().at(Place::ORGANIZER)
    );
    assert_eq!(support::refusals(&app), 0);
}

#[test]
fn the_evidence_reader_closes_the_popover_in_a_live_game_and_sends_nothing_elsewhere() {
    let mut app = organizer_at(NavigationSnapshot::in_game_with_popover(
        PopoverKind::LensPicker,
    ));
    app.world_mut().trigger(OrganizerEvidenceRequested);
    app.update();
    assert_eq!(
        support::position(&app),
        NavigationSnapshot::in_game_at(Place::Organizer(OrganizerInspector::Evidence))
    );
    assert_eq!(support::refusals(&app), 0);

    for position in [
        NavigationSnapshot::pause_menu(),
        NavigationSnapshot::game_settings(),
        NavigationSnapshot::title_home(),
    ] {
        let mut app = organizer_at(position);
        app.world_mut().trigger(OrganizerEvidenceRequested);
        app.update();
        // In a game the reader shows in the organizer's workspace; the title has no workspace.
        assert_eq!(
            support::position(&app),
            position.at(Place::Organizer(OrganizerInspector::Evidence))
        );
        assert_eq!(
            support::refusals(&app),
            0,
            "evidence reader at {position:?}"
        );
    }
}
