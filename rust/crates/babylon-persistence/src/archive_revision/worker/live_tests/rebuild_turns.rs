//! One large rebuild at a time, and none of the records' beside a turn being played (ADR465).

use super::support::{self, TestDatabase};
use crate::rebuild_turn::{PlayedTurn, RebuildTurn};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

/// Longer than one round of the lock's patience, so a waiter has asked again at least once.
const STILL_WAITING: Duration = Duration::from_millis(1_500);

static GAVE_WAY: AtomicUsize = AtomicUsize::new(0);

fn give_way() {
    GAVE_WAY.fetch_add(1, Ordering::SeqCst);
}

fn passes_only_after(taken: &Receiver<&'static str>, release: impl FnOnce()) -> &'static str {
    assert_eq!(
        taken.recv_timeout(STILL_WAITING),
        Err(RecvTimeoutError::Timeout),
        "it waits"
    );
    release();
    taken
        .recv_timeout(Duration::from_secs(10))
        .expect("it goes on once the way is free")
}

#[test]
#[ignore = "requires the task-owned disposable PostgreSQL runtime and committed ticks"]
fn live_one_rebuild_runs_at_a_time_and_the_records_leave_a_played_turn_alone() {
    let base = support::validated_base_config();
    let template = support::validated_template_name();
    let database = TestDatabase::create_from_template(&base, &template, "rebuildturn");
    let config = database.config(&base);

    let archive = RebuildTurn::wait(&config, || true).expect("nobody rebuilds yet");
    assert!(
        RebuildTurn::wait(&config, || false).is_none(),
        "a rebuild that is no longer wanted does not wait"
    );
    let played = PlayedTurn::begin(&config).expect("a turn is played beside a rebuild");
    let config = &config;
    thread::scope(|scope| {
        let (tell, told) = mpsc::channel();
        let records = scope.spawn(move || {
            let turn = RebuildTurn::at_rest(config, None, || {
                tell.send("let go").expect("the test listens");
            });
            assert!(turn.is_some());
            tell.send("records").expect("the test listens");
            turn
        });
        assert_eq!(
            told.recv_timeout(Duration::from_secs(10)),
            Ok("let go"),
            "what waits gives its memory back first"
        );
        // The Archive's rebuild ends while the turn is still played: the records wait on.
        drop(archive);
        assert_eq!(passes_only_after(&told, || drop(played)), "records");
        let records = records.join().expect("the records' thread ends");

        let (tell, told) = mpsc::channel();
        let next = scope.spawn(move || {
            let turn = RebuildTurn::wait(config, || true);
            assert!(turn.is_some());
            tell.send("archive").expect("the test listens");
        });
        assert_eq!(passes_only_after(&told, || drop(records)), "archive");
        next.join().expect("the Archive's thread ends");
    });

    let ended = RebuildTurn::at_rest(config, Some(give_way), || ()).expect("nothing runs");
    drop(ended);
    let played = PlayedTurn::begin(config).expect("a turn is played after a rebuild");
    thread::sleep(STILL_WAITING);
    assert_eq!(
        GAVE_WAY.load(Ordering::SeqCst),
        0,
        "a rebuild that has ended has nothing to give"
    );
    drop(played);
    let records = RebuildTurn::at_rest(config, Some(give_way), || ()).expect("nothing runs");
    let played = PlayedTurn::begin(config).expect("a turn is played beside a rebuild");
    thread::sleep(STILL_WAITING);
    assert_eq!(
        GAVE_WAY.load(Ordering::SeqCst),
        1,
        "the records give way once, to the turn that begins"
    );
    drop((records, played));
    database.cleanup();
}
