//! The observer's period-lifecycle reader over periods of the adjusted country made in memory: no PostgreSQL.
use super::history::OrderHistory;
use super::lifecycle;
use crate::economic_catalog::{self, CapturedEconomicCatalog};
use crate::economic_content::EconomicContentAdmission;
use crate::identity::CampaignId;
use crate::material_runtime::MaterialRuntimeFoundation;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_kernel::content_digest;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_tick::material_world;
use babylon_tick::replay_session::ReplayCommitDisposition;
use uuid::Uuid;

const DEFINES: &[u8] =
    include_bytes!("../../../../../content/scenarios/national-rebuilt/defines.toml");
const OPENING_CUSTOM: &[u8] =
    include_bytes!("../../../../../content/scenarios/national-rebuilt/opening-custom.toml");

/// The periods a test of the adjusted country runs: `BABYLON_LIFECYCLE_PERIODS`, two unless set.
fn periods() -> u64 {
    std::env::var("BABYLON_LIFECYCLE_PERIODS")
        .map_or(2, |text| text.parse().expect("a count of periods"))
}

/// The foundation of the adjusted country, built from the scenario's defines, its side file and the setting.
fn adjusted_foundation() -> MaterialRuntimeFoundation {
    let mut text = DEFINES.to_vec();
    text.push(b'\n');
    text.extend_from_slice(OPENING_CUSTOM);
    text.extend_from_slice(b"\n[economy_adjustment]\nenabled = true\n");
    let input = economic_catalog::national_catalog_input_for(&text)
        .expect("the defines, the side file and the setting parse");
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036));
    CapturedEconomicCatalog::capture_national_campaign(input, campaign)
        .expect("the national campaign")
        .create_foundation(
            ReplaySessionId::try_from("adjusted/national-lifecycle").expect("session identity"),
            ReplaySeed::new(319),
        )
        .expect("the adjusted country builds the foundation")
}

/// The reader admits every committed period of the adjusted country. `BABYLON_LIFECYCLE_PERIODS` sets how
/// many (two unless set).
#[test]
#[ignore = "PER-371: the adjusted country in memory, about two minutes and a minute a period"]
fn the_reader_admits_the_adjusted_country() {
    let periods = periods();
    let mut live = adjusted_foundation()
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

/// The observer reads every committed period of the adjusted country as the live session's progress reads it:
/// the period reader, the order history it records, then the whole current projection from the admission's view
/// and catalog, every stage from the metadata to the freight. A projection that refuses is named with its period
/// and its error, and the next period is still read; set `BABYLON_TIMINGS=1` to see the refusing stage.
/// `BABYLON_LIFECYCLE_PERIODS` sets how many periods (two unless set).
#[test]
#[ignore = "PER-371: the adjusted country in memory, two foundations and a minute or more a period"]
fn the_observer_projects_the_adjusted_country() {
    let periods = periods();
    let admission = EconomicContentAdmission::from_foundation(adjusted_foundation())
        .expect("the observer admits the adjusted country");
    let catalog = admission.material_catalog();
    let mut history = OrderHistory::from_opening(catalog, admission.initial_register().state())
        .expect("the order history opens");
    let mut live = adjusted_foundation()
        .into_session()
        .expect("a typed replay session");
    let mut refused = Vec::new();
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
        let digest = content_digest::sha256_of(tick.material().receipt_bytes());
        let prior = live.material();
        let next = tick.material().register();
        let orders = lifecycle::validate_period(catalog, prior.state(), next.state(), &receipts)
            .unwrap_or_else(|error| panic!("the reader refuses period {period}: {error:?}"));
        history
            .record(catalog, prior.state(), &orders)
            .unwrap_or_else(|error| panic!("the order history refuses period {period}: {error:?}"));
        let projected = super::project_economic_current(
            admission.view(),
            catalog,
            next,
            Some(prior),
            Some((&receipts, digest)),
            &history,
        );
        if let Err(error) = projected {
            eprintln!("OBSERVER-REFUSED period {period}: {error:?}");
            refused.push((period, error));
        } else {
            eprintln!("OBSERVER-READ period {period}");
        }
        live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
            Ok::<_, &str>(ReplayCommitDisposition::Committed)
        })
        .expect("the period commits");
    }
    assert!(
        refused.is_empty(),
        "the observer refuses periods: {refused:?}"
    );
}
