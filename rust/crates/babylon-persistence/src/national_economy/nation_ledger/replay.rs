//! The game's nations played for some periods and followed twice: by the live graph, and by a ledger of its own that
//! reads the closed receipts. The two agree at the opening, at every close and after a reload.

use super::{policy, WayneNationCounts, WayneNationLedger};
use crate::economic_catalog::{self, CapturedEconomicCatalog};
use crate::identity::CampaignId;
use crate::organizer_runtime::nations;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::content_digest;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{
    CircuitAccounting, FinalDemandPrincipalId, HouseholdLifecycleReceipt,
};
use babylon_tick::company_graph;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_staffing::HouseholdNodeBinding;
use babylon_tick::material_world::{self, MaterialWorldRegister};
use babylon_tick::replay_session::ReplayCommitDisposition;
use babylon_tick::street;
use std::collections::BTreeSet;
use uuid::Uuid;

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

/// The nations the live graph holds, against the same people followed here: this ledger reads each household group's
/// births and deaths off the receipts, and the graph's counts are moved by the turn itself.
fn check_live(ledger: &WayneNationLedger, live: &MaterialReplaySession<HypergraphStore>) {
    let session = live.graph_session();
    let page = nations::read(
        session.graph(),
        session.stable_resolver(),
        live.completed_tick(),
    )
    .expect("the live nations read")
    .expect("the game counts nations");
    let sum = |of: fn(&WayneNationCounts) -> u64| {
        ledger
            .groups()
            .values()
            .map(|group| of(&group.counts))
            .sum::<u64>()
    };
    let expected = [
        ("settler", sum(|n| n.settler), 0),
        ("black", sum(|n| n.black), 0),
        ("chicano", sum(|n| n.chicano), 0),
        ("indigenous", sum(|n| n.indigenous), 0),
        ("arab", sum(|n| n.arab), 0),
        (
            "migrants",
            sum(|n| n.migrants),
            sum(|n| n.migrants_also_black),
        ),
        ("unnamed", sum(|n| n.unnamed), 0),
    ];
    assert_eq!(page.nations.len(), expected.len());
    for (key, persons, also) in expected {
        let row = page
            .nations
            .iter()
            .find(|row| row.key == key)
            .expect("every nation of the table stands");
        assert_eq!((row.persons, row.also_counted), (persons, also), "{key}");
    }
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
    check_live(&closing, live);
    (closing, rows)
}

#[test]
#[ignore = "national capture and replay, several minutes in release"]
fn national_wayne_memberships_follow_living_people() {
    let periods = std::env::var("BABYLON_TICK_PERIODS")
        .map_or(3, |s| s.parse::<u64>().expect("period count"));
    assert!((1..=52).contains(&periods));
    let table = policy::game_table();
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
    check_live(&ledger, &live);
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

/// The accounts of the household groups that live where the street trade is, off the live graph.
fn street_groups(live: &MaterialReplaySession<HypergraphStore>) -> Vec<FinalDemandPrincipalId> {
    let session = live.graph_session();
    let graph = session.graph();
    let trades = graph.hyperedges(street::TRADE);
    let [trade] = trades[..] else {
        panic!("one street trade, not {}", trades.len());
    };
    live.labor()
        .households()
        .iter()
        .filter(|row| {
            let StableElementKey::Node { local_name, .. } = row.subject() else {
                panic!("a household is a node");
            };
            let node = session
                .stable_resolver()
                .node_handle_by_local_name(local_name)
                .expect("the group's node");
            graph
                .membership_attribute(trade, node, street::PART)
                .ok()
                .and_then(company_graph::whole_number)
                .is_some_and(|part| [street::LIVES, street::RUNS].contains(&part))
        })
        .map(HouseholdNodeBinding::principal)
        .collect()
}

/// The household groups with a part in Wayne's street economy (ADR490) are the county's own, and a saved close keeps
/// each of them with its nations and its class.
#[test]
#[ignore = "capture the national campaign and restore one complete register"]
fn national_street_groups_survive_one_saved_close() {
    let table = policy::game_table();
    let captured = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036)),
    )
    .expect("national capture");
    let ledger = table.capture(&captured).expect("county principals");
    let foundation = captured
        .create_foundation(
            ReplaySessionId::try_from("adjusted/national-street").expect("session"),
            ReplaySeed::new(319),
        )
        .expect("foundation");
    let mut live = foundation.into_session().expect("campaign");
    check_register(&ledger, live.material());
    let (closed, rows) = advance(&mut live, &ledger);
    assert_eq!(rows.len(), ledger.groups().len());
    assert_eq!(ledger.advance(1, &rows).expect("receipt replay"), closed);
    let frame = live.material();
    let resolver = live.graph_session().stable_resolver();
    // The compact form keeps a length and digest in place of the class ledger.
    let compact = MaterialWorldRegister::decode_stored_form(
        live.catalog(),
        frame.stored_form().expect("compact form").into_owned(),
        frame.digest(),
        Some(resolver),
    )
    .expect("restore compact register");
    assert_eq!(compact.digest(), frame.digest());
    assert!(!compact.class_hours_kept());
    assert!(compact.class_hours().is_none());
    assert_eq!(
        compact.class_hours_framed().expect("reference"),
        frame.class_hours_framed().expect("frame")
    );
    check_register(&closed, &compact);
    drop(compact);
    // The full form can restore the ledger itself.
    let full = MaterialWorldRegister::decode_external_with_resolver(
        live.catalog(),
        frame.canonical_bytes().to_vec(),
        resolver,
    )
    .expect("restore full register");
    assert_eq!(full.digest(), frame.digest());
    assert!(full.class_hours_kept());
    assert_eq!(full.class_hours(), frame.class_hours());
    check_register(&closed, &full);
    let classes = full.class_hours().expect("class ledger");
    let groups = street_groups(&live);
    assert_eq!(groups.len(), 6);
    for id in &groups {
        assert!(closed.groups().contains_key(id) && classes.groups.contains_key(id));
    }
}
