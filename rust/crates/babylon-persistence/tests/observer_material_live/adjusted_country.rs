//! The adjusted country in a database (PER-371): the rebuilt national scenario with
//! `[economy_adjustment]` on is created in its own disposable database, played for three periods and
//! reopened after each.
//!
//! Each close is committed by `advance_and_commit`, so the register, the receipts of format 23 and
//! the period's lookup are written as a campaign writes them; each reopening reads them back and
//! must reach the same tick, world hash and register. The run takes about a quarter of an hour, so
//! the test is ignored and belongs to the `adjusted_country` live focus of
//! `tools/run_rust_postgres.sh`, which is local only.
use super::support::DisposableTarget;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::material_runtime::{DurableMaterialRuntime, MaterialRuntimeFoundation};
use postgres::NoTls;
use std::time::Instant;
use uuid::Uuid;

const DEFINES: &[u8] =
    include_bytes!("../../../../../content/scenarios/national-rebuilt/defines.toml");
const OPENING_CUSTOM: &[u8] =
    include_bytes!("../../../../../content/scenarios/national-rebuilt/opening-custom.toml");

/// By the third close the country has wants, benefits, moves between places and a returned advance.
const PERIODS: u64 = 3;

fn campaign() -> CampaignId {
    CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7037))
}

fn foundation() -> MaterialRuntimeFoundation {
    let mut text = DEFINES.to_vec();
    text.push(b'\n');
    text.extend_from_slice(OPENING_CUSTOM);
    text.extend_from_slice(b"\n[economy_adjustment]\nenabled = true\n");
    let input = economic_catalog::national_catalog_input_for(&text)
        .expect("the defines, the side file and the setting parse");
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
             pg_catalog.substring(receipt_storage_bytes FROM 1 FOR 24) \
             FROM babylon_state.material_tick_v3 WHERE campaign_id=$1::uuid AND resolve_tick=$2",
            &[
                campaign().as_uuid(),
                &i64::try_from(tick).expect("a small tick"),
            ],
        )
        .expect("the period's row is stored once");
    assert_eq!(
        row.get::<_, &[u8]>(3),
        b"BabylonReceiptStorageV6\0",
        "the stored receipts are of format 23"
    );
    (row.get(0), row.get(1), row.get(2))
}

#[test]
#[ignore = "requires the task-owned disposable PostgreSQL runtime; about a quarter of an hour"]
fn the_adjusted_country_is_created_played_and_reopened() {
    let target = DisposableTarget::create();
    let started = Instant::now();
    let foundation = foundation();
    let digest = foundation.digest();
    println!("ADJUSTED DB: foundation built in {:?}", started.elapsed());
    let started = Instant::now();
    let mut runtime = DurableMaterialRuntime::create(&target.writer, campaign(), foundation)
        .expect("the adjusted country is created in the owned database");
    println!("ADJUSTED DB OPEN: created in {:?}", started.elapsed());
    for tick in 1..=PERIODS {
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
    println!("ADJUSTED DB PASS: {PERIODS} periods created, committed and reopened");
}
