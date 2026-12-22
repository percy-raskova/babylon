//! The living parts of the class hypergraph: the particles that run along the flows, the
//! tendrils of imperial rent that reach in from the periphery (red; gold for the part of a won
//! raise past the clock, which that rent pays), and the web of each class.
//!
//! Every magnitude here comes from [`super::visuals`], which maps it from a figure of the
//! reading: a particle count from a flow's share of its medium, a tendril's width and writhe
//! from a class's imperial rent, a strand's width from the households a class shares with a
//! node. These systems only spawn the parts when the scene changes and place them in each
//! frame, after the layout and the arrows are placed.
//!
//! Each part is a [`scene::GraphPart`] under the graph root, so it leaves with the scene's other parts
//! and hides while words stand in place of the graph.

use std::collections::BTreeMap;

use babylon_persistence::observer_reader::ClassRelation;
use bevy::prelude::*;

use super::mapping::{self, ClassScene, FlowEnd, FlowMedium, SceneFlow};
use super::scene::{self, ArrowHead, ClassSceneModel, FlowArrow, GraphRoot};
use super::visuals::{self, FlowScale, TENDRIL_SEGMENTS};
use crate::class_layout::{LayoutPositions, LayoutSettings};
use crate::observer_theme;

/// The radius of a particle on the thinnest flow, and how much wider than its flow's shaft a
/// particle is drawn.
const PARTICLE_FLOOR: f32 = 0.035;
const PARTICLE_OVER_SHAFT: f32 = 1.6;
/// How much of a web the eye sees through: a web is the faintest part of the scene.
const WEB_ALPHA: f32 = 0.28;
/// How much of a tendril the eye sees through.
const TENDRIL_ALPHA: f32 = 0.85;

/// One particle on a flow.
#[derive(Component, Debug, PartialEq)]
pub(crate) struct FlowParticle {
    /// The id of the flow it runs along.
    pub(crate) flow: String,
    pub(crate) index: u32,
    /// The particles of its flow.
    pub(crate) count: u32,
    /// Its radius.
    pub(crate) radius: f32,
}

/// One segment of a tendril from the periphery: of imperial rent, or of a won raise it pays.
#[derive(Component, Debug, PartialEq)]
pub(crate) struct TendrilSegment {
    /// The id of the rent's flow.
    pub(crate) flow: String,
    /// Which segment, from 0 at the root to [`TENDRIL_SEGMENTS`] − 1 at the class.
    pub(crate) segment: usize,
    /// The width of the tendril where it meets its class: the rent on the scale of hours.
    pub(crate) radius: f32,
}

/// One strand of a class's web.
#[derive(Component, Debug, PartialEq)]
pub(crate) struct WebThread {
    pub(crate) class: ClassRelation,
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) radius: f32,
}

/// The path of each flow this frame, from its tail to its head, by the id of its flow.
#[derive(Resource, Debug, Default)]
pub(crate) struct FlowPaths(pub(crate) BTreeMap<String, Vec<Vec3>>);

/// The meshes and the materials of the living parts.
#[derive(Resource)]
pub(crate) struct LivingAssets {
    ball: Handle<Mesh>,
    rod: Handle<Mesh>,
    /// The particles of each medium, in the order hours, money, commodities: brighter than
    /// their flows, so they read as what moves.
    particles: [Handle<StandardMaterial>; 3],
    /// The tendrils of each medium, in the same order: red for the hours of imperial rent,
    /// gold for the money of a won raise past the clock.
    tendrils: [Handle<StandardMaterial>; 3],
    /// The web of each class, in declaration order.
    webs: [Handle<StandardMaterial>; 6],
}

impl LivingAssets {
    fn particle(&self, medium: FlowMedium) -> Handle<StandardMaterial> {
        self.particles[medium_index(medium)].clone()
    }

    fn tendril(&self, medium: FlowMedium) -> Handle<StandardMaterial> {
        self.tendrils[medium_index(medium)].clone()
    }

    fn web(&self, relation: ClassRelation) -> Handle<StandardMaterial> {
        let index = ClassRelation::ALL
            .iter()
            .position(|other| *other == relation)
            .expect("ALL holds every relation");
        self.webs[index].clone()
    }
}

/// The place of a medium in the materials kept per medium.
const fn medium_index(medium: FlowMedium) -> usize {
    match medium {
        FlowMedium::Hours => 0,
        FlowMedium::Money => 1,
        FlowMedium::Commodities => 2,
    }
}

