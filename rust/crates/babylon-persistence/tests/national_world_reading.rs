//! The world read economy by economy on the game's own tick (PER-378): the counties, each region abroad and
//! the dependencies, each against its own first period, and what crosses each border. Read, never asserted.
//!
//! `WORLD_DEFINES` chooses the defines: `shipped` (the default, the world the game plays) or `rebuilt` (the
//! twelve-trade opening the country bench counts). `WORLD_PERIODS` sets how many closes (default 13).
//! `WORLD_OUT` names a file for the print; without it the print goes to standard output. `WORLD_ABROAD_OWNERS=on`
//! turns on the experiment switch `[abroad] owning_class`.
//!
//! `cargo test --release -p babylon-persistence --test national_world_reading -- --ignored --nocapture`
#[path = "support/world_reading.rs"]
mod world_reading;

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::AccountId;
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog};
use babylon_persistence::national_economy;
use babylon_persistence::national_household_allocation::HouseholdBudgetKey;
use babylon_practice_contract::OrderedPracticeActionBatch;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world;
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::collections::BTreeMap;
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
    let mut defines = defines.to_vec();
    let owners = std::env::var("WORLD_ABROAD_OWNERS").is_ok_and(|v| v == "on");
    if owners {
        defines.extend_from_slice(b"\n[abroad]\nowning_class = true\n");
    }
    let which = if owners {
        format!("{which}-owners")
    } else {
        which
    };
    let capture = capture(&defines);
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

/// The opening's private claims on abroad's workplaces, by holder: (pooled households, owners abroad, others),
/// and each place abroad's household money in total.
fn abroad_claims(
    capture: &CapturedEconomicCatalog,
) -> ((u64, u64, u64), BTreeMap<EconomicLocation, i128>) {
    let opening = capture.opening();
    let abroad: BTreeMap<_, _> = opening
        .sites
        .iter()
        .filter(|s| !matches!(s.location, EconomicLocation::County(_)))
        .map(|s| (s.site_id, s.location))
        .collect();
    let mut held = (0, 0, 0);
    for claim in &opening.institutions.ownership {
        let Some(location) = abroad.get(&claim.issuer_site_id) else {
            continue;
        };
        let AccountId::Household(holder) = claim.beneficiary else {
            continue;
        };
        if holder
            == national_economy::household_principal(*location, HouseholdBudgetKey::PooledExternal)
        {
            held.0 += claim.shares;
        } else if holder
            == national_economy::household_principal(*location, HouseholdBudgetKey::NoEarnerOwner)
        {
            held.1 += claim.shares;
        } else {
            held.2 += claim.shares;
        }
    }
    let mut money = BTreeMap::new();
    for household in &opening.households {
        if !matches!(household.location, EconomicLocation::County(_)) {
            *money.entry(household.location).or_default() += household.opening_cash.micro_units();
        }
    }
    (held, money)
}

/// `[abroad] owning_class` (PER-378): off, the pooled household of each place abroad holds the private claims on
/// its workplaces; on, a household of owners in the same place holds them, and the pooled household none. Each
/// place's households open with the same money on the rebuilt opening, whose side file names each place's cash.
#[test]
fn abroad_owners_hold_the_claims_abroad_with_the_switch_on() {
    for defines in [SHIPPED, REBUILT] {
        let (off, off_money) = abroad_claims(&capture(defines));
        assert!(off.0 > 0, "off, the pooled households hold claims abroad");
        assert_eq!(off.1, 0, "off, there are no owners abroad");
        let mut on_defines = defines.to_vec();
        on_defines.extend_from_slice(b"\n[abroad]\nowning_class = true\n");
        let (on, on_money) = abroad_claims(&capture(&on_defines));
        assert_eq!(on.0, 0, "on, the pooled households hold no claims abroad");
        assert_eq!(
            on.1, off.0,
            "on, the owners hold what the pooled households held"
        );
        assert_eq!(on.2, off.2, "claims of other holders do not move");
        if defines == REBUILT {
            assert_eq!(
                on_money, off_money,
                "each place abroad opens with the money its row names"
            );
        }
    }
}
