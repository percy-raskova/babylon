//! Wire-level client lifecycle regressions using the real receive/dispatch systems.

use super::runtime;
use super::runtime::{ContinuationPreference, PendingObservation, PreparedObservation};
use super::tests;
use super::ObserverSet;
use crate::navigation::support;
use crate::navigation::GodMode;
use crate::navigation::Navigation;
use crate::navigation::NavigationSet;
use crate::navigation::NavigationSnapshot;
use crate::navigation::Place;
use crate::navigation::Workspace;
use crate::observer::{ObserverSession, Perspective, SessionPhase};
use crate::observer_ui::{ObserverCommand, ObserverFeedback, ObserverFrame, ObserverUiState};
use crate::organizer::OrganizerClient;
use crate::ui::dossier_card::{
    ActiveCountyDossier, DossierCampaignId, DossierFetchState, DossierPageView, DossierRefresh,
};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::observer_reader::ObserverVisibility;
use babylon_persistence::runtime_session::RuntimeSessionErrorCode;
use babylon_persistence::runtime_session::{
    RuntimeSessionPreset, RuntimeSessionRequest, RuntimeSessionResponse, RuntimeSessionScope,
    RuntimeSessionTail, RuntimeSessionTarget, RUNTIME_SESSION_PROTOCOL_VERSION,
};
use bevy::prelude::*;
use mpsc::Receiver;
use mpsc::Sender;
use std::sync::mpsc;
use uuid::Uuid;

type Replies = Sender<Result<RuntimeSessionResponse, String>>;

fn campaign(number: u128) -> CampaignId {
    CampaignId::from_uuid(Uuid::from_u128(number))
}

fn open(number: u128) -> RuntimeSessionTarget {
    RuntimeSessionTarget::Open {
        campaign_id: campaign(number).as_uuid().to_string(),
    }
}

fn enqueue(app: &mut App, target: RuntimeSessionTarget) {
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .queue_campaign(target)
        .expect("the fixture call `queue_campaign` succeeds for the authored inputs");
    app.update();
}

struct Switch {
    request_id: u64,
    previous: RuntimeSessionScope,
    scope: RuntimeSessionScope,
}

fn take_switch(requests: &Receiver<RuntimeSessionRequest>) -> Switch {
    switch_of(
        requests
            .try_recv()
            .expect("the producer sends before this receive"),
    )
}

fn switch_of(request: RuntimeSessionRequest) -> Switch {
    let RuntimeSessionRequest::Switch {
        request_id,
        scope: previous,
        target,
        ..
    } = request
    else {
        panic!("expected one campaign switch");
    };
    let (RuntimeSessionTarget::New { campaign_id, .. }
    | RuntimeSessionTarget::Open { campaign_id }) = target;
    Switch {
        request_id,
        scope: RuntimeSessionScope {
            epoch: previous.epoch + 1,
            campaign_id: Some(campaign_id),
        },
        previous,
    }
}

fn switching(app: &mut App, responses: &Replies, switch: &Switch) {
    responses
        .send(Ok(RuntimeSessionResponse::Switching {
            request_id: switch.request_id,
            previous_scope: switch.previous.clone(),
            scope: switch.scope.clone(),
        }))
        .expect("the receiver stays alive for the send");
    app.update();
}

fn admitted(app: &mut App, responses: &Replies, switch: &Switch, period: u64) {
    responses
        .send(Ok(RuntimeSessionResponse::Ready {
            duration: babylon_kernel::clock::CampaignDuration::Finite { final_period: 16 },
            continued: false,
            seed: 482_913,
            organizer: false,
            request_id: switch.request_id,
            scope: switch.scope.clone(),
            foundation_digest: "foundation".into(),
            tail: RuntimeSessionTail {
                resolve_tick: period,
                tick_content_hash: None,
                world_hash: None,
            },
        }))
        .expect("the receiver stays alive for the send");
    app.update();
}

fn admitted_organizer(app: &mut App, responses: &Replies, switch: &Switch, period: u64) {
    responses
        .send(Ok(RuntimeSessionResponse::Ready {
            duration: babylon_kernel::clock::CampaignDuration::Finite { final_period: 16 },
            continued: false,
            seed: 482_913,
            organizer: true,
            request_id: switch.request_id,
            scope: switch.scope.clone(),
            foundation_digest: "foundation".into(),
            tail: RuntimeSessionTail {
                resolve_tick: period,
                tick_content_hash: None,
                world_hash: None,
            },
        }))
        .expect("ready response");
    app.update();
}

