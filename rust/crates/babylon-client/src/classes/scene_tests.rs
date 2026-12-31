//! Contracts of the scene of the class hypergraph: its pure parts, and a headless run.

use std::collections::BTreeSet;
use std::time::Duration;

use babylon_interface::kit::missing_state::MissingState;
use babylon_interface::theme::{ColorToken, ThemedBackground};
use babylon_persistence::observer_reader::{ClassRelation, ObserverEconomyError};
use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;

use super::{
    ArrowHead, ClassSceneModel, ClassesCamera, ClassesOrbit, EdgeHub, EdgeRod, FlowArrow, Framing,
    GraphRoot, NodeBall, ProductionMark, EMPTY_EXTENT, FIELD_OF_VIEW, FIT_MARGIN,
    PRODUCTION_RADIUS,
};
use crate::class_graph::read::support as reading;
use crate::class_graph::read::{
    Access, Answer, ClassGraph, ClassGraphKey, ClassGraphRefusal, Source,
};
use crate::class_layout::{LayoutPhase, LayoutPositions, LayoutProgress, LayoutSettings, NodeKind};
use crate::classes::labels::{ClassesOverlay, NodeLabel, SceneNote};
use crate::classes::living::{FlowParticle, TendrilSegment, WebThread};
use crate::classes::mapping::fixture;
use crate::classes::mapping::ClassScene;
use crate::classes::mapping::{FlowKind, FlowMedium};
use crate::classes::scene;
use crate::classes::visuals::{self, FlowScale, HOURS_RADIUS as FLOW_RADIUS, MONEY_RADIUS};
use crate::classes::{support, ClassesScene};
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::navigation::{
    support as navigation, ClassesPlate, ClassesRail, Navigate, NavigationSnapshot as At,
    Perspective, Place,
};
use crate::observer_map3d::CLASSES_LAYER;
use crate::observer_theme as theme;

#[expect(
    clippy::unnecessary_wraps,
    reason = "the function stands in for the read, which can refuse"
)]
fn wayne(_: Access, key: &ClassGraphKey) -> Answer {
    Ok(match key.turn.context.perspective {
        Perspective::FullObserver => ClassGraph::Full(Box::new(fixture::wayne_graph())).into(),
        Perspective::PlayerKnowledge => ClassGraph::Public(fixture::wayne_public()).into(),
    })
}

/// A graph whose first class grows with the period, so each period draws another scene.
#[expect(
    clippy::unnecessary_wraps,
    reason = "the function stands in for the read, which can refuse"
)]
fn growing(_: Access, key: &ClassGraphKey) -> Answer {
    let mut graph = fixture::wayne_graph();
    graph.classes[0].persons += key.turn.context.tick;
    Ok(ClassGraph::Full(Box::new(graph)).into())
}

fn not_captured(_: Access, _: &ClassGraphKey) -> Answer {
    Err(ObserverEconomyError::ClassHypergraphNotCaptured)
}

fn not_kept(_: Access, _: &ClassGraphKey) -> Answer {
    Err(ObserverEconomyError::ClassHypergraphPeriodNotKept)
}

/// The workspace in the full view at period 1, with the answer of `source` drawn.
fn app_reading(source: Source) -> App {
    let mut app = support::app();
    reading::read_with(&mut app, source);
    reading::observe(&mut app, 1);
    app.update();
    navigation::put_at(&mut app, At::in_game_at(Place::CLASSES));
    support::turn_to_the_body(&mut app);
    draw(&mut app);
    app
}

/// Runs frames until the read answered and the scene, the layout and the overlay took it.
fn draw(app: &mut App) {
    reading::settle(app);
    for _ in 0..3 {
        app.update();
    }
}

fn count<C: Component>(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query::<&C>().iter(world).count()
}

fn entities<C: Component>(app: &mut App) -> BTreeSet<Entity> {
    let world = app.world_mut();
    world
        .query_filtered::<Entity, With<C>>()
        .iter(world)
        .collect()
}

fn visibility_of<C: Component>(app: &mut App) -> Visibility {
    let world = app.world_mut();
    *world
        .query_filtered::<&Visibility, With<C>>()
        .single(world)
        .expect("one entity")
}

fn texts(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.clone())
        .collect()
}

/// Every word a label can show: what it shows at a glance and what it shows pinned.
fn label_words(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    world
        .query::<&NodeLabel>()
        .iter(world)
        .flat_map(|label| [label.glance.clone(), label.full.clone()])
        .collect()
}

