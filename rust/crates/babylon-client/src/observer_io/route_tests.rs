//! The runtime commands that move the state tree, each sent the way the player sends it.

use super::tests;
use crate::atlas::CountyAtlas;
use crate::map::{SelectedCounty, UsState};
use crate::map_economy_lens::{EconomyMetric, MaterialLensKind, WorkforceMetric};
use crate::navigation::{
    support, Launch, MapLevel, MapRail, Navigate, NavigationSnapshot as At, Place, PopoverKind,
    TitleMenu,
};
use crate::observer::{ObserverSession, Perspective};
use crate::observer_controls::{self, ControlAvailability};
use crate::observer_ui::{NetworkSector, ObserverCommand, ObserverUiState, RoadLayer};
use crate::trade_family::TradeFamily;
use babylon_persistence::runtime_session::{
    RuntimeSessionRequest, RuntimeSessionResponse, RuntimeSessionScope, RuntimeSessionTarget,
    RUNTIME_SESSION_PROTOCOL_VERSION,
};
use bevy::ecs::system::RunSystemOnce as _;
use bevy::prelude::*;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use uuid::Uuid;

/// A `command_app` with the state tree at `position`.
fn tree_app(position: At) -> (App, Receiver<RuntimeSessionRequest>) {
    let (mut app, requests) = tests::command_app();
    app.update();
    support::put_at(&mut app, position);
    app.update();
    (app, requests)
}

/// The runtime answers the first campaign request with a switch.
fn switch_campaign(
    app: &mut App,
    requests: &Receiver<RuntimeSessionRequest>,
    responses: &Sender<Result<RuntimeSessionResponse, String>>,
) {
    let previous_scope = RuntimeSessionScope::default();
    responses
        .send(Ok(RuntimeSessionResponse::Hello {
            protocol_version: RUNTIME_SESSION_PROTOCOL_VERSION,
            scope: previous_scope.clone(),
        }))
        .expect("the receiver stays alive for the send");
    // The receive and the send are not ordered against each other in this app.
    app.update();
    app.update();
    let RuntimeSessionRequest::Switch {
        request_id, target, ..
    } = requests
        .try_recv()
        .expect("the producer sends before this receive")
    else {
        panic!("initial campaign switch");
    };
    let (RuntimeSessionTarget::New { campaign_id, .. }
    | RuntimeSessionTarget::Open { campaign_id }) = target;
    responses
        .send(Ok(RuntimeSessionResponse::Switching {
            request_id,
            previous_scope,
            scope: RuntimeSessionScope {
                epoch: 1,
                campaign_id: Some(campaign_id),
            },
        }))
        .expect("the receiver stays alive for the send");
    app.update();
}

fn assert_no_refusal(app: &App) {
    assert_eq!(support::refusals(app), 0, "a legal path was refused");
}

#[test]
fn observer_campaigns_leaves_the_game_for_the_campaigns_page() {
    let (mut app, requests) = tree_app(At::in_game());
    tests::dispatch(&mut app, &[ObserverCommand::ObserverCampaigns]);
    assert_eq!(
        support::position(&app),
        At::title(TitleMenu::Campaigns, Launch::Idle)
    );
    assert_no_refusal(&app);
    assert!(requests.try_recv().is_err());
}

#[test]
fn the_menu_command_opens_and_closes_the_pause_menu_and_continues_from_the_title() {
    let (mut app, _requests) = tree_app(At::in_game());
    tests::dispatch(&mut app, &[ObserverCommand::Menu]);
    assert_eq!(support::position(&app), At::pause_menu());
    tests::dispatch(&mut app, &[ObserverCommand::Menu]);
    assert_eq!(support::position(&app), At::in_game());
    support::put_at(&mut app, At::title_home());
    tests::dispatch(&mut app, &[ObserverCommand::Menu]);
    assert_eq!(support::position(&app), At::in_game());
    assert_no_refusal(&app);
}

