//! Opt-in reading of the combined national campaign. The table comes from
//! #1393 c90e9a54, content/scenarios/national-rebuilt/game.toml, [nations] only.
//! It is a test fixture and is never selected as a campaign default.

use super::{WayneNationLedger, WayneNationPolicy};
use crate::economic_catalog::{self, CapturedEconomicCatalog};
use crate::identity::CampaignId;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::content_digest;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{CircuitAccounting, HouseholdLifecycleReceipt};
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::{self, MaterialWorldRegister};
use babylon_tick::replay_session::ReplayCommitDisposition;
use serde::Deserialize;
use std::collections::BTreeSet;
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fixture {
    nations: WayneNationPolicy,
}

fn check_register(ledger: &WayneNationLedger, frame: &MaterialWorldRegister) {
    let CircuitAccounting::Monetary(money) = &frame.state().accounting else {
        panic!("national monetary economy")
    };
    let book = frame.state().household_lifecycle().expect("resident ages");
    let mut matched = BTreeSet::new();
    for row in &money.recurring.as_ref().expect("recurring").households {
        let Some(group) = ledger.groups().get(&row.principal_id) else {
            continue;
        };
        assert!(matched.insert(row.principal_id));
        assert_eq!(group.households, row.households);
        assert_eq!(group.counts.persons(), Ok(row.persons));
        let ages = book.position(row.principal_id).expect("age position").ages;
        assert_eq!(ages.persons().expect("resident count"), row.persons);
        if ledger.completed() > 0 {
            assert_eq!(group.ages, Some(ages));
        }
    }
    assert_eq!(matched.len(), ledger.groups().len());
}

fn report(ledger: &WayneNationLedger) {
    let mut total = [0_u128; 9];
    for group in ledger.groups().values() {
        let n = group.counts;
        let row = [
            n.settler,
            n.black,
            n.chicano,
            n.indigenous,
            n.arab,
            n.migrants,
            n.unnamed,
            n.migrants_also_black,
            n.persons().expect("unique residents"),
        ];
        for (sum, value) in total.iter_mut().zip(row) {
            *sum += u128::from(value);
        }
    }
    let period = ledger.completed();
    eprintln!("Wayne period={period} groups={} settler black chicano indigenous arab migrants unnamed shared unique {total:?}", ledger.groups().len());
    assert_eq!(total[..7].iter().sum::<u128>() - total[7], total[8]);
    if period == 0 {
        assert_eq!(total[8], 1_772_259);
        // #1393's opening check against its six documented reference counts.
        let census = [728_272_u128, 652_191, 83_450, 5_317, 120_640, 65_589];
        for (counted, observed) in total.into_iter().zip(census) {
            assert!(
                counted.abs_diff(observed) * 20 <= observed,
                "{counted} for {observed}"
            );
        }
    }
}

fn advance(
    live: &mut MaterialReplaySession<HypergraphStore>,
    ledger: &WayneNationLedger,
) -> (WayneNationLedger, Vec<HouseholdLifecycleReceipt>) {
    let frame = live.material();
    let actions = babylon_practice_contract::organizer_action_batch(
        frame.organizer_config().expect("organizer"),
        frame.organizer_state().expect("organizer"),
        None,
        live.graph_session().session_identity().clone(),
    )
    .expect("no new organizer order");
    let tick = live
        .prepare_advance_with_organizer(&actions, None)
        .expect("national period");
    let raw = tick.material().receipt_bytes();
    assert_eq!(
        tick.identity().receipt_digest(),
        content_digest::sha256_of(raw)
    );
    let receipts = material_world::decode_material_receipts(raw).expect("validated receipts");
    let period = receipts.resolve_tick;
    let closing = ledger
        .advance(period, &receipts.household_lifecycle)
        .expect("Wayne close");
    check_register(&closing, tick.material().register());
    let rows: Vec<_> = receipts
        .household_lifecycle
        .into_iter()
        .filter(|r| ledger.groups().contains_key(&r.principal_id))
        .collect();
    let book = frame
        .state()
        .household_lifecycle()
        .expect("opening age book");
    for row in &rows {
        assert_eq!(
            book.position(row.principal_id).expect("opening group").ages,
            row.opening
        );
    }
    assert!(rows.iter().any(|row| row.births > 0));
    assert!(rows
        .iter()
        .any(|row| row.deaths.persons().expect("deaths") > 0));
    live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
        Ok::<_, &str>(ReplayCommitDisposition::Committed)
    })
    .expect("in-memory commit");
    assert_eq!(live.completed_tick(), closing.completed());
    (closing, rows)
}

#[test]
#[ignore = "national capture and replay, several minutes in release"]
fn national_wayne_memberships_follow_living_people() {
    let periods = std::env::var("BABYLON_TICK_PERIODS")
        .map_or(3, |s| s.parse::<u64>().expect("period count"));
    assert!((1..=52).contains(&periods));
    let table = toml::from_str::<Fixture>(include_str!("nations_wayne.toml"))
        .expect("Wayne table")
        .nations;
    let captured = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_3930)),
    )
    .expect("national capture");
    let mut ledger = table
        .capture(&captured)
        .expect("captured national budget keys");
    report(&ledger);
    let restored = CapturedEconomicCatalog::decode(captured.canonical_bytes(), captured.digest())
        .expect("catalog reload");
    let mut replay = table.capture(&restored).expect("restored opening");
    assert_eq!(ledger, replay);
    drop(restored);
    let mut live = captured
        .create_foundation(
            ReplaySessionId::try_from("national/wayne-memberships").expect("session id"),
            ReplaySeed::new(319),
        )
        .expect("foundation")
        .into_session()
        .expect("replay session");
    check_register(&ledger, live.material());
    let mut history = Vec::new();
    for _ in 0..periods {
        let (closed, receipts) = advance(&mut live, &ledger);
        history.push(receipts);
        ledger = closed;
        report(&ledger);
    }
    let frame = live.material();
    let restored = MaterialWorldRegister::decode_stored_form(
        live.catalog(),
        frame.stored_form().expect("save").into_owned(),
        frame.digest(),
        Some(live.graph_session().stable_resolver()),
    )
    .expect("read the closing register");
    assert_eq!(restored.digest(), frame.digest());
    for (period, rows) in (1..=periods).zip(history) {
        replay = replay
            .advance(period, &rows)
            .expect("replay Wayne receipts");
    }
    assert_eq!(replay, ledger);
    check_register(&replay, &restored);
}
