//! Leaf implementation for the parent module; public paths stay on the parent.

use super::qualification;
use crate::visit_history::NavigationHistory;

use std::io::{BufRead, Read, Write};

use std::sync::{mpsc, Mutex};

use babylon_persistence::observer_reader::{
    ObserverEconomyReader, ObserverEconomySnapshot, ObserverVisibility,
};
use babylon_persistence::runtime_session::{
    RuntimeSessionPreset, RuntimeSessionRequest, RuntimeSessionResponse, RuntimeSessionScope,
    RuntimeSessionTail, RuntimeSessionTarget, RUNTIME_SESSION_MAX_LINE_BYTES,
    RUNTIME_SESSION_PROTOCOL_VERSION,
};

use bevy::ecs::system::SystemParam;

use bevy::prelude::*;

use bevy::tasks::{AsyncComputeTaskPool, Task};

use crate::observer::{
    Continuation, ObservationContext, ObserverSession, Perspective, SessionPhase,
};

use crate::observer_controls::ControlAvailability;

use crate::navigation::{Navigate, Navigation, Place, Reach, Screen};
use crate::observer_ui::{ObserverCommand, ObserverFeedback, ObserverFrame, ObserverUiState};

use crate::class_graph::read;
use crate::game_dice::{self, NextDice};
use crate::map::UsState;
use crate::map_economy_lens::{CycleDirection, MapLens, ScopeTransition};
use crate::observer_audio::ObserverAudioSettings;
use crate::observer_controls;
use crate::observer_progress::OperationProgress;
use crate::observer_ui::ProductionEvidenceOutcome;
use crate::observer_ui::RoadLayer;
use crate::organizer::qualification_input::{HandlerReceipt, PlayInterlock};
use crate::organizer::{OrganizerClient, StatusDisposition};
use crate::selection::Selection;
use crate::ui::dossier_card::{
    ActiveCountyDossier, DossierCampaignId, DossierFetchState, DossierPageView, DossierRefresh,
};
use babylon_kernel::clock::CampaignDuration;
use babylon_persistence::identity::CampaignId;
use babylon_persistence::observer_reader::ObserverEconomyError;
use babylon_persistence::observer_reader::{
    FrameEvidence, ObserverMaterialCursor, SavedReadings, SavedViews,
};
use babylon_persistence::runtime_session::OrganizerCommitment;
use babylon_persistence::runtime_session::OrganizerSnapshot;
use babylon_persistence::runtime_session::RuntimeSessionErrorCode;
use bevy::tasks;
use mpsc::Receiver;
use mpsc::SyncSender;
use mpsc::TryRecvError;
use qualification::Candidate;
use qualification::Configuration;
use qualification::NativeAudit;
use qualification::Work;
use std::path::PathBuf;
use std::thread;
use std::thread::Builder;
use std::time::{Duration, Instant};
use uuid::Uuid;

pub(crate) const LAUNCHER_REQUIRED: &str =
    "This window has no launcher connection. Close it and start Babylon through its launcher.";

/// Designed: how long the full view waits for the running game to save it before it reads the save itself. The game
/// rebuilds one thing at a time and rests while a turn is played (ADR465), so the wait can take minutes.
const SAVED_VIEW_PATIENCE: Duration = Duration::from_secs(600);
const SAVED_VIEW_POLL: Duration = Duration::from_millis(100);
/// Designed: how long nobody may keep the views before the full view stops waiting. The process that keeps them starts
/// over where a turn begins while it works, and is back within a second.
const SAVED_VIEW_KEEPER_GAP: Duration = Duration::from_secs(3);
/// Designed: how long the full view waits for anybody to keep the views before it reads the save itself, which takes
/// minutes and a third of the computer's memory. The launcher starts a keeper that stopped again within ten seconds.
const SAVED_VIEW_KEEPER_START: Duration = Duration::from_secs(15);

// Allows the bounded 120-second storage statement to finish before recovery cleanup.
pub(crate) const SHUTDOWN_TIMEOUT_SECS: f64 = 150.0;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum ObserverSet {
    Input,
    Receive,
    Install,
    Paint,
}

#[derive(Resource)]
pub(crate) struct RuntimePipe {
    pub(super) requests: SyncSender<RuntimeSessionRequest>,
    pub(super) responses: Mutex<Receiver<Result<RuntimeSessionResponse, String>>>,
}

#[derive(Debug)]
pub(crate) enum RuntimeSendError {
    Full,
    Disconnected,
}

impl RuntimePipe {
    pub(crate) fn send_request(
        &self,
        request: RuntimeSessionRequest,
    ) -> Result<(), RuntimeSendError> {
        self.requests
            .try_send(request)
            .map_err(|error| match error {
                mpsc::TrySendError::Full(_) => RuntimeSendError::Full,
                mpsc::TrySendError::Disconnected(_) => RuntimeSendError::Disconnected,
            })
    }
}

#[cfg(test)]
impl RuntimePipe {
    pub(crate) fn detached_fixture() -> Self {
        let (requests, _) = mpsc::sync_channel(1);
        let (_, responses) = mpsc::channel();
        Self {
            requests,
            responses: Mutex::new(responses),
        }
    }
}

#[derive(Resource, Default)]
pub(crate) struct PendingObservation(
    pub(super) Option<(ObservationContext, Task<ObservationRead>)>,
);

pub(crate) struct ObservationRead {
    result: Result<ObservationOutput, String>,
    cursor: ReadCursor,
}

// Known-only work has no authority to consume or replace the private cursor.
enum ReadCursor {
    KnownPreview,
    Returned(Option<Box<ObserverMaterialCursor>>),
    /// The period was read from its saved view, which leaves its readings and no evidence of its own.
    Saved(Box<SavedReadings>),
}

impl ReadCursor {
    fn into_material(self) -> Option<ObserverMaterialCursor> {
        match self {
            Self::Returned(cursor) => cursor.map(|cursor| *cursor),
            Self::KnownPreview | Self::Saved(_) => None,
        }
    }

    fn install(self, cache: &mut ObservationCache) {
        match self {
            Self::KnownPreview => {}
            Self::Returned(cursor) => {
                cache.cursor = cursor.map(|cursor| *cursor);
                cache.saved = None;
            }
            Self::Saved(readings) => {
                cache.cursor = None;
                cache.saved = Some(*readings);
            }
        }
    }
}

enum ObservationOutput {
    /// Whoever was making the full view has stopped, so none is coming.
    ViewLost,
    Frame {
        prepared: Box<PreparedObservation>,
        source: FrameSource,
    },
    PeriodProof(Box<Candidate>),
}

enum FrameSource {
    Ordinary { presentation_read_elapsed_ns: u64 },
    Qualified(Box<Candidate>),
}

pub(crate) struct PreparedObservation {
    pub(super) snapshot: ObserverEconomySnapshot,
    pub(super) evidence: ProductionEvidenceOutcome,
}

