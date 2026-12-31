use super::history;
use super::projection;
use super::projection::ProductionProjectionError;
use crate::economic_catalog::CapturedEconomicCatalog;
use crate::michigan_content::MichiganContentPreset;
use crate::michigan_material::{MichiganDeliveryPreset, MichiganMaterialCatalog};
use crate::production_observation::PhysicalRouteIndex;
use crate::production_observation::ProductionSnapshot;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_kernel::content_digest;
use babylon_practice_contract::OrderedPracticeActionBatch;
use babylon_tick::material_world;
use babylon_tick::replay_session::ReplayCommitDisposition;
use history::OrderHistory;
use std::collections::BTreeSet;

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "`projection_uses_exact_committed_state_and_refuses_future_history` keeps one authored boundary's fixture and assertions together"
)]
fn projection_uses_exact_committed_state_and_refuses_future_history() {
    let preset = MichiganDeliveryPreset::Standard;
    let session = MichiganContentPreset::new_campaign(preset)
        .create_foundation(&crate::test_support::catalog())
        .expect("the authored catalog builds the foundation")
        .into_session()
        .expect("the fixture opens a session");
    let opening = session.material().clone();
    let initial = projection::project_material_observation(
        &crate::test_support::catalog(),
        preset,
        &opening,
        None,
        &[],
    )
    .expect("the fixture projection accepts the authored input");
    assert!(initial.provenance[0].starts_with("Designed finite 16-period economic circuit"));
    assert_eq!(initial.freight.len(), 0);
    assert_eq!(initial.events.len(), 0);
    assert!(initial.material_balance.is_none());
    assert_eq!(initial.labor_accounts.len(), 5);
    assert!(initial
        .labor_accounts
        .iter()
        .all(|row| { row.completed.is_none() && row.next_opening_period == 1 }));
    assert!(initial.sites.iter().all(|site| {
        site.processes
            .iter()
            .all(|process| process.produced_batches.is_none())
    }));
    let actions =
        OrderedPracticeActionBatch::empty(session.graph_session().session_identity().clone(), 1)
            .expect("the empty authored batch constructs");
    let prepared = session
        .prepare_advance(&actions)
        .expect("the session prepares the authored advance");
    let next = prepared.material();
    let receipt = material_world::decode_material_receipts(next.receipt_bytes())
        .expect("the canonical bytes decode into the declared type");
    let history = vec![(
        opening.clone(),
        receipt,
        content_digest::sha256_of(next.receipt_bytes()),
    )];
    let snapshot = projection::project_material_observation(
        &crate::test_support::catalog(),
        preset,
        next.register(),
        Some(&opening),
        &history,
    )
    .expect("the fixture projection accepts the authored input");
    let starved = snapshot
        .sites
        .iter()
        .find(|site| site.industry_code.as_deref() == Some("332"))
        .expect("the fixture holds the searched element");
    assert_eq!(starved.processes[0].planned_batches, Some(0));
    assert_eq!(starved.processes[0].produced_batches, Some(0));
    assert!(!history[0]
        .1
        .production
        .iter()
        .any(|row| crate::michigan_economy::digest_hex(&row.site_id.as_bytes()) == starved.id));
    assert!(!snapshot
        .events
        .iter()
        .any(|event| event.kind == "production"
            && event
                .subject_site_ids
                .iter()
                .any(|site| *site == starved.id)));
    assert_eq!(
        snapshot
            .freight
            .iter()
            .map(|lot| lot.quantity)
            .collect::<Vec<_>>(),
        next.register()
            .state()
            .freight
            .iter()
            .map(|lot| lot.quantity)
            .collect::<Vec<_>>()
    );
    assert!(snapshot.events.iter().all(|event| event.period == 1));
    assert_eq!(
        projection::project_material_observation(
            &crate::test_support::catalog(),
            preset,
            &opening,
            None,
            &history
        ),
        Err(ProductionProjectionError::History)
    );
    assert_eq!(
        projection::project_material_observation(
            &crate::test_support::catalog(),
            preset,
            next.register(),
            Some(&opening),
            &[]
        ),
        Err(ProductionProjectionError::History)
    );
}

#[test]
fn projection_provenance_uses_the_saved_campaign_horizon() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../content/scenarios/michigan/defines.toml"
    ));
    let catalog = MichiganMaterialCatalog::from_defines_toml(&source.replace(
        "DURATION = { kind = \"continuous\" }",
        "DURATION = { kind = \"finite\", final_period = 8 }",
    ))
    .expect("the authored input admits the derived value");
    let foundation = MichiganContentPreset::FourWeekStandard
        .create_foundation(&catalog)
        .expect("the authored catalog builds the foundation");
    let capture = CapturedEconomicCatalog::from_michigan(&catalog)
        .expect("the Michigan fixture content loads");
    let decoded = CapturedEconomicCatalog::decode(capture.canonical_bytes(), capture.digest())
        .expect("the committed canonical bytes decode");
    let snapshot = projection::project_economic_current(
        decoded.view(),
        foundation.material_catalog(),
        foundation.initial_register(),
        None,
        None,
        &OrderHistory::from_opening(
            foundation.material_catalog(),
            foundation.initial_register().state(),
        )
        .expect("the opening register admits its sections"),
    )
    .expect("the fixture projection accepts the authored input");
    assert_eq!(
        snapshot.duration,
        babylon_kernel::clock::CampaignDuration::Finite { final_period: 8 }
    );
    assert!(snapshot.provenance[0].starts_with("Designed finite 8-period economic circuit"));
}