fn refused(app: &mut App, responses: &Replies, switch: &Switch) {
    responses
        .send(Ok(RuntimeSessionResponse::Error {
            request_id: Some(switch.request_id),
            scope: switch.scope.clone(),
            code: RuntimeSessionErrorCode::CampaignAbsent,
            tail: None,
        }))
        .expect("the receiver stays alive for the send");
    app.update();
}

fn command(app: &mut App, command: ObserverCommand) {
    app.world_mut()
        .resource_mut::<Messages<ObserverCommand>>()
        .write(command);
    app.update();
}

fn initial() -> (App, Receiver<RuntimeSessionRequest>, Replies) {
    let (mut app, requests, responses) = tests::quit_app();
    app.insert_resource(
        ObserverSession::with_initial_target(open(1))
            .expect("the fixture builder accepts the authored options"),
    )
    .insert_resource(DossierCampaignId(campaign(1)))
    .init_resource::<ActiveCountyDossier>()
    .init_resource::<DossierFetchState>()
    .init_resource::<DossierPageView>()
    .init_resource::<PendingObservation>();
    (app, requests, responses)
}

fn hello(app: &mut App, responses: &Replies) {
    responses
        .send(Ok(RuntimeSessionResponse::Hello {
            protocol_version: RUNTIME_SESSION_PROTOCOL_VERSION,
            scope: RuntimeSessionScope::default(),
        }))
        .expect("the receiver stays alive for the send");
    app.update();
}

#[test]
fn reopen_waits_for_identity_before_scheduling_and_installing_observation() {
    use super::runtime::ObservationCache;
    use bevy::tasks::{AsyncComputeTaskPool, TaskPool};
    AsyncComputeTaskPool::get_or_init(TaskPool::new);
    for should_refuse in [false, true] {
        let (mut app, requests, responses) = tests::quit_app();
        app.init_resource::<PendingObservation>()
            .init_resource::<OrganizerClient>()
            .init_resource::<ObservationCache>()
            .add_systems(
                Update,
                runtime::start_observation.after(ObserverSet::Receive),
            );
        {
            let mut state = app.world_mut().resource_mut::<ObserverSession>();
            state.organizer_enabled = true;
            state.key_view(Perspective::PlayerKnowledge);
        }
        let old_context = app.world().resource::<ObserverSession>().context();
        let old_snapshot =
            tests::snapshot_with_event(app.world().resource::<ObserverSession>(), "old", 3);
        command(&mut app, ObserverCommand::ReopenCampaign);
        let switch = take_switch(&requests);
        switching(&mut app, &responses, &switch);
        let state = app.world().resource::<ObserverSession>();
        assert_eq!(state.phase, SessionPhase::Loading);
        assert!(state.lifecycle_pending());
        assert_eq!(state.viewed_tick, 0);
        assert!(state.foundation_digest.is_none());
        assert!(
            app.world().resource::<PendingObservation>().0.is_none(),
            "provisional period zero must not be observed"
        );
        for _ in 0..3 {
            app.update();
        }
        assert!(app.world().resource::<PendingObservation>().0.is_none());
        assert!(app.world().resource::<ObserverFrame>().0.is_none());
        if should_refuse {
            refused(&mut app, &responses, &switch);
            assert_eq!(
                app.world().resource::<ObserverSession>().phase,
                SessionPhase::Failed
            );
            assert!(app.world().resource::<PendingObservation>().0.is_none());
            continue;
        }
        admitted_organizer(&mut app, &responses, &switch, 7);
        let state = app.world().resource::<ObserverSession>();
        assert_eq!(state.viewed_tick, 7);
        assert!(!state.lifecycle_pending());
        let context = state.context();
        assert_eq!(
            app.world()
                .resource::<PendingObservation>()
                .0
                .as_ref()
                .expect("admitted read scheduled")
                .0,
            context
        );
        app.world_mut()
            .resource_mut::<PendingObservation>()
            .0
            .take();
        let mut frame = ObserverFrame::default();
        let mut snapshot =
            tests::snapshot_with_event(app.world().resource::<ObserverSession>(), "new", 7);
        snapshot.visibility = ObserverVisibility::KnownPreview;
        snapshot.production = None;
        assert!(!runtime::install_observation(
            &mut app.world_mut().resource_mut::<ObserverSession>(),
            &old_context,
            PreparedObservation::new(old_snapshot),
            &mut frame,
            false
        ));
        assert!(frame.0.is_none());
        assert!(runtime::install_observation(
            &mut app.world_mut().resource_mut::<ObserverSession>(),
            &context,
            PreparedObservation::new(snapshot),
            &mut frame,
            false
        ));
        assert_eq!(frame.0.as_ref().expect("new observation").resolve_tick, 7);
        assert_eq!(
            app.world().resource::<ObserverSession>().phase,
            SessionPhase::Ready
        );
        let state = app.world().resource::<ObserverSession>();
        assert!(state.organizer_control_pending());
        assert!(state.archive_verified_tick < 7);
    }
}

