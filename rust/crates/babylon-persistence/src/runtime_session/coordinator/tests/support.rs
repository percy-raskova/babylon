//! Leaf implementation for the parent module; public paths stay on the parent.

use super::mpsc;

use super::{ArchiveControl, BufRead, SessionBackend, Write};

use super::{
    Active, ArchiveDriverEvent, ArchiveEventSink, Coordinator, Duration, InputEvent, Receiver,
    RuntimeSessionErrorCode, RuntimeSessionRequest, RuntimeSessionResponse, RuntimeSessionScope,
    RuntimeSessionTarget, SessionEvent, SessionInput, RUNTIME_SESSION_PROTOCOL_VERSION,
};

use crate::runtime_session::RuntimeSessionTail;

use std::cell::Cell;
use std::ops::Deref;

use std::io::{self, Cursor, Read};

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use super::super::super::RuntimeAdvanceStage;
use crate::archive_driver::ArchiveDriverFailure;
use babylon_kernel::clock::CampaignDuration;
use io::Error;
use io::ErrorKind;
use io::Result as IoResult;
use mpsc::SyncSender;
use serde_json::Value;
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub(in crate::runtime_session::coordinator) struct DriverState {
    pub(super) stopped: AtomicBool,
    exited: AtomicBool,
    pub(super) joined: AtomicBool,
    pub(super) tick: AtomicU64,
    pub(super) refreshes: Mutex<Vec<u64>>,
    pub(super) sink: Mutex<Option<ArchiveEventSink>>,
}

