//! The doctrine and State tree reading (PER-403): the board opens it, it draws the four trunks
//! of the doctrine catalog with every node not held, and it names a node of the State's tree
//! only once City PD has used it on the organization.
use super::super::super::{tests, ActionButton, OrganizerAction, TextPart};
use crate::navigation::{support, GodMode, Perspective};
use crate::observer::ObserverSession;
use crate::organizer::{doctrine, OrganizerClient, OrganizerInspector};
use babylon_practice_contract::{
    OrganizerStateNodeUse, TreeNodeId, DETAIN_KNOWN_ORGANIZERS, OBSERVE_PUBLIC_ACTIVITY,
};
use bevy::prelude::*;

const DOCTRINE: OrganizerAction = OrganizerAction::Inspect(OrganizerInspector::Doctrine);

fn used(slug: &str, first_period: u64) -> OrganizerStateNodeUse {
    OrganizerStateNodeUse {
        node: TreeNodeId::new(slug).expect("an authored slug"),
        first_period,
    }
}

/// The admitted fixture at its live period 3, with `nodes` used on the organization.
fn fixture(nodes: Vec<OrganizerStateNodeUse>) -> App {
    let (mut app, _) = tests::admitted_scene_fixture();
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("fixture status")
        .state_nodes_used = nodes;
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .set_perspective(Perspective::PlayerKnowledge);
    app.update();
    app.update();
    app
}

fn reading_in(app: &App, view: Perspective, god_mode: GodMode) -> String {
    doctrine::reading(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
        view,
        god_mode,
    )
}

fn reading(app: &App, god_mode: GodMode) -> String {
    reading_in(app, Perspective::PlayerKnowledge, god_mode)
}

fn painted(app: &mut App, part: fn(&TextPart) -> bool) -> String {
    let world = app.world_mut();
    world
        .query::<(&TextPart, &Text)>()
        .iter(world)
        .find_map(|(found, text)| part(found).then(|| text.0.clone()))
        .expect("the workspace has the text part")
}

fn assert_in_order(text: &str, lines: &[&str]) {
    let mut from = 0;
    for line in lines {
        let at = text[from..]
            .find(line)
            .unwrap_or_else(|| panic!("{line:?} is missing or out of order: {text}"));
        from += at + line.len();
    }
}

#[test]
fn the_board_opens_the_reading_with_its_question() {
    let mut app = fixture(Vec::new());
    let world = app.world_mut();
    assert!(
        world
            .query::<&ActionButton>()
            .iter(world)
            .any(|button| button.0 == DOCTRINE),
        "the board has the reading's control"
    );
    app.world_mut().write_message(DOCTRINE);
    app.update();
    app.update();
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Doctrine
    );
    assert_eq!(
        painted(&mut app, |part| matches!(part, TextPart::InspectorTitle)),
        "Doctrine and the State"
    );
    let body = painted(&mut app, |part| matches!(part, TextPart::InspectorBody));
    assert!(
        body.starts_with(
            "Which line do we declare, and what can the police do to us now, as far as we know?\n"
        ),
        "the reading opens with its question: {body}"
    );
}

#[test]
fn the_four_trunks_show_every_node_as_not_held_with_what_it_asks_and_grants() {
    let app = fixture(Vec::new());
    let body = reading(&app, GodMode::Off);
    assert_in_order(
        &body,
        &[
            "OUR LINE · read at period 3",
            "Declaring a line is not yet in the game.",
            "MASS LINE\n",
            "1 · Social investigation · not held",
            "2 · From the masses to the masses · not held",
            "3 · Serve the people · not held",
            "DEMOCRATIC CENTRALISM\n",
            "1 · Binding meetings · not held",
            "2 · Criticism and self criticism · not held",
            "3 · Closed cells · not held",
            "ANTI-IMPERIALIST LINE · excludes trade-union economism\n",
            "1 · Labour aristocracy thesis · not held",
            "2 · Oppressed nations · not held",
            "3 · Gender strand · not held",
            "TRADE-UNION ECONOMISM · excludes the anti-imperialist line\n",
            "1 · Workplace committees · not held",
            "2 · Wage demands · not held",
            "3 · Thirty for forty · not held",
        ],
    );
    assert_eq!(body.matches("· not held").count(), 12, "{body}");
    assert!(!body.contains("· held"), "no holding is invented: {body}");
    // One node in full: what it requires and excludes, its cost and upkeep, and its grants.
    assert_in_order(
        &body,
        &[
            "3 · Serve the people · not held",
            "   Requires · From the masses to the masses",
            "   Excludes · nothing",
            "   Cost to adopt · 8 hours and $200.00",
            "   Upkeep · 2 hours a period",
            "   Grants · tag base-area",
        ],
    );
    assert_in_order(
        &body,
        &[
            "1 · Workplace committees · not held",
            "   Requires · nothing",
            "   Excludes · Labour aristocracy thesis",
            "   Grants · opens Strike; Strike may aim at a labor process; tag ",
        ],
    );
}

#[test]
fn a_state_node_is_named_only_once_it_was_used_against_us() {
    let app = fixture(vec![used(OBSERVE_PUBLIC_ACTIVITY, 2)]);
    let body = reading(&app, GodMode::Off);
    assert_in_order(
        &body,
        &[
            "THE STATE · CITY PD",
            "Node 1 · Observe public activity · used against us since period 2",
            "Node 2 · Not known to us",
            "Node 3 · Not known to us",
            "Node 4 · Not known to us",
            "Node 5 · Not known to us",
            "Node 6 · Not known to us",
        ],
    );
    for hidden in [
        "Detain",
        "Watch the workplace",
        "Informant",
        "Fusion",
        "Federal",
    ] {
        assert!(!body.contains(hidden), "{hidden:?} leaks: {body}");
    }

    let app = fixture(vec![
        used(OBSERVE_PUBLIC_ACTIVITY, 2),
        used(DETAIN_KNOWN_ORGANIZERS, 3),
    ]);
    let body = reading(&app, GodMode::Off);
    assert_in_order(
        &body,
        &[
            "Node 1 · Observe public activity · used against us since period 2",
            "Node 2 · Detain known organizers · used against us since period 3",
            "Node 3 · Not known to us",
        ],
    );

    let app = fixture(Vec::new());
    let body = reading(&app, GodMode::Off);
    assert_eq!(body.matches("· Not known to us").count(), 6, "{body}");
}

#[test]
fn the_full_view_keeps_the_known_only_rule_and_says_the_holding_is_not_received() {
    let app = fixture(vec![used(OBSERVE_PUBLIC_ACTIVITY, 2)]);
    let full = reading_in(&app, Perspective::FullObserver, GodMode::On);
    assert!(
        full.contains("FULL VIEW · The client does not receive the State's holding"),
        "{full}"
    );
    assert_eq!(full.matches("· Not known to us").count(), 5, "{full}");
    assert!(!full.contains("Informant"), "{full}");
    for (view, god_mode) in [
        (Perspective::PlayerKnowledge, GodMode::On),
        (Perspective::PlayerKnowledge, GodMode::Off),
        (Perspective::FullObserver, GodMode::Off),
    ] {
        let known = reading_in(&app, view, god_mode);
        assert!(
            !known.contains("FULL VIEW"),
            "{view:?} {god_mode:?}: {known}"
        );
    }
}
