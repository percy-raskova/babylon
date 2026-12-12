//! Contracts of the hypergraph layout: its pure parts, and a headless run under Rapier.

use std::collections::BTreeMap;

use bevy::prelude::*;

use super::{
    AfterSettling, HypergraphLayoutPlugin, LayoutEdge, LayoutGraph, LayoutGraphError, LayoutNode,
    LayoutPhase, LayoutPositions, LayoutProgress, LayoutSettings, NodeKind,
};
use crate::class_layout;

const CLASSES: [(&str, u64); 6] = [
    ("class:capitalist", 9_000),
    ("class:landlord", 21_000),
    ("class:petty-bourgeois", 64_000),
    ("class:professional", 180_000),
    ("class:worker", 410_000),
    ("class:reserve", 96_000),
];

const GROUPS: [(&str, u64); 6] = [
    ("group:assembly", 120_000),
    ("group:care", 95_000),
    ("group:clerical", 70_000),
    ("group:freight", 44_000),
    ("group:management", 30_000),
    ("group:retail", 88_000),
];

const OWNERS: [(&str, u64, NodeKind); 4] = [
    ("owner:forge-motor", 800, NodeKind::Owner),
    ("owner:river-health", 300, NodeKind::Owner),
    ("owner:lakeside-realty", 150, NodeKind::Owner),
    ("owner:others", 5_000, NodeKind::OtherOwners),
];

/// Each link of the fixture: a class, its target and the households that the link carries.
const LINKS: [(&str, &str, u64); 16] = [
    ("class:worker", "group:assembly", 110_000),
    ("class:worker", "group:freight", 40_000),
    ("class:worker", "group:retail", 80_000),
    ("class:worker", "group:care", 70_000),
    ("class:professional", "group:care", 25_000),
    ("class:professional", "group:clerical", 60_000),
    ("class:professional", "group:management", 12_000),
    ("class:petty-bourgeois", "group:retail", 8_000),
    ("class:petty-bourgeois", "owner:others", 30_000),
    ("class:reserve", "group:assembly", 10_000),
    ("class:reserve", "group:freight", 4_000),
    ("class:capitalist", "group:management", 5_000),
    ("class:capitalist", "owner:forge-motor", 4_000),
    ("class:capitalist", "owner:river-health", 2_000),
    ("class:landlord", "owner:lakeside-realty", 9_000),
    ("class:landlord", "owner:others", 6_000),
];

fn fixture_nodes() -> Vec<LayoutNode> {
    let classes = CLASSES
        .iter()
        .map(|&(id, size)| (id, size, NodeKind::Class));
    let groups = GROUPS
        .iter()
        .map(|&(id, size)| (id, size, NodeKind::WorkforceGroup));
    classes
        .chain(groups)
        .chain(OWNERS.iter().copied())
        .map(|(id, size, kind)| LayoutNode {
            id: id.to_owned(),
            kind,
            size,
        })
        .collect()
}

fn fixture_edges() -> Vec<LayoutEdge> {
    LINKS
        .iter()
        .map(|&(class, target, households)| LayoutEdge {
            id: format!("link:{class}->{target}"),
            members: vec![class.to_owned(), target.to_owned()],
            weight: households,
        })
        .collect()
}

fn fixture_graph() -> LayoutGraph {
    LayoutGraph::try_new(fixture_nodes(), fixture_edges()).expect("the fixture is a valid graph")
}

fn node(id: &str, size: u64) -> LayoutNode {
    LayoutNode {
        id: id.to_owned(),
        kind: NodeKind::Class,
        size,
    }
}

fn edge(id: &str, members: &[&str], weight: u64) -> LayoutEdge {
    LayoutEdge {
        id: id.to_owned(),
        members: members.iter().map(|&member| member.to_owned()).collect(),
        weight,
    }
}

fn bits(vector: Vec3) -> [u32; 3] {
    [vector.x.to_bits(), vector.y.to_bits(), vector.z.to_bits()]
}

fn position_bits(positions: &LayoutPositions) -> BTreeMap<String, [u32; 3]> {
    let nodes = positions
        .nodes
        .iter()
        .map(|(id, &at)| (format!("node {id}"), bits(at)));
    let hubs = positions
        .hubs
        .iter()
        .map(|(id, &at)| (format!("hub {id}"), bits(at)));
    nodes.chain(hubs).collect()
}

