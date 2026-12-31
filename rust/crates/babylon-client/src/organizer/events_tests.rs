//! The Events reading on the organizer's board: what it paints in god mode and outside it, and
//! what the known-only view is refused.
use super::super::{tests, ActionButton, OrganizerAction, OrganizerInspectorRoot, TextPart};
use crate::navigation::{support, GodMode, Perspective};
use crate::observer::ObserverSession;
use crate::organizer::events::{self, EventsRead, ReadPeriod};
use crate::organizer::{OrganizerClient, OrganizerInspector};
use babylon_persistence::{CampaignActor, CampaignNames};
use babylon_practice_contract::{
    CausalEvent, DecisionKind, EventActor, EventCause, EventCost, EventDecision, EventKind,
    EventPractice, EventTarget, GridCell, PracticeId,
};
use bevy::prelude::*;
use serde_json::json;
use std::thread;
use std::time::Duration;

const ORDER: [u8; 32] = [0x0a; 32];

/// Period 3 of the fixture: one ordered act and its outcome, with the order's body.
fn read_period() -> ReadPeriod {
    let act = CausalEvent {
        kind: EventKind::Act,
        actor: Some(EventActor::Organization(90)),
        cell: Some(GridCell {
            row: GridCell::ROW_PROJECT_POWER,
            column: GridCell::COLUMN_POPULATION,
        }),
        practice: Some(EventPractice::Practice(PracticeId::Organize)),
        target: Some(EventTarget::Households),
        site: None,
        causes: vec![EventCause::Decision(ORDER)],
        draws: vec![],
        writes: vec![],
        cost: EventCost {
            hours: 8,
            money_micros: 0,
        },
        period: 3,
        ordinal: 0,
    };
    let outcome = CausalEvent {
        kind: EventKind::Outcome,
        actor: None,
        cell: None,
        practice: None,
        target: None,
        causes: vec![EventCause::Event(act.event_id())],
        writes: vec!["organizer/Reinforced".into()],
        cost: EventCost::default(),
        ordinal: 1,
        ..act.clone()
    };
    ReadPeriod {
        period: 3,
        events: vec![act, outcome],
        decisions: vec![EventDecision::from_body(
            ORDER,
            DecisionKind::OrganizerCommitment,
            &json!({"command": {"choice": "reinforce"}, "odds": {"reinforce": 3}}),
        )
        .expect("a JSON body")],
        names: CampaignNames {
            actors: vec![CampaignActor {
                actor: EventActor::Organization(90),
                name: "Wayne Organizing Collective".into(),
            }],
            workplaces: vec![],
        },
    }
}

/// What only god mode shows of the fixture's period.
const GOD_ONLY: [&str; 4] = [
    "GOD MODE",
    "decision 0a0a0a0a",
    "command.choice · reinforce",
    "odds.reinforce · 3",
];

/// What the full view shows of the fixture's period in either mode.
const EITHER: [&str; 4] = [
    "Events of period 3 · 2 recorded",
    "#0 · Act · Wayne Organizing Collective · Organize · to the county's households · Project power / Population · 8 hours · $0.00",
    "after #0 · Act · Wayne Organizing Collective · Organize",
    "decided by an accepted organizer order",
];

/// The admitted fixture at its live period 3 in the full view, with the period's events read.
fn events_fixture() -> App {
    let (mut app, _) = tests::admitted_scene_fixture();
    let context = app.world().resource::<ObserverSession>().context();
    assert_eq!(context.perspective, Perspective::FullObserver);
    assert_eq!(context.tick, 3);
    app.world_mut().resource_mut::<OrganizerClient>().events =
        EventsRead::answered(context, Ok(read_period()));
    app.update();
    app
}

fn open(app: &mut App) {
    app.world_mut()
        .write_message(OrganizerAction::Inspect(OrganizerInspector::Events));
    app.update();
    app.update();
}

fn painted(app: &mut App) -> String {
    tests::painted_text(app, true)
}

#[test]
fn the_board_has_a_control_that_opens_the_events_reading() {
    let mut app = events_fixture();
    let action = OrganizerAction::Inspect(OrganizerInspector::Events);
    let world = app.world_mut();
    assert!(
        world
            .query::<&ActionButton>()
            .iter(world)
            .any(|button| button.0 == action),
        "the board spawns the control"
    );
    assert!(super::super::enabled(
        action,
        world.resource::<OrganizerClient>(),
        world.resource::<ObserverSession>()
    ));
    open(&mut app);
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Events
    );
    let world = app.world_mut();
    let title = world
        .query::<(&TextPart, &Text)>()
        .iter(world)
        .find_map(|(part, text)| matches!(part, TextPart::InspectorTitle).then(|| text.0.clone()));
    assert_eq!(title.as_deref(), Some(events::TITLE));
}

