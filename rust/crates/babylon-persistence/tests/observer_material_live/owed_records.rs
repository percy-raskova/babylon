//! What a game still owed its records when it was stopped dead, made again when it is opened (ADR465 R7).
use super::support::DisposableTarget;
use babylon_persistence::identity::CampaignId;
use babylon_persistence::material_runtime::DurableMaterialRuntime;
use babylon_persistence::michigan_content::MichiganContentPreset;
use babylon_persistence::money_journal::{JournalQueue, MoneyJournalWriter};
use babylon_persistence::observer_reader::{ObserverEconomyReader, ObserverVisibility};
use postgres::{Config, NoTls};
use std::thread;
use std::time::{Duration, Instant};
use uuid::Uuid;

/// The periods of the campaign that have records.
fn recorded(database: &Config, campaign: CampaignId) -> Vec<i64> {
    database
        .connect(NoTls)
        .expect("the database")
        .query(
            "SELECT resolve_tick FROM babylon_state.money_journal_period_v1 WHERE campaign_id=$1 ORDER BY 1",
            &[campaign.as_uuid()],
        )
        .expect("the coverage")
        .iter()
        .map(|row| row.get(0))
        .collect()
}

fn wait_for(database: &Config, campaign: CampaignId, periods: &[i64]) {
    let started = Instant::now();
    while recorded(database, campaign) != periods {
        assert!(
            started.elapsed() < Duration::from_secs(120),
            "{:?} are recorded and not {periods:?}",
            recorded(database, campaign)
        );
        thread::sleep(Duration::from_millis(100));
    }
}

fn play(runtime: &mut DurableMaterialRuntime, periods: u64) {
    for _ in 0..periods {
        super::advance_material_period(runtime);
    }
}

#[test]
#[ignore = "requires the task-owned disposable PostgreSQL runtime"]
fn a_game_that_was_stopped_dead_makes_the_records_it_owed_when_it_is_opened() {
    let mut target = DisposableTarget::create();
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0465_0011));
    let foundation = MichiganContentPreset::FourWeekStandard
        .create_foundation(&crate::test_support::catalog())
        .expect("the Michigan game founds");
    let digest = foundation.digest();
    let mut runtime = DurableMaterialRuntime::create(&target.writer, campaign, foundation)
        .expect("its opening commits");
    super::install_reader_role(&target.writer).expect("reader grants");
    super::provision_observer_role(&target.writer).expect("observer grants");
    let observer = target.login("babylon_observer", "owedrecords");
    let open = || {
        DurableMaterialRuntime::open(&target.writer, campaign, digest)
            .expect("the save opens at its last period")
    };

    // Stopped before it had stored any: it makes them from the opening, and the next period doesn't get ahead of them.
    play(&mut runtime, 3);
    drop(runtime);
    assert_eq!(recorded(&target.writer, campaign), [] as [i64; 0]);
    let mut runtime = open();
    runtime.store_own_records(&target.writer);
    play(&mut runtime, 1);
    drop(runtime);
    assert_eq!(recorded(&target.writer, campaign), [1, 2, 3, 4]);

    // Stopped later: it goes on from the last records. They come without another turn.
    let mut runtime = open();
    play(&mut runtime, 2);
    drop(runtime);
    let mut runtime = open();
    runtime.store_own_records(&target.writer);
    wait_for(&target.writer, campaign, &[1, 2, 3, 4, 5, 6]);
    play(&mut runtime, 1);
    drop(runtime);
    assert_eq!(recorded(&target.writer, campaign), [1, 2, 3, 4, 5, 6, 7]);

    // The save gives the same rows.
    let reader = ObserverEconomyReader::connect(&observer, ObserverVisibility::FullObserver)
        .expect("confined observer");
    let writer = MoneyJournalWriter::connect(&target.writer).expect("journal writer");
    for period in 1..=7 {
        let verified = writer
            .publish(&reader, campaign, period)
            .expect("the save gives the same rows");
        assert!(!verified.changed, "period {period}");
    }

    // A game never owes more than three. A longer gap is its publisher's, which the running game leaves room for.
    let mut runtime = open();
    play(&mut runtime, 4);
    drop(runtime);
    let mut runtime = open();
    runtime.store_own_records(&target.writer);
    play(&mut runtime, 1);
    assert_eq!(recorded(&target.writer, campaign), [1, 2, 3, 4, 5, 6, 7]);
    let published = JournalQueue::connect(&reader, &writer, Some(campaign))
        .expect("a publisher beside the game")
        .publish_batch()
        .expect("the publisher makes them");
    assert_eq!(published, 5);
    play(&mut runtime, 1);
    drop(runtime);
    assert_eq!(
        recorded(&target.writer, campaign),
        (1..=13).collect::<Vec<_>>()
    );
}
