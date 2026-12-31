//! Shared navigation regressions through native organizer and production handlers.

use crate::classes::day::Level;
use crate::navigation::support;
use crate::navigation::{ClassesPlate, MarketPlate, Navigate, Place, Workspace};
use crate::observer::Perspective;
use crate::observer_focus::ObserverFocusPolicy;
use babylon_persistence::money_journal::ShareLineKind;
use bevy::input::keyboard::Key;
use bevy::input::ButtonState;
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::input_focus::InputFocus;
use bevy::prelude::*;
use bevy::ui_widgets::Button;
use ui::OrganizerAction;

use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_ui::{ObserverCommand, ObserverFeedback, ObserverFrame};
use crate::production::{ProductionCommand, ProductionNavigation};
use crate::selection::{support as counties, Selection, Thing};
use crate::ui::dossier_card::DossierRefresh;
use crate::visit_history::{self, NavigationAction, NavigationButton, NavigationHistory};

use super::super::ui;
use super::super::{OrganizerClient, OrganizerInspector};

fn app() -> App {
    let (mut app, _, _) = ui::tests::dossier_navigation_fixture();
    app.init_resource::<ProductionNavigation>()
        .init_resource::<ObserverFrame>()
        .init_resource::<ObserverFeedback>()
        .init_resource::<DossierRefresh>()
        .init_resource::<ObserverFocusPolicy>()
        .add_message::<ProductionCommand>()
        .add_systems(
            Update,
            crate::production::navigation::navigate.in_set(ObserverSet::Input),
        );
    // This focused fixture installs organizer UI, so supply the connected shell's native
    // controls as well. Their ordinary pointer/focus admission and handler remain unchanged.
    app.world_mut()
        .commands()
        .spawn((Node::default(), TabGroup::new(0)))
        .with_children(visit_history::spawn);
    app.world_mut().flush();
    app.update();
    app
}

fn press(app: &mut App, action: NavigationAction) {
    let entity = {
        let world = app.world_mut();
        let mut query = world.query::<(Entity, &NavigationButton)>();
        query
            .iter(world)
            .find_map(|(entity, button)| {
                (button.0 == action && visible(world, entity)).then_some(entity)
            })
            .expect("the native navigation button was spawned")
    };
    app.world_mut().trigger(crate::ui::primary_click(entity));
    app.update();
    app.update();
}

fn visible(world: &World, entity: Entity) -> bool {
    let modal = world.resource::<ObserverFocusPolicy>().modal;
    let mut inside_modal = modal.is_none();
    let mut cursor = Some(entity);
    while let Some(current) = cursor {
        if world
            .get::<Node>(current)
            .is_some_and(|node| node.display == Display::None)
        {
            return false;
        }
        inside_modal |= modal == Some(current);
        cursor = world.get::<ChildOf>(current).map(ChildOf::parent);
    }
    inside_modal
}

#[test]
fn the_masthead_offers_the_class_graph_by_a_visible_button_that_names_its_key() {
    let mut app = app();
    assert_eq!(
        support::position(&app).workspace(),
        Some(Workspace::Organizer)
    );
    let world = app.world_mut();
    let buttons: Vec<Entity> = world
        .query::<(&Text, &ChildOf)>()
        .iter(world)
        .filter(|(text, _)| text.0 == crate::classes::OPEN_LABEL)
        .map(|(_, parent)| parent.parent())
        .collect();
    assert_eq!(
        buttons.len(),
        1,
        "one entry to the class graph in the masthead"
    );
    let world = app.world();
    assert!(
        world.get::<Button>(buttons[0]).is_some(),
        "the entry is a button"
    );
    assert!(
        visible(world, buttons[0]),
        "the entry shows in the workspace"
    );
}

#[test]
fn world_back_and_home_return_through_the_native_handlers_without_draft_changes() {
    let mut app = app();
    let draft = ui::tests::draft_debug(&app);
    app.world_mut().write_message(ProductionCommand::Map);
    app.update();
    assert_eq!(
        support::position(&app).workspace(),
        Some(Workspace::Map),
        "World opens through production navigation"
    );
    press(&mut app, NavigationAction::Back);
    assert_eq!(
        support::position(&app).workspace(),
        Some(Workspace::Organizer),
        "Back restores the prior decision screen"
    );
    assert!(
        !app.world().resource::<NavigationHistory>().can_go_back(),
        "Back must not record itself"
    );
    app.world_mut().write_message(ProductionCommand::Map);
    app.update();
    press(&mut app, NavigationAction::Home);
    assert_eq!(
        support::position(&app).workspace(),
        Some(Workspace::Organizer),
        "Home reaches organizing"
    );
    press(&mut app, NavigationAction::Back);
    assert_eq!(
        support::position(&app).workspace(),
        Some(Workspace::Map),
        "Home records its origin"
    );
    assert_eq!(
        ui::tests::draft_debug(&app),
        draft,
        "navigation cannot rewrite the personal draft"
    );
}