#[test]
fn quit_pauses_the_game_and_changes_nothing_elsewhere() {
    for (from, to) in [
        (At::in_game(), At::pause_menu()),
        (At::game_settings(), At::pause_menu()),
        (At::title_home(), At::title_home()),
        (At::warning(), At::warning()),
        (At::intro(), At::intro()),
    ] {
        let (mut app, _requests) = tree_app(from);
        tests::dispatch(&mut app, &[ObserverCommand::Quit]);
        assert_eq!(support::position(&app), to, "Quit from {from:?}");
        assert!(app.world().resource::<ObserverSession>().quit_requested);
        assert_no_refusal(&app);
    }
}

#[test]
fn a_new_campaign_command_begins_a_launch_on_the_title() {
    let (mut app, _requests) = tree_app(At::title_home());
    tests::dispatch(&mut app, &[ObserverCommand::NewNationalCampaign]);
    assert_eq!(support::position(&app), At::launching());
    assert_no_refusal(&app);
}

/// The control protocol's reopen can queue a campaign in a live game. `Launch` belongs to the
/// title alone, so the game sends no intent and the reducer refuses nothing.
#[test]
fn a_reopen_in_a_live_game_sends_no_navigation_intent() {
    let (mut app, _requests) = tree_app(At::in_game());
    tests::dispatch(&mut app, &[ObserverCommand::ReopenCampaign]);
    assert_eq!(support::position(&app), At::in_game());
    assert_no_refusal(&app);
    assert!(
        app.world()
            .resource::<ObserverSession>()
            .lifecycle_pending(),
        "the reopen itself was queued"
    );
}

#[test]
fn the_disclosure_command_toggles_the_popover() {
    let (mut app, _requests) = tree_app(At::in_game());
    let time = ObserverCommand::Disclosure(PopoverKind::TimeControls);
    let lens = ObserverCommand::Disclosure(PopoverKind::LensPicker);
    tests::dispatch(&mut app, &[time]);
    assert_eq!(
        support::position(&app),
        At::in_game_with_popover(PopoverKind::TimeControls)
    );
    tests::dispatch(&mut app, &[lens]);
    assert_eq!(
        support::position(&app),
        At::in_game_with_popover(PopoverKind::LensPicker)
    );
    tests::dispatch(&mut app, &[lens]);
    assert_eq!(support::position(&app), At::in_game());
    assert_no_refusal(&app);
}

#[test]
fn presentation_commands_close_the_popover_over_the_live_world() {
    for command in [
        ObserverCommand::Money,
        ObserverCommand::Relationships,
        ObserverCommand::Lens(EconomyMetric::Employment),
        ObserverCommand::History,
        ObserverCommand::RoadLayer(RoadLayer::SelectedPaths),
        ObserverCommand::NetworkSector(NetworkSector::Family(TradeFamily::Materials)),
        ObserverCommand::Workforce(WorkforceMetric::Employed),
        ObserverCommand::MaterialLens(MaterialLensKind::OnHand),
        ObserverCommand::Perspective,
    ] {
        let (mut app, _requests) = tree_app(At::in_game_with_popover(PopoverKind::TimeControls));
        tests::dispatch(&mut app, &[command]);
        // History opens in the rail of the map.
        let place = if command == ObserverCommand::History {
            Place::Map(MapRail::History)
        } else {
            Place::MAP
        };
        assert_eq!(
            support::position(&app),
            At::in_game_at(place),
            "{command:?} left the popover open"
        );
        assert_no_refusal(&app);
    }
}

#[test]
fn the_map_opens_a_state_and_comes_back_to_the_country() {
    let (mut app, _requests) = tree_app(At::in_game());
    let michigan = UsState::of_county("26163").expect("a state");
    let open = At::in_game().with_map_level(MapLevel::State(michigan));
    tests::dispatch(&mut app, &[ObserverCommand::OpenState(michigan)]);
    assert_eq!(support::position(&app), open);
    tests::dispatch(&mut app, &[ObserverCommand::WholeCountry]);
    assert_eq!(support::position(&app), At::in_game());
    tests::dispatch(&mut app, &[ObserverCommand::WholeCountry]);
    assert_eq!(support::position(&app), At::in_game(), "already there");
    assert_no_refusal(&app);
}