fn note_text(app: &mut App) -> String {
    let world = app.world_mut();
    let lines = world
        .query_filtered::<&Children, With<SceneNote>>()
        .single(world)
        .expect("one note of the scene");
    lines
        .iter()
        .filter_map(|line| world.get::<Text>(line))
        .map(|text| text.0.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn camera_active(app: &mut App) -> bool {
    let world = app.world_mut();
    world
        .query_filtered::<&Camera, With<ClassesCamera>>()
        .single(world)
        .expect("one camera of the class hypergraph")
        .is_active
}

#[test]
fn a_reading_spawns_one_sphere_for_each_node_and_one_hub_for_each_hyperedge() {
    let mut app = app_reading(wayne);
    assert_eq!(count::<NodeBall>(&mut app), 11);
    assert_eq!(count::<EdgeHub>(&mut app), 4);
    // One rod for each member: 4 + 3 + 3 + 2.
    assert_eq!(count::<EdgeRod>(&mut app), 12);

    let world = app.world_mut();
    let kinds = |world: &mut World, kind| {
        world
            .query::<&NodeBall>()
            .iter(world)
            .filter(|ball| ball.kind == kind)
            .count()
    };
    // The fixture's public revenue has no household, so it has no sphere.
    assert_eq!(kinds(world, NodeKind::Class), 5);
    assert_eq!(kinds(world, NodeKind::WorkforceGroup), 3);
    assert_eq!(kinds(world, NodeKind::Owner), 2);
    assert_eq!(kinds(world, NodeKind::OtherOwners), 1);
}

#[test]
fn every_drawn_part_is_on_the_scene_layer_under_the_scene_root_and_declares_the_surface() {
    let mut app = app_reading(wayne);
    let world = app.world_mut();
    let scene = world
        .query_filtered::<Entity, With<ClassesScene>>()
        .single(world)
        .expect("one scene root");
    let (graph, parent) = world
        .query_filtered::<(Entity, &ChildOf), With<GraphRoot>>()
        .single(world)
        .expect("one graph root");
    assert_eq!(parent.parent(), scene);

    let mut drawn = world.query::<(
        &Mesh3d,
        &RenderLayers,
        &DeclaredSurface,
        &ChildOf,
        (Has<NodeBall>, Has<EdgeHub>, Has<EdgeRod>),
        (Has<FlowArrow>, Has<ProductionMark>),
        (Has<FlowParticle>, Has<WebThread>, Has<TendrilSegment>),
    )>();
    let mut cores = 0;
    let mut meshes = 0;
    for (_, layers, declared, parent, (ball, hub, rod), (arrow, mark), (bead, web, tendril)) in
        drawn.iter(world)
    {
        meshes += 1;
        assert_eq!(*layers, RenderLayers::layer(CLASSES_LAYER));
        assert_eq!(declared.id, SurfaceId::ClassHypergraph);
        if ball || hub || rod || arrow || mark || bead || web || tendril {
            assert_eq!(parent.parent(), graph);
        } else {
            cores += 1;
        }
    }
    // The sheet hangs behind the graph. An organ, a class or a workforce group, is a wash
    // with a core and a contour inside it; an owner's coin carries its contour. Seven flows draw a shaft and a head each, and
    // they meet at one mark of production. Particles run along the flows, and each class
    // spins its web; the fixture carries no imperial rent, so no tendril.
    let mapped = ClassScene::of(&fixture::wayne_graph());
    let scale = FlowScale::of(&mapped.flows);
    let particles: u32 = mapped
        .flows
        .iter()
        .map(|flow| visuals::particle_count(scale.share(flow.amount)))
        .sum();
    let webs = visuals::class_webs(&mapped).len();
    assert_eq!(cores, 1 + (5 + 3) * 3 + 3);
    assert_eq!(
        meshes,
        11 + 4 + 12 + cores + 7 * 2 + 1 + particles as usize + webs
    );

    let mut lights = world.query::<(&DirectionalLight, &RenderLayers, &ChildOf)>();
    assert_eq!(lights.iter(world).count(), 2);
    for (_, layers, parent) in lights.iter(world) {
        assert_eq!(*layers, RenderLayers::layer(CLASSES_LAYER));
        assert_eq!(parent.parent(), scene);
    }
}

#[test]
fn each_part_follows_the_position_the_layout_gives_it() {
    let mut app = app_reading(wayne);
    for _ in 0..5 {
        app.update();
    }
    let positions = app.world().resource::<LayoutPositions>().clone();
    assert_eq!(positions.nodes.len(), 11);
    assert_eq!(positions.hubs.len(), 4);
    let world = app.world_mut();
    for (ball, transform, shown) in world
        .query::<(&NodeBall, &Transform, &Visibility)>()
        .iter(world)
    {
        assert_eq!(transform.translation, positions.nodes[&ball.id], "{ball:?}");
        assert_eq!(transform.scale, Vec3::splat(positions.radii[&ball.id]));
        assert_eq!(*shown, Visibility::Inherited);
    }
    for (hub, transform, shown) in world
        .query::<(&EdgeHub, &Transform, &Visibility)>()
        .iter(world)
    {
        assert_eq!(transform.translation, positions.hubs[&hub.id], "{hub:?}");
        assert_eq!(*shown, Visibility::Inherited);
    }
    for (rod, transform) in world.query::<(&EdgeRod, &Transform)>().iter(world) {
        let (hub, member) = (positions.hubs[&rod.edge], positions.nodes[&rod.node]);
        assert!((transform.translation - (hub + member) * 0.5).length() < 1e-4);
        assert!((transform.scale.y - hub.distance(member)).abs() < 1e-4);
        assert_eq!(transform.scale.x.to_bits(), rod.radius.to_bits());
    }
}

#[test]
fn a_rod_is_thicker_where_the_member_shares_more_households() {
    let mut app = app_reading(wayne);
    let world = app.world_mut();
    let radius = |world: &mut World, edge: &str, node: &str| {
        world
            .query::<&EdgeRod>()
            .iter(world)
            .find(|rod| rod.edge == edge && rod.node == node)
            .unwrap_or_else(|| panic!("no rod {edge} -> {node}"))
            .radius
    };
    let making = "works:manufacturing:in-county";
    let proletariat = radius(world, making, "class:proletariat");
    let aristocracy = radius(world, making, "class:labour-aristocracy");
    let reserve = radius(world, making, "class:labour-reserve");
    assert!(proletariat > aristocracy && aristocracy > reserve);
    // The heaviest membership of the scene takes the greatest radius.
    let anchor = radius(world, making, "workforce:manufacturing:in-county");
    assert_eq!(anchor.to_bits(), super::ROD_RADIUS.1.to_bits());
}

#[test]
fn leaving_the_workspace_hides_the_parts_and_keeps_them_spawned() {
    let mut app = app_reading(wayne);
    assert_eq!(
        visibility_of::<ClassesScene>(&mut app),
        Visibility::Inherited
    );
    assert_eq!(visibility_of::<GraphRoot>(&mut app), Visibility::Inherited);
    let parts = entities::<NodeBall>(&mut app);

    navigation::show(&mut app, Place::MAP);
    app.update();
    app.update();
    assert_eq!(visibility_of::<ClassesScene>(&mut app), Visibility::Hidden);
    assert_eq!(
        entities::<NodeBall>(&mut app),
        parts,
        "the parts stay spawned"
    );
    assert_eq!(count::<EdgeHub>(&mut app), 4);

    // The rail of the workspace keeps the scene.
    navigation::show(&mut app, Place::Classes(ClassesRail::History));
    support::turn_to_the_body(&mut app);
    draw(&mut app);
    assert_eq!(
        visibility_of::<ClassesScene>(&mut app),
        Visibility::Inherited
    );
    assert_eq!(visibility_of::<GraphRoot>(&mut app), Visibility::Inherited);
    assert_eq!(entities::<NodeBall>(&mut app), parts);
}

#[test]
fn an_equal_reading_is_not_laid_out_again_and_another_reading_is() {
    let mut app = app_reading(wayne);
    for _ in 0..4 {
        app.update();
    }
    let parts = entities::<NodeBall>(&mut app);
    let steps = app.world().resource::<LayoutProgress>().steps;
    assert!(steps > 0);
    assert_eq!(app.world().resource::<ClassSceneModel>().revision(), 1);

    // The next period holds an equal graph: the parts and the layout stay.
    reading::observe(&mut app, 2);
    draw(&mut app);
    assert_eq!(entities::<NodeBall>(&mut app), parts);
    assert!(app.world().resource::<LayoutProgress>().steps >= steps);
    assert_eq!(app.world().resource::<ClassSceneModel>().revision(), 1);

    // A graph with another amount is drawn anew.
    reading::read_with(&mut app, growing);
    reading::observe(&mut app, 3);
    draw(&mut app);
    assert_eq!(app.world().resource::<ClassSceneModel>().revision(), 2);
    let redrawn = entities::<NodeBall>(&mut app);
    assert_eq!(redrawn.len(), 11);
    assert!(redrawn.is_disjoint(&parts));
}

#[test]
fn the_layout_comes_to_rest_under_the_scene() {
    let mut app = app_reading(wayne);
    let settings = *app.world().resource::<LayoutSettings>();
    assert_eq!(
        settings.steps_per_frame,
        scene::SETTLE_STEPS_PER_FRAME,
        "the scene settles slowly enough to watch"
    );
    let frames = settings.settle_step_limit / settings.steps_per_frame;
    assert!(frames <= 500, "the settle ends within {frames} frames");
    let mut settling = 0;
    for _ in 0..frames {
        app.update();
        if app.world().resource::<LayoutProgress>().is_settled() {
            break;
        }
        settling += 1;
    }
    assert!(
        settling >= 90,
        "the settle of this small graph shows for a second and a half at sixty frames a \
         second: {settling} frames"
    );
    let progress = *app.world().resource::<LayoutProgress>();
    assert_eq!(progress.phase, LayoutPhase::Settled, "{progress:?}");
}

/// A crowded county: every function in and outside the county, each worked by three classes,
/// and a dozen named owners held by two.
#[expect(
    clippy::unnecessary_wraps,
    reason = "the function stands in for the read, which can refuse"
)]
fn crowded(_: Access, _: &ClassGraphKey) -> Answer {
    use babylon_kernel::economic_identity::EconomicFunction;
    use babylon_persistence::observer_reader::{
        ClassLink, ClassLinkTarget, OwnerNode, WorkforceGroup, WorkforceGroupKey,
        WorkplacePlacement,
    };
    let mut graph = fixture::wayne_graph();
    graph.workforces.clear();
    graph
        .links
        .retain(|link| !matches!(link.target, ClassLinkTarget::Workforce(_)));
    let functions = [
        "business_services",
        "capital_goods",
        "construction_housing",
        "consumer_goods",
        "distribution_transport",
        "energy_utilities",
        "extraction",
        "food",
        "household_services",
        "leisure_hospitality",
        "manufacturing",
        "public_provisioning",
    ];
    let mut weight = 1_000_u64;
    for function in functions {
        for placement in [
            WorkplacePlacement::InCounty,
            WorkplacePlacement::OutsideCounty,
        ] {
            let key = WorkforceGroupKey {
                function: EconomicFunction::from_source_key(function),
                placement,
            };
            weight = weight * 7 % 9_973 + 500;
            graph.workforces.push(WorkforceGroup {
                key,
                workplaces: 3,
                households: weight,
                employed: weight * 2,
                left_out: 0,
                hours: 0,
                wages_micros: 0,
            });
            for (class, share) in [
                (ClassRelation::Proletariat, 6),
                (ClassRelation::LabourAristocracy, 3),
                (ClassRelation::LabourReserve, 1),
            ] {
                graph.links.push(ClassLink {
                    class,
                    target: ClassLinkTarget::Workforce(key),
                    households: weight * share / 10 + 1,
                });
            }
        }
    }
    for index in 0..12_u64 {
        let company = format!("company-{index}");
        graph.owners.push(OwnerNode {
            company: company.clone(),
            label: None,
            households: 100 + index,
            distributions_micros: (index + 1) * 300_000_000_000,
        });
        for class in [ClassRelation::Ownership, ClassRelation::LabourAristocracy] {
            graph.links.push(ClassLink {
                class,
                target: ClassLinkTarget::Owner(company.clone()),
                households: 50 + index,
            });
        }
    }
    Ok(ClassGraph::Full(Box::new(graph)).into())
}

