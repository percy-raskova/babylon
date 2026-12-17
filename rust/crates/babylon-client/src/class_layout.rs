//! A deterministic 3D force layout of a hypergraph, driven by Rapier.
//!
//! The layout is a drawn thing only. It reads a [`LayoutGraph`], which a screen fills from a
//! committed read, and writes [`LayoutPositions`] for that screen to draw. It never reads or
//! writes hashed world state.
//!
//! Each node is a ball that cannot pass through another ball. Each hyperedge is a hub that
//! holds its members on springs, so one model serves a link of two nodes and a production
//! relation of many. Every pair of nodes repels, and a weak pull keeps the whole near the
//! origin. Where the settings give a class ring, each class is held still at its own point of
//! a ring, and the other nodes settle among the classes they are joined to: a graph in which
//! every class shares a relation with every other node does not fold its classes into one
//! point. Equal graphs give equal positions, bit for bit: the first positions come from a
//! hash of the ids, each step has a fixed length, the bodies enter Rapier in id order, and
//! no clock or random source is read.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt::{Display, Formatter, Result as FmtResult};

use bevy::ecs::schedule::{ScheduleLabel, SingleThreadedExecutor};
use bevy::prelude::*;
use bevy_rapier3d::prelude::{
    AdditionalMassProperties, Collider, ColliderMassProperties, Damping, ExternalForce, Friction,
    ImpulseJoint, LockedAxes, NoUserData, PhysicsSet, RapierConfiguration, RapierContextEntityLink,
    RapierContextInitialization, RapierContextSimulation, RapierPhysicsPlugin, Restitution,
    RigidBody, Sleeping, SpringJointBuilder, TimestepMode, Velocity,
};

/// The length of one layout step in seconds. The wall clock never changes it.
pub const STEP_SECONDS: f32 = 1.0 / 60.0;

/// The mass of each body. Equal masses keep the forces of the layout comparable.
const BODY_MASS: f32 = 1.0;

/// What a node of the layout stands for. The layout carries it for the scene to read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NodeKind {
    /// A class of households.
    Class,
    /// A group of the workforce that a class works in.
    WorkforceGroup,
    /// A named owner that a class is linked to.
    Owner,
    /// The owners too small to name, as one node.
    OtherOwners,
}

/// One node of a layout graph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutNode {
    /// The stable id of the node. The first position of the node comes from it.
    pub id: String,
    /// What the node stands for.
    pub kind: NodeKind,
    /// The size weight of the node, such as its households. It sets the radius.
    pub size: u64,
}

/// One hyperedge of a layout graph: a relation that joins one or more nodes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutEdge {
    /// The stable id of the hyperedge.
    pub id: String,
    /// The ids of the nodes that the hyperedge joins.
    pub members: Vec<String>,
    /// The weight of the relation. A heavier hyperedge pulls its members closer.
    pub weight: u64,
}

/// Why a set of nodes and hyperedges is not a layout graph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayoutGraphError {
    /// Two nodes have this id.
    RepeatedNode {
        /// The id that two nodes have.
        node: String,
    },
    /// Two hyperedges have this id.
    RepeatedEdge {
        /// The id that two hyperedges have.
        edge: String,
    },
    /// A hyperedge joins no node.
    EmptyEdge {
        /// The hyperedge with no member.
        edge: String,
    },
    /// A hyperedge names a node that the graph does not have.
    UnknownMember {
        /// The hyperedge that names the node.
        edge: String,
        /// The id with no node.
        member: String,
    },
    /// A hyperedge names one node twice.
    RepeatedMember {
        /// The hyperedge that names the node twice.
        edge: String,
        /// The id named twice.
        member: String,
    },
}

