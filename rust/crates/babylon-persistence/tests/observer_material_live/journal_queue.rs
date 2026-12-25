//! Bounded recovery, a live commit wakeup, and graceful shutdown on the actual worker binary.
use babylon_persistence::identity::CampaignId;
use babylon_persistence::material_runtime::DurableMaterialRuntime;
use babylon_persistence::money_journal::{JournalQueue, MoneyJournalWriter, PeriodWindow};
use babylon_persistence::observer_reader::{ObserverEconomyReader, ObserverVisibility, SavedViews};
use postgres::{Client, Config};
use serde_json::Value;
use std::io::Write as _;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

fn command(owner: &Config, observer: &Config) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_babylon-economic-projections"));
    command
        .env_clear()
        .env(
            "BABYLON_RUNTIME_DSN",
            super::runtime_process::child_dsn(owner),
        )
        .env(
            "BABYLON_OBSERVER_DSN",
            super::runtime_process::child_dsn(observer),
        );
    command
}

struct Worker(Child);
impl Drop for Worker {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}
impl Worker {
    fn wait_for_period(&mut self, database: &mut Client, campaign: CampaignId, period: i64) {
        let start = Instant::now();
        loop {
            let present: bool = database.query_one("SELECT EXISTS (SELECT 1 FROM public.v_observer_money_journal_period_v1 WHERE campaign_id=$1 AND resolve_tick=$2)", &[campaign.as_uuid(), &period]).expect("read published coverage").get(0);
            if present {
                return;
            }
            assert!(
                self.0.try_wait().expect("inspect worker").is_none(),
                "worker exited before publication"
            );
            assert!(
                start.elapsed() < Duration::from_secs(120),
                "period {period} not published"
            );
            thread::sleep(Duration::from_millis(100));
        }
    }

    fn finish(mut self) {
        self.0
            .stdin
            .take()
            .expect("lifetime pipe")
            .write_all(b"Q")
            .expect("request final sweep");
        let start = Instant::now();
        loop {
            if let Some(status) = self.0.try_wait().expect("inspect worker") {
                assert!(
                    status.success(),
                    "worker refused during final sweep: {status}"
                );
                return;
            }
            assert!(
                start.elapsed() < Duration::from_secs(30),
                "worker failed to drain"
            );
            thread::sleep(Duration::from_millis(100));
        }
    }
}

pub(super) fn recover_and_follow(
    runtime: &mut DurableMaterialRuntime,
    database: &mut Client,
    writer: &Config,
    observer: &Config,
    campaign: CampaignId,
) {
    let deleted = database.execute(
        "DELETE FROM babylon_state.money_journal_period_v1 WHERE campaign_id=$1 AND resolve_tick BETWEEN 2 AND 10",
        &[campaign.as_uuid()],
    ).expect("remove only derived test coverage");
    assert_eq!(
        deleted, 9,
        "latest period fourteen remains published above nine interior gaps"
    );
    let scoped = command(writer, observer)
        .args(["sweep", "--campaign", &campaign.as_uuid().to_string()])
        .output()
        .expect("run scoped worker batch");
    assert!(
        scoped.status.success(),
        "scoped projection worker failed: {}",
        String::from_utf8_lossy(&scoped.stderr)
    );
    let report: Value = serde_json::from_slice(&scoped.stdout).expect("scoped result");
    assert_eq!(
        report["covered"], 8,
        "bounded sweep leaves the final hole for restart"
    );
    assert_eq!(report["campaign"], campaign.as_uuid().to_string());
    let missing: bool = database.query_one("SELECT NOT EXISTS (SELECT 1 FROM public.v_observer_money_journal_period_v1 WHERE campaign_id=$1 AND resolve_tick=10)", &[campaign.as_uuid()]).expect("inspect batch bound").get(0);
    assert!(missing);
    let cache = std::env::temp_dir().join(format!("babylon-full-view-{}", std::process::id()));
    let mut worker = Worker(
        command(writer, observer)
            .env("XDG_CACHE_HOME", &cache)
            .args(["watch-database", "--session-stdin"])
            .stdin(Stdio::piped())
            .spawn()
            .expect("launch independent watcher"),
    );
    worker.wait_for_period(database, campaign, 10);
    check_publication_wakeup(&mut worker, database, runtime, observer, campaign);
    let views = SavedViews::at(cache.join("babylon/full-view"));
    assert!(views.is_kept(), "a client waits while the watcher runs");
    super::saved_view::reads_as_the_save_does(&views, observer, campaign, 15);
    worker.finish();
    // The watcher wrote this period's journal from the reading that made its view. A second reading finds the same.
    let reader = ObserverEconomyReader::connect(observer, ObserverVisibility::FullObserver)
        .expect("confined observer");
    let verified = MoneyJournalWriter::connect(writer)
        .expect("journal writer")
        .publish(&reader, campaign, 15)
        .expect("the journal is what the save gives");
    assert!(!verified.changed);
    assert!(!views.is_kept(), "nobody waits for a watcher that stopped");
    std::fs::remove_dir_all(&cache).expect("remove the test's own views");
    let total: i64 = database
        .query_one(
            "SELECT count(*) FROM public.v_observer_money_journal_period_v1 WHERE campaign_id=$1",
            &[campaign.as_uuid()],
        )
        .expect("covered history")
        .get(0);
    assert_eq!(
        total, 15,
        "every committed period has identity-bound coverage"
    );
    store_own_periods(runtime, database, writer, &reader, campaign);
}

