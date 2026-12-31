//! What a turn of the shipped game does as it closes, but for its database: it works out the rows of its records and its
//! full view, writes the view's file and puts it where readers find it. A turn that can't do either plays on and
//! leaves them out, so only a test that asks for them sees it.
use super::{
    GameViews, JournalFounding, MaterialRuntimeFoundation, OpeningRegister, OrderHistory,
    PeriodStart, RecordsCarry, SavedViews,
};
use crate::economic_catalog::{self, CapturedEconomicCatalog};
use crate::identity::CampaignId;
use babylon_kernel::geography::CountyGeoid;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::AdjustmentReceipt;
use std::collections::BTreeSet;
use std::sync::OnceLock;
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

/// From its first turn on, some workplaces of the shipped game work without a good or a service they can spare
/// (`[[missing_goods]]`). The turn's records and view are worked out all the same, and the view read back from its file
/// names each of them.
#[test]
fn the_shipped_game_s_turn_leaves_its_records_and_its_view() {
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0425_0000_0001));
    let foundation = shipped_game(campaign);
    let founding = JournalFounding::before_play(&foundation).expect("the records' founding");
    let carry = RecordsCarry::at_founding(&foundation).expect("the first period has a start");
    let lookup = OpeningRegister::from_opening(&foundation.register).expect("the opening's rows");
    let cache = std::env::temp_dir().join(format!("babylon-closing-turn-{}", std::process::id()));
    let files = SavedViews::at(cache.clone());
    let (session, mut views): (_, GameViews) = foundation.into_played().expect("a session");
    views.play(Some(files.clone()));
    let history = OrderHistory::from_opening(session.catalog(), session.material().state())
        .expect("the opening's orders");
    let actions = babylon_practice_contract::organizer_action_batch(
        session
            .material()
            .organizer_config()
            .expect("the organizer"),
        session
            .material()
            .organizer_state()
            .expect("the current organizer"),
        None,
        session.graph_session().session_identity().clone(),
    )
    .expect("an ordinary organizer period");
    let closing = session
        .prepare_advance_with_organizer(&actions, None)
        .expect("the period closes");
    let start = PeriodStart {
        campaign,
        session: &session,
        lookup: &lookup,
        lookup_chain: [0; 32],
        history: Some(&history),
        closing: &closing,
        receipts: OnceLock::new(),
        completed: OnceLock::new(),
        orders: OnceLock::new(),
    };
    let lacked: BTreeSet<_> = start
        .receipts()
        .expect("the period's receipts")
        .adjustments
        .iter()
        .filter_map(|row| match row {
            AdjustmentReceipt::WentWithout(row) => {
                Some((row.process_id.as_bytes(), row.good_id.as_bytes()))
            }
            _ => None,
        })
        .map(|(process, good)| [process, good].map(|id| crate::michigan_economy::digest_hex(&id)))
        .collect();
    assert!(!lacked.is_empty(), "some workplace works without something");

    assert!(
        start.work_out_records(&founding, carry).is_some(),
        "the turn keeps its money and labor records"
    );
    let (founding, making) = views.closing(campaign).expect("the game makes its views");
    let view = start
        .work_out_view(founding)
        .expect("the turn keeps its full view");
    let pending = views.storing(campaign, view, making, [1; 32]);
    views.committed(pending);
    // The game that ends waits for the file.
    drop(views);

    let mut read = files.standing(campaign, 1).expect("a sound file");
    // Every county's page of hours is in it, and their people together are the ones that everybody's day counts.
    let wayne = CountyGeoid::try_from("26163").expect("a county");
    let day = read.readings.county_day(wayne).expect("a sound page");
    let everybody = day.expect("the hours are saved").everybody;
    for (county, sum) in &everybody.counties {
        let day = read.readings.county_day(*county).expect("a sound page");
        let day = day.expect("the hours are saved");
        assert_eq!((day.here, day.groups.is_empty()), (*sum, false), "{county}");
    }
    assert!(everybody.counties[&wayne].at_work > 0);
    assert!(!everybody.abroad.is_empty());
    assert_eq!(
        read.evidence,
        read.snapshot
            .production_evidence_digest()
            .expect("the view's evidence")
    );
    let production = read.snapshot.production.expect("the view's production");
    let told: BTreeSet<_> = production
        .workplace_causes
        .iter()
        .flat_map(|cause| &cause.went_without)
        .map(|row| [row.process_id.clone(), row.good_id.clone()])
        .collect();
    assert_eq!(told, lacked);
    println!("CLOSING TURN: {} lacks told in the view", told.len());
    std::fs::remove_dir_all(&cache).expect("the test's own views go");
}