#[test]
fn the_selected_countys_state_opens_and_nothing_opens_with_no_county_selected() {
    let (mut app, _requests) = tree_app(At::in_game());
    app.world_mut()
        .run_system_once(crate::map::load_county_atlas)
        .expect("the embedded atlas loads");
    let wayne = app.world().resource::<CountyAtlas>().index_of_fips("26163");
    app.insert_resource(SelectedCounty(None));
    tests::dispatch(&mut app, &[ObserverCommand::OpenSelectedState]);
    assert_eq!(support::position(&app), At::in_game());
    app.insert_resource(SelectedCounty(wayne));
    tests::dispatch(&mut app, &[ObserverCommand::OpenSelectedState]);
    assert_eq!(
        support::position(&app)
            .map_level()
            .and_then(MapLevel::state)
            .map(UsState::name),
        Some("Michigan")
    );
    assert_no_refusal(&app);
}

#[test]
fn archive_leaves_the_popover_open() {
    let (mut app, _requests) = tree_app(At::in_game_with_popover(PopoverKind::TimeControls));
    tests::dispatch(&mut app, &[ObserverCommand::Archive]);
    assert_eq!(
        support::position(&app),
        At::in_game_with_popover(PopoverKind::TimeControls).at(Place::Map(MapRail::Dossier))
    );
}

#[test]
fn a_command_that_clears_the_popover_sends_nothing_under_an_overlay_or_on_the_title() {
    for from in [At::pause_menu(), At::game_settings(), At::title_home()] {
        let (mut app, _requests) = tree_app(from);
        tests::dispatch(
            &mut app,
            &[ObserverCommand::Money, ObserverCommand::Perspective],
        );
        assert_eq!(support::position(&app), from);
        assert_no_refusal(&app);
    }
}

#[test]
fn a_campaign_switch_closes_the_comparison_and_enters_the_game() {
    for (from, to) in [
        (
            At::title(TitleMenu::Comparison, Launch::Idle),
            At::in_game(),
        ),
        (At::title_home(), At::title_home()),
    ] {
        let (mut app, requests, responses) = tests::quit_app();
        let campaign = app.world().resource::<ObserverSession>().campaign;
        let mut session = ObserverSession::new(campaign);
        session
            .queue_campaign(RuntimeSessionTarget::Open {
                campaign_id: Uuid::from_u128(2).to_string(),
            })
            .expect("the fixture call `queue_campaign` succeeds for the authored inputs");
        app.insert_resource(session);
        support::put_at(&mut app, from);
        switch_campaign(&mut app, &requests, &responses);
        assert_eq!(support::position(&app), to, "switch from {from:?}");
        assert_no_refusal(&app);
    }
}

#[test]
fn opening_history_takes_the_subject_rail_from_archive_without_requesting_a_period() {
    let (mut app, requests) = tree_app(At::in_game_with_popover(PopoverKind::TimeControls));
    support::open_dossier(&mut app);
    tests::dispatch(&mut app, &[ObserverCommand::History]);
    assert!(support::position(&app).shows_history());
    assert!(!support::position(&app).shows_dossier());
    assert_eq!(
        support::position(&app),
        At::in_game_at(Place::Map(MapRail::History))
    );
    assert_no_refusal(&app);
    assert_eq!(app.world().resource::<ObserverSession>().durable_tick, 3);
    assert!(requests.try_recv().is_err());
}