#[test]
fn the_settled_layout_holds_its_nodes_apart() {
    let mut app = app_reading(crowded);
    for _ in 0..600 {
        app.update();
        if app.world().resource::<LayoutProgress>().is_settled() {
            break;
        }
    }
    let progress = *app.world().resource::<LayoutProgress>();
    assert_eq!(progress.phase, LayoutPhase::Settled, "{progress:?}");
    let positions = app.world().resource::<LayoutPositions>().clone();
    let nodes: Vec<(&String, Vec3, f32)> = positions
        .nodes
        .iter()
        .map(|(id, centre)| (id, *centre, positions.radii[id]))
        .collect();
    let mut tightest = f32::MAX;
    for (index, (_, at, ra)) in nodes.iter().enumerate() {
        for (_, bt, rb) in &nodes[index + 1..] {
            let gap = at.distance(*bt) - ra - rb;
            tightest = tightest.min(gap);
        }
    }
    assert!(
        tightest >= scene::NODE_GAP,
        "two nodes clump: the tightest gap between surfaces is {tightest}"
    );
}

#[test]
fn the_camera_is_on_the_scene_layer_and_active_only_in_the_workspace() {
    let mut app = app_reading(wayne);
    {
        let world = app.world_mut();
        let layers = world
            .query_filtered::<&RenderLayers, With<ClassesCamera>>()
            .single(world)
            .expect("one camera");
        assert_eq!(*layers, RenderLayers::layer(CLASSES_LAYER));
    }
    assert!(camera_active(&mut app));
    for place in [Place::MAP, Place::PRODUCTION] {
        navigation::show(&mut app, place);
        app.update();
        assert!(!camera_active(&mut app), "at {place:?}");
    }
    navigation::show(&mut app, Place::Classes(ClassesRail::History));
    app.update();
    assert!(camera_active(&mut app));

    let mut title = support::app();
    title.update();
    navigation::put_at(&mut title, At::title_home());
    title.update();
    assert!(!camera_active(&mut title), "no workspace outside a game");
}