#[test]
fn lifecycle_delayed_hello_and_ready_keep_window_and_save_only_admitted_target() {
    let (mut app, requests, responses) = initial();
    let directory = std::env::temp_dir().join(format!("babylon-lifecycle-{}", Uuid::new_v4()));
    let path = directory.join("observer-campaign");
    app.insert_resource(ContinuationPreference(path.clone()));
    let window = app.world_mut().spawn(Window::default()).id();
    app.world_mut()
        .resource_mut::<ObserverUiState>()
        .reduced_motion = true;
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .key_view(Perspective::PlayerKnowledge);
    for _ in 0..3 {
        app.update();
    }
    assert!(requests.try_recv().is_err());
    enqueue(&mut app, open(2)); // Replaces the unsent initial destination.
    hello(&mut app, &responses);
    let switch = take_switch(&requests);
    assert_eq!(switch.request_id, 1);
    assert_eq!(
        switch.scope.campaign_id,
        Some(campaign(2).as_uuid().to_string())
    );
    app.update();
    assert!(requests.try_recv().is_err());
    assert!(!path.exists());
    switching(&mut app, &responses, &switch);
    assert_eq!(app.world().resource::<DossierCampaignId>().0, campaign(2));
    assert_eq!(
        app.world().resource::<ObserverSession>().phase,
        SessionPhase::Connecting
    );
    assert!(!path.exists());
    admitted(&mut app, &responses, &switch, 0);
    let saved = std::fs::read_to_string(&path).expect("the fixture source is readable");
    std::fs::remove_dir_all(directory).expect("the fixture directory exists before removal");
    assert_eq!(saved, format!("{}\n", campaign(2).as_uuid()));
    assert!(app.world().get::<Window>(window).is_some());
    assert!(app.world().resource::<Messages<AppExit>>().is_empty());
    assert!(app.world().resource::<ObserverUiState>().reduced_motion);
    assert_eq!(
        app.world()
            .resource::<ObserverSession>()
            .context()
            .perspective,
        Perspective::PlayerKnowledge
    );
    assert_eq!(
        app.world().resource::<ObserverSession>().phase,
        SessionPhase::Loading
    );
}

#[test]
fn lifecycle_quit_before_hello_cancels_initial_switch_and_stops_at_epoch_zero() {
    let (mut app, requests, responses) = initial();
    command(&mut app, ObserverCommand::Quit);
    assert!(requests.try_recv().is_err());
    hello(&mut app, &responses);
    let RuntimeSessionRequest::Stop {
        request_id, scope, ..
    } = requests
        .try_recv()
        .expect("the producer sends before this receive")
    else {
        panic!("Quit must replace initial Switch");
    };
    assert_eq!(request_id, 1);
    assert_eq!(scope, RuntimeSessionScope::default());
    responses
        .send(Ok(RuntimeSessionResponse::Stopped { request_id, scope }))
        .expect("the receiver stays alive for the send");
    app.update();
    assert!(requests.try_recv().is_err());
    assert_eq!(app.world().resource::<Messages<AppExit>>().len(), 1);
}

#[test]
fn lifecycle_quit_during_admission_retains_latest_scope_and_discards_queued_target() {
    for fail in [false, true] {
        let (mut app, requests, responses) = initial();
        hello(&mut app, &responses);
        let switch = take_switch(&requests);
        switching(&mut app, &responses, &switch);
        enqueue(&mut app, open(2));
        command(&mut app, ObserverCommand::Quit);
        assert!(requests.try_recv().is_err());
        assert!(app.world().resource::<Messages<AppExit>>().is_empty());
        if fail {
            refused(&mut app, &responses, &switch);
        } else {
            admitted(&mut app, &responses, &switch, 0);
        }
        let RuntimeSessionRequest::Stop {
            request_id, scope, ..
        } = requests
            .try_recv()
            .expect("the producer sends before this receive")
        else {
            panic!("Quit must settle the latest accepted scope");
        };
        assert_eq!(request_id, switch.request_id + 1);
        assert_eq!(scope, switch.scope);
        assert!(app.world().resource::<Messages<AppExit>>().is_empty());
        responses
            .send(Ok(RuntimeSessionResponse::Stopped { request_id, scope }))
            .expect("the receiver stays alive for the send");
        app.update();
        assert_eq!(app.world().resource::<Messages<AppExit>>().len(), 1);
        assert!(requests.try_recv().is_err());
    }
}

