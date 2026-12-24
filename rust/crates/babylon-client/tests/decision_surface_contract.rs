//! PER-24: the shipped Bevy viewer must enumerate every visible surface and
//! keep administrative exemptions outside every gameplay gate.

mod support;

use babylon_client::classes::ClassesPlugin;
use babylon_client::decision_surface;
use babylon_client::decision_surface::{
    DecisionSurfaceContract, DecisionSurfaceRole, DeclaredSurface, SurfaceAction, SurfaceId,
    SHIPPED_SURFACE_MANIFEST,
};
use babylon_client::kit_surface::KitClientPlugin;
use babylon_client::navigation::{Navigate, NavigationPlugin, Place, ProductionRail};
use babylon_client::observer_audio::ObserverAudioSettings;
use bevy::asset::AssetPlugin;
use bevy::image::ImagePlugin;
use bevy::prelude::*;
use bevy::render::texture::TexturePlugin;
use bevy::time::TimeUpdateStrategy;
use bevy::ui::DeprecatedInteraction;
use bevy::window::ExitCondition;
use std::collections::HashSet;
use std::time::Duration;
use uuid::Uuid;

fn observer_app() -> App {
    use babylon_client::observer::{ObserverSession, SessionPhase};
    use babylon_client::observer_io::ObserverSet;
    use babylon_client::observer_ui::ObserverFrame;
    use babylon_persistence::identity::CampaignId;
    use babylon_persistence::observer_reader::{ObserverEconomySnapshot, ObserverVisibility};

    let campaign = CampaignId::from_uuid(Uuid::nil());
    let mut session = ObserverSession::new(campaign);
    session.foundation_digest = Some("f".repeat(64));
    session.ready(2, Some("b".repeat(64)));
    session.inspect_tick(1);
    assert!(session.installed(&session.context()));
    assert_eq!(session.phase, SessionPhase::Ready);
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        bevy::input::InputPlugin,
        bevy::input_focus::InputDispatchPlugin,
        bevy::input_focus::InputFocusPlugin,
        bevy::input_focus::pointer_focus::PointerFocusPlugin,
        bevy::input_focus::tab_navigation::TabNavigationPlugin,
        AssetPlugin::default(),
        ImagePlugin::default(),
        bevy::text::TextPlugin,
        TexturePlugin,
        WindowPlugin {
            primary_window: None,
            exit_condition: ExitCondition::DontExit,
            ..default()
        },
        bevy::picking::DefaultPickingPlugins,
    ));
    // Mirror app.rs's visual composition and the Bevy focus plugins installed
    // by ObserverFocusPlugin. IO is supplied by an immutable,
    // historical read fixture; audio settings need no device. There is no
    // runtime pipe, credential lookup, gameplay session, or database writer.
    let mut frame = ObserverFrame::default();
    frame.0 = Some(ObserverEconomySnapshot {
        campaign_id: campaign.as_uuid().to_string(),
        resolve_tick: 1,
        foundation_digest: "f".repeat(64),
        nominal_world_hash: Some("c".repeat(64)),
        tick_content_hash: Some("a".repeat(64)),
        envelope_digest: Some("d".repeat(64)),
        visibility: ObserverVisibility::FullObserver,
        counties: vec![
            babylon_persistence::observer_reader::ObserverCountyEconomy {
                county_geoid: "26163".into(),
                annual_avg_estabs_count: None,
                annual_avg_emplvl: None,
                total_annual_wages: None,
                annual_avg_wkly_wage: None,
            },
        ],
        production: Some(production_observation()),
    });
    // The class hypergraph needs what `DefaultPlugins` gives the client: transforms for its
    // layout, and the kit for its labels.
    app.add_plugins(TransformPlugin)
        .add_plugins(KitClientPlugin::default())
        .add_plugins(babylon_client::visual_assets::VisualAssetsPlugin)
        // The plugins below send intents; the reducer applies them.
        .add_plugins(NavigationPlugin)
        .add_plugins(babylon_client::map::MapPlugin)
        .add_plugins(babylon_client::observer_ui::ObserverShellPlugin)
        .add_plugins(babylon_client::observer_map3d::ObserverMap3dPlugin)
        .add_plugins(babylon_client::production::ProductionPlugin)
        .add_plugins(ClassesPlugin)
        .add_plugins(babylon_client::campaign_browser::CampaignBrowserPlugin)
        .add_plugins(babylon_client::observer_history::ObserverHistoryPlugin)
        .add_plugins(babylon_client::organizer::OrganizerPlugin)
        .add_plugins(babylon_client::ui::dossier_card::DossierCardPlugin)
        .add_plugins(babylon_client::wiki::page::WikiPlugin)
        .add_plugins(babylon_client::session_log::SessionLogPlugin)
        .init_resource::<ObserverAudioSettings>()
        .init_resource::<UiScale>()
        .insert_resource(session)
        .insert_resource(babylon_client::ui::dossier_card::DossierCampaignId(
            campaign,
        ))
        .insert_resource(frame)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO))
        .configure_sets(
            Update,
            (
                ObserverSet::Input,
                ObserverSet::Receive,
                ObserverSet::Install,
                ObserverSet::Paint,
            )
                .chain(),
        );
    app.finish();
    app.update();
    support::open_the_live_world(&mut app);
    // World now waits for an explicit cohort choice before drawing shipments
    // or production. Exercise that same command in the shipped composition.
    let context = app.world().resource::<ObserverSession>().context();
    app.world_mut()
        .write_message(babylon_client::production::ProductionCommand::Select {
            site_id: "source".into(),
            context,
        });
    app.update();
    // History is a rail of the production view the selection opened.
    app.world_mut()
        .write_message(Navigate::Show(Place::Production(ProductionRail::History)));
    app.update(); // Exercise committed event buttons without requesting history.
    app
}