/// The three media, in the order of the materials kept per medium.
const MEDIA: [FlowMedium; 3] = [
    FlowMedium::Hours,
    FlowMedium::Money,
    FlowMedium::Commodities,
];

/// A particle: unlit and lighter than its flow, so it reads as a bead of the flow in motion.
fn bead(colour: Color) -> StandardMaterial {
    let light = colour.mix(&observer_theme::PAPER, 0.45);
    StandardMaterial {
        base_color: light,
        emissive: light.to_linear() * 1.5,
        unlit: true,
        ..default()
    }
}

/// A strand of a web: the class's colour, faint and unlit.
fn strand(colour: Color) -> StandardMaterial {
    scene::flow(colour, WEB_ALPHA)
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(LivingAssets {
        ball: meshes.add(Sphere::new(1.0).mesh().ico(2).expect("a small subdivision")),
        rod: meshes.add(Cylinder::new(1.0, 1.0)),
        particles: MEDIA.map(|medium| materials.add(bead(visuals::medium_colour(medium)))),
        tendrils: MEDIA.map(|medium| {
            materials.add(scene::flow(visuals::medium_colour(medium), TENDRIL_ALPHA))
        }),
        webs: ClassRelation::ALL
            .map(|relation| materials.add(strand(scene::class_colour(relation)))),
    });
}

/// Spawns the living parts of a new scene, after the scene's own parts were replaced.
pub(crate) fn spawn(
    mut commands: Commands,
    model: Res<ClassSceneModel>,
    assets: Res<LivingAssets>,
    roots: Query<Entity, With<GraphRoot>>,
) {
    if !model.is_changed() {
        return;
    }
    let (Ok(root), Some(scene)) = (roots.single(), model.scene()) else {
        return;
    };
    let scale = FlowScale::of(&scene.flows);
    for flow in &scene.flows {
        spawn_particles(&mut commands, root, flow, scale, &assets);
        if flow.from == FlowEnd::Periphery {
            for segment in 0..TENDRIL_SEGMENTS {
                commands.spawn((
                    scene::part(root),
                    TendrilSegment {
                        flow: flow.id.clone(),
                        segment,
                        radius: scale.radius(flow.amount),
                    },
                    Mesh3d(assets.rod.clone()),
                    MeshMaterial3d(assets.tendril(flow.medium())),
                ));
            }
        }
    }
    for web in visuals::class_webs(scene) {
        commands.spawn((
            scene::part(root),
            WebThread {
                class: web.class,
                radius: visuals::web_radius(web.share),
                from: web.from,
                to: web.to,
            },
            Mesh3d(assets.rod.clone()),
            MeshMaterial3d(assets.web(web.class)),
        ));
    }
}

fn spawn_particles(
    commands: &mut Commands,
    root: Entity,
    flow: &SceneFlow,
    scale: FlowScale,
    assets: &LivingAssets,
) {
    let count = visuals::particle_count(scale.share(flow.amount));
    let radius = (scale.radius(flow.amount) * PARTICLE_OVER_SHAFT).max(PARTICLE_FLOOR);
    for index in 0..count {
        commands.spawn((
            scene::part(root),
            FlowParticle {
                flow: flow.id.clone(),
                index,
                count,
                radius,
            },
            Mesh3d(assets.ball.clone()),
            MeshMaterial3d(assets.particle(flow.medium())),
        ));
    }
}

/// The path of each flow this frame: an arrow's from its tail to its tip, a tendril's from its
/// root beyond the edge to the surface of its class.
pub(crate) fn trace(
    model: Res<ClassSceneModel>,
    positions: Res<LayoutPositions>,
    settings: Res<LayoutSettings>,
    time: Res<Time>,
    arrows: Query<&FlowArrow, Without<ArrowHead>>,
    mut paths: ResMut<FlowPaths>,
) {
    let mut next = BTreeMap::new();
    if let Some(scene) = model.scene() {
        let production = scene::production_point(scene, &positions);
        let axis = settings.class_ring_axis;
        for arrow in &arrows {
            if let Some((tail, tip)) = scene::flow_ends(arrow, &positions, production, axis) {
                next.insert(arrow.id.clone(), vec![tail, tip]);
            }
        }
        trace_tendrils(scene, &positions, axis, time.elapsed_secs(), &mut next);
    }
    paths.0 = next;
}

