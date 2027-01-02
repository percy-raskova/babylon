use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::time::{Duration, Instant};

use postgres::fallible_iterator::FallibleIterator as _;
use postgres::{Client, Config, NoTls};

use super::{ArchiveDriverEvent, ArchiveDriverFailure};
use crate::archive;
use crate::identity::CampaignId;
use crate::organizer_archive::ClosedPeriodPages;
use crate::rebuild_turn::RebuildTurn;
use crate::ArchiveKnowledge;
use crate::ArchiveProducerOutcome;
use crate::PendingArchiveReceipt;
use crate::{
    ArchiveWorker, ArchiveWorkerCancellation, ArchiveWorkerSweepReport,
    CompositeArchiveDossierProducer, PostgresFailureClass, SemanticArchiveError,
    ARCHIVE_WAKEUP_CHANNEL,
};
use postgres::Notification;
use uuid::Uuid;

const WAIT: Duration = Duration::from_millis(125);
const MAX_RETRY: Duration = Duration::from_secs(2);
const MAX_HINTS: usize = 256;
/// How long the worker waits for the game to hand over the period whose commit woke it. The game does so within
/// a second or so; without it the worker reads the period from the database.
const HANDED_WITHIN: Duration = Duration::from_secs(20);

pub(super) fn bounded_config(config: &Config) -> Config {
    let mut bounded = config.clone();
    bounded.connect_timeout(Duration::from_secs(5))
        .tcp_user_timeout(Duration::from_secs(5))
        .options("-c statement_timeout=10000ms -c lock_timeout=2000ms -c idle_in_transaction_session_timeout=30000ms");
    bounded
}

pub(super) fn classify(error: SemanticArchiveError) -> ArchiveDriverFailure {
    // The worker checks the schema before each of its transactions, so a busy database can time out there too.
    let diagnostic = match &error {
        SemanticArchiveError::Database { diagnostic, .. } => Some(diagnostic),
        SemanticArchiveError::CurrentSchema(schema) => schema.diagnostic(),
        _ => None,
    };
    let transient = diagnostic.is_some_and(|diagnostic| {
        matches!(
            diagnostic.classification(),
            PostgresFailureClass::Reachability | PostgresFailureClass::Timeout
        ) || diagnostic.sqlstate().is_some_and(|code| {
            code.starts_with("08")
                || matches!(
                    code,
                    "40001" | "40P01" | "55P03" | "57014" | "57P01" | "57P02" | "57P03"
                )
        })
    });
    if transient {
        ArchiveDriverFailure::Transient(error)
    } else {
        ArchiveDriverFailure::Refused(error)
    }
}

fn listener(config: &Config) -> Result<Client, ArchiveDriverFailure> {
    let mut listener_config = bounded_config(config);
    listener_config.application_name("babylon-archive-listener-v1");
    let mut client = listener_config
        .connect(NoTls)
        .map_err(|error| classify(archive::database("connect Archive listener", &error)))?;
    crate::archive_wakeup::validate(&mut client).map_err(classify)?;
    // Autocommit completes registration before the worker's fresh catch-up reads.
    client
        .batch_execute("LISTEN babylon_archive_wakeup_v1")
        .map_err(|error| classify(archive::database("register Archive listener", &error)))?;
    Ok(client)
}

fn notification(client: &mut Client) -> Result<bool, ArchiveDriverFailure> {
    // Recreate this iterator: postgres 0.19.15 does not reset after timeout None.
    let first = client
        .notifications()
        .timeout_iter(WAIT)
        .next()
        .map_err(|error| classify(archive::database("wait for Archive wakeup", &error)))?;
    let mut wake = first.as_ref().is_some_and(is_hint);
    if first.is_none() && client.is_closed() {
        return Err(ArchiveDriverFailure::Disconnected);
    }
    if first.is_some() {
        let mut notifications = client.notifications();
        let mut buffered = notifications.iter();
        for _ in 1..MAX_HINTS {
            match buffered
                .next()
                .map_err(|error| classify(archive::database("coalesce Archive wakeups", &error)))?
            {
                Some(value) => wake |= is_hint(&value),
                None => break,
            }
        }
    }
    Ok(wake)
}

