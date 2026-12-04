//! The observer's period-lifecycle reader over periods of the adjusted country made in memory: no PostgreSQL.
use super::lifecycle;
use crate::economic_catalog::{self, CapturedEconomicCatalog};
use crate::identity::CampaignId;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_tick::material_world;
use babylon_tick::replay_session::ReplayCommitDisposition;
use uuid::Uuid;

const DEFINES: &[u8] =
    include_bytes!("../../../../../content/scenarios/national-rebuilt/defines.toml");
const OPENING_CUSTOM: &[u8] =
    include_bytes!("../../../../../content/scenarios/national-rebuilt/opening-custom.toml");

/// The reader admits every committed period of the adjusted country. `BABYLON_LIFECYCLE_PERIODS` sets how
/// many (two unless set).
#[test]
#[ignore = "PER-371: the adjusted country in memory, about two minutes and a minute a period"]
fn the_reader_admits_the_adjusted_country() {
    let periods: u64 = std::env::var("BABYLON_LIFECYCLE_PERIODS")
        .map_or(2, |text| text.parse().expect("a count of periods"));
    let mut text = DEFINES.to_vec();
    text.push(b'\n');
    text.extend_from_slice(OPENING_CUSTOM);
    text.extend_from_slice(b"\n[economy_adjustment]\nenabled = true\n");
    let input = economic_catalog::national_catalog_input_for(&text)
        .expect("the defines, the side file and the setting parse");
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036));
    let mut live = CapturedEconomicCatalog::capture_national_campaign(input, campaign)
        .expect("the national campaign")
        .create_foundation(
            ReplaySessionId::try_from("adjusted/national-lifecycle").expect("session identity"),
            ReplaySeed::new(319),
        )
        .expect("the adjusted country builds the foundation")
        .into_session()
        .expect("a typed replay session");
    for period in 1..=periods {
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
        let read = lifecycle::validate_period(
            live.catalog(),
            live.material().state(),
            tick.material().register().state(),
            &receipts,
        );
        assert!(
            read.is_ok(),
            "the reader refuses period {period}: {:?}",
            read.err()
        );
        live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
            Ok::<_, &str>(ReplayCommitDisposition::Committed)
        })
        .expect("the period commits");
    }
}
