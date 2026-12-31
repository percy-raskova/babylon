use std::io::Write;
use std::sync::OnceLock;

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_state::StableGraphState;

use babylon_practice_contract::OrderedPracticeActionBatch;
use babylon_tick::material_replay::PreparedMaterialTick;
use babylon_tick::material_staffing::StaffingComposition;
use babylon_tick::replay_session::ReplayCommitDisposition;

use serde_json::Value;

use super::evidence;
use crate::identity::CampaignId;
use crate::material_envelope::CommittedMaterialTickEnvelope;
use crate::michigan_content::MichiganContentPreset;
use crate::michigan_economy;
use crate::michigan_material::MichiganDeliveryPreset;
use crate::observer_reader::{ObserverEconomySnapshot, ObserverVisibility};
use crate::production_observation::PhysicalRouteIndex;
use crate::production_observation::ProductionFreightCapacityOrder;
use crate::production_observation::ProductionSnapshot;
use crate::production_observation::ProductionStaffingAccount;
use crate::production_projection;
use crate::production_projection::staffing;
use crate::runtime;
use crate::CompletedHouseholdBalance;
use crate::GoodsPriceBasis;
use crate::GoodsPriceReason;
use crate::ProductionHouseholdKind;
use babylon_tick::choice_receipt::ChoiceReceiptRef;
use babylon_tick::material_world;
use evidence::{
    EvidenceScope, EvidenceWriter, ProductionEvidenceDigest, ProductionEvidenceError, DOMAIN,
    MAX_EVIDENCE_BYTES, MAX_ROWS, VERSION,
};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::io;
use uuid::Uuid;

/// Exercises the existing engine, canonical envelope, publication and projector.
/// The commit callback is an in-memory sink; this is not live-Postgres evidence.
#[allow(
    clippy::too_many_lines,
    reason = "`published_observations` keeps one authored boundary's fixture and assertions together"
)]
fn published_observations() -> &'static [ObserverEconomySnapshot] {
    static OBSERVATIONS: OnceLock<Vec<ObserverEconomySnapshot>> = OnceLock::new();
    OBSERVATIONS.get_or_init(|| {
        let preset = MichiganDeliveryPreset::Standard;
        let foundation = MichiganContentPreset::new_campaign(preset)
            .create_foundation(&crate::test_support::catalog())
            .expect("the authored catalog builds the foundation");
        let foundation_digest = foundation.digest();
        let composition = foundation.labor().clone();
        let mut session = foundation
            .into_session()
            .expect("the fixture opens a session");
        let campaign = CampaignId::from_uuid(Uuid::from_u128(293));
        let mut observation = ObserverEconomySnapshot {
            campaign_id: campaign.as_uuid().to_string(),
            resolve_tick: 0,
            foundation_digest: michigan_economy::digest_hex(&foundation_digest),
            nominal_world_hash: None,
            tick_content_hash: None,
            envelope_digest: None,
            visibility: ObserverVisibility::FullObserver,
            counties: vec![],
            production: Some(
                production_projection::project_material_observation(
                    &crate::test_support::catalog(),
                    preset,
                    session.material(),
                    None,
                    &[],
                )
                .expect("the fixture projection accepts the authored input"),
            ),
        };
        observation
            .production
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .staffing_accounts = staffing::project_staffing_accounts(
            &composition,
            (&session
                .graph_session()
                .stable_graph_state()
                .expect("the fixture graph has a stable state"))
                .into(),
            session.material(),
            None,
            &[],
            None,
        )
        .expect("the fixture projection accepts the authored input");
        let mut result = vec![observation.clone()];
        let mut history = Vec::new();
        let mut sink = CollectingSink::default();
        for tick in 1..=3 {
            let actions = OrderedPracticeActionBatch::empty(
                session.graph_session().session_identity().clone(),
                tick,
            )
            .expect("the empty authored batch constructs");
            let opening = session.material().clone();
            let opening_graph = session
                .graph_session()
                .stable_graph_state()
                .expect("the fixture graph has a stable state");
            let prepared = session
                .prepare_advance(&actions)
                .expect("the session prepares the authored advance");
            let staffing = prepared_staffing(&composition, &opening_graph, &prepared);
            let identity = *prepared.identity();
            let receipt =
                material_world::decode_material_receipts(prepared.material().receipt_bytes())
                    .expect("the canonical bytes decode into the declared type");
            let families = runtime::prepare_committed_tick(prepared.graph_report())
                .expect("the fixture prepares the authored state")
                .into_material_families(identity.tick_content_hash())
                .expect(
                    "the fixture call `into_material_families` succeeds for the authored inputs",
                );
            let envelope = CommittedMaterialTickEnvelope::compose(
                campaign,
                &identity,
                families,
                prepared.material().register().canonical_bytes(),
                prepared.material().receipt_bytes(),
                None,
            )
            .expect("the fixture call `compose` succeeds for the authored inputs");
            let (ack, _) = session
                .commit_prepared_and_publish(&mut sink, prepared, |_, _| {
                    Ok::<_, ()>(ReplayCommitDisposition::Committed)
                })
                .expect("the prepared period commits");
            history.push((opening.clone(), receipt, ack.receipt_digest()));
            observation.resolve_tick = ack.resolve_tick();
            observation.tick_content_hash = Some(michigan_economy::digest_hex(
                ack.tick_content_hash().as_bytes(),
            ));
            observation.envelope_digest = Some(michigan_economy::digest_hex(&envelope.digest()));
            observation.nominal_world_hash =
                Some(michigan_economy::digest_hex(&ack.result_world_hash()));
            observation.production = Some(
                production_projection::project_material_observation(
                    &crate::test_support::catalog(),
                    preset,
                    session.material(),
                    Some(&opening),
                    &history,
                )
                .expect("the fixture projection accepts the authored input"),
            );
            observation
                .production
                .as_mut()
                .expect("the fixture set the optional field before this borrow")
                .staffing_accounts = staffing;
            result.push(observation.clone());
        }
        result
    })
}

fn prepared_staffing(
    composition: &StaffingComposition,
    opening: &StableGraphState,
    prepared: &PreparedMaterialTick<HypergraphStore>,
) -> Vec<ProductionStaffingAccount> {
    let report = prepared.graph_report();
    let events = report
        .successful_event_batch()
        .events()
        .iter()
        .map(|event| crate::stored_tick::StoredEvent {
            emitting_rule: event.emitting_rule().to_owned(),
            choice_receipt_ordinal: event
                .choice_receipt()
                .map(ChoiceReceiptRef::encounter_ordinal),
            event_type: event.event_type().to_owned(),
            fields: event.fields().to_vec(),
        })
        .collect::<Vec<_>>();
    staffing::project_staffing_accounts(
        composition,
        report.result_stable_graph().into(),
        prepared.material().register(),
        Some(opening.into()),
        &events,
        Some(
            &babylon_tick::material_world::decode_material_receipts(
                prepared.material().receipt_bytes(),
            )
            .expect("the canonical bytes decode into the declared type"),
        ),
    )
    .expect("the fixture projection accepts the authored input")
}

fn committed() -> ObserverEconomySnapshot {
    published_observations()[1].clone()
}