fn is_hint(value: &Notification) -> bool {
    value.channel() == ARCHIVE_WAKEUP_CHANNEL && value.payload().is_empty()
}

/// At most one correlated result and one automatic result can wait here.
#[derive(Default)]
pub(super) struct Outbox(VecDeque<ArchiveDriverEvent>);
impl Outbox {
    pub(super) fn push(&mut self, event: ArchiveDriverEvent) {
        if request_id(&event).is_none() {
            self.0
                .retain(|old| request_id(old).is_some() || is_refusal(old));
        }
        self.0.push_back(event);
    }
    pub(super) fn flush(&mut self, sink: &impl Fn(ArchiveDriverEvent) -> bool) {
        while let Some(front) = self.0.front() {
            if !sink(front.clone()) {
                break;
            }
            self.0.pop_front();
        }
    }
    pub(super) fn has_refusal(&self) -> bool {
        self.0.iter().any(is_refusal)
    }
    fn has_request(&self) -> bool {
        self.0.iter().any(|event| request_id(event).is_some())
    }
}
fn is_refusal(event: &ArchiveDriverEvent) -> bool {
    matches!(
        event,
        ArchiveDriverEvent::Failure {
            retrying: false,
            ..
        }
    )
}
fn request_id(event: &ArchiveDriverEvent) -> Option<u64> {
    match event {
        ArchiveDriverEvent::Progress { request_id, .. }
        | ArchiveDriverEvent::Failure { request_id, .. } => *request_id,
        ArchiveDriverEvent::Stopped => None,
    }
}