impl PreparedObservation {
    pub(super) fn new(mut snapshot: ObserverEconomySnapshot) -> Self {
        let evidence = snapshot.production_evidence_digest();
        Self { snapshot, evidence }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct ObservationCacheKey {
    pub(super) campaign: CampaignId,
    pub(super) epoch: Option<u64>,
    pub(super) perspective: Perspective,
    pub(super) foundation: Option<String>,
    pub(super) qualification: Option<Configuration>,
}

impl ObservationCacheKey {
    fn from_session(session: &ObserverSession, qualification: Option<&NativeAudit>) -> Self {
        Self {
            campaign: session.campaign,
            epoch: session.runtime_scope().map(|scope| scope.epoch),
            perspective: session.context().perspective,
            foundation: session.foundation_digest.clone(),
            qualification: qualification.map(NativeAudit::key),
        }
    }
}

/// Retains one scope's immutable source admission and authenticated read cursor.
#[derive(Resource, Default)]
pub(crate) struct ObservationCache {
    key: Option<ObservationCacheKey>,
    cursor: Option<ObserverMaterialCursor>,
    saved: Option<SavedReadings>,
    full_reader: Option<ObserverEconomyReader>,
}

impl ObservationCache {
    /// Share the source admission already authenticated for the observer frame.
    /// Each supplemental reader rechecks its database role, campaign and foundation.
    pub(crate) fn full_reader(&self) -> Option<ObserverEconomyReader> {
        self.full_reader.clone()
    }

    /// Share what was saved beside the full view of `campaign`, for a reader that checks the period it is of.
    pub(crate) fn saved_readings(&self, campaign: CampaignId) -> Option<SavedReadings> {
        self.key
            .as_ref()
            .filter(|key| key.campaign == campaign && key.perspective == Perspective::FullObserver)
            .and(self.saved.clone())
    }

    /// Share the full view's evidence of `campaign`, with the reader that owns what it points to, for a reader that
    /// checks the period it is of.
    pub(crate) fn full_evidence(
        &self,
        campaign: CampaignId,
    ) -> Option<(ObserverEconomyReader, ObserverMaterialCursor)> {
        self.key
            .as_ref()
            .filter(|key| key.campaign == campaign && key.perspective == Perspective::FullObserver)
            .and(self.full_reader.clone().zip(self.cursor.clone()))
    }

    /// Borrow the installed full-observer evidence only for this exact live request.
    ///
    /// The view decides, not the kind of campaign: an organizer campaign reaches the full view
    /// only in god mode, which the navigation table and `observer_controls` enforce.
    pub(crate) fn full_evidence_for_frame(
        &self,
        session: &ObserverSession,
        frame: &ObserverFrame,
        request: &ObservationContext,
        foundation: [u8; 32],
        tick_hash: [u8; 32],
    ) -> Result<FrameEvidence<'_>, ObserverEconomyError> {
        if session.context().perspective != Perspective::FullObserver
            || request.perspective != Perspective::FullObserver
        {
            return Err(ObserverEconomyError::Authority);
        }
        if !session.accepts(request) {
            return Err(ObserverEconomyError::SourceChanged);
        }
        let snapshot = frame
            .for_session(session)
            .ok_or(ObserverEconomyError::SourceChanged)?;
        let scope = session
            .runtime_scope()
            .ok_or(ObserverEconomyError::SourceChanged)?;
        let key = self
            .key
            .as_ref()
            .ok_or(ObserverEconomyError::SourceChanged)?;
        if key.perspective != Perspective::FullObserver
            || key.campaign != request.campaign
            || key.epoch != Some(scope.epoch)
            || scope.campaign_id.as_deref() != Some(snapshot.campaign_id.as_str())
            || key.foundation.as_deref() != Some(snapshot.foundation_digest.as_str())
            || crate::cli::identity_bytes(&snapshot.foundation_digest) != Some(foundation)
            || snapshot
                .tick_content_hash
                .as_deref()
                .and_then(crate::cli::identity_bytes)
                != Some(tick_hash)
        {
            return Err(ObserverEconomyError::SourceChanged);
        }
        self.saved
            .as_ref()
            .filter(|saved| {
                saved.are_of(
                    request.campaign,
                    snapshot.resolve_tick,
                    foundation,
                    tick_hash,
                )
            })
            .map(FrameEvidence::Saved)
            .or_else(|| self.cursor.as_ref().map(FrameEvidence::Cursor))
            .ok_or(ObserverEconomyError::ProductionHistoryUnavailable)
    }

    pub(super) fn reconcile(&mut self, key: ObservationCacheKey) {
        if self.key.as_ref() != Some(&key) {
            *self = Self {
                key: Some(key),
                ..Self::default()
            };
        }
    }

    pub(super) fn reader(
        &mut self,
        visibility: ObserverVisibility,
        connect: impl FnOnce() -> Result<ObserverEconomyReader, ObserverEconomyError>,
    ) -> Result<ObserverEconomyReader, ObserverEconomyError> {
        if visibility == ObserverVisibility::FullObserver {
            if let Some(reader) = &self.full_reader {
                return Ok(reader.clone());
            }
        }
        let reader = connect()?;
        if reader.visibility() != visibility {
            return Err(ObserverEconomyError::Authority);
        }
        if visibility == ObserverVisibility::FullObserver {
            // Clones share only the existing admitted immutable source owner.
            // Each consuming read still authenticates actual stored components
            // and publishes admission only after that read completely succeeds.
            self.full_reader = Some(reader.clone());
        }
        Ok(reader)
    }
}

#[derive(Resource, Default)]
pub(crate) struct PlaybackClock {
    pub(super) elapsed: f64,
}

#[derive(Resource, Default)]
pub(crate) struct ShutdownProgress {
    started_at: Option<f64>,
    pub(super) stop_sent: bool,
    exit_sent: bool,
}

#[derive(Resource)]
pub(crate) struct ContinuationPreference(pub(super) PathBuf);

pub(crate) fn start_pipe(mut commands: Commands, mut state: ResMut<ObserverSession>) {
    if std::env::var("BABYLON_SESSION_STDIO").as_deref() != Ok("1") {
        state.fail("Open this campaign with mise run play to connect its durable runtime.".into());
        return;
    }
    match crate::campaign_browser::preference_path() {
        Ok(path) => {
            commands.insert_resource(ContinuationPreference(path));
        }
        Err(error) => {
            state.fail(error);
            return;
        }
    }
    let (request_tx, request_rx) = mpsc::sync_channel::<RuntimeSessionRequest>(1);
    let (response_tx, response_rx) =
        mpsc::sync_channel::<Result<RuntimeSessionResponse, String>>(8);
    let errors = response_tx.clone();
    let writer = Builder::new()
        .name("observer-control-writer".into())
        .spawn(move || {
            let mut output = std::io::stdout().lock();
            while let Ok(request) = request_rx.recv() {
                let result = serde_json::to_vec(&request)
                    .map_err(|error| error.to_string())
                    .and_then(|mut bytes| {
                        if bytes.len() >= RUNTIME_SESSION_MAX_LINE_BYTES {
                            return Err("Runtime request exceeds protocol bound".into());
                        }
                        bytes.push(b'\n');
                        output
                            .write_all(&bytes)
                            .and_then(|()| output.flush())
                            .map_err(|error| error.to_string())
                    });
                if let Err(error) = result {
                    let _ = errors.send(Err(error));
                    break;
                }
            }
        });
    if let Err(error) = writer {
        state.fail(format!("Cannot start control writer: {error}"));
        return;
    }
    let reader = Builder::new()
        .name("observer-control-reader".into())
        .spawn(move || {
            let mut input = std::io::stdin().lock();
            loop {
                let mut line = Vec::new();
                let result = (&mut input)
                    .take((RUNTIME_SESSION_MAX_LINE_BYTES + 1) as u64)
                    .read_until(b'\n', &mut line);
                match result {
                    Ok(0) => {
                        let _ = response_tx.send(Err(ENGINE_STOPPED.into()));
                        break;
                    }
                    Ok(size) if size <= RUNTIME_SESSION_MAX_LINE_BYTES && line.ends_with(b"\n") => {
                        let response = serde_json::from_slice(&line)
                            .map_err(|error| format!("Invalid runtime response: {error}"));
                        if response_tx.send(response).is_err() {
                            break;
                        }
                    }
                    Ok(_) => {
                        let _ =
                            response_tx.send(Err("Runtime response exceeds protocol bound".into()));
                        break;
                    }
                    Err(error) => {
                        let _ = response_tx.send(Err(error.to_string()));
                        break;
                    }
                }
            }
        });
    if let Err(error) = reader {
        state.fail(format!("Cannot start control reader: {error}"));
        return;
    }
    commands.insert_resource(RuntimePipe {
        requests: request_tx,
        responses: Mutex::new(response_rx),
    });
}

pub(crate) fn send_advance(
    pipe: &RuntimePipe,
    state: &mut ObserverSession,
    qualification: Option<&mut NativeAudit>,
) -> Option<u64> {
    let request_id = state.begin_advance()?;
    let request = RuntimeSessionRequest::Advance {
        protocol_version: RUNTIME_SESSION_PROTOCOL_VERSION,
        scope: state
            .runtime_scope()
            .expect("admitted runtime scope")
            .clone(),
        request_id,
        expected_tail: RuntimeSessionTail {
            resolve_tick: state.durable_tick,
            tick_content_hash: state.content_hash.clone(),
            world_hash: state.world_hash.clone(),
        },
    };
    let timing = match qualification
        .as_deref()
        .map(|audit| audit.prepare_advance(state, &request))
        .transpose()
    {
        Ok(timing) => timing,
        Err(error) => {
            state.fail(error);
            return None;
        }
    };
    match pipe.requests.try_send(request) {
        Ok(()) => {
            if let (Some(audit), Some(timing)) = (qualification, timing) {
                audit.advance_sent(timing);
            }
            Some(request_id)
        }
        Err(error) => {
            state.fail(format!("Cannot request next period: {error}"));
            None
        }
    }
}

/// Asks the runtime to record the player's choice to keep playing past the verdict period.
pub(crate) fn send_keep_playing(pipe: &RuntimePipe, state: &mut ObserverSession) -> Option<u64> {
    let request_id = state.begin_keep_playing()?;
    let request = RuntimeSessionRequest::ContinueCampaign {
        protocol_version: RUNTIME_SESSION_PROTOCOL_VERSION,
        scope: state
            .runtime_scope()
            .expect("admitted runtime scope")
            .clone(),
        request_id,
        expected_tail: RuntimeSessionTail {
            resolve_tick: state.durable_tick,
            tick_content_hash: state.content_hash.clone(),
            world_hash: state.world_hash.clone(),
        },
    };
    match pipe.requests.try_send(request) {
        Ok(()) => Some(request_id),
        Err(error) => {
            state.fail(format!("Cannot record keep playing: {error}"));
            None
        }
    }
}

/// What the player reads when the runtime is gone. Its launcher starts it, so this window can't start it again.
pub(crate) const ENGINE_STOPPED: &str = "The game's engine stopped. Every period up to the last one is saved: quit Babylon, start it again and choose Continue.";

pub(crate) fn next_response(
    receiver: &Receiver<Result<RuntimeSessionResponse, String>>,
) -> Result<Option<RuntimeSessionResponse>, String> {
    match receiver.try_recv() {
        Ok(response) => response.map(Some),
        Err(TryRecvError::Disconnected) => Err(ENGINE_STOPPED.into()),
        Err(TryRecvError::Empty) => Ok(None),
    }
}

#[derive(SystemParam)]
pub(crate) struct CampaignReset<'w> {
    preference: Option<Res<'w, ContinuationPreference>>,
    organizer: Option<ResMut<'w, OrganizerClient>>,
    selected: Option<ResMut<'w, Selection>>,
    frame: Option<ResMut<'w, ObserverFrame>>,
    pending: Option<ResMut<'w, PendingObservation>>,
    campaign: Option<ResMut<'w, DossierCampaignId>>,
    dossier: Option<ResMut<'w, ActiveCountyDossier>>,
    fetch: Option<ResMut<'w, DossierFetchState>>,
    view: Option<ResMut<'w, DossierPageView>>,
    qualification: Option<ResMut<'w, NativeAudit>>,
    navigate: MessageWriter<'w, Navigate>,
    position: Navigation<'w>,
}

impl CampaignReset<'_> {
    fn switching(
        &mut self,
        state: &mut ObserverSession,
        refresh: &mut DossierRefresh,
        request_id: u64,
        previous: &RuntimeSessionScope,
        scope: RuntimeSessionScope,
    ) -> Result<(), String> {
        let leaving_organizer = state.organizer_enabled;
        state.switching(request_id, previous, scope)?;
        if let Some(audit) = &mut self.qualification {
            audit.switching(
                request_id,
                previous,
                state
                    .runtime_scope()
                    .ok_or("native recovery switched scope absent")?,
            )?;
        }
        if leaving_organizer {
            state.set_perspective(Perspective::FullObserver);
        }
        self.clear(state);
        refresh.bump();
        Ok(())
    }
    fn organizer(&mut self) -> Result<&mut OrganizerClient, String> {
        self.organizer
            .as_deref_mut()
            .ok_or_else(|| "Organizer interface is not installed".into())
    }

    fn organizer_status(
        &mut self,
        state: &mut ObserverSession,
        request_id: u64,
        snapshot: OrganizerSnapshot,
    ) -> Result<(), String> {
        let original = self.qualification.is_some().then(|| snapshot.clone());
        if self.organizer()?.status(request_id, snapshot, state)? == StatusDisposition::Superseded {
            return Ok(());
        }
        if let (Some(audit), Some(original)) = (&mut self.qualification, original) {
            audit.status(state, original)?;
        }
        Ok(())
    }

    fn organizer_accepted(
        &mut self,
        state: &mut ObserverSession,
        request_id: u64,
        commitment: OrganizerCommitment,
    ) -> Result<(), String> {
        self.organizer()?
            .accepted(request_id, commitment.clone(), state)?;
        if let Some(audit) = &mut self.qualification {
            audit.accepted(state, request_id, &commitment)?;
            // Recovery must capture actual status including the pending ruling.
            // The ordinary status request also prevents a second action meanwhile.
            self.organizer()?.require_status(state);
        }
        Ok(())
    }

    /// Install the runtime's withdrawal of the accepted organizer ruling.
    fn organizer_withdrawn(
        &mut self,
        state: &mut ObserverSession,
        request_id: u64,
        commitment: &OrganizerCommitment,
    ) -> Result<(), String> {
        self.organizer()?.withdrawn(request_id, commitment, state)
    }

    /// Asks for the place a campaign opens in. Only a game has a place: a campaign admitted
    /// from the title takes its place when the game is entered.
    fn show(&mut self, place: Place) {
        if self.position.screen() == Screen::InGame {
            self.navigate.write(Navigate::Show(place));
        }
    }

    fn clear(&mut self, state: &ObserverSession) {
        if let Some(organizer) = &mut self.organizer {
            organizer.reset();
        }
        self.show(Place::MAP);
        if let Some(frame) = &mut self.frame {
            **frame = ObserverFrame::default();
        }
        if let Some(pending) = &mut self.pending {
            pending.0 = None;
        }
        if let Some(campaign) = &mut self.campaign {
            campaign.0 = state.campaign;
        }
        if let Some(dossier) = &mut self.dossier {
            dossier.0 = None;
        }
        if let Some(fetch) = &mut self.fetch {
            **fetch = DossierFetchState::WaitingForObservation;
        }
        if let Some(view) = &mut self.view {
            **view = DossierPageView::Card;
        }
        // A campaign switch closes the comparison. The comparison page falls through to the game,
        // as the opening's `advance` did when the flag cleared with the menu closed.
        if self.position.comparing() {
            self.navigate.write(Navigate::ComparisonInvalidated);
        }
    }
}