fn digest(snapshot: &mut ObserverEconomySnapshot) -> ProductionEvidenceDigest {
    snapshot
        .production_evidence_digest()
        .expect("the evidence body has a digest")
        .expect("the nested fixture result is present")
}

/// Add the disclosure families absent from the small regional engine fixture.
/// All state/receipt projections are tested at their authenticated seams; this
/// fixture tests that the public evidence encoder binds every disclosed field.
fn full_disclosure() -> ObserverEconomySnapshot {
    use crate::production_observation::{
        CompletedProductionFinalDemand, CompletedProductionMerchantHandling,
        ProductionFinalDemandAccount, ProductionFinalDemandOrder, ProductionHandlingCoefficient,
        ProductionMerchantHandlingAccount, ProductionMerchantHandlingOrder, ProductionOutboundKind,
    };
    let mut observation = committed();
    let production = observation
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow");
    let site = production.sites[0].id.clone();
    let stock = production.sites[0].inventory[0].clone();
    road_disclosure(production);
    production
        .merchant_handling_accounts
        .push(ProductionMerchantHandlingAccount {
            site_id: site.clone(),
            capacity_id: "handling-capacity".to_owned(),
            labor_unit_id: "labor".to_owned(),
            coefficients: vec![ProductionHandlingCoefficient {
                supplier_site_ids: vec!["nearby".to_owned(), "reserve".to_owned()],
                good_id: stock.good_id.clone(),
                unit_id: stock.unit_id.clone(),
                grams_per_unit: 10,
                hours_per_unit: 2,
            }],
            completed: Some(CompletedProductionMerchantHandling {
                period: 1,
                needed_hours: 12,
                used_hours: 6,
                handled_grams: 30,
                orders: vec![ProductionMerchantHandlingOrder {
                    order_id: "final-order".to_owned(),
                    kind: ProductionOutboundKind::LocalFinalDemand,
                    good_id: stock.good_id.clone(),
                    unit_id: stock.unit_id.clone(),
                    requested: 10,
                    feasible_quantity: 6,
                    handled_quantity: 3,
                    needed_hours: 12,
                    used_hours: 6,
                    remaining_unshipped: 7,
                }],
            }),
        });
    production
        .final_demand_accounts
        .push(ProductionFinalDemandAccount {
            total_order_count: 1,
            expired: 0,
            demand_principal_id: "county-demand".to_owned(),
            location: "county:26163"
                .parse()
                .expect("the authored literal parses as the declared type"),
            good_id: stock.good_id.clone(),
            unit_id: stock.unit_id.clone(),
            good: stock.good,
            unit: stock.unit,
            ordered: 10,
            fulfilled: 3,
            outstanding: 7,
            retail_stock_on_hand: 7,
            retailer_site_ids: vec![site.clone()],
            orders: vec![ProductionFinalDemandOrder {
                expired: 0,
                order_id: "final-order".to_owned(),
                retailer_site_id: site,
                ordered: 10,
                fulfilled: 3,
                outstanding: 7,
            }],
            completed: Some(CompletedProductionFinalDemand {
                period: 1,
                opening_fulfilled: 0,
                newly_fulfilled: 3,
                closing_fulfilled: 3,
            }),
        });
    household_disclosure(production);
    support_disclosure(production);
    price_disclosure(production);
    production.staffing_accounts[0].members[0].compensation = Some(
        crate::production_observation::ProductionLaborCompensation::Wage {
            hourly_micro_units: 3,
        },
    );
    observation
}

fn road_disclosure(production: &mut ProductionSnapshot) {
    use crate::production_observation::{ProductionPhysicalEdge, ProductionRoadSource};
    production.physical_edges = vec![
        ProductionPhysicalEdge {
            id: "edge-a".to_owned(),
            shape_e7: vec![[-830_000_000, 420_000_000], [-830_001_000, 420_001_000]],
            distance_mm: 17_000,
        },
        ProductionPhysicalEdge {
            id: "edge-b".to_owned(),
            shape_e7: vec![[-830_001_000, 420_001_000], [-830_003_000, 420_003_000]],
            distance_mm: 33_000,
        },
    ];
    production.physical_routes[0].physical_edge_ids =
        vec!["edge-a".into(), "edge-b".into(), "edge-a".into()];
    production.physical_routes[0].distance_mm = Some(67_000);
    production.road_source = Some(ProductionRoadSource {
        pbf_sha256: "pbf-sha".to_owned(),
        pbf_bytes: 100,
        pbf_url: "https://example.org/roads.pbf".to_owned(),
        replication_timestamp: "2026-09-09T00:00:00Z".to_owned(),
        footprint_sha256: "footprint-sha".to_owned(),
        buffer_degrees_e7: 200_000,
        extraction_version: "extract-v1".to_owned(),
        distance_version: "integer-v1".to_owned(),
        routing_profile_version: "michigan-freight-routing-v1".to_owned(),
        graph_sha256: "graph-sha".to_owned(),
    });
}

fn household_disclosure(production: &mut ProductionSnapshot) {
    let final_account = &production.final_demand_accounts[0];
    production
        .household_accounts
        .push(crate::ProductionHouseholdAccount {
            kind: ProductionHouseholdKind::Ordinary,
            demand_principal_id: final_account.demand_principal_id.clone(),
            location: final_account.location,
            good_id: final_account.good_id.clone(),
            unit_id: final_account.unit_id.clone(),
            good: final_account.good.clone(),
            unit: final_account.unit.clone(),
            household_count: 2,
            person_count: 4,
            retailer_site_id: final_account.retailer_site_ids[0].clone(),
            stock_on_hand: 7,
            required_per_period: 4,
            completed: Some(crate::CompletedHouseholdBalance {
                population_basis: None,
                period: 1,
                opening_stock: 8,
                received: 3,
                support_granted: 0,
                support_dispatched: 0,
                required: 4,
                consumed: 4,
                unmet: 0,
                closing_stock: 7,
                desired: 4,
                requested: 4,
                admitted: 4,
                fulfilled: 3,
                expired: 1,
            }),
        });
}

/// The encoder must bind gift identities and exact mass as disclosed fields.
fn support_disclosure(production: &mut ProductionSnapshot) {
    use crate::production_observation::ProductionAidCapacityOrder;
    let household = &production.household_accounts[0];
    let route = production.routes[0].physical_route_id.clone();
    let reservation = &mut production.freight_capacity_accounts[0]
        .completed
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .reservations[0];
    reservation.opening_available_grams += 42_000;
    reservation.newly_reserved_grams += 42_000;
    reservation.support_orders = (1..=2)
        .map(|quantity| ProductionAidCapacityOrder {
            commitment_id: format!("support-{quantity}"),
            mandate_id: format!("support-mandate-{quantity}"),
            donor_principal_id: household.demand_principal_id.clone(),
            recipient_principal_id: "independent-recipient".into(),
            route_id: route.to_string(),
            good_id: household.good_id.clone(),
            unit_id: household.unit_id.clone(),
            dispatched: quantity,
            grams_per_unit: 14_000,
            reserved_grams: quantity * 14_000,
        })
        .collect();
}