/// Control state shared by one test backend, its driver and the progress writer.
#[derive(Clone, Default)]
pub(in crate::runtime_session::coordinator) struct DriverStateHandle(
    // STYLE-EXCEPTION(EXC-04): the test backend, driver and progress writer share one control state.
    Arc<DriverState>,
);
impl Deref for DriverStateHandle {
    type Target = DriverState;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

pub(in crate::runtime_session::coordinator) struct Driver {
    state: DriverStateHandle,
    finishes_on_stop: bool,
    refresh_full: bool,
    join_fails: bool,
    finishing_checks: Cell<usize>,
}

impl ArchiveControl for Driver {
    fn refresh(&self, request_id: u64) -> Result<(), RuntimeSessionErrorCode> {
        if self.refresh_full {
            return Err(RuntimeSessionErrorCode::StorageBusy);
        }
        self.state
            .refreshes
            .lock()
            .expect("the fixture lock is never poisoned")
            .push(request_id);
        if let Some(sink) = self
            .state
            .sink
            .lock()
            .expect("the fixture lock is never poisoned")
            .as_ref()
        {
            assert!(sink(progress(
                Some(request_id),
                self.state.tick.load(Ordering::SeqCst),
                0
            )));
        }
        Ok(())
    }
    fn stop(&self) {
        self.state.stopped.store(true, Ordering::SeqCst);
    }
    fn finished(&self) -> bool {
        if self.state.exited.load(Ordering::SeqCst) {
            return true;
        }
        if !self.finishes_on_stop || !self.state.stopped.load(Ordering::SeqCst) {
            return false;
        }
        let remaining = self.finishing_checks.get();
        self.finishing_checks.set(remaining.saturating_sub(1));
        remaining == 0
    }
    fn join_finished(&mut self) -> Result<(), RuntimeSessionErrorCode> {
        assert!(
            self.finished(),
            "never join an unfinished synchronous driver"
        );
        self.state.joined.store(true, Ordering::SeqCst);
        if self.join_fails {
            Err(RuntimeSessionErrorCode::ArchiveRefused)
        } else {
            Ok(())
        }
    }
}

pub(in crate::runtime_session::coordinator) struct Backend {
    tick: u64,
    continued: bool,
    fail_commit: bool,
    notify_inside_advance: bool,
    pub(super) state: DriverStateHandle,
}

impl SessionBackend for Backend {
    fn duration(&self) -> CampaignDuration {
        CampaignDuration::Finite { final_period: 16 }
    }
    fn continued(&self) -> bool {
        self.continued
    }
    fn continue_campaign(
        &mut self,
        expected: &RuntimeSessionTail,
    ) -> Result<RuntimeSessionTail, RuntimeSessionErrorCode> {
        if expected != &self.tail() {
            return Err(RuntimeSessionErrorCode::StaleExpectedTail);
        }
        if self.duration().final_period() != Some(self.tick) {
            return Err(RuntimeSessionErrorCode::InvalidRequest);
        }
        self.continued = true;
        Ok(self.tail())
    }
    fn seed(&self) -> i64 {
        482_913
    }
    fn tail(&self) -> RuntimeSessionTail {
        RuntimeSessionTail {
            resolve_tick: self.tick,
            tick_content_hash: (self.tick > 0).then(|| format!("{:064x}", self.tick)),
            world_hash: None,
        }
    }
    fn advance(
        &mut self,
        expected: &RuntimeSessionTail,
        report_stage: &mut dyn FnMut(RuntimeAdvanceStage),
    ) -> Result<RuntimeSessionTail, RuntimeSessionErrorCode> {
        if expected != &self.tail() {
            return Err(RuntimeSessionErrorCode::StaleExpectedTail);
        }
        if !self
            .duration()
            .horizon(self.continued)
            .can_advance(self.tick)
        {
            return Err(RuntimeSessionErrorCode::HorizonComplete);
        }
        for stage in [
            RuntimeAdvanceStage::PreparingCommitments,
            RuntimeAdvanceStage::ResolvingEconomy,
            RuntimeAdvanceStage::PreparingStorage,
            RuntimeAdvanceStage::SavingPeriod,
        ] {
            report_stage(stage);
        }
        if self.fail_commit {
            return Err(RuntimeSessionErrorCode::CommitRefused);
        }
        self.tick += 1;
        self.state.tick.store(self.tick, Ordering::SeqCst);
        if self.notify_inside_advance {
            let guard = self
                .state
                .sink
                .lock()
                .expect("the fixture lock is never poisoned");
            assert!(guard
                .as_ref()
                .expect("the fixture set the optional field before this read")(
                progress(None, self.tick, self.tick)
            ));
        }
        Ok(self.tail())
    }
}

pub(in crate::runtime_session::coordinator) fn backend() -> Backend {
    backend_at(0)
}

/// A backend whose durable tail is `tick`.
pub(in crate::runtime_session::coordinator) fn backend_at(tick: u64) -> Backend {
    Backend {
        tick,
        continued: false,
        fail_commit: false,
        notify_inside_advance: false,
        state: DriverStateHandle::default(),
    }
}

pub(in crate::runtime_session::coordinator) fn driver(state: &DriverStateHandle) -> Driver {
    Driver {
        state: state.clone(),
        finishes_on_stop: true,
        refresh_full: false,
        join_fails: false,
        finishing_checks: Cell::new(0),
    }
}

pub(in crate::runtime_session::coordinator) fn progress(
    request_id: Option<u64>,
    durable_tick: u64,
    verified_tick: u64,
) -> ArchiveDriverEvent {
    ArchiveDriverEvent::Progress {
        request_id,
        durable_tick,
        verified_tick,
    }
}

pub(in crate::runtime_session::coordinator) fn advance() -> RuntimeSessionRequest {
    advance_numbered(2)
}

pub(in crate::runtime_session::coordinator) fn advance_numbered(
    request_id: u64,
) -> RuntimeSessionRequest {
    RuntimeSessionRequest::Advance {
        protocol_version: RUNTIME_SESSION_PROTOCOL_VERSION,
        scope: scope(1, A),
        request_id,
        expected_tail: RuntimeSessionTail {
            resolve_tick: 0,
            tick_content_hash: None,
            world_hash: None,
        },
    }
}

pub(in crate::runtime_session::coordinator) fn stop() -> RuntimeSessionRequest {
    RuntimeSessionRequest::Stop {
        protocol_version: RUNTIME_SESSION_PROTOCOL_VERSION,
        scope: scope(1, A),
        request_id: 8,
    }
}

pub(in crate::runtime_session::coordinator) fn refresh() -> RuntimeSessionRequest {
    RuntimeSessionRequest::RefreshArchive {
        protocol_version: RUNTIME_SESSION_PROTOCOL_VERSION,
        scope: scope(1, A),
        request_id: 3,
    }
}

pub(in crate::runtime_session::coordinator) fn wire(requests: &[RuntimeSessionRequest]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for request in requests {
        serde_json::to_writer(&mut bytes, request)
            .expect("the in-memory writer accepts the JSON bytes");
        bytes.push(b'\n');
    }
    bytes
}

pub(in crate::runtime_session::coordinator) fn wire_responses(
    output: &[u8],
) -> Vec<RuntimeSessionResponse> {
    output
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| {
            serde_json::from_slice(line).expect("the authored bytes match the declared schema")
        })
        .collect()
}

pub(in crate::runtime_session::coordinator) const A: &str = "00000000-0000-0000-0000-000000000001";

pub(in crate::runtime_session::coordinator) const B: &str = "00000000-0000-0000-0000-000000000002";

pub(in crate::runtime_session::coordinator) fn scope(
    epoch: u64,
    campaign: &str,
) -> RuntimeSessionScope {
    RuntimeSessionScope {
        epoch,
        campaign_id: Some(campaign.into()),
    }
}

pub(in crate::runtime_session::coordinator) fn switching(
    previous: RuntimeSessionScope,
    campaign: &str,
    request_id: u64,
) -> RuntimeSessionRequest {
    RuntimeSessionRequest::Switch {
        protocol_version: RUNTIME_SESSION_PROTOCOL_VERSION,
        request_id,
        scope: previous,
        target: RuntimeSessionTarget::Open {
            campaign_id: campaign.into(),
        },
    }
}