fn trace_tendrils(
    scene: &ClassScene,
    positions: &LayoutPositions,
    axis: Vec3,
    seconds: f32,
    paths: &mut BTreeMap<String, Vec<Vec3>>,
) {
    let scale = FlowScale::of(&scene.flows);
    let extent = scene::layout_extent(positions);
    for flow in scene
        .flows
        .iter()
        .filter(|flow| flow.from == FlowEnd::Periphery)
    {
        let Some(node) = flow.class.map(mapping::class_id) else {
            continue;
        };
        let Some(centre) = positions.nodes.get(&node).copied() else {
            continue;
        };
        let radius = positions.radii.get(&node).copied().unwrap_or(0.0);
        let root = visuals::tendril_root(flow.kind, centre, extent, axis);
        let tip = centre + (root - centre).normalize_or_zero() * radius;
        let points = visuals::tendril_points(root, tip, axis, scale.share(flow.amount), seconds);
        paths.insert(flow.id.clone(), points);
    }
}

/// The point `along` (0 to 1) of the way along a path, by length.
pub(crate) fn along_path(path: &[Vec3], along: f32) -> Option<Vec3> {
    let (first, rest) = path.split_first()?;
    let total: f32 = path.windows(2).map(|pair| pair[0].distance(pair[1])).sum();
    if rest.is_empty() || total <= f32::EPSILON {
        return Some(*first);
    }
    let mut left = total * along.clamp(0.0, 1.0);
    for pair in path.windows(2) {
        let length = pair[0].distance(pair[1]);
        if left <= length {
            return Some(pair[0].lerp(pair[1], left / length.max(f32::EPSILON)));
        }
        left -= length;
    }
    path.last().copied()
}

type Placed = (&'static mut Transform, &'static mut Visibility);
type Particles<'w, 's> =
    Query<'w, 's, (&'static FlowParticle, Placed), (Without<TendrilSegment>, Without<WebThread>)>;
type Segments<'w, 's> =
    Query<'w, 's, (&'static TendrilSegment, Placed), (Without<FlowParticle>, Without<WebThread>)>;
type Threads<'w, 's> =
    Query<'w, 's, (&'static WebThread, Placed), (Without<FlowParticle>, Without<TendrilSegment>)>;

fn put(part: (Mut<Transform>, Mut<Visibility>), placed: Option<Transform>) {
    let (mut transform, mut shown) = part;
    match placed {
        Some(next) => {
            transform.set_if_neq(next);
            shown.set_if_neq(Visibility::Inherited);
        }
        None => {
            shown.set_if_neq(Visibility::Hidden);
        }
    }
}

/// Moves each particle along its flow, each tendril's segments along its path and each strand
/// between its two nodes. A part whose path or nodes are not placed is hidden.
#[expect(
    clippy::cast_precision_loss,
    reason = "the segments of a tendril are few"
)]
pub(crate) fn place(
    paths: Res<FlowPaths>,
    positions: Res<LayoutPositions>,
    time: Res<Time>,
    mut particles: Particles,
    mut segments: Segments,
    mut threads: Threads,
) {
    let seconds = time.elapsed_secs();
    for (particle, part) in &mut particles {
        let placed = paths
            .0
            .get(&particle.flow)
            .and_then(|path| {
                along_path(
                    path,
                    visuals::particle_place(seconds, particle.index, particle.count),
                )
            })
            .map(|at| Transform::from_translation(at).with_scale(Vec3::splat(particle.radius)));
        put(part, placed);
    }
    for (segment, part) in &mut segments {
        let placed = paths.0.get(&segment.flow).and_then(|path| {
            let (from, to) = (path.get(segment.segment)?, path.get(segment.segment + 1)?);
            let along = (segment.segment as f32 + 0.5) / TENDRIL_SEGMENTS as f32;
            scene::rod_transform(*from, *to, visuals::tendril_radius(segment.radius, along))
        });
        put(part, placed);
    }
    for (thread, part) in &mut threads {
        let placed = positions
            .nodes
            .get(&thread.from)
            .zip(positions.nodes.get(&thread.to))
            .and_then(|(from, to)| scene::rod_transform(*from, *to, thread.radius));
        put(part, placed);
    }
}

/// Registers the living parts' assets and paths. The scene runs [`spawn`], [`trace`] and
/// [`place`] in its own chain, after its own parts.
pub(crate) fn install(app: &mut App) {
    app.init_resource::<FlowPaths>().add_systems(Startup, setup);
}

#[cfg(test)]
#[path = "living_tests.rs"]
mod tests;