#[test]
fn the_camera_follows_the_fit_of_the_layout_and_looks_at_its_centre() {
    let mut app = app_reading(wayne);
    for _ in 0..5 {
        app.update();
    }
    let extent = scene::layout_extent(app.world().resource::<LayoutPositions>());
    let orbit = *app.world().resource::<ClassesOrbit>();
    assert_eq!(orbit.framing, Framing::Fitted);
    assert_eq!(orbit.rig.target, Vec3::ZERO);
    assert_eq!(
        orbit.rig.distance.to_bits(),
        scene::fitted_distance(extent, FIELD_OF_VIEW, super::UNMEASURED_ASPECT).to_bits()
    );
    let world = app.world_mut();
    let transform = world
        .query_filtered::<&Transform, With<ClassesCamera>>()
        .single(world)
        .expect("one camera");
    assert_eq!(*transform, orbit.rig.transform());
}

#[test]
fn the_keys_steer_the_camera_only_in_the_workspace_and_home_returns_to_the_fit() {
    let mut app = app_reading(wayne);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        16,
    )));
    // The fit follows the layout while it settles, so the keys are read against a layout at rest.
    for _ in 0..500 {
        app.update();
        if app.world().resource::<LayoutProgress>().is_settled() {
            break;
        }
    }
    let fitted = *app.world().resource::<ClassesOrbit>();

    let press = |app: &mut App, key| {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release_all();
        keys.clear();
        keys.press(key);
    };
    press(&mut app, KeyCode::KeyD);
    app.update();
    let turned = *app.world().resource::<ClassesOrbit>();
    assert!(turned.rig.yaw > fitted.rig.yaw);
    assert_eq!(turned.framing, Framing::Fitted, "a turn keeps the fit");

    press(&mut app, KeyCode::Equal);
    app.update();
    let zoomed = *app.world().resource::<ClassesOrbit>();
    assert!(zoomed.rig.distance < zoomed.fitted_distance);
    assert_eq!(zoomed.framing, Framing::Held);

    press(&mut app, KeyCode::Home);
    app.update();
    let home = *app.world().resource::<ClassesOrbit>();
    assert_eq!(home.framing, Framing::Fitted);
    assert_eq!(home.rig.yaw.to_bits(), fitted.rig.yaw.to_bits());
    assert_eq!(home.rig.distance.to_bits(), home.fitted_distance.to_bits());

    // Everybody's hours are print, and a hand on them moves no scene behind them.
    let before = *app.world().resource::<ClassesOrbit>();
    navigation::navigate(&mut app, Navigate::ShowPlate(ClassesPlate::Day));
    press(&mut app, KeyCode::Equal);
    app.update();
    let after = *app.world().resource::<ClassesOrbit>();
    assert_eq!(
        after.rig.distance.to_bits(),
        before.rig.distance.to_bits(),
        "the sheet of hours is no scene"
    );

    // Outside the workspace the same keys belong to the map.
    navigation::show(&mut app, Place::MAP);
    app.update();
    let before = *app.world().resource::<ClassesOrbit>();
    press(&mut app, KeyCode::KeyD);
    app.update();
    let after = *app.world().resource::<ClassesOrbit>();
    assert_eq!(after.rig.yaw.to_bits(), before.rig.yaw.to_bits());
}