pub(in crate::runtime_session::coordinator) fn responses(
    output: &[u8],
) -> Vec<RuntimeSessionResponse> {
    wire_responses(output)
        .into_iter()
        .filter(|row| {
            !matches!(
                row,
                RuntimeSessionResponse::Hello { .. }
                    | RuntimeSessionResponse::Switching { .. }
                    | RuntimeSessionResponse::AdvanceProgress { .. }
            )
        })
        .collect()
}

impl SessionBackend for &mut Backend {
    fn duration(&self) -> CampaignDuration {
        CampaignDuration::Finite { final_period: 16 }
    }
    fn continued(&self) -> bool {
        (**self).continued()
    }
    fn continue_campaign(
        &mut self,
        expected: &RuntimeSessionTail,
    ) -> Result<RuntimeSessionTail, RuntimeSessionErrorCode> {
        (**self).continue_campaign(expected)
    }
    fn seed(&self) -> i64 {
        (**self).seed()
    }
    fn tail(&self) -> RuntimeSessionTail {
        (**self).tail()
    }
    fn advance(
        &mut self,
        expected: &RuntimeSessionTail,
        progress: &mut dyn FnMut(RuntimeAdvanceStage),
    ) -> Result<RuntimeSessionTail, RuntimeSessionErrorCode> {
        (**self).advance(expected, progress)
    }
}

pub(in crate::runtime_session::coordinator) fn active_coordinator<'a, 'b, W: Write>(
    output: &'a mut W,
    backend: &'b mut Backend,
    archive: Driver,
) -> Coordinator<'a, W, &'b mut Backend, Driver> {
    Coordinator {
        output,
        scope: scope(1, A),
        active: Some(Active::new(backend, archive)),
        last_request_id: 1,
    }
}

pub(in crate::runtime_session::coordinator) fn serve_open<I: BufRead + Send + 'static, W: Write>(
    input: I,
    output: &mut W,
    backend: &mut Backend,
    start: impl FnOnce(ArchiveEventSink) -> Result<Driver, RuntimeSessionErrorCode>,
) -> Result<(), RuntimeSessionErrorCode> {
    let input = Cursor::new(wire(&[switching(RuntimeSessionScope::default(), A, 1)])).chain(input);
    let mut backend = Some(backend);
    let mut start = Some(start);
    super::serve(
        input,
        output,
        |_| {
            Ok((
                backend.take().expect("one fixture admission"),
                "digest".into(),
            ))
        },
        |_, sink| start.take().expect("one fixture driver")(sink),
    )
}

pub(in crate::runtime_session::coordinator) fn run(
    input: Vec<u8>,
    backend: &mut Backend,
    output: &mut impl Write,
) -> Result<(), RuntimeSessionErrorCode> {
    let shared = backend.state.clone();
    serve_open(Cursor::new(input), output, backend, move |sink| {
        *shared
            .sink
            .lock()
            .expect("the fixture lock is never poisoned") = Some(sink);
        Ok(driver(&shared))
    })
}

#[test]
pub(in crate::runtime_session::coordinator) fn completion_queued_inside_advance_cannot_precede_committed_acknowledgement(
) {
    let mut backend = backend();
    backend.notify_inside_advance = true;
    let mut output = Vec::new();
    run(
        wire(&[advance(), stop(), advance()]),
        &mut backend,
        &mut output,
    )
    .expect("the fixture run completes");
    let rows = responses(&output);
    assert_eq!(rows.len(), 4);
    assert!(matches!(rows[0], RuntimeSessionResponse::Ready { .. }));
    assert!(matches!(
        rows[1],
        RuntimeSessionResponse::Committed { request_id: 2, .. }
    ));
    assert!(matches!(
        rows[2],
        RuntimeSessionResponse::ArchiveProgress {
            request_id: None,
            durable_tick: 1,
            verified_tick: 1,
            ..
        }
    ));
    assert!(matches!(
        rows[3],
        RuntimeSessionResponse::Stopped { request_id: 8, .. }
    ));
    assert_eq!(backend.tick, 1);
    assert!(
        backend
            .state
            .refreshes
            .lock()
            .expect("the fixture lock is never poisoned")
            .is_empty(),
        "Advance did not invoke a synchronous Archive fallback"
    );
    assert!(backend.state.joined.load(Ordering::SeqCst));
}