pub(crate) fn receive(
    pipe: Option<Res<RuntimePipe>>,
    mut state: ResMut<ObserverSession>,
    mut refresh: ResMut<DossierRefresh>,
    mut reset: CampaignReset,
    mut progress: Option<ResMut<OperationProgress>>,
    time: Res<Time<Real>>,
) {
    if state.phase == SessionPhase::Closed || state.runtime_disconnected() {
        return;
    }
    let Some(pipe) = pipe else {
        return;
    };
    let Ok(receiver) = pipe.responses.lock() else {
        state.disconnect("Runtime response lock failed".into());
        return;
    };
    for _ in 0..8 {
        let response = match next_response(&receiver) {
            Ok(Some(response)) => response,
            Ok(None) => break,
            Err(error) => {
                state.disconnect(error);
                break;
            }
        };
        if let RuntimeSessionResponse::AdvanceProgress {
            request_id,
            resolve_tick,
            stage,
            ..
        } = &response
        {
            let result = admits_response_scope(&response, &state).and_then(|admitted| {
                if !admitted {
                    return Ok(());
                }
                progress
                    .as_deref_mut()
                    .ok_or_else(|| "Advance progress presentation is not installed".to_owned())?
                    .report_stage(&state, *request_id, *resolve_tick, *stage, time.elapsed())
            });
            if let Err(error) = result {
                state.disconnect(error);
                break;
            }
            continue;
        }
        if let Err(error) = apply_response(response, &mut state, &mut refresh, &mut reset) {
            state.disconnect(error);
            break;
        }
        if state.phase == SessionPhase::Closed {
            break;
        }
    }
}

pub(crate) fn response_scope(response: &RuntimeSessionResponse) -> &RuntimeSessionScope {
    match response {
        RuntimeSessionResponse::Hello { scope, .. }
        | RuntimeSessionResponse::Switching { scope, .. }
        | RuntimeSessionResponse::Ready { scope, .. }
        | RuntimeSessionResponse::AdvanceProgress { scope, .. }
        | RuntimeSessionResponse::Committed { scope, .. }
        | RuntimeSessionResponse::Continued { scope, .. }
        | RuntimeSessionResponse::ArchiveProgress { scope, .. }
        | RuntimeSessionResponse::Error { scope, .. }
        | RuntimeSessionResponse::Stopped { scope, .. }
        | RuntimeSessionResponse::OrganizerPreview { scope, .. }
        | RuntimeSessionResponse::OrganizerAccepted { scope, .. }
        | RuntimeSessionResponse::OrganizerWithdrawn { scope, .. }
        | RuntimeSessionResponse::OrganizerStatus { scope, .. } => scope,
    }
}

pub(crate) fn admits_response_scope(
    response: &RuntimeSessionResponse,
    state: &ObserverSession,
) -> Result<bool, String> {
    let scope = response_scope(response);
    if let Some(current) = state.runtime_scope() {
        if scope.epoch < current.epoch && !matches!(response, RuntimeSessionResponse::Hello { .. })
        {
            log::debug!("Discarded an earlier runtime lifecycle response");
            return Ok(false);
        }
        if !matches!(response, RuntimeSessionResponse::Switching { .. }) && scope != current {
            return Err("Runtime response lifecycle identity mismatch".into());
        }
    } else if !matches!(response, RuntimeSessionResponse::Hello { .. }) {
        return Err("Runtime did not begin with Hello".into());
    }
    Ok(true)
}

pub(crate) struct CampaignAdmission {
    request_id: u64,
    foundation_digest: String,
    tail: RuntimeSessionTail,
    organizer: bool,
    duration: CampaignDuration,
    continued: bool,
    seed: i64,
}

pub(crate) fn admit_campaign(
    state: &mut ObserverSession,
    refresh: &mut DossierRefresh,
    reset: &mut CampaignReset,
    admission: CampaignAdmission,
) -> Result<(), String> {
    let CampaignAdmission {
        request_id,
        foundation_digest,
        tail,
        organizer,
        duration,
        continued,
        seed,
    } = admission;
    if !duration.horizon(continued).contains(tail.resolve_tick)
        || (continued && duration.final_period().is_none())
    {
        return Err("Runtime supplied an invalid campaign duration".into());
    }
    state.admitted(request_id, foundation_digest, tail)?;
    state.duration = Some(duration);
    state.seed = Some(seed);
    state.continuation = Continuation::recorded(continued);
    state.organizer_enabled = organizer;
    state.set_organizer_control_pending(organizer);
    if organizer {
        state.set_perspective(Perspective::PlayerKnowledge);
        if let Some(selected) = &mut reset.selected {
            selected.stand_in(Some(read::wayne()));
        }
        reset.organizer()?.admitted(*state.campaign.as_uuid());
        reset.show(Place::ORGANIZER);
    }
    if let Some(audit) = &mut reset.qualification {
        audit.reopened_ready(state, request_id)?;
    }
    refresh.bump();
    // The next launch reopens what the player started, never the first launch's placeholder.
    if let Some(preference) = reset
        .preference
        .as_ref()
        .filter(|_| !state.is_placeholder())
    {
        if let Err(error) = crate::campaign_browser::write_preference(
            &preference.0,
            state.campaign,
            state.generation,
        ) {
            log::warn!(
                "Campaign opened, but its continuation preference could not be saved: {error}"
            );
        }
    }
    Ok(())
}

pub(crate) fn refuse_runtime_request(
    state: &mut ObserverSession,
    reset: &mut CampaignReset,
    request_id: Option<u64>,
    code: RuntimeSessionErrorCode,
    tail: Option<&RuntimeSessionTail>,
) -> Result<(), String> {
    let complete = code == RuntimeSessionErrorCode::HorizonComplete
        && state
            .horizon()
            .is_some_and(|duration| duration.complete(state.durable_tick))
        && tail.is_some_and(|tail| {
            tail.resolve_tick == state.durable_tick
                && tail.tick_content_hash == state.content_hash
                && tail.world_hash == state.world_hash
        });
    log::warn!("Runtime campaign request was refused: {code}");
    let organizer_refused = reset.organizer.as_mut().is_some_and(|organizer| {
        organizer.refused(
            request_id,
            format!(
                "Runtime refused the organizer request: {code}. Refresh or reopen to reconcile."
            ),
            state,
        )
    });
    if let (Some(audit), Some(request_id)) = (
        reset
            .qualification
            .as_deref_mut()
            .filter(|_| organizer_refused),
        request_id,
    ) {
        audit.refused(state, request_id);
    }
    if !organizer_refused && !state.refuse_request(request_id, code) {
        return Err("Runtime refusal did not match an outstanding request".into());
    }
    if complete {
        state.complete();
    }
    Ok(())
}

pub(crate) fn apply_archive_progress(
    state: &mut ObserverSession,
    refresh: &mut DossierRefresh,
    durable_tick: u64,
    verified_tick: u64,
) -> Result<(), String> {
    if state.foundation_digest.is_none()
        || durable_tick != state.durable_tick
        || verified_tick > durable_tick
        || verified_tick < state.archive_verified_tick
    {
        return Err("Archive progress did not match the acknowledged campaign tail".into());
    }
    if state.archive_verified_tick != verified_tick {
        state.archive_verified_tick = verified_tick;
    }
    refresh.bump();
    Ok(())
}

pub(crate) fn apply_response(
    response: RuntimeSessionResponse,
    state: &mut ObserverSession,
    refresh: &mut DossierRefresh,
    reset: &mut CampaignReset,
) -> Result<(), String> {
    if !admits_response_scope(&response, state)? {
        return Ok(());
    }
    match response {
        RuntimeSessionResponse::Hello {
            protocol_version,
            scope,
        } => {
            if protocol_version != RUNTIME_SESSION_PROTOCOL_VERSION {
                return Err("Runtime protocol version mismatch".into());
            }
            state.hello(scope)?;
        }
        RuntimeSessionResponse::Switching {
            request_id,
            previous_scope,
            scope,
        } => reset.switching(state, refresh, request_id, &previous_scope, scope)?,
        RuntimeSessionResponse::Ready {
            request_id,
            foundation_digest,
            tail,
            duration,
            continued,
            organizer,
            seed,
            ..
        } => {
            let admission = CampaignAdmission {
                request_id,
                foundation_digest,
                tail,
                organizer,
                duration,
                continued,
                seed,
            };
            admit_campaign(state, refresh, reset, admission)?;
        }
        RuntimeSessionResponse::Continued {
            request_id, tail, ..
        } => apply_continued_response(state, refresh, reset, request_id, &tail)?,
        RuntimeSessionResponse::AdvanceProgress { .. } => {
            return Err("Advance progress must use its readonly presentation admission".into());
        }
        RuntimeSessionResponse::Committed {
            request_id, tail, ..
        } => {
            apply_committed_response(state, refresh, reset, request_id, tail)?;
        }
        RuntimeSessionResponse::OrganizerStatus {
            request_id,
            snapshot,
            ..
        } => {
            reset.organizer_status(state, request_id, *snapshot)?;
        }
        RuntimeSessionResponse::OrganizerPreview {
            request_id,
            preview,
            ..
        } => {
            reset.organizer()?.previewed(request_id, preview, state)?;
        }
        RuntimeSessionResponse::OrganizerAccepted {
            request_id,
            commitment,
            ..
        } => reset.organizer_accepted(state, request_id, commitment)?,
        RuntimeSessionResponse::OrganizerWithdrawn {
            request_id,
            commitment,
            ..
        } => reset.organizer_withdrawn(state, request_id, &commitment)?,
        RuntimeSessionResponse::ArchiveProgress {
            durable_tick,
            verified_tick,
            ..
        } => {
            apply_archive_progress(state, refresh, durable_tick, verified_tick)?;
            if let Some(audit) = reset.qualification.as_deref_mut() {
                audit.advance_archive_progress(state)?;
            }
        }
        RuntimeSessionResponse::Error {
            request_id,
            code,
            tail,
            ..
        } => {
            refuse_runtime_request(state, reset, request_id, code, tail.as_ref())?;
        }
        RuntimeSessionResponse::Stopped { request_id, .. } => {
            if !state.stopped(request_id) {
                return Err("Unexpected shutdown acknowledgement; reopen the campaign.".into());
            }
        }
    }
    Ok(())
}

/// The runtime recorded the choice to keep playing at the verdict period (ADR370): play runs on,
/// and an organizer campaign refetches its status for the next period.
fn apply_continued_response(
    state: &mut ObserverSession,
    refresh: &mut DossierRefresh,
    reset: &mut CampaignReset,
    request_id: u64,
    tail: &RuntimeSessionTail,
) -> Result<(), String> {
    if tail.tick_content_hash != state.content_hash
        || tail.world_hash != state.world_hash
        || !state.kept_playing(request_id, tail.resolve_tick)
    {
        return Err("Keep playing did not match the verdict period; reopen the campaign.".into());
    }
    if state.organizer_enabled {
        reset.organizer()?.require_status(state);
    }
    refresh.bump();
    Ok(())
}