#[test]
fn lifecycle_switch_waits_for_commit_ack_then_clears_scoped_observations() {
    let (mut app, requests, responses) = tests::quit_app();
    let state = app.world().resource::<ObserverSession>();
    let original = state.context();
    let snapshot = tests::snapshot_with_event(state, "production", 3);
    app.insert_resource(ObserverFrame(Some(snapshot), None))
        .insert_resource(DossierCampaignId(original.campaign))
        .init_resource::<ActiveCountyDossier>()
        .init_resource::<DossierFetchState>();
    command(&mut app, ObserverCommand::Step);
    let RuntimeSessionRequest::Advance {
        request_id, scope, ..
    } = requests
        .try_recv()
        .expect("the producer sends before this receive")
    else {
        panic!("one period advance");
    };
    enqueue(&mut app, open(2));
    assert!(requests.try_recv().is_err());
    assert_eq!(app.world().resource::<ObserverSession>().durable_tick, 3);
    responses
        .send(Ok(RuntimeSessionResponse::Committed {
            request_id,
            scope,
            tail: RuntimeSessionTail {
                resolve_tick: 4,
                tick_content_hash: None,
                world_hash: None,
            },
        }))
        .expect("the receiver stays alive for the send");
    app.update();
    let switch = take_switch(&requests);
    assert_eq!(switch.request_id, request_id + 1);
    assert_eq!(app.world().resource::<ObserverSession>().durable_tick, 4);
    switching(&mut app, &responses, &switch);
    assert!(app.world().resource::<ObserverFrame>().0.is_none());
    assert!(app.world().resource::<ActiveCountyDossier>().0.is_none());
    assert!(matches!(
        app.world().resource::<DossierFetchState>(),
        DossierFetchState::WaitingForObservation
    ));
    assert_eq!(app.world().resource::<DossierCampaignId>().0, campaign(2));
    assert!(!app.world().resource::<ObserverSession>().accepts(&original));
    assert_eq!(app.world().resource::<ObserverSession>().durable_tick, 0);
    assert!(app.world().resource::<Messages<AppExit>>().is_empty());
}

#[test]
fn lifecycle_failed_b_then_return_to_a_rejects_old_epoch_and_async_a_results() {
    for failed_b in [false, true] {
        return_to_a_rejects_stale_results(failed_b);
    }
}

fn return_to_a_rejects_stale_results(failed_b: bool) {
    let (mut app, requests, responses) = tests::quit_app();
    let state = app.world().resource::<ObserverSession>();
    let old_scope = state
        .runtime_scope()
        .expect("the fixture runtime scope exists")
        .clone();
    let old_context = state.context();
    let old_snapshot = tests::snapshot_with_event(state, "production", 3);
    enqueue(&mut app, open(2));
    let b = take_switch(&requests);
    switching(&mut app, &responses, &b);
    if failed_b {
        refused(&mut app, &responses, &b);
    } else {
        admitted(&mut app, &responses, &b, 3);
    }
    assert_eq!(
        app.world().resource::<ObserverSession>().campaign,
        campaign(2)
    );
    assert_eq!(
        app.world().resource::<ObserverSession>().phase,
        if failed_b {
            SessionPhase::Failed
        } else {
            SessionPhase::Loading
        }
    );
    assert!(app.world().resource::<ObserverFrame>().0.is_none());
    enqueue(&mut app, open(1));
    let a = take_switch(&requests);
    switching(&mut app, &responses, &a);
    admitted(&mut app, &responses, &a, 3);
    let current = app.world().resource::<ObserverSession>().context();
    let refresh = app.world().resource::<DossierRefresh>().0;
    assert_eq!(current.campaign, old_context.campaign);
    assert_eq!(current.tick, old_context.tick);
    assert!(current.generation > old_context.generation);
    for stale in [
        RuntimeSessionResponse::Ready {
            duration: babylon_kernel::clock::CampaignDuration::Finite { final_period: 16 },
            continued: false,
            seed: 482_913,
            organizer: false,
            request_id: 0,
            scope: old_scope.clone(),
            foundation_digest: "stale".into(),
            tail: RuntimeSessionTail {
                resolve_tick: 99,
                tick_content_hash: None,
                world_hash: None,
            },
        },
        RuntimeSessionResponse::Error {
            request_id: None,
            scope: old_scope.clone(),
            code: RuntimeSessionErrorCode::StorageRefused,
            tail: None,
        },
        RuntimeSessionResponse::ArchiveProgress {
            request_id: None,
            scope: old_scope,
            durable_tick: 3,
            verified_tick: 3,
        },
    ] {
        responses
            .send(Ok(stale))
            .expect("the receiver stays alive for the send");
    }
    app.update();
    assert_eq!(app.world().resource::<ObserverSession>().context(), current);
    assert_eq!(
        app.world().resource::<ObserverSession>().phase,
        SessionPhase::Loading
    );
    assert_eq!(app.world().resource::<DossierRefresh>().0, refresh);
    let mut frame = ObserverFrame::default();
    runtime::install_observation(
        &mut app.world_mut().resource_mut::<ObserverSession>(),
        &old_context,
        PreparedObservation::new(old_snapshot),
        &mut frame,
        false,
    );
    assert!(frame.0.is_none());
    assert!(app.world().resource::<Messages<AppExit>>().is_empty());
}