#[test]
fn diagnostic_field_census_reconciles_the_complete_serialized_scope() {
    let mut observation = full_disclosure();
    let scope = EvidenceScope {
        campaign_id: &observation.campaign_id,
        resolve_tick: observation.resolve_tick,
        foundation_digest: &observation.foundation_digest,
        tick_content_hash: observation.tick_content_hash.as_deref(),
        envelope_digest: observation.envelope_digest.as_deref(),
        nominal_world_hash: observation.nominal_world_hash.as_deref(),
        visibility: "full_observer",
        production: observation
            .production
            .as_ref()
            .expect("the fixture set the optional field before this read"),
    };
    let encoded = serde_json::to_vec(&scope).expect("the value serializes to canonical JSON bytes");
    assert_eq!(
        evidence::diagnostic_value_bytes(&scope)
            .expect("the fixture call `diagnostic_value_bytes` succeeds for the authored inputs"),
        encoded.len()
    );
    assert!(evidence::diagnostic_field_sizes(&scope, encoded.len()).is_ok());
    assert!(evidence::diagnostic_field_sizes(&scope, encoded.len() + 1).is_err());
    let admitted = observation
        .production_evidence_digest()
        .expect("the evidence body has a digest")
        .expect("the nested fixture result is present");
    assert_eq!(admitted.body_bytes(), encoded.len());
}

#[test]
fn collective_resident_goods_preserve_person_needs_without_inventing_households() {
    let mut observation = full_disclosure();
    let household = &mut observation
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .household_accounts[0];
    household.kind = ProductionHouseholdKind::CollectiveResidence;
    household.household_count = 0;
    assert!(observation.production_evidence_digest().is_ok());
}

fn household_balance(observation: &mut ObserverEconomySnapshot) -> &mut CompletedHouseholdBalance {
    observation
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .household_accounts[0]
        .completed
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
}

#[test]
fn a_unit_asked_of_two_sellers_passes_the_need_once_asked_but_not_once_admitted() {
    let mut observation = full_disclosure();
    // Four desired: the unit the first seller could not sell is asked again of the next, five asked in all.
    let balance = household_balance(&mut observation);
    assert_eq!((balance.desired, balance.requested), (4, 4));
    balance.requested = 5;
    assert!(observation.production_evidence_digest().is_ok());
    // Five admitted of a need of four counts a unit twice.
    let balance = household_balance(&mut observation);
    balance.admitted = 5;
    balance.expired = 2;
    assert_eq!(
        observation.production_evidence_digest(),
        Err(ProductionEvidenceError::InvalidIdentity)
    );
}

#[test]
fn residence_kinds_bind_goods_and_services_and_refuse_lost_or_invalid_counts() {
    use crate::{
        CompletedHouseholdService, ProductionHouseholdKind as Kind,
        ProductionHouseholdServiceAccount,
    };
    let mut observation = full_disclosure();
    let production = observation
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow");
    let household = &mut production.household_accounts[0];
    household.kind = Kind::CollectiveResidence;
    household.household_count = 0;
    production
        .household_service_accounts
        .push(ProductionHouseholdServiceAccount {
            kind: Kind::CollectiveResidence,
            demand_principal_id: household.demand_principal_id.clone(),
            location: household.location,
            good_id: "care".into(),
            unit_id: "service-hour".into(),
            good: "care".into(),
            unit: "service-hour".into(),
            household_count: 0,
            person_count: 4,
            provider_site_ids: vec!["care-provider".into()],
            required_per_period: 4,
            completed: Some(CompletedHouseholdService {
                population_basis: None,
                period: 1,
                required: 4,
                requested: 4,
                admitted: 3,
                performed: 3,
                satisfied: 3,
                unmet: 1,
                unused: 0,
                expired: 0,
            }),
        });
    let collective = digest(&mut observation);
    let encoded = serde_json::to_value(&observation).expect("the value serializes to JSON");
    for family in ["household_accounts", "household_service_accounts"] {
        for (kind, persons, households) in [
            ("ordinary", 4, 0),
            ("ordinary", 1, 2),
            ("collective_residence", 0, 0),
            ("collective_residence", 4, 1),
        ] {
            let mut invalid = encoded.clone();
            let row = &mut invalid["production"][family][0];
            row["kind"] = serde_json::json!(kind);
            row["person_count"] = serde_json::json!(persons);
            row["household_count"] = serde_json::json!(households);
            let mut invalid: ObserverEconomySnapshot =
                serde_json::from_value(invalid).expect("the JSON value matches the declared type");
            assert_eq!(
                invalid.production_evidence_digest(),
                Err(ProductionEvidenceError::InvalidIdentity)
            );
        }
        let mut missing = encoded.clone();
        missing["production"][family][0]
            .as_object_mut()
            .expect("the JSON fixture field is an object")
            .remove("kind");
        assert!(serde_json::from_value::<ObserverEconomySnapshot>(missing).is_err());
        let mut unknown = encoded.clone();
        unknown["production"][family][0]["kind"] = serde_json::json!("invented");
        assert!(serde_json::from_value::<ObserverEconomySnapshot>(unknown).is_err());
    }
    let production = observation
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow");
    production.household_accounts[0].kind = Kind::Ordinary;
    production.household_accounts[0].household_count = 2;
    production.household_service_accounts[0].kind = Kind::Ordinary;
    production.household_service_accounts[0].household_count = 2;
    assert_ne!(digest(&mut observation), collective);
}

#[test]
fn household_support_flows_conserve_stock_and_change_disclosed_evidence() {
    let mut before = full_disclosure();
    let mut supported = before.clone();
    let household = &mut supported
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .household_accounts[0];
    let done = household
        .completed
        .as_mut()
        .expect("the fixture set the optional field before this borrow");
    done.support_granted = 5;
    done.support_dispatched = 3;
    done.closing_stock = 9;
    household.stock_on_hand = 9;
    assert_ne!(digest(&mut before), digest(&mut supported));
    let mut unaccounted = supported;
    unaccounted
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .household_accounts[0]
        .completed
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .support_dispatched = 2;
    assert_eq!(
        unaccounted.production_evidence_digest(),
        Err(ProductionEvidenceError::InvalidIdentity)
    );
}

#[test]
fn presentation_multisets_permute_without_changing_evidence_identity() {
    let mut before = full_disclosure();
    let mut permuted = before.clone();
    let rows = permuted
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow");
    rows.sites.reverse();
    for site in &mut rows.sites {
        site.inventory.reverse();
        site.processes.reverse();
        for process in &mut site.processes {
            process.inputs.reverse();
            process.labor.reverse();
            for input in &mut process.inputs {
                input.supplier_site_ids.reverse();
            }
        }
    }
    for merchant in &mut rows.merchant_handling_accounts {
        for good in &mut merchant.coefficients {
            good.supplier_site_ids.reverse();
        }
    }
    rows.routes.reverse();
    rows.physical_routes.reverse();
    for route in &mut rows.physical_routes {
        route.stages.reverse();
        for stage in &mut route.stages {
            stage.capacity_ids.reverse();
        }
    }
    rows.freight.reverse();
    rows.physical_edges.reverse();
    rows.labor_accounts.reverse();
    rows.staffing_accounts.reverse();
    for pool in &mut rows.staffing_accounts {
        pool.members.reverse();
    }
    rows.freight_capacity_accounts.reverse();
    for account in &mut rows.freight_capacity_accounts {
        account.route_ids.reverse();
        account.merchant_site_ids.reverse();
        if let Some(completed) = &mut account.completed {
            completed.reservations.reverse();
            for reservation in &mut completed.reservations {
                reservation.orders.reverse();
                reservation.support_orders.reverse();
            }
        }
    }
    rows.material_balance
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .rows
        .reverse();
    rows.provenance.reverse();
    rows.freight_order_definitions.reverse();
    assert_eq!(digest(&mut before), digest(&mut permuted));
}

