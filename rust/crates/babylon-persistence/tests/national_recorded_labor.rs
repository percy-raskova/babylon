//! The stored hours ledger on the game's own tick: the national game's first closes, read in memory as the
//! journal's publisher reads a committed period. `RecordedLaborLedger::advance` is given the registers either
//! side of the close and the period's stored receipts, decoded; no database takes part.
//!
//! The game plays the adjusted economy, whose households buy services and goods beyond their need from the
//! first close. The ledger must read those wants, or it refuses the period and the observer publishes no
//! journal for a national game.
//!
//! `cargo test -p babylon-persistence --test national_recorded_labor -- --ignored --nocapture`
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::AccountId;
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::recorded_labor::RecordedLaborLedger;
use babylon_tick::material_world::{self, MaterialTickReceipts};
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::collections::BTreeSet;
use uuid::Uuid;

/// Two closes: the second opens on the book the first closed, as a published game's does.
const PERIODS: u64 = 2;

/// How many of the period's performed services were a household's purchase beyond its need.
fn service_wants(period: u64, receipts: &MaterialTickReceipts) -> usize {
    let bought: BTreeSet<_> = receipts
        .household_wants
        .iter()
        .filter(|want| want.period == period && want.bought_quantity > 0)
        .map(|want| (want.order_id, want.principal_id, want.good_id, want.unit_id))
        .collect();
    receipts
        .service_performance
        .iter()
        .filter(|row| match row.buyer {
            AccountId::Household(household) => {
                bought.contains(&(row.order_id, household, row.good_id, row.unit_id))
            }
            _ => false,
        })
        .count()
}

#[test]
#[ignore = "the national game's foundation and two closes, about two minutes"]
fn the_stored_ledger_reads_the_national_game_s_first_closes() {
    let captured = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1215_5e2f)),
    )
    .expect("the national campaign");
    let mut live = captured
        .create_foundation(
            ReplaySessionId::try_from("national-world").expect("session identity"),
            ReplaySeed::new(319),
        )
        .expect("the foundation")
        .into_session()
        .expect("a typed replay session");
    let catalog = live.catalog().clone();
    let mut ledger =
        RecordedLaborLedger::from_foundation(&catalog, live.foundation_digest(), live.material())
            .expect("the ledger opens at the foundation");
    for period in 1..=PERIODS {
        let opening = live.material().clone();
        let actions = babylon_practice_contract::organizer_action_batch(
            opening
                .organizer_config()
                .expect("the game has an organizer"),
            opening.organizer_state().expect("the current organizer"),
            None,
            live.graph_session().session_identity().clone(),
        )
        .expect("an ordinary organizer period");
        let tick = live.prepare_advance(&actions).expect("a closed period");
        let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
            .expect("the period's stored receipts decode");
        live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
            Ok::<_, &str>(ReplayCommitDisposition::Committed)
        })
        .expect("the period publishes");
        let wants = service_wants(period, &receipts);
        assert!(
            wants > 0,
            "period {period}: the game's households buy services beyond their need"
        );
        let read = ledger
            .advance(&catalog, &opening, live.material(), &receipts)
            .unwrap_or_else(|error| {
                panic!("the stored ledger refused period {period} of the national game: {error:?}")
            });
        assert_eq!(read.period, period);
        assert_eq!(
            read.opening_recorded_micro_hours + read.direct_micro_hours,
            read.closing_recorded_micro_hours + read.released_micro_hours,
            "period {period}: the hours that entered are the hours that stayed or left"
        );
        println!(
            "NATIONAL LEDGER {period}: {wants} services bought beyond need, direct {} released {} micro-hours",
            read.direct_micro_hours, read.released_micro_hours
        );
    }
}