/// A game that plays the campaign goes on from the stored records and stores those of its own periods, with no
/// publisher beside it, however fast one turn follows another. The rows are the ones the save gives.
fn store_own_periods(
    runtime: &mut DurableMaterialRuntime,
    database: &mut Client,
    owner: &Config,
    reader: &ObserverEconomyReader,
    campaign: CampaignId,
) {
    runtime.store_own_records(owner);
    for _ in 16..=18 {
        super::advance_material_period(runtime);
    }
    let writer = MoneyJournalWriter::connect(owner).expect("journal writer");
    let start = Instant::now();
    while !reader
        .watch_journal_periods(
            campaign,
            PeriodWindow {
                first: 16,
                last: 18,
            },
        )
        .and_then(|mut watch| watch.wait(Duration::ZERO))
        .expect("read the coverage")
    {
        assert!(
            start.elapsed() < Duration::from_secs(120),
            "the game stores the records of its periods"
        );
        thread::sleep(Duration::from_millis(100));
    }
    for period in 16..=18 {
        let verified = writer
            .publish(reader, campaign, period)
            .expect("the save gives the same rows");
        assert!(!verified.changed, "period {period}");
    }
    let publisher = JournalQueue::connect(reader, &writer, Some(campaign))
        .expect("a publisher beside the game")
        .publish_batch()
        .expect("nothing is left to publish");
    assert_eq!(publisher, 0);
    let kept: Vec<i64> = database
        .query(
            "SELECT resolve_tick FROM babylon_state.labor_checkpoint_v1 WHERE campaign_id=$1 ORDER BY 1",
            &[campaign.as_uuid()],
        )
        .expect("the checkpoints")
        .iter()
        .map(|row| row.get(0))
        .collect();
    assert_eq!(kept, (6..=18).collect::<Vec<_>>());
}

/// A game that plays the campaign makes the full view of each period it closes, and readers find it as soon as the
/// period is committed. The view is the one the save gives, on every page.
/// Only a national game makes its views, so `runtime` plays one, from its opening.
pub(super) fn make_own_views(
    runtime: &mut DurableMaterialRuntime,
    observer: &Config,
    campaign: CampaignId,
) {
    let cache = std::env::temp_dir().join(format!("babylon-own-view-{}", std::process::id()));
    let views = SavedViews::at(cache.clone());
    runtime.make_own_views(Some(views.clone()));
    for _ in 1..=2 {
        super::advance_material_period(runtime);
    }
    let started = Instant::now();
    while views.is_made(campaign) {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "a view stands soon after its period is committed"
        );
        thread::sleep(Duration::from_millis(20));
    }
    super::saved_view::reads_as_the_save_does(&views, observer, campaign, 2);
    // Nothing is left for the publisher to save, and no other period's view stays.
    let reader = ObserverEconomyReader::connect(observer, ObserverVisibility::FullObserver)
        .expect("confined observer");
    assert_eq!(
        reader.newest_unsaved(&views, campaign).expect("the newest"),
        None
    );
    assert!(reader
        .saved_view(&views, campaign, 1)
        .expect("no file is damaged")
        .is_none());
    runtime.make_own_views(None);
    std::fs::remove_dir_all(&cache).expect("remove the test's own views");
}

fn check_publication_wakeup(
    worker: &mut Worker,
    database: &mut Client,
    runtime: &mut DurableMaterialRuntime,
    config: &Config,
    campaign: CampaignId,
) {
    use babylon_persistence::observer_reader::{ObserverEconomyReader, ObserverVisibility};
    use postgres::fallible_iterator::FallibleIterator as _;

    let reader = ObserverEconomyReader::connect(config, ObserverVisibility::FullObserver)
        .expect("confined observer");
    let window = PeriodWindow {
        first: 14,
        last: 15,
    };
    let mut wait = reader
        .watch_journal_periods(campaign, window)
        .expect("subscribe");
    assert!(!wait.wait(Duration::ZERO).expect("period 15 is missing"));
    database
        .batch_execute("NOTIFY babylon_economic_publication_v1")
        .expect("send an untrusted empty hint");
    assert!(!wait
        .wait(Duration::from_secs(1))
        .expect("reconcile hinted coverage"));
    database
        .batch_execute("LISTEN babylon_economic_publication_v1")
        .expect("register for writer commit");
    super::advance_material_period(runtime);
    worker.wait_for_period(database, campaign, 15);
    let notification = database
        .notifications()
        .timeout_iter(Duration::from_secs(2))
        .next()
        .expect("read writer notification")
        .expect("changed journal emits a committed hint");
    assert_eq!(notification.channel(), "babylon_economic_publication_v1");
    assert_eq!(notification.payload(), "");
    assert!(wait
        .wait(Duration::from_secs(1))
        .expect("marker and both periods are covered"));
    let mut after = reader
        .watch_journal_periods(campaign, window)
        .expect("late subscriber");
    assert!(after
        .wait(Duration::ZERO)
        .expect("a preexisting marker is visible immediately"));
}