#[test]
fn physical_path_repetition_vertex_order_and_event_sequence_remain_semantic() {
    let mut before = full_disclosure();
    for mutation in [
        |rows: &mut ProductionSnapshot| {
            rows.physical_routes[0].physical_edge_ids.swap(0, 1);
        },
        |rows: &mut ProductionSnapshot| {
            rows.physical_routes[0].physical_edge_ids.pop();
        },
        |rows: &mut ProductionSnapshot| {
            rows.physical_edges[0].shape_e7.reverse();
        },
        |rows: &mut ProductionSnapshot| {
            rows.events.reverse();
        },
    ] {
        let mut changed = before.clone();
        mutation(
            changed
                .production
                .as_mut()
                .expect("the fixture set the optional field before this borrow"),
        );
        assert_ne!(digest(&mut before), digest(&mut changed));
    }
}

fn scalar_changes(value: &Value, pointer: &str, changes: &mut Vec<(String, Value)>) {
    match value {
        Value::Object(values) => {
            for (key, value) in values {
                scalar_changes(
                    value,
                    &format!("{pointer}/{}", key.replace('~', "~0").replace('/', "~1")),
                    changes,
                );
            }
        }
        Value::Array(values) => {
            for (index, value) in values.iter().enumerate() {
                scalar_changes(value, &format!("{pointer}/{index}"), changes);
            }
        }
        Value::String(value) => {
            let replacement = match value.as_str() {
                "Local" => "Staged".to_owned(),
                "Staged" => "Local".to_owned(),
                "Delivery" => "LocalFinalDemand".to_owned(),
                "LocalFinalDemand" => "Delivery".to_owned(),
                "Transport" => "MerchantHandling".to_owned(),
                "MerchantHandling" => "Transport".to_owned(),
                "Production" => "Retail".to_owned(),
                "Observed" => "Designed".to_owned(),
                "Designed" => "Observed".to_owned(),
                _ => format!("{value} changed"),
            };
            changes.push((pointer.to_owned(), Value::String(replacement)));
        }
        Value::Number(number) => {
            let replacement = number.as_i64().map_or_else(
                || {
                    Value::from(
                        number
                            .as_u64()
                            .expect("the JSON fixture field is an unsigned integer")
                            - 1,
                    )
                },
                |n| {
                    Value::from(
                        n.checked_add(1)
                            .expect("the fixture arithmetic stays in range"),
                    )
                },
            );
            changes.push((pointer.to_owned(), replacement));
        }
        Value::Bool(value) => changes.push((pointer.to_owned(), Value::Bool(!value))),
        Value::Null => {}
    }
}

#[test]
fn every_disclosed_scalar_is_bound_or_refused_including_new_accounting_families() {
    let mut before = full_disclosure();
    let expected = digest(&mut before);
    let json = serde_json::to_value(&before).expect("the value serializes to JSON");
    let mut mutations = Vec::new();
    scalar_changes(&json["production"], "/production", &mut mutations);
    let mut checked = 0;
    for (pointer, replacement) in mutations {
        let mut changed = json.clone();
        *changed
            .pointer_mut(&pointer)
            .expect("the fixture call `pointer_mut` succeeds for the authored inputs") =
            replacement;
        // An unknown enum is rejected at the disclosure boundary before hashing.
        let Ok(mut changed) = serde_json::from_value::<ObserverEconomySnapshot>(changed) else {
            continue;
        };
        assert_ne!(
            changed.production_evidence_digest(),
            Ok(Some(expected)),
            "unbound scalar {pointer}"
        );
        checked += 1;
    }
    assert!(
        checked > 300,
        "the actual committed accounts and new DTO families were exercised"
    );
}

#[test]
fn scope_completed_zero_and_absent_preview_are_distinct() {
    let mut before = committed();
    for mutate in [
        |row: &mut ObserverEconomySnapshot| {
            row.campaign_id.push('x');
        },
        |row: &mut ObserverEconomySnapshot| {
            row.resolve_tick += 1;
        },
        |row: &mut ObserverEconomySnapshot| {
            row.foundation_digest.push('x');
        },
        |row: &mut ObserverEconomySnapshot| {
            row.tick_content_hash = None;
        },
        |row: &mut ObserverEconomySnapshot| {
            row.envelope_digest = None;
        },
        |row: &mut ObserverEconomySnapshot| {
            row.nominal_world_hash = None;
        },
        |row: &mut ObserverEconomySnapshot| {
            row.production
                .as_mut()
                .expect("the fixture set the optional field before this borrow")
                .labor_accounts[0]
                .completed = None;
        },
    ] {
        let mut changed = before.clone();
        mutate(&mut changed);
        assert_ne!(digest(&mut before), digest(&mut changed));
    }
    let mut opening = published_observations()[0].clone();
    assert_ne!(digest(&mut opening), digest(&mut before));
    let mut preview = before;
    preview.visibility = ObserverVisibility::KnownPreview;
    assert_eq!(
        preview.production_evidence_digest(),
        Err(ProductionEvidenceError::InvalidIdentity)
    );
    preview.production = None;
    assert_eq!(preview.production_evidence_digest(), Ok(None));
}

#[test]
fn duplicate_principals_and_row_bounds_refuse_instead_of_acquiring_a_digest() {
    let before = full_disclosure();
    for mutate in [
        |rows: &mut ProductionSnapshot| {
            rows.sites.push(rows.sites[0].clone());
        },
        |rows: &mut ProductionSnapshot| {
            let member = rows.staffing_accounts[0].members[0].clone();
            rows.staffing_accounts[0].members.push(member);
        },
        |rows: &mut ProductionSnapshot| {
            rows.physical_edges.push(rows.physical_edges[0].clone());
        },
        |rows: &mut ProductionSnapshot| {
            rows.freight_capacity_accounts
                .push(rows.freight_capacity_accounts[0].clone());
        },
        |rows: &mut ProductionSnapshot| {
            let support = &mut rows.freight_capacity_accounts[0]
                .completed
                .as_mut()
                .expect("the fixture set the optional field before this borrow")
                .reservations[0]
                .support_orders;
            support.push(support[0].clone());
        },
        |rows: &mut ProductionSnapshot| {
            rows.merchant_handling_accounts
                .push(rows.merchant_handling_accounts[0].clone());
        },
        |rows: &mut ProductionSnapshot| {
            let suppliers =
                &mut rows.merchant_handling_accounts[0].coefficients[0].supplier_site_ids;
            suppliers.push(suppliers[0].clone());
        },
        |rows: &mut ProductionSnapshot| {
            rows.final_demand_accounts
                .push(rows.final_demand_accounts[0].clone());
        },
    ] {
        let mut changed = before.clone();
        mutate(
            changed
                .production
                .as_mut()
                .expect("the fixture set the optional field before this borrow"),
        );
        assert_eq!(
            changed.production_evidence_digest(),
            Err(ProductionEvidenceError::InvalidIdentity)
        );
    }
    let mut bounded = before;
    bounded
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .routes = vec![
        bounded
            .production
            .as_ref()
            .expect("the fixture set the optional field before this read")
            .routes[0]
            .clone();
        babylon_material_circuit::MAX_SUPPLIER_ROUTES + 1
    ];
    assert_eq!(
        bounded.production_evidence_digest(),
        Err(ProductionEvidenceError::Bound)
    );
}