#[test]
fn lifecycle_future_scope_and_wrong_switch_correlation_refuse_without_rebinding() {
    for wrong_id in [false, true] {
        let (mut app, requests, responses) = initial();
        hello(&mut app, &responses);
        let mut switch = take_switch(&requests);
        if wrong_id {
            switch.request_id += 1;
        } else {
            switch.scope.epoch += 1;
        }
        let original = app.world().resource::<ObserverSession>().context();
        switching(&mut app, &responses, &switch);
        assert_eq!(
            app.world().resource::<ObserverSession>().context(),
            original
        );
        assert_eq!(
            app.world().resource::<ObserverSession>().phase,
            SessionPhase::Failed
        );
        assert!(app.world().resource::<Messages<AppExit>>().is_empty());
        assert!(requests.try_recv().is_err());
    }
}

#[test]
fn lifecycle_pending_destination_is_bounded_and_never_resends_an_accepted_switch() {
    let (mut app, requests, responses) = initial();
    hello(&mut app, &responses);
    let first = take_switch(&requests);
    switching(&mut app, &responses, &first);
    enqueue(&mut app, open(2));
    enqueue(&mut app, open(3));
    for _ in 0..3 {
        app.update();
    }
    assert!(requests.try_recv().is_err());
    admitted(&mut app, &responses, &first, 0);
    let next = take_switch(&requests);
    assert_eq!(next.request_id, first.request_id + 1);
    assert_eq!(next.previous, first.scope);
    assert_eq!(
        next.scope.campaign_id,
        Some(campaign(3).as_uuid().to_string())
    );
    app.update();
    assert!(requests.try_recv().is_err());
    assert!(app.world().resource::<Messages<AppExit>>().is_empty());
}

#[test]
fn lifecycle_request_ids_remain_unique_across_switch_advance_and_stop() {
    let (mut app, requests, responses) = initial();
    hello(&mut app, &responses);
    let switch = take_switch(&requests);
    switching(&mut app, &responses, &switch);
    admitted(&mut app, &responses, &switch, 0);
    {
        let mut state = app.world_mut().resource_mut::<ObserverSession>();
        let context = state.context();
        assert!(state.installed(&context));
    }
    command(&mut app, ObserverCommand::Step);
    let RuntimeSessionRequest::Advance {
        request_id,
        scope,
        expected_tail,
        ..
    } = requests
        .try_recv()
        .expect("the producer sends before this receive")
    else {
        panic!("period advance");
    };
    assert_eq!(request_id, switch.request_id + 1);
    assert_eq!(scope, switch.scope);
    assert_eq!(expected_tail.resolve_tick, 0);
    responses
        .send(Ok(RuntimeSessionResponse::Committed {
            request_id,
            scope: scope.clone(),
            tail: RuntimeSessionTail {
                resolve_tick: 1,
                tick_content_hash: Some("1".repeat(64)),
                world_hash: None,
            },
        }))
        .expect("the receiver stays alive for the send");
    app.update();
    command(&mut app, ObserverCommand::Quit);
    let RuntimeSessionRequest::Stop {
        request_id: stop_id,
        scope: stop_scope,
        ..
    } = requests
        .try_recv()
        .expect("the producer sends before this receive")
    else {
        panic!("terminal Stop");
    };
    assert_eq!(stop_id, request_id + 1);
    assert_eq!(stop_scope, scope);
    responses
        .send(Ok(RuntimeSessionResponse::Stopped {
            request_id: stop_id,
            scope: stop_scope,
        }))
        .expect("the receiver stays alive for the send");
    app.update();
    assert_eq!(app.world().resource::<Messages<AppExit>>().len(), 1);
}

