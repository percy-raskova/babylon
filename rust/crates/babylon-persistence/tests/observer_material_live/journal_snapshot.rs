//! A concurrent owner commit cannot give one journal period two material snapshots, and a turn that is saved beside
//! a publication never waits for its checks.
use crate::{
    CampaignId, CollectingSink, DisposableTarget, DurableMaterialRuntime, MichiganContentPreset,
    NoTls, ObserverEconomyError, ObserverEconomyReader, ObserverVisibility, Uuid,
};
use babylon_persistence::money_journal::{JournalError, MoneyJournalWriter};
use postgres::{Client, Transaction};
use std::thread;
use std::time::{Duration, Instant};

#[test]
#[ignore = "requires the task-owned disposable PostgreSQL runtime"]
fn journal_endpoint_reads_share_one_concurrent_snapshot() {
    let mut target = DisposableTarget::create();
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x739a));
    let foundation = MichiganContentPreset::FourWeekStandard
        .create_foundation(&crate::test_support::catalog())
        .expect("authored Michigan foundation");
    let mut runtime = DurableMaterialRuntime::create(&target.writer, campaign, foundation)
        .expect("create isolated campaign");
    crate::provision_observer_role(&target.writer).expect("full observer role");
    let observer = ObserverEconomyReader::connect(
        &target.login("babylon_observer", "snapshots"),
        ObserverVisibility::FullObserver,
    )
    .expect("bounded observer");
    let writer = MoneyJournalWriter::connect(&target.writer).expect("bounded journal writer");
    for period in 1..=2 {
        crate::advance_material_period(&mut runtime);
        assert!(
            writer
                .publish(&observer, campaign, period)
                .expect("initial period")
                .changed
        );
    }
    let mut owner = target
        .writer
        .connect(NoTls)
        .expect("disposable campaign owner");
    let mut guard = owner.transaction().expect("concurrent perturbation");
    // The prior journal checkpoint view never reads campaign. The canonical
    // foundation read does, after the repeatable-read transaction takes its snapshot.
    guard
        .batch_execute("LOCK TABLE babylon_state.campaign IN ACCESS EXCLUSIVE MODE")
        .expect("pause the canonical reader before it can export its snapshot");
    let original: Vec<u8> = guard
        .query_one(
            "SELECT receipt_storage_bytes FROM babylon_state.material_tick_v3
         WHERE campaign_id=$1 AND resolve_tick=2",
            &[campaign.as_uuid()],
        )
        .expect("original receipt package")
        .get(0);
    let (reached, concurrent) = thread::scope(|scope| {
        let publication = scope.spawn(|| writer.publish(&observer, campaign, 2));
        let reached = reader_has_snapshot(&mut guard, || publication.is_finished());
        if reached {
            let damaged: &[u8] = &[0];
            set_receipt(&mut guard, campaign, damaged);
            guard
                .commit()
                .expect("commit while original observer snapshot is live");
        } else {
            guard.rollback().expect("release the reader on failure");
        }
        (reached, publication.join().expect("publisher completes"))
    });
    assert!(
        reached,
        "the authenticated reader waited with an assigned snapshot"
    );
    let fresh = writer.publish(&observer, campaign, 2);
    let mut restore = owner.transaction().expect("restore original bytes");
    set_receipt(&mut restore, campaign, &original);
    restore
        .commit()
        .expect("restore disposable campaign source");
    assert!(
        !concurrent
            .expect("both endpoints see the original complete close")
            .changed
    );
    assert_eq!(
        fresh,
        Err(JournalError::Observer(
            ObserverEconomyError::InvalidProjection
        ))
    );
    assert!(
        !writer
            .publish(&observer, campaign, 2)
            .expect("exact source restoration")
            .changed
    );
}