#[test]
fn native_requests_larger_than_u64_grams_are_hashed_without_narrowing() {
    let mut observation = committed();
    let expected = digest(&mut observation);
    let production = observation
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow");
    let definition = &mut production.freight_order_definitions[0];
    let prior = definition.id.clone();
    definition.order.requested = u64::MAX;
    definition.order.grams_per_unit = u64::MAX;
    definition.order.dispatched = 0;
    definition.order.remaining_unshipped = u64::MAX;
    definition.order.reserved_grams = 0;
    definition.order.requested_grams = u128::from(u64::MAX) * u128::from(u64::MAX);
    definition.id = crate::production_observation::freight_order_identity(&definition.order)
        .expect("the fixture freight order has an identity")
        .into();
    for account in &mut production.freight_capacity_accounts {
        if let Some(completed) = &mut account.completed {
            for reservation in &mut completed.reservations {
                for reference in &mut reservation.orders {
                    if *reference == prior {
                        *reference = definition.id.clone();
                    }
                }
            }
        }
    }
    assert_ne!(digest(&mut observation), expected);
}

#[test]
fn buffered_evidence_preserves_every_byte_across_chunks_and_exact_u128() {
    let value = ("\"\nλ".repeat(24_000), u128::MAX, Some("tail"));
    let body = serde_json::to_vec(&value).expect("the value serializes to canonical JSON bytes");
    let mut framed = DOMAIN.to_vec();
    framed.extend_from_slice(&VERSION.to_be_bytes());
    framed.extend_from_slice(&body);
    let mut output = EvidenceWriter {
        hash: Sha256::new(),
        remaining: body.len(),
        bound: false,
    };
    output.hash.update(DOMAIN);
    output.hash.update(VERSION.to_be_bytes());
    evidence::encode_evidence(&mut output, &value)
        .expect("the fixture value encodes to its canonical bytes");
    assert_eq!(output.remaining, 0);
    assert!(!output.bound);
    let actual: [u8; 32] = output.hash.finalize().into();
    assert_eq!(actual, babylon_kernel::content_digest::sha256_of(&framed));
}

#[test]
fn buffered_evidence_refuses_a_byte_limit_crossed_only_by_the_final_flush() {
    let mut output = EvidenceWriter {
        hash: Sha256::new(),
        remaining: 2,
        bound: false,
    };
    assert!(evidence::encode_evidence(&mut output, &"x").is_err());
    assert!(output.bound);
    assert_eq!(output.remaining, 2);
}

#[test]
fn production_evidence_stream_enforces_national_ceiling_without_partial_writes() {
    assert_eq!(MAX_EVIDENCE_BYTES, 1_000_000_000);
    let mut rejected = EvidenceWriter {
        hash: Sha256::new(),
        remaining: 2,
        bound: false,
    };
    assert!(rejected.write_all(b"abc").is_err());
    assert!(rejected.bound);
    assert_eq!(rejected.remaining, 2);
    assert_eq!(rejected.hash.finalize(), Sha256::digest(b""));
    // Exercise the final two bytes of the budget without allocating a gigabyte.
    let mut writer = EvidenceWriter {
        hash: Sha256::new(),
        remaining: 2,
        bound: false,
    };
    writer
        .write_all(b"ab")
        .expect("the fixture sink accepts the authored bytes");
    writer
        .write_all(b"")
        .expect("the fixture sink accepts the authored bytes");
    assert_eq!(writer.remaining, 0);
    assert!(!writer.bound);
    let accepted = writer.hash.clone().finalize();
    assert_eq!(accepted, Sha256::digest(b"ab"));
    let error = writer
        .write_all(b"c")
        .expect_err("the sink rejects the invalid write");
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert_eq!(writer.remaining, 0);
    assert!(writer.bound);
    assert_eq!(writer.hash.finalize(), accepted);
}

fn maintenance_value(mut value: Value, period: u64, jobs: Option<u64>) -> Value {
    let process = value["sites"][0]["processes"][0].clone();
    let consumer = value["sites"][0]["id"].clone();
    let provider = "9".repeat(64);
    value["sites"]
        .as_array_mut()
        .expect("the JSON fixture field is an array")
        .push(serde_json::json!({
            "id": provider, "location": "county:26163", "name": "Wayne maintenance",
            "industry_code": "811310", "observed_employment": null, "roles": ["Maintenance"], "function": "household_services",
            "sector_code": "81", "processes": [], "inventory": []
        }));
    value["labor_accounts"]
        .as_array_mut()
        .expect("the JSON fixture field is an array")
        .push(serde_json::json!({
            "site_id": provider, "unit_id": "8".repeat(64), "unit": "labor-hours",
            "next_opening_period": period + 1, "next_opening_available": 40,
            "completed": jobs.map(|n| serde_json::json!({
                "period": period, "opening": n * 10, "planned": 0, "used": n * 10,
                "unused": 0, "handling_needed": 0, "handling_used": 0,
                "maintenance_needed": 40, "maintenance_used": n * 10,
                "installation_needed": 0, "installation_used": 0
            }))
        }));
    value["maintenance_account"] = serde_json::json!({
        "provider_site_id": provider, "consumer_site_id": consumer,
        "consumer_process_id": process["id"], "spare_good_id": process["output_good_id"],
        "spare_unit_id": process["output_unit_id"], "spare_good": process["output_good"],
        "spare_unit": process["output_unit"], "labor_unit_id": "8".repeat(64), "labor_unit": "labor-hours",
        "output_good_id": process["output_good_id"], "output_unit_id": process["output_unit_id"],
        "output_good": process["output_good"], "output_unit": process["output_unit"],
        "output_per_batch": process["output_per_batch"], "spare_units_per_job": 2,
        "labor_units_per_job": 10, "enabled_batches_per_job": 2, "maximum_jobs_per_period": 4,
        "next_service_period": period + 1, "next_service_batches": jobs.map_or(4, |n| n * 2),
        "completed": jobs.map(|n| serde_json::json!({
            "period": period, "opening_service_batches": 6, "consumed_service_batches": 4,
            "expired_service_batches": 2, "prospective_batches": 8, "requested_jobs": 4,
            "opening_spare_parts": 8, "arrived_spare_parts": 0, "available_spare_parts": 8,
            "available_labor_hours": n * 10, "completed_jobs": n, "consumed_spare_parts": n * 2,
            "consumed_labor_hours": n * 10
        }))
    });
    value
}