impl Display for LayoutGraphError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::RepeatedNode { node } => write!(formatter, "two nodes have the id {node:?}"),
            Self::RepeatedEdge { edge } => {
                write!(formatter, "two hyperedges have the id {edge:?}")
            }
            Self::EmptyEdge { edge } => write!(formatter, "hyperedge {edge:?} joins no node"),
            Self::UnknownMember { edge, member } => {
                write!(
                    formatter,
                    "hyperedge {edge:?} names the unknown node {member:?}"
                )
            }
            Self::RepeatedMember { edge, member } => {
                write!(
                    formatter,
                    "hyperedge {edge:?} names the node {member:?} twice"
                )
            }
        }
    }
}

impl Error for LayoutGraphError {}

/// The hypergraph that the layout places. Replace the resource to lay out another graph.
///
/// The graph keeps its nodes and hyperedges in id order, so the order of the input never
/// reaches the layout.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct LayoutGraph {
    nodes: BTreeMap<String, LayoutNode>,
    edges: BTreeMap<String, LayoutEdge>,
}

impl LayoutGraph {
    /// Builds a graph from nodes and hyperedges in any order.
    ///
    /// # Errors
    ///
    /// Returns a [`LayoutGraphError`] when two nodes or two hyperedges share an id, or when a
    /// hyperedge has no member, names an unknown node or names one node twice.
    pub fn try_new(
        nodes: impl IntoIterator<Item = LayoutNode>,
        edges: impl IntoIterator<Item = LayoutEdge>,
    ) -> Result<Self, LayoutGraphError> {
        let mut graph = Self::default();
        for node in nodes {
            if let Some(repeated) = graph.nodes.insert(node.id.clone(), node) {
                return Err(LayoutGraphError::RepeatedNode { node: repeated.id });
            }
        }
        for edge in edges {
            graph.check_members(&edge)?;
            if let Some(repeated) = graph.edges.insert(edge.id.clone(), edge) {
                return Err(LayoutGraphError::RepeatedEdge { edge: repeated.id });
            }
        }
        Ok(graph)
    }

    fn check_members(&self, edge: &LayoutEdge) -> Result<(), LayoutGraphError> {
        if edge.members.is_empty() {
            return Err(LayoutGraphError::EmptyEdge {
                edge: edge.id.clone(),
            });
        }
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        for member in &edge.members {
            if !self.nodes.contains_key(member) {
                return Err(LayoutGraphError::UnknownMember {
                    edge: edge.id.clone(),
                    member: member.clone(),
                });
            }
            if !seen.insert(member) {
                return Err(LayoutGraphError::RepeatedMember {
                    edge: edge.id.clone(),
                    member: member.clone(),
                });
            }
        }
        Ok(())
    }

    /// The nodes in id order.
    pub fn nodes(&self) -> impl Iterator<Item = &LayoutNode> {
        self.nodes.values()
    }

    /// The hyperedges in id order.
    pub fn edges(&self) -> impl Iterator<Item = &LayoutEdge> {
        self.edges.values()
    }

    /// Whether the graph has no node.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    fn largest_size(&self) -> u64 {
        self.nodes().map(|node| node.size).max().unwrap_or(0)
    }

    fn heaviest_weight(&self) -> u64 {
        self.edges().map(|edge| edge.weight).max().unwrap_or(0)
    }
}

/// What the layout does once it has settled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AfterSettling {
    /// Stop stepping. The positions stay as they are.
    #[default]
    Rest,
    /// Keep stepping, one step for each fixed tick of the application.
    StayLive,
}