fn reader_has_snapshot(guard: &mut Transaction<'_>, finished: impl Fn() -> bool) -> bool {
    let until = Instant::now() + Duration::from_secs(25);
    loop {
        // A catalog statistics snapshot otherwise persists until the owner's
        // transaction ends. Wait for the real lock request and assigned xmin.
        guard
            .query_one("SELECT pg_catalog.pg_stat_clear_snapshot()", &[])
            .expect("refresh backend activity");
        let blocked: bool = guard
            .query_one(
                "SELECT EXISTS (
                 SELECT 1 FROM pg_catalog.pg_locks l
                 JOIN pg_catalog.pg_stat_activity a ON a.pid = l.pid
                 WHERE l.relation = 'babylon_state.campaign'::regclass
                   AND NOT l.granted AND l.mode = 'AccessShareLock'
                   AND a.datname = current_database() AND a.backend_xmin IS NOT NULL
                   AND pg_catalog.pg_backend_pid() = ANY(pg_catalog.pg_blocking_pids(l.pid))
             )",
                &[],
            )
            .expect("read real snapshot and lock state")
            .get(0);
        if blocked || finished() || Instant::now() >= until {
            return blocked;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn set_receipt(tx: &mut Transaction<'_>, campaign: CampaignId, bytes: &[u8]) {
    assert_eq!(
        tx.execute(
            "UPDATE babylon_state.material_tick_v3 SET receipt_storage_bytes=$2
         WHERE campaign_id=$1 AND resolve_tick=2",
            &[campaign.as_uuid(), &bytes],
        )
        .expect("replace one disposable receipt package"),
        1
    );
}

/// A turn or an order waits no more than five seconds for its campaign's row, and the checks at the end of a
/// publication can take longer, because they read every period that keeps its detail. The records held that row
/// meanwhile, so a turn played straight on was refused.
#[test]
#[ignore = "requires the task-owned disposable PostgreSQL runtime"]
fn a_turn_is_saved_while_the_records_of_the_last_one_are_still_held_up() {
    let mut target = DisposableTarget::create();
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x739b));
    let foundation = MichiganContentPreset::FourWeekStandard
        .create_foundation(&crate::test_support::catalog())
        .expect("authored Michigan foundation");
    let mut runtime = DurableMaterialRuntime::create(&target.writer, campaign, foundation)
        .expect("create isolated campaign");
    crate::provision_observer_role(&target.writer).expect("full observer role");
    let observer = ObserverEconomyReader::connect(
        &target.login("babylon_observer", "held"),
        ObserverVisibility::FullObserver,
    )
    .expect("bounded observer");
    let writer = MoneyJournalWriter::connect(&target.writer).expect("bounded journal writer");
    crate::advance_material_period(&mut runtime);
    let next = runtime
        .next_action_batch()
        .expect("the second period's actions");
    let mut owner = target.writer.connect(NoTls).expect("disposable owner");
    let mut guard = owner.transaction().expect("the test's own hold");
    // The publication comes for the turn's row after all its writing, once it has asked for the campaign's.
    guard
        .query_one(
            "SELECT 1 FROM babylon_state.tick_commit WHERE campaign_id=$1 AND resolve_tick=1 FOR UPDATE",
            &[campaign.as_uuid()],
        )
        .expect("hold the publication up");
    let mut order = target.writer.connect(NoTls).expect("an order's connection");
    let (reached, ordered, saved, held, published) = thread::scope(|scope| {
        let publication = scope.spawn(|| writer.publish(&observer, campaign, 1));
        // Nothing here may panic: the publication waits until the test lets it go.
        let reached = publication_waits(&mut order, || publication.is_finished());
        let ordered = order.query_one(
            "SELECT campaign_id FROM babylon_state.material_campaign_foundation_v3
             WHERE campaign_id=$1::uuid FOR NO KEY UPDATE NOWAIT",
            &[campaign.as_uuid()],
        );
        let saved = runtime.advance_and_commit(&mut CollectingSink::default(), &next);
        let held = !publication.is_finished();
        drop(guard);
        let published = publication.join().expect("publisher completes");
        (reached, ordered, saved, held, published)
    });
    assert!(reached, "the publication waits: {published:?}");
    assert!(ordered.is_ok(), "an order has the row: {:?}", ordered.err());
    assert!(saved.is_ok(), "the turn is saved: {:?}", saved.err());
    assert!(held, "the records were still held up");
    assert!(published.expect("the first period").changed);
    assert!(
        writer
            .publish(&observer, campaign, 2)
            .expect("the turn that was saved meanwhile")
            .changed
    );
}

fn publication_waits(client: &mut Client, finished: impl Fn() -> bool) -> bool {
    let until = Instant::now() + Duration::from_secs(25);
    loop {
        let waits: bool = client
            .query_one(
                "SELECT EXISTS (SELECT 1 FROM pg_catalog.pg_stat_activity
                 WHERE datname=current_database() AND wait_event_type='Lock' AND query LIKE '%FOR SHARE OF%')",
                &[],
            )
            .expect("read what the backends wait for")
            .get(0);
        if waits || finished() || Instant::now() >= until {
            return waits;
        }
        thread::sleep(Duration::from_millis(10));
    }
}