fn period_three(preset: MichiganDeliveryPreset) -> ProductionSnapshot {
    let mut session = MichiganContentPreset::new_campaign(preset)
        .create_foundation(&crate::test_support::catalog())
        .expect("the authored catalog builds the foundation")
        .into_session()
        .expect("the fixture opens a session");
    let mut history = Vec::new();
    let mut opening = None;
    for tick in 1..=3 {
        let actions = OrderedPracticeActionBatch::empty(
            session.graph_session().session_identity().clone(),
            tick,
        )
        .expect("the empty authored batch constructs");
        let next = session
            .prepare_advance(&actions)
            .expect("the session prepares the authored advance");
        history.push((
            session.material().clone(),
            material_world::decode_material_receipts(next.material().receipt_bytes())
                .expect("the canonical bytes decode into the declared type"),
            content_digest::sha256_of(next.material().receipt_bytes()),
        ));
        opening = Some(session.material().clone());
        session
            .commit_prepared_and_publish(&mut CollectingSink::default(), next, |_, _| {
                Ok::<_, ()>(ReplayCommitDisposition::Committed)
            })
            .expect("the prepared period commits");
    }
    projection::project_material_observation(
        &crate::test_support::catalog()
            .with_preset(preset)
            .expect("the fixture builder accepts the authored options"),
        preset,
        session.material(),
        opening.as_ref(),
        &history,
    )
    .expect("the fixture projection accepts the authored input")
}

#[test]
fn physical_projection_preserves_good_identity_and_delivery_delay_causality() {
    let standard = period_three(MichiganDeliveryPreset::Standard);
    let delayed = period_three(MichiganDeliveryPreset::Delayed);
    let macomb = |snapshot: &ProductionSnapshot| {
        snapshot
            .sites
            .iter()
            .find(|site| site.is_in_county("26099"))
            .expect("the fixture holds the searched element")
            .processes[0]
            .produced_batches
    };
    // The first 32 rolling batches consume 320 of the 600 billet units.
    // Standard freight delivers those 320 sheets in period 2: 32 panel
    // batches at 10 sheets each fill the 8-per-week × 4-week capacity.
    // The three-period delayed route has not arrived by period 3.
    assert_eq!(macomb(&standard), Some(32));
    assert_eq!(macomb(&delayed), Some(0));
    for site in standard
        .sites
        .iter()
        .filter(|site| site.industry_code.as_deref() == Some("311"))
    {
        assert_eq!(
            site,
            delayed
                .sites
                .iter()
                .find(|other| other.id == site.id)
                .expect("the fixture holds the searched element")
        );
    }
    for route in &standard.routes {
        let supplier = standard
            .sites
            .iter()
            .find(|site| site.id == route.supplier_site_id)
            .expect("the fixture holds the searched element");
        let buyer = standard
            .sites
            .iter()
            .find(|site| site.id == route.buyer_site_id)
            .expect("the fixture holds the searched element");
        assert!(supplier
            .processes
            .iter()
            .any(|process| process.output_good_id == route.good_id
                && process.output_unit_id == route.unit_id));
        assert!(buyer
            .processes
            .iter()
            .flat_map(|process| &process.inputs)
            .any(|input| input.good_id == route.good_id && input.unit_id == route.unit_id));
        assert!(standard
            .freight
            .iter()
            .filter(|lot| lot.route_id == route.physical_route_id)
            .all(|lot| lot.good_id == route.good_id && lot.unit_id == route.unit_id));
    }
}

#[test]
fn delivery_delay_changes_staffed_time_budgets_and_preserves_unaffected_food() {
    let standard = period_three(MichiganDeliveryPreset::Standard);
    let delayed = period_three(MichiganDeliveryPreset::Delayed);
    for account in &standard.labor_accounts {
        let twin = delayed
            .labor_accounts
            .iter()
            .find(|row| row.site_id == account.site_id && row.unit_id == account.unit_id)
            .expect("the fixture holds the searched element");
        let a = account
            .completed
            .as_ref()
            .expect("the fixture set the optional field before this read");
        let b = twin
            .completed
            .as_ref()
            .expect("the fixture set the optional field before this read");
        assert_eq!(a.period, 3);
        assert_eq!(a.used.checked_add(a.unused), Some(a.opening));
        assert_eq!(b.used.checked_add(b.unused), Some(b.opening));
        let site = standard
            .sites
            .iter()
            .find(|site| site.id == account.site_id)
            .expect("the fixture holds the searched element");
        if site.industry_code.as_deref() == Some("332") {
            // Four workers × 40 hours × four weeks supply 640 hours;
            // the 32 panel batches each consume 20 hours in period 3.
            assert_eq!(a.used, 640);
            assert!(a.used > b.used);
            assert_eq!(b.used, 0);
            assert_eq!((a.opening, b.opening), (640, 0));
            assert_eq!((a.unused, b.unused), (0, 0));
        } else if site.industry_code.as_deref() == Some("311") {
            assert_eq!(account, twin);
        }
    }
}