#[test]
pub(in crate::runtime_session::coordinator) fn ready_precedes_archive_completion_queued_during_driver_start(
) {
    let mut backend = backend();
    let state = backend.state.clone();
    let mut output = Vec::new();
    serve_open(
        Cursor::new(wire(&[stop()])),
        &mut output,
        &mut backend,
        move |sink| {
            assert!(sink(progress(None, 0, 0)));
            Ok(driver(&state))
        },
    )
    .expect("the fixture call `serve_open` succeeds for the authored inputs");
    let rows = responses(&output);
    assert!(matches!(rows[0], RuntimeSessionResponse::Ready { .. }));
    assert!(matches!(
        rows[1],
        RuntimeSessionResponse::ArchiveProgress {
            durable_tick: 0,
            ..
        }
    ));
    assert_eq!(backend.tick, 0);
}

#[test]
pub(in crate::runtime_session::coordinator) fn explicit_refresh_uses_the_driver_and_preserves_its_request_identity(
) {
    let mut backend = backend();
    let mut output = Vec::new();
    run(wire(&[refresh(), stop()]), &mut backend, &mut output).expect("the fixture run completes");
    assert_eq!(
        *backend
            .state
            .refreshes
            .lock()
            .expect("the fixture lock is never poisoned"),
        [3]
    );
    assert_eq!(backend.tick, 0);
    assert!(responses(&output).iter().any(|row| matches!(
        row,
        RuntimeSessionResponse::ArchiveProgress {
            request_id: Some(3),
            durable_tick: 0,
            ..
        }
    )));
}

#[test]
pub(in crate::runtime_session::coordinator) fn failed_commit_and_duplicate_tail_never_publish_a_second_period(
) {
    for failed in [false, true] {
        let mut backend = backend();
        backend.fail_commit = failed;
        let mut output = Vec::new();
        run(
            wire(&[advance(), advance_numbered(3)]),
            &mut backend,
            &mut output,
        )
        .expect("the fixture run completes");
        let rows = responses(&output);
        assert_eq!(
            rows.iter()
                .filter(|row| matches!(row, RuntimeSessionResponse::Committed { .. }))
                .count(),
            usize::from(!failed)
        );
        assert_eq!(backend.tick, u64::from(!failed));
        assert!(backend
            .state
            .refreshes
            .lock()
            .expect("the fixture lock is never poisoned")
            .is_empty());
        let expected = if failed {
            RuntimeSessionErrorCode::CommitRefused
        } else {
            RuntimeSessionErrorCode::StaleExpectedTail
        };
        assert!(rows.iter().any(
            |row| matches!(row, RuntimeSessionResponse::Error { code, .. } if *code == expected)
        ));
        assert!(
            !rows
                .iter()
                .any(|row| matches!(row, RuntimeSessionResponse::Stopped { .. })),
            "EOF does not manufacture Stop"
        );
    }
}