/// The numbers of the layout. Each is a display constant: none is a game value.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct LayoutSettings {
    /// The radius of a node of size zero.
    pub min_radius: f32,
    /// The radius of the largest node of the graph.
    pub max_radius: f32,
    /// The gap that the colliders keep between the surfaces of two nodes.
    pub clearance: f32,
    /// Half the side of the cube that holds the first positions.
    pub spread: f32,
    /// The strength of the repulsion between two nodes.
    pub repulsion: f32,
    /// The distance below which the repulsion stops growing.
    pub repulsion_floor: f32,
    /// The strength of the pull of each node towards the origin, for each unit of distance.
    pub centring: f32,
    /// The linear damping of each body.
    pub linear_damping: f32,
    /// The radius of the ring that holds the classes still and apart; `None` lets a class
    /// move like any other node.
    pub class_ring: Option<f32>,
    /// The axis the class ring turns about. The ring lies in the plane square to it.
    pub class_ring_axis: Vec3,
    /// The gap between a member and its hub for the lightest hyperedge.
    pub loose_gap: f32,
    /// The gap between a member and its hub for the heaviest hyperedge.
    pub tight_gap: f32,
    /// The stiffness of the springs of the lightest hyperedge.
    pub soft_stiffness: f32,
    /// The stiffness of the springs of the heaviest hyperedge.
    pub firm_stiffness: f32,
    /// The damping of a spring as a share of its critical damping.
    pub spring_damping_ratio: f32,
    /// The mean kinetic energy of a body below which the layout is calm.
    pub calm_energy: f32,
    /// The number of calm steps in a row that make the layout settled.
    pub calm_steps: u32,
    /// The number of steps after which the layout stops trying to settle.
    pub settle_step_limit: u32,
    /// The most steps that one frame runs while the layout settles.
    pub steps_per_frame: u32,
    /// What the layout does once it has settled.
    pub after_settling: AfterSettling,
}

impl Default for LayoutSettings {
    fn default() -> Self {
        Self {
            min_radius: 0.4,
            max_radius: 1.6,
            clearance: 0.2,
            spread: 10.0,
            repulsion: 40.0,
            repulsion_floor: 0.5,
            centring: 2.0,
            linear_damping: 2.0,
            class_ring: None,
            class_ring_axis: Vec3::Y,
            loose_gap: 1.2,
            tight_gap: 0.3,
            soft_stiffness: 6.0,
            firm_stiffness: 24.0,
            spring_damping_ratio: 0.7,
            calm_energy: 3.0e-4,
            calm_steps: 20,
            settle_step_limit: 3000,
            steps_per_frame: 30,
            after_settling: AfterSettling::Rest,
        }
    }
}

/// The spring between a hub and one member.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpringParameters {
    /// The distance between the hub and the centre of the member at rest.
    pub rest_length: f32,
    /// The force of the spring for each unit of stretch.
    pub stiffness: f32,
    /// The force of the spring for each unit of speed along it.
    pub damping: f32,
}

/// How far the layout is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LayoutPhase {
    /// The graph has no node, so there is nothing to place.
    #[default]
    Empty,
    /// The layout steps towards rest.
    Settling,
    /// The layout came to rest and stopped.
    Settled,
    /// The layout came to rest and keeps stepping.
    Live,
    /// The layout reached the step limit before it came to rest, and stopped.
    Unsettled,
}

/// The progress of the layout of the current graph.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct LayoutProgress {
    /// How far the layout is.
    pub phase: LayoutPhase,
    /// The number of steps run for the current graph.
    pub steps: u32,
    /// The mean kinetic energy of a body after the last step.
    pub kinetic_energy: f32,
    /// The number of calm steps in a row up to the last step.
    pub calm_streak: u32,
}

impl LayoutProgress {
    /// Whether the layout came to rest: the mean kinetic energy of its bodies stayed below the
    /// calm threshold for the settings' number of steps.
    #[must_use]
    pub fn is_settled(&self) -> bool {
        matches!(self.phase, LayoutPhase::Settled | LayoutPhase::Live)
    }
}

/// Where the layout put each node and each hub after the last step.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct LayoutPositions {
    /// The centre of each node, by node id.
    pub nodes: BTreeMap<String, Vec3>,
    /// The radius of each node, by node id.
    pub radii: BTreeMap<String, f32>,
    /// The centre of each hyperedge's hub, by hyperedge id.
    pub hubs: BTreeMap<String, Vec3>,
}

