use super::accounting::AccountsView;
use super::begin::{self, Begin};
use super::view;
use super::view::{
    ProductionBrief, ProductionButton, ProductionCamera, ProductionCommand,
    ProductionCountyCohorts, ProductionDependencies, ProductionDetailGroup, ProductionDetails,
    ProductionDisclosureLabel, ProductionFreightReading, ProductionLabel, ProductionLeader,
    ProductionNavigation, ProductionOrbit, ProductionPage, ProductionPanel, ProductionReadingBody,
    ProductionReadingHeadline, ProductionReadingSection, ProductionReadingSubject,
};
use super::{navigation, readings};
use crate::atlas::CountyAtlas;
use crate::navigation::support;
use crate::navigation::Launch;
use crate::navigation::Navigate;
use crate::navigation::NavigationSet;
use crate::navigation::NavigationSnapshot;
use crate::navigation::Place;
use crate::navigation::Popover;
use crate::navigation::PopoverKind;
use crate::navigation::ProductionRail;
use crate::navigation::TitleMenu;
use crate::navigation::Workspace;
use crate::observer::ObservationContext;
use crate::observer::ObserverSession;
use crate::observer::Perspective;
use crate::observer_focus::{
    ObserverFocusSystems, ObserverFocusTarget, ObserverKeyboardActivate, ObserverKeyboardClaim,
};
use crate::observer_io::ObserverSet;
use crate::observer_ui::{ObserverFeedback, ObserverFrame, ObserverUiState, ObserverViewport};
use crate::production_brief;
use crate::production_brief::DependencyDirection;
use crate::production_layout;
use crate::production_layout::ProductionLayout;
use crate::selection;
use crate::selection::{Selection, Thing};
use babylon_interface::theme::{InterfaceFonts, Theme};
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_material_circuit::FinalDemandPrincipalId;
use babylon_persistence::identity::CampaignId;
use babylon_persistence::observer_reader::{ObserverEconomySnapshot, ObserverVisibility};
use babylon_persistence::production_observation::{ProductionInput, ProductionRoute};
use babylon_persistence::production_observation::{ProductionSite, ProductionSnapshot};
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::ui::Interaction;
use bevy::input_focus::FocusCause;
use uuid::Uuid;

fn site(id: &str, suppliers: &[&str]) -> ProductionSite {
    ProductionSite {
        function: "manufacturing".into(),
        id: id.into(),
        location: "county:26163"
            .parse()
            .expect("the authored literal parses as the declared type"),
        name: format!("Cohort {id}"),
        industry_code: Some("331".into()),
        observed_employment: Some(20),
        inventory: Vec::new(),
        roles: vec![babylon_persistence::production_observation::ProductionSiteRole::Production],
        sector_code: Some("31-33".into()),
        processes: vec![
            babylon_persistence::production_observation::ProductionProcess {
                id: "fixture-process".into(),
                name: "Fixture process".into(),
                output_good_id: "a".repeat(64),
                output_unit_id: "b".repeat(64),
                output_good: "steel".into(),
                output_unit: "kg".into(),
                output_per_batch: 10,
                available_batches: 8,
                planned_batches: Some(8),
                produced_batches: Some(7),
                labor: Vec::new(),
                inputs: vec![ProductionInput {
                    good_id: "a".repeat(64),
                    unit_id: "b".repeat(64),
                    good: "input".into(),
                    unit: "kg".into(),
                    quantity_per_batch: 1,
                    on_hand: Some(20),
                    supplier_site_ids: suppliers.iter().map(|id| (*id).into()).collect(),
                }],
            },
        ],
    }
}

pub(crate) fn snapshot() -> ProductionSnapshot {
    ProductionSnapshot {
        physical_routes: vec![
            babylon_persistence::production_observation::PhysicalRouteDefinition {
                id: "a-b".into(),
                travel_periods: 1,
                stages: vec![
                    babylon_persistence::production_observation::ProductionRouteStage {
                        stage_index: 0,
                        travel_periods: 1,
                        capacity_ids: vec!["fixture-capacity".into()],
                    },
                ],
                transport_kind:
                    babylon_persistence::production_observation::ProductionRouteTransport::Staged,
                physical_edge_ids: Vec::new(),
                distance_mm: None,
            },
        ],

        household_accounts: Vec::new(),
        household_service_accounts: Vec::new(),
        goods_price_accounts: Vec::new(),
        maintenance_account: None,
        content_authority_sha256: "a".repeat(64),
        road_source: None,
        physical_edges: Vec::new(),
        merchant_handling_accounts: Vec::new(),
        final_demand_accounts: Vec::new(),
        freight_capacity_accounts: Vec::new(),
        freight_order_definitions: Vec::new(),
        material_balance: None,
        labor_accounts: Vec::new(),
        staffing_accounts: Vec::new(),
        observed_contexts: Vec::new(),
        national_observed_contexts: Vec::new(),
        process_attributions: Vec::new(),
        workplace_causes: Vec::new(),
        value_against_price: None,
        scenario_label: "Navigation fixture".into(),
        duration: babylon_kernel::clock::CampaignDuration::Finite { final_period: 8 },
        sites: vec![
            site("a", &[]),
            site("b", &["a", "withheld"]),
            site("c", &["b"]),
        ],
        routes: vec![ProductionRoute {
            physical_route_id: "a-b".into(),
            grams_per_unit: 1000,
            id: "a-b".into(),
            supplier_site_id: "a".into(),
            buyer_site_id: "b".into(),
            good_id: "a".repeat(64).into(),
            unit_id: "b".repeat(64).into(),
            good: "steel".into(),
            unit: "kg".into(),
            ordered: 20,
            shipped: 10,
            delivered: 10,
            lost: 0,
            realized: 10,
            backlog: 10,
        }],
        freight: Vec::new(),
        events: Vec::new(),
        provenance: Vec::new(),
    }
}

#[test]
fn focused_circuit_pages_six_incident_groups_and_keeps_unrelated_owners_out() {
    let mut snapshot = snapshot();
    snapshot.sites = vec![site("center", &[])];
    for index in 0..14 {
        snapshot
            .sites
            .push(site(&format!("buyer-{index:02}"), &["center"]));
    }
    snapshot.sites.push(site("unrelated", &[]));
    snapshot.routes.clear();
    let first = ProductionLayout::focused(&snapshot, Some("center"), 0);
    let second = ProductionLayout::focused(&snapshot, Some("center"), 1);
    assert_eq!(first.positions.len(), 7);
    assert_eq!(second.positions.len(), 7);
    assert_eq!(first.links.len(), 6);
    assert_eq!(second.links.len(), 6);
    assert!(first.positions.contains_key("center"));
    assert!(!first.positions.contains_key("unrelated"));
    assert!(first
        .positions
        .keys()
        .filter(|id| id.as_str() != "center")
        .all(|id| !second.positions.contains_key(id)));
    snapshot.sites.reverse();
    let permuted = ProductionLayout::focused(&snapshot, Some("center"), 0);
    assert_eq!(first.positions, permuted.positions);
    assert_eq!(first.links, permuted.links);
    assert!(ProductionLayout::focused(&snapshot, Some("withheld"), 0)
        .positions
        .is_empty());
}

#[test]
fn reading_headline_uses_exact_output_identity_and_keeps_absence_distinct_from_zero() {
    use babylon_persistence::{CompletedMaterialBalance, ProductionMaterialBalanceRow};
    let mut snapshot = snapshot();
    let mut selected = snapshot.sites[0].clone();
    selected.processes[0].planned_batches = None;
    selected.processes[0].produced_batches = None;
    let foundation = readings::reading_headline(&selected, &snapshot, 0);
    assert!(foundation.contains("Foundation / Designed"));
    assert!(foundation.contains("no committed production"));
    assert!(foundation.contains("Modeled workforce not disclosed"));
    assert!(!foundation.contains("0 employed"));
    snapshot.material_balance = Some(CompletedMaterialBalance {
        period: 5,
        rows: vec![ProductionMaterialBalanceRow {
            maintenance_consumed: 0,
            installation_consumed: 0,
            local_received: 0,
            local_transferred: 0,
            final_demand_fulfilled: 0,
            site_id: selected.id.clone(),
            good_id: selected.processes[0].output_good_id.clone(),
            unit_id: "another-unit".into(),
            good: selected.processes[0].output_good.clone(),
            unit: "other unit".into(),
            opening: 0,
            arrivals: 0,
            produced: 999,
            consumed: 0,
            dispatched: 0,
            closing: 999,
        }],
    });
    assert!(!readings::reading_headline(&selected, &snapshot, 5).contains("999"));
    let row = &mut snapshot
        .material_balance
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .rows[0];
    row.unit_id
        .clone_from(&selected.processes[0].output_unit_id);
    row.unit.clone_from(&selected.processes[0].output_unit);
    row.produced = 0;
    row.closing = 0;
    snapshot
        .staffing_accounts
        .push(staffing_account(&selected.id));
    let completed = readings::reading_headline(&selected, &snapshot, 5);
    assert!(completed.contains(&format!(
        "0 {} produced / Derived",
        selected.processes[0].output_unit
    )));
    assert!(completed.contains("2 employed · 2 reserve / Derived"));
    assert!(!completed.contains("Foundation"));
}

#[test]
fn stock_readings_keep_units_and_subjects_separate_and_do_not_invent_foundation_flows() {
    use babylon_persistence::{CompletedMaterialBalance, ProductionMaterialBalanceRow};

    let mut snapshot = snapshot();
    let selected = snapshot.sites[0].clone();
    let mut value = String::new();
    readings::describe_material_balance(&mut value, &selected, &snapshot);
    assert!(value.contains("No completed stock-movement account"));
    assert!(!value.contains("Opened 0"));
    let kilograms = ProductionMaterialBalanceRow {
        maintenance_consumed: 0,
        installation_consumed: 0,
        local_received: 0,
        local_transferred: 0,
        final_demand_fulfilled: 0,
        site_id: selected.id.clone(),
        good_id: "ore".into(),
        unit_id: "kg".into(),
        good: "Ore".into(),
        unit: "kg".into(),
        opening: 10,
        arrivals: 5,
        produced: 4,
        consumed: 3,
        dispatched: 6,
        closing: 10,
    };
    let tonnes = ProductionMaterialBalanceRow {
        maintenance_consumed: 0,
        installation_consumed: 0,
        unit_id: "tonne".into(),
        unit: "tonne".into(),
        opening: 1,
        arrivals: 2,
        produced: 0,
        consumed: 0,
        dispatched: 0,
        closing: 3,
        ..kilograms.clone()
    };
    let unrelated = ProductionMaterialBalanceRow {
        maintenance_consumed: 0,
        installation_consumed: 0,
        local_received: 0,
        local_transferred: 0,
        final_demand_fulfilled: 0,
        site_id: "b".into(),
        good: "Unrelated stock".into(),
        ..kilograms.clone()
    };
    snapshot.material_balance = Some(CompletedMaterialBalance {
        period: 5,
        rows: vec![kilograms, tonnes, unrelated],
    });
    value.clear();
    readings::describe_material_balance(&mut value, &selected, &snapshot);
    assert!(value.contains("STOCK MOVEMENT / PERIOD 5"));
    assert!(value.contains(
        "Ore / kg\nOpened 10 + arrived 5 + produced 4\n= consumed 3 + dispatched 6 + closed 10"
    ));
    assert!(value.contains(
        "Ore / tonne\nOpened 1 + arrived 2 + produced 0\n= consumed 0 + dispatched 0 + closed 3"
    ));
    assert!(!value.contains("Unrelated stock"));
    value.clear();
    readings::describe_material_balance(&mut value, &snapshot.sites[2], &snapshot);
    assert!(value.contains("No stock-movement account disclosed for this subject"));
    assert!(!value.contains("Opened"));
}

#[test]
fn merchant_reading_has_no_fake_production_and_separates_local_goods_from_arrivals() {
    use babylon_persistence::production_observation::{
        ProductionRouteTransport, ProductionSiteRole,
    };
    use babylon_persistence::{CompletedMaterialBalance, ProductionMaterialBalanceRow};

    let mut snapshot = snapshot();
    let merchant = &mut snapshot.sites[1];
    merchant.roles = vec![ProductionSiteRole::Retail];
    merchant.processes.clear();
    snapshot.physical_routes[0].transport_kind = ProductionRouteTransport::Local;
    snapshot.physical_routes[0].travel_periods = 0;
    snapshot.physical_routes[0].stages.clear();
    snapshot.material_balance = Some(CompletedMaterialBalance {
        period: 1,
        rows: vec![ProductionMaterialBalanceRow {
            maintenance_consumed: 0,
            installation_consumed: 0,
            site_id: "b".into(),
            good_id: "meal".into(),
            unit_id: "kg".into(),
            good: "Meal".into(),
            unit: "kg".into(),
            opening: 10,
            arrivals: 0,
            local_received: 2,
            produced: 0,
            consumed: 0,
            dispatched: 0,
            local_transferred: 3,
            final_demand_fulfilled: 4,
            closing: 5,
        }],
    });
    let flow = readings::describe_flow(&snapshot.sites[1], &snapshot);
    assert!(flow.contains("Retail / delivery to final demand"));
    assert!(!flow.contains("batch"));
    assert!(flow.contains("arrived 0 + received locally 2"));
    assert!(flow.contains("transferred locally 3 + final demand 4 + closed 5"));
    let freight = readings::describe_freight(&snapshot.sites[1], &snapshot);
    assert!(freight.contains("Local inter-owner transfer"));
    assert!(!freight.contains("periods travel"));
}

#[test]
fn merchant_handling_reading_uses_exact_kilograms_without_changing_work_hours() {
    use babylon_persistence::production_observation::{
        CompletedProductionMerchantHandling, ProductionMerchantHandlingAccount, ProductionSiteRole,
    };

    let mut snapshot = snapshot();
    snapshot.sites[1].roles = vec![ProductionSiteRole::Retail];
    snapshot.sites[1].processes.clear();
    snapshot.merchant_handling_accounts = vec![ProductionMerchantHandlingAccount {
        site_id: "b".into(),
        capacity_id: "merchant-handling".into(),
        labor_unit_id: "hours".into(),
        coefficients: Vec::new(),
        completed: Some(CompletedProductionMerchantHandling {
            period: 1,
            needed_hours: 8,
            used_hours: 3,
            handled_grams: 160_001,
            orders: Vec::new(),
        }),
    }];
    let reading = readings::describe_work(&snapshot.sites[1], &snapshot);
    assert!(reading.contains("Period 1: 160.001 kg handled · 3 / 8 labor-hours used / needed"));
    assert!(reading
        .contains("Handling moves existing commodities; it does not create productive output."));
    assert!(!readings::describe_work(&snapshot.sites[0], &snapshot).contains("MERCHANT HANDLING"));
}

#[test]
fn inspector_separates_committed_work_time_from_next_opening_and_other_sites() {
    use babylon_persistence::production_observation::{
        CompletedProductionLabor, ProductionLaborAccount,
    };

    let mut snapshot = snapshot();
    snapshot.labor_accounts = vec![
        ProductionLaborAccount {
            site_id: "a".into(),
            unit_id: "hours".into(),
            unit: "labor-hours".into(),
            next_opening_period: 6,
            next_opening_available: 160,
            completed: Some(CompletedProductionLabor {
                maintenance_needed: 0,
                maintenance_used: 0,
                installation_needed: 0,
                installation_used: 0,
                handling_needed: 0,
                handling_used: 0,
                period: 5,
                opening: 120,
                planned: 100,
                used: 80,
                unused: 40,
            }),
        },
        ProductionLaborAccount {
            site_id: "b".into(),
            unit_id: "other-hours".into(),
            unit: "other site's private work time".into(),
            next_opening_period: 6,
            next_opening_available: 987,
            completed: None,
        },
    ];
    let text = readings::describe(
        &snapshot.sites[0],
        &snapshot,
        ProductionReadingSection::Work,
        None,
    );
    assert!(text.contains("COMMITTED WORK TIME / PERIOD 5 / DERIVED"));
    assert!(text.contains("80 used + 40 unused = 120 available"));
    assert!(text.contains("Production planned: 100 labor-hours"));
    assert!(text.contains("Next opening (period 6): 160 labor-hours (Derived)"));
    assert!(!text.contains("private work time"));
    assert!(!text.contains("987"));
    assert!(text.contains("Time accounts do not measure job losses."));
}