/// The scene's composition: the headless base, `install_scene`, one step and three updates.
fn small_world_app() -> App {
    use babylon_client::small_world;
    use babylon_client::small_world::SceneCommand;

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        ImagePlugin::default(),
        bevy::text::TextPlugin,
        TexturePlugin,
        bevy::picking::PickingPlugin,
    ))
    .init_asset::<Mesh>()
    .init_asset::<StandardMaterial>()
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        10,
    )));
    small_world::install_scene(&mut app, None).expect("the scene installs on the headless base");
    app.finish();
    app.cleanup();
    app.world_mut().write_message(SceneCommand::Step);
    for _ in 0..3 {
        app.update();
    }
    app
}

/// The card table's composition: the headless base with a window's inputs, and its first turn,
/// with a card held.
fn card_table_app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        TransformPlugin,
        bevy::input::InputPlugin,
        bevy::input_focus::InputDispatchPlugin,
        bevy::input_focus::InputFocusPlugin,
        bevy::input_focus::pointer_focus::PointerFocusPlugin,
        bevy::input_focus::tab_navigation::TabNavigationPlugin,
        AssetPlugin::default(),
        ImagePlugin::default(),
        bevy::text::TextPlugin,
        TexturePlugin,
        WindowPlugin {
            exit_condition: ExitCondition::DontExit,
            ..default()
        },
        bevy::picking::DefaultPickingPlugins,
    ))
    .init_asset::<Mesh>()
    .init_asset::<StandardMaterial>()
    .init_resource::<UiScale>()
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        250,
    )));
    babylon_client::card_table::install(&mut app, Some("surfaces".to_owned()));
    app.finish();
    app.cleanup();
    for _ in 0..40 {
        app.update();
    }
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Digit1);
    for _ in 0..3 {
        app.update();
    }
    app
}

fn surface_site(id: &str) -> babylon_persistence::production_observation::ProductionSite {
    use babylon_persistence::production_observation::ProductionSite;
    ProductionSite {
        id: id.into(),
        location: "county:26163"
            .parse()
            .expect("the authored literal parses as the declared type"),
        function: "manufacturing".into(),
        name: format!("Surface fixture {id}"),
        industry_code: Some("331".into()),
        observed_employment: None,
        inventory: Vec::new(),
        roles: vec![babylon_persistence::production_observation::ProductionSiteRole::Production],
        sector_code: Some("31-33".into()),
        processes: vec![
            babylon_persistence::production_observation::ProductionProcess {
                id: "fixture-process".into(),
                name: "Fixture process".into(),
                output_good_id: "a".repeat(64),
                output_unit_id: "b".repeat(64),
                output_good: "sheet".into(),
                output_unit: "kg".into(),
                output_per_batch: 1,
                available_batches: 10,
                planned_batches: Some(10),
                produced_batches: Some(10),
                inputs: Vec::new(),
                labor: Vec::new(),
            },
        ],
    }
}

