//! `Reach`: a handler reads the place it has moved to, and the system asks for it once.

use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;

use super::intent::Navigate;
use super::place::Place;
use super::reach::Reach;
use super::snapshot::NavigationSnapshot;
use super::state::{OrganizerInspector, Workspace};
use super::support;
use super::view::Navigation;

#[test]
fn a_handler_reads_the_place_it_moved_to_before_the_reducer_runs() {
    let mut reach = Reach::at(Some(Place::ORGANIZER));
    reach.inspect(OrganizerInspector::Evidence);
    assert_eq!(reach.inspector(), OrganizerInspector::Evidence);
    reach.show(Place::MAP);
    assert_eq!(reach.workspace(), Some(Workspace::Map));
    assert_eq!(reach.inspector(), OrganizerInspector::Closed);
}

#[test]
fn closing_the_inspector_keeps_another_workspace_and_opening_one_enters_the_organizers() {
    for place in support::places() {
        let mut reach = Reach::at(Some(place));
        reach.inspect(OrganizerInspector::Closed);
        // History is not a reading: it is closed with `close_history`.
        let expected = match place {
            Place::Organizer(inspector) if inspector.is_reading() => Place::ORGANIZER,
            other => other,
        };
        assert_eq!(reach.place(), Some(expected), "closing at {place:?}");
        reach.inspect(OrganizerInspector::Notes);
        assert_eq!(
            reach.place(),
            Some(Place::Organizer(OrganizerInspector::Notes)),
            "opening at {place:?}"
        );
    }
}

#[test]
fn entering_the_classes_workspace_closes_its_rail_and_staying_keeps_it() {
    for place in support::places() {
        let mut reach = Reach::at(Some(place));
        reach.enter(Workspace::Classes);
        let expected = match place {
            Place::Classes(_) => place,
            _ => Place::CLASSES,
        };
        assert_eq!(reach.place(), Some(expected), "entering from {place:?}");
        reach.enter(Workspace::Map);
        assert_eq!(reach.place(), Some(Place::MAP), "leaving from {place:?}");
    }
}

#[test]
fn the_classes_workspace_has_history_and_neither_dossier_nor_readings() {
    let mut reach = Reach::at(Some(Place::CLASSES));
    reach.open_dossier();
    reach.open_readings();
    assert_eq!(reach.place(), Some(Place::CLASSES));
    reach.open_history();
    assert!(reach.shows_history());
    assert_eq!(reach.workspace(), Some(Workspace::Classes));
    reach.close_history();
    assert_eq!(reach.place(), Some(Place::CLASSES));
}

#[test]
fn outside_a_game_no_move_reaches_a_place() {
    let mut reach = Reach::at(None);
    reach.show(Place::MAP);
    reach.inspect(OrganizerInspector::Evidence);
    assert_eq!(reach.place(), None);
    assert_eq!(reach.inspector(), OrganizerInspector::Closed);
}

/// Moves twice through one reach and asks after each; returns the intents sent.
fn asked(app: &mut App, moves: [Place; 2]) -> Vec<Navigate> {
    app.world_mut()
        .run_system_once(
            move |position: Navigation, mut navigate: MessageWriter<Navigate>| {
                let mut reach = Reach::from(&position);
                for place in moves {
                    reach.show(place);
                    reach.ask(&mut navigate);
                }
            },
        )
        .expect("the system runs");
    app.world_mut()
        .resource_mut::<Messages<Navigate>>()
        .drain()
        .collect()
}

#[test]
fn the_system_asks_once_for_each_place_reached_and_never_for_the_place_it_has() {
    let mut app = support::navigation_app();
    support::put_at(&mut app, NavigationSnapshot::in_game_at(Place::ORGANIZER));
    assert_eq!(asked(&mut app, [Place::ORGANIZER, Place::ORGANIZER]), []);
    let evidence = Place::Organizer(OrganizerInspector::Evidence);
    assert_eq!(
        asked(&mut app, [evidence, evidence]),
        [Navigate::Show(evidence)]
    );
    assert_eq!(
        asked(&mut app, [evidence, Place::MAP]),
        [Navigate::Show(evidence), Navigate::Show(Place::MAP)]
    );

    support::put_at(&mut app, NavigationSnapshot::title_home());
    assert_eq!(asked(&mut app, [evidence, Place::MAP]), []);
}