#[test]
fn foundation_labor_account_does_not_invent_a_completed_work_period() {
    use babylon_persistence::production_observation::ProductionLaborAccount;

    let mut snapshot = snapshot();
    snapshot.labor_accounts = vec![ProductionLaborAccount {
        site_id: "a".into(),
        unit_id: "hours".into(),
        unit: "labor-hours".into(),
        next_opening_period: 1,
        next_opening_available: 120,
        completed: None,
    }];
    let text = readings::describe(
        &snapshot.sites[0],
        &snapshot,
        ProductionReadingSection::Work,
        None,
    );
    assert!(!text.contains("COMMITTED WORK TIME"));
    assert!(text.contains("Next opening (period 1): 120 labor-hours (Derived)"));
}

fn staffing_account(
    site_id: &str,
) -> babylon_persistence::production_observation::ProductionStaffingAccount {
    use babylon_persistence::production_observation::{
        CompletedProductionStaffing, ProductionStaffingAccount, ProductionStaffingSubject,
    };

    ProductionStaffingAccount {
        members: vec![],
        pool_id: format!("pool-{site_id}"),
        site_id: site_id.into(),
        unit_id: "labor-hours".into(),
        subject: ProductionStaffingSubject {
            scenario: "fixture".into(),
            local_name: format!("workers-{site_id}"),
        },
        hours_per_person: 40,
        labor_force: 4,
        employed: 2,
        reserve: 2,
        previous_unretained_hours: 40,
        next_opening_period: 6,
        next_opening_hours: 80,
        completed: Some(CompletedProductionStaffing {
            period: 5,
            opening_employed: 4,
            opening_reserve: 0,
            employed_removed: 0,
            reserve_removed: 0,
            reserve_returned: 0,
            previous_unretained_hours: 80,
            current_unretained_hours: 40,
            retained_hours: 80,
            target_employed: 2,
            hires: 0,
            separations: 2,
            arrived: 0,
            left: 0,
        }),
    }
}

#[test]
fn workforce_readings_use_exact_people_and_retention_for_only_the_selected_site() {
    let mut snapshot = snapshot();
    let mut unrelated = staffing_account("b");
    unrelated.employed = 987;
    snapshot.staffing_accounts = vec![staffing_account("a"), unrelated];
    snapshot.labor_accounts.push(
        babylon_persistence::production_observation::ProductionLaborAccount {
            site_id: "a".into(),
            unit_id: "labor-hours".into(),
            unit: "labor-hours".into(),
            next_opening_period: 6,
            next_opening_available: 80,
            completed: Some(
                babylon_persistence::production_observation::CompletedProductionLabor {
                    maintenance_needed: 0,
                    maintenance_used: 0,
                    installation_needed: 0,
                    installation_used: 0,
                    handling_needed: 0,
                    handling_used: 0,
                    period: 5,
                    opening: 160,
                    planned: 40,
                    used: 40,
                    unused: 120,
                },
            ),
        },
    );
    let text = readings::describe(
        &snapshot.sites[0],
        &snapshot,
        ProductionReadingSection::Work,
        None,
    );
    assert!(text.contains("MODELED WORKFORCE / DERIVED"));
    assert!(text.contains("2 employed + 2 reserve = 4 people"));
    assert!(text.contains("40 hours per person / period (Designed)"));
    assert!(text.contains("STAFFING / PERIOD 5"));
    assert!(text.contains("Opening: 4 employed, 0 reserve"));
    assert!(text.contains("Work activations: 0 | releases: 2 | target: 2 employed"));
    assert!(text.contains("Work request: 40 hours | prior period: 80 hours"));
    assert!(text.contains("One-period retention: 80 hours"));
    assert!(text.contains("Next opening (period 6): 80 labor-hours (Derived)"));
    assert_eq!(text.matches("Next opening").count(), 1);
    assert!(text.contains("Observed QCEW jobs are separate; these accounts record no payments."));
    assert!(!text.contains("987"));
    assert!(!text.contains("workers-b"));
}

#[test]
fn workforce_foundation_absence_and_zero_completed_flows_remain_distinct() {
    let mut snapshot = snapshot();
    let mut account = staffing_account("a");
    account.next_opening_period = 1;
    account.completed = None;
    snapshot.staffing_accounts.push(account);
    snapshot.labor_accounts.push(
        babylon_persistence::production_observation::ProductionLaborAccount {
            site_id: "a".into(),
            unit_id: "labor-hours".into(),
            unit: "labor-hours".into(),
            next_opening_period: 1,
            next_opening_available: 80,
            completed: None,
        },
    );
    let foundation = readings::describe(
        &snapshot.sites[0],
        &snapshot,
        ProductionReadingSection::Work,
        None,
    );
    assert!(foundation.contains("Opening workforce; no completed staffing period."));
    assert!(foundation.contains("MODELED WORKFORCE / DESIGNED"));
    assert!(!foundation.contains("MODELED WORKFORCE / DERIVED"));
    assert!(!foundation.contains("Work activations:"));
    assert!(!foundation.contains("STAFFING / PERIOD"));
    assert!(foundation.contains("Next opening (period 1): 80 labor-hours (Derived)"));
    assert_eq!(foundation.matches("Next opening").count(), 1);
    let missing = readings::describe(
        &snapshot.sites[2],
        &snapshot,
        ProductionReadingSection::Work,
        None,
    );
    assert!(missing.contains("No workforce account disclosed for this subject."));
    assert!(!missing.contains("0 employed"));
    let completed = staffing_account("a")
        .completed
        .expect("the fixture account carries its completed state");
    snapshot.staffing_accounts[0].completed = Some(
        babylon_persistence::production_observation::CompletedProductionStaffing {
            opening_employed: 2,
            opening_reserve: 2,
            employed_removed: 0,
            reserve_removed: 0,
            reserve_returned: 0,
            hires: 0,
            separations: 0,
            ..completed
        },
    );
    snapshot.staffing_accounts[0].next_opening_period = 6;
    snapshot.labor_accounts[0].next_opening_period = 6;
    snapshot.labor_accounts[0].completed = Some(
        babylon_persistence::production_observation::CompletedProductionLabor {
            maintenance_needed: 0,
            maintenance_used: 0,
            installation_needed: 0,
            installation_used: 0,
            handling_needed: 0,
            handling_used: 0,
            period: 5,
            opening: 80,
            planned: 40,
            used: 40,
            unused: 40,
        },
    );
    let quiet = readings::describe(
        &snapshot.sites[0],
        &snapshot,
        ProductionReadingSection::Work,
        None,
    );
    assert!(quiet.contains("Work activations: 0 | releases: 0"));
    assert!(!quiet.contains("no completed staffing period"));
    assert!(quiet.contains("Next opening (period 6): 80 labor-hours (Derived)"));
    assert_eq!(quiet.matches("Next opening").count(), 1);
}

fn attributed_snapshot() -> ProductionSnapshot {
    use babylon_persistence::production_observation::{
        DesignedProcessAttribution, ObservedSectorContext, ProductionBusinessSubject,
    };
    use babylon_persistence::ArchiveEvidenceClass;

    let mut snapshot = snapshot();
    let subject = ProductionBusinessSubject {
        scenario: "observed-fixture".into(),
        local_name: "business-26163-31-33".into(),
    };
    snapshot.observed_contexts.push(ObservedSectorContext {
        subject: subject.clone(),
        county_geoid: "26163".into(),
        sector_code: "31-33".into(),
        sector_title: "Manufacturing".into(),
        vintage: 2024,
        annual_avg_estabs_count: 11,
        annual_avg_emplvl: Some(1_234),
        total_annual_wages: Some(12_345_678),
        annual_avg_wkly_wage: Some(987),
        source_url: "https://www.bls.gov/cew/".into(),
        source_file: "county-source.csv".into(),
        source_sha256: "a".repeat(64),
        artifact_sha256: "b".repeat(64),
        evidence_class: ArchiveEvidenceClass::Observed,
    });
    for site in &snapshot.sites[..2] {
        snapshot
            .process_attributions
            .push(DesignedProcessAttribution {
                process_id: format!("process-{}", site.id),
                site_id: site.id.clone(),
                industry_code: site
                    .industry_code
                    .clone()
                    .expect("the fixture value clones"),
                cohort_subject: subject.clone(),
                scenario_artifact_sha256: "c".repeat(64),
                industry_artifact_sha256: "d".repeat(64),
                evidence_class: ArchiveEvidenceClass::Designed,
            });
    }
    snapshot
}

#[test]
fn inspector_distinguishes_shared_sector_context_from_process_workers() {
    let snapshot = attributed_snapshot();
    let text = readings::describe(
        &snapshot.sites[0],
        &snapshot,
        ProductionReadingSection::Sources,
        None,
    );
    assert!(text.contains("SECTOR CONTEXT / OBSERVED 2024"));
    assert!(text.contains("Manufacturing | NAICS 31-33"));
    assert_eq!(text.matches("1,234 annual-average jobs").count(), 1);
    assert!(text.contains("USD 12,345,678 annual payroll"));
    assert!(text.contains("USD 987 mean weekly wage"));
    assert!(text.contains("Modeled processes sharing this context: Cohort a; Cohort b"));
    assert!(text.contains("This county-sector total does not assign workers to a process."));
    assert!(!text.contains("2,468"));
    assert!(!readings::describe(
        &snapshot.sites[2],
        &snapshot,
        ProductionReadingSection::Sources,
        None
    )
    .contains("SECTOR CONTEXT"));
}

#[test]
fn inspector_keeps_undisclosed_sector_metrics_distinct_from_zero() {
    let mut snapshot = attributed_snapshot();
    let context = &mut snapshot.observed_contexts[0];
    context.annual_avg_emplvl = None;
    context.total_annual_wages = Some(0);
    context.annual_avg_wkly_wage = None;
    let text = readings::describe(
        &snapshot.sites[0],
        &snapshot,
        ProductionReadingSection::Sources,
        None,
    );
    assert!(text.contains("Annual-average jobs: not disclosed"));
    assert!(text.contains("USD 0 annual payroll"));
    assert!(text.contains("Mean weekly wage: not disclosed"));
}

#[test]
fn dependency_buttons_deduplicate_real_relations_and_exclude_withheld_endpoints() {
    let snapshot = snapshot();
    let links = production_brief::dependency_sites(&snapshot.sites[1], &snapshot);
    assert_eq!(
        links
            .into_iter()
            .map(|(direction, site)| (direction, site.id.as_str()))
            .collect::<Vec<_>>(),
        [
            (DependencyDirection::Upstream, "a"),
            (DependencyDirection::Downstream, "c")
        ],
    );
}

#[test]
fn flat_camera_projects_the_scene_and_plinths_inside_its_clip_volume() {
    use bevy::camera::CameraProjection;

    let mut app = App::new();
    app.insert_resource(ProductionNavigation {
        flat: true,
        ..default()
    })
    .init_resource::<ObserverUiState>()
    .init_resource::<ProductionOrbit>()
    .init_resource::<ObserverViewport>()
    .init_resource::<UiScale>()
    .init_resource::<ObserverFrame>()
    .insert_resource(ObserverSession::new(CampaignId::from_uuid(Uuid::nil())))
    .add_systems(Update, view::paint_scene);
    support::place_at(&mut app, NavigationSnapshot::in_game_at(Place::PRODUCTION));
    let camera = app
        .world_mut()
        .spawn((
            Camera::default(),
            Transform::default(),
            Projection::Perspective(PerspectiveProjection::default()),
            ProductionCamera,
        ))
        .id();
    app.update();
    let transform = *app
        .world()
        .get::<Transform>(camera)
        .expect("the fixture world holds the addressed component");
    let Projection::Orthographic(mut projection) = app
        .world()
        .get::<Projection>(camera)
        .expect("the fixture world holds the addressed component")
        .clone()
    else {
        panic!("flat view must install an orthographic projection");
    };
    projection.update(934.0, 552.0);
    let clip_from_world = projection.get_clip_from_view() * transform.to_matrix().inverse();
    let mut production = snapshot();
    production.sites.extend([site("d", &[]), site("e", &["d"])]);
    let layout = ProductionLayout::focused(&production, Some("b"), 0);
    let mut points = vec![Vec3::ZERO];
    for position in layout.positions.values() {
        points.extend([*position, *position + Vec3::Y * 110.0]);
    }
    for (center, size) in &layout.platforms {
        for x in [-size.x * 0.5, size.x * 0.5] {
            for z in [-size.y * 0.5, size.y * 0.5] {
                points.push(*center + Vec3::new(x, -5.0, z));
            }
        }
    }
    for point in points {
        let ndc = clip_from_world.project_point3(point);
        assert!(
            ndc.is_finite()
                && ndc.x.abs() <= 1.0
                && ndc.y.abs() <= 1.0
                && ndc.z > 0.0
                && ndc.z < 1.0,
            "scene point {point:?} is clipped at {ndc:?}"
        );
    }
}

#[test]
fn labels_remain_inside_the_scene_when_history_reduces_a_small_window() {
    let scene = Rect::new(16.0, 96.0, 965.0, 378.0);
    let size = Vec2::new(180.0, 64.0);
    let position = production_layout::place_label(Vec2::new(955.0, 375.0), scene, size, &[])
        .expect("visible anchor");
    assert!(scene.contains(position.min));
    assert!(scene.contains(position.max));
    assert!(production_layout::place_label(Vec2::new(500.0, 420.0), scene, size, &[]).is_none());
    assert!(production_layout::place_label(
        Vec2::new(20.0, 100.0),
        scene,
        Vec2::splat(1_000.0),
        &[]
    )
    .is_none());
}

/// A window, a viewport and `orbit_input`, with the right button held.
fn orbit_app() -> App {
    let mut app = App::new();
    let mut window = Window::default();
    window.set_cursor_position(Some(Vec2::splat(50.0)));
    app.world_mut().spawn((window, PrimaryWindow));
    app.add_plugins((
        MinimalPlugins,
        crate::test_support::HeadlessVisibilityPlugin,
    ))
    .insert_resource(ObserverViewport(Some(Rect::new(0.0, 0.0, 200.0, 200.0))))
    .init_resource::<ProductionOrbit>()
    .init_resource::<ProductionNavigation>()
    .add_systems(Update, view::orbit_input);
    crate::orbit::install(&mut app);
    support::open(&mut app, Place::PRODUCTION);
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Right);
    app
}

/// Drags and scrolls once over the viewport, then runs a frame.
fn orbit_gesture(app: &mut App) {
    app.insert_resource(AccumulatedMouseMotion {
        delta: Vec2::new(10.0, 5.0),
    })
    .insert_resource(AccumulatedMouseScroll {
        unit: MouseScrollUnit::Line,
        delta: Vec2::Y,
    });
    app.update();
}

fn orbit(app: &App) -> ProductionOrbit {
    *app.world().resource::<ProductionOrbit>()
}

#[test]
fn open_drawers_block_scene_gestures_without_replaying_them_on_close() {
    let mut app = orbit_app();
    support::place_at_keeping_place(&mut app, NavigationSnapshot::in_game());
    for kind in [PopoverKind::TimeControls, PopoverKind::LensPicker] {
        support::put_at_keeping_place(&mut app, NavigationSnapshot::in_game_with_popover(kind));
        orbit_gesture(&mut app);
        assert_eq!(orbit(&app), ProductionOrbit::default());
    }
    // The engine clears what the mouse did at the start of each frame.
    app.insert_resource(AccumulatedMouseMotion::default())
        .insert_resource(AccumulatedMouseScroll::default());
    support::put_at_keeping_place(&mut app, NavigationSnapshot::in_game());
    app.update();
    assert_eq!(orbit(&app), ProductionOrbit::default());
    orbit_gesture(&mut app);
    let (opened, moved) = (ProductionOrbit::default().0, orbit(&app).0);
    assert!(moved.distance < opened.distance, "the wheel goes nearer");
    assert!(moved.yaw < opened.yaw && moved.pitch > opened.pitch);
}