#[test]
fn lifecycle_pipe_death_retains_sent_new_identity_without_resend_or_fact_adoption() {
    let (mut app, requests, responses) = tests::quit_app();
    let original = app.world().resource::<ObserverSession>().context();
    let target = campaign(99).as_uuid().to_string();
    enqueue(
        &mut app,
        RuntimeSessionTarget::New {
            campaign_id: target.clone(),
            preset: RuntimeSessionPreset::Standard,
            seed: None,
        },
    );
    let switch = take_switch(&requests);
    assert_eq!(switch.scope.campaign_id.as_deref(), Some(target.as_str()));
    responses
        .send(Err("Runtime pipe closed before Switching".into()))
        .expect("the receiver stays alive for the send");
    app.update();
    let state = app.world().resource::<ObserverSession>();
    assert!(state.runtime_disconnected());
    assert_eq!(state.uncertain_campaign_id(), Some(target.as_str()));
    assert_eq!(state.context(), original);
    assert_eq!(state.runtime_scope(), Some(&switch.previous));
    assert!(state
        .error
        .as_ref()
        .expect("the fixture set the optional field before this read")
        .contains(&target));
    assert!(crate::observer_controls::turn_presentation(state)
        .status
        .contains(&target));
    assert!(app.world().resource::<ObserverFrame>().0.is_none());
    for _ in 0..3 {
        app.update();
    }
    assert!(requests.try_recv().is_err());
    assert!(app.world().resource::<Messages<AppExit>>().is_empty());
}

#[test]
fn lifecycle_admission_refusals_explain_the_available_campaign_choice() {
    for (code, expected) in [
        (
            RuntimeSessionErrorCode::CampaignAbsent,
            "The selected campaign was not found. Choose another campaign or create New.",
        ),
        (
            RuntimeSessionErrorCode::CampaignAlreadyExists,
            "That campaign already exists. Choose Open to continue it.",
        ),
    ] {
        let (mut app, requests, responses) = initial();
        hello(&mut app, &responses);
        let switch = take_switch(&requests);
        switching(&mut app, &responses, &switch);
        responses
            .send(Ok(RuntimeSessionResponse::Error {
                request_id: Some(switch.request_id),
                scope: switch.scope,
                code,
                tail: None,
            }))
            .expect("the receiver stays alive for the send");
        app.update();
        let state = app.world().resource::<ObserverSession>();
        assert_eq!(state.error.as_deref(), Some(expected));
        assert_eq!(
            crate::observer_controls::turn_presentation(state).status,
            expected
        );
        assert!(!state.runtime_disconnected());
        enqueue(&mut app, open(2));
        assert_eq!(take_switch(&requests).request_id, switch.request_id + 1);
        assert!(app.world().resource::<Messages<AppExit>>().is_empty());
    }
}

#[test]
fn national_economy_admission_leaves_the_old_wayne_workspace_and_waits_for_its_own_observation() {
    for was_organizer in [false, true] {
        let (mut app, requests, responses) = initial();
        support::open(
            &mut app,
            if was_organizer {
                Place::ORGANIZER
            } else {
                Place::MAP
            },
        );
        {
            let mut state = app.world_mut().resource_mut::<ObserverSession>();
            state.key_view(Perspective::PlayerKnowledge);
            state.organizer_enabled = was_organizer;
            state
                .queue_campaign(RuntimeSessionTarget::New {
                    campaign_id: campaign(2).as_uuid().to_string(),
                    preset: RuntimeSessionPreset::NationalEconomy,
                    seed: None,
                })
                .expect("the fixture call `queue_campaign` succeeds for the authored inputs");
        }
        hello(&mut app, &responses);
        let switch = take_switch(&requests);
        switching(&mut app, &responses, &switch);
        admitted(&mut app, &responses, &switch, 0);
        let state = app.world().resource::<ObserverSession>();
        assert_eq!(state.campaign, campaign(2));
        assert!(!state.organizer_enabled);
        assert_eq!(state.context().perspective, Perspective::FullObserver);
        assert_eq!(state.phase, SessionPhase::Loading);
        assert_eq!(support::position(&app).workspace(), Some(Workspace::Map));
        command(&mut app, ObserverCommand::Step);
        assert!(
            requests.try_recv().is_err(),
            "admission is not an installed economic observation"
        );
    }
}