/// The first position of a body, from a hash of its id.
///
/// The position lies in the cube of half-side `spread` around the origin. It depends on the
/// bytes of the id only.
#[must_use]
pub fn seed_position(id: &str, spread: f32) -> Vec3 {
    let hash = id_hash(id);
    Vec3::new(
        seed_coordinate(hash, 1) * spread,
        seed_coordinate(hash, 2) * spread,
        seed_coordinate(hash, 3) * spread,
    )
}

/// The point of the class ring for each class of `graph`, by node id.
///
/// The classes stand at equal angles around the ring in the plane square to the settings'
/// axis, in id order. The first stands along the axis crossed with +X, or along +X
/// when the axis is +Y or -Y. The map is empty when the settings give no ring.
#[must_use]
pub fn class_ring_points(graph: &LayoutGraph, settings: &LayoutSettings) -> BTreeMap<String, Vec3> {
    let Some(radius) = settings.class_ring else {
        return BTreeMap::new();
    };
    let classes: Vec<&LayoutNode> = graph
        .nodes()
        .filter(|node| node.kind == NodeKind::Class)
        .collect();
    let (first, second) = ring_basis(settings.class_ring_axis);
    let mut points = BTreeMap::new();
    let mut turn = 0.0_f32;
    let step = std::f32::consts::TAU / ring_count(classes.len());
    for node in classes {
        let (along, across) = (radius * turn.cos(), radius * turn.sin());
        points.insert(
            node.id.clone(),
            Vec3::new(
                first.x * along + second.x * across,
                first.y * along + second.y * across,
                first.z * along + second.z * across,
            ),
        );
        turn += step;
    }
    points
}

/// Two unit directions square to each other and to `axis`, which span the plane of the ring.
fn ring_basis(axis: Vec3) -> (Vec3, Vec3) {
    let axis = axis.try_normalize().unwrap_or(Vec3::Y);
    let first = Vec3::Y.cross(axis).try_normalize().unwrap_or(Vec3::X);
    (first, axis.cross(first))
}

/// The number of classes as the divisor of a full turn; one for no class.
#[expect(
    clippy::cast_precision_loss,
    reason = "a graph has a handful of classes, far below the 24 bits of an f32"
)]
fn ring_count(classes: usize) -> f32 {
    classes.max(1) as f32
}

/// The 64-bit FNV-1a hash of the bytes of an id.
fn id_hash(id: &str) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = OFFSET_BASIS;
    for &byte in id.as_bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(PRIME);
    }
    hash
}

/// One coordinate from -1 up to 1, from a hash and the number of the axis.
///
/// The hash is mixed with the `SplitMix64` finalizer, so ids that differ in one byte do not
/// start side by side. The top 16 bits of the mix become the coordinate, which an `f32` holds
/// exactly.
fn seed_coordinate(hash: u64, axis: u64) -> f32 {
    const STREAM: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut mixed = hash.wrapping_add(axis.wrapping_mul(STREAM));
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    mixed ^= mixed >> 31;
    let top = u16::try_from(mixed >> 48).expect("a 64-bit value has 16 bits above bit 48");
    f32::from(top) / 32_768.0 - 1.0
}

/// The radius of a node of `size` in a graph whose largest node has size `largest`.
///
/// The radius grows with the square root of the size, so the area of the drawn disc follows
/// the size. It stays between the settings' least and greatest radius.
#[must_use]
pub fn node_radius(size: u64, largest: u64, settings: &LayoutSettings) -> f32 {
    let share = root_share(size, largest);
    settings.min_radius + (settings.max_radius - settings.min_radius) * share
}

/// The square root of `part / whole`, from 0 to 1. It is 0 when `whole` is 0.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "a display share needs no more than the 24 bits of an f32, and it lies in 0..=1"
)]
fn root_share(part: u64, whole: u64) -> f32 {
    if whole == 0 {
        return 0.0;
    }
    let share = (part.min(whole) as f64 / whole as f64).sqrt();
    share as f32
}