#[test]
fn the_workplaces_turn_and_zoom_as_the_map_does_within_their_own_reach() {
    use crate::orbit::{PointerDrag, PointerGesture};
    let mut app = orbit_app();
    support::place_at_keeping_place(&mut app, NavigationSnapshot::in_game());
    orbit_gesture(&mut app);
    let asked = PointerGesture {
        drag: PointerDrag {
            turns: true,
            pans: false,
        },
        motion: Vec2::new(10.0, 5.0),
        wheel: crate::orbit::wheel_zoom(app.world().resource()),
    };
    assert_eq!(
        orbit(&app).0,
        ProductionOrbit::default().0.with_pointer(asked)
    );
    for _ in 0..40 {
        orbit_gesture(&mut app);
    }
    let nearest = orbit(&app).0.distance;
    orbit_gesture(&mut app);
    assert_eq!(orbit(&app).0.distance.to_bits(), nearest.to_bits());
    // Home brings back the pose the view opens in, and the flat view has one pose only.
    app.insert_resource(AccumulatedMouseMotion::default())
        .insert_resource(AccumulatedMouseScroll::default());
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Home);
    app.update();
    assert_eq!(orbit(&app), ProductionOrbit::default());
    app.world_mut().resource_mut::<ProductionNavigation>().flat = true;
    orbit_gesture(&mut app);
    assert_eq!(orbit(&app), ProductionOrbit::default());
}

#[test]
fn the_orbit_acts_only_where_the_world_is_live_with_no_popover() {
    for position in support::positions() {
        let mut app = orbit_app();
        support::place_at_keeping_place(&mut app, position);
        orbit_gesture(&mut app);
        assert_eq!(
            orbit(&app) != ProductionOrbit::default(),
            position.world_clear(),
            "the orbit gesture at {position:?}"
        );
    }
}

#[test]
fn inspector_scroll_resets_for_subject_or_capability_but_survives_tick_refresh() {
    let mut app = App::new();
    app.insert_resource(ObserverSession::new(CampaignId::from_uuid(Uuid::nil())))
        .init_resource::<ProductionNavigation>()
        .insert_resource(Selection::of_site("a"))
        .add_systems(Update, view::reset_inspector_scroll);
    let panel = app
        .world_mut()
        .spawn((ProductionPanel, ScrollPosition::default()))
        .id();
    let other = app
        .world_mut()
        .spawn(ScrollPosition(Vec2::new(0.0, 77.0)))
        .id();
    app.update();
    app.world_mut()
        .entity_mut(panel)
        .get_mut::<ScrollPosition>()
        .expect("the fixture world holds the addressed component")
        .y = 240.0;
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .ready(1, Some("a".repeat(64)));
    app.world_mut().resource_mut::<ProductionNavigation>().flat = true;
    app.update();
    assert_eq!(
        app.world()
            .get::<ScrollPosition>(panel)
            .expect("the fixture world holds the addressed component")
            .y
            .to_bits(),
        240.0_f32.to_bits()
    );
    for change in 0..4 {
        app.world_mut()
            .entity_mut(panel)
            .get_mut::<ScrollPosition>()
            .expect("the fixture world holds the addressed component")
            .y = 180.0;
        match change {
            0 => {
                app.world_mut().resource_mut::<Selection>().pick_here("b");
            }
            1 => {
                app.world_mut()
                    .resource_mut::<ObserverSession>()
                    .key_view(Perspective::PlayerKnowledge);
            }
            2 => {
                app.world_mut().resource_mut::<ObserverSession>().campaign =
                    CampaignId::from_uuid(Uuid::from_u128(1));
            }
            _ => {
                app.world_mut()
                    .resource_mut::<ProductionNavigation>()
                    .reading_section = ProductionReadingSection::Work;
            }
        }
        app.update();
        assert_eq!(
            app.world()
                .get::<ScrollPosition>(panel)
                .expect("the fixture world holds the addressed component")
                .y
                .to_bits(),
            0.0_f32.to_bits()
        );
        assert_eq!(
            app.world()
                .get::<ScrollPosition>(other)
                .expect("the fixture world holds the addressed component")
                .y
                .to_bits(),
            77.0_f32.to_bits()
        );
    }
    app.world_mut()
        .entity_mut(panel)
        .get_mut::<ScrollPosition>()
        .expect("the fixture world holds the addressed component")
        .y = 120.0;
    app.update();
    assert_eq!(
        app.world()
            .get::<ScrollPosition>(panel)
            .expect("the fixture world holds the addressed component")
            .y
            .to_bits(),
        120.0_f32.to_bits()
    );
}

#[test]
fn p_opens_the_workplaces_from_every_place_of_an_organizers_game_in_the_full_view() {
    assert!(view::OPEN_LABEL.ends_with("[P]"));
    for place in support::places() {
        let mut app = dependency_navigation_app();
        app.world_mut()
            .resource_mut::<ObserverSession>()
            .organizer_enabled = true;
        support::view(&mut app, Perspective::FullObserver);
        support::put_at(&mut app, NavigationSnapshot::in_game_at(place));
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyP);
        app.update();
        assert_eq!(
            support::position(&app).workspace(),
            Some(Workspace::Production),
            "P from {place:?}"
        );
    }
}

#[test]
fn an_organizers_game_opens_the_workplaces_and_keeps_the_world_behind_them() {
    use crate::observer_ui::{self, ObserverUiCamera};
    use bevy::input_focus::InputFocus;
    let (client, session) = crate::organizer::tests::ready();
    let atlas = CountyAtlas::parse(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../assets/map/county_atlas.bin"
    )))
    .expect("committed atlas");
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(session)
        .insert_resource(client)
        .insert_resource(atlas)
        .init_resource::<ObserverFrame>()
        .init_resource::<ProductionNavigation>()
        .init_resource::<Selection>()
        .init_resource::<InputFocus>()
        .init_resource::<ObserverFeedback>()
        .init_resource::<ObserverUiState>()
        .add_message::<ProductionCommand>()
        .add_message::<Navigate>()
        // This is a legal ordering of the original Update systems. The handler sends an
        // intent, so it runs before the reducer's last point, as in the client.
        .add_systems(
            Update,
            navigation::navigate
                .after(observer_ui::clear_ui_camera)
                .before(NavigationSet::AfterInstall),
        );
    support::place_at_keeping_place(&mut app, NavigationSnapshot::in_game());
    support::view(&mut app, Perspective::FullObserver);
    app.world_mut().resource_mut::<ObserverSession>().playing = true;
    observer_ui::install_ui_camera_clear(&mut app);
    let camera = app
        .world_mut()
        .spawn((
            Camera {
                clear_color: ClearColorConfig::Default,
                ..default()
            },
            ObserverUiCamera,
        ))
        .id();
    app.world_mut().write_message(ProductionCommand::Open);
    app.update();
    assert!(
        app.world().resource::<ObserverSession>().playing,
        "looking at the workplaces doesn't pause play"
    );
    assert_eq!(
        support::position(&app).workspace(),
        Some(Workspace::Production)
    );
    assert!(matches!(
        app.world()
            .get::<Camera>(camera)
            .expect("UI camera")
            .clear_color,
        ClearColorConfig::None
    ));
}

/// The world is live with the lens picker open, and the real plugin applies the intents.
fn place_live_world_with_lens_picker(app: &mut App) {
    crate::navigation::support::put_at_keeping_place(
        app,
        crate::navigation::NavigationSnapshot::in_game_with_popover(
            crate::navigation::PopoverKind::LensPicker,
        ),
    );
    app.update();
}

fn assert_popover_closed_without_refusal(app: &App) {
    // The receipt opens in the readings of the production view; the popover is closed there.
    assert_eq!(
        crate::navigation::support::position(app),
        crate::navigation::NavigationSnapshot::in_game_at(Place::Production(
            ProductionRail::Readings
        )),
        "the resident receipt closes the popover"
    );
    assert_eq!(crate::navigation::support::refusals(app), 0);
}

fn assert_popover_closed(app: &App) {
    assert_eq!(
        crate::navigation::support::position(app),
        crate::navigation::NavigationSnapshot::in_game(),
        "Map closes the popover"
    );
}

/// The world is live with the time controls open: Map closes them.
fn place_live_world_with_time_controls(app: &mut App) {
    crate::navigation::support::put_at_keeping_place(
        app,
        crate::navigation::NavigationSnapshot::in_game_with_popover(
            crate::navigation::PopoverKind::TimeControls,
        ),
    );
    app.update();
}

#[test]
fn map_and_flat_controls_preserve_the_county_selected_on_geography() {
    let campaign = CampaignId::from_uuid(Uuid::nil());
    let mut state = ObserverSession::new(campaign);
    state.ready(1, Some("a".repeat(64)));
    let context = state.context();
    let atlas = CountyAtlas::parse(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../assets/map/county_atlas.bin"
    )))
    .expect("atlas");
    let [macomb, wayne] = ["26099", "26163"].map(selection::support::county);
    let mut production = snapshot();
    production.sites[1].industry_code = Some("332".into());
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        crate::test_support::HeadlessVisibilityPlugin,
    ))
    .insert_resource(state)
    .insert_resource(ObserverFrame(
        Some(ObserverEconomySnapshot {
            campaign_id: campaign.as_uuid().to_string(),
            resolve_tick: 1,
            foundation_digest: "f".repeat(64),
            tick_content_hash: Some("a".repeat(64)),
            nominal_world_hash: None,
            envelope_digest: None,
            visibility: ObserverVisibility::FullObserver,
            counties: Vec::new(),
            production: Some(production),
        }),
        None,
    ))
    .insert_resource(atlas)
    .init_resource::<ProductionNavigation>()
    .insert_resource({
        let mut selected = Selection::of_county(Some(macomb));
        selected.pick_here("a");
        selected
    })
    .init_resource::<ObserverFeedback>()
    .init_resource::<ObserverUiState>()
    .add_plugins(crate::navigation::NavigationPlugin)
    .add_message::<ProductionCommand>()
    .add_message::<Navigate>()
    .add_systems(
        Update,
        navigation::navigate
            .after(ObserverSet::Install)
            .before(NavigationSet::AfterInstall),
    );
    support::open(&mut app, Place::PRODUCTION);
    app.update();
    place_live_world_with_time_controls(&mut app);
    for command in [ProductionCommand::Map, ProductionCommand::Flat] {
        let closes = matches!(command, ProductionCommand::Map);
        app.world_mut()
            .resource_mut::<Messages<ProductionCommand>>()
            .write(command);
        app.update();
        assert_eq!(app.world().resource::<Selection>().county(), Some(macomb));
        assert_eq!(support::position(&app).workspace(), Some(Workspace::Map));
        if closes {
            assert_popover_closed(&app);
        }
        assert_eq!(crate::navigation::support::refusals(&app), 0);
    }
    assert!(app.world().resource::<ProductionNavigation>().flat);
    app.world_mut()
        .resource_mut::<Messages<ProductionCommand>>()
        .write(ProductionCommand::Select {
            site_id: "b".into(),
            context,
        });
    app.update();
    assert_eq!(app.world().resource::<Selection>().county(), Some(wayne));
    assert_eq!(
        support::position(&app).workspace(),
        Some(Workspace::Production)
    );
    for _ in 0..2 {
        app.world_mut()
            .resource_mut::<Messages<ProductionCommand>>()
            .write(ProductionCommand::Open);
        app.update();
        assert_eq!(
            app.world().resource::<Selection>().site(),
            Some("b"),
            "reopening preserves the chosen industry rather than the county's first site"
        );
        assert_eq!(app.world().resource::<Selection>().county(), Some(wayne));
    }
}

#[test]
fn opening_focus_uses_current_capability_and_preserves_selection() {
    let campaign = CampaignId::from_uuid(Uuid::nil());
    let mut state = ObserverSession::new(campaign);
    state.ready(1, Some("a".repeat(64)));
    let frame = ObserverFrame(
        Some(ObserverEconomySnapshot {
            campaign_id: campaign.as_uuid().to_string(),
            resolve_tick: 1,
            foundation_digest: "b".repeat(64),
            nominal_world_hash: None,
            tick_content_hash: Some("a".repeat(64)),
            envelope_digest: None,
            visibility: ObserverVisibility::FullObserver,
            counties: Vec::new(),
            production: Some(snapshot()),
        }),
        None,
    );
    let mut app = App::new();
    app.insert_resource(state)
        .insert_resource(frame)
        .insert_resource(
            CountyAtlas::parse(include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../assets/map/county_atlas.bin"
            )))
            .expect("atlas"),
        )
        .init_resource::<Selection>()
        .init_resource::<ProductionNavigation>()
        .add_systems(
            Update,
            (navigation::invalidate_navigation, navigation::focus_opening).chain(),
        );
    support::open(&mut app, Place::PRODUCTION);
    app.update();
    assert!(app.world().resource::<Selection>().site().is_some());
    app.world_mut().resource_mut::<Selection>().pick_here("c");
    app.update();
    assert_eq!(app.world().resource::<Selection>().site(), Some("c"));
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .set_perspective(Perspective::PlayerKnowledge);
    app.update();
    assert!(app.world().resource::<Selection>().site().is_none());
    // Even an installed frame with the old observer payload cannot select
    // a site while the player capability is still loading.
    app.update();
    assert!(app.world().resource::<Selection>().site().is_none());
    // What the organization picked stays picked in the full view, which has it too.
    app.world_mut().resource_mut::<Selection>().pick_here("c");
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .set_perspective(Perspective::FullObserver);
    app.update();
    assert_eq!(app.world().resource::<Selection>().site(), Some("c"));
}

#[test]
fn unchanged_scene_does_not_dirty_camera_or_label_components() {
    #[derive(Resource, Default)]
    struct ChangedCounts([usize; 4]);
    type ChangedSurfaceVisibility = (
        Or<(With<ProductionLabel>, With<ProductionPanel>)>,
        Changed<Visibility>,
    );
    fn count_changes(
        cameras: Query<Entity, (With<ProductionCamera>, Changed<Camera>)>,
        transforms: Query<Entity, (With<ProductionCamera>, Changed<Transform>)>,
        nodes: Query<Entity, (With<ProductionLabel>, Changed<Node>)>,
        visibility: Query<Entity, ChangedSurfaceVisibility>,
        mut counts: ResMut<ChangedCounts>,
    ) {
        counts.0 = [
            cameras.iter().count(),
            transforms.iter().count(),
            nodes.iter().count(),
            visibility.iter().count(),
        ];
    }
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        crate::test_support::HeadlessVisibilityPlugin,
    ))
    .insert_resource(ObserverSession::new(CampaignId::from_uuid(Uuid::nil())))
    .init_resource::<ProductionNavigation>()
    .init_resource::<ObserverFrame>()
    .init_resource::<ObserverUiState>()
    .init_resource::<ProductionOrbit>()
    .init_resource::<ObserverViewport>()
    .init_resource::<UiScale>()
    .init_resource::<ChangedCounts>()
    .add_systems(
        Update,
        (view::paint_scene, view::paint_labels, count_changes).chain(),
    );
    support::place_at(&mut app, NavigationSnapshot::in_game_at(Place::PRODUCTION));
    app.world_mut().spawn((
        Camera::default(),
        Transform::default(),
        Projection::default(),
        ProductionCamera,
    ));
    app.world_mut()
        .spawn((ProductionPanel, Visibility::Visible, Node::default()));
    let leader = app
        .world_mut()
        .spawn((
            ProductionLeader,
            Node::default(),
            UiTransform::IDENTITY,
            Visibility::Hidden,
        ))
        .id();
    app.world_mut().spawn((
        ProductionLabel {
            anchor: Vec3::ZERO,
            site_id: "a".into(),
            selected: false,
            leader,
        },
        Node::default(),
        Visibility::Visible,
    ));
    app.update();
    app.update();
    assert_eq!(app.world().resource::<ChangedCounts>().0, [0; 4]);
}