#[test]
fn network_observer_campaign_route_preserves_the_organizer_world_and_authority() {
    let (mut app, requests) = tree_app(At::in_game());
    let campaign = {
        let mut state = app.world_mut().resource_mut::<ObserverSession>();
        state.organizer_enabled = true;
        state.key_view(Perspective::PlayerKnowledge);
        state.playing = true;
        state.campaign
    };
    tests::dispatch(&mut app, &[ObserverCommand::ObserverCampaigns]);
    assert_eq!(
        support::position(&app),
        At::title(TitleMenu::Campaigns, Launch::Idle)
    );
    let state = app.world().resource::<ObserverSession>();
    assert_eq!(
        state.campaign, campaign,
        "chooser cannot replace the current saved world"
    );
    assert_eq!(state.durable_tick, 3);
    assert_eq!(state.context().perspective, Perspective::PlayerKnowledge);
    assert!(!state.playing);
    assert!(
        matches!(
            observer_controls::campaign_availability(
                ObserverCommand::RoadLayer(crate::observer_ui::RoadLayer::EconomyNetwork),
                state
            ),
            ControlAvailability::Disabled(_)
        ),
        "navigation cannot bypass the restricted network"
    );
    assert!(
        requests.try_recv().is_err(),
        "opening the chooser does not start a campaign"
    );
    // The campaigns page returns to Home, and Continue returns from Home to the world.
    support::navigate(&mut app, Navigate::Back);
    app.update();
    tests::dispatch(&mut app, &[ObserverCommand::Menu]);
    assert_eq!(
        support::position(&app),
        At::in_game_at(Place::ORGANIZER),
        "Continue returns to the preserved organizer"
    );
    assert_eq!(app.world().resource::<ObserverSession>().campaign, campaign);
    assert_no_refusal(&app);
}

#[test]
fn opening_the_archive_takes_the_rail_from_history() {
    let (mut app, _requests) = tree_app(At::in_game_at(Place::Map(MapRail::History)));
    tests::dispatch(&mut app, &[ObserverCommand::Archive]);
    assert_eq!(
        support::position(&app),
        At::in_game_at(Place::Map(MapRail::Dossier))
    );
    tests::dispatch(&mut app, &[ObserverCommand::Archive]);
    assert_eq!(support::position(&app), At::in_game());
    assert_no_refusal(&app);
}

#[test]
fn history_and_archive_in_one_frame_leave_the_rail_of_the_last_command() {
    let (mut app, _requests) = tree_app(At::in_game());
    tests::dispatch(
        &mut app,
        &[ObserverCommand::History, ObserverCommand::Archive],
    );
    assert_eq!(
        support::position(&app),
        At::in_game_at(Place::Map(MapRail::Dossier))
    );
    tests::dispatch(
        &mut app,
        &[ObserverCommand::Archive, ObserverCommand::History],
    );
    assert_eq!(
        support::position(&app),
        At::in_game_at(Place::Map(MapRail::History))
    );
    assert_no_refusal(&app);
}

#[test]
fn history_opens_and_closes_in_the_rail_of_each_workspace() {
    for place in support::places() {
        let (mut app, _requests) = tree_app(At::in_game_at(place));
        tests::dispatch(&mut app, &[ObserverCommand::History]);
        let toggled = if place.shows_history() {
            place.without_history()
        } else {
            place.with_history()
        };
        assert_eq!(
            support::position(&app),
            At::in_game_at(toggled),
            "History at {place:?}"
        );
        assert_no_refusal(&app);
    }
}

#[test]
fn the_archive_command_acts_only_on_the_map() {
    for place in support::places() {
        let (mut app, _requests) = tree_app(At::in_game_at(place));
        tests::dispatch(&mut app, &[ObserverCommand::Archive]);
        let expected = match place {
            Place::Map(MapRail::Dossier) => Place::MAP,
            Place::Map(_) => Place::Map(MapRail::Dossier),
            other => other,
        };
        assert_eq!(
            support::position(&app),
            At::in_game_at(expected),
            "Archive at {place:?}"
        );
        assert_no_refusal(&app);
    }
}

