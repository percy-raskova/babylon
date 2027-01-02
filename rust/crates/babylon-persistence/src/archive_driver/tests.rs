use super::driver::{
    ArchiveDriver, ArchiveDriverEvent, ArchiveDriverFailure, ArchiveDriverRequestError,
};
use super::run;
use super::run::HandedPeriods;
use crate::current_schema::{CurrentSchemaError, CurrentSchemaOperation};
use crate::identity::CampaignId;
use crate::organizer_archive::ClosedPeriodPages;
use crate::postgres_catalog::{CatalogError, CatalogOperation};
use crate::ArchiveKnowledge;
use crate::PendingArchiveReceipt;
use crate::PostgresDiagnostic;
use crate::{ArchiveWorker, NullArchiveDossierProducer};
use crate::{ArchiveWorkerCancellation, SemanticArchiveError};
use run::Outbox;
use std::cell::Cell;
use std::cell::RefCell;
use std::sync::mpsc;
use std::sync::mpsc::RecvTimeoutError;
use std::thread;
use std::time::{Duration, Instant};
use uuid::Uuid;

fn progress(request_id: Option<u64>, durable_tick: u64) -> ArchiveDriverEvent {
    ArchiveDriverEvent::Progress {
        request_id,
        durable_tick,
        verified_tick: durable_tick,
    }
}

#[test]
fn backpressure_preserves_manual_correlation_and_latest_automatic_scope() {
    let mut outbox = Outbox::default();
    outbox.push(progress(Some(41), 2));
    outbox.push(progress(None, 2));
    outbox.flush(&|_| false);
    outbox.push(progress(None, 3));
    outbox.push(progress(None, 4));
    let received = RefCell::new(Vec::new());
    outbox.flush(&|event| {
        received.borrow_mut().push(event);
        true
    });
    assert_eq!(
        *received.borrow(),
        [progress(Some(41), 2), progress(None, 4)]
    );
    outbox.flush(&|_| panic!("delivered events cannot repeat"));
}

#[test]
fn recovered_automatic_progress_replaces_unsent_transient_error_not_manual_reply() {
    let mut outbox = Outbox::default();
    let failure = ArchiveDriverEvent::Failure {
        request_id: Some(u64::MAX),
        failure: ArchiveDriverFailure::Disconnected,
        retrying: true,
    };
    outbox.push(failure.clone());
    outbox.push(ArchiveDriverEvent::Failure {
        request_id: None,
        failure: ArchiveDriverFailure::Disconnected,
        retrying: true,
    });
    outbox.push(progress(None, 9));
    let received = RefCell::new(Vec::new());
    outbox.flush(&|event| {
        received.borrow_mut().push(event);
        true
    });
    assert_eq!(*received.borrow(), [failure, progress(None, 9)]);
}

#[test]
fn stop_refuses_before_connecting_or_minting_a_receipt() {
    let cancellation = ArchiveWorkerCancellation::default();
    cancellation.request_stop();
    let config = "host=192.0.2.1 port=1 dbname=not_a_live_target"
        .parse()
        .expect("config syntax");
    let result = ArchiveWorker::new(&config).sweep_cancellable(
        CampaignId::from_uuid(Uuid::nil()),
        &NullArchiveDossierProducer,
        &cancellation,
    );
    assert_eq!(result, Err(SemanticArchiveError::WorkerCanceled));
}

#[test]
fn full_commands_do_not_block_stop_or_try_to_join_active_worker() {
    let (sender, _receiver) = mpsc::sync_channel(1);
    let (release, released) = mpsc::channel::<()>();
    let handle = thread::spawn(move || loop {
        match released.recv_timeout(Duration::from_millis(1)) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Err(RecvTimeoutError::Timeout) => {}
        }
    });
    let mut driver = ArchiveDriver {
        requests: sender,
        closed: mpsc::channel().0,
        cancellation: ArchiveWorkerCancellation::default(),
        thread: Some(handle),
    };
    assert_eq!(driver.request_refresh(1), Ok(()));
    assert_eq!(
        driver.request_refresh(2),
        Err(ArchiveDriverRequestError::Full)
    );
    driver.request_stop();
    assert_eq!(
        driver.request_refresh(3),
        Err(ArchiveDriverRequestError::Stopped)
    );
    assert!(driver.join_if_finished().is_none());
    release
        .send(())
        .expect("worker release receiver stays live");
    let deadline = Instant::now() + Duration::from_secs(2);
    while !driver.is_finished() && Instant::now() < deadline {
        thread::yield_now();
    }
    assert!(driver
        .join_if_finished()
        .expect("completed worker")
        .expect("worker did not panic")
        .is_ok());
    assert!(driver.is_finished());
}