fn layout_app(graph: LayoutGraph) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin, HypergraphLayoutPlugin));
    app.insert_resource(graph);
    app
}

/// Runs frames until the layout stops stepping, and returns the number of frames.
fn run_to_rest(app: &mut App) -> u32 {
    let settings = *app.world().resource::<LayoutSettings>();
    let frame_limit = settings.settle_step_limit / settings.steps_per_frame + 2;
    for frame in 1..=frame_limit {
        app.update();
        let phase = app.world().resource::<LayoutProgress>().phase;
        if phase != LayoutPhase::Settling {
            return frame;
        }
    }
    panic!("the layout still steps after {frame_limit} frames, past its own step limit");
}

fn settled_positions(graph: LayoutGraph) -> LayoutPositions {
    let mut app = layout_app(graph);
    run_to_rest(&mut app);
    app.world().resource::<LayoutPositions>().clone()
}

#[test]
fn seed_position_depends_on_the_id_only() {
    let first = class_layout::seed_position("class:worker", 10.0);
    let second = class_layout::seed_position("class:worker", 10.0);
    let other = class_layout::seed_position("class:reserve", 10.0);

    assert_eq!(
        bits(first),
        bits(second),
        "one id must give one position, bit for bit"
    );
    assert_ne!(
        bits(first),
        bits(other),
        "two ids must not start at one point"
    );
}

#[test]
fn seed_positions_fill_the_cube_of_the_spread() {
    let spread = 10.0;
    let seeds: Vec<Vec3> = fixture_nodes()
        .iter()
        .map(|node| class_layout::seed_position(&node.id, spread))
        .collect();

    for seed in &seeds {
        assert!(
            seed.abs().max_element() <= spread,
            "a first position must lie in the cube of half-side {spread}, got {seed}"
        );
    }
    for axis in 0..3 {
        let low = seeds
            .iter()
            .map(|seed| seed[axis])
            .fold(f32::INFINITY, f32::min);
        let high = seeds
            .iter()
            .map(|seed| seed[axis])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(
            high - low > spread * 0.5,
            "sixteen ids must spread along axis {axis}, got {low} to {high}"
        );
    }
}

#[test]
fn node_radius_follows_the_square_root_of_the_size() {
    let settings = LayoutSettings {
        min_radius: 1.0,
        max_radius: 3.0,
        ..default()
    };

    assert_eq!(
        class_layout::node_radius(0, 400, &settings),
        1.0,
        "size zero takes the least radius"
    );
    assert_eq!(
        class_layout::node_radius(400, 400, &settings),
        3.0,
        "the largest takes the greatest radius"
    );
    assert_eq!(
        class_layout::node_radius(100, 400, &settings),
        2.0,
        "a quarter of the largest size is half of the way: sqrt(1/4) = 1/2"
    );
}

#[test]
fn node_radius_stays_inside_its_bounds() {
    let settings = LayoutSettings::default();

    assert_eq!(
        class_layout::node_radius(0, 0, &settings),
        settings.min_radius,
        "a graph of empty nodes has no largest size to divide by"
    );
    assert_eq!(
        class_layout::node_radius(900, 400, &settings),
        settings.max_radius,
        "a size above the stated largest must not pass the greatest radius"
    );
    assert_eq!(
        class_layout::node_radius(u64::MAX, u64::MAX, &settings),
        settings.max_radius,
        "the largest possible size is still the largest node"
    );
}

#[test]
fn repulsion_pushes_two_bodies_apart_with_equal_force() {
    let settings = LayoutSettings::default();
    let left = Vec3::new(-1.0, 2.0, 0.5);
    let right = Vec3::new(3.0, 2.0, 0.5);

    let on_left = class_layout::repulsion_force(left, right, 2.0, &settings);
    let on_right = class_layout::repulsion_force(right, left, 2.0, &settings);

    assert!(
        on_left.x < 0.0,
        "the left body must be pushed away from the right, got {on_left}"
    );
    assert_eq!(
        on_left.y, 0.0,
        "the force must lie along the line between the bodies"
    );
    assert_eq!(
        on_left, -on_right,
        "the two forces must be equal and opposite"
    );
}