#[test]
fn evidence_back_closes_the_top_panel_before_returning_to_world() {
    let mut app = app();
    app.world_mut().write_message(ProductionCommand::Map);
    app.update();
    app.world_mut().write_message(OrganizerAction::Open);
    app.update();
    inspect(&mut app, OrganizerInspector::Evidence);
    assert_eq!(
        support::position(&app).inspector(),
        OrganizerInspector::Evidence,
        "the reports open in the organizer's workspace"
    );
    press(&mut app, NavigationAction::Back);
    assert_eq!(
        support::position(&app).inspector(),
        OrganizerInspector::Closed,
        "Back closes only the topmost detail first"
    );
    assert_eq!(
        support::position(&app).workspace(),
        Some(Workspace::Organizer),
        "closing the inspector does not skip the parent"
    );
    press(&mut app, NavigationAction::Back);
    assert_eq!(
        support::position(&app).workspace(),
        Some(Workspace::Map),
        "the next Back consumes the prior screen visit"
    );
}

/// Opens or closes Trends as the board's button does: with the shell's History command.
fn trends(app: &mut App) {
    crate::observer_io::tests::dispatch(app, &[ObserverCommand::History]);
    // The focus policy follows the position in the next frame's eligibility pass.
    app.update();
}

fn inspect(app: &mut App, inspector: OrganizerInspector) {
    app.world_mut()
        .write_message(OrganizerAction::Inspect(inspector));
    app.update();
}

#[test]
fn trends_and_an_inspector_do_not_show_together_and_back_closes_the_one_that_is_open() {
    let mut app = app();
    // The shell's command handler, so the History command of the Trends button acts.
    let _pipe = crate::observer_io::tests::install_pending_command_fixture(&mut app);
    let place = |app: &App| support::position(app).place();
    assert_eq!(place(&app), Some(Place::ORGANIZER));

    trends(&mut app);
    let history = Place::Organizer(OrganizerInspector::History);
    assert_eq!(place(&app), Some(history), "Trends opens in the organizer");
    assert!(support::position(&app).shows_history());

    inspect(&mut app, OrganizerInspector::Notes);
    let notes = Place::Organizer(OrganizerInspector::Notes);
    assert_eq!(place(&app), Some(notes), "an inspector closes Trends");
    assert!(!support::position(&app).shows_history());

    trends(&mut app);
    assert_eq!(place(&app), Some(history), "Trends closes the inspector");
    assert!(!support::position(&app).inspector().is_reading());

    press(&mut app, NavigationAction::Back);
    assert_eq!(place(&app), Some(Place::ORGANIZER), "Back closes Trends");

    inspect(&mut app, OrganizerInspector::Notes);
    assert_eq!(place(&app), Some(notes));
    press(&mut app, NavigationAction::Back);
    assert_eq!(
        place(&app),
        Some(Place::ORGANIZER),
        "Back closes the inspector"
    );
    assert_eq!(support::refusals(&app), 0);
}

#[test]
fn pending_advance_keeps_navigation_live_without_sending_another_operation() {
    let mut app = app();
    let (client, session) = super::super::tests::ready();
    app.insert_resource(client).insert_resource(session);
    app.update();
    let draft = ui::tests::draft_debug(&app);
    let request = app
        .world_mut()
        .resource_mut::<ObserverSession>()
        .begin_advance()
        .expect("the ready fixture admits one advance");
    app.world_mut().write_message(ProductionCommand::Map);
    app.update();
    press(&mut app, NavigationAction::Home);
    press(&mut app, NavigationAction::Back);
    let session = app.world().resource::<ObserverSession>();
    assert_eq!(
        session.pending_advance_request(),
        Some(request),
        "navigation must preserve the in-flight operation identity"
    );
    assert_eq!(
        session.durable_tick, 3,
        "navigation does not advance gameplay"
    );
    assert_eq!(
        support::position(&app).workspace(),
        Some(Workspace::Map),
        "Back remains usable during advance"
    );
    assert_eq!(
        ui::tests::draft_debug(&app),
        draft,
        "busy navigation preserves draft edits"
    );
    assert!(
        app.world().resource::<OrganizerClient>().outbox.is_none(),
        "navigation never sends organizer commands"
    );
}