#[test]
fn a_graph_shows_one_label_for_each_node_and_no_words() {
    let mut app = app_reading(wayne);
    assert_eq!(count::<ClassesOverlay>(&mut app), 1);
    assert_eq!(count::<NodeLabel>(&mut app), 11);
    assert_eq!(count::<SceneNote>(&mut app), 1);
    let shown = texts(&mut app);
    let world = app.world_mut();
    let pinned: Vec<String> = world
        .query::<&NodeLabel>()
        .iter(world)
        .map(|label| label.full.clone())
        .collect();
    for expected in [
        "PROLETARIAT",
        "LABOUR ARISTOCRACY",
        "Manufacturing",
        "412 other owners",
    ] {
        assert!(shown.iter().any(|text| text == expected), "{expected:?}");
    }
    for expected in [
        "PROLETARIAT\n1,200,000 persons\n2,000,000 h worked · 1,500,000 h commanded through wages",
        "LABOUR ARISTOCRACY\n300,000 persons\n400,000 h worked · 600,000 h commanded through wages",
        "LABOUR RESERVE\n150,000 persons\n0 h worked · 0 h commanded through wages",
        "LUMPEN\n20,000 persons\n0 h worked · 0 h commanded through wages",
        "OWNERSHIP\n75,000 persons\n0 h worked · 0 h commanded through wages",
        "Manufacturing · in county\n90,000 employed",
        "Household services · outside county\n40,000 employed",
        "412 other owners\n$1,000,000 distributed",
    ] {
        assert!(pinned.iter().any(|text| text == expected), "{expected:?}");
    }
    assert!(
        pinned.iter().all(|text| !text.contains("\n0 persons")),
        "a class with no household has no label: {pinned:?}"
    );
    let note = note_text(&mut app);
    assert!(
        note.ends_with("No one reads Public revenue in Wayne this period"),
        "{note}"
    );
    assert!(note.starts_with("What the arrows show"), "{note}");
    let world = app.world_mut();
    let mut labels = world.query_filtered::<&DeclaredSurface, With<NodeLabel>>();
    assert!(labels
        .iter(world)
        .all(|declared| declared.id == SurfaceId::ClassHypergraph));
}

/// The note's ink is the plate's, and the camera leaves the plate out behind it: it was dark on dark.
#[test]
fn the_note_of_the_scene_stands_on_a_slip_of_the_plates_paper() {
    let mut app = app_reading(wayne);
    let world = app.world_mut();
    let ground = world
        .query_filtered::<&ThemedBackground, With<SceneNote>>()
        .single(world)
        .expect("one note of the scene");
    assert_eq!(ground.0, ColorToken::Paper);
}

#[test]
fn a_refused_read_shows_its_words_and_no_graph() {
    let mut app = app_reading(not_captured);
    let words = ClassGraphRefusal::NotCaptured.words();
    assert!(texts(&mut app).contains(&words), "{:?}", texts(&mut app));
    assert_eq!(count::<NodeLabel>(&mut app), 0);
    assert_eq!(count::<NodeBall>(&mut app), 0);
    assert_eq!(visibility_of::<GraphRoot>(&mut app), Visibility::Hidden);
    assert!(
        !texts(&mut app)
            .iter()
            .any(|text| text.contains("0 persons")),
        "no zero stands in for a refused read"
    );
}

#[test]
fn a_period_older_than_the_last_two_shows_its_words_and_no_graph() {
    let mut app = app_reading(not_kept);
    let words = ClassGraphRefusal::NotKept.words();
    assert!(texts(&mut app).contains(&words), "{:?}", texts(&mut app));
    assert_eq!(count::<NodeLabel>(&mut app), 0);
    assert_eq!(visibility_of::<GraphRoot>(&mut app), Visibility::Hidden);
}

#[test]
fn the_founding_period_shows_its_words_over_the_hidden_graph_of_another_period() {
    let mut app = app_reading(wayne);
    reading::observe(&mut app, 0);
    draw(&mut app);
    let words = ClassGraphRefusal::NoPeriodClosed.words();
    assert!(texts(&mut app).contains(&words));
    assert_eq!(count::<NodeLabel>(&mut app), 0);
    assert_eq!(visibility_of::<GraphRoot>(&mut app), Visibility::Hidden);
    assert_eq!(count::<NodeBall>(&mut app), 11, "the parts stay spawned");
    let world = app.world_mut();
    let under = world
        .query_filtered::<&ThemedBackground, With<MissingState>>()
        .single(world)
        .expect("a plate under the words");
    assert_eq!(
        under.0,
        ColorToken::Plate,
        "pale words do not stand on the pale sheet"
    );

    reading::observe(&mut app, 1);
    draw(&mut app);
    assert!(!texts(&mut app).contains(&words));
    assert_eq!(count::<NodeLabel>(&mut app), 11);
    assert_eq!(count::<SceneNote>(&mut app), 1);
    assert_eq!(visibility_of::<GraphRoot>(&mut app), Visibility::Inherited);
}

/// The workspace in the known-only view at period 1, with the public reading drawn.
fn known_reading(source: Source) -> App {
    let mut app = support::app();
    reading::read_with(&mut app, source);
    reading::observe(&mut app, 1);
    app.update();
    navigation::put_at(&mut app, At::in_game_at(Place::MAP));
    navigation::view(&mut app, Perspective::PlayerKnowledge);
    reading::observe(&mut app, 1);
    navigation::show(&mut app, Place::CLASSES);
    support::turn_to_the_body(&mut app);
    draw(&mut app);
    app
}