/// The closed periods the running game hands over, until their pages are written.
pub(super) struct HandedPeriods {
    from: Receiver<ClosedPeriodPages>,
    waiting: BTreeMap<u64, ClosedPeriodPages>,
}
impl HandedPeriods {
    pub(super) const fn new(from: Receiver<ClosedPeriodPages>) -> Self {
        Self {
            from,
            waiting: BTreeMap::new(),
        }
    }
    /// The period of `receipt`. With `patience` it waits that long for the game to hand it over.
    pub(super) fn take(
        &mut self,
        receipt: &PendingArchiveReceipt,
        patience: Duration,
        cancellation: &ArchiveWorkerCancellation,
    ) -> Result<Option<ClosedPeriodPages>, SemanticArchiveError> {
        let started = Instant::now();
        loop {
            while let Ok(closed) = self.from.try_recv() {
                self.waiting.insert(closed.tick(), closed);
            }
            // Receipts are settled in order, so nothing before this one is asked for again.
            self.waiting = self.waiting.split_off(&receipt.resolve_tick());
            if let Some(closed) = self.waiting.get(&receipt.resolve_tick()) {
                return Ok(Some(closed.clone()).filter(|closed| closed.matches(receipt)));
            }
            cancellation.check()?;
            if started.elapsed() >= patience {
                return Ok(None);
            }
            match self.from.recv_timeout(WAIT) {
                Ok(closed) => {
                    self.waiting.insert(closed.tick(), closed);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ok(None),
            }
        }
    }
}

struct DriverState {
    listener: Option<Client>,
    producer: Option<CompositeArchiveDossierProducer>,
    turn: Option<RebuildTurn>,
    dirty: bool,
    /// Whether a commit woke the worker, so that the game hands the period over.
    woken: bool,
    handed: HandedPeriods,
    retry_at: Option<Instant>,
    backoff: Duration,
    request: Option<u64>,
    outbox: Outbox,
    last_refusal: Option<ArchiveDriverFailure>,
}
impl DriverState {
    fn new(handed: Receiver<ClosedPeriodPages>) -> Self {
        Self {
            listener: None,
            producer: None,
            turn: None,
            dirty: true,
            woken: false,
            handed: HandedPeriods::new(handed),
            retry_at: None,
            backoff: WAIT,
            request: None,
            outbox: Outbox::default(),
            last_refusal: None,
        }
    }
    fn failure(&mut self, failure: ArchiveDriverFailure) {
        let retrying = !matches!(failure, ArchiveDriverFailure::Refused(_));
        if !retrying {
            self.last_refusal = Some(failure.clone());
        }
        self.outbox.push(ArchiveDriverEvent::Failure {
            request_id: self.request.take(),
            failure,
            retrying,
        });
        self.dirty = false;
        self.retry_at = retrying.then(|| Instant::now() + self.backoff);
        self.backoff = self.backoff.saturating_mul(2).min(MAX_RETRY);
        self.listener = None;
    }
    fn finish(
        mut self,
        sink: &impl Fn(ArchiveDriverEvent) -> bool,
    ) -> Result<(), ArchiveDriverFailure> {
        // Best effort only; the join result retains a fatal refusal independently
        // of both saturated and accepted-but-not-yet-observed queue entries.
        self.outbox.flush(sink);
        let _ = sink(ArchiveDriverEvent::Stopped);
        self.last_refusal.take().map_or(Ok(()), Err)
    }
    fn request(&mut self, requests: &Receiver<u64>) -> bool {
        if self.request.is_some() || self.outbox.has_request() {
            return true;
        }
        match requests.try_recv() {
            Ok(id) => {
                self.request = Some(id);
                self.dirty = true;
                self.retry_at = None;
                true
            }
            Err(TryRecvError::Empty) => true,
            Err(TryRecvError::Disconnected) => false,
        }
    }
    fn ready(&mut self) -> bool {
        if self.retry_at.is_some_and(|time| time <= Instant::now()) {
            self.retry_at = None;
            self.dirty = true;
        }
        self.dirty
    }
}

pub(super) fn run(
    config: &Config,
    campaign: CampaignId,
    requests: &Receiver<u64>,
    closed: Receiver<ClosedPeriodPages>,
    cancellation: &ArchiveWorkerCancellation,
    sink: &impl Fn(ArchiveDriverEvent) -> bool,
) -> Result<(), ArchiveDriverFailure> {
    let mut state = DriverState::new(closed);
    let mut worker = ArchiveWorker::new(config);
    while !cancellation.is_stopped() {
        state.outbox.flush(sink);
        // A fatal refusal must reach the coordinator before later recovery can
        // supersede it. Stop remains independent of this delivery backpressure.
        if state.outbox.has_refusal() {
            std::thread::park_timeout(WAIT);
            continue;
        }
        if !state.request(requests) {
            break;
        }
        if state.ready() {
            maintain(&mut state, config, campaign, &mut worker, cancellation);
        } else if let Some(client) = &mut state.listener {
            match notification(client) {
                Ok(wake) => {
                    state.dirty = wake;
                    state.woken = wake;
                }
                Err(failure) => state.failure(failure),
            }
        } else {
            std::thread::park_timeout(WAIT);
        }
    }
    // Completion remains unobservable until any synchronous Client teardown has
    // actually finished; the coordinator never joins an unfinished thread.
    state.finish(sink)
}

// The ordered worker alone decides whether a receipt requires production.
// Admission survives while receipts wait; failed admission never becomes authority.
pub(super) fn sweep_with_factory<P: crate::ArchiveDossierProducer, T>(
    owner: &RefCell<Option<P>>,
    cancellation: &ArchiveWorkerCancellation,
    factory: impl Fn() -> Result<P, SemanticArchiveError>,
    prepare: impl Fn(&P, &PendingArchiveReceipt) -> Result<(), SemanticArchiveError>,
    sweep: impl FnOnce(&dyn crate::ArchiveDossierProducer) -> Result<T, SemanticArchiveError>,
) -> Result<T, SemanticArchiveError> {
    struct LazyProducer<'a, P, F, G> {
        owner: &'a RefCell<Option<P>>,
        cancellation: &'a ArchiveWorkerCancellation,
        factory: F,
        prepare: G,
    }
    impl<
            P: crate::ArchiveDossierProducer,
            F: Fn() -> Result<P, SemanticArchiveError>,
            G: Fn(&P, &PendingArchiveReceipt) -> Result<(), SemanticArchiveError>,
        > crate::ArchiveDossierProducer for LazyProducer<'_, P, F, G>
    {
        fn produce(
            &self,
            campaign: Uuid,
            receipt: &PendingArchiveReceipt,
            knowledge: &ArchiveKnowledge,
            page_budget: usize,
        ) -> Result<ArchiveProducerOutcome, SemanticArchiveError> {
            self.cancellation.check()?;
            let mut owner = self.owner.borrow_mut();
            if owner.is_none() {
                let admitted = (self.factory)()?;
                *owner = Some(admitted);
                self.cancellation.check()?;
            }
            let producer = owner
                .as_ref()
                .ok_or(SemanticArchiveError::StoredPageMismatch)?;
            (self.prepare)(producer, receipt)?;
            producer.produce(campaign, receipt, knowledge, page_budget)
        }
    }
    cancellation.check()?;
    sweep(&LazyProducer {
        owner,
        cancellation,
        factory,
        prepare,
    })
}

