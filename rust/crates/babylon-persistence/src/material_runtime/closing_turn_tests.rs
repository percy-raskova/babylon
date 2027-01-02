//! What a turn of the shipped game does once its period is committed, but for its database: it works out the rows of its
//! records, makes its full view, writes the view's file and puts it where readers find it. A turn that can't do either plays on and leaves them out, so only a test that asks for them sees it.
use super::{
    ClosedPeriod, ClosedPeriodWorld, GameViews, MaterialRuntimeFoundation, OpeningRegister,
    OrderHistory, PeriodStart, PlayedFrom, ReadPeriod, SavedViews, SeenPeriod,
};
use crate::economic_catalog::{self, CapturedEconomicCatalog};
use crate::identity::CampaignId;
use crate::money_journal::{JournalFounding, RecordsCarry};
use crate::observer_reader::SavedReadings;
use crate::production_observation::ProductionSnapshot;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::geography::CountyGeoid;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::AdjustmentReceipt;
use babylon_practice_contract::OrderedPracticeActionBatch;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::replay_session::ReplayCommitDisposition;
use babylon_tick::shared::Shared;
use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;
use uuid::Uuid;

fn shipped_game(campaign: CampaignId) -> MaterialRuntimeFoundation {
    CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        campaign,
    )
    .expect("the shipped game captures")
    .create_foundation(
        ReplaySessionId::try_from("shipped/closing-turn").expect("a session name"),
        ReplaySeed::new(319),
    )
    .expect("the shipped game founds")
}

/// A period in which the organizer does nothing.
fn ordinary_period(session: &MaterialReplaySession<HypergraphStore>) -> OrderedPracticeActionBatch {
    let world = session.material();
    babylon_practice_contract::organizer_action_batch(
        world.organizer_config().expect("the organizer"),
        world.organizer_state().expect("the current organizer"),
        None,
        session.graph_session().session_identity().clone(),
    )
    .expect("an ordinary organizer period")
}

/// Each process that a period's receipts say went without a good, and the good.
fn went_without(rows: &[AdjustmentReceipt]) -> BTreeSet<[String; 2]> {
    rows.iter()
        .filter_map(|row| match row {
            AdjustmentReceipt::WentWithout(row) => {
                Some((row.process_id.as_bytes(), row.good_id.as_bytes()))
            }
            _ => None,
        })
        .map(|(process, good)| [process, good].map(|id| crate::michigan_economy::digest_hex(&id)))
        .collect()
}

/// The same, as a full view tells it.
fn told_to_lack(production: &ProductionSnapshot) -> BTreeSet<[String; 2]> {
    production
        .workplace_causes
        .iter()
        .flat_map(|cause| &cause.went_without)
        .map(|row| [row.process_id.clone(), row.good_id.clone()])
        .collect()
}

/// Every county's page of hours is in the file, and their people together are the ones that everybody's day counts.
fn every_county_s_hours_are_saved(readings: &SavedReadings) {
    let wayne = CountyGeoid::try_from("26163").expect("a county");
    let day = readings.county_day(wayne).expect("a sound page");
    let everybody = day.expect("the hours are saved").everybody;
    for (county, sum) in &everybody.counties {
        let day = readings.county_day(*county).expect("a sound page");
        let day = day.expect("the hours are saved");
        assert_eq!((day.here, day.groups.is_empty()), (*sum, false), "{county}");
    }
    assert!(everybody.counties[&wayne].at_work > 0);
    assert!(!everybody.abroad.is_empty());
}

/// The view is made while the turn still remembers what brings people to the movement. In a first turn nothing has yet.
fn it_can_say_what_brought_anybody(readings: &SavedReadings) {
    let brought = readings.came_over().expect("a sound page");
    assert_eq!(brought, Some(BTreeMap::new()));
}

