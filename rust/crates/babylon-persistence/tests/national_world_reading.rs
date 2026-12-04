//! The world read economy by economy on the game's own tick (PER-378): the counties, each region abroad and
//! the dependencies, each against its own first period, and what crosses each border. Read, never asserted.
//!
//! `WORLD_DEFINES` chooses the defines: `shipped` (the default, the world the game plays) or `rebuilt` (the
//! twelve-trade opening the country bench counts). `WORLD_PERIODS` sets how many closes (default 13).
//! `WORLD_OUT` names a file for the print; without it the print goes to standard output.
//!
//! `cargo test --release -p babylon-persistence --test national_world_reading -- --ignored --nocapture`
#[path = "support/world_reading.rs"]
mod world_reading;

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog};
use babylon_practice_contract::OrderedPracticeActionBatch;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world;
use babylon_tick::replay_session::ReplayCommitDisposition;
use world_reading::World;

const SHIPPED: &[u8] = include_bytes!("../../../../content/scenarios/national/defines.toml");
const REBUILT: &[u8] =
    include_bytes!("../../../../content/scenarios/national-rebuilt/defines.toml");

fn capture(defines: &[u8]) -> CapturedEconomicCatalog {
    let input = economic_catalog::national_catalog_input_for(defines).expect("the defines parse");
    CapturedEconomicCatalog::capture(input, None).expect("the national world captures")
}

fn session(capture: &CapturedEconomicCatalog) -> MaterialReplaySession<HypergraphStore> {
    CapturedEconomicCatalog::decode(capture.canonical_bytes(), capture.digest())
        .expect("reopen the captured inputs")
        .create_foundation(
            ReplaySessionId::try_from("world/reading").expect("stable campaign"),
            ReplaySeed::new(37),
        )
        .expect("the national foundation")
        .into_session()
        .expect("a typed replay session")
}

/// Close and publish one period as the game does: the organizer's ordinary period where the world has one,
/// else an observer-only period.
fn advance(live: &mut MaterialReplaySession<HypergraphStore>, world: &mut World) {
    let session = live.graph_session().session_identity().clone();
    let actions = if let Some(config) = live.material().organizer_config() {
        babylon_practice_contract::organizer_action_batch(
            config,
            live.material()
                .organizer_state()
                .expect("current organizer"),
            None,
            session,
        )
        .expect("an ordinary organizer period")
    } else {
        OrderedPracticeActionBatch::empty(session, live.completed_tick() + 1)
            .expect("an observer-only period")
    };
    let tick = live.prepare_advance(&actions).expect("a closed period");
    let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
        .expect("the period's receipts decode");
    live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
        Ok::<_, &str>(ReplayCommitDisposition::Committed)
    })
    .expect("the period publishes");
    world.close(
        live.material().state(),
        &receipts.labor_use,
        &receipts.wage_accruals,
        &receipts.production,
        &receipts.money_transfers,
    );
}

#[test]
#[ignore = "a long national run; read, never asserted"]
fn read_the_world_economy_by_economy_on_the_tick() {
    let which = std::env::var("WORLD_DEFINES").unwrap_or_else(|_| "shipped".into());
    let defines = match which.as_str() {
        "rebuilt" => REBUILT,
        _ => SHIPPED,
    };
    let periods: u64 = std::env::var("WORLD_PERIODS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(13);
    let capture = capture(defines);
    let mut live = session(&capture);
    let mut world = World::read(capture.opening(), live.catalog(), live.material().state());
    for _ in 0..periods {
        advance(&mut live, &mut world);
        eprintln!("world reading: closed period {}", live.completed_tick());
    }
    let text = world_reading::report(&world, &format!("tick-{which}"));
    match std::env::var("WORLD_OUT") {
        Ok(path) => std::fs::write(path, text).expect("the print writes"),
        Err(_) => println!("{text}"),
    }
}