/// A production app with a panel and one placeable label, at `position`.
fn scene_app(position: NavigationSnapshot) -> (App, Entity, Entity) {
    use bevy::camera::{ComputedCameraValues, RenderTargetInfo};

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        crate::test_support::HeadlessVisibilityPlugin,
    ))
    .insert_resource(ObserverSession::new(CampaignId::from_uuid(Uuid::nil())))
    .insert_resource(ObserverViewport(Some(Rect::new(0.0, 0.0, 1000.0, 800.0))))
    .init_resource::<ProductionNavigation>()
    .init_resource::<ObserverFrame>()
    .init_resource::<ObserverUiState>()
    .init_resource::<ProductionOrbit>()
    .init_resource::<UiScale>()
    .add_systems(Update, (view::paint_scene, view::paint_labels).chain());
    support::open(&mut app, Place::PRODUCTION);
    support::place_at_keeping_place(&mut app, position);
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    app.world_mut().spawn((
        ProductionCamera,
        Camera {
            computed: ComputedCameraValues {
                clip_from_view: bevy::math::proj::perspective(
                    std::f32::consts::FRAC_PI_4,
                    1.25,
                    0.1,
                    5000.0,
                ),
                target_info: Some(RenderTargetInfo {
                    physical_size: UVec2::new(1000, 800),
                    scale_factor: 1.0,
                }),
                ..default()
            },
            ..default()
        },
        Transform::from_xyz(0.0, 0.0, 5.0),
        Projection::Perspective(PerspectiveProjection::default()),
    ));
    let panel = app
        .world_mut()
        .spawn((ProductionPanel, Visibility::Hidden, Node::default()))
        .id();
    let leader = app
        .world_mut()
        .spawn((
            ProductionLeader,
            Node::default(),
            UiTransform::IDENTITY,
            Visibility::Hidden,
        ))
        .id();
    let label = app
        .world_mut()
        .spawn((
            ProductionLabel {
                anchor: Vec3::ZERO,
                site_id: "a".into(),
                selected: false,
                leader,
            },
            Node::default(),
            ComputedNode {
                size: Vec2::new(80.0, 20.0),
                ..default()
            },
            Visibility::Hidden,
        ))
        .id();
    (app, panel, label)
}

#[test]
fn the_scene_and_its_labels_show_only_where_the_world_is_live() {
    for position in support::positions() {
        let (mut app, panel, label) = scene_app(position);
        app.update();
        let shown = |entity| {
            *app.world()
                .get::<Visibility>(entity)
                .expect("the fixture entity carries a visibility")
                == Visibility::Visible
        };
        assert_eq!(
            shown(panel),
            position.world_live(),
            "the production panel at {position:?}"
        );
        assert_eq!(
            shown(label),
            position.world_live(),
            "the site label at {position:?}"
        );
    }
}

#[test]
fn the_readings_group_shows_only_where_the_world_is_live() {
    for position in support::positions() {
        let mut app = production_panel_app();
        send_command(&mut app, ProductionCommand::Open);
        send_command(&mut app, ProductionCommand::Details);
        support::put_at_keeping_place(&mut app, position);
        app.update();
        app.update();
        let world = app.world_mut();
        let detail = world
            .query_filtered::<Entity, With<ProductionDetailGroup>>()
            .single(world)
            .expect("one inspector");
        let display = world
            .get::<Node>(detail)
            .expect("the inspector is a node")
            .display;
        assert_eq!(
            display == Display::Flex,
            position.world_live(),
            "the readings group at {position:?}"
        );
    }
}

#[test]
fn a_control_is_admitted_to_focus_only_where_the_world_is_live() {
    for position in support::positions() {
        let mut app = dependency_navigation_app();
        app.add_systems(PreUpdate, view::focus_eligibility);
        app.world_mut().resource_mut::<Selection>().pick_here("b");
        app.update();
        app.update();
        support::put_at_keeping_place(&mut app, position);
        app.update();
        app.update();
        let world = app.world_mut();
        let admitted = world
            .query::<(&ProductionButton, &ObserverFocusTarget)>()
            .iter(world)
            .filter(|(button, _)| matches!(&button.0, ProductionCommand::Select { .. }))
            .map(|(_, target)| target.available)
            .collect::<Vec<_>>();
        assert!(!admitted.is_empty(), "the dependency controls exist");
        assert!(
            admitted
                .iter()
                .all(|available| *available == position.world_live()),
            "the focus admission at {position:?}: {admitted:?}"
        );
    }
}

fn press_site(app: &mut App, id: &str) {
    let world = app.world_mut();
    let entity = world
        .query::<(Entity, &ProductionButton)>()
        .iter(world)
        .find_map(|(entity, button)| match &button.0 {
            ProductionCommand::Select { site_id, .. } if site_id == id => Some(entity),
            _ => None,
        })
        .expect("a visible dependency button");
    world.entity_mut(entity).insert(Interaction::Pressed);
}

/// The `Select` commands the controls wrote this frame.
fn selects_written(app: &App) -> usize {
    app.world()
        .resource::<Messages<ProductionCommand>>()
        .iter_current_update_messages()
        .filter(|command| matches!(command, ProductionCommand::Select { .. }))
        .count()
}

/// The control that selects site `id`, with the context it was built for.
fn site_control(app: &mut App, id: &str) -> (Entity, Option<ObservationContext>) {
    let world = app.world_mut();
    world
        .query::<(Entity, &ProductionButton)>()
        .iter(world)
        .find_map(|(entity, button)| match &button.0 {
            ProductionCommand::Select { site_id, .. } if site_id == id => {
                Some((entity, view::production_command_context(&button.0).cloned()))
            }
            _ => None,
        })
        .expect("a visible dependency button")
}

/// The interface tour shows the live world and lets no input through to it.
#[test]
fn a_pressed_control_acts_only_where_the_world_is_live() {
    for position in support::positions() {
        let mut app = dependency_navigation_app();
        app.world_mut().resource_mut::<Selection>().pick_here("b");
        app.update();
        support::put_at_keeping_place(&mut app, position);
        press_site(&mut app, "a");
        app.update();
        let live = position.world_takes_input();
        assert_eq!(
            selects_written(&app),
            usize::from(live),
            "the pressed control wrote a command at {position:?}"
        );
        assert_eq!(
            app.world().resource::<Selection>().site(),
            Some(if live { "a" } else { "b" }),
            "the selection at {position:?}"
        );
    }
}

/// The interface tour shows the live world and lets no input through to it.
#[test]
fn a_shortcut_key_acts_only_where_the_world_is_live() {
    for position in support::positions() {
        let mut app = dependency_navigation_app();
        support::put_at_keeping_place(&mut app, position);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyM);
        app.update();
        let maps = app
            .world()
            .resource::<Messages<ProductionCommand>>()
            .iter_current_update_messages()
            .filter(|command| matches!(command, ProductionCommand::Map))
            .count();
        assert_eq!(
            maps,
            usize::from(position.world_takes_input()),
            "the Map shortcut at {position:?}"
        );
    }
}

/// The interface tour shows the live world and lets no input through to it.
#[test]
fn a_queued_command_is_applied_only_where_the_world_is_live() {
    for position in support::positions() {
        let mut app = dependency_navigation_app();
        app.world_mut().resource_mut::<Selection>().pick_here("b");
        app.update();
        support::put_at_keeping_place(&mut app, position);
        let context = app.world().resource::<ObserverSession>().context();
        send_command(
            &mut app,
            ProductionCommand::Select {
                site_id: "a".into(),
                context,
            },
        );
        assert_eq!(
            app.world().resource::<Selection>().site(),
            Some(if position.world_takes_input() {
                "a"
            } else {
                "b"
            }),
            "the queued selection at {position:?}"
        );
    }
}

/// The interface tour shows the live world and lets no input through to it.
#[test]
fn a_keyboard_activated_control_acts_only_where_the_world_is_live() {
    for position in support::positions() {
        let mut app = dependency_navigation_app();
        app.add_observer(view::keyboard_activate);
        app.world_mut().resource_mut::<Selection>().pick_here("b");
        app.update();
        support::put_at_keeping_place(&mut app, position);
        let (entity, context) = site_control(&mut app, "a");
        app.world_mut()
            .trigger(ObserverKeyboardActivate { entity, context });
        assert_eq!(
            selects_written(&app),
            usize::from(position.world_takes_input()),
            "the activated control wrote a command at {position:?}"
        );
    }
}

fn dependency_navigation_app() -> App {
    let mut app = unstarted_dependency_navigation_app();
    app.update();
    app
}

fn unstarted_dependency_navigation_app() -> App {
    let campaign = CampaignId::from_uuid(Uuid::nil());
    let mut state = ObserverSession::new(campaign);
    state.ready(1, Some("a".repeat(64)));
    let frame = ObserverFrame(
        Some(ObserverEconomySnapshot {
            campaign_id: campaign.as_uuid().to_string(),
            resolve_tick: 1,
            foundation_digest: "f".repeat(64),
            tick_content_hash: Some("a".repeat(64)),
            nominal_world_hash: None,
            envelope_digest: None,
            visibility: ObserverVisibility::FullObserver,
            counties: Vec::new(),
            production: Some(snapshot()),
        }),
        None,
    );
    let atlas = CountyAtlas::parse(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../assets/map/county_atlas.bin"
    )))
    .expect("committed atlas");
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        crate::test_support::HeadlessVisibilityPlugin,
    ))
    .insert_resource(state)
    .insert_resource(frame)
    .insert_resource(atlas)
    .init_resource::<ProductionNavigation>()
    .init_resource::<Selection>()
    .init_resource::<ObserverUiState>()
    .init_resource::<ButtonInput<KeyCode>>()
    .init_resource::<ObserverFeedback>()
    .add_message::<ProductionCommand>()
    .add_message::<Navigate>()
    .add_systems(
        Update,
        (
            view::inputs,
            navigation::invalidate_navigation,
            navigation::navigate,
        )
            .chain()
            .before(NavigationSet::AfterInstall),
    )
    .add_systems(
        Update,
        (
            navigation::sync_world_county,
            view::rebuild_dependencies,
            view::rebuild_county_cohorts,
        )
            .chain()
            .after(NavigationSet::AfterInstall),
    );
    support::place_at_keeping_place(&mut app, NavigationSnapshot::in_game());
    app.world_mut()
        .spawn((Node::default(), ProductionDependencies));
    app
}

fn panel_text<T: Component>(app: &mut App) -> String {
    let world = app.world_mut();
    world
        .query_filtered::<&Text, With<T>>()
        .single(world)
        .expect("the fixture holds exactly one matching row")
        .0
        .clone()
}

fn production_panel_app() -> App {
    use bevy::ecs::system::RunSystemOnce;

    let mut app = dependency_navigation_app();
    support::show(&mut app, Place::entering(Workspace::Production));
    app.world_mut()
        .run_system_once(view::setup)
        .expect("production panel");
    app.add_systems(
        Update,
        view::paint_disclosure.after(NavigationSet::AfterInstall),
    );
    app.update();
    app
}

fn control_display(app: &mut App, command: &ProductionCommand) -> Display {
    let world = app.world_mut();
    world
        .query::<(&ProductionButton, &Node)>()
        .iter(world)
        .find_map(|(button, node)| {
            (std::mem::discriminant(&button.0) == std::mem::discriminant(command))
                .then_some(node.display)
        })
        .expect("production control")
}

fn send_command(app: &mut App, command: ProductionCommand) {
    app.world_mut()
        .resource_mut::<Messages<ProductionCommand>>()
        .write(command);
    app.update();
}

/// The map and Production each open the county that the player stands in. A picked workplace of another county is let go
/// there. A household group is not theirs to let go of, so it can be followed through both.
#[test]
fn the_map_and_production_open_a_county_and_keep_a_picked_group() {
    let mut app = production_panel_app();
    app.add_systems(
        Update,
        view::paint_readings.after(NavigationSet::AfterInstall),
    );
    let group = Thing::Group(FinalDemandPrincipalId::from_bytes([7; 32]));
    let county = selection::support::county("26099");
    for command in [ProductionCommand::Map, ProductionCommand::Open] {
        app.world_mut()
            .resource_mut::<ProductionNavigation>()
            .begun_in = None;
        app.world_mut()
            .resource_mut::<Selection>()
            .pick(group.clone(), Some(county));
        send_command(&mut app, command);
        let navigation = app.world().resource::<ProductionNavigation>();
        assert_eq!(navigation.begun_in, Some(county));
        assert!(navigation.county_open);
        let picked = app.world().resource::<Selection>();
        assert_eq!(
            (picked.thing(), picked.county()),
            (Some(&group), Some(county))
        );
    }
    let brief = panel_text::<ProductionBrief>(&mut app);
    assert!(
        brief.starts_with("Macomb County, MI\nChoose a workplace"),
        "{brief}"
    );
}

/// A region abroad has its workplaces listed as a county has, and it stays picked until one of them is.
#[test]
fn production_lists_the_workplaces_of_a_picked_region() {
    let mut app = production_panel_app();
    app.add_systems(
        Update,
        view::paint_readings.after(NavigationSet::AfterInstall),
    );
    let india = ForeignCounterpart::India;
    let mut frame = app.world_mut().resource_mut::<ObserverFrame>();
    let snapshot = frame.0.as_mut().expect("the turn on screen");
    let production = snapshot.production.as_mut().expect("its workplaces");
    production.sites[0].location = EconomicLocation::Foreign(india);
    let there = production.sites[0].id.clone();
    let mut selection = app.world_mut().resource_mut::<Selection>();
    selection.pick_region(india);
    send_command(&mut app, ProductionCommand::Open);
    assert!(app.world().resource::<ProductionNavigation>().county_open);
    let selection = app.world().resource::<Selection>();
    assert_eq!(selection.region(), Some(india));
    let frame = app.world().resource::<ObserverFrame>();
    let production = frame.0.as_ref().and_then(|frame| frame.production.as_ref());
    let listed = navigation::cohorts_of(selection, production.expect("its workplaces"));
    assert_eq!(listed.map(|site| &site.id).collect::<Vec<_>>(), [&there]);
    let brief = panel_text::<ProductionBrief>(&mut app);
    assert!(brief.starts_with("India\nChoose a workplace"), "{brief}");
}

/// The field of Work is dark until a workplace is chosen, so it says what to do there, and whose workplaces they are.
#[test]
fn the_dark_field_of_work_says_to_choose_a_workplace() {
    let mut app = production_panel_app();
    app.insert_resource(Theme::play())
        .init_resource::<InterfaceFonts>()
        .insert_resource(ObserverViewport(Some(Rect::new(0.0, 0.0, 1000.0, 800.0))))
        .add_systems(Update, begin::begin.after(NavigationSet::AfterInstall));
    let said = |app: &mut App| {
        app.update();
        let world = app.world_mut();
        let mut words = world.query_filtered::<Entity, With<Begin>>();
        let fields: Vec<_> = words.iter(world).collect();
        fields.len()
    };
    app.world_mut()
        .resource_mut::<Selection>()
        .pick_region(ForeignCounterpart::India);
    send_command(&mut app, ProductionCommand::Open);
    assert_eq!((said(&mut app), said(&mut app)), (1, 1));
    let context = app.world().resource::<ObserverSession>().context();
    let site_id = "b".to_owned();
    send_command(&mut app, ProductionCommand::Select { site_id, context });
    assert_eq!(said(&mut app), 0);
}

#[test]
fn county_selection_keeps_readings_closed_until_a_cohort_is_chosen() {
    let mut app = production_panel_app();
    let context = app.world().resource::<ObserverSession>().context();
    send_command(
        &mut app,
        ProductionCommand::Select {
            site_id: "b".into(),
            context: context.clone(),
        },
    );
    send_command(&mut app, ProductionCommand::Details);
    assert!(support::position(&app).shows_readings());
    send_command(&mut app, ProductionCommand::Map);
    let macomb = selection::support::county("26099");
    app.world_mut()
        .resource_mut::<Selection>()
        .stand_in(Some(macomb));
    app.update();
    send_command(&mut app, ProductionCommand::Open);
    assert!(app.world().resource::<ProductionNavigation>().county_open);
    assert!(!support::position(&app).shows_readings());
    assert_eq!(
        control_display(&mut app, &ProductionCommand::Details),
        Display::None
    );
    for command in [
        ProductionCommand::Details,
        ProductionCommand::Reading(ProductionReadingSection::Flow),
    ] {
        send_command(&mut app, command);
        assert!(!support::position(&app).shows_readings());
        assert!(app.world().resource::<ObserverFeedback>().message.is_some());
    }
    send_command(
        &mut app,
        ProductionCommand::Select {
            site_id: "a".into(),
            context,
        },
    );
    send_command(&mut app, ProductionCommand::Details);
    assert!(support::position(&app).shows_readings());
}