#[test]
fn maintenance_evidence_covers_every_account_field_and_refuses_fog_or_wrong_endpoint() {
    let mut observation = committed();
    observation.production = Some(
        serde_json::from_value(maintenance_value(
            serde_json::to_value(
                observation
                    .production
                    .as_ref()
                    .expect("the fixture set the optional field before this read"),
            )
            .expect("the value serializes to JSON"),
            1,
            Some(2),
        ))
        .expect("the JSON value matches the declared type"),
    );
    let original = observation
        .production_evidence_digest()
        .expect("the evidence body has a digest");
    let encoded = serde_json::to_value(&observation).expect("the value serializes to JSON");
    for path in [
        "provider_site_id",
        "consumer_site_id",
        "consumer_process_id",
        "spare_good_id",
        "spare_unit_id",
        "labor_unit_id",
        "output_good_id",
        "output_unit_id",
        "output_per_batch",
        "spare_units_per_job",
        "labor_units_per_job",
        "enabled_batches_per_job",
        "maximum_jobs_per_period",
        "next_service_period",
        "next_service_batches",
    ] {
        let mut changed = encoded.clone();
        let field = &mut changed["production"]["maintenance_account"][path];
        *field = if let Some(n) = field.as_u64() {
            serde_json::json!(n + 1)
        } else {
            serde_json::json!("mismatched")
        };
        let mut changed: ObserverEconomySnapshot =
            serde_json::from_value(changed).expect("the JSON value matches the declared type");
        assert_ne!(
            changed.production_evidence_digest(),
            Ok(original),
            "uncovered {path}"
        );
    }
    for field in encoded["production"]["maintenance_account"]["completed"]
        .as_object()
        .expect("the JSON fixture field is an object")
        .keys()
    {
        let mut changed = encoded.clone();
        let number = changed["production"]["maintenance_account"]["completed"][field]
            .as_u64()
            .expect("the JSON fixture field is an unsigned integer");
        changed["production"]["maintenance_account"]["completed"][field] =
            serde_json::json!(number + 1);
        let mut changed: ObserverEconomySnapshot =
            serde_json::from_value(changed).expect("the JSON value matches the declared type");
        assert_ne!(
            changed.production_evidence_digest(),
            Ok(original),
            "uncovered {field}"
        );
    }
    for field in [
        "provider_site_id",
        "consumer_site_id",
        "consumer_process_id",
        "spare_unit_id",
        "labor_unit_id",
    ] {
        let mut invalid = encoded.clone();
        invalid["production"]["maintenance_account"][field] = serde_json::json!("unbound-identity");
        let mut invalid: ObserverEconomySnapshot =
            serde_json::from_value(invalid).expect("the JSON value matches the declared type");
        assert_eq!(
            invalid.production_evidence_digest(),
            Err(ProductionEvidenceError::InvalidIdentity),
            "{field}"
        );
    }
    observation.visibility = ObserverVisibility::KnownPreview;
    assert_eq!(
        observation.production_evidence_digest(),
        Err(ProductionEvidenceError::InvalidIdentity)
    );
    observation.production = None;
    assert_eq!(observation.production_evidence_digest(), Ok(None));
}

fn price_disclosure(production: &mut ProductionSnapshot) {
    let site = &production.sites[0];
    let stock = &site.inventory[0];
    production
        .goods_price_accounts
        .push(crate::ProductionGoodsPriceAccount {
            site_id: site.id.clone(),
            good_id: stock.good_id.clone(),
            unit_id: stock.unit_id.clone(),
            good: stock.good.clone(),
            unit: stock.unit.clone(),
            current_price_micro: 4,
            completed: Some(crate::CompletedGoodsPrice {
                period: 1,
                old_price_micro: 3,
                next_price_micro: 4,
                unserved_quantity: 0,
                closing_stock: 0,
                reason: GoodsPriceReason::CostPressure,
                cost_basis: GoodsPriceBasis::Released,
                basis_quantity: 2,
                carrying_cost_micro: 7,
                handling_wages_micro: 1,
                unit_cost_micro: Some(4),
            }),
        });
}

#[test]
fn supplier_route_disclosure_exceeds_generic_rows_without_truncation() {
    let mut observation = committed();
    let rows = observation
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow");
    let template = rows.routes[0].clone();
    rows.routes = (0..=MAX_ROWS)
        .map(|index| {
            let mut route = template.clone();
            route.id = format!("supplier-route-{index:06}").into();
            route
        })
        .collect();
    let expected = digest(&mut observation);
    observation
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .routes
        .reverse();
    assert_eq!(digest(&mut observation), expected);
    assert_eq!(
        observation
            .production
            .as_ref()
            .expect("the fixture set the optional field before this read")
            .routes
            .len(),
        MAX_ROWS + 1
    );
    let tail = observation
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .routes
        .last_mut()
        .expect("the fixture sequence is non-empty");
    assert_eq!(tail.id, "supplier-route-065536");
    tail.backlog = tail
        .backlog
        .checked_add(1)
        .expect("the fixture arithmetic stays in range");
    assert_ne!(digest(&mut observation), expected);
    let duplicate = observation
        .production
        .as_ref()
        .expect("the fixture set the optional field before this read")
        .routes[0]
        .clone();
    observation
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .routes
        .push(duplicate);
    assert_eq!(
        observation.production_evidence_digest(),
        Err(ProductionEvidenceError::InvalidIdentity)
    );
}

/// A country played for a year has more shipments on the way than the bound of the other collections: 70,985 at
/// period 13 of the game that found this.
#[test]
fn a_played_country_discloses_every_shipment_on_the_way() {
    let mut observation = committed();
    let rows = observation
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow");
    let template = rows.freight[0].clone();
    rows.freight = vec![template; evidence::MAX_ROWS + 5_449];
    evidence::validate_collection_bounds(rows).expect("the country's orders bound its shipments");
}

#[test]
fn supplier_route_disclosure_refuses_above_admitted_source_capacity() {
    let mut observation = committed();
    let rows = observation
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow");
    let template = rows.routes[0].clone();
    rows.routes = (0..=babylon_material_circuit::MAX_SUPPLIER_ROUTES)
        .map(|index| {
            let mut route = template.clone();
            route.id = format!("supplier-route-{index:06}").into();
            route
        })
        .collect();
    assert_eq!(
        observation.production_evidence_digest(),
        Err(ProductionEvidenceError::Bound)
    );
}

#[test]
fn evidence_validation_refusal_preserves_disclosure_and_sorting_is_idempotent() {
    let mut snapshot = full_disclosure();
    snapshot
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .sites
        .reverse();
    let duplicate = snapshot
        .production
        .as_ref()
        .expect("the fixture set the optional field before this read")
        .sites[0]
        .clone();
    snapshot
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .sites
        .push(duplicate);
    let unchanged = snapshot.clone();
    assert_eq!(
        snapshot.production_evidence_digest(),
        Err(ProductionEvidenceError::InvalidIdentity)
    );
    assert_eq!(snapshot, unchanged);
    snapshot
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .sites
        .pop();
    let first = snapshot
        .production_evidence_digest()
        .expect("the evidence body has a digest");
    let canonical = snapshot.clone();
    assert_eq!(
        snapshot
            .production_evidence_digest()
            .expect("the evidence body has a digest"),
        first
    );
    assert_eq!(snapshot, canonical);
}