#[test]
fn the_known_only_view_draws_the_public_statistics_and_names_no_company() {
    let mut app = known_reading(wayne);
    assert_eq!(navigation::perspective(&app), Perspective::PlayerKnowledge);
    assert_eq!(visibility_of::<GraphRoot>(&mut app), Visibility::Inherited);
    // Four classes, one workforce group, and every owner as one node.
    assert_eq!(count::<NodeLabel>(&mut app), 6);
    assert_eq!(count::<NodeBall>(&mut app), 6);
    let shown = label_words(&mut app);
    assert!(
        shown
            .iter()
            .any(|text| text == "All owners · 414 companies\n$11,000,000 distributed"),
        "{shown:?}"
    );
    assert!(shown.iter().any(|text| text
        == "PROLETARIAT\n1,200,000 persons\n2,000,000 h worked · 1,500,000 h commanded through wages"));
    for name in ["forge-motor", "idle-holdings", "other owners"] {
        assert!(
            !shown.iter().any(|text| text.contains(name)),
            "no company and no named-owner node in the known-only view: {shown:?}"
        );
    }
    let world = app.world_mut();
    let owners: Vec<_> = world
        .query::<&NodeBall>()
        .iter(world)
        .filter(|ball| ball.kind == NodeKind::Owner)
        .map(|ball| ball.id.clone())
        .collect();
    assert_eq!(owners, Vec::<String>::new(), "no named owner is drawn");
    let note = note_text(&mut app);
    assert!(
        note.contains(
            "Withheld as the figures of one household or one company: Lumpen; 2 workforce groups"
        ),
        "{note}"
    );
}

#[test]
fn the_known_only_view_draws_the_same_flows_of_hours_as_the_full_view() {
    let mut known = known_reading(wayne);
    let mut full = app_reading(wayne);
    let hours = |app: &mut App| -> Vec<(String, u32)> {
        let world = app.world_mut();
        let mut rows: Vec<_> = world
            .query_filtered::<&FlowArrow, Without<ArrowHead>>()
            .iter(world)
            .filter(|arrow| arrow.kind != FlowKind::Distributed)
            .map(|arrow| (arrow.id.clone(), arrow.radius.to_bits()))
            .collect();
        rows.sort();
        rows
    };
    assert_eq!(hours(&mut known), hours(&mut full));
    assert_eq!(hours(&mut known).len(), 4);
}

#[test]
fn a_full_reading_answered_to_the_known_only_view_draws_nothing() {
    #[expect(
        clippy::unnecessary_wraps,
        reason = "the function stands in for the read, which can refuse"
    )]
    fn full_always(_: Access, _: &ClassGraphKey) -> Answer {
        Ok(ClassGraph::Full(Box::new(fixture::wayne_graph())).into())
    }
    let mut app = known_reading(full_always);
    assert_eq!(visibility_of::<GraphRoot>(&mut app), Visibility::Hidden);
    assert_eq!(count::<NodeLabel>(&mut app), 0);
    let shown = texts(&mut app);
    assert!(
        !shown
            .iter()
            .any(|text| text.contains("forge-motor") || text.contains("persons")),
        "{shown:?}"
    );
}

#[test]
fn each_working_class_has_an_arrow_in_and_an_arrow_out_with_widths_in_the_hours_proportion() {
    let mut app = app_reading(wayne);
    let world = app.world_mut();
    let radius = |world: &mut World, id: &str| {
        world
            .query_filtered::<&FlowArrow, Without<ArrowHead>>()
            .iter(world)
            .find(|arrow| arrow.id == id)
            .unwrap_or_else(|| panic!("no arrow {id}"))
            .radius
    };
    let (worked, commanded) = fixture::PROLETARIAN_HOURS;
    let (aristocrats_worked, aristocrats_commanded) = fixture::ARISTOCRATIC_HOURS;
    // The heaviest flow of hours, the proletariat's hours worked, takes the greatest radius.
    let heaviest = radius(world, "worked:proletariat");
    assert_eq!(heaviest.to_bits(), FLOW_RADIUS.to_bits());
    let share = |micro_hours: u64| {
        #[expect(clippy::cast_precision_loss, reason = "test amounts are small")]
        let share = micro_hours as f64 / (worked as f64 * 1_000_000.0);
        #[expect(clippy::cast_possible_truncation, reason = "a share of a radius")]
        let radius = (f64::from(FLOW_RADIUS) * share) as f32;
        radius
    };
    for (id, micro_hours) in [
        ("commanded:proletariat", commanded),
        ("worked:labour-aristocracy", aristocrats_worked * 1_000_000),
        ("commanded:labour-aristocracy", aristocrats_commanded),
    ] {
        let drawn = radius(world, id);
        assert!((drawn - share(micro_hours)).abs() < 1e-6, "{id}: {drawn}");
    }
    // The gap is the picture: the proletariat takes back less than it gives, the labour
    // aristocracy more.
    assert!(radius(world, "commanded:proletariat") < radius(world, "worked:proletariat"));
    assert!(
        radius(world, "commanded:labour-aristocracy") > radius(world, "worked:labour-aristocracy")
    );
    // Distributions are money, on the scale of money alone: the forge's eight million dollars,
    // the heaviest, take the money's full radius, and the other owners' one million an eighth.
    assert_eq!(
        radius(world, "distributed:owner:forge-motor").to_bits(),
        MONEY_RADIUS.to_bits()
    );
    let others = radius(world, "distributed:owners:other");
    assert!((others - MONEY_RADIUS / 8.0).abs() < 1e-6, "{others}");
    // Each flow is a shaft and a head; no class without hours has an arrow.
    let ids: BTreeSet<String> = world
        .query::<&FlowArrow>()
        .iter(world)
        .map(|arrow| arrow.id.clone())
        .collect();
    assert_eq!(ids.len(), 7);
    assert!(ids.iter().all(|id| !id.ends_with("labour-reserve")));
    assert_eq!(world.query::<&ArrowHead>().iter(world).count(), 7);
}