#[test]
fn the_painted_reading_shows_decision_bodies_in_god_mode_and_hides_them_outside_it() {
    let mut app = events_fixture();
    open(&mut app);
    let shown = painted(&mut app);
    for words in EITHER.into_iter().chain(GOD_ONLY) {
        assert!(shown.contains(words), "{words:?} is missing: {shown}");
    }

    app.insert_resource(GodMode::Off);
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .set_changed();
    app.update();
    let play = painted(&mut app);
    for words in EITHER {
        assert!(play.contains(words), "{words:?} is missing: {play}");
    }
    for words in GOD_ONLY.into_iter().chain(["odds"]) {
        assert!(!play.contains(words), "{words:?} leaks: {play}");
    }
    assert!(play.contains("It shows no formula and never says why an actor chose."));
}

#[test]
fn the_known_only_view_is_refused_by_name_and_shows_no_event_in_either_mode() {
    let mut app = events_fixture();
    let mut session = app.world_mut().resource_mut::<ObserverSession>();
    session.set_perspective(Perspective::PlayerKnowledge);
    let context = session.context();
    // Even an answer held for the known-only observation is not shown.
    app.world_mut().resource_mut::<OrganizerClient>().events =
        EventsRead::answered(context, Ok(read_period()));
    let client = app.world().resource::<OrganizerClient>();
    let session = app.world().resource::<ObserverSession>();
    for god_mode in [GodMode::On, GodMode::Off] {
        let reading = events::reading(client, session, god_mode);
        assert!(reading.starts_with("KNOWN ONLY · "), "{reading}");
        for words in EITHER.into_iter().chain(GOD_ONLY) {
            assert!(!reading.contains(words), "{words:?} leaks: {reading}");
        }
    }
    assert!(events::reading(client, session, GodMode::On).contains("switch the view"));
    assert!(!events::reading(client, session, GodMode::Off).contains("switch the view"));
}

#[test]
fn an_answer_shows_only_for_the_observation_it_was_read_for() {
    let mut app = events_fixture();
    tests::inspect_period(&mut app, 2);
    {
        let client = app.world().resource::<OrganizerClient>();
        let session = app.world().resource::<ObserverSession>();
        assert_eq!(
            events::reading(client, session, GodMode::On),
            "Reading the committed events of period 2…"
        );
    }
    let context = app.world().resource::<ObserverSession>().context();
    app.world_mut().resource_mut::<OrganizerClient>().events =
        EventsRead::answered(context, Err("causal events refused: PeriodAbsent".into()));
    let client = app.world().resource::<OrganizerClient>();
    let session = app.world().resource::<ObserverSession>();
    assert_eq!(
        events::reading(client, session, GodMode::Off),
        "The events of period 2 were not read: causal events refused: PeriodAbsent"
    );
}

/// The page reads the turn on screen, so it stays open over an old turn as over the live one.
#[test]
fn the_events_of_an_old_turn_stand_on_an_open_page() {
    let mut app = events_fixture();
    tests::inspect_period(&mut app, 2);
    let context = app.world().resource::<ObserverSession>().context();
    let mut read = read_period();
    read.period = 2;
    app.world_mut().resource_mut::<OrganizerClient>().events =
        EventsRead::answered(context, Ok(read));
    open(&mut app);
    let world = app.world_mut();
    let page = world
        .query_filtered::<&Node, With<OrganizerInspectorRoot>>()
        .single(world)
        .expect("one page");
    assert_eq!(page.display, Display::Flex);
    let shown = painted(&mut app);
    for words in EITHER[1..]
        .iter()
        .chain(&["Events of period 2 · 2 recorded"])
    {
        assert!(shown.contains(words), "{words:?} is missing: {shown}");
    }
}

#[test]
fn a_read_that_is_refused_shows_its_refusal_and_no_event() {
    let mut app = events_fixture();
    // The fixture installs the interface only; the plugin installs the read beside it.
    events::install(&mut app);
    // No reader is configured in a test, so a read of another period ends as a named refusal.
    tests::inspect_period(&mut app, 2);
    open(&mut app);
    let mut reading = String::new();
    for _ in 0..200 {
        app.update();
        reading = painted(&mut app);
        if reading.starts_with("The events of period 2 were not read: ") {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert!(
        reading.starts_with("The events of period 2 were not read: "),
        "{reading}"
    );
    assert!(
        !reading.contains("Wayne Organizing Collective"),
        "{reading}"
    );
}