fn maintain(
    state: &mut DriverState,
    config: &Config,
    campaign: CampaignId,
    worker: &mut ArchiveWorker,
    cancellation: &ArchiveWorkerCancellation,
) {
    if state.listener.is_none() {
        match listener(config) {
            Ok(client) => state.listener = Some(client),
            Err(failure) => {
                state.failure(failure);
                return;
            }
        }
    }
    let owner = RefCell::new(state.producer.take());
    let turn = RefCell::new(state.turn.take());
    let handed = RefCell::new(&mut state.handed);
    let patience = if state.woken {
        HANDED_WITHIN
    } else {
        Duration::ZERO
    };
    // The sweep keeps no transaction open while it waits here.
    let take_turn = || {
        if turn.borrow().is_none() {
            let taken = RebuildTurn::wait(&bounded_config(config), || !cancellation.is_stopped());
            *turn.borrow_mut() = taken;
        }
        cancellation.check()
    };
    let result = sweep_with_factory(
        &owner,
        cancellation,
        || {
            take_turn()?;
            crate::captured_archive_producer(config, campaign)
        },
        |producer, receipt| {
            if !producer.reads_the_period() {
                return Ok(());
            }
            match handed.borrow_mut().take(receipt, patience, cancellation)? {
                Some(closed) => producer.hand(closed),
                // Reading the period's world again takes gigabytes, so it is done in turn.
                None => take_turn()?,
            }
            Ok(())
        },
        |producer| worker.sweep_cancellable(campaign, producer, cancellation),
    );
    // The founding and a period's world hold gigabytes that nothing reads between turns, so they stay only
    // while receipts still wait. They are given back before the turn is.
    let settled = !result
        .as_ref()
        .is_ok_and(ArchiveWorkerSweepReport::has_pending_work);
    state.producer = owner.into_inner();
    if settled {
        if result.is_err() {
            state.producer = None;
        }
        if let Some(producer) = &state.producer {
            producer.let_go();
        }
        drop(turn);
    } else {
        state.turn = turn.into_inner();
    }
    match result {
        Ok(report) => {
            state.outbox.push(ArchiveDriverEvent::Progress {
                request_id: state.request.take(),
                durable_tick: report.durable_tick(),
                verified_tick: report.verified_tick(),
            });
            state.last_refusal = None;
            state.dirty = report.has_pending_work();
            state.retry_at = None;
            state.backoff = WAIT;
        }
        Err(SemanticArchiveError::WorkerCanceled) => state.dirty = false,
        Err(error) => state.failure(classify(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::sync::mpsc;

    #[test]
    fn stopped_completion_preserves_refusal_when_event_sink_is_full() {
        let refusal = ArchiveDriverFailure::Refused(SemanticArchiveError::StoredPageMismatch);
        let mut state = DriverState::new(mpsc::channel().1);
        state.failure(refusal.clone());
        state.outbox.flush(&|_| false);
        assert!(state.outbox.has_refusal());
        assert_eq!(state.finish(&|_| false), Err(refusal));
    }

    #[test]
    fn queued_but_unobserved_refusal_remains_in_completion_result() {
        let refusal = ArchiveDriverFailure::Refused(SemanticArchiveError::ReceiptConflict);
        let mut state = DriverState::new(mpsc::channel().1);
        state.failure(refusal.clone());
        let queue = RefCell::new(Vec::new());
        state.outbox.flush(&|event| {
            queue.borrow_mut().push(event);
            true
        });
        assert!(
            !state.outbox.has_refusal(),
            "sink accepted the event, coordinator may still be busy"
        );
        assert_eq!(state.finish(&|_| true), Err(refusal));
        assert!(matches!(
            queue.borrow().as_slice(),
            [ArchiveDriverEvent::Failure {
                retrying: false,
                ..
            }]
        ));
    }
}