#[test]
fn integrity_refusals_are_not_automatic_transport_retries() {
    for error in [
        SemanticArchiveError::SchemaMismatch,
        SemanticArchiveError::StoredPageMismatch,
        SemanticArchiveError::ReceiptConflict,
        SemanticArchiveError::GrantConflict,
        SemanticArchiveError::ArtifactDigest,
        SemanticArchiveError::CurrentSchema(CurrentSchemaError::CurrentCensusMismatch),
        schema_check_refused_with("42501", "permission denied for table"),
    ] {
        assert_eq!(
            run::classify(error.clone()),
            ArchiveDriverFailure::Refused(error)
        );
    }
}

/// The worker's check of the schema, refused by the server with `code`.
fn schema_check_refused_with(code: &str, message: &str) -> SemanticArchiveError {
    SemanticArchiveError::CurrentSchema(CurrentSchemaError::Census(CatalogError::Query {
        operation: CatalogOperation::Census,
        diagnostic: PostgresDiagnostic::refused_by_server(code, message),
    }))
}

/// A game stopped for good at period 49 on a busy machine, because the check of the schema ran past its time once.
#[test]
fn a_schema_check_that_runs_out_of_time_is_tried_again() {
    let census = schema_check_refused_with("57014", "canceling statement due to statement timeout");
    let read = SemanticArchiveError::CurrentSchema(CurrentSchemaError::Database {
        operation: CurrentSchemaOperation::ReadIdentity,
        diagnostic: Some(PostgresDiagnostic::refused_by_server(
            "57014",
            "canceling statement due to statement timeout",
        )),
    });
    for error in [census, read] {
        assert_eq!(
            run::classify(error.clone()),
            ArchiveDriverFailure::Transient(error)
        );
    }
}

#[test]
fn fatal_refusal_survives_later_progress_until_delivery() {
    let mut outbox = Outbox::default();
    let refusal = ArchiveDriverEvent::Failure {
        request_id: None,
        failure: ArchiveDriverFailure::Refused(SemanticArchiveError::StoredPageMismatch),
        retrying: false,
    };
    outbox.push(refusal.clone());
    outbox.flush(&|_| false);
    outbox.push(progress(None, 9));
    assert!(
        outbox.has_refusal(),
        "later success cannot hide an undelivered integrity failure"
    );
    let received = RefCell::new(Vec::new());
    outbox.flush(&|event| {
        received.borrow_mut().push(event);
        true
    });
    assert_eq!(*received.borrow(), [refusal, progress(None, 9)]);
    assert!(
        !outbox.has_refusal(),
        "delivery releases the explicit recovery path"
    );
}

// Exercise the exact driver sweep seam: only the canonical worker calls produce.
#[test]
fn settled_sweep_does_not_admit_a_producer() {
    let owner = RefCell::new(None::<NullArchiveDossierProducer>);
    let calls = Cell::new(0);
    let cancellation = ArchiveWorkerCancellation::default();
    let result = run::sweep_with_factory(
        &owner,
        &cancellation,
        || {
            calls.set(calls.get() + 1);
            Ok(NullArchiveDossierProducer)
        },
        |_, _| Ok(()),
        |_| Ok(()),
    );
    assert_eq!(result, Ok(()));
    assert_eq!(calls.get(), 0);
    assert!(owner.borrow().is_none());
}

