//! The shipped national game with its county's debt in a database (ADR362).
//!
//! The launcher's `national-world` preset is created through the runtime session's own protocol in its own
//! disposable database. The game's policy turns `[credit.public_debt]` on, so its state holds Wayne's debt book
//! from the opening and is of a version that carries the books. The game is then played for three periods as the
//! session plays them, and reopened after each: every reopening must reach the committed tick, world and
//! register, and must hold the debt book the close committed. The last reopening is the session's own.
//!
//! Each committed period is then read as the observer session reads it: its money journal is published. The
//! journal's site and company statements must carry the advances on equipment the game opens with (PER-379)
//! and the lenders' claims on the county (ADR362), or they refuse the game's opening and no period is
//! published. The stored journal must then hold the county's repayment under its own purpose, and a lender's
//! stored statement must hold its claim. The full observer also reads the hours of the committed periods. That
//! read folds the stored hours ledger over each period, and the game's households buy beyond their need from
//! the first close, so the ledger must read their wants.
//!
//! By the last close the county has repaid part of what it owed, so the store has also written a debt book that
//! is no longer the opening's. The run takes about twenty minutes, so the test is ignored and belongs to the
//! `county_debt` live focus of `tools/run_rust_postgres.sh`, which is local only; the `reader` focus skips it.
use super::support::DisposableTarget;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{CircuitAccounting, DebtBook, DebtClaim, PublicAccountId};
use babylon_persistence::company_statements::CompanyBalance;
use babylon_persistence::identity::CampaignId;
use babylon_persistence::material_runtime::DurableMaterialRuntime;
use babylon_persistence::money_journal::MoneyJournalWriter;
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
/// The last period that closes with Wayne in debt. It opens owing half a billion dollars, and its cash beyond one
/// period of its rows repays that in two (ADR362 R3).
const OWING: u64 = 2;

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
        None,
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

