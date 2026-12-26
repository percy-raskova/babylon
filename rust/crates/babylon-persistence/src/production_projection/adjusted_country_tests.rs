//! The observer's period-lifecycle reader over periods of the adjusted country made in memory: no PostgreSQL.
use super::history::OrderHistory;
use super::lifecycle;
use super::ProductionProjectionError;
use crate::economic_catalog::{self, CapturedEconomicCatalog};
use crate::economic_content::EconomicContentAdmission;
use crate::identity::CampaignId;
use crate::material_runtime::MaterialRuntimeFoundation;
use crate::observer_reader::{ObserverEconomySnapshot, ObserverVisibility};
use crate::production_observation::{self, ProductionSnapshot, WorkChangeScope};
use crate::stored_tick::StoredEvent;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_kernel::content_digest;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_tick::choice_receipt::ChoiceReceiptRef;
use babylon_tick::material_world;
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::cmp::Reverse;
use std::collections::BTreeMap;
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

/// What the live session does with a period's projection after it is built: it attaches the observed contexts,
/// then validates the evidence the client hashes (`production_evidence_digest`, with the period as the resolve
/// tick). The first step that refuses, named; `None` where every step admits the period.
fn evidence_refusal(
    admission: &EconomicContentAdmission,
    period: u64,
    projected: Result<ProductionSnapshot, ProductionProjectionError>,
) -> Option<String> {
    let mut production = match projected {
        Ok(production) => production,
        Err(error) => return Some(format!("projection {error:?}")),
    };
    if let Err(error) = super::context::attach_observed_context(
        admission.view(),
        ObserverVisibility::FullObserver,
        &mut production,
    ) {
        return Some(format!("attribution {error:?}"));
    }
    let mut snapshot = ObserverEconomySnapshot {
        campaign_id: "adjusted/national-lifecycle".to_owned(),
        resolve_tick: period,
        foundation_digest: String::new(),
        nominal_world_hash: None,
        tick_content_hash: None,
        envelope_digest: None,
        visibility: ObserverVisibility::FullObserver,
        counties: Vec::new(),
        production: Some(production),
    };
    snapshot
        .production_evidence_digest()
        .err()
        .map(|error| format!("evidence {error:?}"))
}

/// The observer reads every committed period of the adjusted country as the live session's progress reads it:
/// the period reader, the order history it records, then the whole current projection from the admission's view
/// and catalog, every stage from the metadata to the freight, the observed contexts and the evidence the client
/// validates. A period that refuses is named with its step and error, and the next period is still read; set
/// `BABYLON_TIMINGS=1` to see the refusing stage or evidence family.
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
        if let Some(refusal) = evidence_refusal(&admission, period, projected) {
            eprintln!("OBSERVER-REFUSED period {period}: {refusal}");
            refused.push((period, refusal));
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

/// God mode's reading of why work changed (ADR343, criterion 5), printed for every period of the adjusted country
/// as the observer would publish it: the whole current projection, its causes, and the staffing accounts from the
/// graph before and after and the period's events. Each line is tagged `WORK-CHANGE p{period}`; a fall is
/// explained when its lines name who let people go, which rule acted on them and what they went short of.
/// `BABYLON_LIFECYCLE_PERIODS` sets how many periods (two unless set).
#[test]
#[ignore = "PER-396: the adjusted country in memory, two foundations and a minute or more a period"]
fn god_mode_reads_why_work_changed_in_the_adjusted_country() {
    read_work_changes(adjusted_foundation, periods(), |period, _, production| {
        for line in production_observation::work_change_lines(production, WorkChangeScope::Country)
        {
            println!("WORK-CHANGE p{period} {line}");
        }
        false
    });
}

/// Reuse the ordinary national run's capture, session and seed. The observer
/// and live session each need a fresh foundation for the same campaign.
fn shipped_foundation() -> MaterialRuntimeFoundation {
    CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036)),
    )
    .expect("the shipped national campaign")
    .create_foundation(
        ReplaySessionId::try_from("adjusted/national-tick").expect("session identity"),
        ReplaySeed::new(319),
    )
    .expect("the shipped country builds the foundation")
}

/// Capture for human review only. A successful capture makes no judgment
/// about whether a player can explain the fall (ADR343, criterion 5).
#[test]
#[ignore = "ADR343: two national foundations and up to sixteen real periods"]
fn god_mode_shows_the_first_national_decline() {
    assert!(
        read_work_changes(shipped_foundation, 16, print_decline),
        "no national employment fall in the first sixteen committed periods"
    );
}