pub(crate) fn apply_committed_response(
    state: &mut ObserverSession,
    refresh: &mut DossierRefresh,
    reset: &mut CampaignReset,
    request_id: u64,
    tail: RuntimeSessionTail,
) -> Result<(), String> {
    if !state.acknowledge(request_id, tail.resolve_tick, tail.tick_content_hash) {
        return Err("Unexpected committed acknowledgement; reopen the campaign.".into());
    }
    state.world_hash = tail.world_hash;
    if let Some(audit) = reset.qualification.as_deref_mut() {
        audit.advance_committed(state, request_id)?;
    }
    if state.organizer_enabled {
        state.set_organizer_control_pending(true);
        reset.organizer()?.committed();
    }
    refresh.bump();
    Ok(())
}

#[derive(SystemParam)]
pub(crate) struct CommandContext<'w> {
    qualification: Option<ResMut<'w, NativeAudit>>,
    position: Navigation<'w>,
    state: ResMut<'w, ObserverSession>,
    ui: ResMut<'w, ObserverUiState>,
    pipe: Option<Res<'w, RuntimePipe>>,
    frame: Res<'w, ObserverFrame>,
    refresh: ResMut<'w, DossierRefresh>,
    audio: ResMut<'w, ObserverAudioSettings>,
    feedback: ResMut<'w, ObserverFeedback>,
    time: Res<'w, Time>,
    navigate: MessageWriter<'w, Navigate>,
    selected: Option<Res<'w, Selection>>,
    dice: Option<ResMut<'w, NextDice>>,
}

impl CommandContext<'_> {
    /// The state of the selected county.
    fn selected_state(&self) -> Option<UsState> {
        UsState::of_county(self.selected.as_ref()?.county()?.as_str())
    }
}

pub(crate) fn handle_commands(
    mut commands: MessageReader<ObserverCommand>,
    mut context: CommandContext,
    mut interlock: Option<ResMut<PlayInterlock>>,
    mut qualification: Option<ResMut<HandlerReceipt>>,
    mut navigation: Option<ResMut<NavigationHistory>>,
    mut organizer: Option<ResMut<OrganizerClient>>,
) {
    // The reducer applies an intent after this system, so the commands of one frame follow
    // the place in this value.
    let mut reach = Reach::from(&context.position);
    for (command, message_id) in commands.read_with_id() {
        let command = *command;
        if matches!(context.position.screen(), Screen::Warning | Screen::Intro) {
            if command != ObserverCommand::Quit {
                if let Some(receipt) = qualification.as_deref_mut() {
                    receipt.observer_finished(
                        message_id,
                        false,
                        context.state.pending_advance_request(),
                        &context.state,
                    );
                }
                continue;
            }
        } else if context.position.comparing() || context.position.touring() {
            if let Some(receipt) = qualification.as_deref_mut() {
                receipt.observer_finished(
                    message_id,
                    false,
                    context.state.pending_advance_request(),
                    &context.state,
                );
            }
            continue;
        }
        if let ControlAvailability::Disabled(reason) =
            observer_controls::availability(command, &context.state, context.position.god_mode())
        {
            if let Some(receipt) = qualification.as_deref_mut() {
                receipt.observer_finished(
                    message_id,
                    false,
                    context.state.pending_advance_request(),
                    &context.state,
                );
            }
            let now = context.time.elapsed_secs_f64();
            context.feedback.reject(reason, now);
            continue;
        }
        if command == ObserverCommand::TogglePlay
            && interlock.as_deref_mut().is_some_and(|lock| {
                !lock.allows_toggle(
                    message_id.id,
                    &context.state,
                    context.qualification.as_deref(),
                )
            })
        {
            if let Some(receipt) = qualification.as_deref_mut() {
                receipt.observer_finished(
                    message_id,
                    false,
                    context.state.pending_advance_request(),
                    &context.state,
                );
            }
            continue;
        }
        context.feedback.message = None;
        let before = context.state.pending_advance_request();
        if matches!(
            command,
            ObserverCommand::PreviousPeriod | ObserverCommand::NextPeriod | ObserverCommand::Live
        ) {
            if let Some(organizer) = organizer.as_deref_mut() {
                // A change of period closes a review the organizer has open.
                organizer.navigation_context_changed(&mut reach);
            }
        }
        apply_command(command, &mut context, &mut reach);
        reach.ask(&mut context.navigate);
        if matches!(
            command,
            ObserverCommand::PreviousPeriod
                | ObserverCommand::NextPeriod
                | ObserverCommand::Live
                | ObserverCommand::Archive
                | ObserverCommand::History
                | ObserverCommand::Disclosure(_)
                | ObserverCommand::Evidence
                | ObserverCommand::EconomicDetails
                | ObserverCommand::OpenState(_)
                | ObserverCommand::OpenSelectedState
                | ObserverCommand::WholeCountry
        ) {
            if let Some(navigation) = navigation.as_deref_mut() {
                navigation.accepted();
            }
        }
        if command == ObserverCommand::TogglePlay {
            if let Some(lock) = interlock.as_deref_mut() {
                lock.toggle_handled(message_id.id, &context.state);
            }
        }
        if let Some(receipt) = qualification.as_deref_mut() {
            receipt.observer_finished(message_id, true, before, &context.state);
        }
    }
}

pub(crate) fn apply_command(
    command: ObserverCommand,
    context: &mut CommandContext,
    reach: &mut Reach,
) {
    let CommandContext {
        qualification,
        state,
        ui,
        pipe,
        refresh,
        feedback,
        time,
        position,
        navigate,
        ..
    } = context;
    match command {
        ObserverCommand::ObserverCampaigns => {
            // Leaving the game closes its popover with it.
            navigate.write(Navigate::ObserverCampaigns);
            state.pause_playback();
        }

        ObserverCommand::Quit => {
            state.pause_playback();
            state.quit_requested = true;
            navigate.write(Navigate::Quit);
        }
        ObserverCommand::TogglePlay => {
            if state.playing {
                state.pause_playback();
            } else if !state.start_playback() {
                feedback.reject(
                    "Cannot start playback; reopen to reconcile progress.",
                    time.elapsed_secs_f64(),
                );
            }
        }
        ObserverCommand::Step => {
            state.pause_playback();
            if let Some(pipe) = pipe {
                let _ = send_advance(pipe, state, qualification.as_deref_mut());
            } else {
                feedback.reject(
                    "No campaign connection. Reopen the campaign from Menu.",
                    time.elapsed_secs_f64(),
                );
            }
        }
        ObserverCommand::KeepPlaying => {
            state.pause_playback();
            if let Some(pipe) = pipe {
                let _ = send_keep_playing(pipe, state);
            } else {
                feedback.reject(
                    "No campaign connection. Reopen the campaign from Menu.",
                    time.elapsed_secs_f64(),
                );
            }
        }
        ObserverCommand::Speed => {
            state.periods_per_second = match state.periods_per_second {
                1.0 => 2.0,
                2.0 => 5.0,
                _ => 1.0,
            }
        }
        ObserverCommand::Perspective => {
            // The reducer re-keys the session to the other view at its next point.
            navigate.write(Navigate::SwitchPerspective);
            close_popover(navigate, position);
            ui.evidence_open = false;
            refresh.bump();
        }
        ObserverCommand::PreviousPeriod | ObserverCommand::NextPeriod | ObserverCommand::Live => {
            let tick = match command {
                ObserverCommand::PreviousPeriod => state.viewed_tick.saturating_sub(1),
                ObserverCommand::NextPeriod => state.viewed_tick.saturating_add(1),
                _ => state.durable_tick,
            };
            state.inspect_tick(tick);
            refresh.bump();
        }
        ObserverCommand::OpenState(_)
        | ObserverCommand::OpenSelectedState
        | ObserverCommand::WholeCountry => move_map_level(command, context),
        command
            if command == ObserverCommand::ReopenCampaign || campaign_preset(command).is_some() =>
        {
            queue_menu_campaign(command, context);
        }
        _ => apply_presentation_command(command, context, reach),
    }
}

pub(crate) fn queue_menu_campaign(command: ObserverCommand, context: &mut CommandContext) {
    let CommandContext {
        state,
        pipe,
        feedback,
        time,
        position,
        navigate,
        dice,
        ..
    } = context;
    if pipe.is_none() {
        feedback.reject(LAUNCHER_REQUIRED, time.elapsed_secs_f64());
        return;
    }
    state.pause_playback();
    let target = if command == ObserverCommand::ReopenCampaign {
        RuntimeSessionTarget::Open {
            campaign_id: state.campaign.as_uuid().to_string(),
        }
    } else {
        let Some(preset) = campaign_preset(command) else {
            feedback.reject(
                "This command does not select a new campaign.",
                time.elapsed_secs_f64(),
            );
            return;
        };
        RuntimeSessionTarget::New {
            campaign_id: Uuid::new_v4().to_string(),
            preset,
            seed: game_dice::for_new_game(preset, dice.as_deref()),
        }
    };
    let founds = matches!(target, RuntimeSessionTarget::New { seed: Some(_), .. });
    if let Err(error) = state.queue_campaign(target) {
        state.fail(error);
        return;
    }
    // A typed number is for one game. The one after it picks its own again.
    if let Some(dice) = dice.as_mut().filter(|_| founds) {
        dice.clear();
    }
    if position.screen() == Screen::Title {
        // `Launch` is a state of the title alone. A reopen queued in a game, which only the
        // control protocol can make, sends no intent.
        navigate.write(Navigate::BeginLaunch);
    }
}

pub(crate) fn campaign_preset(command: ObserverCommand) -> Option<RuntimeSessionPreset> {
    Some(match command {
        ObserverCommand::NewNationalCampaign => RuntimeSessionPreset::NationalWorld,
        ObserverCommand::NewNationalEconomyCampaign => RuntimeSessionPreset::NationalEconomy,
        ObserverCommand::NewCampaign => RuntimeSessionPreset::Standard,
        ObserverCommand::NewOrganizerCampaign => RuntimeSessionPreset::OrganizeInWayne,
        ObserverCommand::NewStatewideMaintenanceBaselineCampaign => {
            RuntimeSessionPreset::StatewideMaintenanceBaseline
        }
        ObserverCommand::NewStatewideMaintenanceLaborShortageCampaign => {
            RuntimeSessionPreset::StatewideMaintenanceLaborShortage
        }
        ObserverCommand::NewStatewideMaintenancePartsShortageCampaign => {
            RuntimeSessionPreset::StatewideMaintenancePartsShortage
        }
        ObserverCommand::NewStatewideMaintenanceBothCampaign => {
            RuntimeSessionPreset::StatewideMaintenanceBoth
        }
        ObserverCommand::NewStatewideBaselineCampaign => RuntimeSessionPreset::StatewideBaseline,
        ObserverCommand::NewStatewideFreightConstraintCampaign => {
            RuntimeSessionPreset::StatewideFreightConstraint
        }
        ObserverCommand::NewStatewidePackagingShortageCampaign => {
            RuntimeSessionPreset::StatewidePackagingShortage
        }
        ObserverCommand::NewStatewideBothCampaign => RuntimeSessionPreset::StatewideBoth,

        ObserverCommand::NewSharedFreightAmpleCampaign => RuntimeSessionPreset::SharedFreightAmple,
        ObserverCommand::NewSharedFreightConstrainedCampaign => {
            RuntimeSessionPreset::SharedFreightConstrained
        }
        ObserverCommand::NewDelayedCampaign => RuntimeSessionPreset::Delayed,
        _ => return None,
    })
}