#[test]
fn repulsion_falls_with_the_square_of_the_distance() {
    let settings = LayoutSettings {
        repulsion: 8.0,
        repulsion_floor: 0.5,
        ..default()
    };

    let near = class_layout::repulsion_force(Vec3::new(2.0, 0.0, 0.0), Vec3::ZERO, 3.0, &settings);
    let far = class_layout::repulsion_force(Vec3::new(4.0, 0.0, 0.0), Vec3::ZERO, 3.0, &settings);

    assert_eq!(
        near,
        Vec3::new(6.0, 0.0, 0.0),
        "strength 8 x charge 3 / distance 2 squared"
    );
    assert_eq!(
        far,
        Vec3::new(1.5, 0.0, 0.0),
        "twice the distance gives a quarter of the force"
    );
}

#[test]
fn repulsion_stays_finite_for_close_bodies() {
    let settings = LayoutSettings {
        repulsion: 8.0,
        repulsion_floor: 0.5,
        ..default()
    };

    let at_floor =
        class_layout::repulsion_force(Vec3::new(0.5, 0.0, 0.0), Vec3::ZERO, 1.0, &settings);
    let closer =
        class_layout::repulsion_force(Vec3::new(0.125, 0.0, 0.0), Vec3::ZERO, 1.0, &settings);
    let same_point = class_layout::repulsion_force(Vec3::ONE, Vec3::ONE, 1.0, &settings);

    assert_eq!(
        at_floor,
        Vec3::new(32.0, 0.0, 0.0),
        "strength 8 / floor 0.5 squared"
    );
    assert_eq!(
        closer, at_floor,
        "below the floor distance the force must not grow"
    );
    assert_eq!(
        same_point,
        Vec3::ZERO,
        "two bodies at one point have no direction to part in"
    );
}

#[test]
fn centring_pulls_towards_the_origin_in_proportion() {
    let settings = LayoutSettings {
        centring: 0.5,
        ..default()
    };

    let force = class_layout::centring_force(Vec3::new(4.0, -2.0, 0.0), &settings);

    assert_eq!(
        force,
        Vec3::new(-2.0, 1.0, 0.0),
        "the pull is the strength times the offset"
    );
}

#[test]
fn a_heavier_hyperedge_has_a_stiffer_and_shorter_spring() {
    let settings = LayoutSettings::default();

    let light = class_layout::spring_parameters(100, 10_000, 1.0, &settings);
    let heavy = class_layout::spring_parameters(10_000, 10_000, 1.0, &settings);

    assert!(
        heavy.stiffness > light.stiffness,
        "weight must stiffen the spring: {heavy:?} against {light:?}"
    );
    assert!(
        heavy.rest_length < light.rest_length,
        "weight must shorten the spring: {heavy:?} against {light:?}"
    );
    assert_eq!(
        heavy.stiffness, settings.firm_stiffness,
        "the heaviest takes the firm stiffness"
    );
    assert_eq!(
        heavy.rest_length,
        1.0 + settings.tight_gap,
        "the heaviest rests at the member's radius plus the tight gap"
    );
    assert!(
        light.damping > 0.0 && heavy.damping > 0.0,
        "a spring must lose energy"
    );
}

#[test]
fn a_spring_is_finite_when_no_hyperedge_has_weight() {
    let settings = LayoutSettings::default();

    let spring = class_layout::spring_parameters(0, 0, 0.5, &settings);

    assert_eq!(
        spring.stiffness, settings.soft_stiffness,
        "no weight takes the soft stiffness"
    );
    assert_eq!(
        spring.rest_length,
        0.5 + settings.loose_gap,
        "no weight takes the loose gap"
    );
    assert!(
        spring.damping.is_finite(),
        "the damping must be a number, got {spring:?}"
    );
}

#[test]
fn mean_kinetic_energy_is_half_the_squared_speed_of_a_body() {
    let energy =
        class_layout::mean_kinetic_energy([Vec3::new(3.0, 4.0, 0.0), Vec3::new(0.0, 0.0, 2.0)]);

    assert_eq!(
        energy, 7.25,
        "(0.5 x 25 + 0.5 x 4) / 2 for bodies of mass 1"
    );
    assert_eq!(
        class_layout::mean_kinetic_energy([]),
        0.0,
        "no body has no energy"
    );
}

