//! The adjusted country in a database (PER-371): the rebuilt national scenario with
//! `[economy_adjustment]` on is created in its own disposable database, played for three periods and
//! reopened after each.
//!
//! Each close is committed by `advance_and_commit`, so the register, the receipts of format 23 and
//! the period's lookup are written as a campaign writes them; each reopening reads them back and
//! must reach the same tick, world hash and register. The bills between businesses (ADR398) are then read
//! back through the full observer. A Wayne workplace's stock card in the final saved full view must
//! agree with the reopened inventory and committed plans. The `adjusted_country` focus of
//! `tools/run_rust_postgres.sh` selects this test in its own disposable database.
#[path = "stock_reading.rs"]
mod stock_reading;

use self::stock_reading::Reopened;
use super::support::DisposableTarget;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::material_runtime::{DurableMaterialRuntime, MaterialRuntimeFoundation};
use babylon_persistence::observer_reader::{ObserverEconomyReader, ObserverVisibility, SavedViews};
use postgres::NoTls;
use std::time::Instant;
use uuid::Uuid;

/// By the third close the country has wants, benefits, moves between places and a returned advance.
const PERIODS: u64 = 3;

fn campaign() -> CampaignId {
    CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7037))
}

fn foundation() -> MaterialRuntimeFoundation {
    let input = economic_catalog::national_game_catalog_input();
    CapturedEconomicCatalog::capture_national_campaign(input, campaign())
        .expect("the national campaign")
        .create_foundation(
            ReplaySessionId::try_from("adjusted/national-database").expect("session identity"),
            ReplaySeed::new(319),
        )
        .expect("the adjusted country builds the foundation")
}

/// The stored sizes of one period's three columns, read from the database. The receipts' package must
/// open with the domain of format 23.
fn stored_sizes(target: &DisposableTarget, tick: u64) -> (i32, i32, i32) {
    let mut client = target
        .writer
        .connect(NoTls)
        .expect("the owned database accepts the connection");
    let row = client
        .query_one(
            "SELECT pg_catalog.octet_length(register_storage_bytes), \
             pg_catalog.octet_length(receipt_storage_bytes), \
             pg_catalog.octet_length(lookup_delta_bytes), \
             pg_catalog.substring(receipt_storage_bytes, 1, 24) \
             FROM babylon_state.material_tick_v3 WHERE campaign_id=$1::uuid AND resolve_tick=$2",
            &[
                campaign().as_uuid(),
                &i64::try_from(tick).expect("a small tick"),
            ],
        )
        .expect("the period's row is stored once");
    // Format 23 carries the opening's records; format 24 adds what the period's orders did
    // (a3e38b75d), and a period with organizer orders is stored in it.
    let header = row.get::<_, &[u8]>(3);
    assert!(
        header == b"BabylonReceiptStorageV6\0" || header == b"BabylonReceiptStorageV7\0",
        "the stored receipts are of format 23 or 24: {header:?}"
    );
    (row.get(0), row.get(1), row.get(2))
}