/// The force that pushes the body at `on` away from the body at `other`.
///
/// The force falls with the square of the distance, as between two charges whose product is
/// `charge`. It stops growing below the settings' floor distance. Two bodies at one point
/// get no force: their colliders part them first.
#[must_use]
pub fn repulsion_force(on: Vec3, other: Vec3, charge: f32, settings: &LayoutSettings) -> Vec3 {
    let (x, y, z) = (on.x - other.x, on.y - other.y, on.z - other.z);
    let distance_squared = x * x + y * y + z * z;
    if distance_squared <= 0.0 {
        return Vec3::ZERO;
    }
    let distance = distance_squared.sqrt();
    let floor_squared = settings.repulsion_floor * settings.repulsion_floor;
    let magnitude = settings.repulsion * charge / distance_squared.max(floor_squared);
    Vec3::new(
        x / distance * magnitude,
        y / distance * magnitude,
        z / distance * magnitude,
    )
}

/// The force that pulls the body at `position` towards the origin.
#[must_use]
pub fn centring_force(position: Vec3, settings: &LayoutSettings) -> Vec3 {
    Vec3::new(
        -settings.centring * position.x,
        -settings.centring * position.y,
        -settings.centring * position.z,
    )
}

/// The spring between a hub and a member of radius `member_radius`, for a hyperedge of
/// `weight` in a graph whose heaviest hyperedge has weight `heaviest`.
///
/// A heavier hyperedge has a stiffer and shorter spring. The rest length never brings the
/// hub inside the member.
#[must_use]
pub fn spring_parameters(
    weight: u64,
    heaviest: u64,
    member_radius: f32,
    settings: &LayoutSettings,
) -> SpringParameters {
    let share = root_share(weight, heaviest);
    let stiffness =
        settings.soft_stiffness + (settings.firm_stiffness - settings.soft_stiffness) * share;
    let gap = settings.loose_gap + (settings.tight_gap - settings.loose_gap) * share;
    let critical_damping = 2.0 * (stiffness.max(0.0) * BODY_MASS).sqrt();
    SpringParameters {
        rest_length: member_radius + gap.max(0.0),
        stiffness,
        damping: settings.spring_damping_ratio * critical_damping,
    }
}

/// The mean kinetic energy of bodies of the layout's one mass that move at `velocities`.
///
/// The mean, not the sum, is what the layout holds against its calm threshold, so a large
/// graph and a small one come to rest at the same speed of their bodies. No body has no
/// energy.
#[must_use]
pub fn mean_kinetic_energy(velocities: impl IntoIterator<Item = Vec3>) -> f32 {
    let mut energy = 0.0_f32;
    let mut bodies = 0.0_f32;
    for velocity in velocities {
        let speed_squared =
            velocity.x * velocity.x + velocity.y * velocity.y + velocity.z * velocity.z;
        energy += 0.5 * BODY_MASS * speed_squared;
        bodies += 1.0;
    }
    if bodies == 0.0 {
        return 0.0;
    }
    energy / bodies
}

/// The schedule that runs one step of the layout. Rapier's systems live in it.
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct LayoutStep;

/// An entity of the layout of the current graph: its physics world, a node or a hub. Each
/// new graph replaces them all. A spring is a child of its hub and leaves with it.
#[derive(Component)]
struct LayoutPart;

/// The body of one node.
#[derive(Component)]
struct NodeBody {
    id: String,
    radius: f32,
}

/// The body at the centre of one hyperedge.
#[derive(Component)]
struct HubBody {
    id: String,
}

/// The systems that rebuild the layout and settle it each frame. A system that draws
/// [`LayoutPositions`] orders itself after this set, or it may draw last frame's positions.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LayoutSystems;