#[test]
fn production_context_yields_its_rail_to_readings_and_returns_after_close() {
    let mut app = production_panel_app();
    app.init_resource::<ProductionOrbit>()
        .init_resource::<ObserverViewport>()
        .add_systems(Update, view::paint_scene.after(NavigationSet::AfterInstall));
    send_command(&mut app, ProductionCommand::Open);
    let world = app.world_mut();
    let subject = world
        .query_filtered::<Entity, With<ProductionPanel>>()
        .single(world)
        .expect("the fixture holds exactly one matching row");
    assert_eq!(
        world
            .get::<Node>(subject)
            .expect("the fixture world holds the addressed component")
            .flex_direction,
        FlexDirection::Column
    );
    assert_eq!(
        *world
            .get::<Visibility>(subject)
            .expect("the fixture world holds the addressed component"),
        Visibility::Visible
    );
    send_command(&mut app, ProductionCommand::Details);
    assert_eq!(
        *app.world()
            .get::<Visibility>(subject)
            .expect("the fixture world holds the addressed component"),
        Visibility::Hidden
    );
    send_command(&mut app, ProductionCommand::Details);
    assert_eq!(
        *app.world()
            .get::<Visibility>(subject)
            .expect("the fixture world holds the addressed component"),
        Visibility::Visible
    );
}

/// The pause menu, the title, the comparison, the warning and in-game settings hide the readings.
fn assert_readings_hidden_where_covered(app: &mut App, detail: Entity) {
    for covered in [
        NavigationSnapshot::pause_menu(),
        NavigationSnapshot::title_home(),
        NavigationSnapshot::title(TitleMenu::Comparison, Launch::Idle),
        NavigationSnapshot::warning(),
        NavigationSnapshot::game_settings(),
    ] {
        // The readings are open under each cover, so the cover is what hides them.
        support::put_at(app, covered.at(Place::Production(ProductionRail::Readings)));
        app.update();
        assert_eq!(
            app.world()
                .get::<Node>(detail)
                .expect("the fixture world holds the addressed component")
                .display,
            Display::None,
            "readings at {covered:?}"
        );
    }
}

#[test]
fn expanded_readings_use_the_side_panel_and_yield_to_modal_views() {
    use crate::observer_layout::{HistoryDrawerState, ObserverLayout, ObserverRegion};

    let mut app = production_panel_app();
    send_command(&mut app, ProductionCommand::Open);
    send_command(&mut app, ProductionCommand::Details);
    let world = app.world_mut();
    let detail = world
        .query_filtered::<Entity, With<ProductionDetailGroup>>()
        .single(world)
        .expect("one inspector");
    assert!(
        matches!(
            world.get::<ObserverRegion>(detail),
            Some(ObserverRegion::Log)
        ),
        "expanded readings must use the full-height side panel"
    );
    assert!(world.get::<ChildOf>(detail).is_none());
    for size in [Vec2::new(1366.0, 768.0), Vec2::new(1920.0, 1080.0)] {
        let layout = ObserverLayout::new(size, 1.0, HistoryDrawerState::Closed);
        let reading = layout.region(ObserverRegion::Log);
        assert!(reading.height() > 600.0);
        assert!(reading.min.x > layout.world.max.x);
    }
    assert_eq!(
        world
            .get::<Node>(detail)
            .expect("the fixture world holds the addressed component")
            .display,
        Display::Flex
    );
    // History takes this same rail: one rail shows at a time (D3), so closing History
    // leaves the rail closed and the readings are asked for again.
    support::open_history(&mut app);
    app.update();
    assert_eq!(
        app.world()
            .get::<Node>(detail)
            .expect("the fixture world holds the addressed component")
            .display,
        Display::None
    );
    assert!(!support::position(&app).shows_readings());
    support::close_history(&mut app);
    app.update();
    assert_eq!(
        app.world()
            .get::<Node>(detail)
            .expect("the fixture world holds the addressed component")
            .display,
        Display::None
    );
    send_command(&mut app, ProductionCommand::Details);
    assert_eq!(
        app.world()
            .get::<Node>(detail)
            .expect("the fixture world holds the addressed component")
            .display,
        Display::Flex
    );
    assert_readings_hidden_where_covered(&mut app, detail);
    // The walk above left the game, and a game entered anew is on the map. The dossier is a
    // rail of the map, so the Archive leaves the production view and its readings.
    let readings = NavigationSnapshot::in_game_at(Place::Production(ProductionRail::Readings));
    support::put_at(&mut app, readings);
    support::open_dossier(&mut app);
    app.update();
    assert_eq!(
        app.world()
            .get::<Node>(detail)
            .expect("the fixture world holds the addressed component")
            .display,
        Display::None,
        "the Archive covers the readings"
    );
    support::put_at(&mut app, readings);
    app.update();
    assert_eq!(
        app.world()
            .get::<Node>(detail)
            .expect("the fixture world holds the addressed component")
            .display,
        Display::Flex
    );
    send_command(&mut app, ProductionCommand::Map);
    assert_eq!(
        app.world()
            .get::<Node>(detail)
            .expect("the fixture world holds the addressed component")
            .display,
        Display::None
    );
}

#[test]
fn undisclosed_scene_hides_controls_and_explains_keyboard_refusals() {
    let mut app = production_panel_app();
    let full = app
        .world()
        .resource::<ObserverFrame>()
        .0
        .clone()
        .expect("the fixture value clones");
    assert_eq!(
        control_display(&mut app, &ProductionCommand::Back),
        Display::None
    );
    assert_eq!(
        control_display(&mut app, &ProductionCommand::Details),
        Display::Flex
    );
    for case in 0..4 {
        let mut frame = full.clone();
        let mut perspective = Perspective::FullObserver;
        match case {
            0 => {}
            1 => {
                perspective = Perspective::PlayerKnowledge;
                frame.visibility = ObserverVisibility::KnownPreview;
                frame.production = None;
            }
            2 => frame
                .production
                .as_mut()
                .expect("the fixture set the optional field before this borrow")
                .sites
                .clear(),
            _ => frame.resolve_tick += 1,
        }
        app.world_mut()
            .resource_mut::<ObserverSession>()
            .set_perspective(perspective);
        app.world_mut().resource_mut::<ObserverFrame>().0 = (case != 0).then_some(frame);
        app.update();
        for command in [
            ProductionCommand::Back,
            ProductionCommand::Details,
            ProductionCommand::Flat,
        ] {
            assert_eq!(control_display(&mut app, &command), Display::None);
        }
        for (key, reason) in [
            (
                KeyCode::Backspace,
                "There is no previous work view in this observation.",
            ),
            (
                KeyCode::KeyV,
                "Display controls need disclosed production relationships.",
            ),
        ] {
            support::show(&mut app, Place::entering(Workspace::Production));
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(key);
            app.update();
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .reset_all();
            assert_eq!(
                app.world()
                    .resource::<crate::observer_ui::ObserverFeedback>()
                    .message,
                Some(reason)
            );
        }
        assert!(!app.world().resource::<ProductionNavigation>().flat);
        assert!(!support::position(&app).shows_readings());
    }
}

#[test]
fn back_ignores_history_without_a_different_disclosed_destination() {
    let mut app = production_panel_app();
    app.world_mut().resource_mut::<Selection>().pick_here("b");
    app.world_mut()
        .resource_mut::<ProductionNavigation>()
        .history = vec!["b".into(), "undisclosed-site".into()];
    app.update();
    assert_eq!(
        control_display(&mut app, &ProductionCommand::Back),
        Display::None
    );
    send_command(&mut app, ProductionCommand::Back);
    assert_eq!(app.world().resource::<Selection>().site(), Some("b"));
    assert_eq!(
        app.world().resource::<ObserverFeedback>().message,
        Some("There is no previous work view in this observation.")
    );
}

#[test]
fn scoped_back_and_display_preferences_survive_refresh_without_blocking_recovery() {
    let mut app = production_panel_app();
    let full = app.world().resource::<ObserverFrame>().0.clone();
    let context = app.world().resource::<ObserverSession>().context();
    app.world_mut().resource_mut::<Selection>().pick_here("b");
    app.world_mut().resource_mut::<ProductionNavigation>().flat = true;
    support::open_readings(&mut app);
    send_command(
        &mut app,
        ProductionCommand::Select {
            site_id: "a".into(),
            context,
        },
    );
    assert_eq!(
        control_display(&mut app, &ProductionCommand::Back),
        Display::Flex
    );
    app.world_mut().resource_mut::<ObserverFrame>().0 = None;
    app.update();
    assert_eq!(
        control_display(&mut app, &ProductionCommand::Details),
        Display::None
    );
    assert!(support::position(&app).shows_readings());
    send_command(&mut app, ProductionCommand::Details);
    assert!(!support::position(&app).shows_readings());
    send_command(&mut app, ProductionCommand::Map);
    assert_eq!(support::position(&app).workspace(), Some(Workspace::Map));
    app.world_mut().resource_mut::<ObserverFrame>().0 = full;
    app.update();
    assert_eq!(
        control_display(&mut app, &ProductionCommand::Back),
        Display::Flex
    );
    send_command(&mut app, ProductionCommand::Back);
    assert_eq!(app.world().resource::<Selection>().site(), Some("b"));
    // Returning through World also supplies the county as a final Back destination.
    assert_eq!(
        control_display(&mut app, &ProductionCommand::Back),
        Display::Flex
    );
    send_command(&mut app, ProductionCommand::Back);
    assert!(app.world().resource::<ProductionNavigation>().county_open);
    assert_eq!(
        control_display(&mut app, &ProductionCommand::Back),
        Display::None
    );
    assert!(app.world().resource::<ProductionNavigation>().flat);
    send_command(&mut app, ProductionCommand::Details);
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .set_perspective(Perspective::PlayerKnowledge);
    app.update();
    let navigation = app.world().resource::<ProductionNavigation>();
    assert!(navigation.flat);
    assert!(!support::position(&app).shows_readings());
    assert_eq!(navigation.history.len(), 0);
    assert!(app.world().resource::<Selection>().site().is_none());
    assert_eq!(
        control_display(&mut app, &ProductionCommand::Back),
        Display::None
    );
}

#[test]
fn accepted_navigation_closes_drawers_but_display_toggles_keep_them() {
    let mut app = dependency_navigation_app();
    app.world_mut().resource_mut::<Selection>().pick_here("b");
    let context = app.world().resource::<ObserverSession>().context();
    for command in [
        ProductionCommand::Open,
        ProductionCommand::Map,
        ProductionCommand::Select {
            site_id: "a".into(),
            context,
        },
        ProductionCommand::Back,
    ] {
        // The world is live with the lens picker open.
        support::put_at_keeping_place(
            &mut app,
            NavigationSnapshot::in_game_with_popover(PopoverKind::LensPicker),
        );
        app.update();
        assert_eq!(support::position(&app).popover(), Some(Popover::LensPicker));
        app.world_mut()
            .resource_mut::<Messages<ProductionCommand>>()
            .write(command);
        app.update();
        // The command chooses the workspace; the popover is closed in each.
        assert!(
            support::position(&app).world_clear(),
            "{:?}",
            support::position(&app)
        );
        assert_eq!(support::refusals(&app), 0);
    }
    // The display toggle keeps the rail, and the readings toggle opens its own.
    for (command, place) in [
        (ProductionCommand::Flat, Place::PRODUCTION),
        (
            ProductionCommand::Details,
            Place::Production(ProductionRail::Readings),
        ),
    ] {
        support::put_at_keeping_place(
            &mut app,
            NavigationSnapshot::in_game_with_popover(PopoverKind::TimeControls),
        );
        app.update();
        app.world_mut()
            .resource_mut::<Messages<ProductionCommand>>()
            .write(command);
        app.update();
        assert_eq!(
            support::position(&app),
            NavigationSnapshot::in_game_with_popover(PopoverKind::TimeControls).at(place)
        );
        assert_eq!(support::refusals(&app), 0);
    }
    assert!(support::position(&app).shows_readings());
    assert_eq!(app.world().resource::<Selection>().site(), Some("b"));
}

#[test]
fn exact_readings_are_collapsed_until_requested_and_clear_with_capability() {
    use bevy::ecs::system::RunSystemOnce;

    let mut app = dependency_navigation_app();
    support::show(&mut app, Place::entering(Workspace::Production));
    app.world_mut()
        .run_system_once(view::setup)
        .expect("production panel");
    app.add_systems(
        Update,
        (view::paint_readings, view::paint_disclosure)
            .chain()
            .after(NavigationSet::AfterInstall),
    );
    app.world_mut().resource_mut::<Selection>().pick_here("b");
    app.update();
    let group = {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<ProductionDetailGroup>>()
            .single(world)
            .expect("the fixture holds exactly one matching row")
    };
    assert_eq!(
        app.world()
            .get::<Node>(group)
            .expect("the fixture world holds the addressed component")
            .display,
        Display::None
    );
    assert!(panel_text::<ProductionBrief>(&mut app).contains("Committed plan partly completed"));
    assert_eq!(panel_text::<ProductionDetails>(&mut app).len(), 0);
    assert_eq!(
        panel_text::<ProductionDisclosureLabel>(&mut app),
        "READINGS +"
    );
    app.world_mut()
        .resource_mut::<Messages<ProductionCommand>>()
        .write(ProductionCommand::Details);
    app.update();
    assert!(support::position(&app).shows_readings());
    assert_eq!(
        app.world()
            .get::<Node>(group)
            .expect("the fixture world holds the addressed component")
            .display,
        Display::Flex
    );
    assert!(panel_text::<ProductionDetails>(&mut app).contains("INPUTS / ON HAND"));
    press_site(&mut app, "a");
    app.update();
    assert!(support::position(&app).shows_readings());
    assert!(panel_text::<ProductionBrief>(&mut app).starts_with("Cohort a"));
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .set_perspective(Perspective::PlayerKnowledge);
    app.update();
    assert!(!support::position(&app).shows_readings());
    assert_eq!(
        app.world()
            .get::<Node>(group)
            .expect("the fixture world holds the addressed component")
            .display,
        Display::None
    );
    assert_eq!(panel_text::<ProductionDetails>(&mut app).len(), 0);
    assert!(!panel_text::<ProductionBrief>(&mut app).contains("Cohort"));
    assert_eq!(panel_text::<ProductionReadingSubject>(&mut app).len(), 0);
    assert_eq!(panel_text::<ProductionReadingHeadline>(&mut app).len(), 0);
}

#[test]
fn shared_freight_participant_buttons_navigate_and_expire_with_observation_scope() {
    use bevy::ecs::system::RunSystemOnce;
    let mut app = dependency_navigation_app();
    app.world_mut()
        .run_system_once(|mut commands: Commands| view::setup_readings_panel(&mut commands))
        .expect("the Bevy system completes one run");
    app.add_systems(
        Update,
        view::paint_readings.after(NavigationSet::AfterInstall),
    );
    app.world_mut()
        .resource_mut::<ObserverFrame>()
        .0
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .production = Some(crate::production_freight::tests::fixture());
    let context = app.world().resource::<ObserverSession>().context();
    send_command(
        &mut app,
        ProductionCommand::Select {
            site_id: "panels".into(),
            context: context.clone(),
        },
    );
    let world = app.world_mut();
    let text = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(text.matches("Designed regional freight pool").count(), 1);
    assert!(text.contains("OTHER PARTICIPANTS / SHARED FREIGHT"));
    assert!(text.contains("160 kg opening · 160 kg reserved · 0 kg remaining"));
    send_command(
        &mut app,
        ProductionCommand::Reading(ProductionReadingSection::Freight),
    );
    assert!(
        panel_text::<ProductionDetails>(&mut app).contains("Requested 200 kg | dispatched 40 kg")
    );
    send_command(&mut app, ProductionCommand::Details);
    press_site(&mut app, "mill");
    app.update();
    assert_eq!(app.world().resource::<Selection>().site(), Some("mill"));
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .set_perspective(Perspective::PlayerKnowledge);
    send_command(
        &mut app,
        ProductionCommand::Select {
            site_id: "panels".into(),
            context,
        },
    );
    assert!(app.world().resource::<Selection>().site().is_none());
    let world = app.world_mut();
    assert!(!world
        .query::<&Text>()
        .iter(world)
        .any(|text| text.0.contains("Designed regional freight pool")));
}