/// The view the state held and the view the session was keyed to, after the reducer's last
/// point of each frame.
#[derive(Resource, Default)]
struct ViewsAfterThePoint(Vec<(Perspective, Perspective)>);

fn record_views(
    position: Navigation,
    session: Res<ObserverSession>,
    mut seen: ResMut<ViewsAfterThePoint>,
) {
    seen.0
        .push((position.perspective(), session.context().perspective));
}

/// The lifecycle app with the runtime's systems ordered before the reducer's last point, as
/// in the client, and the views recorded after that point.
fn views_app() -> (App, Receiver<RuntimeSessionRequest>, Replies) {
    let (mut app, requests, responses) = initial();
    app.init_resource::<OrganizerClient>()
        .init_resource::<ViewsAfterThePoint>()
        .add_systems(
            Update,
            (|| {})
                .after(runtime::receive)
                .after(runtime::handle_commands)
                .before(NavigationSet::AfterInstall),
        )
        .add_systems(Update, record_views.after(NavigationSet::AfterInstall));
    (app, requests, responses)
}

/// Asserts that the state held the session's view after the reducer's point in every frame
/// so far, and that it now holds `expected`.
fn assert_views_agree(app: &App, expected: Perspective, change: &str) {
    let seen = &app.world().resource::<ViewsAfterThePoint>().0;
    assert!(!seen.is_empty(), "{change}: a frame ran");
    for (state, keyed) in seen {
        assert_eq!(state, keyed, "{change}: the state and the session's view");
    }
    assert_eq!(support::perspective(app), expected, "{change}");
    assert_eq!(
        app.world()
            .resource::<ObserverSession>()
            .context()
            .perspective,
        expected,
        "{change}"
    );
}

/// Presses the view control in a live game whose observation is installed.
fn switch_view(app: &mut App) {
    support::put_at(app, NavigationSnapshot::in_game());
    let mut session = app.world_mut().resource_mut::<ObserverSession>();
    let context = session.context();
    assert!(session.installed(&context), "the observation installs");
    command(app, ObserverCommand::Perspective);
}

#[test]
fn the_perspective_state_holds_the_sessions_view_after_each_change_of_the_view() {
    let (mut app, requests, responses) = views_app();
    hello(&mut app, &responses);
    let switch = take_switch(&requests);
    switching(&mut app, &responses, &switch);
    admitted(&mut app, &responses, &switch, 0);
    assert_views_agree(&app, Perspective::FullObserver, "an observer admission");

    // The player's switch is an intent: the reducer re-keys the session, which pauses
    // playback and invalidates the reads once.
    switch_view(&mut app);
    switch_view(&mut app);
    assert_views_agree(&app, Perspective::FullObserver, "two switches");
    let generation = app.world().resource::<ObserverSession>().generation;
    {
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        let context = session.context();
        assert!(session.installed(&context), "the observation installs");
        assert!(session.start_playback(), "the fixture plays");
    }
    command(&mut app, ObserverCommand::Perspective);
    assert_views_agree(&app, Perspective::PlayerKnowledge, "the player's switch");
    let session = app.world().resource::<ObserverSession>();
    assert_eq!(session.generation, generation + 1, "invalidated once");
    assert!(!session.playing, "the switch pauses playback");
    assert_eq!(session.phase, SessionPhase::Loading);
    switch_view(&mut app);
    assert_views_agree(&app, Perspective::FullObserver, "the switch back");

    // The session keys itself to the known-only view when it admits an organizer campaign.
    enqueue(&mut app, open(2));
    let switch = take_switch(&requests);
    switching(&mut app, &responses, &switch);
    let generation = app.world().resource::<ObserverSession>().generation;
    admitted_organizer(&mut app, &responses, &switch, 0);
    assert_views_agree(&app, Perspective::PlayerKnowledge, "organizer admission");
    assert!(app.world().resource::<ObserverSession>().generation > generation);

    // The session keys itself to the full view when it leaves an organizer campaign.
    enqueue(&mut app, open(3));
    let switch = take_switch(&requests);
    switching(&mut app, &responses, &switch);
    assert_views_agree(&app, Perspective::FullObserver, "leaving the organizer");
    admitted(&mut app, &responses, &switch, 0);
    assert_views_agree(&app, Perspective::FullObserver, "the next admission");

    // A new national-economy campaign opens in the full view, from a known-only session.
    switch_view(&mut app);
    assert_views_agree(
        &app,
        Perspective::PlayerKnowledge,
        "the switch before the new game",
    );
    enqueue(
        &mut app,
        RuntimeSessionTarget::New {
            campaign_id: campaign(4).as_uuid().to_string(),
            preset: RuntimeSessionPreset::NationalEconomy,
            seed: None,
        },
    );
    let switch = take_switch(&requests);
    switching(&mut app, &responses, &switch);
    admitted(&mut app, &responses, &switch, 0);
    assert_views_agree(
        &app,
        Perspective::FullObserver,
        "national-economy admission",
    );
}