#[test]
fn physical_definitions_share_paths_without_merging_supplier_quantities() {
    let mut observation = committed();
    let original = observation
        .production
        .as_ref()
        .expect("the fixture set the optional field before this read")
        .routes[0]
        .clone();
    let mut second = original.clone();
    second.id = "separate-supplier-relation".into();
    second.ordered = second
        .ordered
        .checked_add(1)
        .expect("the fixture arithmetic stays in range");
    second.backlog = second
        .backlog
        .checked_add(1)
        .expect("the fixture arithmetic stays in range");
    let rows = observation
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow");
    let definitions = rows.physical_routes.len();
    rows.routes.push(second.clone());
    let index = PhysicalRouteIndex::try_new(rows)
        .expect("the authored fixture satisfies the constructor invariants");
    assert!(std::ptr::eq(
        index
            .get(&original)
            .expect("the fixture holds the addressed entry"),
        index
            .get(&second)
            .expect("the fixture holds the addressed entry")
    ));
    assert_eq!(rows.physical_routes.len(), definitions);
    let expected = digest(&mut observation);
    let rows = observation
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow");
    let tail = rows
        .routes
        .iter_mut()
        .find(|row| row.id == second.id)
        .expect("the fixture holds the searched element");
    assert_eq!(tail.ordered, second.ordered);
    tail.backlog += 1;
    assert_ne!(digest(&mut observation), expected);
}

#[test]
fn physical_definition_corruption_and_missing_references_refuse_full_evidence() {
    let before = committed();
    for mutation in [
        |rows: &mut ProductionSnapshot| {
            rows.physical_routes.push(rows.physical_routes[0].clone());
        },
        |rows: &mut ProductionSnapshot| {
            rows.physical_routes[0].travel_periods += 1;
        },
        |rows: &mut ProductionSnapshot| {
            rows.routes[0].physical_route_id = "absent".into();
        },
        |rows: &mut ProductionSnapshot| {
            let mut unused = rows.physical_routes[0].clone();
            unused.id = "unused-corrupt-definition".into();
            unused.travel_periods += 1;
            rows.physical_routes.push(unused);
        },
    ] {
        let mut changed = before.clone();
        mutation(
            changed
                .production
                .as_mut()
                .expect("the fixture set the optional field before this borrow"),
        );
        assert_eq!(
            changed.production_evidence_digest(),
            Err(ProductionEvidenceError::InvalidIdentity)
        );
    }
}

#[test]
fn evidence_v18_census_covers_every_normalized_production_field() {
    assert_eq!(VERSION, 18);
    assert_eq!(DOMAIN, b"babylon.production-observation-evidence.v18\0");
    let mut observation = committed();
    evidence::canonicalize_production(
        observation
            .production
            .as_mut()
            .expect("the fixture set the optional field before this borrow"),
    );
    let scope = EvidenceScope {
        campaign_id: &observation.campaign_id,
        resolve_tick: observation.resolve_tick,
        foundation_digest: &observation.foundation_digest,
        tick_content_hash: observation.tick_content_hash.as_deref(),
        envelope_digest: observation.envelope_digest.as_deref(),
        nominal_world_hash: observation.nominal_world_hash.as_deref(),
        visibility: "full_observer",
        production: observation
            .production
            .as_ref()
            .expect("the fixture set the optional field before this read"),
    };
    assert_eq!(
        evidence::diagnostic_production_fields(scope.production)
            .expect(
                "the fixture call `diagnostic_production_fields` succeeds for the authored inputs"
            )
            .len(),
        25
    );
    evidence::diagnostic_field_sizes(
        &scope,
        evidence::diagnostic_value_bytes(&scope)
            .expect("the fixture call `diagnostic_value_bytes` succeeds for the authored inputs"),
    )
    .expect("the fixture call `diagnostic_field_sizes` succeeds for the authored inputs");
}

#[test]
fn shared_freight_definitions_refuse_forged_missing_unused_and_duplicate_facts() {
    use crate::production_observation::{FreightOrderError, FreightOrderIndex};
    let observation = committed();
    let original = observation
        .production
        .expect("the fixture observation carries its production section");
    assert_ne!(original.freight_order_definitions.len(), 0);
    assert!(FreightOrderIndex::try_new(&original).is_ok());
    let mut changed = original.clone();
    changed.freight_order_definitions[0].order.requested_grams = u128::MAX;
    assert!(matches!(
        FreightOrderIndex::try_new(&changed),
        Err(FreightOrderError::Identity)
    ));
    let mut changed = original.clone();
    changed
        .freight_order_definitions
        .push(changed.freight_order_definitions[0].clone());
    assert!(matches!(
        FreightOrderIndex::try_new(&changed),
        Err(FreightOrderError::Duplicate)
    ));
    let mut changed = original.clone();
    changed.freight_order_definitions.remove(0);
    assert!(matches!(
        FreightOrderIndex::try_new(&changed),
        Err(FreightOrderError::Missing)
    ));
    let mut changed = original.clone();
    let mut unused = changed.freight_order_definitions[0].clone();
    unused.order.order_id = format!("{}-unused", unused.order.order_id).into();
    unused.id = crate::production_observation::freight_order_identity(&unused.order)
        .expect("the fixture freight order has an identity")
        .into();
    changed.freight_order_definitions.push(unused);
    assert!(matches!(
        FreightOrderIndex::try_new(&changed),
        Err(FreightOrderError::Unused)
    ));
    let mut changed = original;
    let reservation = &mut changed
        .freight_capacity_accounts
        .iter_mut()
        .find(|a| {
            a.completed
                .as_ref()
                .is_some_and(|c| c.reservations.iter().any(|r| !r.orders.is_empty()))
        })
        .expect("the fixture holds the searched element")
        .completed
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .reservations[0];
    reservation.orders.push(reservation.orders[0].clone());
    assert!(matches!(
        FreightOrderIndex::try_new(&changed),
        Err(FreightOrderError::Duplicate)
    ));
}

#[test]
fn shared_freight_tuple_identity_covers_all_exact_fields() {
    let original = committed()
        .production
        .expect("the fixture observation carries its production section")
        .freight_order_definitions[0]
        .order
        .clone();
    let identity = crate::production_observation::freight_order_identity(&original)
        .expect("the fixture freight order has an identity");
    for field in 0..14 {
        let mut changed = original.clone();
        match field {
            0 => changed.supplier_relation_id = Some("different".into()),
            1 => changed.order_id = "different".into(),
            2 => changed.route_id = Some("different".into()),
            3 => {
                changed.kind = match changed.kind {
                    crate::production_observation::ProductionOutboundKind::Delivery => {
                        crate::production_observation::ProductionOutboundKind::LocalFinalDemand
                    }
                    crate::production_observation::ProductionOutboundKind::LocalFinalDemand => {
                        crate::production_observation::ProductionOutboundKind::Delivery
                    }
                }
            }
            4 => changed.supplier_site_id = "different".into(),
            5 => changed.good_id = "different".into(),
            6 => changed.unit_id = "different".into(),
            7 => changed.requested ^= 1,
            8 => changed.dispatched ^= 1,
            9 => changed.withdrawn ^= 1,
            10 => changed.remaining_unshipped ^= 1,
            11 => changed.grams_per_unit ^= 1,
            12 => changed.requested_grams = u128::MAX,
            _ => changed.reserved_grams ^= 1,
        }
        assert_ne!(
            crate::production_observation::freight_order_identity(&changed).expect(
                "the fixture call `freight_order_identity` succeeds for the authored inputs"
            ),
            identity
        );
    }
}