#[test]
fn an_arrow_takes_the_colour_of_its_medium_and_not_of_its_class() {
    let mut app = app_reading(wayne);
    let world = app.world_mut();
    let arrows: Vec<(FlowMedium, MeshMaterial3d<StandardMaterial>)> = world
        .query::<(&FlowArrow, &MeshMaterial3d<StandardMaterial>)>()
        .iter(world)
        .map(|(arrow, material)| (arrow.medium, material.clone()))
        .collect();
    let mut media = BTreeSet::new();
    for (medium, material) in arrows {
        let colour = world
            .resource::<Assets<StandardMaterial>>()
            .get(&material.0)
            .expect("the arrow's material")
            .base_color
            .to_srgba()
            .with_alpha(1.0);
        assert_eq!(
            colour,
            visuals::medium_colour(medium).to_srgba(),
            "{medium:?}"
        );
        media.insert(medium);
    }
    assert_eq!(
        media,
        BTreeSet::from([FlowMedium::Hours, FlowMedium::Money]),
        "the reading carries no flow of commodities"
    );
}

#[test]
fn an_arrow_is_unlit_with_a_head_and_a_hyperedge_is_lit_without_one() {
    let mut app = app_reading(wayne);
    let world = app.world_mut();
    let unlit = |world: &mut World, handle: &MeshMaterial3d<StandardMaterial>| {
        world
            .resource::<Assets<StandardMaterial>>()
            .get(&handle.0)
            .expect("the part's material")
            .unlit
    };
    let arrows: Vec<_> = world
        .query_filtered::<&MeshMaterial3d<StandardMaterial>, With<FlowArrow>>()
        .iter(world)
        .cloned()
        .collect();
    let rods: Vec<_> = world
        .query_filtered::<&MeshMaterial3d<StandardMaterial>, Or<(With<EdgeRod>, With<EdgeHub>)>>()
        .iter(world)
        .cloned()
        .collect();
    assert!(!arrows.is_empty() && !rods.is_empty());
    assert!(arrows.iter().all(|handle| unlit(world, handle)));
    assert!(rods.iter().all(|handle| !unlit(world, handle)));
    let heads = world
        .query_filtered::<&Mesh3d, With<ArrowHead>>()
        .iter(world)
        .map(|mesh| mesh.0.id())
        .collect::<BTreeSet<_>>();
    let rod_meshes = world
        .query_filtered::<&Mesh3d, With<EdgeRod>>()
        .iter(world)
        .map(|mesh| mesh.0.id())
        .collect::<BTreeSet<_>>();
    assert_eq!(heads.len(), 1, "every head is the one cone");
    assert!(heads.is_disjoint(&rod_meshes));
}

#[test]
fn the_arrows_meet_at_the_centre_of_the_workforce_groups() {
    let mut app = app_reading(wayne);
    for _ in 0..5 {
        app.update();
    }
    let positions = app.world().resource::<LayoutPositions>().clone();
    let groups: Vec<Vec3> = [
        "manufacturing:in-county",
        "household_services:outside-county",
        "unknown:unknown",
    ]
    .iter()
    .map(|tag| positions.nodes[&format!("workforce:{tag}")])
    .collect();
    let centre = groups.iter().sum::<Vec3>() / 3.0;
    let world = app.world_mut();
    let (mark, shown) = world
        .query_filtered::<(&Transform, &Visibility), With<ProductionMark>>()
        .single(world)
        .expect("one mark of production");
    assert!((mark.translation - centre).length() < 1e-4);
    assert_eq!(mark.scale, Vec3::splat(PRODUCTION_RADIUS));
    assert_eq!(*shown, Visibility::Inherited);
    // The head of an arrow of hours worked points at production; of hours commanded, at
    // its class.
    let mut heads = world.query_filtered::<(&FlowArrow, &Transform), With<ArrowHead>>();
    for (arrow, head) in heads.iter(world) {
        let pointing = head.rotation * Vec3::Y;
        let towards = match arrow.kind {
            FlowKind::Worked => centre - head.translation,
            FlowKind::Commanded
            | FlowKind::Distributed
            | FlowKind::Income
            | FlowKind::Rent
            | FlowKind::WonFromRent
            | FlowKind::WonFromProfit => head.translation - centre,
        };
        assert!(pointing.dot(towards) > 0.0, "{}", arrow.id);
    }
}

#[test]
fn the_overlay_leaves_with_the_workspace() {
    let mut app = app_reading(wayne);
    assert_eq!(count::<ClassesOverlay>(&mut app), 1);
    navigation::show(&mut app, Place::MAP);
    app.update();
    assert_eq!(count::<ClassesOverlay>(&mut app), 0);
    assert_eq!(count::<NodeLabel>(&mut app), 0);
    navigation::show(&mut app, Place::CLASSES);
    support::turn_to_the_body(&mut app);
    draw(&mut app);
    assert_eq!(count::<ClassesOverlay>(&mut app), 1);
    assert_eq!(count::<NodeLabel>(&mut app), 11);
    assert_eq!(count::<SceneNote>(&mut app), 1);
}

#[test]
fn the_fitted_distance_holds_the_whole_extent_in_the_narrower_field() {
    let wide = scene::fitted_distance(10.0, FIELD_OF_VIEW, 2.0);
    let half = FIELD_OF_VIEW * 0.5;
    assert!((wide - 10.0 * FIT_MARGIN / half.sin()).abs() < 1e-4);
    // A tall viewport is narrower across, so the camera stands further away.
    let tall = scene::fitted_distance(10.0, FIELD_OF_VIEW, 0.5);
    assert!(tall > wide);
    assert!((scene::fitted_distance(20.0, FIELD_OF_VIEW, 2.0) - 2.0 * wide).abs() < 1e-3);
    assert!(scene::fitted_distance(0.0, FIELD_OF_VIEW, 0.0).is_finite());
}