/// Lays the [`LayoutGraph`] resource out with Rapier and writes [`LayoutPositions`].
///
/// The plugin adds Rapier's plugin to the application, so no other plugin can add it. Rapier
/// runs in the [`LayoutStep`] schedule only, with a fixed step and no default physics world.
/// The layout's bodies live in a physics world of their own, which the plugin replaces with
/// each new graph, so what was laid out before never reaches the positions. A later use of
/// Rapier makes its own physics world and links its bodies to it. It then shares this
/// schedule and its fixed step.
///
/// The application must have Bevy's `TransformPlugin`, which `DefaultPlugins` holds: Rapier
/// reads and writes each body's `Transform`.
///
/// While the layout settles, each frame runs up to
/// [`steps_per_frame`](LayoutSettings::steps_per_frame) steps. The number of steps to rest
/// depends on the graph and the settings only, never on the frame rate.
pub struct HypergraphLayoutPlugin;

impl Plugin for HypergraphLayoutPlugin {
    fn build(&self, app: &mut App) {
        let mut step = Schedule::new(LayoutStep);
        step.set_executor(SingleThreadedExecutor::new());
        app.add_schedule(step)
            .add_plugins(
                RapierPhysicsPlugin::<NoUserData>::default()
                    .with_custom_initialization(
                        RapierContextInitialization::NoAutomaticRapierContext,
                    )
                    .in_schedule(LayoutStep),
            )
            .insert_resource(TimestepMode::Fixed {
                dt: STEP_SECONDS,
                substeps: 1,
            })
            .init_resource::<LayoutGraph>()
            .init_resource::<LayoutSettings>()
            .init_resource::<LayoutProgress>()
            .init_resource::<LayoutPositions>()
            .add_systems(
                LayoutStep,
                (
                    apply_forces.before(PhysicsSet::SyncBackend),
                    record_step.after(PhysicsSet::Writeback),
                ),
            )
            .add_systems(Update, (rebuild, settle).chain().in_set(LayoutSystems))
            .add_systems(FixedUpdate, stay_live);
    }
}

/// Replaces the physics world when the graph or the settings change.
fn rebuild(
    mut commands: Commands,
    graph: Res<LayoutGraph>,
    settings: Res<LayoutSettings>,
    old: Query<Entity, With<LayoutPart>>,
    mut progress: ResMut<LayoutProgress>,
    mut positions: ResMut<LayoutPositions>,
) {
    if !graph.is_changed() && !settings.is_changed() {
        return;
    }
    for entity in &old {
        commands.entity(entity).try_despawn();
    }
    *positions = LayoutPositions::default();
    *progress = LayoutProgress::default();
    if graph.is_empty() {
        return;
    }
    progress.phase = LayoutPhase::Settling;
    let world = spawn_world(&mut commands);
    let nodes = spawn_nodes(&mut commands, world, &graph, &settings, &mut positions);
    spawn_hubs(
        &mut commands,
        world,
        &graph,
        &settings,
        &nodes,
        &mut positions,
    );
}

fn spawn_world(commands: &mut Commands) -> RapierContextEntityLink {
    let configuration = RapierConfiguration {
        gravity: Vec3::ZERO,
        ..RapierConfiguration::new(1.0)
    };
    let world = commands.spawn((
        LayoutPart,
        RapierContextSimulation::default(),
        configuration,
    ));
    RapierContextEntityLink(world.id())
}

/// A node as the hubs need it: its entity, where it starts and how large it is.
#[derive(Clone, Copy)]
struct PlacedNode {
    entity: Entity,
    seed: Vec3,
    radius: f32,
}