/// From its first turn on, some workplaces of the shipped game work without a good or a service they can spare
/// (`[[missing_goods]]`). The turn's records and view are worked out all the same, and the view read back from its file
/// names each of them.
#[test]
fn the_shipped_game_s_turn_leaves_its_records_and_its_view() {
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0425_0000_0001));
    let foundation = shipped_game(campaign);
    let founding = JournalFounding::before_play(&foundation).expect("the records' founding");
    let mut carry = RecordsCarry::at_founding(&foundation).expect("the first period has a start");
    let lookup = OpeningRegister::from_opening(&foundation.register).expect("the opening's rows");
    let cache = std::env::temp_dir().join(format!("babylon-closing-turn-{}", std::process::id()));
    let files = SavedViews::at(cache.clone());
    let (mut session, mut views): (_, GameViews) = foundation.into_played().expect("a session");
    views.play(Some(files.clone()));
    let history = OrderHistory::from_opening(session.catalog(), session.material().state())
        .expect("the opening's orders");
    let actions = ordinary_period(&session);
    let mut closing = session
        .prepare_advance_with_organizer(&actions, None)
        .expect("the period closes");
    let from = PlayedFrom {
        campaign,
        session: &session,
        lookup: &lookup,
        lookup_chain: [0; 32],
        history: Some(&history),
    };
    let start = PeriodStart {
        from,
        closing: &closing,
        read: ReadPeriod::default(),
    };
    let lacked = went_without(&start.receipts().expect("the period's receipts").adjustments);
    assert!(!lacked.is_empty(), "some workplace works without something");

    let making = views.closing(campaign).expect("the game makes its views");
    assert!(files.is_made(campaign), "a reader that comes now waits");
    // As in the game, what only the storage reads goes before the period is committed.
    start
        .orders()
        .expect("the orders after the period are joined");
    let opening_graph = session
        .graph_session()
        .stable_graph_state()
        .expect("the graph as the period opened");
    let read = start.read;
    closing.let_go_of_receipt_bytes();
    closing
        .let_go_of_register_bytes()
        .expect("the world's bytes can be made again");
    let (period, _) = session
        .commit_prepared_and_keep(&mut CollectingSink::default(), closing, |_, _| {
            Ok::<_, Infallible>(ReplayCommitDisposition::Committed)
        })
        .expect("the period is committed");
    let receipts = Shared::of(read.receipts.into_inner().flatten().expect("the receipts"));
    let world = ClosedPeriodWorld::of(campaign, &period, Some(receipts.clone()));
    assert!(
        world
            .expect("the period's worlds")
            .records(&founding, &mut carry)
            .is_some(),
        "the game keeps its money and labor records"
    );
    let seen = SeenPeriod {
        opening_graph,
        receipts,
        completed: read.completed.into_inner().flatten().expect("its orders"),
        orders: Shared::of(read.orders.into_inner().flatten().expect("all orders")),
    };
    let (told, stands) = std::sync::mpsc::channel();
    views.committed(
        ClosedPeriod {
            campaign,
            period,
            seen,
            envelope: [1; 32],
        },
        making,
        move || told.send(()).expect("the test listens"),
    );
    // City PD is asked once the view stands. The game that ends waits for the file.
    stands.recv().expect("the view's maker says that it's done");
    files
        .standing(campaign, 1)
        .expect("the view stands before City PD is asked");
    drop(views);

    let mut read = files.standing(campaign, 1).expect("a sound file");
    every_county_s_hours_are_saved(&read.readings);
    it_can_say_what_brought_anybody(&read.readings);
    assert_eq!(
        read.evidence,
        read.snapshot
            .production_evidence_digest()
            .expect("the view's evidence")
    );
    let production = read.snapshot.production.expect("the view's production");
    let told = told_to_lack(&production);
    assert_eq!(told, lacked);
    println!("CLOSING TURN: {} lacks told in the view", told.len());
    std::fs::remove_dir_all(&cache).expect("the test's own views go");
}