#[test]
fn the_extent_is_the_farthest_surface_of_a_node_and_has_a_value_with_no_node() {
    let mut positions = LayoutPositions::default();
    assert_eq!(
        scene::layout_extent(&positions).to_bits(),
        EMPTY_EXTENT.to_bits()
    );
    positions
        .nodes
        .insert("near".into(), Vec3::new(1.0, 0.0, 0.0));
    positions.radii.insert("near".into(), 0.5);
    positions
        .nodes
        .insert("far".into(), Vec3::new(0.0, -4.0, 3.0));
    positions.radii.insert("far".into(), 1.5);
    assert!((scene::layout_extent(&positions) - 6.5).abs() < 1e-5);
}

#[test]
fn a_rod_spans_from_the_hub_to_the_member_along_its_own_axis() {
    let (hub, member) = (Vec3::new(1.0, 1.0, 1.0), Vec3::new(1.0, 1.0, 5.0));
    let rod = scene::rod_transform(hub, member, 0.05).expect("the two are apart");
    assert_eq!(rod.translation, Vec3::new(1.0, 1.0, 3.0));
    assert_eq!(rod.scale, Vec3::new(0.05, 4.0, 0.05));
    assert!((rod.rotation * Vec3::Y - Vec3::Z).length() < 1e-5);
    assert_eq!(scene::rod_transform(hub, hub, 0.05), None);
}

#[test]
fn each_class_has_its_own_colour() {
    let colours: Vec<_> = ClassRelation::ALL
        .iter()
        .map(|relation| scene::class_colour(*relation).to_srgba().to_hex())
        .collect();
    let distinct: BTreeSet<_> = colours.iter().collect();
    assert_eq!(distinct.len(), 6, "{colours:?}");
}

/// The distance of two colours in the sRGB cube, each channel from 0 to 255.
fn colour_distance(a: Color, b: Color) -> f32 {
    let (a, b) = (a.to_srgba(), b.to_srgba());
    Vec3::new(a.red - b.red, a.green - b.green, a.blue - b.blue).length() * 255.0
}

#[test]
fn no_class_is_near_the_gold_of_the_owners() {
    for relation in ClassRelation::ALL {
        let distance = colour_distance(scene::class_colour(relation), theme::CLASS_OWNER);
        assert!(
            distance > 90.0,
            "{relation:?} is {distance} from the owners"
        );
    }
    let hue = Hsla::from(theme::CLASS_OWNER).hue;
    assert!(
        (35.0..55.0).contains(&hue),
        "the owners stay gold: hue {hue}"
    );
}

#[test]
fn a_workforce_group_is_a_mid_tone_apart_from_every_class_and_owner() {
    let group = theme::CLASS_WORKFORCE_GROUP;
    let lightness = Lcha::from(group).lightness;
    assert!((0.45..=0.7).contains(&lightness), "lightness {lightness}");
    for other in ClassRelation::ALL
        .map(scene::class_colour)
        .into_iter()
        .chain([theme::CLASS_OWNER])
    {
        let distance = colour_distance(group, other);
        assert!(distance > 60.0, "{other:?} is {distance} from the groups");
    }
}

#[test]
fn a_held_camera_keeps_its_pose_inside_the_new_bounds_and_a_fitted_one_follows() {
    let mut orbit = ClassesOrbit::default();
    orbit.frame(5.0, 2.0);
    assert_eq!(
        orbit.rig.distance.to_bits(),
        scene::fitted_distance(5.0, FIELD_OF_VIEW, 2.0).to_bits()
    );
    orbit.framing = Framing::Held;
    orbit.rig.distance *= 0.5;
    orbit.rig.target = Vec3::new(1.0, 0.0, 1.0);
    let held = orbit.rig;
    orbit.frame(5.5, 2.0);
    assert_eq!(orbit.rig, held, "a small change of the fit leaves the pose");
    // A much smaller layout pulls the far camera and its target inside the bounds.
    orbit.frame(0.5, 2.0);
    assert!(orbit.rig.distance <= orbit.fitted_distance * super::FARTHEST);
    assert_eq!(orbit.rig.target, Vec3::new(0.5, 0.0, 0.5));
    assert_eq!(orbit.home().rig.target, Vec3::ZERO);
}

#[test]
fn the_camera_draws_above_a_note_that_would_lie_on_the_graph_and_keeps_its_corner() {
    let rect = Rect::new(16.0, 108.0, 1350.0, 704.0);
    let note = |right: f32, top: f32| Some(Rect::new(48.0, top, right, top + 40.0));
    // A note in the corner lies on bare paper, and the graph keeps the whole sheet.
    assert_eq!(scene::above_note(rect, note(440.0, 632.0)), rect);
    // A note that runs under the graph lifts it.
    let lifted = scene::above_note(rect, note(900.0, 620.0));
    assert_eq!(lifted.min, rect.min);
    assert_eq!(lifted.max.x, rect.max.x);
    assert!(lifted.max.y < 620.0);
    // No note, a note below the scene, or a note so tall it would take half the scene: the
    // camera keeps the whole rectangle.
    assert_eq!(scene::above_note(rect, None), rect);
    assert_eq!(scene::above_note(rect, note(900.0, 900.0)), rect);
    assert_eq!(scene::above_note(rect, note(900.0, 300.0)), rect);
}