#[test]
fn a_graph_refuses_broken_input() {
    let nodes = || vec![node("a", 1), node("b", 2)];

    assert_eq!(
        LayoutGraph::try_new(vec![node("a", 1), node("a", 2)], vec![]),
        Err(LayoutGraphError::RepeatedNode {
            node: "a".to_owned()
        }),
    );
    assert_eq!(
        LayoutGraph::try_new(nodes(), vec![edge("e", &["a"], 1), edge("e", &["b"], 1)]),
        Err(LayoutGraphError::RepeatedEdge {
            edge: "e".to_owned()
        }),
    );
    assert_eq!(
        LayoutGraph::try_new(nodes(), vec![edge("e", &[], 1)]),
        Err(LayoutGraphError::EmptyEdge {
            edge: "e".to_owned()
        }),
    );
    assert_eq!(
        LayoutGraph::try_new(nodes(), vec![edge("e", &["a", "c"], 1)]),
        Err(LayoutGraphError::UnknownMember {
            edge: "e".to_owned(),
            member: "c".to_owned()
        }),
    );
    assert_eq!(
        LayoutGraph::try_new(nodes(), vec![edge("e", &["a", "b", "a"], 1)]),
        Err(LayoutGraphError::RepeatedMember {
            edge: "e".to_owned(),
            member: "a".to_owned()
        }),
    );
}

#[test]
fn a_graph_forgets_the_order_of_its_input() {
    let mut nodes = fixture_nodes();
    let mut edges = fixture_edges();
    nodes.reverse();
    edges.rotate_left(5);

    let shuffled = LayoutGraph::try_new(nodes, edges).expect("the fixture is a valid graph");

    assert_eq!(
        shuffled,
        fixture_graph(),
        "input order must not reach the layout"
    );
}

#[test]
fn the_layout_settles_under_its_step_limit() {
    let mut app = layout_app(fixture_graph());

    run_to_rest(&mut app);

    let progress = *app.world().resource::<LayoutProgress>();
    let settings = *app.world().resource::<LayoutSettings>();
    assert_eq!(
        progress.phase,
        LayoutPhase::Settled,
        "the fixture must come to rest, got {progress:?}"
    );
    assert!(
        progress.is_settled(),
        "a settled phase must read as settled"
    );
    assert!(
        progress.steps < settings.settle_step_limit,
        "rest must come before the limit of {} steps, got {progress:?}",
        settings.settle_step_limit
    );
    assert!(
        progress.kinetic_energy < settings.calm_energy,
        "a settled layout is calm, got {progress:?}"
    );
}

#[test]
fn a_settled_layout_stops_moving() {
    let mut app = layout_app(fixture_graph());
    run_to_rest(&mut app);
    let settled = app.world().resource::<LayoutPositions>().clone();
    let steps = app.world().resource::<LayoutProgress>().steps;

    for _ in 0..5 {
        app.update();
    }

    assert_eq!(
        app.world().resource::<LayoutProgress>().steps,
        steps,
        "rest runs no step"
    );
    assert_eq!(
        position_bits(app.world().resource::<LayoutPositions>()),
        position_bits(&settled),
        "a resting layout must keep its positions"
    );
}

#[test]
fn the_layout_places_every_node_and_hub() {
    let positions = settled_positions(fixture_graph());
    let graph = fixture_graph();

    let node_ids: Vec<&String> = graph.nodes().map(|node| &node.id).collect();
    let edge_ids: Vec<&String> = graph.edges().map(|edge| &edge.id).collect();
    assert_eq!(
        positions.nodes.keys().collect::<Vec<_>>(),
        node_ids,
        "one position a node"
    );
    assert_eq!(
        positions.radii.keys().collect::<Vec<_>>(),
        node_ids,
        "one radius a node"
    );
    assert_eq!(
        positions.hubs.keys().collect::<Vec<_>>(),
        edge_ids,
        "one hub a hyperedge"
    );
    for (id, at) in positions.nodes.iter().chain(&positions.hubs) {
        assert!(
            at.is_finite(),
            "the position of {id} must be a number, got {at}"
        );
    }
}