#[test]
fn pending_sweeps_admit_once_and_reuse_after_production_refusal() {
    let owner = RefCell::new(None::<NullArchiveDossierProducer>);
    let calls = Cell::new(0);
    let cancellation = ArchiveWorkerCancellation::default();
    let receipt = PendingArchiveReceipt::try_new(1, [7; 32])
        .expect("the authored fixture satisfies the constructor invariants");
    let knowledge = ArchiveKnowledge::try_new(Vec::new())
        .expect("the authored fixture satisfies the constructor invariants");
    for _ in 0..2 {
        let result = run::sweep_with_factory(
            &owner,
            &cancellation,
            || {
                calls.set(calls.get() + 1);
                Ok(NullArchiveDossierProducer)
            },
            |_, _| Ok(()),
            |producer| {
                producer.produce(Uuid::nil(), &receipt, &knowledge, 1)?;
                Err::<(), _>(SemanticArchiveError::ReceiptConflict)
            },
        );
        assert_eq!(result, Err(SemanticArchiveError::ReceiptConflict));
    }
    assert_eq!(calls.get(), 1);
}

#[test]
fn cancellation_never_starts_factory_and_stop_during_admission_refuses_production() {
    let owner = RefCell::new(None::<NullArchiveDossierProducer>);
    let cancellation = ArchiveWorkerCancellation::default();
    cancellation.request_stop();
    assert_eq!(
        run::sweep_with_factory(
            &owner,
            &cancellation,
            || panic!("stopped driver must not admit"),
            |_, _| Ok(()),
            |_| Ok(())
        ),
        Err(SemanticArchiveError::WorkerCanceled)
    );
    let cancellation = ArchiveWorkerCancellation::default();
    let receipt = PendingArchiveReceipt::try_new(1, [7; 32])
        .expect("the authored fixture satisfies the constructor invariants");
    let knowledge = ArchiveKnowledge::try_new(Vec::new())
        .expect("the authored fixture satisfies the constructor invariants");
    let result = run::sweep_with_factory(
        &owner,
        &cancellation,
        || {
            cancellation.request_stop();
            Ok(NullArchiveDossierProducer)
        },
        |_, _| Ok(()),
        |producer| producer.produce(Uuid::nil(), &receipt, &knowledge, 1),
    );
    assert_eq!(result, Err(SemanticArchiveError::WorkerCanceled));
}

/// The worker takes the very period its receipt was written for, waits for one the game is about to hand over, and
/// otherwise goes on without (ADR465 R4).
#[test]
fn the_worker_takes_the_period_its_receipt_names_and_waits_for_no_other() {
    let receipt = |tick| {
        PendingArchiveReceipt::try_new(tick, [7; 32])
            .expect("the authored fixture satisfies the constructor invariants")
    };
    let cancellation = ArchiveWorkerCancellation::default();
    let (hand, from) = mpsc::channel();
    let mut handed = HandedPeriods::new(from);
    for (tick, content) in [(3, 7), (4, 8), (5, 7)] {
        hand.send(ClosedPeriodPages::without_pages(tick, [content; 32]))
            .expect("the worker listens");
    }
    let mut taken = |tick, patience| {
        handed
            .take(&receipt(tick), patience, &cancellation)
            .expect("nobody stops the worker")
            .map(|closed| closed.tick())
    };
    assert_eq!(taken(3, Duration::ZERO), Some(3));
    assert_eq!(
        taken(3, Duration::ZERO),
        Some(3),
        "until its pages are written"
    );
    assert_eq!(
        taken(4, Duration::ZERO),
        None,
        "another content is not its period"
    );
    assert_eq!(taken(5, Duration::ZERO), Some(5));
    assert_eq!(taken(6, Duration::ZERO), None);
    thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(200));
            hand.send(ClosedPeriodPages::without_pages(6, [7; 32]))
                .expect("the worker listens");
        });
        assert_eq!(taken(6, Duration::from_secs(20)), Some(6));
    });
    cancellation.request_stop();
    let stopped = handed.take(&receipt(7), Duration::from_secs(20), &cancellation);
    assert!(matches!(stopped, Err(SemanticArchiveError::WorkerCanceled)));
}