#[test]
fn a_request_made_in_one_view_is_refused_as_stale_after_the_players_switch() {
    let (mut app, requests, responses) = views_app();
    hello(&mut app, &responses);
    let switch = take_switch(&requests);
    switching(&mut app, &responses, &switch);
    admitted(&mut app, &responses, &switch, 0);
    let before = app.world().resource::<ObserverSession>().context();
    switch_view(&mut app);
    let session = app.world().resource::<ObserverSession>();
    assert!(!session.accepts(&before));
    assert_eq!(session.context().perspective, Perspective::PlayerKnowledge);
}

/// What one organizer game showed and sent.
struct OrganizerGame {
    app: App,
    /// The view after the player pressed the view control.
    view: Perspective,
    /// The refusal the press showed, if any.
    refusal: Option<&'static str>,
    /// Every request the client sent the runtime, in order.
    sent: Vec<RuntimeSessionRequest>,
}

/// Admits an organizer campaign under `god_mode`, presses the view control, then advances one
/// period.
fn organizer_game(god_mode: GodMode) -> OrganizerGame {
    let (mut app, requests, responses) = views_app();
    app.insert_resource(god_mode);
    hello(&mut app, &responses);
    let mut sent: Vec<_> = requests.try_iter().collect();
    let switch = switch_of(sent.first().cloned().expect("the initial switch"));
    switching(&mut app, &responses, &switch);
    admitted_organizer(&mut app, &responses, &switch, 0);
    assert_views_agree(&app, Perspective::PlayerKnowledge, "organizer admission");
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .set_organizer_control_pending(false);
    switch_view(&mut app);
    assert_views_agree(
        &app,
        support::perspective(&app),
        "the press of the view control",
    );
    let view = support::perspective(&app);
    let refusal = app.world().resource::<ObserverFeedback>().message;
    {
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        let context = session.context();
        session.installed(&context);
    }
    command(&mut app, ObserverCommand::Step);
    sent.extend(requests.try_iter());
    OrganizerGame {
        app,
        view,
        refusal,
        sent,
    }
}

#[test]
fn in_god_mode_an_organizer_campaign_opens_in_earned_knowledge_and_may_switch_to_the_full_view() {
    let game = organizer_game(GodMode::On);
    assert_eq!(game.view, Perspective::FullObserver);
    assert_eq!(game.refusal, None);
    assert!(
        game.app
            .world()
            .resource::<ObserverSession>()
            .organizer_enabled
    );
}

#[test]
fn out_of_god_mode_an_organizer_campaign_keeps_earned_knowledge() {
    let game = organizer_game(GodMode::Off);
    assert_eq!(game.view, Perspective::PlayerKnowledge);
    assert_eq!(
        game.refusal,
        Some("This game shows what your organization knows. Turn on God mode in Settings for the full view")
    );
}

/// God mode is presentation only: the bytes the client sends the runtime, which alone feed
/// the campaign, its saves and its hashes, are the same with it on and off.
#[test]
fn god_mode_changes_no_byte_the_client_sends_the_runtime() {
    let wire = |god_mode| {
        let OrganizerGame { view, sent, .. } = organizer_game(god_mode);
        assert_eq!(
            view == Perspective::FullObserver,
            god_mode == GodMode::On,
            "the press under {god_mode:?}"
        );
        assert!(
            sent.iter()
                .any(|request| matches!(request, RuntimeSessionRequest::Advance { .. })),
            "the game advances a period under {god_mode:?}: {sent:?}"
        );
        sent.iter()
            .map(|request| serde_json::to_vec(request).expect("a request serializes"))
            .collect::<Vec<_>>()
    };
    assert_eq!(wire(GodMode::On), wire(GodMode::Off));
}