#[test]
fn keyboard_dependency_activation_uses_the_pointer_queue_and_rejects_changed_scope() {
    let mut app = dependency_navigation_app();
    app.add_observer(view::keyboard_activate);
    app.world_mut().resource_mut::<Selection>().pick_here("b");
    app.update();
    let context = app.world().resource::<ObserverSession>().context();
    let button = app
        .world_mut()
        .spawn(view::button_node(ProductionCommand::Select {
            site_id: "a".into(),
            context: context.clone(),
        }))
        .id();
    app.world_mut().trigger(ObserverKeyboardActivate {
        entity: button,
        context: Some(context.clone()),
    });
    assert_eq!(
        app.world()
            .resource::<Selection>().site(),
        Some("b"),
        "keyboard activation queues the existing command; it does not mutate navigation in PreUpdate"
    );
    app.update();
    assert_eq!(app.world().resource::<Selection>().site(), Some("a"));
    assert_eq!(
        app.world().resource::<ProductionNavigation>().history,
        ["b"]
    );
    app.world_mut().trigger(ObserverKeyboardActivate {
        entity: button,
        context: Some(context),
    });
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .set_perspective(Perspective::PlayerKnowledge);
    app.update();
    assert!(app.world().resource::<Selection>().site().is_none());
    assert!(app.world().resource::<ObserverFeedback>().message.is_some());
}

#[test]
fn world_focus_keeps_the_overview_and_reuses_authenticated_circuit_navigation() {
    let mut app = dependency_navigation_app();
    app.update();
    let context = app.world().resource::<ObserverSession>().context();
    app.world_mut()
        .resource_mut::<Messages<ProductionCommand>>()
        .write(ProductionCommand::Focus {
            site_id: "b".into(),
            context: context.clone(),
        });
    app.update();
    assert_eq!(support::position(&app).workspace(), Some(Workspace::Map));
    assert_eq!(app.world().resource::<Selection>().site(), Some("b"));
    app.world_mut()
        .resource_mut::<Messages<ProductionCommand>>()
        .write(ProductionCommand::Open);
    app.update();
    assert_eq!(
        support::position(&app).workspace(),
        Some(Workspace::Production)
    );
    assert_eq!(app.world().resource::<Selection>().site(), Some("b"));
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .set_perspective(Perspective::PlayerKnowledge);
    app.world_mut()
        .resource_mut::<Messages<ProductionCommand>>()
        .write(ProductionCommand::Focus {
            site_id: "a".into(),
            context,
        });
    app.update();
    assert!(app.world().resource::<Selection>().site().is_none());
    assert!(app.world().resource::<ObserverFeedback>().message.is_some());
}

#[test]
fn world_county_list_enters_the_selected_circuit_and_rejects_old_observations() {
    let mut app = dependency_navigation_app();
    app.add_observer(view::keyboard_activate);
    let wayne = selection::support::county("26163");
    app.world_mut()
        .resource_mut::<Selection>()
        .stand_in(Some(wayne));
    let root = app
        .world_mut()
        .spawn((Node::default(), ProductionCountyCohorts))
        .id();
    app.update();
    assert_eq!(support::position(&app).workspace(), Some(Workspace::Map));
    assert_eq!(
        app.world().resource::<ProductionNavigation>().begun_in,
        Some(wayne)
    );
    let button = {
        let world = app.world_mut();
        world.query::<(Entity, &ProductionButton, &ChildOf)>().iter(world)
            .find_map(|(entity, button, parent)| {
                (parent.parent() == root && matches!(&button.0, ProductionCommand::Select { site_id, .. } if site_id == "b"))
                    .then_some(entity)
            }).expect("World exposes the real cohort selection control")
    };
    let context = app.world().resource::<ObserverSession>().context();
    app.world_mut().trigger(ObserverKeyboardActivate {
        entity: button,
        context: Some(context.clone()),
    });
    app.update();
    assert_eq!(
        support::position(&app).workspace(),
        Some(Workspace::Production)
    );
    assert_eq!(app.world().resource::<Selection>().site(), Some("b"));
    send_command(&mut app, ProductionCommand::Map);
    assert_eq!(app.world().resource::<Selection>().site(), Some("b"));
    let macomb = selection::support::county("26099");
    app.world_mut()
        .resource_mut::<Selection>()
        .stand_in(Some(macomb));
    app.update();
    assert_eq!(
        app.world().resource::<ProductionNavigation>().begun_in,
        Some(macomb)
    );
    assert!(app.world().resource::<Selection>().site().is_none());
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .set_perspective(Perspective::PlayerKnowledge);
    send_command(
        &mut app,
        ProductionCommand::Select {
            site_id: "b".into(),
            context,
        },
    );
    assert!(app.world().resource::<Selection>().site().is_none());
    assert!(app
        .world()
        .get::<Children>(root)
        .is_none_or(RelationshipTarget::is_empty));
}

#[test]
fn keyboard_pages_the_disclosed_county_then_enters_a_circuit_and_back() {
    let mut app = dependency_navigation_app();
    app.add_observer(view::keyboard_activate);
    {
        let mut frame = app.world_mut().resource_mut::<ObserverFrame>();
        let snapshot = frame
            .0
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .production
            .as_mut()
            .expect("the fixture set the optional field before this borrow");
        snapshot.sites = (0..14)
            .map(|index| site(&format!("owner-{index:02}"), &[]))
            .collect();
        snapshot.routes.clear();
    }
    app.world_mut()
        .resource_mut::<Selection>()
        .stand_in(Some(selection::support::county("26163")));
    app.world_mut()
        .resource_mut::<ProductionNavigation>()
        .county_open = true;
    app.update();
    let context = app.world().resource::<ObserverSession>().context();
    let page_button = {
        let world = app.world_mut();
        world
            .query::<(Entity, &ProductionButton)>()
            .iter(world)
            .find_map(|(entity, button)| {
                matches!(
                    button.0,
                    ProductionCommand::Page {
                        kind: ProductionPage::Cohorts,
                        page: 1,
                        ..
                    }
                )
                .then_some(entity)
            })
            .expect("a real focusable next-page control")
    };
    app.world_mut().trigger(ObserverKeyboardActivate {
        entity: page_button,
        context: Some(context.clone()),
    });
    app.update();
    assert_eq!(
        app.world().resource::<ProductionNavigation>().cohort_page,
        1
    );
    press_site(&mut app, "owner-06");
    app.update();
    assert_eq!(app.world().resource::<Selection>().site(), Some("owner-06"));
    assert!(!app.world().resource::<ProductionNavigation>().county_open);
    send_command(&mut app, ProductionCommand::Back);
    assert!(app.world().resource::<ProductionNavigation>().county_open);
    assert_eq!(
        app.world().resource::<ProductionNavigation>().cohort_page,
        1
    );
    send_command(
        &mut app,
        ProductionCommand::Page {
            kind: ProductionPage::Cohorts,
            page: 2,
            context,
        },
    );
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .set_perspective(Perspective::PlayerKnowledge);
    app.update();
    let navigation = app.world().resource::<ProductionNavigation>();
    assert_eq!(navigation.begun_in, None);
    assert_eq!(navigation.cohort_page, 0);
    assert!(!navigation.county_open);
}

#[test]
fn accepted_world_buttons_release_focus_and_a_focused_button_leaves_the_doors_their_keys() {
    use crate::observer_focus::{ObserverFocusPlugin, ObserverFocusPolicy};
    use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
    use bevy::input::{ButtonState, InputPlugin};

    use bevy::input_focus::InputFocus;
    let mut app = dependency_navigation_app();
    app.add_plugins((InputPlugin, ObserverFocusPlugin))
        .add_observer(view::keyboard_activate)
        .add_systems(
            PreUpdate,
            view::focus_eligibility.in_set(ObserverFocusSystems::Eligibility),
        );
    let window = app
        .world_mut()
        .spawn((Window::default(), PrimaryWindow))
        .id();
    let context = app.world().resource::<ObserverSession>().context();
    app.world_mut()
        .resource_mut::<ObserverFocusPolicy>()
        .context = Some(context);
    let group = app
        .world_mut()
        .spawn((Node::default(), TabGroup::new(10)))
        .id();
    let button = app
        .world_mut()
        .spawn((view::button_node(ProductionCommand::Map), ChildOf(group)))
        .id();
    app.update();
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(button, FocusCause::Navigated);
    let key = |app: &mut App, key_code, state| {
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key: Key::Unidentified(NativeKey::Unidentified),
            state,
            text: None,
            repeat: false,
            window,
        });
        app.update();
    };
    key(&mut app, KeyCode::KeyP, ButtonState::Pressed);
    assert_eq!(
        support::position(&app).workspace(),
        Some(Workspace::Production),
        "a button in focus leaves P to the workplaces, as it leaves G and Y to theirs"
    );
    key(&mut app, KeyCode::KeyP, ButtonState::Released);
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(button, FocusCause::Navigated);
    key(&mut app, KeyCode::Backspace, ButtonState::Pressed);
    assert_eq!(
        support::position(&app).workspace(),
        Some(Workspace::Production),
        "a button in focus keeps every other key from the world"
    );
    key(&mut app, KeyCode::Backspace, ButtonState::Released);
    key(&mut app, KeyCode::Enter, ButtonState::Pressed);
    assert_eq!(support::position(&app).workspace(), Some(Workspace::Map));
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(window));
    assert!(app
        .world()
        .resource::<ObserverKeyboardClaim>()
        .claimed(KeyCode::Enter));
    key(&mut app, KeyCode::Enter, ButtonState::Released);
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(button, FocusCause::Navigated);
    key(&mut app, KeyCode::Enter, ButtonState::Pressed);
    assert_eq!(
        app.world().resource::<InputFocus>().get(),
        Some(window),
        "a door releases focus even when its view is already open"
    );
}

struct ReadingsFocusFixture {
    app: App,
    window: Entity,
    body: Entity,
    reading: Entity,
    close: Entity,
    flat: Entity,
    footer: Entity,
}

fn readings_focus_app() -> ReadingsFocusFixture {
    use crate::observer_focus::{ObserverFocusPlugin, ObserverFocusPolicy};
    use bevy::ecs::system::RunSystemOnce;
    use bevy::input::InputPlugin;
    let mut app = unstarted_dependency_navigation_app();
    app.add_plugins((InputPlugin, ObserverFocusPlugin))
        .add_observer(view::keyboard_activate)
        .add_systems(
            PreUpdate,
            view::focus_eligibility.in_set(ObserverFocusSystems::Eligibility),
        )
        .add_systems(
            Update,
            (view::paint_readings, view::paint_disclosure)
                .chain()
                .after(NavigationSet::AfterInstall),
        );
    let window = app
        .world_mut()
        .spawn((Window::default(), PrimaryWindow))
        .id();
    let context = app.world().resource::<ObserverSession>().context();
    app.world_mut()
        .resource_mut::<ObserverFocusPolicy>()
        .context = Some(context);
    // The real TabNavigationPlugin attaches its window observer in Startup.
    // Install it before the fixture's first update, as the windowed app does.
    app.update();
    support::show(&mut app, Place::entering(Workspace::Production));
    app.world_mut().resource_mut::<Selection>().pick_here("b");
    support::open_readings(&mut app);
    app.world_mut()
        .run_system_once(|mut commands: Commands| view::setup_readings_panel(&mut commands))
        .expect("the Bevy system completes one run");
    let body = app
        .world_mut()
        .query_filtered::<Entity, With<ProductionReadingBody>>()
        .single(app.world())
        .expect("the fixture holds exactly one matching row");
    let reading = app
        .world_mut()
        .query_filtered::<Entity, With<ProductionDetails>>()
        .single(app.world())
        .expect("the fixture holds exactly one matching row");
    let find_button = |world: &mut World, command: fn(&ProductionCommand) -> bool| {
        world
            .query::<(Entity, &ProductionButton)>()
            .iter(world)
            .find_map(|(entity, button)| command(&button.0).then_some(entity))
            .expect("the fixture yields the searched value")
    };
    let close = find_button(app.world_mut(), |command| {
        matches!(command, ProductionCommand::Details)
    });
    let flat = find_button(app.world_mut(), |command| {
        matches!(command, ProductionCommand::Flat)
    });
    let group = app
        .world_mut()
        .spawn((Node::default(), TabGroup::new(40)))
        .id();
    let mut target = ObserverFocusTarget::action(None);
    target.available = true;
    let footer = app
        .world_mut()
        .spawn((Node::default(), target, ChildOf(group)))
        .id();
    // Exercise the actual paging system with explicit overflow geometry;
    // rendering/layout itself belongs to the native-window acceptance check.
    app.world_mut().entity_mut(body).insert((
        ComputedNode {
            size: Vec2::new(300.0, 160.0),
            content_size: Vec2::new(300.0, 1200.0),
            inverse_scale_factor: 1.0,
            ..default()
        },
        ScrollPosition::default(),
    ));
    app.world_mut().entity_mut(reading).insert((
        ComputedNode {
            size: Vec2::new(300.0, 1100.0),
            content_size: Vec2::new(300.0, 1100.0),
            inverse_scale_factor: 1.0,
            ..default()
        },
        UiGlobalTransform::from_translation(Vec2::new(0.0, 470.0)),
    ));
    app.update();
    app.update();
    ReadingsFocusFixture {
        app,
        window,
        body,
        reading,
        close,
        flat,
        footer,
    }
}

pub(crate) fn readings_key(app: &mut App, window: Entity, key_code: KeyCode) {
    use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
    use bevy::input::ButtonState;

    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key: Key::Unidentified(NativeKey::Unidentified),
            state,
            text: None,
            repeat: false,
            window,
        });
        app.update();
    }
}

#[test]
fn reading_sections_switch_by_keyboard_without_changing_the_observed_period() {
    use bevy::input_focus::InputFocus;
    let ReadingsFocusFixture {
        mut app, window, ..
    } = readings_focus_app();
    let period = app.world().resource::<ObserverSession>().viewed_tick;
    let work = {
        let world = app.world_mut();
        world
            .query::<(&Text, &ChildOf)>()
            .iter(world)
            .find_map(|(text, parent)| (text.0 == "Work").then_some(parent.parent()))
            .expect("a visible Work section control")
    };
    assert!(panel_text::<ProductionDetails>(&mut app).contains("INPUTS / ON HAND"));
    assert!(!panel_text::<ProductionDetails>(&mut app).contains("LABOR BUDGET"));
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(work, FocusCause::Navigated);
    readings_key(&mut app, window, KeyCode::Enter);
    let reading = panel_text::<ProductionDetails>(&mut app);
    assert!(reading.contains("LABOR BUDGET / DERIVED"));
    assert!(!reading.contains("INPUTS / ON HAND"));
    assert!(!reading.contains("SECTOR CONTEXT"));
    assert_eq!(
        app.world().resource::<ObserverSession>().viewed_tick,
        period
    );
    assert_eq!(app.world().resource::<Selection>().site(), Some("b"));
}

#[test]
fn accounts_keyboard_selection_shows_invalid_evidence_without_changing_the_ledger_period() {
    use bevy::input_focus::InputFocus;
    let ReadingsFocusFixture {
        mut app, window, ..
    } = readings_focus_app();
    app.init_resource::<AccountsView>().add_systems(
        Update,
        super::accounting::update
            .after(NavigationSet::AfterInstall)
            .before(view::paint_readings),
    );
    let period = app.world().resource::<ObserverSession>().viewed_tick;
    for label in ["Accounts", "Investment"] {
        let selected = {
            let world = app.world_mut();
            world
                .query::<(&Text, &ChildOf)>()
                .iter(world)
                .find_map(|(text, parent)| (text.0 == label).then_some(parent.parent()))
                .expect("a financial reading tab")
        };
        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(selected, FocusCause::Navigated);
        readings_key(&mut app, window, KeyCode::Enter);
        assert!(
            panel_text::<ProductionDetails>(&mut app).contains("Invalid operating-site identity")
        );
        assert_eq!(
            app.world().resource::<ObserverSession>().viewed_tick,
            period
        );
    }
}