/// The game's debt books, Wayne's first with its creditors' claims. The governments of the twelve regions abroad keep
/// one each beside it (ADR471), which the first period opens.
fn county_books(runtime: &DurableMaterialRuntime) -> Vec<DebtBook> {
    let register = runtime.session().material();
    let CircuitAccounting::Monetary(economy) = &register.state().accounting else {
        panic!("the game keeps money")
    };
    let mut books = economy.financial.debt_books.clone();
    let wayne = PublicAccountId::from_bytes(
        register
            .city_pd()
            .expect("the game has City PD")
            .config
            .public_account_id,
    );
    let expected = match runtime.session().completed_tick() {
        0 => (1, "Wayne County's alone"),
        _ => (13, "the twelve regions' and Wayne County's"),
    };
    assert_eq!(books.len(), expected.0, "{}", expected.1);
    books.sort_by_key(|book| book.account != wayne);
    assert_eq!(books[0].account, wayne, "Wayne keeps a book");
    assert!(
        books[1..].iter().all(|book| book.account != wayne),
        "Wayne keeps one book"
    );
    let owes = runtime.session().completed_tick() <= OWING;
    assert_eq!(
        !books[0].claims.is_empty(),
        owes,
        "Wayne owes its businesses from the opening, until its idle cash has repaid them"
    );
    assert_eq!(
        books[0].owed().expect("the claims add").micro_units() > 0,
        owes,
        "Wayne owes money as long as a claim stands"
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

/// The period's journal, published as the observer session's publisher publishes it.
fn published(observer: &ObserverEconomyReader, journal: &MoneyJournalWriter, tick: u64) {
    let started = Instant::now();
    let report = journal
        .publish(observer, campaign(), tick)
        .unwrap_or_else(|error| panic!("the journal of period {tick} is refused: {error:?}"));
    assert_eq!(report.period, tick);
    assert!(report.changed, "the period's journal is new");
    assert!(report.movement_count > 0, "the period moved money");
    println!(
        "COUNTY DEBT DB {tick}: journal of {} movements published in {:?}",
        report.movement_count,
        started.elapsed()
    );
}

/// What a claim's holder is owed: principal, arrears and the interest charged.
fn owed(claim: &DebtClaim) -> Currency {
    claim
        .principal
        .checked_add(claim.arrears)
        .and_then(|sum| sum.checked_add(claim.due))
        .expect("the claim adds")
}

/// The stored journal's totals of the county's debt, as (period, purpose, movements, micro-dollars).
fn stored_debt_totals(writer: &Config) -> Vec<(i64, String, i64, String)> {
    let mut client = writer
        .connect(NoTls)
        .expect("the owned database accepts the connection");
    client
        .query(
            "SELECT resolve_tick, purpose, movement_count, amount_micros::text \
             FROM babylon_state.money_movement_total_v1 \
             WHERE campaign_id=$1::uuid AND purpose LIKE 'public_debt_%' \
             ORDER BY resolve_tick, purpose",
            &[campaign().as_uuid()],
        )
        .expect("the stored totals are read")
        .iter()
        .map(|row| (row.get(0), row.get(1), row.get(2), row.get(3)))
        .collect()
}

/// The published journal holds the county's debt: its repayment under its own purpose, and on the stored
/// statement of its first lender the claim the debt book held before and after the close of `OWING`.
fn the_journal_holds_the_debt(
    observer: &ObserverEconomyReader,
    writer: &Config,
    before: &[DebtBook],
    after: &[DebtBook],
) {
    let totals = stored_debt_totals(writer);
    for (tick, purpose, movements, micros) in &totals {
        println!("COUNTY DEBT DB {tick}: {purpose}, {movements} movements, {micros} micros");
    }
    assert!(
        totals.iter().any(|(tick, purpose, movements, _)| *tick == 2
            && purpose == "public_debt_repayment"
            && *movements > 0),
        "the stored journal of period 2 holds the county's repayment: {totals:?}"
    );
    let holder = before[0].claims[0].holder;
    let closing = after[0]
        .claims
        .iter()
        .find(|claim| claim.holder == holder)
        .map_or(Currency::from_micro_units(0), owed);
    let statement = observer
        .published_site_period(campaign(), OWING, holder)
        .expect("the lender's published period")
        .statement
        .expect("the game keeps monetary books");
    assert_eq!(
        statement.opening.public_debt_held,
        owed(&before[0].claims[0]),
        "the lender's stored statement opens holding its claim on the county"
    );
    assert_eq!(
        statement.closing.public_debt_held, closing,
        "and closes holding what the county still owes it"
    );
    let companies = observer
        .published_company_period_statements(campaign(), OWING)
        .expect("the published company books")
        .companies;
    let held = |line: fn(&CompanyBalance) -> Currency| {
        companies
            .iter()
            .map(|company| line(&company.subsidiaries.closing).micro_units())
            .sum::<i128>()
    };
    assert!(
        held(|books| books.public_debt) > 0,
        "the stored books of the lenders' companies hold the county's debt"
    );
    assert!(
        held(|books| books.advances) > 0,
        "the stored books of the buyers' companies hold their advances on equipment"
    );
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
#[ignore = "requires the task-owned disposable PostgreSQL runtime; about twenty minutes"]
fn the_national_game_with_county_debt_is_created_played_and_reopened() {
    let mut target = DisposableTarget::create();
    super::provision_observer_role(&target.writer).expect("observer grants");
    let observer_config = target.login("babylon_observer", "countydebt");
    let observer =
        ObserverEconomyReader::connect(&observer_config, ObserverVisibility::FullObserver)
            .expect("observer target");
    let journal = MoneyJournalWriter::connect(&target.writer).expect("owner target");
    let started = Instant::now();
    let (foundation, tail) = session(
        &target.writer,
        RuntimeSessionTarget::New {
            campaign_id: campaign().as_uuid().to_string(),
            preset: RuntimeSessionPreset::NationalWorld,
            seed: None,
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
    let mut before = opening.clone();
    for tick in 1..=PERIODS {
        before = latest;
        (runtime, world, latest) = period(runtime, &target.writer, digest, tick);
        published(&observer, &journal, tick);
        if tick == OWING {
            the_journal_holds_the_debt(&observer, &target.writer, &before, &latest);
        }
    }
    drop(runtime);
    assert_ne!(
        latest[0], opening[0],
        "the periods change Wayne's book, so the store has written one that is not the opening's"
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