fn show_road_layer(ui: &mut ObserverUiState, layer: RoadLayer) {
    ui.road_layer = layer;
    if ui.lens == MapLens::Money {
        ui.lens = MapLens::Relationships;
    }
}

/// Opens a state on the map, or closes the one that is open.
fn move_map_level(command: ObserverCommand, context: &mut CommandContext) {
    let intent = match command {
        ObserverCommand::OpenState(state) => Some(Navigate::OpenState(state)),
        ObserverCommand::OpenSelectedState => context.selected_state().map(Navigate::OpenState),
        // The whole country already shows when no state is open.
        _ => context.position.open_state().map(|_| Navigate::CloseState),
    };
    if let Some(intent) = intent {
        context.navigate.write(intent);
    }
}

/// Closes the popover where one can be open. Elsewhere no popover exists, so nothing is sent.
fn close_popover(navigate: &mut MessageWriter<Navigate>, position: &Navigation) {
    if position.world_live() {
        navigate.write(Navigate::ClosePopover);
    }
}

fn toggle_history(
    state: &mut ObserverSession,
    reach: &mut Reach,
    navigate: &mut MessageWriter<Navigate>,
    position: &Navigation,
) {
    if reach.shows_history() {
        reach.close_history();
    } else {
        // History takes the place of the rail that shows, in any workspace.
        reach.open_history();
        close_popover(navigate, position);
        state.pause_playback();
    }
}

/// A title with a loaded game continues to it; a game opens or closes its pause menu.
/// Opening the pause menu closes the popover with no intent.
fn toggle_menu(navigate: &mut MessageWriter<Navigate>, position: &Navigation) {
    navigate.write(if position.screen() == Screen::Title {
        Navigate::ContinueGame
    } else {
        Navigate::TogglePause
    });
}

/// The lens a command with no metric chooses; the level geography for any other command.
fn plain_lens(command: ObserverCommand) -> MapLens {
    match command {
        ObserverCommand::Money => MapLens::Money,
        ObserverCommand::Readiness => MapLens::Readiness,
        ObserverCommand::Soil => MapLens::Soil,
        _ => MapLens::Relationships,
    }
}

pub(crate) fn apply_presentation_command(
    command: ObserverCommand,
    context: &mut CommandContext,
    reach: &mut Reach,
) {
    let CommandContext {
        state,
        ui,
        frame,
        audio,
        position,
        navigate,
        ..
    } = context;
    match command {
        ObserverCommand::Money
        | ObserverCommand::Relationships
        | ObserverCommand::Readiness
        | ObserverCommand::Soil => {
            ui.lens = plain_lens(command);
            close_popover(navigate, position);
        }
        ObserverCommand::NetworkSector(sector) => {
            ui.network_sector = sector;
            show_road_layer(ui, RoadLayer::EconomyNetwork);
            close_popover(navigate, position);
        }
        ObserverCommand::RoadLayer(layer) => {
            show_road_layer(ui, layer);
            close_popover(navigate, position);
        }
        ObserverCommand::EconomicDetails => ui.economic_details_open = !ui.economic_details_open,
        ObserverCommand::Workforce(metric) => {
            ui.lens = MapLens::Workforce(metric);
            close_popover(navigate, position);
        }
        ObserverCommand::Lens(metric) => {
            ui.economic_details_open = true;
            ui.lens = MapLens::Qcew(metric);
            close_popover(navigate, position);
        }
        ObserverCommand::MaterialLens(kind) => {
            ui.economic_details_open = true;
            let good = match &ui.lens {
                MapLens::Material { good, .. } => good.clone(),
                _ => None,
            };
            ui.lens = MapLens::Material { kind, good };
            ui.lens
                .reconcile(frame.for_session(state), ScopeTransition::Unchanged);
            close_popover(navigate, position);
        }
        ObserverCommand::CycleGood(backwards) => {
            let direction = if backwards {
                CycleDirection::Backward
            } else {
                CycleDirection::Forward
            };
            ui.lens.cycle_good(frame.for_session(state), direction);
        }
        ObserverCommand::Archive => {
            // The dossier is a rail of the map: the command does nothing in another workspace.
            if reach.shows_dossier() {
                reach.close_dossier();
            } else {
                reach.open_dossier();
            }
        }
        ObserverCommand::Menu => {
            // The command gate has dropped every command on the warning, the intro and the
            // comparison page, so the menu covers the world exactly when the world is not live.
            if !position.world_live() && !crate::observer_title::can_continue(state) {
                return;
            }
            toggle_menu(navigate, position);
            state.pause_playback();
        }
        ObserverCommand::UiScale => ui.larger_interface = !ui.larger_interface,
        ObserverCommand::ReducedMotion => ui.reduced_motion = !ui.reduced_motion,
        ObserverCommand::MusicVolume => {
            audio.music_volume = if audio.music_volume < 1.0 {
                (audio.music_volume + 0.25).min(1.0)
            } else {
                0.0
            }
        }
        ObserverCommand::EffectsVolume => {
            audio.effects_volume = if audio.effects_volume < 0.2 {
                0.4
            } else if audio.effects_volume < 0.6 {
                0.75
            } else {
                0.0
            }
        }
        ObserverCommand::MusicTrack => audio.next_track(),
        ObserverCommand::History => toggle_history(state, reach, navigate, position),
        ObserverCommand::StopOnDelivery => ui.stop_on_delivery = !ui.stop_on_delivery,
        ObserverCommand::Disclosure(disclosure) => {
            navigate.write(Navigate::TogglePopover(disclosure));
        }
        ObserverCommand::Evidence => ui.evidence_open = !ui.evidence_open,
        // The plugin of each workspace reads the same messages and opens it; the shell's
        // own state does not change.
        ObserverCommand::Classes
        | ObserverCommand::Circulation
        | ObserverCommand::Market
        | ObserverCommand::CountyWeb => {}
        _ => unreachable!("transport commands are applied before presentation dispatch"),
    }
}

/// Where a request may find its frame saved. A qualified run audits the evidence itself, which a saved view does not
/// hold.
fn views_for(requested: &ObservationContext, qualified: bool) -> Option<SavedViews> {
    (!qualified && requested.perspective == Perspective::FullObserver)
        .then(SavedViews::of_player)
        .flatten()
}

/// Whether the running game saves the full view of a period soon. It saves one for each period it closes, so a game that
/// has just begun has none to wait for.
pub(crate) const fn view_is_coming(period: u64, durable: u64) -> bool {
    period > 0 && period == durable
}

/// What a view that is not there yet has before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outlook {
    Coming,
    NotComing,
    Lost,
}

impl Outlook {
    /// `was_kept` says whether anybody was seen making the view since the wait began, and `unkept` how long nobody was.
    fn of(coming: bool, was_kept: bool, unkept: Duration, waited: Duration) -> Self {
        let gap = if was_kept {
            SAVED_VIEW_KEEPER_GAP
        } else {
            SAVED_VIEW_KEEPER_START
        };
        if coming && unkept < gap && waited < SAVED_VIEW_PATIENCE {
            Self::Coming
        } else if coming && unkept >= gap && was_kept {
            Self::Lost
        } else {
            Self::NotComing
        }
    }
}

/// What came of waiting for something that is saved with a full view.
enum Awaited<T> {
    Saved(Box<T>),
    /// None is on its way, so the save has to be read.
    NotComing,
    /// One was on its way, and whoever was making it has stopped.
    Lost,
}

/// What `read` finds saved of a period of `campaign`. The newest period's is on its way while the game that is running
/// saves one for each period it closes, and waiting for it spares this process the books of the whole country.
async fn awaited<T>(
    views: &SavedViews,
    campaign: CampaignId,
    coming: bool,
    read: impl Fn() -> Result<Option<T>, ObserverEconomyError>,
) -> Awaited<T> {
    let started = Instant::now();
    let mut asked = None;
    let mut last_kept = started;
    let mut was_kept = false;
    loop {
        // Asked first: a view saved just before its keeper stopped still counts.
        if views.is_kept() || views.is_made(campaign) {
            last_kept = Instant::now();
            was_kept = true;
        }
        let outlook = Outlook::of(coming, was_kept, last_kept.elapsed(), started.elapsed());
        match read() {
            Ok(Some(saved)) => return Awaited::Saved(Box::new(saved)),
            Ok(None) => match outlook {
                Outlook::Coming => asked = asked.or_else(|| views.want(campaign)),
                Outlook::Lost => return Awaited::Lost,
                Outlook::NotComing => return Awaited::NotComing,
            },
            Err(error) => {
                bevy::log::warn!(reason = %error, "saved full view refused; reading the save itself");
                return Awaited::NotComing;
            }
        }
        thread::sleep(SAVED_VIEW_POLL);
        // A reading that the player has moved on from is dropped here.
        tasks::futures_lite::future::yield_now().await;
    }
}

/// What was saved beside the full view of a closed period, for a reader that opens a page of it in either view. Where
/// the period's view is `coming`, it waits for it as the full view does.
pub(crate) fn saved_readings(
    reader: &ObserverEconomyReader,
    (campaign, period): (CampaignId, u64),
    coming: bool,
) -> Option<SavedReadings> {
    let views = SavedViews::of_player()?;
    let read = || reader.saved_readings(&views, campaign, period);
    match tasks::block_on(awaited(&views, campaign, coming, read)) {
        Awaited::Saved(readings) => Some(*readings),
        Awaited::NotComing | Awaited::Lost => None,
    }
}

async fn read_saved_frame(
    reader: &Result<ObserverEconomyReader, ObserverEconomyError>,
    views: Option<SavedViews>,
    requested: &ObservationContext,
    coming: bool,
    game_behind: bool,
) -> Option<ObservationRead> {
    let started = Instant::now();
    let (reader, views) = (reader.as_ref().ok()?, views?);
    let read = || reader.saved_view(&views, requested.campaign, requested.tick);
    let view = match awaited(&views, requested.campaign, coming, read).await {
        Awaited::Saved(view) => view,
        Awaited::Lost if game_behind => {
            return Some(ObservationRead {
                result: Ok(ObservationOutput::ViewLost),
                cursor: ReadCursor::KnownPreview,
            })
        }
        // A game that is only watched has no other view to go back to.
        Awaited::NotComing | Awaited::Lost => return None,
    };
    let presentation_read_elapsed_ns = qualification::elapsed(started).ok()?;
    bevy::log::info!(target: "babylon_client::timing",
        stage = "saved_full_view_read",
        campaign = %requested.campaign.as_uuid(),
        tick = requested.tick,
        generation = requested.generation,
        elapsed_us = started.elapsed().as_micros(),
        "observer read completed");
    Some(ObservationRead {
        result: Ok(ObservationOutput::Frame {
            prepared: Box::new(PreparedObservation {
                snapshot: view.snapshot,
                evidence: Ok(view.evidence),
            }),
            source: FrameSource::Ordinary {
                presentation_read_elapsed_ns,
            },
        }),
        cursor: ReadCursor::Saved(Box::new(view.readings)),
    })
}

