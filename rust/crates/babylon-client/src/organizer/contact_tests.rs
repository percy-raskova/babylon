//! Contact's card table: the board opens it where the live period deals an engagement, the
//! player loads a hand, plays it out against the State's dice or leaves it to the engine, and the
//! engagement is drafted, reviewed and submitted like every other ruling.
use super::super::super::{self as ui, tests, OrganizerAction};
use crate::navigation::support;
use crate::observer::ObserverSession;
use crate::organizer::contact::ContactControl;
use crate::organizer::{contact, OrganizerClient, OrganizerInspector};
use babylon_persistence::runtime_session::{OrganizerChoice, RuntimeSessionRequest};
use babylon_practice_contract::{OrganizerAgitationNotice, ENGAGEMENT_UNUSED};
use bevy::prelude::*;

const CONTACT: OrganizerAction = OrganizerAction::Inspect(OrganizerInspector::Contact);

/// The admitted fixture at its live period, dealt an engagement at our workplace.
fn dealt() -> App {
    let (mut app, _) = tests::admitted_scene_fixture();
    let period = app
        .world()
        .resource::<OrganizerClient>()
        .view
        .as_ref()
        .expect("fixture status")
        .period;
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("fixture status");
        view.agitation = Some(OrganizerAgitationNotice {
            workplace_cell: 11,
            neighbourhood_cell: 12,
            agitation_hours: 1,
            workplace_readiness: 8,
            workplace_readiness_after_fade: 6,
            neighbourhood_readiness: 0,
        });
        let offer = contact::dealt(period + 1, 11);
        client.contact.follow(Some(&offer));
        client.engagement = Some(offer);
    }
    app.update();
    app.update();
    app.world_mut().write_message(CONTACT);
    app.update();
    app.update();
    app
}

fn body(app: &App) -> String {
    contact::reading(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    )
}

fn control(label: &str) -> OrganizerAction {
    OrganizerAction::Contact(match label {
        "Load or unload" => ContactControl::Load,
        "Play this card" => ContactControl::Play,
        "Pass" => ContactControl::Pass,
        "Draft the engagement" => ContactControl::Draft,
        "Start over" => ContactControl::Reset,
        other => panic!("no table control {other}"),
    })
}

fn shown(app: &mut App, label: &str) -> bool {
    let position = support::position(app);
    let world = app.world();
    ui::visible(
        control(label),
        world.resource::<OrganizerClient>(),
        world.resource::<ObserverSession>(),
        position,
        support::workspace_in(world),
    )
}

fn usable(app: &App, label: &str) -> bool {
    ui::enabled(
        control(label),
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    )
}

#[test]
fn the_board_opens_the_table_with_its_question_and_the_deal() {
    let mut app = dealt();
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Contact
    );
    let text = body(&app);
    assert!(text.starts_with(contact::QUESTION), "{text}");
    assert!(text.contains("At our workplace · period"), "{text}");
    assert!(
        text.contains("Organizer · Street · solid · 1 person"),
        "{text}"
    );
    assert!(
        text.contains("The State: 3 patrols, 1 investigators"),
        "{text}"
    );
    assert!(shown(&mut app, "Load or unload"));
    assert!(!shown(&mut app, "Play this card"));
}

#[test]
fn a_hand_played_out_on_the_table_is_drafted_and_reviewed() {
    let mut app = dealt();
    tests::press_named(&mut app, "Load or unload");
    tests::press_named(&mut app, "Next card");
    tests::press_named(&mut app, "Next card");
    tests::press_named(&mut app, "Load or unload");
    assert!(body(&app).contains("loaded 2 of 6"), "{}", body(&app));
    tests::press_named(&mut app, "Seal the hand");
    for _ in 0..24 {
        if shown(&mut app, "Draft the engagement") {
            break;
        }
        if usable(&app, "Play this card") {
            tests::press_named(&mut app, "Play this card");
        } else {
            tests::press_named(&mut app, "Pass");
        }
    }
    assert!(body(&app).contains("Outcome: "), "{}", body(&app));
    tests::press_named(&mut app, "Draft the engagement");
    let OrganizerChoice::Engage(engagement) = app.world().resource::<OrganizerClient>().choice()
    else {
        panic!("the table drafts the engagement")
    };
    assert_eq!(&engagement.hand[..3], &[0, 2, ENGAGEMENT_UNUSED]);
    assert!(!engagement.auto);
    assert!(engagement.plays[0] != ENGAGEMENT_UNUSED);
    tests::press_named(&mut app, "Review choice");
    assert!(
        matches!(
            &app.world().resource::<OrganizerClient>().outbox,
            Some(RuntimeSessionRequest::PreviewOrganizer { command, .. })
                if command.choice == OrganizerChoice::Engage(engagement)
        ),
        "review asks the runtime to preview the engagement"
    );
}

#[test]
fn the_engine_takes_the_loaded_hand_with_no_plays() {
    let mut app = dealt();
    tests::press_named(&mut app, "Load or unload");
    tests::press_named(&mut app, "Leave it to the engine");
    let OrganizerChoice::Engage(engagement) = app.world().resource::<OrganizerClient>().choice()
    else {
        panic!("the engine drafts the engagement")
    };
    assert!(engagement.auto);
    assert!(engagement
        .plays
        .iter()
        .all(|play| *play == ENGAGEMENT_UNUSED));
}

#[test]
fn no_deal_no_table() {
    let (mut app, _) = tests::admitted_scene_fixture();
    app.update();
    let position = support::position(&app);
    let world = app.world();
    assert!(
        !ui::visible(
            CONTACT,
            world.resource::<OrganizerClient>(),
            world.resource::<ObserverSession>(),
            position,
            support::workspace_in(world),
        ),
        "the board offers no table without a deal"
    );
}

#[test]
fn a_sealed_hand_cannot_start_over() {
    let mut app = dealt();
    tests::press_named(&mut app, "Load or unload");
    assert!(shown(&mut app, "Start over"));
    assert!(usable(&app, "Start over"));
    tests::press_named(&mut app, "Seal the hand");
    if usable(&app, "Play this card") {
        tests::press_named(&mut app, "Play this card");
    } else {
        tests::press_named(&mut app, "Pass");
    }
    assert!(!shown(&mut app, "Start over"));
    assert!(!usable(&app, "Start over"));
    let before = app.world().resource::<OrganizerClient>().contact.clone();
    app.world_mut()
        .write_message(OrganizerAction::Contact(ContactControl::Reset));
    app.update();
    app.update();
    assert_eq!(
        app.world().resource::<OrganizerClient>().contact,
        before,
        "the plays made on a sealed hand stand"
    );
}