#[test]
fn the_accounts_reading_follows_the_position_with_no_other_change() {
    let ReadingsFocusFixture { mut app, .. } = readings_focus_app();
    app.init_resource::<AccountsView>().add_systems(
        Update,
        super::accounting::update
            .after(NavigationSet::AfterInstall)
            .before(view::paint_readings),
    );
    app.world_mut()
        .resource_mut::<ProductionNavigation>()
        .reading_section = ProductionReadingSection::Accounts;
    app.update();
    app.update();
    assert!(
        app.world()
            .resource::<AccountsView>()
            .text()
            .contains("Invalid operating-site identity"),
        "the live world selects the site's accounts"
    );
    support::put_at_keeping_place(&mut app, NavigationSnapshot::pause_menu());
    app.update();
    app.update();
    assert!(
        app.world()
            .resource::<AccountsView>()
            .text()
            .contains("Choose an operating site"),
        "the pause menu covers the reading, so nothing is selected"
    );
}

#[test]
fn readings_tab_order_reaches_the_text_after_controls_and_pages_its_scroll_ancestor() {
    use bevy::input_focus::InputFocus;
    let ReadingsFocusFixture {
        mut app,
        window,
        body,
        reading,
        close,
        flat,
        footer,
    } = readings_focus_app();
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(close, FocusCause::Navigated);
    for section in [
        ProductionReadingSection::Flow,
        ProductionReadingSection::Orders,
        ProductionReadingSection::Freight,
        ProductionReadingSection::Work,
        ProductionReadingSection::Sources,
        ProductionReadingSection::Accounts,
        ProductionReadingSection::Investment,
    ] {
        readings_key(&mut app, window, KeyCode::Tab);
        let focused = app
            .world()
            .resource::<InputFocus>()
            .get()
            .expect("the fixture holds the addressed entry");
        assert!(
            matches!(&app.world().get::<ProductionButton>(focused).expect("the fixture world holds the addressed component").0,
            ProductionCommand::Reading(current) if *current == section)
        );
    }
    readings_key(&mut app, window, KeyCode::Tab);
    assert_eq!(
        app.world().resource::<InputFocus>().get(),
        Some(reading),
        "the reading follows its section controls"
    );
    let period = app.world().resource::<ObserverSession>().viewed_tick;
    readings_key(&mut app, window, KeyCode::PageDown);
    assert!(
        app.world()
            .get::<ScrollPosition>(body)
            .expect("the fixture world holds the addressed component")
            .0
            .y
            > 0.0
    );
    readings_key(&mut app, window, KeyCode::End);
    assert_eq!(
        app.world()
            .get::<ScrollPosition>(body)
            .expect("the fixture world holds the addressed component")
            .0
            .y
            .to_bits(),
        1040.0_f32.to_bits()
    );
    readings_key(&mut app, window, KeyCode::Home);
    assert_eq!(
        app.world()
            .get::<ScrollPosition>(body)
            .expect("the fixture world holds the addressed component")
            .0,
        Vec2::ZERO
    );
    readings_key(&mut app, window, KeyCode::Enter);
    assert_eq!(
        app.world().resource::<ObserverSession>().viewed_tick,
        period
    );
    assert!(support::position(&app).shows_readings());
    readings_key(&mut app, window, KeyCode::Tab);
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(flat));
    readings_key(&mut app, window, KeyCode::Tab);
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(footer));
}

#[test]
fn shared_freight_reading_enters_tab_order_and_pages_its_scroll_ancestor() {
    use bevy::input_focus::tab_navigation::TabIndex;
    use bevy::input_focus::InputFocus;

    let ReadingsFocusFixture {
        mut app,
        window,
        footer,
        ..
    } = readings_focus_app();
    app.world_mut()
        .resource_mut::<ObserverFrame>()
        .0
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .production = Some(crate::production_freight::tests::fixture());
    app.world_mut()
        .resource_mut::<Selection>()
        .pick_here("panels");
    support::close_readings(&mut app);
    let body = app
        .world_mut()
        .query_filtered::<Entity, With<ProductionDependencies>>()
        .single(app.world())
        .expect("the fixture holds exactly one matching row");
    app.world_mut().entity_mut(body).insert((
        Node {
            overflow: Overflow::scroll_y(),
            ..default()
        },
        TabGroup::new(10),
        ComputedNode {
            size: Vec2::new(300.0, 160.0),
            content_size: Vec2::new(300.0, 1200.0),
            inverse_scale_factor: 1.0,
            ..default()
        },
        ScrollPosition::default(),
    ));
    app.update(); // Rebuild the actual shared-pool reading and competitor buttons.
    app.update(); // Ownership must admit the initially unavailable reading.
    let reading = app
        .world_mut()
        .query_filtered::<Entity, With<ProductionFreightReading>>()
        .single(app.world())
        .expect("the fixture holds exactly one matching row");
    let target = app
        .world()
        .get::<ObserverFocusTarget>(reading)
        .expect("the fixture world holds the addressed component");
    assert!(target.available);
    assert!(app.world().get::<TabIndex>(reading).is_some());
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(footer, FocusCause::Navigated);
    readings_key(&mut app, window, KeyCode::Tab);
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(reading));
    readings_key(&mut app, window, KeyCode::PageDown);
    assert!(
        app.world()
            .get::<ScrollPosition>(body)
            .expect("the fixture world holds the addressed component")
            .0
            .y
            > 0.0
    );
    let period = app.world().resource::<ObserverSession>().viewed_tick;
    readings_key(&mut app, window, KeyCode::Enter);
    assert_eq!(
        app.world().resource::<ObserverSession>().viewed_tick,
        period
    );
    support::put_at_keeping_place(&mut app, NavigationSnapshot::pause_menu());
    // The tree moved outside a frame: the frames that follow admit focus again.
    app.update();
    app.update();
    assert!(
        !app.world()
            .get::<ObserverFocusTarget>(reading)
            .expect("the fixture world holds the addressed component")
            .available
    );
    assert!(app.world().get::<TabIndex>(reading).is_none());
}

#[test]
fn repainted_reading_scope_reenters_tab_order_after_a_committed_period_refresh() {
    use crate::observer_focus::ObserverFocusPolicy;
    use bevy::input_focus::tab_navigation::TabIndex;
    let ReadingsFocusFixture {
        mut app, reading, ..
    } = readings_focus_app();
    let hash = "b".repeat(64);
    {
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        session.ready(2, Some(hash.clone()));
        let context = session.context();
        assert!(session.installed(&context));
    }
    {
        let mut frame = app.world_mut().resource_mut::<ObserverFrame>();
        let snapshot = frame
            .0
            .as_mut()
            .expect("the fixture set the optional field before this borrow");
        snapshot.resolve_tick = 2;
        snapshot.tick_content_hash = Some(hash);
    }
    let context = app.world().resource::<ObserverSession>().context();
    app.world_mut()
        .resource_mut::<ObserverFocusPolicy>()
        .context = Some(context.clone());
    app.update(); // old scope is removed, then the reading is repainted
    app.update(); // the repainted target must be admitted without another UI action
    let target = app
        .world()
        .get::<ObserverFocusTarget>(reading)
        .expect("the fixture world holds the addressed component");
    assert_eq!(target.context.as_ref(), Some(&context));
    assert!(target.available);
    assert!(app.world().get::<TabIndex>(reading).is_some());
}

#[test]
fn section_switches_keep_the_site_links_and_county_controls_for_the_installed_frame() {
    let mut app = unstarted_dependency_navigation_app();
    // Both workplaces are in Wayne, so its list of cohorts stays through the whole test.
    app.world_mut()
        .resource_mut::<Selection>()
        .stand_in(Some(selection::support::county("26163")));
    let county = app
        .world_mut()
        .spawn((Node::default(), ProductionCountyCohorts))
        .id();
    let site = app
        .world_mut()
        .query_filtered::<Entity, With<ProductionDependencies>>()
        .single(app.world())
        .expect("one circuit dependency panel");
    app.update();
    let context = app.world().resource::<ObserverSession>().context();
    send_command(
        &mut app,
        ProductionCommand::Select {
            site_id: "b".into(),
            context: context.clone(),
        },
    );
    let first = |app: &App, panel| app.world().get::<Children>(panel).expect("has rows")[0];
    let links = first(&app, site);
    let cohorts = first(&app, county);
    for command in [
        ProductionCommand::Details,
        ProductionCommand::Reading(ProductionReadingSection::Investment),
        ProductionCommand::Reading(ProductionReadingSection::Flow),
    ] {
        send_command(&mut app, command);
        assert_eq!(
            first(&app, site),
            links,
            "the same links stay available to focus"
        );
        assert_eq!(first(&app, county), cohorts);
    }
    send_command(
        &mut app,
        ProductionCommand::Select {
            site_id: "a".into(),
            context,
        },
    );
    assert_ne!(
        first(&app, site),
        links,
        "a different site installs its own links"
    );
    assert_eq!(first(&app, county), cohorts);
    app.world_mut().resource_mut::<ObserverSession>().generation += 1;
    app.update();
    assert_ne!(
        first(&app, county),
        cohorts,
        "a new observation needs new scoped controls"
    );
}

#[test]
fn native_dependency_navigation_preserves_back_and_rejects_late_contexts() {
    let mut app = dependency_navigation_app();
    app.world_mut().resource_mut::<Selection>().pick_here("b");
    app.update();

    support::put_at_keeping_place(
        &mut app,
        NavigationSnapshot::title(TitleMenu::Comparison, Launch::Idle),
    );
    press_site(&mut app, "a");
    app.update();
    assert_eq!(app.world().resource::<Selection>().site(), Some("b"));
    support::put_at_keeping_place(&mut app, NavigationSnapshot::in_game());
    app.update();
    assert_eq!(
        app.world().resource::<Selection>().site(),
        Some("b"),
        "closing the modal does not replay blocked input"
    );
    press_site(&mut app, "a");
    app.update();
    assert_eq!(app.world().resource::<Selection>().site(), Some("a"));
    assert_eq!(
        app.world().resource::<ProductionNavigation>().history,
        ["b"]
    );
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Backspace);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .clear();
    assert_eq!(app.world().resource::<Selection>().site(), Some("b"));
    assert_eq!(
        app.world().resource::<ProductionNavigation>().history.len(),
        0
    );

    press_site(&mut app, "a");
    app.world_mut().resource_mut::<ObserverSession>().generation += 1;
    app.update();
    assert_eq!(app.world().resource::<Selection>().site(), Some("b"));
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .key_view(Perspective::PlayerKnowledge);
    app.update();
    assert!(app.world().resource::<Selection>().site().is_none());
    let world = app.world_mut();
    assert_eq!(world.query::<&ProductionButton>().iter(world).count(), 0);
}
#[test]
fn topology_uses_disclosed_endpoints_and_survives_input_reordering() {
    let mut snapshot = snapshot();
    let mut hidden = snapshot.routes[0].clone();
    hidden.id = "hidden-route".into();
    hidden.buyer_site_id = "withheld".into();
    snapshot.routes.push(hidden);
    let original = ProductionLayout::focused(&snapshot, Some("b"), 0);
    assert_eq!(original.positions.len(), 3);
    assert_eq!(
        original.links,
        [("a".into(), "b".into()), ("b".into(), "c".into())]
    );
    assert!(original.positions["a"].x < original.positions["b"].x);
    assert!(original.positions["b"].x < original.positions["c"].x);
    snapshot.sites.reverse();
    snapshot.routes.reverse();
    for site in &mut snapshot.sites {
        for input in &mut site.processes[0].inputs {
            input.supplier_site_ids.reverse();
        }
    }
    let reordered = ProductionLayout::focused(&snapshot, Some("b"), 0);
    assert_eq!(original.positions, reordered.positions);
    assert_eq!(original.links, reordered.links);
    snapshot.sites.retain(|site| site.id != "a");
    let scoped = ProductionLayout::focused(&snapshot, Some("b"), 0);
    assert_eq!(scoped.links, [("b".into(), "c".into())]);
    assert!(!scoped.positions.contains_key("a"));
    assert!(!scoped.positions.contains_key("withheld"));
}

#[test]
fn only_actual_visible_in_transit_lots_get_static_markers() {
    use babylon_persistence::production_observation::ProductionFreight;

    let mut snapshot = snapshot();
    let layout = ProductionLayout::focused(&snapshot, Some("b"), 0);
    assert!(
        view::freight_markers(&snapshot, &layout, 1).is_empty(),
        "orders and deliveries alone must not generate freight"
    );
    let lot = ProductionFreight {
        current_stage_index: 0,
        grams_per_unit: 1000,
        mass_grams: 1000,
        id: "actual-lot".into(),
        route_id: "a-b".into(),
        source_site_id: "a".into(),
        destination_site_id: "b".into(),
        good_id: "a".repeat(64).into(),
        unit_id: "b".repeat(64).into(),
        good: "steel".into(),
        unit: "kg".into(),
        quantity: 10,
        dispatch_period: 1,
        arrival_period: 4,
    };
    snapshot.freight.push(lot.clone());
    let first = view::freight_markers(&snapshot, &layout, 1);
    assert_eq!(first.len(), 1);
    assert_eq!(
        first,
        view::freight_markers(&snapshot, &layout, 2),
        "schematic markers do not invent continuous travel motion"
    );
    assert_eq!(view::freight_markers(&snapshot, &layout, 0).len(), 0);
    assert_eq!(view::freight_markers(&snapshot, &layout, 4).len(), 0);
    for case in 0..4 {
        let mut withheld = lot.clone();
        match case {
            0 => withheld.quantity = 0,
            1 => withheld.route_id = "unavailable-route".into(),
            2 => withheld.destination_site_id = "withheld".into(),
            _ => withheld.good_id = "another-good".into(),
        }
        snapshot.freight = vec![withheld];
        assert_eq!(view::freight_markers(&snapshot, &layout, 1).len(), 0);
    }
}

#[test]
fn maintenance_readings_keep_service_jobs_expiry_and_output_ceiling_distinct() {
    let snapshot = crate::maintenance_fixture::snapshot(&snapshot(), 1, Some(2));
    let provider = snapshot
        .sites
        .last()
        .expect("the fixture sequence is non-empty");
    let consumer = &snapshot.sites[0];
    for site in [provider, consumer] {
        let flow = readings::describe_flow(site, &snapshot);
        assert!(flow.contains("MAINTENANCE SERVICE"), "{flow}");
        assert!(flow.contains("2 / 4 jobs completed / requested"), "{flow}");
        assert!(
            flow.contains("4 consumed + 2 expired = 6 opening batches"),
            "{flow}"
        );
        assert!(flow.contains("up to 40 kg"), "{flow}");
        assert!(
            flow.contains("Actual output needs the following production receipt"),
            "{flow}"
        );
    }
    let work = readings::describe_work(provider, &snapshot);
    assert!(
        work.contains("Maintenance: 20 used / 40 requested labor-hours"),
        "{work}"
    );
    assert!(!work.contains("MERCHANT HANDLING"));
    let sources =
        super::readings::describe(provider, &snapshot, ProductionReadingSection::Sources, None);
    assert!(
        sources.contains("2 kg parts + 10 labor-hours per job / Designed"),
        "{sources}"
    );
}

#[test]
fn maintenance_foundation_missing_and_completed_zero_remain_different() {
    let foundation = crate::maintenance_fixture::snapshot(&snapshot(), 0, None);
    let zero = crate::maintenance_fixture::snapshot(&snapshot(), 1, Some(0));
    let initial = readings::describe_flow(
        foundation
            .sites
            .last()
            .expect("the fixture sequence is non-empty"),
        &foundation,
    );
    let done = readings::describe_flow(
        zero.sites
            .last()
            .expect("the fixture sequence is non-empty"),
        &zero,
    );
    assert!(
        initial.contains("Foundation; no completed maintenance receipt"),
        "{initial}"
    );
    assert!(!initial.contains("0 / 4 jobs completed"));
    assert!(done.contains("0 / 4 jobs completed / requested"), "{done}");
    assert!(done.contains("up to 0 kg"), "{done}");
}

#[test]
fn maintenance_is_navigable_both_ways_without_becoming_a_parts_route() {
    let snapshot = crate::maintenance_fixture::snapshot(&snapshot(), 1, Some(2));
    let provider = snapshot
        .sites
        .last()
        .expect("the fixture sequence is non-empty");
    let consumer = &snapshot.sites[0];
    let from_consumer = production_brief::dependency_sites(consumer, &snapshot);
    let from_provider = production_brief::dependency_sites(provider, &snapshot);
    assert!(from_consumer
        .iter()
        .any(|(direction, site)| site.id == provider.id
            && direction.label() == "MAINTENANCE PROVIDER"));
    assert!(
        from_provider
            .iter()
            .any(|(direction, site)| site.id == consumer.id
                && direction.label() == "SERVICE CONSUMER")
    );
    for selected in [consumer, provider] {
        let layout = ProductionLayout::focused(&snapshot, Some(&selected.id), 0);
        assert!(layout.positions.contains_key(&provider.id));
        assert!(layout.positions.contains_key(&consumer.id));
    }
    assert!(
        crate::material_relations::declared_material_relations(&snapshot)
            .all(|row| row.supplier != provider.id)
    );
}