fn read_frame(
    reader: Result<ObserverEconomyReader, ObserverEconomyError>,
    audit_work: Option<Work>,
    requested: ObservationContext,
    cursor: ReadCursor,
) -> ObservationRead {
    let known_preview = matches!(cursor, ReadCursor::KnownPreview);
    let mut cursor = cursor.into_material();
    let started = Instant::now();
    let resumed_after = cursor.as_ref().map(ObserverMaterialCursor::completed_tick);
    let result = (|| {
        let reader = reader.map_err(|error| error.to_string())?;
        if let Some(work) = audit_work {
            let (prepared, candidate) = work.read(reader, &requested, &mut cursor)?;
            return Ok(ObservationOutput::Frame {
                prepared: Box::new(prepared),
                source: FrameSource::Qualified(Box::new(candidate)),
            });
        }
        // A known-only refresh has no material cursor. Preserve the private
        // authenticated cursor for the next qualification boundary.
        let snapshot = if known_preview {
            reader.snapshot(requested.campaign, requested.tick)
        } else {
            reader.snapshot_with_cursor(requested.campaign, requested.tick, &mut cursor)
        };
        let presentation_read_elapsed_ns = qualification::elapsed(started)?;
        snapshot
            .map(PreparedObservation::new)
            .map(|prepared| ObservationOutput::Frame {
                prepared: Box::new(prepared),
                source: FrameSource::Ordinary {
                    presentation_read_elapsed_ns,
                },
            })
            .map_err(|error| error.to_string())
    })();
    bevy::log::info!(target: "babylon_client::timing",
        stage = "authenticated_observer_read",
        resumed_after = ?resumed_after,
        campaign = %requested.campaign.as_uuid(),
        tick = requested.tick,
        generation = requested.generation,
        perspective = ?requested.perspective,
        elapsed_us = started.elapsed().as_micros(),
        success = result.is_ok(),
        "observer read completed");
    ObservationRead {
        result,
        cursor: if known_preview {
            ReadCursor::KnownPreview
        } else {
            ReadCursor::Returned(cursor.map(Box::new))
        },
    }
}

fn start_period_proof(
    state: &ObserverSession,
    pending: &mut PendingObservation,
    cache: &mut ObservationCache,
    frame: &ObserverFrame,
    audit: &mut NativeAudit,
) -> bool {
    match audit.take_proof_work(state, frame.for_session(state)) {
        Ok(Some((work, installed))) => {
            let context = state.context();
            let requested = context.clone();
            let reader = cache.reader(
                ObserverVisibility::FullObserver,
                ObserverEconomyReader::from_observer_env,
            );
            let mut cursor = cache.cursor.clone();
            let task = AsyncComputeTaskPool::get().spawn(async move {
                let result = reader
                    .map_err(|e| e.to_string())
                    .and_then(|reader| {
                        work.read_private(reader, &requested, &mut cursor, &installed)
                    })
                    .map(|candidate| ObservationOutput::PeriodProof(Box::new(candidate)));
                ObservationRead {
                    result,
                    cursor: ReadCursor::Returned(cursor.map(Box::new)),
                }
            });
            pending.0 = Some((context, task));
            true
        }
        Ok(None) => false,
        Err(error) => {
            audit.refuse_period_proof("period_proof_private_read_failed");
            bevy::log::error!(reason = %error, "private period proof refused");
            true
        }
    }
}

/// The reader a view may use: all of the books for the full view and for an audit, else only what the player knows.
fn reader_for(
    cache: &mut ObservationCache,
    perspective: Perspective,
    audited: bool,
) -> Result<ObserverEconomyReader, ObserverEconomyError> {
    match (audited, perspective) {
        (true, _) | (_, Perspective::FullObserver) => cache.reader(
            ObserverVisibility::FullObserver,
            ObserverEconomyReader::from_observer_env,
        ),
        (false, Perspective::PlayerKnowledge) => cache.reader(
            ObserverVisibility::KnownPreview,
            ObserverEconomyReader::from_known_env,
        ),
    }
}

pub(crate) fn start_observation(
    mut state: ResMut<ObserverSession>,
    mut pending: ResMut<PendingObservation>,
    mut cache: ResMut<ObservationCache>,
    mut frame: ResMut<ObserverFrame>,
    mut qualification: Option<ResMut<NativeAudit>>,
) {
    if state.quit_requested {
        if let Some(audit) = qualification.as_deref_mut() {
            audit.refuse_period_proof("period_proof_quit");
        }
        // A blocking qualified read retains its owner until collect drains it.
        if qualification.is_none() || pending.0.is_none() {
            pending.0 = None;
            *cache = ObservationCache::default();
        }
        return;
    }
    if qualification
        .as_ref()
        .is_some_and(|audit| !audit.proof_context_current(&state))
    {
        // A conflicting view cannot acquire/rekey a source or replace the old
        // authenticated cursor while its admitted blocking task drains.
        if pending.0.is_none() {
            if let Some(audit) = qualification.as_deref_mut() {
                audit.refuse_period_proof("period_proof_context_changed");
            }
        }
        return;
    }
    let key = ObservationCacheKey::from_session(&state, qualification.as_deref());
    cache.reconcile(key);
    if let Some((context, _)) = &pending.0 {
        if !state.accepts(context) {
            *frame = ObserverFrame::default();
            // A blocking database reconstruction cannot be cancelled at an await
            // point. Drain it before launching another large qualified read.
            // collect_observation discards its stale result without publication.
            if qualification.is_some() {
                return;
            }
            pending.0 = None;
        }
    }
    if pending.0.is_none() && !state.quit_requested {
        if let Some(audit) = qualification.as_deref_mut() {
            if start_period_proof(&state, &mut pending, &mut cache, &frame, audit) {
                return;
            }
        }
    }
    if state.phase != SessionPhase::Loading
        || pending.0.is_some()
        || state.lifecycle_pending()
        || state.foundation_digest.is_none()
        || state.runtime_scope().is_none()
    {
        return;
    }
    let ordinary_close = qualification
        .as_ref()
        .is_some_and(|audit| audit.live_known_close(&state));
    if (!ordinary_close && qualification::awaiting_archive(&state, qualification.is_some()))
        || qualification
            .as_ref()
            .is_some_and(|audit| audit.awaiting_recovery_status())
    {
        return;
    }
    let audit_work = match qualification
        .as_deref_mut()
        .filter(|_| !ordinary_close)
        .map(|audit| audit.begin(&state))
        .transpose()
    {
        Ok(work) => work.flatten(),
        Err(error) => {
            state.fail(error);
            return;
        }
    };
    *frame = ObserverFrame::default();
    let context = state.context();
    let requested = context.clone();
    let qualified = qualification.is_some();
    let reader = reader_for(&mut cache, requested.perspective, audit_work.is_some());
    let cursor = if qualified
        && requested.perspective == Perspective::PlayerKnowledge
        && audit_work.is_none()
    {
        // Leave private history in the cache on known success, failure or stale drain.
        ReadCursor::KnownPreview
    } else {
        ReadCursor::Returned(cache.cursor.take().map(Box::new))
    };
    let views = views_for(&requested, qualified);
    let coming = view_is_coming(requested.tick, state.durable_tick);
    let organizer = state.organizer_enabled;
    let task = AsyncComputeTaskPool::get().spawn(async move {
        match read_saved_frame(&reader, views, &requested, coming, organizer).await {
            Some(read) => read,
            None => read_frame(reader, audit_work, requested, cursor),
        }
    });
    pending.0 = Some((context, task));
}

fn join_period_proof(
    audit: &mut NativeAudit,
    state: &ObserverSession,
    frame: &ObserverFrame,
    cache: &mut ObservationCache,
) {
    if state.quit_requested {
        audit.refuse_period_proof("period_proof_quit");
        return;
    }
    match audit.join_period_proof(state, frame.for_session(state)) {
        Ok(Some(cursor)) => cache.cursor = Some(cursor),
        Ok(None) => {}
        Err(error) => {
            bevy::log::error!(reason = %error, "private period proof publication refused");
        }
    }
}

fn capture_installed_known(
    audit: &mut NativeAudit,
    state: &ObserverSession,
    frame: &ObserverFrame,
    presentation_read_elapsed_ns: u64,
) -> Result<(), String> {
    let snapshot = frame
        .for_session(state)
        .ok_or_else(|| "native installed presentation absent".to_string())?;
    audit.installed_known(state, snapshot, presentation_read_elapsed_ns)
}

pub(crate) const FULL_VIEW_LOST: &str =
    "The full view couldn't be opened. Your game goes on. Press K to try again.";

/// The way back to what the organization knows, for a full view that can't be opened. The game is played from there, so
/// a full view that is lost never stops it.
#[derive(SystemParam)]
pub(crate) struct BackToTheGame<'w> {
    navigate: MessageWriter<'w, Navigate>,
    refresh: ResMut<'w, DossierRefresh>,
    feedback: ResMut<'w, ObserverFeedback>,
    time: Res<'w, Time>,
}

impl BackToTheGame<'_> {
    fn go(&mut self) {
        self.navigate.write(Navigate::SwitchPerspective);
        self.refresh.bump();
        self.feedback
            .tell(FULL_VIEW_LOST, self.time.elapsed_secs_f64());
    }
}

/// Hand an installed frame to the audit of a qualified session. An ordinary one has none.
fn publish_source(
    state: &ObserverSession,
    frame: &ObserverFrame,
    source: FrameSource,
    audit: Option<&mut NativeAudit>,
) -> Result<(), String> {
    match source {
        FrameSource::Qualified(candidate) => audit
            .ok_or_else(|| "native audit publication capability absent".to_string())?
            .commit(state, *candidate)
            .map(drop),
        FrameSource::Ordinary {
            presentation_read_elapsed_ns,
        } => match audit.filter(|audit| audit.live_known_close(state)) {
            Some(audit) => {
                capture_installed_known(audit, state, frame, presentation_read_elapsed_ns)
            }
            None => Ok(()),
        },
    }
}