#[test]
fn menu_disclosure_and_settings_commands_apply_without_transport() {
    let (mut app, receiver) = tree_app(At::in_game());
    app.world_mut().resource_mut::<ObserverSession>().playing = true;
    tests::dispatch(
        &mut app,
        &[
            ObserverCommand::Disclosure(PopoverKind::TimeControls),
            ObserverCommand::ReducedMotion,
            ObserverCommand::UiScale,
            ObserverCommand::Archive,
            ObserverCommand::StopOnDelivery,
            ObserverCommand::Evidence,
        ],
    );
    assert_eq!(
        support::position(&app),
        At::in_game_with_popover(PopoverKind::TimeControls).at(Place::Map(MapRail::Dossier))
    );
    let ui = app.world().resource::<ObserverUiState>();
    assert!(ui.reduced_motion && ui.stop_on_delivery && ui.evidence_open);
    assert!(ui.larger_interface);
    assert!(app.world().resource::<ObserverSession>().playing);
    tests::dispatch(
        &mut app,
        &[ObserverCommand::Disclosure(PopoverKind::TimeControls)],
    );
    let dossier = Place::Map(MapRail::Dossier);
    assert_eq!(support::position(&app), At::in_game_at(dossier));
    tests::dispatch(
        &mut app,
        &[
            ObserverCommand::Disclosure(PopoverKind::LensPicker),
            ObserverCommand::Menu,
        ],
    );
    assert_eq!(support::position(&app), At::pause_menu().at(dossier));
    assert_no_refusal(&app);
    assert!(!app.world().resource::<ObserverSession>().playing);
    assert!(matches!(receiver.try_recv(), Err(TryRecvError::Empty)));
}

/// One position of the command gate: whether an ordinary command and `Quit` get past it.
struct GateRow {
    label: &'static str,
    at: At,
    ordinary: bool,
    quit: bool,
}

fn gate(label: &'static str, at: At, ordinary: bool, quit: bool) -> GateRow {
    GateRow {
        label,
        at,
        ordinary,
        quit,
    }
}

/// The eighteen positions with what the gate does there: the warning and the introduction let
/// only `Quit` pass, the comparison page and the interface tour let nothing pass, every other
/// position lets both.
fn gate_rows() -> Vec<GateRow> {
    let mut rows = vec![
        gate("warning", At::warning(), false, true),
        gate("intro", At::intro(), false, true),
    ];
    for (launch, tag) in [(Launch::Idle, "idle"), (Launch::Pending, "launching")] {
        rows.extend([
            gate(tag, At::title(TitleMenu::Home, launch), true, true),
            gate(tag, At::title(TitleMenu::SavedGames, launch), true, true),
            gate(tag, At::title(TitleMenu::Campaigns, launch), true, true),
            gate(tag, At::title(TitleMenu::Settings, launch), true, true),
            gate(tag, At::title(TitleMenu::Comparison, launch), false, false),
        ]);
    }
    rows.extend([
        gate("live game", At::in_game(), true, true),
        gate(
            "time popover",
            At::in_game_with_popover(PopoverKind::TimeControls),
            true,
            true,
        ),
        gate(
            "lens popover",
            At::in_game_with_popover(PopoverKind::LensPicker),
            true,
            true,
        ),
        gate("interface tour", At::interface_tour(), false, false),
        gate("pause menu", At::pause_menu(), true, true),
        gate("game settings", At::game_settings(), true, true),
    ]);
    rows
}

#[test]
fn the_command_gate_drops_what_the_old_gate_dropped_at_each_position() {
    let rows = gate_rows();
    assert_eq!(
        rows.iter().map(|row| row.at).collect::<Vec<_>>(),
        support::positions(),
        "the table walks the eighteen positions in order"
    );
    for row in rows {
        let (mut app, _requests) = tree_app(row.at);
        tests::dispatch(&mut app, &[ObserverCommand::ReducedMotion]);
        assert_eq!(
            app.world().resource::<ObserverUiState>().reduced_motion,
            row.ordinary,
            "an ordinary command at {} {:?}",
            row.label,
            row.at
        );
        let (mut app, _requests) = tree_app(row.at);
        tests::dispatch(&mut app, &[ObserverCommand::Quit]);
        assert_eq!(
            app.world().resource::<ObserverSession>().quit_requested,
            row.quit,
            "Quit at {} {:?}",
            row.label,
            row.at
        );
    }
}