/// What the workplace and county pages show of the bills at a committed close: the country's sum is what
/// the register holds, and the largest debtor's own page names makers that sold to it for the same sum.
fn check_bills_and_stock(
    target: &mut DisposableTarget,
    tick: u64,
    views: &SavedViews,
    stock: &Reopened,
) {
    super::install_reader_role(&target.writer).expect("reader grants");
    super::provision_observer_role(&target.writer).expect("observer grants");
    let config = target.login("babylon_observer", "billsobserver");
    let observer = ObserverEconomyReader::connect(&config, ObserverVisibility::FullObserver)
        .expect("the full observer target is bounded");
    let mut cursor = None;
    let payments = observer
        .committed_economic_payments_with_cursor(campaign(), tick, &mut cursor)
        .expect("the committed close");
    let cursor = cursor.as_ref().expect("the full observer's cursor");
    let foundation = cursor
        .admission_handle()
        .expect("the admitted catalog")
        .digest();
    let hash = *payments.source.identity.tick_content_hash().as_bytes();
    let all = cursor
        .all_bills_for_frame(campaign(), tick, foundation, hash)
        .expect("the country's bills");
    assert!(
        all.sold_micros > 0 && all.owed_micros > 0,
        "businesses bought on bills in the period: {all:?}"
    );
    let debtor = all.largest.first().expect("a business that owes");
    let own = cursor
        .site_bills_for_frame(campaign(), tick, debtor.site_id, foundation, hash)
        .expect("the largest debtor's own page");
    let owed: i128 = own
        .owes
        .iter()
        .map(|row| row.due_micros + row.overdue_micros)
        .sum();
    assert_eq!(owed, debtor.due_micros + debtor.overdue_micros);
    println!(
        "ADJUSTED DB BILLS {tick}: {} businesses owe {} micro-dollars to {}, {} sold on bills in the period",
        all.debtors, all.owed_micros, all.creditors, all.sold_micros
    );
    stock.check(&observer, views, &payments.source);
}

#[test]
#[ignore = "requires the task-owned disposable PostgreSQL runtime; about a quarter of an hour"]
fn the_adjusted_country_is_created_played_and_reopened() {
    let mut target = DisposableTarget::create();
    let started = Instant::now();
    let foundation = foundation();
    let digest = foundation.digest();
    println!("ADJUSTED DB: foundation built in {:?}", started.elapsed());
    let started = Instant::now();
    let mut runtime = DurableMaterialRuntime::create(&target.writer, campaign(), foundation)
        .expect("the adjusted country is created in the owned database");
    println!("ADJUSTED DB OPEN: created in {:?}", started.elapsed());
    let folder = std::env::temp_dir().join(format!("babylon-trade-stocks-{}", std::process::id()));
    std::fs::create_dir(&folder).expect("a fresh folder for this test's view");
    let views = SavedViews::at(folder.clone());
    for tick in 1..=PERIODS {
        if tick == PERIODS {
            runtime.make_own_views(Some(views.clone()));
        }
        let actions = runtime
            .next_action_batch()
            .expect("an ordinary organizer period");
        let started = Instant::now();
        let identity = runtime
            .advance_and_commit(&mut CollectingSink::default(), &actions)
            .unwrap_or_else(|error| panic!("period {tick} is not committed: {error:?}"));
        let committed = started.elapsed();
        assert_eq!(identity.resolve_tick(), tick);
        let world = runtime
            .session()
            .current_world_hash()
            .expect("the committed session publishes a world hash");
        assert_eq!(identity.result_world_hash(), world);
        let register = runtime.session().material().digest();
        let (register_bytes, receipt_bytes, lookup_bytes) = stored_sizes(&target, tick);
        drop(runtime);
        let started = Instant::now();
        runtime = DurableMaterialRuntime::open(&target.writer, campaign(), digest)
            .unwrap_or_else(|error| panic!("period {tick} is not reopened: {error:?}"));
        assert_eq!(runtime.session().completed_tick(), tick);
        assert_eq!(
            runtime
                .session()
                .current_world_hash()
                .expect("the reopened session publishes a world hash"),
            world,
            "the reopened world is the committed one"
        );
        assert_eq!(
            runtime.session().material().digest(),
            register,
            "the reopened register is the committed one"
        );
        println!(
            "ADJUSTED DB {tick}: committed in {committed:?}, reopened in {:?}, stored register {register_bytes} bytes, receipts {receipt_bytes} bytes, lookup {lookup_bytes} bytes",
            started.elapsed()
        );
    }
    let stock = Reopened::from_game(&runtime);
    drop(runtime);
    check_bills_and_stock(&mut target, PERIODS, &views, &stock);
    std::fs::remove_dir_all(folder).expect("remove this test's view");
    println!("ADJUSTED DB PASS: {PERIODS} periods created, committed and reopened");
}