pub(crate) fn collect_observation(
    mut state: ResMut<ObserverSession>,
    mut pending: ResMut<PendingObservation>,
    mut cache: ResMut<ObservationCache>,
    mut frame: ResMut<ObserverFrame>,
    ui: Res<ObserverUiState>,
    mut back: BackToTheGame,
    mut qualification: Option<ResMut<NativeAudit>>,
) {
    let quitting = state.quit_requested && qualification.is_some();
    if let Some(audit) = qualification.as_deref_mut() {
        join_period_proof(audit, &state, &frame, &mut cache);
    }
    let Some((context, task)) = &mut pending.0 else {
        return;
    };
    let Some(result) = tasks::block_on(bevy::tasks::futures_lite::future::poll_once(task)) else {
        return;
    };
    let context = context.clone();
    pending.0 = None;
    if quitting {
        return;
    }
    if !state.accepts(&context) {
        if let Some(audit) = qualification
            .as_deref_mut()
            .filter(|a| a.proof_reading(&context))
        {
            audit.refuse_period_proof("period_proof_context_changed");
        }
        return;
    }
    match result.result {
        Ok(ObservationOutput::ViewLost) => {
            bevy::log::warn!(
                tick = context.tick,
                "whoever was making the full view has stopped"
            );
            back.go();
        }
        Ok(ObservationOutput::PeriodProof(candidate)) => {
            if let Some(audit) = qualification.as_deref_mut() {
                let cursor = result.cursor.into_material();
                if let Err(error) = audit.proof_read_finished(&state, *candidate, cursor) {
                    audit.refuse_period_proof("period_proof_private_read_failed");
                    bevy::log::error!(reason = %error, "private period proof refused");
                    return;
                }
                join_period_proof(audit, &state, &frame, &mut cache);
            }
        }
        Ok(ObservationOutput::Frame { prepared, source }) => {
            let installed = install_observation(
                &mut state,
                &context,
                *prepared,
                &mut frame,
                ui.stop_on_delivery,
            );
            if installed {
                match publish_source(&state, &frame, source, qualification.as_deref_mut()) {
                    Ok(()) => result.cursor.install(&mut cache),
                    Err(error) => state.fail(error),
                }
            }
        }
        Err(error) => {
            if let Some(audit) = qualification
                .as_deref_mut()
                .filter(|a| a.proof_reading(&context))
            {
                audit.refuse_period_proof("period_proof_private_read_failed");
                bevy::log::error!(reason = %error, "private period proof read refused");
                return;
            }
            // Reader failures leave the previously authenticated cursor intact.
            result.cursor.install(&mut cache);
            bevy::log::error!(target: "babylon_client::timing",
                campaign = %context.campaign.as_uuid(),
                tick = context.tick,
                generation = context.generation,
                perspective = ?context.perspective,
                reason = %error,
                "authenticated observer read refused");
            if qualification.is_none()
                && state.organizer_enabled
                && context.perspective == Perspective::FullObserver
            {
                back.go();
            } else {
                state.fail(error);
            }
        }
    }
}

pub(crate) fn install_observation(
    state: &mut ObserverSession,
    context: &ObservationContext,
    prepared: PreparedObservation,
    frame: &mut ObserverFrame,
    stop_on_delivery: bool,
) -> bool {
    if !state.accepts(context) {
        return false;
    }
    let PreparedObservation { snapshot, evidence } = prepared;
    let visibility = match context.perspective {
        Perspective::FullObserver => ObserverVisibility::FullObserver,
        Perspective::PlayerKnowledge => ObserverVisibility::KnownPreview,
    };
    if snapshot.campaign_id != context.campaign.as_uuid().to_string()
        || snapshot.resolve_tick != context.tick
        || snapshot.visibility != visibility
        || state.foundation_digest.as_deref() != Some(snapshot.foundation_digest.as_str())
        || (context.tick == state.durable_tick && snapshot.tick_content_hash != state.content_hash)
    {
        state.fail(
            "Observation identity mismatch; the last committed campaign was preserved.".into(),
        );
        return false;
    }
    if let Some(production) = &snapshot.production {
        if !production
            .duration
            .horizon(state.continued())
            .contains(snapshot.resolve_tick)
            || state
                .duration
                .is_some_and(|duration| duration != production.duration)
        {
            state.fail("Observation duration differs from the admitted campaign.".into());
            return false;
        }
        state.duration = Some(production.duration);
    }
    if state.installed(context) {
        // Only newly installed, disclosed events from this committed period can
        // interrupt transport. Historical and hidden material cannot pause it.
        if state.playing
            && state.viewed_tick == state.durable_tick
            && snapshot.production.as_ref().is_some_and(|production| {
                production.events.iter().any(|event| {
                    event.period == snapshot.resolve_tick
                        && (event.kind == "freight loss"
                            || (stop_on_delivery && event.kind == "delivery"))
                })
            })
        {
            state.pause_playback();
        }
        *frame = ObserverFrame(Some(snapshot), Some(evidence));
        return true;
    }
    false
}

pub(crate) fn playback(
    time: Res<Time>,
    position: Navigation,
    pipe: Option<Res<RuntimePipe>>,
    mut clock: ResMut<PlaybackClock>,
    mut state: ResMut<ObserverSession>,
    mut qualification: Option<ResMut<NativeAudit>>,
    mut interlock: Option<ResMut<PlayInterlock>>,
) {
    if state.quit_requested {
        return;
    }
    let Some(pipe) = pipe else {
        return;
    };
    let covered = matches!(position.screen(), Screen::Warning | Screen::Intro);
    if covered {
        if state.playing {
            state.pause_playback();
        }
        clock.elapsed = 0.0;
    }
    if !covered && state.playback_due() {
        clock.elapsed += time.delta_secs_f64();
        if clock.elapsed >= state.periods_per_second.recip() {
            clock.elapsed = 0.0;
            if interlock
                .as_ref()
                .is_some_and(|lock| !lock.allows_enqueue(&state))
            {
                state.pause_playback();
                return;
            }
            if let Some(id) = send_advance(&pipe, &mut state, qualification.as_deref_mut()) {
                if let Some(lock) = interlock.as_deref_mut() {
                    if lock.enqueued(&mut state, id) {
                        if let Some(audit) = qualification.as_deref_mut() {
                            if let Err(error) = audit.bounded_play_enqueued(&state, id) {
                                state.fail(error);
                            }
                        }
                    }
                }
            }
        }
    } else {
        clock.elapsed = 0.0;
    }
}

pub(crate) fn send_campaign_switch(
    pipe: Option<Res<RuntimePipe>>,
    mut state: ResMut<ObserverSession>,
    mut qualification: Option<ResMut<NativeAudit>>,
) {
    let Some(pipe) = pipe else {
        return;
    };
    if !state.switch_send_due() {
        return;
    }
    let Some(request) = state.pending_switch_request() else {
        return;
    };
    if let Some(audit) = qualification.as_deref_mut() {
        if let Err(error) = audit.stage_reopen(&state, &request) {
            state.fail(error);
            return;
        }
    }
    match pipe.requests.try_send(request) {
        Ok(()) => state.switch_sent(),
        Err(mpsc::TrySendError::Full(_)) => {}
        Err(mpsc::TrySendError::Disconnected(_)) => {
            state.disconnect(ENGINE_STOPPED.into());
        }
    }
}

pub(crate) fn finish_shutdown(
    pipe: Option<Res<RuntimePipe>>,
    qualification: Option<Res<NativeAudit>>,
    pending: Option<Res<PendingObservation>>,
    mut state: ResMut<ObserverSession>,
    mut shutdown: ResMut<ShutdownProgress>,
    time: Res<Time<Real>>,
    mut exits: MessageWriter<AppExit>,
) {
    if !state.quit_requested || shutdown.exit_sent {
        return;
    }
    if state.playing {
        state.playing = false;
    }
    let started = *shutdown.started_at.get_or_insert(time.elapsed_secs_f64());
    if time.elapsed_secs_f64() - started >= SHUTDOWN_TIMEOUT_SECS {
        state.disconnect(
            "Runtime shutdown timed out; reopen to reconcile committed progress.".into(),
        );
    }
    let draining = qualification.is_some() && pending.is_some_and(|pending| pending.0.is_some());
    if pipe.is_none() || state.runtime_disconnected() || state.phase == SessionPhase::Closed {
        if draining {
            return;
        }
        shutdown.exit_sent = true;
        exits.write(AppExit::Success);
        return;
    }
    if shutdown.stop_sent {
        return;
    }
    let Some(request) = state.pending_stop_request() else {
        return;
    };
    match pipe
        .expect("connection checked above")
        .requests
        .try_send(request)
    {
        Ok(()) => {
            state.stop_sent();
            shutdown.stop_sent = true;
        }
        Err(mpsc::TrySendError::Full(_)) => {}
        Err(mpsc::TrySendError::Disconnected(_)) => {
            state.disconnect("Runtime disconnected during shutdown; reopen to reconcile.".into());
            if !draining {
                shutdown.exit_sent = true;
                exits.write(AppExit::Success);
            }
        }
    }
}

pub struct ObserverIoPlugin;

impl Plugin for ObserverIoPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OperationProgress>()
            .add_systems(
                Update,
                crate::observer_progress::track
                    .after(ObserverSet::Install)
                    .before(ObserverSet::Paint),
            )
            .init_resource::<PendingObservation>()
            .init_resource::<ObservationCache>()
            .init_resource::<PlaybackClock>()
            .init_resource::<ShutdownProgress>()
            .configure_sets(
                Update,
                (
                    ObserverSet::Input,
                    ObserverSet::Receive,
                    ObserverSet::Install,
                    ObserverSet::Paint,
                )
                    .chain(),
            )
            .add_systems(Startup, start_pipe)
            .add_systems(
                Update,
                (
                    receive,
                    handle_commands,
                    send_campaign_switch,
                    finish_shutdown,
                )
                    .chain()
                    .in_set(ObserverSet::Receive),
            )
            .add_systems(
                Update,
                (start_observation, collect_observation, playback)
                    .chain()
                    .in_set(ObserverSet::Install),
            );
    }
}

#[cfg(test)]
mod proof_tests {
    use super::*;
    use std::time::Duration;