#[test]
fn production_labels_and_inspector_show_actual_function_and_preserve_source_codes() {
    use bevy::ecs::system::RunSystemOnce;

    let mut app = dependency_navigation_app();
    let mut snapshot = attributed_snapshot();
    snapshot.sites[0].function = "capital_goods".into();
    let selected = snapshot.sites[0].clone();
    let sources = readings::describe(
        &selected,
        &snapshot,
        ProductionReadingSection::Sources,
        None,
    );
    assert!(sources.contains("Capital goods"), "{sources}");
    assert!(sources.contains("Function code: capital_goods"));
    assert!(sources.contains("Industry / NAICS: 331"));
    assert!(sources.contains("Sector / NAICS: 31-33"));
    assert!(sources.contains("Manufacturing | NAICS 31-33"));
    assert!(sources.contains("county:26163"));
    assert!(sources.contains("Modeled processes sharing this context: Cohort a; Cohort b"));

    app.world_mut()
        .resource_mut::<ObserverFrame>()
        .0
        .as_mut()
        .expect("frame")
        .production = Some(snapshot.clone());
    let context = app.world().resource::<ObserverSession>().context();
    let scene_context = context.clone();
    app.world_mut()
        .run_system_once(move |mut commands: Commands| {
            let parent = commands.spawn_empty().id();
            view::spawn_site_label(
                &mut commands,
                &selected,
                &scene_context,
                Vec3::ZERO,
                true,
                parent,
            );
        })
        .expect("site label");
    {
        let world = app.world_mut();
        assert!(world
            .query::<&Text>()
            .iter(world)
            .any(|text| text.0.contains("Capital goods")));
    }
    app.world_mut()
        .run_system_once(|mut commands: Commands| view::setup_readings_panel(&mut commands))
        .expect("readings panel");
    app.add_systems(
        Update,
        view::paint_readings.after(NavigationSet::AfterInstall),
    );
    send_command(
        &mut app,
        ProductionCommand::Select {
            site_id: "a".into(),
            context,
        },
    );
    send_command(&mut app, ProductionCommand::Details);
    assert!(panel_text::<ProductionReadingSubject>(&mut app).contains("Capital goods"));
    assert_eq!(
        app.world()
            .resource::<ObserverFrame>()
            .0
            .as_ref()
            .expect("frame")
            .production
            .as_ref(),
        Some(&snapshot)
    );
}

#[test]
fn production_subject_replaces_only_governed_national_name_tokens() {
    let mut operating_site = site("a", &[]);
    operating_site.function = "capital_goods".into();
    for (authored, expected) in [
        ("india: Capital goods", "India: Capital goods"),
        (
            "representative capital_goods — Wayne/AboveCellReserveRate",
            "representative Capital goods — Wayne · above the cell reserve rate",
        ),
        (
            "representative capital_goods — Wayne/Employee",
            "representative Capital goods — Wayne/Employee",
        ),
        ("Wayne: capital_goods (5)", "Wayne: Capital goods (5)"),
        ("Capital Works", "Capital Works · Capital goods"),
        (
            "capital_goods research cooperative",
            "capital_goods research cooperative · Capital goods",
        ),
        (
            "Wayne: capital_goods (50)",
            "Wayne: capital_goods (50) · Capital goods",
        ),
        (
            "Wayne: business_services (5)",
            "Wayne: business_services (5) · Capital goods",
        ),
    ] {
        operating_site.name = authored.into();
        assert_eq!(readings::site_subject(&operating_site), expected);
        let mut snapshot = snapshot();
        snapshot.sites = vec![operating_site.clone()];
        let sources = readings::describe(
            &operating_site,
            &snapshot,
            ProductionReadingSection::Sources,
            None,
        );
        assert!(sources.contains(&format!("Site name: {authored}")));
        assert!(sources.contains("Site ID: a"));
        assert_eq!(snapshot.sites[0].name, authored);
        assert_eq!(snapshot.sites[0].function, "capital_goods");
    }
}

#[test]
fn household_receipt_opens_from_zero_purchase_and_returns_to_its_retailer() {
    use bevy::input_focus::InputFocus;
    let ReadingsFocusFixture {
        mut app,
        window,
        body,
        reading,
        ..
    } = readings_focus_app();
    let context = app.world().resource::<ObserverSession>().context();
    let principal = FinalDemandPrincipalId::from_bytes([0x17; 32]);
    let retailer = open_retailer_with_unfulfilled_food(&mut app);
    let world = app.world_mut();
    let (entity, open) = food_button(world, principal);
    world
        .resource_mut::<InputFocus>()
        .set(entity, FocusCause::Navigated);
    readings_key(&mut app, window, KeyCode::Enter);
    assert_eq!(
        app.world().resource::<Selection>().household(),
        Some(principal)
    );
    assert_eq!(focused_customer_label(&app), "Back to retailer");
    readings_key(&mut app, window, KeyCode::PageDown);
    assert!(
        app.world()
            .get::<ScrollPosition>(body)
            .expect("reading scroll")
            .0
            .y
            > 0.0
    );
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(reading, FocusCause::Navigated);
    readings_key(&mut app, window, KeyCode::Backspace);
    let selected = app.world().resource::<Selection>();
    assert_eq!(selected.site(), Some(retailer.as_str()));
    assert!(support::position(&app).shows_readings() && selected.household().is_none());
    let label = focused_customer_label(&app);
    app.world_mut()
        .resource_mut::<ObserverFrame>()
        .set_changed();
    app.update();
    app.update();
    assert_eq!(
        focused_customer_label(&app),
        label,
        "a refreshed frame preserves its customer"
    );
    assert!(label.starts_with("Open household receipt · 17171717"));
    assert!(label.contains("/ food\n"), "return to the ordered good");
    let row = app
        .world()
        .resource::<InputFocus>()
        .get()
        .expect("returned row");
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(reading, FocusCause::Navigated);
    app.world_mut().entity_mut(row).insert(Interaction::Pressed);
    app.update();
    app.update();
    assert_eq!(focused_customer_label(&app), "Back to retailer");
    readings_key(&mut app, window, KeyCode::Enter);
    assert_eq!(focused_customer_label(&app), label);
    let wrong_retailer = ProductionCommand::Household {
        site_id: "meals".into(),
        principal,
        context,
    };
    send_command(&mut app, wrong_retailer);
    assert!(app.world().resource::<Selection>().household().is_none());
    // An organizer campaign in the known-only view, as it opens: the view refuses the receipt.
    {
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        session.organizer_enabled = true;
        session.key_view(Perspective::PlayerKnowledge);
    }
    send_command(&mut app, open.clone());
    assert!(app.world().resource::<Selection>().household().is_none());
    let mut session = app.world_mut().resource_mut::<ObserverSession>();
    session.organizer_enabled = false;
    session.key_view(Perspective::FullObserver);
    session.viewed_tick = 2;
    send_command(&mut app, open);
    assert!(app.world().resource::<Selection>().household().is_none());
}

#[test]
fn retailer_receipt_immediately_refuses_a_period_without_an_admitted_cursor() {
    use super::customers::{self, Receipt};
    use bevy::ecs::system::RunSystemOnce;

    let ReadingsFocusFixture { mut app, .. } = readings_focus_app();
    open_retailer_with_unfulfilled_food(&mut app);
    let principal = FinalDemandPrincipalId::from_bytes([0x17; 32]);
    let (button, _) = food_button(app.world_mut(), principal);
    app.world_mut()
        .entity_mut(button)
        .insert(Interaction::Pressed);
    app.update();
    app.update();
    assert_eq!(
        app.world().resource::<Selection>().household(),
        Some(principal)
    );
    app.init_resource::<Receipt>();
    app.world_mut()
        .run_system_once(customers::update)
        .expect("update the opened receipt");
    assert!(
        app.world()
            .resource::<Receipt>()
            .text()
            .contains("SourceChanged"),
        "an unauthenticated source gives an immediate terminal reading"
    );
}

#[test]
fn the_household_receipt_request_follows_the_position_with_no_other_change() {
    use super::customers::{self, Receipt};

    let ReadingsFocusFixture { mut app, .. } = readings_focus_app();
    open_retailer_with_unfulfilled_food(&mut app);
    let principal = FinalDemandPrincipalId::from_bytes([0x17; 32]);
    let (button, _) = food_button(app.world_mut(), principal);
    app.world_mut()
        .entity_mut(button)
        .insert(Interaction::Pressed);
    app.update();
    app.update();
    app.init_resource::<Receipt>()
        .add_systems(Update, customers::update.after(NavigationSet::AfterInstall));
    app.update();
    app.update();
    assert!(
        app.world()
            .resource::<Receipt>()
            .text()
            .contains("SourceChanged"),
        "the live world reads the opened receipt"
    );
    support::put_at_keeping_place(&mut app, NavigationSnapshot::pause_menu());
    app.update();
    app.update();
    assert_eq!(
        app.world().resource::<Receipt>().text(),
        "Reading the household receipt…",
        "the pause menu covers the receipt, so no request stands"
    );
}

#[test]
fn resident_food_receipt_selects_the_exact_household_and_retailer_from_the_county_map() {
    use bevy::ecs::system::RunSystemOnce;
    use bevy::input_focus::InputFocus;
    use bevy::ui::UiSystems;
    let ReadingsFocusFixture {
        mut app,
        window,
        body,
        reading,
        ..
    } = readings_focus_app();
    app.add_systems(
        PostUpdate,
        view::reset_inspector_scroll.before(UiSystems::Layout),
    );
    app.world_mut()
        .entity_mut(reading)
        .insert(UiGlobalTransform::from_translation(Vec2::new(0.0, 518.0)));
    let retailer = open_retailer_with_unfulfilled_food(&mut app);
    send_command(&mut app, ProductionCommand::Map);
    let context = app.world().resource::<ObserverSession>().context();
    let principal = FinalDemandPrincipalId::from_bytes([0x17; 32]);
    let county = app
        .world()
        .resource::<ObserverFrame>()
        .0
        .as_ref()
        .expect("committed test frame")
        .production
        .as_ref()
        .expect("full-visibility production")
        .household_accounts[0]
        .location
        .to_string();
    let county = county
        .strip_prefix("county:")
        .expect("domestic resident account");
    let resident = selection::support::county(county);
    app.world_mut()
        .insert_resource(Selection::of_county(Some(resident)));
    support::close_readings(&mut app);
    support::open_history(&mut app);
    let open = ProductionCommand::ResidentReceipt {
        county: county.to_owned(),
        site_id: retailer.clone(),
        principal,
        context,
    };
    let button = app
        .world_mut()
        .run_system_once(move |mut commands: Commands| {
            let mut row = None;
            commands
                .spawn((Node::default(), TabGroup::new(24)))
                .with_children(|panel| {
                    row = Some(view::button(panel, "Open household receipt", open.clone()));
                });
            row.expect("food map receipt button")
        })
        .expect("spawn the real production control");
    app.update();
    place_live_world_with_lens_picker(&mut app);
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(button, FocusCause::Navigated);
    readings_key(&mut app, window, KeyCode::Enter);
    assert_popover_closed_without_refusal(&app);
    let navigation = app.world().resource::<ProductionNavigation>();
    assert_eq!(
        support::position(&app).workspace(),
        Some(Workspace::Production)
    );
    let selected = app.world().resource::<Selection>();
    assert_eq!(selected.household(), Some(principal));
    assert_eq!(selected.site(), Some(retailer.as_str()));
    assert!(support::position(&app).shows_readings());
    assert!(!support::position(&app).shows_history());
    assert_eq!(navigation.reading_section, ProductionReadingSection::Flow);
    assert_map_receipt_controls(&mut app, window, body);

    send_command(&mut app, ProductionCommand::Map);
    app.world_mut()
        .insert_resource(Selection::of_county(Some(resident)));
    app.world_mut()
        .entity_mut(button)
        .insert(Interaction::Pressed);
    app.update();
    assert_map_receipt_controls(&mut app, window, body);
}

fn assert_map_receipt_controls(app: &mut App, window: Entity, body: Entity) {
    app.update(); // Let the regular focus reveal run on the settled receipt.
    assert_eq!(
        app.world()
            .get::<ScrollPosition>(body)
            .expect("receipt scroll")
            .0,
        Vec2::ZERO,
        "opening the map receipt must leave its leading Back row and heading in view"
    );
    assert_eq!(focused_customer_label(app), "Back to retailer");
    readings_key(app, window, KeyCode::PageDown);
    assert!(
        app.world()
            .get::<ScrollPosition>(body)
            .expect("receipt scroll")
            .0
            .y
            > 0.0
    );
    readings_key(app, window, KeyCode::Backspace);
    assert_eq!(app.world().resource::<Selection>().household(), None);
    assert!(focused_customer_label(app).contains("/ food\n"));
}

fn open_retailer_with_unfulfilled_food(app: &mut App) -> String {
    use babylon_persistence::CompletedHouseholdBalance;
    app.add_systems(
        Update,
        super::customers::rebuild_rows.after(NavigationSet::AfterInstall),
    );
    let context = app.world().resource::<ObserverSession>().context();
    let mut snapshot = crate::production_freight::tests::aid_fixture();
    let row = &mut snapshot.household_accounts[0];
    row.demand_principal_id = "17".repeat(32);
    row.good_id = babylon_persistence::qualification_audit::trade::hex(
        &babylon_persistence::national_economy::commodity_good_id("food").as_bytes(),
    );
    row.completed = Some(CompletedHouseholdBalance {
        population_basis: None,
        period: 1,
        opening_stock: 2,
        received: 0,
        support_granted: 0,
        support_dispatched: 0,
        required: 4,
        consumed: 2,
        unmet: 2,
        closing_stock: 0,
        desired: 4,
        requested: 4,
        admitted: 3,
        fulfilled: 0,
        expired: 3,
    });
    let retailer = row.retailer_site_id.clone();
    let mut materials = row.clone();
    materials.good = "materials".into();
    materials.good_id = "materials".into();
    snapshot.household_accounts.insert(0, materials);
    app.world_mut()
        .resource_mut::<ObserverFrame>()
        .0
        .as_mut()
        .expect("fixture frame")
        .production = Some(snapshot);
    send_command(
        app,
        ProductionCommand::Select {
            site_id: retailer.clone(),
            context,
        },
    );
    send_command(
        app,
        ProductionCommand::Reading(ProductionReadingSection::Flow),
    );
    retailer
}

fn food_button(
    world: &mut World,
    principal: FinalDemandPrincipalId,
) -> (Entity, ProductionCommand) {
    world
        .query::<(Entity, &ProductionButton, &Children)>()
        .iter(world)
        .find_map(|(entity, button, children)| {
            let ProductionCommand::Household {
                principal: customer,
                ..
            } = &button.0
            else {
                return None;
            };
            let food = children
                .iter()
                .filter_map(|child| world.get::<Text>(child))
                .any(|text| text.0.contains("/ food\n"));
            (food && *customer == principal).then_some((entity, button.0.clone()))
        })
        .expect("a zero-purchase household has its own control")
}

/// Check the same accessible button node and its text child exposed by the native UI tree.
fn focused_customer_label(app: &App) -> String {
    use bevy::a11y::AccessibilityNode;
    use bevy::input_focus::InputFocus;
    let world = app.world();
    let focused = world
        .resource::<InputFocus>()
        .get()
        .expect("retailer control focus");
    let node = world
        .get::<AccessibilityNode>(focused)
        .expect("focused AccessKit node");
    assert_eq!(format!("{:?}", node.role()), "Button");
    let visible = world
        .get::<Children>(focused)
        .expect("button content")
        .iter()
        .find_map(|e| world.get::<Text>(e))
        .expect("visible label");
    assert_eq!(node.label(), Some(visible.0.as_str()));
    visible.0.clone()
}
