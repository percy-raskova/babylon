//! The staffing accounts of the adjusted country, whose people move between the pools of their place.
mod work_and_home;

use super::projection;
use crate::economic_catalog::{self, CapturedEconomicCatalog};
use crate::identity::CampaignId;
use crate::stored_tick::StoredEvent;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::AdjustmentReceipt;
use babylon_tick::choice_receipt::ChoiceReceiptRef;
use babylon_tick::material_world;
use babylon_tick::replay_session::ReplayCommitDisposition;
use uuid::Uuid;

/// The periods read: people move between pools in each.
const PERIODS: u64 = 3;

fn opening_places(captured: &CapturedEconomicCatalog) -> work_and_home::Places {
    let opening = captured.opening();
    work_and_home::Places::new(
        opening
            .households
            .iter()
            .map(|h| (h.principal_id, h.location)),
        opening.sites.iter().map(|s| (s.site_id, s.location)),
    )
    .expect("distinct households and sites")
}

fn check_work_and_home(
    places: &work_and_home::Places,
    receipts: &material_world::MaterialTickReceipts,
    accounts: &[crate::production_observation::ProductionStaffingAccount],
) {
    let period = receipts.resolve_tick;
    let work = places
        .table(
            period,
            &receipts.staffing_members,
            &receipts.member_labor_use,
            &receipts.labor_use,
            &receipts.adjustments,
        )
        .expect("residence and actual workplace reconcile");
    let (employed, reserve) = work_and_home::totals(period, &work);
    assert_eq!(
        employed,
        accounts.iter().map(|account| account.employed).sum::<u64>()
    );
    assert_eq!(
        reserve,
        accounts.iter().map(|account| account.reserve).sum::<u64>()
    );
}

/// Each period's staffing accounts are projected from what a campaign stores: the graph before and after,
/// the register, the staffing events and the receipts with their moves. The persons who moved are on the
/// accounts, and every pool and member closes where the graph has it.
#[test]
#[ignore = "PER-371 step 8: three periods of the adjusted country, about four minutes"]
fn the_adjusted_country_s_staffing_accounts_carry_its_moves() {
    let input = economic_catalog::national_game_catalog_input();
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036));
    let captured = CapturedEconomicCatalog::capture_national_campaign(input, campaign)
        .expect("the national campaign");
    let places = opening_places(&captured);
    let foundation = captured
        .create_foundation(
            ReplaySessionId::try_from("adjusted/national-staffing").expect("session identity"),
            ReplaySeed::new(319),
        )
        .expect("the adjusted country builds the foundation");
    let composition = foundation.labor().clone();
    let mut live = foundation.into_session().expect("a typed replay session");
    let mut all_moved = 0_u64;
    for period in 1..=PERIODS {
        let opening = live
            .graph_session()
            .stable_graph_state()
            .expect("the graph has a stable state");
        let identity = live.graph_session().session_identity().clone();
        let actions = babylon_practice_contract::organizer_action_batch(
            live.material().organizer_config().expect("the organizer"),
            live.material()
                .organizer_state()
                .expect("current organizer"),
            None,
            identity,
        )
        .expect("an ordinary organizer period");
        let tick = live
            .prepare_advance(&actions)
            .expect("the period is prepared");
        let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
            .expect("the period's receipts decode");
        let events: Vec<_> = tick
            .graph_report()
            .successful_event_batch()
            .events()
            .iter()
            .map(|event| StoredEvent {
                emitting_rule: event.emitting_rule().to_owned(),
                choice_receipt_ordinal: event
                    .choice_receipt()
                    .map(ChoiceReceiptRef::encounter_ordinal),
                event_type: event.event_type().to_owned(),
                fields: event.fields().to_vec(),
            })
            .collect();
        let moved: u64 = receipts
            .adjustments
            .iter()
            .map(|row| match row {
                AdjustmentReceipt::PlaceMove(r) => r.persons,
                _ => 0,
            })
            .sum();
        let accounts = projection::project_staffing_accounts(
            &composition,
            tick.graph_report().result_stable_graph().into(),
            tick.material().register(),
            Some((&opening).into()),
            &events,
            Some(&receipts),
        )
        .unwrap_or_else(|error| panic!("period {period} with {moved} moved: {error:?}"));
        check_work_and_home(&places, &receipts, &accounts);
        let (mut arrived, mut left) = (0_u64, 0_u64);
        for done in accounts
            .iter()
            .filter_map(|account| account.completed.as_ref())
        {
            arrived += done.arrived;
            left += done.left;
        }
        println!(
            "STAFFING {period}: {} accounts, {moved} persons moved",
            accounts.len()
        );
        assert_eq!(
            (arrived, left),
            (moved, moved),
            "every move is on two accounts"
        );
        all_moved += moved;
        live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
            Ok::<_, &str>(ReplayCommitDisposition::Committed)
        })
        .expect("the period publishes");
    }
    assert!(all_moved > 0, "people moved in these periods");
}