/// Spawns one ball for each node, in id order, and returns them by id.
fn spawn_nodes<'graph>(
    commands: &mut Commands,
    world: RapierContextEntityLink,
    graph: &'graph LayoutGraph,
    settings: &LayoutSettings,
    positions: &mut LayoutPositions,
) -> BTreeMap<&'graph str, PlacedNode> {
    let largest = graph.largest_size();
    let ring = class_ring_points(graph, settings);
    let mut placed = BTreeMap::new();
    for node in graph.nodes() {
        let radius = node_radius(node.size, largest, settings);
        let held = ring.get(&node.id).copied();
        let seed = held.unwrap_or_else(|| seed_position(&node.id, settings.spread));
        let mut body = commands.spawn((
            LayoutPart,
            NodeBody {
                id: node.id.clone(),
                radius,
            },
            world,
            Transform::from_translation(seed),
            // The collider is larger than the drawn sphere by half the clearance, so two
            // drawn spheres stay apart when the solver lets two colliders sink a little.
            Collider::ball(radius + settings.clearance * 0.5),
            ColliderMassProperties::Mass(BODY_MASS),
            Friction::coefficient(0.0),
            Restitution::coefficient(0.0),
            ExternalForce::default(),
            moving_body(settings),
        ));
        if held.is_some() {
            // A class on the ring stays at its point. The springs of its hyperedges pull the
            // other nodes towards it, and it pulls nothing.
            body.insert(RigidBody::Fixed);
        }
        let entity = body.id();
        positions.nodes.insert(node.id.clone(), seed);
        positions.radii.insert(node.id.clone(), radius);
        placed.insert(
            node.id.as_str(),
            PlacedNode {
                entity,
                seed,
                radius,
            },
        );
    }
    placed
}

/// What a node and a hub share: a body that moves, does not turn and does not sleep.
fn moving_body(settings: &LayoutSettings) -> impl Bundle {
    (
        RigidBody::Dynamic,
        LockedAxes::ROTATION_LOCKED,
        Damping {
            linear_damping: settings.linear_damping,
            angular_damping: 0.0,
        },
        Velocity::zero(),
        Sleeping::disabled(),
    )
}

/// Spawns one hub for each hyperedge, in id order, with a spring to each member.
fn spawn_hubs(
    commands: &mut Commands,
    world: RapierContextEntityLink,
    graph: &LayoutGraph,
    settings: &LayoutSettings,
    nodes: &BTreeMap<&str, PlacedNode>,
    positions: &mut LayoutPositions,
) {
    let heaviest = graph.heaviest_weight();
    for edge in graph.edges() {
        let members: Vec<PlacedNode> = edge
            .members
            .iter()
            .map(|member| {
                *nodes
                    .get(member.as_str())
                    .expect("a graph holds each member it names")
            })
            .collect();
        let start = hub_start(&edge.id, &members, settings);
        let hub = commands
            .spawn((
                LayoutPart,
                HubBody {
                    id: edge.id.clone(),
                },
                world,
                Transform::from_translation(start),
                AdditionalMassProperties::Mass(BODY_MASS),
                moving_body(settings),
            ))
            .id();
        positions.hubs.insert(edge.id.clone(), start);
        for member in members {
            let spring = spring_parameters(edge.weight, heaviest, member.radius, settings);
            let joint =
                SpringJointBuilder::new(spring.rest_length, spring.stiffness, spring.damping);
            commands.spawn((world, ChildOf(hub), ImpulseJoint::new(member.entity, joint)));
        }
    }
}

/// Where a hub starts: the mean of its members, moved a little by its own id.
///
/// The move keeps a hub off the centre of a lone member and keeps two hubs of the same
/// members apart, so each spring starts with a direction.
fn hub_start(id: &str, members: &[PlacedNode], settings: &LayoutSettings) -> Vec3 {
    let mut sum = Vec3::ZERO;
    let mut count = 0.0_f32;
    for member in members {
        sum = Vec3::new(
            sum.x + member.seed.x,
            sum.y + member.seed.y,
            sum.z + member.seed.z,
        );
        count += 1.0;
    }
    let nudge = seed_position(id, settings.min_radius);
    Vec3::new(
        sum.x / count + nudge.x,
        sum.y / count + nudge.y,
        sum.z / count + nudge.z,
    )
}

