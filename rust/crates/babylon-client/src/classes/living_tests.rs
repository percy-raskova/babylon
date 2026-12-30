//! Contracts of the living parts in a headless run: particles, tendrils, webs and breath.

use std::time::Duration;

use babylon_persistence::observer_reader::{
    ClassRelation, CountyClassGraph, ObserverEconomyReader,
};
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;

use super::{FlowParticle, FlowPaths, TendrilSegment, WebThread};
use crate::class_graph::read::support as reading;
use crate::class_graph::read::{Answer, ClassGraph, ClassGraphKey, Source};
use crate::class_layout::LayoutPositions;
use crate::classes::mapping::{fixture, ClassScene, FlowAmount};
use crate::classes::scene::{self, ClassPulses, NodeBall};
use crate::classes::visuals::{self, FlowScale, BREATH_SECONDS, PERIPHERY_REACH, TENDRIL_SEGMENTS};
use crate::classes::{living, support};
use crate::navigation::{support as navigation, NavigationSnapshot as At, Place};

/// The labour aristocracy commands 200,000 hours past the hours it gives.
const RENT: u64 = 200_000_000_000;

fn with_rent() -> CountyClassGraph {
    let mut graph = fixture::wayne_graph();
    graph.classes[1].imperial_rent_micros = Some(RENT);
    graph
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "the function stands in for the read, which can refuse"
)]
fn rented(_: Option<ObserverEconomyReader>, _: &ClassGraphKey) -> Answer {
    Ok(ClassGraph::Full(Box::new(with_rent())))
}

/// A graph whose proletariat grows by a tenth each period and whose aristocracy holds still.
#[expect(
    clippy::unnecessary_wraps,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "the function stands in for the read; the test figures are small"
)]
fn growing(_: Option<ObserverEconomyReader>, key: &ClassGraphKey) -> Answer {
    let mut graph = with_rent();
    let persons = graph.classes[0].persons as f64 * 1.1_f64.powi(key.turn.context.tick as i32);
    graph.classes[0].persons = persons as u64;
    Ok(ClassGraph::Full(Box::new(graph)))
}

fn app_at(source: Source, period: u64) -> App {
    let mut app = support::app();
    reading::read_with(&mut app, source);
    reading::observe(&mut app, period);
    app.update();
    navigation::put_at(&mut app, At::in_game_at(Place::CLASSES));
    draw(&mut app);
    app
}

fn draw(app: &mut App) {
    reading::settle(app);
    for _ in 0..6 {
        app.update();
    }
}

fn scene_of(graph: &CountyClassGraph) -> ClassScene {
    ClassScene::of(graph)
}

#[test]
fn each_flow_carries_as_many_particles_as_its_share_of_its_medium() {
    let mut app = app_at(rented, 1);
    let scene = scene_of(&with_rent());
    let scale = FlowScale::of(&scene.flows);
    let world = app.world_mut();
    let particles: Vec<(String, u32)> = world
        .query::<&FlowParticle>()
        .iter(world)
        .map(|particle| (particle.flow.clone(), particle.count))
        .collect();
    for flow in &scene.flows {
        let expected = visuals::particle_count(scale.share(flow.amount));
        let drawn = particles.iter().filter(|(id, _)| *id == flow.id).count();
        assert_eq!(u32::try_from(drawn).ok(), Some(expected), "{}", flow.id);
        assert!(expected >= 1, "{}", flow.id);
    }
}

#[test]
fn a_particle_runs_on_the_path_of_its_flow() {
    let mut app = app_at(rented, 1);
    let paths = app.world().resource::<FlowPaths>().0.clone();
    assert!(paths.contains_key("worked:proletariat"));
    let world = app.world_mut();
    for (particle, transform, shown) in world
        .query::<(&FlowParticle, &Transform, &Visibility)>()
        .iter(world)
    {
        let path = &paths[&particle.flow];
        assert_eq!(*shown, Visibility::Inherited, "{}", particle.flow);
        let nearest = (0..=200_u16)
            .filter_map(|step| living::along_path(path, f32::from(step) / 200.0))
            .map(|point| point.distance(transform.translation))
            .fold(f32::MAX, f32::min);
        let length: f32 = path.windows(2).map(|pair| pair[0].distance(pair[1])).sum();
        assert!(
            nearest <= length / 100.0 + 1e-3,
            "{}: {nearest}",
            particle.flow
        );
    }
}