/// Match the country card's scope and order. A workplace can have more than
/// one staffing pool. Sum its net change before ranking it, with ties by ID.
fn print_decline(
    period: u64,
    admission: &EconomicContentAdmission,
    production: &mut ProductionSnapshot,
) -> bool {
    let mut domestic: BTreeMap<_, _> = production
        .sites
        .iter()
        .filter_map(|site| Some((site.id.as_str(), (0_i128, site.county_geoid()?))))
        .collect();
    for account in &production.staffing_accounts {
        if let (Some((loss, _)), Some(done)) = (
            domestic.get_mut(account.site_id.as_str()),
            &account.completed,
        ) {
            assert_eq!(done.period, period);
            *loss += i128::from(done.opening_employed) - i128::from(account.employed);
        }
    }
    if domestic.values().map(|(loss, _)| *loss).sum::<i128>() <= 0 {
        return false;
    }
    let (site, (_, county)) = domestic
        .into_iter()
        .max_by_key(|(id, (loss, _))| (*loss, Reverse(*id)))
        .expect("a national fall has a workplace");
    let site = site.to_owned();
    super::context::attach_observed_context(
        admission.view(),
        ObserverVisibility::FullObserver,
        production,
    )
    .expect("the observer admits the full production context");
    for (card, scope) in [
        ("country-work-change", WorkChangeScope::Country),
        ("county-work-change", WorkChangeScope::County(&county)),
        ("business-work-change", WorkChangeScope::Workplace(&site)),
    ] {
        println!("\nBEGIN {card} period={period} county={county} site={site}");
        for line in production_observation::work_change_lines(production, scope) {
            println!("{line}");
        }
        println!("END {card}");
    }
    true
}

/// Visit the projection only after a successful commit and stop on selection.
fn read_work_changes(
    foundation: fn() -> MaterialRuntimeFoundation,
    periods: u64,
    mut selected: impl FnMut(u64, &EconomicContentAdmission, &mut ProductionSnapshot) -> bool,
) -> bool {
    let admission = EconomicContentAdmission::from_foundation(foundation())
        .expect("the observer admits the country");
    let catalog = admission.material_catalog();
    let mut history = OrderHistory::from_opening(catalog, admission.initial_register().state())
        .expect("the order history opens");
    let foundation = foundation();
    let composition = foundation.labor().clone();
    let mut live = foundation.into_session().expect("a typed replay session");
    for period in 1..=periods {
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
        let digest = content_digest::sha256_of(tick.material().receipt_bytes());
        let prior = live.material();
        let next = tick.material().register();
        let orders = lifecycle::validate_period(catalog, prior.state(), next.state(), &receipts)
            .unwrap_or_else(|error| panic!("the reader refuses period {period}: {error:?}"));
        history
            .record(catalog, prior.state(), &orders)
            .unwrap_or_else(|error| panic!("the order history refuses period {period}: {error:?}"));
        let mut production = super::project_economic_current(
            admission.view(),
            catalog,
            next,
            Some(prior),
            Some((&receipts, digest)),
            &history,
        )
        .unwrap_or_else(|error| panic!("the projection refuses period {period}: {error:?}"));
        let events: Vec<StoredEvent> = tick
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
        production.staffing_accounts = super::staffing::project_staffing_accounts(
            &composition,
            tick.graph_report().result_stable_graph().into(),
            next,
            Some((&opening).into()),
            &events,
            Some(&receipts),
        )
        .unwrap_or_else(|error| panic!("the staffing accounts refuse period {period}: {error:?}"));
        live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
            Ok::<_, &str>(ReplayCommitDisposition::Committed)
        })
        .expect("the period commits");
        assert_eq!(live.material().completed_tick(), period);
        if selected(period, &admission, &mut production) {
            return true;
        }
    }
    false
}

/// The reader admits the shipped game's first two periods: from the second, its organization's members pay dues
/// by order (the Director's ruling of 2026-12-10), each a mutual-aid transfer the period's aid rows do not name.
#[test]
#[ignore = "PER-405: the shipped twelve-trade game in memory, about three minutes for two periods"]
fn the_reader_admits_the_shipped_game_s_dues() {
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0026_1640_5121));
    let mut live = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        campaign,
    )
    .expect("the national game captures")
    .create_foundation(
        ReplaySessionId::try_from("shipped/national-dues").expect("session identity"),
        ReplaySeed::new(319),
    )
    .expect("the shipped game builds the foundation")
    .into_session()
    .expect("a typed replay session");
    let mut dues = 0;
    for period in 1..=2 {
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
            .prepare_advance_with_organizer(&actions, None)
            .expect("the period is prepared");
        let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
            .expect("the period's receipts decode");
        dues += receipts
            .wage_shares
            .iter()
            .filter(|row| row.transfer_ordinal.is_some())
            .count();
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
    assert!(dues > 0, "the members paid dues by the second period");
}