#[test]
fn historical_home_invalidates_review_and_back_reacquires_the_period() {
    let mut app = app();
    let (mut client, mut session) = super::super::tests::ready();
    let command = client
        .make_command(&session, client.choice())
        .expect("the ready fixture has a draft command");
    client.reviewed_command = Some(command.clone());
    client.review_context = Some(session.context());
    client.commitment = Some(babylon_persistence::runtime_session::OrganizerCommitment {
        command,
        resolves_period: 4,
        commitment_id: [44; 32],
    });
    session.inspect_tick(2);
    assert!(
        session.installed(&session.context()),
        "fixture historical observation is installed"
    );
    app.insert_resource(client).insert_resource(session);
    app.update();
    let draft = ui::tests::draft_debug(&app);
    let accepted = app.world().resource::<OrganizerClient>().commitment.clone();
    press(&mut app, NavigationAction::Home);
    assert_eq!(
        app.world().resource::<ObserverSession>().viewed_tick,
        3,
        "Home requests the live period"
    );
    assert!(
        app.world()
            .resource::<OrganizerClient>()
            .reviewed_command
            .is_none(),
        "historical return requires fresh review"
    );
    {
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        let context = session.context();
        assert!(
            session.installed(&context),
            "replacement live observation installs normally"
        );
    }
    press(&mut app, NavigationAction::Back);
    assert_eq!(
        app.world().resource::<ObserverSession>().viewed_tick,
        2,
        "Back re-enters history through session inspection"
    );
    assert_eq!(
        ui::tests::draft_debug(&app),
        draft,
        "period navigation preserves the draft"
    );
    assert_eq!(
        app.world().resource::<OrganizerClient>().commitment,
        accepted,
        "period navigation preserves the accepted ruling"
    );
}

#[test]
fn perspective_reset_and_observer_only_campaigns_cannot_reuse_organizing_history() {
    let mut app = app();
    app.world_mut().write_message(ProductionCommand::Map);
    app.update();
    assert!(
        app.world().resource::<NavigationHistory>().can_go_back(),
        "the fixture first creates a visit"
    );
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .set_perspective(Perspective::PlayerKnowledge);
    app.update();
    assert!(
        !app.world().resource::<NavigationHistory>().can_go_back(),
        "perspective changes discard old capabilities and visits"
    );
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .organizer_enabled = false;
    let focus = app.world().resource::<InputFocus>().get();
    press(&mut app, NavigationAction::Home);
    assert_eq!(
        support::position(&app).workspace(),
        Some(Workspace::Map),
        "Home cannot grant organizing authority"
    );
    assert_eq!(
        app.world().resource::<InputFocus>().get(),
        focus,
        "a refused Home leaves focus alone"
    );
}

/// Whoever follows a thing from screen to screen comes back the same way: each screen on the side of its plate where they
/// left it, with what they had picked there and as far up as they looked.
#[test]
fn back_returns_to_each_screen_as_it_was_left() {
    let mut app = app();
    app.init_resource::<Level>();
    app.update();
    let picks = |app: &mut App, site: &str| {
        let mut selection = app.world_mut().resource_mut::<Selection>();
        selection.pick(Thing::Site(site.into()), Some(counties::macomb()));
        app.update();
    };
    let picked = |app: &App| {
        let selection = app.world().resource::<Selection>();
        (selection.site().map(str::to_owned), selection.company())
    };
    let bread = ShareLineKind::Company([1; 32]);

    support::navigate(&mut app, Navigate::ShowPlate(ClassesPlate::Day));
    app.update();
    *app.world_mut().resource_mut::<Level>() = Level::Earth;
    picks(&mut app, "mill");
    support::navigate(&mut app, Navigate::ShowCompany);
    app.update();
    let mut selection = app.world_mut().resource_mut::<Selection>();
    selection.pick_company(Some(bread));
    selection.stand_in(Some(counties::washtenaw()));
    *app.world_mut().resource_mut::<Level>() = Level::County;
    app.update();
    support::navigate(&mut app, Navigate::Show(Place::CIRCULATION));
    app.update();
    picks(&mut app, "bakery");

    press(&mut app, NavigationAction::Back);
    let page = app.world().resource::<State<MarketPlate>>();
    assert_eq!(*page.get(), MarketPlate::Company);
    assert_eq!(picked(&app), (None, Some(bread)));
    press(&mut app, NavigationAction::Back);
    let side = app.world().resource::<State<ClassesPlate>>();
    assert_eq!(*side.get(), ClassesPlate::Day);
    assert_eq!(picked(&app), (Some("mill".to_owned()), None));
    assert_eq!(*app.world().resource::<Level>(), Level::Earth);
    press(&mut app, NavigationAction::Back);
    let at = support::position(&app);
    assert_eq!(at.workspace(), Some(Workspace::Organizer));
    assert!(
        !app.world().resource::<NavigationHistory>().can_go_back(),
        "going back is no visit"
    );
}

