//! A finite campaign runs on past its final period only on the player's choice (ADR370).

use super::support::{
    advance, opening, prepare, session, staffed_labor, try_session_with_duration, MATERIAL_CYCLE,
    WITNESS,
};
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_kernel::clock::CampaignDuration;
use babylon_practice_contract::OrderedPracticeActionBatch;
use babylon_tick::material_replay::MaterialReplayError;
use babylon_tick::material_world::MaterialWorldRegister;

const FINAL_PERIOD: u64 = 7;

#[test]
fn a_continuous_campaign_has_no_final_period_to_keep_playing_past() {
    let mut continuous = try_session_with_duration(
        MATERIAL_CYCLE,
        staffed_labor(),
        opening(),
        CampaignDuration::Continuous,
    )
    .expect("the fixture opens a continuous session");
    assert!(matches!(
        continuous.continue_past_final_period(),
        Err(MaterialReplayError::Horizon)
    ));
    assert!(!continuous.continued());
}

#[test]
fn continuing_is_idempotent_and_keeps_the_verdict_period() {
    let mut finite = session(WITNESS);
    assert_eq!(finite.horizon(), finite.duration());
    finite
        .continue_past_final_period()
        .expect("a finite campaign continues");
    finite
        .continue_past_final_period()
        .expect("continuing twice changes nothing");
    assert!(finite.continued());
    assert_eq!(finite.horizon(), CampaignDuration::Continuous);
    assert_eq!(
        finite.duration(),
        CampaignDuration::Finite {
            final_period: FINAL_PERIOD
        },
        "the captured duration keeps the verdict period"
    );
}

#[test]
fn the_final_period_stops_play_until_the_player_continues_and_later_periods_restore() {
    let mut played = session(WITNESS);
    let mut sink = CollectingSink::default();
    for _ in 0..FINAL_PERIOD {
        advance(&mut played, &mut sink);
    }
    assert_eq!(played.completed_tick(), FINAL_PERIOD);
    let actions = OrderedPracticeActionBatch::empty(
        played.graph_session().session_identity().clone(),
        FINAL_PERIOD + 1,
    )
    .expect("the empty authored batch constructs");
    assert!(matches!(
        played.prepare_advance(&actions),
        Err(MaterialReplayError::Horizon)
    ));
    played
        .continue_past_final_period()
        .expect("the finished campaign continues");
    let later = prepare(&played);
    assert_eq!(
        later.material().register().completed_tick(),
        FINAL_PERIOD + 1
    );

    let graph = later.graph_report();
    let admitted = || {
        MaterialWorldRegister::decode_external(
            played.catalog(),
            later.material().register().canonical_bytes().to_vec(),
        )
        .expect("the committed canonical bytes decode")
    };
    let mut resumed = session(WITNESS);
    assert!(matches!(
        resumed.restore_full_checkpoint(
            graph.result_stable_graph(),
            graph.material_state_rows(),
            graph.result_registers().canonical_bytes(),
            admitted(),
        ),
        Err(MaterialReplayError::Horizon)
    ));
    assert_eq!(resumed.completed_tick(), 0);
    resumed
        .continue_past_final_period()
        .expect("the reopened campaign carries the recorded choice");
    resumed
        .restore_full_checkpoint(
            graph.result_stable_graph(),
            graph.material_state_rows(),
            graph.result_registers().canonical_bytes(),
            admitted(),
        )
        .expect("a period past the verdict restores once play continued");
    assert_eq!(resumed.completed_tick(), FINAL_PERIOD + 1);
}