#[test]
fn freight_factoring_preserves_every_occurrence_without_expanded_owned_vectors() {
    use crate::production_observation::{FreightOrderIndex, FreightOrderRegistry};
    let mut observation = committed();
    let production = observation
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow");
    let index = FreightOrderIndex::try_new(production)
        .expect("the authored fixture satisfies the constructor invariants");
    let expected: Vec<_> = production
        .freight_capacity_accounts
        .iter()
        .flat_map(|a| &a.completed)
        .flat_map(|c| &c.reservations)
        .flat_map(|r| &r.orders)
        .map(|reference| {
            index
                .get(reference)
                .expect("the fixture holds the addressed entry")
                .clone()
        })
        .collect();
    let mut registry = FreightOrderRegistry::default();
    let references: Vec<_> = expected
        .iter()
        .cloned()
        .map(|order| {
            registry
                .intern(order)
                .expect("the fixture interner admits the symbol")
        })
        .collect();
    let definitions = registry.finish();
    let expanded: Vec<_> = references
        .iter()
        .map(|reference| {
            definitions
                .iter()
                .find(|d| &d.id == reference)
                .expect("the fixture holds the searched element")
                .order
                .clone()
        })
        .collect();
    assert_eq!(expanded, expected);
    let unique: BTreeSet<_> = expected.iter().collect();
    assert_eq!(definitions.len(), unique.len());
    let before = digest(&mut observation);
    let production = observation
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow");
    let completed = production
        .freight_capacity_accounts
        .iter_mut()
        .find_map(|a| a.completed.as_mut().filter(|c| !c.reservations.is_empty()))
        .expect("the fixture yields the searched value");
    let mut occurrence = completed.reservations[0].clone();
    occurrence.reservation_period += 100;
    completed.reservations.push(occurrence);
    assert_ne!(
        digest(&mut observation),
        before,
        "reservation occurrences remain evidence, even with identical order definitions"
    );
}

#[test]
fn rekeyed_freight_tuple_with_invalid_arithmetic_refuses_admission() {
    use crate::production_observation::FreightOrderIndex;
    let original = committed();
    for fault in 0..7 {
        let mut changed = original.clone();
        let production = changed
            .production
            .as_mut()
            .expect("the fixture set the optional field before this borrow");
        let definition = &mut production.freight_order_definitions[0];
        let prior = definition.id.clone();
        match fault {
            0 => definition.order.requested_grams ^= 1,
            1 => definition.order.remaining_unshipped ^= 1,
            2 => definition.order.reserved_grams ^= 1,
            3 => definition.order.dispatched = u64::MAX,
            4 => {
                definition.order.requested = u64::MAX;
                definition.order.dispatched = u64::MAX;
                definition.order.remaining_unshipped = 0;
                definition.order.grams_per_unit = 2;
                definition.order.requested_grams = u128::from(u64::MAX) * 2;
                definition.order.reserved_grams = u64::MAX;
            }
            5 => definition.order.withdrawn += 1,
            _ => {
                definition.order.grams_per_unit = 0;
                definition.order.requested_grams = 0;
                definition.order.reserved_grams = 0;
            }
        }
        definition.id = crate::production_observation::freight_order_identity(&definition.order)
            .expect("the fixture freight order has an identity")
            .into();
        for account in &mut production.freight_capacity_accounts {
            if let Some(completed) = &mut account.completed {
                for reservation in &mut completed.reservations {
                    for reference in &mut reservation.orders {
                        if *reference == prior {
                            *reference = definition.id.clone();
                        }
                    }
                }
            }
        }
        assert!(
            FreightOrderIndex::try_new(production).is_err(),
            "rekeyed invalid arithmetic fault {fault}"
        );
        assert_eq!(
            changed.production_evidence_digest(),
            Err(ProductionEvidenceError::InvalidIdentity)
        );
    }
}

/// Give freight order definition `index` the identity of its tuple and point its references at it.
fn rekey_freight_order(production: &mut ProductionSnapshot, index: usize) {
    let definition = &mut production.freight_order_definitions[index];
    let prior = std::mem::replace(
        &mut definition.id,
        crate::production_observation::freight_order_identity(&definition.order)
            .expect("the fixture freight order has an identity")
            .into(),
    );
    let id = definition.id.clone();
    for account in &mut production.freight_capacity_accounts {
        for reservation in account
            .completed
            .iter_mut()
            .flat_map(|completed| &mut completed.reservations)
        {
            for reference in reservation.orders.iter_mut().filter(|r| **r == prior) {
                reference.clone_from(&id);
            }
        }
    }
}

#[test]
fn a_freight_order_cut_after_it_moved_closes_short_by_its_withdrawn_units() {
    use crate::production_observation::FreightOrderIndex;
    let original = committed();
    let production = original
        .production
        .as_ref()
        .expect("the fixture observation carries its production section");
    let index = production
        .freight_order_definitions
        .iter()
        .position(|definition| definition.order.remaining_unshipped > 0)
        .expect("the fixture holds an order with units left to send");
    // An order the period took nothing off keeps the bytes, and so the identity, it had before.
    let encoded = serde_json::to_string(&production.freight_order_definitions[index].order)
        .expect("the value serializes to JSON");
    assert!(!encoded.contains("withdrawn"));
    // The period withdraws every unit it did not send: the order closes with none left to send.
    let mut changed = original.clone();
    let production = changed
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow");
    let order = &mut production.freight_order_definitions[index].order;
    order.withdrawn = order.remaining_unshipped;
    order.remaining_unshipped = 0;
    rekey_freight_order(production, index);
    assert!(FreightOrderIndex::try_new(production).is_ok());
    assert!(changed.production_evidence_digest().is_ok());
    // Withdrawn units the order did not hold are refused.
    let production = changed
        .production
        .as_mut()
        .expect("the fixture set the optional field before this borrow");
    production.freight_order_definitions[index].order.withdrawn += 1;
    rekey_freight_order(production, index);
    assert!(FreightOrderIndex::try_new(production).is_err());
    assert_eq!(
        changed.production_evidence_digest(),
        Err(ProductionEvidenceError::InvalidIdentity)
    );
}

#[test]
fn raw_freight_identity_retains_full_u128_even_when_arithmetic_admission_refuses() {
    let production = committed()
        .production
        .expect("the fixture observation carries its production section");
    let mut tuple = production.freight_order_definitions[0].order.clone();
    let original = crate::production_observation::freight_order_identity(&tuple)
        .expect("the fixture freight order has an identity");
    tuple.requested_grams = u128::MAX;
    let encoded = serde_json::to_vec(&tuple).expect("the value serializes to canonical JSON bytes");
    let restored: ProductionFreightCapacityOrder =
        serde_json::from_slice(&encoded).expect("the authored bytes match the declared schema");
    assert_eq!(restored.requested_grams, u128::MAX);
    assert_eq!(restored, tuple);
    assert_ne!(
        crate::production_observation::freight_order_identity(&tuple)
            .expect("the fixture freight order has an identity"),
        original
    );
}