#[test]
fn equal_graphs_settle_at_identical_positions() {
    let first = settled_positions(fixture_graph());
    let second = settled_positions(fixture_graph());

    assert!(!first.nodes.is_empty(), "the comparison needs positions");
    assert_eq!(
        position_bits(&first),
        position_bits(&second),
        "equal input must give equal positions, bit for bit"
    );
}

#[test]
fn input_order_does_not_change_the_positions() {
    let mut nodes = fixture_nodes();
    let mut edges = fixture_edges();
    nodes.reverse();
    edges.reverse();
    let reversed = LayoutGraph::try_new(nodes, edges).expect("the fixture is a valid graph");

    assert_eq!(
        position_bits(&settled_positions(reversed)),
        position_bits(&settled_positions(fixture_graph())),
        "the order of the input must not reach the positions"
    );
}

#[test]
fn a_graph_laid_out_again_in_one_app_gives_the_same_positions() {
    let mut app = layout_app(fixture_graph());
    run_to_rest(&mut app);
    let first = app.world().resource::<LayoutPositions>().clone();

    let small = LayoutGraph::try_new(
        vec![node("a", 1), node("b", 4)],
        vec![edge("e", &["a", "b"], 1)],
    )
    .expect("two nodes and one hyperedge are a valid graph");
    app.insert_resource(small);
    run_to_rest(&mut app);
    let between = app.world().resource::<LayoutPositions>().clone();
    app.insert_resource(fixture_graph());
    run_to_rest(&mut app);

    assert_eq!(
        between.nodes.len(),
        2,
        "a new graph must replace the old positions"
    );
    assert_eq!(
        between.hubs.len(),
        1,
        "a new graph must replace the old hubs"
    );
    assert_eq!(
        position_bits(app.world().resource::<LayoutPositions>()),
        position_bits(&first),
        "what the app laid out before must not reach the positions"
    );
}

#[test]
fn linked_nodes_end_closer_than_unlinked_nodes() {
    let positions = settled_positions(fixture_graph());
    let linked = |class: &str, target: &str| {
        LINKS
            .iter()
            .any(|&(from, to, _)| from == class && to == target)
    };
    let targets = GROUPS
        .iter()
        .map(|group| group.0)
        .chain(OWNERS.iter().map(|owner| owner.0));
    let mut linked_distances = Vec::new();
    let mut unlinked_distances = Vec::new();

    for target in targets {
        for (class, _) in CLASSES {
            let distance = positions.nodes[class].distance(positions.nodes[target]);
            if linked(class, target) {
                linked_distances.push(distance);
            } else {
                unlinked_distances.push(distance);
            }
        }
    }

    let mean = |distances: &[f32]| {
        distances.iter().sum::<f32>()
            / f32::from(u8::try_from(distances.len()).expect("the fixture has 60 pairs"))
    };
    let linked_mean = mean(&linked_distances);
    let unlinked_mean = mean(&unlinked_distances);
    assert_eq!(
        linked_distances.len(),
        LINKS.len(),
        "each link is one linked pair"
    );
    assert!(
        linked_mean < unlinked_mean * 0.75,
        "a link must hold its two nodes closer than nodes with no link: \
         linked mean {linked_mean}, unlinked mean {unlinked_mean}"
    );
}

/// Fails when two drawn spheres overlap. Returns the smallest gap between two surfaces.
fn smallest_gap(positions: &LayoutPositions) -> f32 {
    let nodes: Vec<(&String, Vec3, f32)> = positions
        .nodes
        .iter()
        .map(|(id, &at)| (id, at, positions.radii[id]))
        .collect();
    assert_eq!(
        nodes.len(),
        16,
        "the check needs the sixteen nodes of the fixture"
    );
    let mut smallest = f32::INFINITY;
    for (index, &(first, first_at, first_radius)) in nodes.iter().enumerate() {
        for &(second, second_at, second_radius) in &nodes[index + 1..] {
            let distance = first_at.distance(second_at);
            assert!(
                distance >= first_radius + second_radius,
                "{first} and {second} overlap: centres {distance} apart, radii \
                 {first_radius} and {second_radius}"
            );
            smallest = smallest.min(distance - first_radius - second_radius);
        }
    }
    smallest
}

#[test]
fn no_two_node_spheres_overlap() {
    let positions = settled_positions(fixture_graph());

    smallest_gap(&positions);
}