/// Sets the force on each node for the next step: the repulsion of every other node and the
/// pull to the origin.
fn apply_forces(
    settings: Res<LayoutSettings>,
    mut nodes: Query<(&NodeBody, &Transform, &mut ExternalForce)>,
) {
    let mut placed: Vec<(&str, Vec3, f32)> = nodes
        .iter()
        .map(|(node, transform, _)| (node.id.as_str(), transform.translation, node.radius))
        .collect();
    placed.sort_unstable_by(|left, right| left.0.cmp(right.0));

    let mut forces: BTreeMap<String, Vec3> = BTreeMap::new();
    for &(id, position, radius) in &placed {
        let mut force = centring_force(position, &settings);
        for &(other_id, other_position, other_radius) in &placed {
            if other_id != id {
                let push =
                    repulsion_force(position, other_position, radius * other_radius, &settings);
                force = Vec3::new(force.x + push.x, force.y + push.y, force.z + push.z);
            }
        }
        forces.insert(id.to_owned(), force);
    }

    for (node, _, mut external) in &mut nodes {
        external.force = forces[&node.id];
    }
}

/// Reads the step that Rapier just ran: the positions, the energy and the phase.
fn record_step(
    settings: Res<LayoutSettings>,
    nodes: Query<(&NodeBody, &Transform, &Velocity)>,
    hubs: Query<(&HubBody, &Transform, &Velocity)>,
    mut progress: ResMut<LayoutProgress>,
    mut positions: ResMut<LayoutPositions>,
) {
    let mut velocities: BTreeMap<(u8, &str), Vec3> = BTreeMap::new();
    for (node, transform, velocity) in &nodes {
        positions
            .nodes
            .insert(node.id.clone(), transform.translation);
        velocities.insert((0, node.id.as_str()), velocity.linear);
    }
    for (hub, transform, velocity) in &hubs {
        positions.hubs.insert(hub.id.clone(), transform.translation);
        velocities.insert((1, hub.id.as_str()), velocity.linear);
    }

    progress.steps += 1;
    progress.kinetic_energy = mean_kinetic_energy(velocities.into_values());
    progress.calm_streak = if progress.kinetic_energy < settings.calm_energy {
        progress.calm_streak + 1
    } else {
        0
    };
    progress.phase = phase_after(&progress, &settings);
}

/// The phase that follows a step.
fn phase_after(progress: &LayoutProgress, settings: &LayoutSettings) -> LayoutPhase {
    match progress.phase {
        LayoutPhase::Settling if progress.calm_streak >= settings.calm_steps => {
            match settings.after_settling {
                AfterSettling::Rest => LayoutPhase::Settled,
                AfterSettling::StayLive => LayoutPhase::Live,
            }
        }
        LayoutPhase::Settling if progress.steps >= settings.settle_step_limit => {
            LayoutPhase::Unsettled
        }
        phase @ (LayoutPhase::Empty
        | LayoutPhase::Settling
        | LayoutPhase::Settled
        | LayoutPhase::Live
        | LayoutPhase::Unsettled) => phase,
    }
}

/// Runs the steps of one frame while the layout settles.
fn settle(world: &mut World) {
    let budget = world.resource::<LayoutSettings>().steps_per_frame;
    for _ in 0..budget {
        if world.resource::<LayoutProgress>().phase != LayoutPhase::Settling {
            return;
        }
        world.run_schedule(LayoutStep);
    }
}

/// Runs one step for each fixed tick once a live layout has settled.
fn stay_live(world: &mut World) {
    if world.resource::<LayoutProgress>().phase == LayoutPhase::Live {
        world.run_schedule(LayoutStep);
    }
}

#[cfg(test)]
#[path = "class_layout_tests.rs"]
mod tests;