#[test]
fn automatic_live_period_refresh_does_not_add_a_visit_or_roll_back_gameplay() {
    let mut app = app();
    app.world_mut().write_message(ProductionCommand::Map);
    app.update();
    {
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        session.ready(1, None);
        let context = session.context();
        assert!(
            session.installed(&context),
            "the next committed observation installs normally"
        );
    }
    app.update();
    press(&mut app, NavigationAction::Back);
    assert_eq!(
        support::position(&app).workspace(),
        Some(Workspace::Organizer),
        "automatic refresh did not insert another World visit"
    );
    assert_eq!(
        app.world().resource::<ObserverSession>().viewed_tick,
        1,
        "a live descriptor resolves the current durable period"
    );
    assert!(
        !app.world().resource::<NavigationHistory>().can_go_back(),
        "one intentional route produces exactly one return"
    );
}

#[test]
fn same_campaign_reopen_discards_the_old_history_epoch() {
    use babylon_persistence::runtime_session::{
        RuntimeSessionRequest, RuntimeSessionScope, RuntimeSessionTail, RuntimeSessionTarget,
    };
    let mut app = app();
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .connected_fixture();
    app.update();
    app.world_mut().write_message(ProductionCommand::Map);
    app.update();
    assert!(
        app.world().resource::<NavigationHistory>().can_go_back(),
        "the fixture has a visit before reopen"
    );
    {
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        let campaign_id = session.campaign.as_uuid().to_string();
        session
            .queue_campaign(RuntimeSessionTarget::Open {
                campaign_id: campaign_id.clone(),
            })
            .expect("same campaign reopen is admitted");
        let RuntimeSessionRequest::Switch {
            request_id, scope, ..
        } = session
            .pending_switch_request()
            .expect("queued reopen request")
        else {
            panic!("reopen produces a Switch request")
        };
        session.switch_sent();
        session
            .switching(
                request_id,
                &scope,
                RuntimeSessionScope {
                    epoch: scope.epoch + 1,
                    campaign_id: Some(campaign_id),
                },
            )
            .expect("the exact reopen acknowledgement is admitted");
        session
            .admitted(
                request_id,
                "fixture".into(),
                RuntimeSessionTail {
                    resolve_tick: 0,
                    tick_content_hash: None,
                    world_hash: None,
                },
            )
            .expect("same campaign returns ready under the new epoch");
        session.organizer_enabled = true;
    }
    app.update();
    assert!(
        !app.world().resource::<NavigationHistory>().can_go_back(),
        "history cannot cross a same-campaign lifecycle reset"
    );
}

#[test]
fn draft_edits_and_refused_review_do_not_create_navigation_history() {
    let mut app = app();
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .draft
        .as_mut()
        .expect("fixture draft")
        .notes
        .insert("A local note.");
    app.update();
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .begin_advance()
        .expect("the fixture starts one pending advance before review");
    app.world_mut().write_message(OrganizerAction::Review);
    app.update();
    assert_eq!(
        support::position(&app).inspector(),
        OrganizerInspector::Closed,
        "the unsupported review is refused"
    );
    assert!(
        !app.world().resource::<NavigationHistory>().can_go_back(),
        "draft mutations and refused actions never push visits"
    );
}

