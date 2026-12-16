//! The shipped national game with its county's debt in a database (ADR362).
//!
//! The launcher's `national-world` preset is created through the runtime session's own protocol in its own
//! disposable database. The game's policy turns `[credit.public_debt]` on, so its state holds Wayne's debt book
//! from the opening and is of a version that carries the books. The game is then played for three periods as the
//! session plays them, and reopened after each: every reopening must reach the committed tick, world and
//! register, and must hold the debt book the close committed. The last reopening is the session's own.
//!
//! The full observer then reads the hours of the committed periods. That read folds the stored hours ledger over
//! each period, and the game's households buy beyond their need from the first close, so the ledger must read
//! their wants. The money journal of these periods is not published here: its company and site statements
//! refuse the game's opening until they carry the advances on equipment and the claims on the county.
//!
//! By the last close the county has repaid part of what it owed, so the store has also written a debt book that
//! is no longer the opening's. The run takes about ten minutes, so the test is ignored and belongs to the
//! `county_debt` live focus of `tools/run_rust_postgres.sh`, which is local only; the `reader` focus skips it.
use super::support::DisposableTarget;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_material_circuit::{CircuitAccounting, DebtBook, PublicAccountId};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::material_runtime::DurableMaterialRuntime;
use babylon_persistence::observer_reader::{ObserverEconomyReader, ObserverVisibility};
use babylon_persistence::runtime_session::{
    self, RuntimeSessionPreset, RuntimeSessionRequest, RuntimeSessionResponse, RuntimeSessionScope,
    RuntimeSessionTail, RuntimeSessionTarget, RUNTIME_SESSION_PROTOCOL_VERSION,
};
use postgres::{Config, NoTls};
use std::io::Cursor;
use std::path::Path;
use std::time::Instant;
use uuid::Uuid;

/// Enough periods for the county's book to change: it first repays principal in the second.
const PERIODS: u64 = 3;

fn campaign() -> CampaignId {
    CampaignId::from_uuid(Uuid::from_u128(0x0026_1215_deb7))
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(text, "{byte:02x}").expect("writing to a string cannot fail");
    }
    text
}

/// One session of the runtime's protocol, as the launcher speaks it: the switch to `target`, then the stop.
/// Returns the foundation and the durable tail the session was ready at.
fn session(config: &Config, target: RuntimeSessionTarget) -> (String, RuntimeSessionTail) {
    let scope = RuntimeSessionScope {
        epoch: 1,
        campaign_id: Some(campaign().as_uuid().to_string()),
    };
    let requests = [
        RuntimeSessionRequest::Switch {
            protocol_version: RUNTIME_SESSION_PROTOCOL_VERSION,
            request_id: 1,
            scope: RuntimeSessionScope::default(),
            target,
        },
        RuntimeSessionRequest::Stop {
            protocol_version: RUNTIME_SESSION_PROTOCOL_VERSION,
            request_id: 2,
            scope,
        },
    ];
    let mut lines = Vec::new();
    for request in &requests {
        serde_json::to_writer(&mut lines, request).expect("the request serializes");
        lines.push(b'\n');
    }
    let mut output = Vec::new();
    // National presets read their captured sources, not the Michigan parameter file.
    let ended = runtime_session::run_runtime_session(
        config,
        Path::new("/dev/null"),
        Cursor::new(lines),
        &mut output,
    );
    let responses = std::str::from_utf8(&output)
        .expect("the session writes text")
        .lines()
        .map(|line| {
            serde_json::from_str::<RuntimeSessionResponse>(line)
                .expect("a reply of the current protocol")
        })
        .collect::<Vec<_>>();
    let ready = responses.iter().find_map(|response| match response {
        RuntimeSessionResponse::Ready {
            foundation_digest,
            organizer,
            tail,
            ..
        } => Some((foundation_digest.clone(), *organizer, tail.clone())),
        _ => None,
    });
    let Some((foundation, organizer, tail)) = ready else {
        panic!("the session did not make the national game ready: {responses:#?}")
    };
    assert!(organizer, "the national game is playable");
    assert!(
        matches!(
            responses.last(),
            Some(RuntimeSessionResponse::Stopped { request_id: 2, .. })
        ),
        "the session stops cleanly: {responses:#?}"
    );
    assert_eq!(ended, Ok(()), "the session ends without a refusal");
    (foundation, tail)
}

/// The stored foundation's digest, which a reopening must name.
fn stored_foundation(config: &Config) -> [u8; 32] {
    let mut client = config
        .connect(NoTls)
        .expect("the owned database accepts the connection");
    client
        .query_one(
            "SELECT foundation_sha256 FROM babylon_state.material_campaign_foundation_v3 \
             WHERE campaign_id=$1::uuid",
            &[campaign().as_uuid()],
        )
        .expect("the campaign's foundation is stored once")
        .get::<_, &[u8]>(0)
        .try_into()
        .expect("a SHA-256 digest")
}

/// The stored size of one period's register.
fn stored_register_bytes(config: &Config, tick: u64) -> i32 {
    let mut client = config
        .connect(NoTls)
        .expect("the owned database accepts the connection");
    client
        .query_one(
            "SELECT pg_catalog.octet_length(register_storage_bytes) \
             FROM babylon_state.material_tick_v3 WHERE campaign_id=$1::uuid AND resolve_tick=$2",
            &[
                campaign().as_uuid(),
                &i64::try_from(tick).expect("a small tick"),
            ],
        )
        .expect("the period's row is stored once")
        .get(0)
}