#[test]
fn imperial_rent_is_a_tendril_rooted_beyond_the_edge_and_as_wide_as_the_rent_at_its_class() {
    let mut app = app_at(rented, 1);
    let positions = app.world().resource::<LayoutPositions>().clone();
    let path = app.world().resource::<FlowPaths>().0["rent:labour-aristocracy"].clone();
    assert_eq!(path.len(), TENDRIL_SEGMENTS + 1);
    let extent = scene::layout_extent(&positions);
    assert!(
        (path[0].length() - extent * PERIPHERY_REACH).abs() < 1e-3,
        "rooted beyond the edge of the layout"
    );
    let class = positions.nodes["class:labour-aristocracy"];
    let radius = positions.radii["class:labour-aristocracy"];
    assert!((path[TENDRIL_SEGMENTS].distance(class) - radius).abs() < 1e-3);
    let world = app.world_mut();
    let segments: Vec<f32> = world
        .query::<&TendrilSegment>()
        .iter(world)
        .map(|segment| segment.radius)
        .collect();
    assert_eq!(
        segments.len(),
        TENDRIL_SEGMENTS,
        "one tendril, for the one class with rent"
    );
    let scale = FlowScale::of(&scene_of(&with_rent()).flows);
    let rent = scale.radius(FlowAmount::Hours(u128::from(RENT)));
    assert!(segments
        .iter()
        .all(|radius| radius.to_bits() == rent.to_bits()));
}

#[test]
fn a_scene_with_no_rent_has_no_tendril() {
    #[expect(clippy::unnecessary_wraps, reason = "stands in for the read")]
    fn bare(_: Option<ObserverEconomyReader>, _: &ClassGraphKey) -> Answer {
        Ok(ClassGraph::Full(Box::new(fixture::wayne_graph())))
    }
    let mut app = app_at(bare, 1);
    let world = app.world_mut();
    assert_eq!(world.query::<&TendrilSegment>().iter(world).count(), 0);
}

#[test]
fn each_class_spins_its_web_between_the_nodes_it_shares_households_with() {
    let mut app = app_at(rented, 1);
    let webs = visuals::class_webs(&scene_of(&with_rent()));
    let positions = app.world().resource::<LayoutPositions>().clone();
    let world = app.world_mut();
    let threads: Vec<(ClassRelation, String, String, Transform)> = world
        .query::<(&WebThread, &Transform)>()
        .iter(world)
        .map(|(thread, transform)| {
            (
                thread.class,
                thread.from.clone(),
                thread.to.clone(),
                *transform,
            )
        })
        .collect();
    assert_eq!(threads.len(), webs.len());
    for (_, from, to, transform) in threads {
        let (a, b) = (positions.nodes[&from], positions.nodes[&to]);
        assert!((transform.translation - (a + b) * 0.5).length() < 1e-4);
    }
}

#[test]
fn a_class_that_grew_since_the_period_before_breathes_and_one_that_held_is_still() {
    let mut app = app_at(growing, 1);
    assert!(
        app.world().resource::<ClassPulses>().0.is_empty(),
        "the first period read has nothing to set it against"
    );
    reading::observe(&mut app, 2);
    draw(&mut app);
    let pulses = app.world().resource::<ClassPulses>().0.clone();
    let proletariat = pulses[&ClassRelation::Proletariat];
    assert!((proletariat.swell - 0.1).abs() < 1e-3, "{proletariat:?}");
    assert!(proletariat.spasm, "a tenth is a sharp swing");
    assert_eq!(pulses[&ClassRelation::LabourAristocracy].swell, 0.0);
    // Half a breath on, the proletariat's hull stands larger than its laid-out radius; the
    // aristocracy's stands at it. The clock runs from the start of the scene, so the frames
    // are counted to half a breath past the next whole breath.
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        10,
    )));
    app.update();
    let elapsed = app.world().resource::<Time>().elapsed_secs();
    let next_half = ((elapsed / BREATH_SECONDS).floor() + 1.5) * BREATH_SECONDS;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a few hundred frames"
    )]
    let frames = ((next_half - elapsed) / 0.01).round() as u32;
    for _ in 0..frames {
        app.update();
    }
    let positions = app.world().resource::<LayoutPositions>().clone();
    let world = app.world_mut();
    let scale = |world: &mut World, id: &str| {
        world
            .query::<(&NodeBall, &Transform)>()
            .iter(world)
            .find(|(ball, _)| ball.id == id)
            .map(|(_, transform)| transform.scale.x)
            .expect("the class's hull")
    };
    let aristocracy = scale(world, "class:labour-aristocracy");
    assert_eq!(
        aristocracy.to_bits(),
        positions.radii["class:labour-aristocracy"].to_bits()
    );
    let drawn = scale(world, "class:proletariat");
    let laid = positions.radii["class:proletariat"];
    assert!((drawn / laid - 1.1).abs() < 0.01, "{drawn} against {laid}");
}

#[test]
fn a_period_read_after_a_gap_draws_no_breath() {
    let mut app = app_at(growing, 1);
    reading::observe(&mut app, 3);
    draw(&mut app);
    assert!(app.world().resource::<ClassPulses>().0.is_empty());
}