fn production_observation() -> babylon_persistence::production_observation::ProductionSnapshot {
    use babylon_persistence::production_observation::{
        ProductionEvent, ProductionFreight, ProductionRoute, ProductionSnapshot,
    };

    ProductionSnapshot {
        physical_routes: vec![
            babylon_persistence::production_observation::PhysicalRouteDefinition {
                id: "route".into(),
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
        physical_edges: Vec::new(),
        content_authority_sha256: "a".repeat(64),
        road_source: None,
        merchant_handling_accounts: Vec::new(),
        final_demand_accounts: Vec::new(),
        freight_capacity_accounts: Vec::new(),
        freight_order_definitions: Vec::new(),
        material_balance: None,
        labor_accounts: Vec::new(),
        staffing_accounts: Vec::new(),
        scenario_label: "Read-only surface fixture".into(),
        duration: babylon_kernel::clock::CampaignDuration::Finite { final_period: 16 },
        sites: vec![surface_site("source"), surface_site("destination")],
        routes: vec![ProductionRoute {
            physical_route_id: "route".into(),
            grams_per_unit: 1000,
            id: "route".into(),
            supplier_site_id: "source".into(),
            buyer_site_id: "destination".into(),
            good_id: "a".repeat(64),
            unit_id: "b".repeat(64),
            good: "sheet".into(),
            unit: "kg".into(),
            ordered: 10,
            shipped: 10,
            delivered: 0,
            lost: 0,
            realized: 0,
            backlog: 0,
        }],
        freight: vec![ProductionFreight {
            current_stage_index: 0,
            grams_per_unit: 1000,
            mass_grams: 1000,
            id: "lot".into(),
            route_id: "route".into(),
            source_site_id: "source".into(),
            destination_site_id: "destination".into(),
            good_id: "a".repeat(64),
            unit_id: "b".repeat(64),
            good: "sheet".into(),
            unit: "kg".into(),
            quantity: 10,
            dispatch_period: 1,
            arrival_period: 2,
        }],
        events: vec![ProductionEvent {
            id: "dispatch".into(),
            period: 1,
            subject_site_ids: vec!["source".into(), "destination".into()],
            kind: "dispatch".into(),
            description: "Surface fixture dispatch".into(),
            receipt_digest: "e".repeat(64),
            delivery_evidence: None,
        }],
        observed_contexts: Vec::new(),
        national_observed_contexts: Vec::new(),
        process_attributions: Vec::new(),
        workplace_causes: Vec::new(),
        provenance: vec!["Designed read-only test fixture".into()],
    }
}

#[test]
fn manifest_is_unique_exhaustive_and_valid() {
    let ids: HashSet<_> = SHIPPED_SURFACE_MANIFEST
        .iter()
        .map(|contract| contract.id)
        .collect();

    assert_eq!(
        ids.len(),
        SHIPPED_SURFACE_MANIFEST.len(),
        "a shipped surface may have exactly one authoritative contract"
    );
    assert_eq!(
        ids,
        SurfaceId::ALL.into_iter().collect(),
        "every shipped surface id must have one manifest row"
    );

    for contract in SHIPPED_SURFACE_MANIFEST {
        contract
            .validate()
            .unwrap_or_else(|error| panic!("{} has an invalid contract: {error}", contract.id));
        assert_eq!(
            decision_surface::contract_for(contract.id),
            contract,
            "manifest lookup must resolve the authoritative row"
        );
    }
}

#[test]
fn gameplay_contract_requires_every_decision_field() {
    const PRESENT: &[&str] = &["declared"];
    const ACTIONS: &[SurfaceAction] = &[SurfaceAction::available("declared")];
    let complete = DecisionSurfaceContract {
        id: SurfaceId::ObserverShell,
        role: DecisionSurfaceRole::Gameplay,
        decision_question: Some("What should I do here next period?"),
        visible_signals: PRESENT,
        visible_uncertainty: PRESENT,
        fog_requirements: PRESENT,
        actions: ACTIONS,
        expected_receipts: PRESENT,
        archive_subjects: PRESENT,
        admin_debug_exempt: false,
    };
    assert!(complete.validate().is_ok());
    assert!(complete.satisfies_gameplay_gate());

    let omissions = [
        DecisionSurfaceContract {
            decision_question: None,
            ..complete
        },
        DecisionSurfaceContract {
            visible_signals: &[],
            ..complete
        },
        DecisionSurfaceContract {
            visible_uncertainty: &[],
            ..complete
        },
        DecisionSurfaceContract {
            fog_requirements: &[],
            ..complete
        },
        DecisionSurfaceContract {
            actions: &[],
            ..complete
        },
        DecisionSurfaceContract {
            expected_receipts: &[],
            ..complete
        },
        DecisionSurfaceContract {
            archive_subjects: &[],
            ..complete
        },
    ];

    for omitted in omissions {
        assert!(omitted.validate().is_err());
        assert!(!omitted.satisfies_gameplay_gate());
    }
}

#[test]
fn gameplay_contract_rejects_blank_entries_in_every_required_list() {
    const PRESENT: &[&str] = &["declared"];
    const ACTIONS: &[SurfaceAction] = &[SurfaceAction::available("declared")];
    const CONTAINS_BLANK: &[&str] = &["declared", " \t\n"];
    const CONTAINS_BLANK_ACTION: &[SurfaceAction] = &[
        SurfaceAction::available("declared"),
        SurfaceAction::available(" \t\n"),
    ];
    let complete = DecisionSurfaceContract {
        id: SurfaceId::ObserverShell,
        role: DecisionSurfaceRole::Gameplay,
        decision_question: Some("What should I do here next period?"),
        visible_signals: PRESENT,
        visible_uncertainty: PRESENT,
        fog_requirements: PRESENT,
        actions: ACTIONS,
        expected_receipts: PRESENT,
        archive_subjects: PRESENT,
        admin_debug_exempt: false,
    };

    let blank_entries = [
        DecisionSurfaceContract {
            visible_signals: CONTAINS_BLANK,
            ..complete
        },
        DecisionSurfaceContract {
            visible_uncertainty: CONTAINS_BLANK,
            ..complete
        },
        DecisionSurfaceContract {
            fog_requirements: CONTAINS_BLANK,
            ..complete
        },
        DecisionSurfaceContract {
            actions: CONTAINS_BLANK_ACTION,
            ..complete
        },
        DecisionSurfaceContract {
            expected_receipts: CONTAINS_BLANK,
            ..complete
        },
        DecisionSurfaceContract {
            archive_subjects: CONTAINS_BLANK,
            ..complete
        },
    ];

    for contract in blank_entries {
        assert!(contract.validate().is_err());
        assert!(!contract.satisfies_gameplay_gate());
    }
}

#[test]
fn admin_exemptions_never_satisfy_gameplay_gates() {
    const PRESENT: &[&str] = &["declared"];
    const ACTIONS: &[SurfaceAction] = &[SurfaceAction::available("declared")];
    let exempt_gameplay = DecisionSurfaceContract {
        id: SurfaceId::ObserverShell,
        role: DecisionSurfaceRole::Gameplay,
        decision_question: Some("Looks complete, but is exempt"),
        visible_signals: PRESENT,
        visible_uncertainty: PRESENT,
        fog_requirements: PRESENT,
        actions: ACTIONS,
        expected_receipts: PRESENT,
        archive_subjects: PRESENT,
        admin_debug_exempt: true,
    };
    assert!(exempt_gameplay.validate().is_err());
    assert!(!exempt_gameplay.satisfies_gameplay_gate());

    let disguised_admin = DecisionSurfaceContract {
        id: SurfaceId::ObserverShell,
        role: DecisionSurfaceRole::AdminDebug,
        decision_question: Some("Looks complete, but is administrative"),
        visible_signals: PRESENT,
        visible_uncertainty: PRESENT,
        fog_requirements: PRESENT,
        actions: ACTIONS,
        expected_receipts: PRESENT,
        archive_subjects: PRESENT,
        admin_debug_exempt: true,
    };

    assert!(disguised_admin.validate().is_ok());
    assert!(!disguised_admin.satisfies_gameplay_gate());
    for contract in SHIPPED_SURFACE_MANIFEST {
        if contract.admin_debug_exempt {
            assert!(!contract.satisfies_gameplay_gate(), "{}", contract.id);
        }
    }
}

#[test]
fn every_shipped_visual_entity_declares_a_manifest_surface() {
    let mut observer = observer_app();
    let observer_ids = visual_surface_ids(observer.world_mut());
    let observer_surfaces = HashSet::from([
        SurfaceId::TitleLockup,
        SurfaceId::CountyDossier,
        SurfaceId::ObserverShell,
        SurfaceId::ObserverProduction,
        SurfaceId::OrganizerWorkspace,
        SurfaceId::ArchiveWiki,
        SurfaceId::ClassHypergraph,
    ]);
    assert_eq!(observer_ids, observer_surfaces);

    // The scene of the small test economy is the sixth surface: its composition has no
    // observer in it, so it is built beside the observer's and judged by the same rule.
    let mut scene = small_world_app();
    let scene_ids = visual_surface_ids(scene.world_mut());
    assert_eq!(scene_ids, HashSet::from([SurfaceId::SmallWorld]));
    // The card table lies over the plate where the people stand, and shows no other part of
    // the campaign.
    let mut table = card_table_app();
    let table_ids = visual_surface_ids(table.world_mut());
    assert_eq!(
        table_ids,
        HashSet::from([SurfaceId::CardTable, SurfaceId::ClassHypergraph])
    );
    assert_eq!(
        observer_ids
            .union(&scene_ids)
            .copied()
            .chain(table_ids)
            .collect::<HashSet<_>>(),
        SurfaceId::ALL.into_iter().collect()
    );

    let world = observer.world_mut();
    let mesh_surfaces: HashSet<_> = world
        .query_filtered::<&DeclaredSurface, With<Mesh3d>>()
        .iter(world)
        .map(|surface| surface.id)
        .collect();
    assert_eq!(
        mesh_surfaces,
        HashSet::from([
            SurfaceId::ObserverShell,
            SurfaceId::ObserverProduction,
            SurfaceId::ClassHypergraph,
        ]),
        "the observer fixture must instantiate geographic and production meshes, and the sheet of the Classes plate"
    );
    assert!(
        world
            .query::<&Text>()
            .iter(world)
            .any(|text| { text.0.contains("Surface fixture dispatch") }),
        "the history fixture must instantiate a committed-event button"
    );
}

fn visual_surface_ids(world: &mut World) -> HashSet<SurfaceId> {
    let declared_ids: HashSet<_> = world
        .query::<&DeclaredSurface>()
        .iter(world)
        .map(|declared| declared.id)
        .collect();
    let mut text_query = world.query::<(Entity, &Text, Option<&DeclaredSurface>)>();
    for (entity, _, declared) in text_query.iter(world) {
        let declared = declared.unwrap_or_else(|| {
            panic!("shipped Text entity {entity:?} has no DecisionSurfaceContract declaration")
        });
        assert!(decision_surface::contract_for(declared.id)
            .validate()
            .is_ok());
    }

    let mut image_query = world.query::<(Entity, &ImageNode, Option<&DeclaredSurface>)>();
    for (entity, _, declared) in image_query.iter(world) {
        let declared = declared.unwrap_or_else(|| {
            panic!("shipped ImageNode entity {entity:?} has no DecisionSurfaceContract declaration")
        });
        assert!(decision_surface::contract_for(declared.id)
            .validate()
            .is_ok());
    }

    let mut map_query = world.query::<(Entity, &Mesh2d, Option<&DeclaredSurface>)>();
    for (entity, _, declared) in map_query.iter(world) {
        let declared = declared.unwrap_or_else(|| {
            panic!(
                "shipped county-map entity {entity:?} has no DecisionSurfaceContract declaration"
            )
        });
        assert_eq!(declared.id, SurfaceId::ObserverShell);
    }

    let mut mesh_query = world.query::<(Entity, &Mesh3d, Option<&DeclaredSurface>)>();
    for (entity, _, declared) in mesh_query.iter(world) {
        let declared = declared.unwrap_or_else(|| {
            panic!("shipped Mesh3d entity {entity:?} has no DecisionSurfaceContract declaration")
        });
        assert!(decision_surface::contract_for(declared.id)
            .validate()
            .is_ok());
    }
    declared_ids
}

#[test]
fn observer_surfaces_do_not_inherit_the_bounded_organizer_action_contract() {
    assert!(
        SHIPPED_SURFACE_MANIFEST
            .iter()
            .filter(|contract| contract.id != SurfaceId::OrganizerWorkspace)
            .all(|contract| !contract.satisfies_gameplay_gate()),
        "observer surfaces must remain distinct from the bounded organizer campaign"
    );
}

/// ADR249 R9, pinned as executable contract: the county dossier card is the
/// first Gameplay-role row — structurally complete, not exempt — but its
/// only action, Investigate, is declared visibly unavailable, so the row
/// validates yet stays outside every gameplay gate until Gate 5 flips one
/// action to `Available`. The sealed reason is the exact R6 placeholder
/// sentence the rendered card seals with.
#[test]
fn county_dossier_is_gameplay_role_but_gate_ineligible_until_an_action_opens() {
    use babylon_client::decision_surface::ActionAvailability;

    const OPEN: &[SurfaceAction] = &[SurfaceAction::available("investigate")];

    let contract = decision_surface::contract_for(SurfaceId::CountyDossier);
    assert_eq!(contract.role, DecisionSurfaceRole::Gameplay);
    assert!(!contract.admin_debug_exempt);
    assert!(contract.validate().is_ok());
    assert!(
        !contract.satisfies_gameplay_gate(),
        "every action sealed means no player agency: the row must not satisfy the gate"
    );

    let opened = DecisionSurfaceContract {
        actions: OPEN,
        ..*contract
    };
    assert!(
        opened.satisfies_gameplay_gate(),
        "flipping one action to Available is exactly the Gate 5 change"
    );

    let [investigate] = contract.actions else {
        panic!("the dossier row declares exactly one action");
    };
    assert_eq!(investigate.name(), "investigate");
    match investigate.availability() {
        ActionAvailability::Unavailable(reason) => assert_eq!(
            reason,
            babylon_client::ui::dossier_compose::INVESTIGATE_UNAVAILABLE_REASON,
            "the manifest seal and the card's R6 placeholder seal are one sentence"
        ),
        ActionAvailability::Available => {
            panic!("investigate must be visibly unavailable until Gate 5")
        }
    }
}

#[test]
fn observer_view_does_not_expose_unauthenticated_aid_as_visible_choices() {
    let mut app = observer_app();
    let world = app.world_mut();
    let parents = world
        .query::<(&Text, &ChildOf)>()
        .iter(world)
        .filter(|(text, _)| {
            matches!(
                text.0.lines().last(),
                Some("Organize local aid" | "Organize remote solidarity")
            )
        })
        .filter_map(|(_, parent)| {
            let mut above = Some(parent.parent());
            while let Some(entity) = above {
                if world.get::<DeprecatedInteraction>(entity).is_some() {
                    return above;
                }
                above = world.get::<ChildOf>(entity).map(ChildOf::parent);
            }
            None
        })
        .collect::<Vec<_>>();
    assert_eq!(parents.len(), 2);
    for parent in parents {
        let mut ancestor = Some(parent);
        let mut hidden = false;
        while let Some(entity) = ancestor {
            if world
                .get::<Node>(entity)
                .is_some_and(|node| node.display == Display::None)
            {
                hidden = true;
                break;
            }
            ancestor = world.get::<ChildOf>(entity).map(ChildOf::parent);
        }
        assert!(
            hidden,
            "the observer fixture must not expose an unauthenticated aid choice"
        );
        assert_eq!(
            world
                .get::<DeclaredSurface>(parent)
                .expect("the fixture world holds the addressed component")
                .id,
            SurfaceId::OrganizerWorkspace
        );
    }
}