/// The game's debt books, which must be Wayne's one book with its creditors' claims.
fn county_books(runtime: &DurableMaterialRuntime) -> Vec<DebtBook> {
    let register = runtime.session().material();
    let CircuitAccounting::Monetary(economy) = &register.state().accounting else {
        panic!("the game keeps money")
    };
    let books = economy.financial.debt_books.clone();
    let wayne = PublicAccountId::from_bytes(
        register
            .city_pd()
            .expect("the game has City PD")
            .config
            .public_account_id,
    );
    assert_eq!(books.len(), 1, "Wayne alone keeps a debt book");
    assert_eq!(books[0].account, wayne, "the book is Wayne's");
    assert!(
        !books[0].claims.is_empty(),
        "Wayne owes its businesses from the opening"
    );
    assert!(
        books[0].owed().expect("the claims add").micro_units() > 0,
        "Wayne owes money"
    );
    books
}

/// One period as the session plays it, committed and then reopened: the reopened game must be at the committed
/// tick, world and register and must hold the committed debt book. Returns the reopened game, its world and its
/// debt books.
fn period(
    mut runtime: DurableMaterialRuntime,
    writer: &Config,
    digest: [u8; 32],
    tick: u64,
) -> (DurableMaterialRuntime, [u8; 32], Vec<DebtBook>) {
    let actions = runtime
        .next_action_batch()
        .expect("an ordinary organizer period");
    let started = Instant::now();
    let identity = runtime
        .advance_and_commit(&mut CollectingSink::default(), &actions)
        .unwrap_or_else(|error| panic!("period {tick} is not committed: {error:?}"));
    let committed = started.elapsed();
    assert_eq!(identity.resolve_tick(), tick);
    let world = identity.result_world_hash();
    let register = runtime.session().material().digest();
    let books = county_books(&runtime);
    drop(runtime);
    let started = Instant::now();
    let runtime = DurableMaterialRuntime::open(writer, campaign(), digest)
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
    assert_eq!(
        county_books(&runtime),
        books,
        "the reopened debt book is the committed one"
    );
    println!(
        "COUNTY DEBT DB {tick}: committed in {committed:?}, reopened in {:?}, stored register {} bytes, owed {} micros at {} bps",
        started.elapsed(),
        stored_register_bytes(writer, tick),
        books[0].owed().expect("the claims add").micro_units(),
        books[0].rate_bps
    );
    (runtime, world, books)
}

/// The hours of the committed periods as the full observer reads them, each folded on the one before.
fn hours_read(observer: &ObserverEconomyReader) {
    let started = Instant::now();
    let hours = observer
        .recorded_labor_window(campaign(), 1, PERIODS)
        .expect("the full observer reads committed periods")
        .collect::<Result<Vec<_>, _>>()
        .unwrap_or_else(|error| {
            panic!("the hours of the committed periods are refused: {error:?}")
        });
    assert_eq!(
        hours.iter().map(|period| period.tick).collect::<Vec<_>>(),
        (1..=PERIODS).collect::<Vec<_>>(),
        "every committed period is read once, in order"
    );
    for period in &hours {
        assert!(
            period.labor.direct_micro_hours > 0,
            "period {} worked hours",
            period.tick
        );
    }
    println!(
        "COUNTY DEBT DB: the hours of {PERIODS} periods read in {:?}",
        started.elapsed()
    );
}

#[test]
#[ignore = "requires the task-owned disposable PostgreSQL runtime; about a quarter of an hour"]
fn the_national_game_with_county_debt_is_created_played_and_reopened() {
    let mut target = DisposableTarget::create();
    super::provision_observer_role(&target.writer).expect("observer grants");
    let observer_config = target.login("babylon_observer", "countydebt");
    let observer =
        ObserverEconomyReader::connect(&observer_config, ObserverVisibility::FullObserver)
            .expect("observer target");
    let started = Instant::now();
    let (foundation, tail) = session(
        &target.writer,
        RuntimeSessionTarget::New {
            campaign_id: campaign().as_uuid().to_string(),
            preset: RuntimeSessionPreset::NationalWorld,
        },
    );
    assert_eq!(
        tail,
        RuntimeSessionTail {
            resolve_tick: 0,
            tick_content_hash: None,
            world_hash: None,
        },
        "a new game has no committed period"
    );
    let digest = stored_foundation(&target.writer);
    assert_eq!(
        hex(&digest),
        foundation,
        "the session names the stored foundation"
    );
    println!("COUNTY DEBT DB: created in {:?}", started.elapsed());
    let started = Instant::now();
    let mut runtime = DurableMaterialRuntime::open(&target.writer, campaign(), digest)
        .expect("the created game is reopened at its opening");
    assert_eq!(runtime.session().completed_tick(), 0);
    let opening = county_books(&runtime);
    println!(
        "COUNTY DEBT DB 0: reopened in {:?}, {} claims, owed {} micros at {} bps",
        started.elapsed(),
        opening[0].claims.len(),
        opening[0].owed().expect("the claims add").micro_units(),
        opening[0].rate_bps
    );
    let mut world = [0_u8; 32];
    let mut latest = opening.clone();
    for tick in 1..=PERIODS {
        (runtime, world, latest) = period(runtime, &target.writer, digest, tick);
    }
    drop(runtime);
    assert_ne!(
        latest, opening,
        "the periods change the book, so the store has written one that is not the opening's"
    );
    hours_read(&observer);
    let (reopened, tail) = session(
        &target.writer,
        RuntimeSessionTarget::Open {
            campaign_id: campaign().as_uuid().to_string(),
        },
    );
    assert_eq!(reopened, foundation, "the session reopens the same game");
    assert_eq!(tail.resolve_tick, PERIODS);
    assert_eq!(
        tail.world_hash,
        Some(hex(&world)),
        "the session reopens the last committed world"
    );
    println!("COUNTY DEBT DB PASS: {PERIODS} periods created, committed and reopened");
}