#[test]
fn home_cancels_deferred_history_and_advance_completion_stays_live() {
    let mut app = app();
    let (client, mut session) = super::super::tests::ready();
    session.inspect_tick(2);
    assert!(
        session.installed(&session.context()),
        "fixture history is admitted"
    );
    app.insert_resource(client).insert_resource(session);
    app.update();
    press(&mut app, NavigationAction::Home);
    let request = {
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        let context = session.context();
        assert!(session.installed(&context), "live replacement is admitted");
        session.begin_advance().expect("one advance begins")
    };
    press(&mut app, NavigationAction::Back);
    assert!(
        app.world()
            .resource::<NavigationHistory>()
            .restore
            .is_some(),
        "historical Back waits behind the existing advance"
    );
    press(&mut app, NavigationAction::Home);
    assert!(app.world().resource::<NavigationHistory>().restore.is_none(), "Home supersedes the deferred historical Back even while the visible screen is already live");
    {
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        assert_eq!(
            session.pending_advance_request(),
            Some(request),
            "Home preserves the existing advance identity"
        );
        assert!(
            session.acknowledge(request, 4, None),
            "the original advance completes normally"
        );
        let context = session.context();
        assert!(
            session.installed(&context),
            "the committed observation installs normally"
        );
    }
    app.update();
    let session = app.world().resource::<ObserverSession>();
    assert_eq!(
        session.viewed_tick, session.durable_tick,
        "completing the advance cannot revive the canceled historical return"
    );
    assert_eq!(session.viewed_tick, 4, "Home stays at the new live period");
    assert_eq!(
        support::position(&app).workspace(),
        Some(Workspace::Organizer),
        "Home stays on the decision screen"
    );
}

#[test]
fn failed_advance_cancels_a_deferred_historical_return_without_replacing_the_request() {
    let mut app = app();
    let (client, mut session) = super::super::tests::ready();
    session.inspect_tick(2);
    assert!(
        session.installed(&session.context()),
        "fixture history is admitted"
    );
    app.insert_resource(client).insert_resource(session);
    app.update();
    press(&mut app, NavigationAction::Home);
    let request = {
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        let context = session.context();
        assert!(session.installed(&context), "live replacement is admitted");
        session.begin_advance().expect("one advance begins")
    };
    press(&mut app, NavigationAction::Back);
    assert_eq!(
        app.world().resource::<ObserverSession>().viewed_tick,
        3,
        "period inspection waits while advance owns the request"
    );
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .fail("Storage acknowledgement is uncertain.".into());
    app.update();
    assert!(
        app.world()
            .resource::<NavigationHistory>()
            .restore
            .is_none(),
        "terminal failure ends deferred restoration"
    );
    assert_eq!(
        app.world()
            .resource::<ObserverSession>()
            .pending_advance_request(),
        Some(request),
        "failure navigation must preserve the uncertain operation for reconciliation"
    );
    assert!(
        app.world()
            .resource::<OrganizerClient>()
            .message
            .contains("reconciled"),
        "the safe parent explains why history could not reopen"
    );
}

fn key(app: &mut App, window: Entity, key_code: KeyCode) {
    app.world_mut()
        .write_message(bevy::input::keyboard::KeyboardInput {
            key_code,
            logical_key: Key::Character("".into()),
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window,
        });
    app.update();
}

#[test]
fn alt_left_uses_history_but_text_editor_arrow_and_backspace_remain_edits() {
    let mut app = app();
    app.add_plugins((
        bevy::input::InputPlugin,
        crate::observer_focus::ObserverFocusPlugin,
    ));
    let window = app
        .world_mut()
        .spawn((Window::default(), bevy::window::PrimaryWindow))
        .id();
    app.world_mut().write_message(ProductionCommand::Map);
    app.update();
    key(&mut app, window, KeyCode::AltLeft);
    key(&mut app, window, KeyCode::ArrowLeft);
    assert_eq!(
        support::position(&app).workspace(),
        Some(Workspace::Organizer),
        "Alt+Left returns through the shared Back handler"
    );

    let (mut editor, window, focus) = ui::tests::focused_notes_navigation();
    let before = editor
        .world()
        .resource::<OrganizerClient>()
        .draft
        .as_ref()
        .expect("notes draft")
        .notes
        .text
        .len();
    key(&mut editor, window, KeyCode::AltLeft);
    key(&mut editor, window, KeyCode::ArrowLeft);
    key(&mut editor, window, KeyCode::Backspace);
    assert_eq!(
        support::position(&editor).inspector(),
        OrganizerInspector::Notes,
        "text-editor keys do not leave the Notes panel"
    );
    assert_eq!(
        editor.world().resource::<InputFocus>().get(),
        Some(focus),
        "editing retains its actual focus target"
    );
    assert_eq!(
        editor
            .world()
            .resource::<OrganizerClient>()
            .draft
            .as_ref()
            .expect("notes draft")
            .notes
            .text
            .len(),
        before - 1,
        "Backspace still edits the note"
    );
}