#[test]
fn node_spheres_do_not_overlap_when_springs_crowd_them() {
    // One hyperedge of all nodes pulls every sphere onto one hub, and nothing repels, so
    // only the colliders keep the spheres apart.
    let nodes = fixture_nodes();
    let members: Vec<&str> = nodes.iter().map(|node| node.id.as_str()).collect();
    let crowd = LayoutGraph::try_new(nodes.clone(), vec![edge("crowd", &members, 1)])
        .expect("one hyperedge of all nodes is a valid graph");
    let settings = LayoutSettings {
        repulsion: 0.0,
        tight_gap: 0.0,
        ..default()
    };
    let mut app = layout_app(crowd);
    app.insert_resource(settings);

    run_to_rest(&mut app);

    let gap = smallest_gap(app.world().resource::<LayoutPositions>());
    assert!(
        gap < settings.clearance * 2.0,
        "the hyperedge must press spheres together for this check to mean anything: the \
         smallest gap is {gap}"
    );
}

#[test]
fn a_class_ring_holds_every_class_still_at_its_own_point() {
    // One hyperedge of all nodes would pull every class onto one hub. The ring holds them.
    let nodes = fixture_nodes();
    let members: Vec<&str> = nodes.iter().map(|node| node.id.as_str()).collect();
    let crowd = LayoutGraph::try_new(nodes.clone(), vec![edge("crowd", &members, 1)])
        .expect("one hyperedge of all nodes is a valid graph");
    let settings = LayoutSettings {
        class_ring: Some(7.0),
        ..default()
    };
    let ring = class_layout::class_ring_points(&crowd, &settings);
    assert_eq!(ring.len(), CLASSES.len(), "one point for each class");
    assert_eq!(
        ring["class:capitalist"],
        Vec3::new(7.0, 0.0, 0.0),
        "the first class in id order stands on +X"
    );
    let mut app = layout_app(crowd.clone());
    app.insert_resource(settings);

    run_to_rest(&mut app);

    let positions = app.world().resource::<LayoutPositions>().clone();
    for (id, point) in &ring {
        assert!(
            positions.nodes[id].distance(*point) < 1.0e-4,
            "{id} stays at its point of the ring: {} against {point}",
            positions.nodes[id]
        );
    }
    let classes: Vec<Vec3> = ring.values().copied().collect();
    for (index, first) in classes.iter().enumerate() {
        for second in &classes[index + 1..] {
            assert!(
                first.distance(*second) > 2.0 * settings.max_radius,
                "two classes stand apart"
            );
        }
    }
    smallest_gap(&positions);

    let mut again = layout_app(crowd);
    again.insert_resource(settings);
    run_to_rest(&mut again);
    assert_eq!(
        position_bits(again.world().resource::<LayoutPositions>()),
        position_bits(&positions),
        "a ring layout is as repeatable as any other"
    );
    assert!(
        class_layout::class_ring_points(&fixture_graph(), &LayoutSettings::default()).is_empty(),
        "no ring by default"
    );
}

#[test]
fn an_empty_graph_clears_the_layout() {
    let mut app = layout_app(fixture_graph());
    run_to_rest(&mut app);

    app.insert_resource(LayoutGraph::default());
    app.update();

    let positions = app.world().resource::<LayoutPositions>();
    assert!(
        positions.nodes.is_empty() && positions.hubs.is_empty(),
        "nothing is placed"
    );
    assert_eq!(
        app.world().resource::<LayoutProgress>().phase,
        LayoutPhase::Empty
    );
}

#[test]
fn a_live_layout_keeps_stepping_after_it_settles() {
    let mut app = layout_app(fixture_graph());
    app.insert_resource(LayoutSettings {
        after_settling: AfterSettling::StayLive,
        ..default()
    });
    run_to_rest(&mut app);
    let progress = *app.world().resource::<LayoutProgress>();
    assert_eq!(
        progress.phase,
        LayoutPhase::Live,
        "a live layout goes live at rest"
    );
    assert!(progress.is_settled(), "a live layout came to rest first");

    app.world_mut().run_schedule(FixedUpdate);

    assert_eq!(
        app.world().resource::<LayoutProgress>().steps,
        progress.steps + 1,
        "a live layout runs one step for each fixed tick"
    );
}
