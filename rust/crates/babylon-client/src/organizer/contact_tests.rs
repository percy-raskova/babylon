//! Contact's card table: the board opens it where the live period deals an engagement, the
//! player loads a hand, plays it out against the State's dice or leaves it to the engine, and the
//! engagement is drafted, reviewed and submitted like every other ruling.
use super::super::super::{self as ui, tests, ActionButton, OrganizerAction};
use crate::navigation::support;
use crate::observer::ObserverSession;
use crate::organizer::contact::{ContactControl, Them};
use crate::organizer::{contact, contact_table, table_room, OrganizerClient, OrganizerInspector};
use babylon_interface::theme::InterfaceThemePlugin;
use babylon_persistence::runtime_session::{OrganizerChoice, RuntimeSessionRequest};
use babylon_practice_contract::{
    EngagementFaction, EngagementFactionCrew, FactionChance, FactionTarget,
    OrganizerAgitationNotice, ENGAGEMENT_UNUSED,
};
use bevy::prelude::*;
use table_room::Boards;

const CONTACT: OrganizerAction = OrganizerAction::Inspect(OrganizerInspector::Contact);

/// The admitted fixture at its live period, dealt an engagement at our workplace.
fn dealt() -> App {
    let (mut app, _) = tests::admitted_scene_fixture();
    app.add_plugins(InterfaceThemePlugin::headless());
    table_room::install(&mut app);
    contact_table::install(&mut app);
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
        let mut offer = contact::dealt(period + 1, 11);
        client.contact.follow(Some(&mut offer));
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
        "Pass" => ContactControl::Pass,
        "Draft the engagement" => ContactControl::Draft,
        "Start over" => ContactControl::Reset,
        "Go to the militia instead" => ContactControl::Face(Them::Militia),
        "Go to the State instead" => ContactControl::Face(Them::State),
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

/// Whether the card at `position` is on the table and can be pressed.
fn picks(app: &mut App, position: u8) -> bool {
    let wanted = OrganizerAction::Contact(ContactControl::Pick(position));
    let world = app.world_mut();
    world
        .query::<&ActionButton>()
        .iter(world)
        .any(|button| button.0 == wanted)
        && ui::enabled(
            wanted,
            world.resource::<OrganizerClient>(),
            world.resource::<ObserverSession>(),
        )
}

/// Presses the card at `position`, which must be on the table.
fn pick(app: &mut App, position: u8) {
    assert!(picks(app, position), "no card {position} to press");
    app.world_mut()
        .write_message(OrganizerAction::Contact(ContactControl::Pick(position)));
    app.update();
    app.update();
}

/// Presses the first card of the hand that can be played, or passes.
fn play_or_pass(app: &mut App) {
    match (0..6).find(|position| picks(app, *position)) {
        Some(position) => pick(app, position),
        None => tests::press_named(app, "Pass"),
    }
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
        text.contains("The State: 6 officers of City PD and 1 investigator."),
        "{text}"
    );
    assert!(picks(&mut app, 0), "every card of the deck can be loaded");
    assert!(!shown(&mut app, "Pass"));
}

#[test]
fn the_boards_lie_under_the_head_of_the_page() {
    let mut app = dealt();
    let world = app.world_mut();
    let boards = world
        .query_filtered::<&ZIndex, With<Boards>>()
        .iter(world)
        .copied()
        .collect::<Vec<_>>();
    assert_eq!(boards.len(), 2, "Contact's and Doctrine's");
    assert!(
        boards.iter().all(|order| order.0 < 0),
        "the way back is spawned first and stays on top"
    );
}

#[test]
fn a_hand_played_out_on_the_table_is_drafted_and_reviewed() {
    let mut app = dealt();
    pick(&mut app, 0);
    pick(&mut app, 2);
    assert!(body(&app).contains("loaded 2 of 6"), "{}", body(&app));
    tests::press_named(&mut app, "Seal the hand");
    for _ in 0..24 {
        if shown(&mut app, "Draft the engagement") {
            break;
        }
        play_or_pass(&mut app);
    }
    assert!(body(&app).contains("Outcome: "), "{}", body(&app));
    app.update();
    let stamped = {
        let world = app.world_mut();
        world
            .query::<&Text>()
            .iter(world)
            .any(|text| ["CLEAN", "COSTLY", "BLOWN", "ABORTED"].contains(&text.0.as_str()))
    };
    assert!(stamped, "the table stamps how the fight came out");
    tests::press_named(&mut app, "Draft the engagement");
    let OrganizerChoice::Engage(engagement) = app.world().resource::<OrganizerClient>().choice()
    else {
        panic!("the table drafts the engagement")
    };
    assert_eq!(&engagement.hand[..3], &[0, 2, ENGAGEMENT_UNUSED]);
    assert!(!engagement.auto);
    assert!(engagement.plays[0] != ENGAGEMENT_UNUSED);
    tests::press_named(&mut app, "Look over the plan");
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
    pick(&mut app, 0);
    tests::press_named(&mut app, "Play it for us");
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
fn where_the_militia_can_be_found_we_choose_whom_we_go_to() {
    let mut app = dealt();
    // Nobody to go to: the table faces the State and offers no other side.
    assert!(!shown(&mut app, "Go to the militia instead"));
    assert!(!shown(&mut app, "Go to the State instead"));
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let offer = client.engagement.as_mut().expect("the deal");
        offer.sought = Some(EngagementFaction {
            chance: FactionChance::Thins,
            target: FactionTarget::Sought,
            program_pays: true,
            crews: vec![EngagementFactionCrew {
                site: [1; 32],
                people: 9,
                beside_ours: false,
            }],
        });
    }
    pick(&mut app, 0);
    assert!(body(&app).contains("against City PD"), "{}", body(&app));
    tests::press_named(&mut app, "Go to the militia instead");
    let text = body(&app);
    assert!(text.contains("against the militia"), "{text}");
    assert!(text.contains("We go to the militia: 9 people"), "{text}");
    assert!(text.contains("loaded 1 of 6"), "the hand stays: {text}");

    // The same deal told again leaves us facing whom we faced.
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let client = &mut *client;
        let mut again = client.engagement.clone().expect("the deal");
        std::mem::swap(&mut again.state.faction, &mut again.sought);
        client.engagement = Some(again);
        client.contact.follow(client.engagement.as_mut());
    }
    assert!(body(&app).contains("against the militia"));

    let drafted = |app: &mut App| {
        tests::press_named(app, "Play it for us");
        match app.world().resource::<OrganizerClient>().choice() {
            OrganizerChoice::Engage(engagement) => engagement.seeks_faction,
            other => panic!("the engine drafts the engagement, not {other:?}"),
        }
    };
    assert!(drafted(&mut app));
    // Drafting leaves the table; the choice is still there to change when we come back to it.
    app.world_mut().write_message(CONTACT);
    app.update();
    app.update();
    assert!(shown(&mut app, "Go to the State instead"));
    tests::press_named(&mut app, "Go to the State instead");
    assert!(body(&app).contains("against City PD"));
    assert!(!drafted(&mut app));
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
    pick(&mut app, 0);
    assert!(shown(&mut app, "Start over"));
    assert!(usable(&app, "Start over"));
    tests::press_named(&mut app, "Seal the hand");
    play_or_pass(&mut app);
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