    fn completed_failure() -> Task<ObservationRead> {
        let task = AsyncComputeTaskPool::get().spawn(async {
            ObservationRead {
                result: Err("controlled private proof refusal".into()),
                cursor: ReadCursor::Returned(None),
            }
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        while !task.is_finished() {
            assert!(Instant::now() < deadline, "controlled proof task stalled");
            std::thread::yield_now();
        }
        task
    }

    #[test]
    fn only_the_newest_closed_period_has_a_full_view_on_its_way() {
        assert!(
            !view_is_coming(0, 0),
            "nobody saves a view of a game's opening"
        );
        assert!(view_is_coming(3, 3));
        assert!(
            !view_is_coming(2, 3),
            "an older period's is there or never comes"
        );
    }

    #[test]
    fn a_view_whose_maker_stopped_is_lost_and_one_that_nobody_made_is_read() {
        let (second, gap) = (Duration::from_secs(1), SAVED_VIEW_KEEPER_GAP);
        assert_eq!(Outlook::of(true, false, second, second), Outlook::Coming);
        assert_eq!(Outlook::of(true, true, second, second), Outlook::Coming);
        assert_eq!(Outlook::of(true, true, gap, gap), Outlook::Lost);
        assert_eq!(
            Outlook::of(true, false, gap, gap),
            Outlook::Coming,
            "the launcher may be starting one"
        );
        let start = SAVED_VIEW_KEEPER_START;
        assert_eq!(Outlook::of(true, false, start, start), Outlook::NotComing);
        assert_eq!(
            Outlook::of(true, true, second, SAVED_VIEW_PATIENCE),
            Outlook::NotComing
        );
        assert_eq!(Outlook::of(false, true, second, second), Outlook::NotComing);
    }

    /// The game is played from the organization's own view, so a full view that can't be opened leads back there.
    #[test]
    fn a_full_view_that_cannot_be_opened_leads_back_to_the_game() {
        let refused = "the database went away";
        for (refusal, organizer, goes_on) in [
            (None, true, true),
            (Some(refused), true, true),
            (Some(refused), false, false),
        ] {
            let mut session = ObserverSession::new(CampaignId::from_uuid(Uuid::nil()));
            session.ready(3, None);
            session.organizer_enabled = organizer;
            session.key_view(Perspective::FullObserver);
            let context = session.context();
            let read = ObservationRead {
                result: refusal.map_or(Ok(ObservationOutput::ViewLost), |cause: &str| {
                    Err(cause.to_owned())
                }),
                cursor: ReadCursor::KnownPreview,
            };
            let mut app = App::new();
            app.add_plugins(MinimalPlugins);
            let task = AsyncComputeTaskPool::get().spawn(async move { read });
            app.insert_resource(finished(task, context))
                .insert_resource(session)
                .init_resource::<ObservationCache>()
                .init_resource::<ObserverFrame>()
                .init_resource::<ObserverUiState>()
                .add_systems(Update, collect_observation);
            open_way_back(&mut app);
            app.update();
            let session = app.world().resource::<ObserverSession>();
            assert_eq!(session.phase == SessionPhase::Failed, !goes_on);
            let sent = app.world().resource::<Messages<Navigate>>().len();
            assert_eq!(sent, usize::from(goes_on));
            assert_eq!(
                app.world().resource::<ObserverFeedback>().message,
                goes_on.then_some(FULL_VIEW_LOST)
            );
        }
    }

    fn finished(task: Task<ObservationRead>, context: ObservationContext) -> PendingObservation {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !task.is_finished() {
            assert!(Instant::now() < deadline, "a ready task stalled");
            thread::yield_now();
        }
        PendingObservation(Some((context, task)))
    }

    /// What `collect_observation` needs to lead back to the game.
    fn open_way_back(app: &mut App) {
        app.init_resource::<DossierRefresh>()
            .init_resource::<ObserverFeedback>()
            .add_message::<Navigate>();
    }

    #[test]
    fn known_preview_read_disposition_survives_actual_error_and_stale_collection() {
        for stale in [false, true] {
            qualification::with_source_fixture(|audit, mut session, _status| {
                session.key_view(Perspective::PlayerKnowledge);
                let context = session.context();
                let result = read_frame(
                    Err(ObserverEconomyError::MissingDsn),
                    None,
                    context.clone(),
                    ReadCursor::KnownPreview,
                );
                assert!(matches!(result.cursor, ReadCursor::KnownPreview));
                assert!(result.result.is_err());
                if stale {
                    session.generation += 1;
                }
                let key = ObservationCacheKey::from_session(&session, Some(&audit));
                let mut cache = ObservationCache::default();
                cache.reconcile(key.clone());
                let config = "host=127.0.0.1 dbname=babylon user=babylon_observer"
                    .parse()
                    .expect("valid configuration only");
                cache.full_reader = Some(
                    ObserverEconomyReader::connect(&config, ObserverVisibility::FullObserver)
                        .expect("pure target validation; no read is invoked"),
                );
                let mut app = App::new();
                app.add_plugins((
                    MinimalPlugins,
                    crate::test_support::HeadlessVisibilityPlugin,
                ))
                .insert_resource(session)
                .insert_resource(audit)
                .insert_resource(cache)
                .init_resource::<ObserverFrame>()
                .init_resource::<ObserverUiState>()
                .add_systems(Update, (start_observation, collect_observation).chain());
                open_way_back(&mut app);
                let task = AsyncComputeTaskPool::get().spawn(async move { result });
                let deadline = Instant::now() + Duration::from_secs(5);
                while !task.is_finished() {
                    assert!(Instant::now() < deadline, "controlled known read stalled");
                    std::thread::yield_now();
                }
                app.insert_resource(PendingObservation(Some((context, task))));
                app.update();
                assert!(app.world().resource::<PendingObservation>().0.is_none());
                let cache = app.world().resource::<ObservationCache>();
                assert!(cache.key.as_ref() == Some(&key));
                assert_eq!(
                    cache
                        .full_reader
                        .as_ref()
                        .expect("retained actual owner")
                        .visibility(),
                    ObserverVisibility::FullObserver
                );
                assert_eq!(
                    app.world().resource::<ObserverSession>().phase,
                    if stale {
                        SessionPhase::Ready
                    } else {
                        SessionPhase::Failed
                    }
                );
            });
        }
    }

    #[test]
    fn quit_drains_private_task_before_clearing_cache_or_exiting() {
        for archive_first in [false, true] {
            let (directory, mut audit, mut session, frame) =
                qualification::installed_close_fixture();
            if archive_first {
                session.archive_verified_tick = 1;
                audit
                    .advance_archive_progress(&session)
                    .expect("matching Archive");
            }
            audit.request_period_proof(&session, 7).expect("fence");
            let (work, _) = audit
                .take_proof_work(&session, frame.for_session(&session))
                .expect("admitted read")
                .expect("requested work");
            drop(work);
            let context = session.context();
            let key = ObservationCacheKey::from_session(&session, Some(&audit));
            let mut cache = ObservationCache::default();
            cache.reconcile(key.clone());
            let config = "host=127.0.0.1 dbname=babylon user=babylon_observer"
                .parse()
                .expect("valid configuration only");
            cache.full_reader = Some(
                ObserverEconomyReader::connect(&config, ObserverVisibility::FullObserver)
                    .expect("pure target validation"),
            );
            let mut app = App::new();
            app.add_plugins((
                MinimalPlugins,
                crate::test_support::HeadlessVisibilityPlugin,
            ))
            .insert_resource(session)
            .insert_resource(audit)
            .insert_resource(frame)
            .insert_resource(cache)
            .init_resource::<ObserverUiState>()
            .init_resource::<ShutdownProgress>()
            .add_message::<AppExit>()
            .add_systems(
                Update,
                (start_observation, collect_observation, finish_shutdown).chain(),
            );
            open_way_back(&mut app);
            let task = AsyncComputeTaskPool::get().spawn(async {
                bevy::tasks::futures_lite::future::pending::<ObservationRead>().await
            });
            app.insert_resource(PendingObservation(Some((context.clone(), task))));
            app.world_mut()
                .resource_mut::<ObserverSession>()
                .quit_requested = true;
            app.update();
            assert!(
                app.world().resource::<PendingObservation>().0.is_some(),
                "the admitted blocking read must be drained after Quit"
            );
            assert!(!app.world().resource::<ShutdownProgress>().exit_sent);
            assert!(app.world().resource::<ObservationCache>().key == Some(key));
            assert!(app
                .world()
                .resource::<ObservationCache>()
                .full_reader
                .is_some());
            assert_eq!(
                app.world()
                    .resource::<NativeAudit>()
                    .period_proof_outcome(7),
                Some(Err("period_proof_quit"))
            );
            app.world_mut().resource_mut::<PendingObservation>().0 =
                Some((context, completed_failure()));
            app.update();
            assert!(app.world().resource::<PendingObservation>().0.is_none());
            assert!(app.world().resource::<ShutdownProgress>().exit_sent);
            assert!(!directory.0.join("material-1.json").exists());
            assert!(!directory.0.join("advance-1.json").exists());
            app.update();
            assert!(app.world().resource::<ObservationCache>().key.is_none());
        }
    }

    #[test]
    fn private_proof_drain_preserves_frame_context_and_prefix_for_both_archive_orders() {
        use bevy::ecs::system::RunSystemOnce;

        for archive_first in [false, true] {
            for fault in ["private_refusal", "generation", "perspective"] {
                let (directory, mut audit, mut session, frame) =
                    qualification::installed_close_fixture();
                if archive_first {
                    session.archive_verified_tick = 1;
                    audit
                        .advance_archive_progress(&session)
                        .expect("accepted Archive first");
                }
                audit
                    .request_period_proof(&session, 7)
                    .expect("explicit private fence");
                let (work, _) = audit
                    .take_proof_work(&session, frame.for_session(&session))
                    .expect("one admitted private task")
                    .expect("requested work");
                drop(work);
                let context = session.context();
                let old_frame = frame.0.clone();
                let key = ObservationCacheKey::from_session(&session, Some(&audit));
                let mut cache = ObservationCache::default();
                cache.reconcile(key.clone());
                let mut app = App::new();
                app.add_plugins((
                    MinimalPlugins,
                    crate::test_support::HeadlessVisibilityPlugin,
                ))
                .insert_resource(session)
                .insert_resource(audit)
                .insert_resource(frame)
                .insert_resource(cache)
                .init_resource::<ObserverUiState>()
                .init_resource::<DossierRefresh>()
                .add_systems(Update, (start_observation, collect_observation).chain());
                open_way_back(&mut app);
                let task = AsyncComputeTaskPool::get().spawn(async {
                    bevy::tasks::futures_lite::future::pending::<ObservationRead>().await
                });
                app.insert_resource(PendingObservation(Some((context.clone(), task))));
                app.update();
                assert!(app.world().resource::<PendingObservation>().0.is_some());
                assert!(app
                    .world()
                    .resource::<NativeAudit>()
                    .period_proof_outcome(7)
                    .is_none());
                if !archive_first {
                    app.world_mut()
                        .run_system_once(
                            |mut session: ResMut<ObserverSession>,
                             mut refresh: ResMut<DossierRefresh>,
                             mut audit: ResMut<NativeAudit>| {
                                apply_archive_progress(&mut session, &mut refresh, 1, 1)
                                    .expect("later Archive");
                                audit
                                    .advance_archive_progress(&session)
                                    .expect("same original Archive clock");
                            },
                        )
                        .expect("runtime Archive consumer");
                    app.update();
                    assert!(app
                        .world()
                        .resource::<NativeAudit>()
                        .period_proof_outcome(7)
                        .is_none());
                }
                match fault {
                    "generation" => {
                        app.world_mut().resource_mut::<ObserverSession>().generation += 1;
                    }
                    "perspective" => {
                        app.world_mut()
                            .resource_mut::<ObserverSession>()
                            .key_view(Perspective::FullObserver);
                    }
                    "private_refusal" => {}
                    _ => unreachable!(),
                }
                app.world_mut().resource_mut::<PendingObservation>().0 =
                    Some((context, completed_failure()));
                app.update();
                let audit = app.world().resource::<NativeAudit>();
                assert_eq!(
                    audit.period_proof_outcome(7),
                    Some(Err(if fault == "private_refusal" {
                        "period_proof_private_read_failed"
                    } else {
                        "period_proof_context_changed"
                    }))
                );
                assert!(!audit.can_arm_play(app.world().resource::<ObserverSession>()));
                assert_eq!(app.world().resource::<ObserverFrame>().0, old_frame);
                assert!(app.world().resource::<ObservationCache>().key == Some(key));
                assert!(!directory.0.join("material-1.json").exists());
                assert!(!directory.0.join("advance-1.json").exists());
            }
        }
    }
}