#[test]
fn native_route_projection_keeps_every_relation_and_shares_exact_stage_definitions() {
    let snapshot = period_three(MichiganDeliveryPreset::Standard);
    let index = PhysicalRouteIndex::try_new(&snapshot)
        .expect("the authored fixture satisfies the constructor invariants");
    let unique: BTreeSet<_> = snapshot
        .routes
        .iter()
        .map(|row| &row.physical_route_id)
        .collect();
    assert_eq!(snapshot.physical_routes.len(), unique.len());
    assert_ne!(snapshot.routes.len(), 0);
    for relation in &snapshot.routes {
        let definition = index
            .get(relation)
            .expect("the fixture holds the addressed entry");
        assert_eq!(definition.id, relation.physical_route_id);
        assert_eq!(
            definition.travel_periods,
            definition
                .stages
                .iter()
                .map(|stage| stage.travel_periods)
                .sum::<u64>()
        );
        assert_eq!(
            relation.backlog,
            relation
                .ordered
                .checked_sub(relation.shipped)
                .expect("the fixture arithmetic stays in range")
        );
        for other in snapshot
            .routes
            .iter()
            .filter(|row| row.physical_route_id == relation.physical_route_id)
        {
            assert!(std::ptr::eq(
                definition,
                index
                    .get(other)
                    .expect("the fixture holds the addressed entry")
            ));
        }
    }
}

#[test]
fn shared_physical_definitions_equal_actual_closed_material_route_rows() {
    let preset = MichiganDeliveryPreset::Standard;
    let session = MichiganContentPreset::new_campaign(preset)
        .create_foundation(&crate::test_support::catalog())
        .expect("the authored catalog builds the foundation")
        .into_session()
        .expect("the fixture opens a session");
    let actions =
        OrderedPracticeActionBatch::empty(session.graph_session().session_identity().clone(), 1)
            .expect("the empty authored batch constructs");
    let opening = session.material().clone();
    let next = session
        .prepare_advance(&actions)
        .expect("the session prepares the authored advance");
    let receipts = material_world::decode_material_receipts(next.material().receipt_bytes())
        .expect("the canonical bytes decode into the declared type");
    let history = vec![(
        opening.clone(),
        receipts,
        content_digest::sha256_of(next.material().receipt_bytes()),
    )];
    let snapshot = projection::project_material_observation(
        &crate::test_support::catalog(),
        preset,
        next.material().register(),
        Some(&opening),
        &history,
    )
    .expect("the fixture projection accepts the authored input");
    let index = PhysicalRouteIndex::try_new(&snapshot)
        .expect("the authored fixture satisfies the constructor invariants");
    let actual = next.material().register().state();
    let catalog = session.catalog();
    assert_eq!(snapshot.routes.len(), catalog.supplier_routes.len());
    for supplier in &catalog.supplier_routes {
        let relation = snapshot
            .routes
            .iter()
            .find(|row| {
                row.id
                    == crate::michigan_economy::digest_hex(&super::routes::relation_digest((
                        supplier.buyer_site_id,
                        supplier.supplier_site_id,
                        supplier.good_id,
                        supplier.unit_id,
                    )))
            })
            .expect("the fixture holds the searched element");
        let definition = index
            .get(relation)
            .expect("the fixture holds the addressed entry");
        let expected: Vec<_> = catalog
            .route_stages
            .iter()
            .filter(|row| row.route_id == supplier.route_id)
            .collect();
        assert_eq!(definition.stages.len(), expected.len());
        for stage in expected {
            let projected = definition
                .stages
                .iter()
                .find(|row| row.stage_index == stage.stage_index)
                .expect("the fixture holds the searched element");
            assert_eq!(projected.travel_periods, u64::from(stage.travel_periods));
            let mut capacities: Vec<_> = actual
                .route_stage_capacities
                .iter()
                .filter(|row| {
                    row.route_id == supplier.route_id && row.stage_index == stage.stage_index
                })
                .map(|row| crate::michigan_economy::digest_hex(&row.corridor_id.as_bytes()))
                .collect();
            capacities.sort_unstable();
            assert_eq!(projected.capacity_ids, capacities);
        }
    }
}