#[test]
pub(in crate::runtime_session::coordinator) fn malformed_actions_versions_campaigns_and_overlong_frames_cannot_advance(
) {
    assert!(serde_json::from_str::<RuntimeSessionRequest>(r#"{"type":"advance","protocol_version":6,"campaign_id":"campaign","request_id":1,"expected_tail":{"resolve_tick":0,"tick_content_hash":null},"actions":[1]}"#).is_err());
    for (version, campaign, expected) in [
        (1, "campaign", RuntimeSessionErrorCode::UnsupportedVersion),
        (2, "campaign", RuntimeSessionErrorCode::UnsupportedVersion),
        (3, "campaign", RuntimeSessionErrorCode::UnsupportedVersion),
        (4, "campaign", RuntimeSessionErrorCode::UnsupportedVersion),
        (5, "campaign", RuntimeSessionErrorCode::UnsupportedVersion),
        (6, "campaign", RuntimeSessionErrorCode::UnsupportedVersion),
        (7, "campaign", RuntimeSessionErrorCode::UnsupportedVersion),
        (8, "campaign", RuntimeSessionErrorCode::UnsupportedVersion),
        (9, "campaign", RuntimeSessionErrorCode::UnsupportedVersion),
        (10, "campaign", RuntimeSessionErrorCode::UnsupportedVersion),
        (11, "campaign", RuntimeSessionErrorCode::UnsupportedVersion),
        (12, "campaign", RuntimeSessionErrorCode::UnsupportedVersion),
        (13, "campaign", RuntimeSessionErrorCode::UnsupportedVersion),
        (14, "campaign", RuntimeSessionErrorCode::UnsupportedVersion),
        (15, "campaign", RuntimeSessionErrorCode::UnsupportedVersion),
        (16, "campaign", RuntimeSessionErrorCode::UnsupportedVersion),
        (17, "campaign", RuntimeSessionErrorCode::UnsupportedVersion),
        (18, "campaign", RuntimeSessionErrorCode::UnsupportedVersion),
        (
            RUNTIME_SESSION_PROTOCOL_VERSION + 1,
            "campaign",
            RuntimeSessionErrorCode::UnsupportedVersion,
        ),
        (
            RUNTIME_SESSION_PROTOCOL_VERSION,
            "other",
            RuntimeSessionErrorCode::SessionMismatch,
        ),
    ] {
        let mut request = advance();
        if let RuntimeSessionRequest::Advance {
            protocol_version,
            scope,
            ..
        } = &mut request
        {
            *protocol_version = version;
            scope.campaign_id = Some(if campaign == "campaign" {
                A.into()
            } else {
                campaign.into()
            });
        }
        let mut backend = backend();
        let mut output = Vec::new();
        run(wire(&[request]), &mut backend, &mut output).expect("the fixture run completes");
        assert_eq!(backend.tick, 0);
        assert!(
            matches!(responses(&output)[1], RuntimeSessionResponse::Error { code, .. } if code == expected)
        );
    }
    let mut backend = backend();
    let mut output = Vec::new();
    assert_eq!(
        run(
            vec![b' '; super::super::super::RUNTIME_SESSION_MAX_LINE_BYTES + 1],
            &mut backend,
            &mut output
        ),
        Err(RuntimeSessionErrorCode::InvalidRequest)
    );
    assert_eq!(backend.tick, 0);
    assert!(serde_json::from_str::<RuntimeSessionResponse>(r#"{"type":"archive_progress","request_id":0,"campaign_id":"campaign","durable_tick":1,"verified_tick":1}"#).is_err());
}

#[test]
pub(in crate::runtime_session::coordinator) fn old_future_and_invalid_progress_never_relabel_the_current_durable_tail(
) {
    let mut backend = backend();
    backend.tick = 3;
    let archive = driver(&backend.state);
    let mut output = Vec::new();
    {
        let mut coordinator = active_coordinator(&mut output, &mut backend, archive);
        coordinator
            .archive_event(&scope(1, A), &progress(None, 2, 2))
            .expect("the fixture archives the authored event");
        coordinator
            .archive_event(&scope(1, A), &progress(Some(7), 2, 2))
            .expect("the fixture archives the authored event");
        coordinator
            .archive_event(&scope(1, A), &progress(None, 4, 4))
            .expect("the fixture archives the authored event");
        coordinator
            .archive_event(&scope(1, A), &progress(None, 3, 4))
            .expect("the fixture archives the authored event");
        coordinator
            .archive_event(&scope(1, A), &progress(None, 3, 2))
            .expect("the fixture archives the authored event");
        coordinator
            .archive_event(&scope(1, A), &progress(None, 3, 1))
            .expect("the fixture archives the authored event");
        coordinator
            .archive_event(&scope(1, A), &progress(None, 3, 2))
            .expect("the fixture archives the authored event");
    }
    let rows = responses(&output);
    let progresses: Vec<_> = rows
        .iter()
        .filter(|row| matches!(row, RuntimeSessionResponse::ArchiveProgress { .. }))
        .collect();
    assert_eq!(
        progresses.len(),
        2,
        "both genuine equal-P publications remain observable"
    );
    assert!(progresses.iter().all(|row| matches!(
        row,
        RuntimeSessionResponse::ArchiveProgress {
            durable_tick: 3,
            verified_tick: 2,
            ..
        }
    )));
    assert_eq!(
        rows.iter()
            .filter(|row| matches!(
                row,
                RuntimeSessionResponse::Error {
                    code: RuntimeSessionErrorCode::StaleExpectedTail,
                    ..
                }
            ))
            .count(),
        2
    );
    assert_eq!(
        rows.iter()
            .filter(|row| matches!(
                row,
                RuntimeSessionResponse::Error {
                    code: RuntimeSessionErrorCode::ArchiveRefused,
                    ..
                }
            ))
            .count(),
        2
    );
    assert_eq!(backend.tick, 3);
}

#[test]
pub(in crate::runtime_session::coordinator) fn timeout_refuses_stopped_and_never_joins_an_unfinished_driver(
) {
    let mut backend = backend();
    let state = backend.state.clone();
    let mut archive = driver(&state);
    archive.finishes_on_stop = false;
    let mut output = Vec::new();
    let (_sender, receiver) = mpsc::sync_channel(1);
    {
        let mut coordinator = active_coordinator(&mut output, &mut backend, archive);
        assert_eq!(
            coordinator.shutdown(&receiver, Some(8), Duration::ZERO),
            Err(RuntimeSessionErrorCode::StorageCanceled)
        );
    }
    assert!(state.stopped.load(Ordering::SeqCst));
    assert!(!state.joined.load(Ordering::SeqCst));
    assert!(matches!(
        responses(&output).as_slice(),
        [RuntimeSessionResponse::Error {
            request_id: Some(8),
            code: RuntimeSessionErrorCode::StorageCanceled,
            ..
        }]
    ));
}

#[test]
pub(in crate::runtime_session::coordinator) fn finished_worker_drains_full_event_queue_without_accepting_queued_advance(
) {
    let mut backend = backend();
    let mut output = Vec::new();
    let archive = driver(&backend.state);
    let (sender, receiver) = mpsc::sync_channel(2);
    sender
        .send(SessionEvent::Archive {
            scope: scope(1, A),
            event: progress(None, 0, 0),
        })
        .expect("the receiver stays alive for the send");
    sender
        .send(SessionEvent::Input(InputEvent::Frame(wire(&[advance()]))))
        .expect("the receiver stays alive for the send");
    {
        let mut coordinator = active_coordinator(&mut output, &mut backend, archive);
        coordinator
            .shutdown(&receiver, Some(8), Duration::from_secs(1))
            .expect("the fixture call `shutdown` succeeds for the authored inputs");
    }
    assert_eq!(backend.tick, 0);
    assert!(matches!(
        responses(&output).as_slice(),
        [
            RuntimeSessionResponse::ArchiveProgress { .. },
            RuntimeSessionResponse::Stopped { request_id: 8, .. }
        ]
    ));
}

pub(in crate::runtime_session::coordinator) struct BrokenOutput {
    successful_records: usize,
}

impl Write for BrokenOutput {
    fn write(&mut self, bytes: &[u8]) -> IoResult<usize> {
        if self.successful_records < 2 {
            self.successful_records += 1;
            return Ok(bytes.len());
        }
        Err(ErrorKind::BrokenPipe.into())
    }
    fn flush(&mut self) -> IoResult<()> {
        Ok(())
    }
}

#[test]
pub(in crate::runtime_session::coordinator) fn broken_output_requests_stop_without_waiting_for_sync_driver_teardown(
) {
    let mut backend = backend();
    let state = backend.state.clone();
    let mut archive = driver(&state);
    archive.finishes_on_stop = false;
    let result = serve_open(
        Cursor::new(Vec::new()),
        &mut BrokenOutput {
            successful_records: 0,
        },
        &mut backend,
        |_| Ok(archive),
    );
    assert_eq!(result, Err(RuntimeSessionErrorCode::PipeFailure));
    assert!(state.stopped.load(Ordering::SeqCst));
    assert!(!state.joined.load(Ordering::SeqCst));
    assert_eq!(backend.tick, 0);
}

#[test]
pub(in crate::runtime_session::coordinator) fn full_refresh_queue_refuses_the_request_without_fabricating_progress(
) {
    let mut backend = backend();
    let mut output = Vec::new();
    let mut archive = driver(&backend.state);
    archive.refresh_full = true;
    serve_open(
        Cursor::new(wire(&[refresh()])),
        &mut output,
        &mut backend,
        |_| Ok(archive),
    )
    .expect("the fixture call `serve_open` succeeds for the authored inputs");
    assert!(matches!(
        responses(&output).as_slice(),
        [
            RuntimeSessionResponse::Ready { .. },
            RuntimeSessionResponse::Error {
                request_id: Some(3),
                code: RuntimeSessionErrorCode::StorageBusy,
                ..
            }
        ]
    ));
    assert!(backend
        .state
        .refreshes
        .lock()
        .expect("the fixture lock is never poisoned")
        .is_empty());
}

#[test]
pub(in crate::runtime_session::coordinator) fn unexpected_driver_stop_refuses_active_session_before_queued_advance(
) {
    let mut backend = backend();
    let state = backend.state.clone();
    let mut output = Vec::new();
    let result = serve_open(
        Cursor::new(wire(&[advance()])),
        &mut output,
        &mut backend,
        move |sink| {
            assert!(sink(ArchiveDriverEvent::Stopped));
            Ok(driver(&state))
        },
    );
    assert_eq!(result, Err(RuntimeSessionErrorCode::ArchiveRefused));
    assert_eq!(backend.tick, 0);
    assert!(matches!(
        responses(&output).as_slice(),
        [
            RuntimeSessionResponse::Ready { .. },
            RuntimeSessionResponse::Error {
                request_id: None,
                code: RuntimeSessionErrorCode::ArchiveRefused,
                ..
            }
        ]
    ));
}

#[test]
pub(in crate::runtime_session::coordinator) fn retrying_manual_failure_keeps_correlation_without_claiming_success(
) {
    let mut backend = backend();
    let archive = driver(&backend.state);
    let mut output = Vec::new();
    {
        let mut coordinator = active_coordinator(&mut output, &mut backend, archive);
        for request_id in [Some(31), None] {
            coordinator
                .archive_event(
                    &scope(1, A),
                    &ArchiveDriverEvent::Failure {
                        request_id,
                        failure: ArchiveDriverFailure::Disconnected,
                        retrying: true,
                    },
                )
                .expect("the fixture archives the authored event");
        }
        coordinator
            .archive_event(&scope(1, A), &progress(None, 0, 0))
            .expect("the fixture archives the authored event");
    }
    assert!(matches!(
        responses(&output).as_slice(),
        [
            RuntimeSessionResponse::Error {
                request_id: Some(31),
                code: RuntimeSessionErrorCode::ArchiveRefused,
                ..
            },
            RuntimeSessionResponse::ArchiveProgress {
                request_id: None,
                ..
            }
        ]
    ));
    assert_eq!(backend.tick, 0);
}

/// The window told a player "reopen" after such a refusal, and reopening ended the runtime.
#[test]
pub(in crate::runtime_session::coordinator) fn a_refusal_the_client_knows_of_lets_the_next_campaign_open(
) {
    for told in [true, false] {
        let mut backend = backend();
        let mut archive = driver(&backend.state);
        archive.join_fails = true;
        let mut output = Vec::new();
        let mut coordinator = active_coordinator(&mut output, &mut backend, archive);
        if told {
            coordinator
                .archive_event(
                    &scope(1, A),
                    &ArchiveDriverEvent::Failure {
                        request_id: None,
                        failure: ArchiveDriverFailure::Disconnected,
                        retrying: false,
                    },
                )
                .expect("the refusal reaches the client");
        }
        let (_sender, events) = mpsc::sync_channel(1);
        let left = coordinator.retire(&events, false, Some(3), Duration::from_secs(1));
        assert_eq!(
            left,
            if told {
                Ok(())
            } else {
                Err(RuntimeSessionErrorCode::ArchiveRefused)
            },
            "told: {told}"
        );
    }
}

pub(in crate::runtime_session::coordinator) struct OpenInput {
    started: SyncSender<()>,
    release: Receiver<()>,
}

impl Read for OpenInput {
    fn read(&mut self, _: &mut [u8]) -> IoResult<usize> {
        self.fill_buf().map(|_| 0)
    }
}

impl BufRead for OpenInput {
    fn fill_buf(&mut self) -> IoResult<&[u8]> {
        let _ = self.started.try_send(());
        let _ = self.release.recv();
        Ok(&[])
    }
    fn consume(&mut self, _: usize) {}
}

#[test]
pub(in crate::runtime_session::coordinator) fn silent_driver_panic_refuses_while_input_remains_open(
) {
    let mut backend = backend();
    let state = backend.state.clone();
    let (started, entered) = mpsc::sync_channel(1);
    let (release, waiting) = mpsc::sync_channel(1);
    let (sender, _receiver) = mpsc::sync_channel(1);
    let mut input = SessionInput::start(
        OpenInput {
            started,
            release: waiting,
        },
        sender,
    )
    .expect("the fixture starts the authored period");
    entered
        .recv_timeout(Duration::from_secs(1))
        .expect("the producer sends before the fixture timeout");
    state.exited.store(true, Ordering::SeqCst);
    let mut archive = driver(&state);
    archive.join_fails = true;
    let mut output = Vec::new();
    {
        let mut coordinator = active_coordinator(&mut output, &mut backend, archive);
        assert_eq!(
            coordinator.check_active_driver(),
            Err(RuntimeSessionErrorCode::ArchiveRefused)
        );
    }
    input.stop();
    drop(release);
    assert!(state.joined.load(Ordering::SeqCst));
    assert_eq!(backend.tick, 0);
    assert!(matches!(
        responses(&output).as_slice(),
        [RuntimeSessionResponse::Error {
            request_id: None,
            code: RuntimeSessionErrorCode::ArchiveRefused,
            ..
        }]
    ));
}

#[test]
pub(in crate::runtime_session::coordinator) fn cooperative_shutdown_waits_for_completion_after_last_sender_drops(
) {
    let mut backend = backend();
    let state = backend.state.clone();
    let archive = driver(&state);
    archive.finishing_checks.set(1);
    let (sender, receiver) = mpsc::sync_channel(1);
    drop(sender);
    let mut output = Vec::new();
    {
        let mut coordinator = active_coordinator(&mut output, &mut backend, archive);
        coordinator
            .shutdown(&receiver, Some(8), Duration::from_secs(1))
            .expect("the fixture call `shutdown` succeeds for the authored inputs");
    }
    assert!(state.joined.load(Ordering::SeqCst));
    assert!(matches!(
        responses(&output).as_slice(),
        [RuntimeSessionResponse::Stopped { request_id: 8, .. }]
    ));
}

pub(in crate::runtime_session::coordinator) struct ProgressOutput {
    bytes: Vec<u8>,
    state: DriverStateHandle,
    fail_progress: bool,
    attempts: usize,
    flushed: usize,
}

impl Write for ProgressOutput {
    fn write(&mut self, bytes: &[u8]) -> IoResult<usize> {
        if bytes
            .windows(b"advance_progress".len())
            .any(|part| part == b"advance_progress")
        {
            self.attempts += 1;
            if self.fail_progress {
                return Err(Error::new(ErrorKind::BrokenPipe, "progress fixture"));
            }
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> IoResult<()> {
        let last = self
            .bytes
            .split(|byte| *byte == b'\n')
            .rfind(|line| !line.is_empty())
            .expect("the fixture iterator yields its authored rows");
        let row: Value =
            serde_json::from_slice(last).expect("the authored bytes match the declared schema");
        if row["type"] == "advance_progress" {
            assert_eq!(
                self.state.tick.load(Ordering::SeqCst),
                0,
                "flush precedes durability"
            );
            self.flushed += 1;
        }
        Ok(())
    }
}

pub(in crate::runtime_session::coordinator) fn progress_output(
    backend: &Backend,
    fail_progress: bool,
) -> ProgressOutput {
    ProgressOutput {
        bytes: Vec::new(),
        state: backend.state.clone(),
        fail_progress,
        attempts: 0,
        flushed: 0,
    }
}

pub(in crate::runtime_session::coordinator) fn raw_progress(bytes: &[u8]) -> Vec<Value> {
    bytes
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| {
            serde_json::from_slice::<Value>(line)
                .expect("the fixture world holds the addressed component")
        })
        .filter(|row| row["type"] == "advance_progress")
        .collect()
}

#[test]
pub(in crate::runtime_session::coordinator) fn actual_progress_flushes_in_order_before_ack_and_stale_tail_emits_none(
) {
    let mut backend = backend();
    let mut output = progress_output(&backend, false);
    run(
        wire(&[advance(), advance(), advance_numbered(3), stop()]),
        &mut backend,
        &mut output,
    )
    .expect("the fixture run completes");
    assert_eq!(output.flushed, 4);
    assert_eq!(backend.tick, 1);
    let rows = raw_progress(&output.bytes);
    assert_eq!(rows.len(), 4);
    for (row, stage) in rows.iter().zip([
        "preparing_commitments",
        "resolving_economy",
        "preparing_storage",
        "saving_period",
    ]) {
        assert_eq!(row["stage"], stage);
        assert_eq!(row["request_id"], 2);
        assert_eq!(row["scope"]["epoch"], 1);
        assert_eq!(row["scope"]["campaign_id"], A);
        assert_eq!(row["resolve_tick"], 1);
    }
    let wire = wire_responses(&output.bytes);
    assert!(wire.iter().any(|row| matches!(
        row,
        RuntimeSessionResponse::Error {
            request_id: Some(2),
            code: RuntimeSessionErrorCode::InvalidRequest,
            ..
        }
    )));
    assert!(wire.iter().any(|row| matches!(
        row,
        RuntimeSessionResponse::Error {
            request_id: Some(3),
            code: RuntimeSessionErrorCode::StaleExpectedTail,
            ..
        }
    )));
    let ack = wire
        .iter()
        .position(|row| matches!(row, RuntimeSessionResponse::Committed { request_id: 2, .. }))
        .expect("the fixture sequence holds the addressed position");
    assert_eq!(
        raw_progress(
            &output
                .bytes
                .split(|byte| *byte == b'\n')
                .take(ack)
                .flat_map(|line| line.iter().copied().chain(*b"\n"))
                .collect::<Vec<_>>()
        )
        .len(),
        4
    );
}

#[test]
pub(in crate::runtime_session::coordinator) fn progress_refusal_never_becomes_committed_and_pipe_loss_never_retries(
) {
    let mut refused = backend();
    refused.fail_commit = true;
    let mut output = progress_output(&refused, false);
    run(wire(&[advance(), stop()]), &mut refused, &mut output).expect("the fixture run completes");
    assert_eq!(output.flushed, 4);
    assert_eq!(refused.tick, 0);
    assert!(!wire_responses(&output.bytes)
        .iter()
        .any(|row| matches!(row, RuntimeSessionResponse::Committed { .. })));
    assert!(wire_responses(&output.bytes).iter().any(|row| matches!(
        row,
        RuntimeSessionResponse::Error {
            code: RuntimeSessionErrorCode::CommitRefused,
            ..
        }
    )));
    let mut durable = backend();
    let mut failed = progress_output(&durable, true);
    assert_eq!(
        run(
            wire(&[advance(), advance_numbered(3), stop()]),
            &mut durable,
            &mut failed
        ),
        Err(RuntimeSessionErrorCode::PipeFailure)
    );
    assert_eq!(
        durable.tick, 1,
        "authoritative work completes exactly once despite lost progress pipe"
    );
    assert_eq!(
        failed.attempts, 1,
        "first failure suppresses later progress writes"
    );
    assert!(!wire_responses(&failed.bytes).iter().any(|row| matches!(
        row,
        RuntimeSessionResponse::Committed { .. } | RuntimeSessionResponse::Error { .. }
    )));
}
