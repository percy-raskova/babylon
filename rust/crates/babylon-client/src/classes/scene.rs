//! The 3D scene of the class hypergraph: its camera, its lights and its drawn parts.
//!
//! The scene draws the [`ClassScene`] of the last reading that held a graph. A class is a
//! translucent hull around a solid core, in the colour of the class. A workforce group and
//! an owner are smaller solid spheres. A hyperedge is a small hub with one rod to each of
//! its members, and a rod is thicker where the member shares more households. Each part
//! follows [`LayoutPositions`] in every frame, so the layout settles on screen.
//!
//! Every part is a child of the graph root, on the scene's render layer. The parts stay
//! spawned: the scene root hides with the workspace, and the graph root hides while words
//! stand in place of the graph (UI-04, UI-07). A new reading replaces the parts only when
//! its scene differs, so an equal reading is not laid out again.
//!
//! The seam for the industry layer: its nodes and hyperedges join the same [`ClassScene`]
//! under a new [`EdgeKind`], [`spawn_parts`] gives them their looks from [`SceneAssets`], and
//! a lit strike path is a second material on the rods of the hyperedges it names.

use bevy::camera::visibility::RenderLayers;
use bevy::camera::Viewport;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::ecs::system::SystemParam;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use babylon_persistence::observer_reader::ClassRelation;

use super::mapping::{ClassScene, EdgeKind, SceneEdge, SceneNode};
use super::{ClassesScene, KNOWN_ONLY_REFUSAL};
use crate::class_graph::read::{self, ClassGraphReading};
use crate::class_layout::{LayoutGraph, LayoutPositions, LayoutSettings, LayoutSystems, NodeKind};
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::navigation::{Navigation, Perspective, Workspace};
use crate::observer_focus::ObserverKeyboardClaim;
use crate::observer_io::ObserverSet;
use crate::observer_map3d::CLASSES_LAYER;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverViewport;
use crate::orbit::{self, OrbitRig, PointerDrag, PointerGesture};

/// The vertical field of view of the camera, in radians.
const FIELD_OF_VIEW: f32 = std::f32::consts::FRAC_PI_4;
/// The room the fitted camera leaves around the layout, as a share of its extent.
const FIT_MARGIN: f32 = 1.15;
/// The extent the camera is fitted to while no layout exists.
const EMPTY_EXTENT: f32 = 10.0;
/// The width over the height of the scene while no viewport is measured.
const UNMEASURED_ASPECT: f32 = 16.0 / 9.0;
/// The nearest and the farthest distance of the camera, as shares of the fitted distance.
const NEAREST: f32 = 0.15;
const FARTHEST: f32 = 3.0;
/// The yaw and the pitch the camera starts from and returns to with Home, in radians.
const HOME_YAW: f32 = 0.6;
const HOME_PITCH: f32 = 0.5;

/// How much of a class hull the eye sees through. The labels and the rods inside stay legible.
const HULL_ALPHA: f32 = 0.22;
/// The radius of the solid core of a class, as a share of the radius of its hull.
const CORE_SHARE: f32 = 0.22;
/// The radius of the hub of the lightest and of the heaviest hyperedge.
const HUB_RADIUS: (f32, f32) = (0.08, 0.2);
/// The radius of the rod of the lightest and of the heaviest membership.
const ROD_RADIUS: (f32, f32) = (0.015, 0.11);

/// The radius of the ring the classes stand on, in the units of the layout.
///
/// Designed, for display only. Each class is joined to nearly every workforce group and
/// owner, so a free layout folds the classes into one point at the centre, their labels on
/// each other and the small hulls inside the large. On the ring each class has its own place,
/// and the groups and the owners settle between the classes they share households with.
const CLASS_RING: f32 = 7.0;

/// The most steps of the layout that one frame runs while the scene settles.
///
/// Designed, for display only: the settle of Wayne's graph takes about 1,900 steps, so the
/// player watches it for about five seconds at sixty frames a second. The steps to rest and
/// the positions at rest do not depend on it.
pub(crate) const SETTLE_STEPS_PER_FRAME: u32 = 6;

/// The systems that draw the reading as the scene. What reads the drawn scene runs after.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ScenePaint;

/// The system that gives the camera its pose. What follows the camera runs after.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ScenePose;

/// The camera of the class hypergraph. It is active only in the workspace.
#[derive(Component)]
pub(crate) struct ClassesCamera;

/// The parent of every drawn part of the graph. It hides while words stand in its place.
#[derive(Component)]
pub(crate) struct GraphRoot;

/// A part that belongs to the drawn scene and leaves when another scene is drawn.
#[derive(Component)]
struct GraphPart;

/// The sphere of one node.
#[derive(Component, Debug, PartialEq, Eq)]
pub(crate) struct NodeBall {
    /// The id of the node in the scene and in the layout.
    pub(crate) id: String,
    /// What the node stands for.
    pub(crate) kind: NodeKind,
}

/// The hub at the centre of one hyperedge.
#[derive(Component, Debug, PartialEq)]
pub(crate) struct EdgeHub {
    /// The id of the hyperedge in the scene and in the layout.
    pub(crate) id: String,
    /// What the hyperedge stands for.
    pub(crate) kind: EdgeKind,
    radius: f32,
}

/// The rod from the hub of a hyperedge to one member.
#[derive(Component, Debug, PartialEq)]
pub(crate) struct EdgeRod {
    /// The id of the hyperedge.
    pub(crate) edge: String,
    /// The id of the member node.
    pub(crate) node: String,
    /// The radius of the rod, from the households the member shares.
    pub(crate) radius: f32,
}

/// Whether the camera follows the fitted distance or holds the pose the player chose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Framing {
    /// The distance follows the extent of the layout, and the target is its centre.
    #[default]
    Fitted,
    /// The player zoomed or panned. Home returns to the fitted pose.
    Held,
}

/// The pose of the camera of the class hypergraph.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub(crate) struct ClassesOrbit {
    pub(crate) rig: OrbitRig,
    /// The greatest distance of the surface of a node from the centre of the layout.
    extent: f32,
    /// The distance at which the whole layout fits the viewport.
    fitted_distance: f32,
    framing: Framing,
}

impl Default for ClassesOrbit {
    fn default() -> Self {
        let fitted_distance = fitted_distance(EMPTY_EXTENT, FIELD_OF_VIEW, UNMEASURED_ASPECT);
        Self {
            rig: OrbitRig::new(Vec3::ZERO, HOME_YAW, HOME_PITCH, fitted_distance),
            extent: EMPTY_EXTENT,
            fitted_distance,
            framing: Framing::Fitted,
        }
    }
}

impl ClassesOrbit {
    /// The home pose at the current fit.
    fn home(self) -> Self {
        Self {
            rig: OrbitRig::new(Vec3::ZERO, HOME_YAW, HOME_PITCH, self.fitted_distance),
            framing: Framing::Fitted,
            ..self
        }
    }

    /// Takes the extent of the layout and the shape of the viewport. A fitted camera follows
    /// them. A held camera keeps its pose inside the new bounds.
    fn frame(&mut self, extent: f32, aspect: f32) {
        self.extent = extent;
        self.fitted_distance = fitted_distance(extent, FIELD_OF_VIEW, aspect);
        if self.framing == Framing::Fitted {
            self.rig.distance = self.fitted_distance;
            self.rig.target = Vec3::ZERO;
        }
        self.bound();
    }

    fn bound(&mut self) {
        self.rig.clamp_distance(
            self.fitted_distance * NEAREST,
            self.fitted_distance * FARTHEST,
        );
        self.rig.clamp_target(Vec2::splat(self.extent));
    }
}

/// The distance at which a sphere of radius `extent` fits a view of this field and shape.
///
/// The narrower of the vertical and the horizontal field decides, and [`FIT_MARGIN`] leaves
/// room around the sphere.
pub(crate) fn fitted_distance(extent: f32, vertical_field: f32, aspect: f32) -> f32 {
    let vertical_half = vertical_field * 0.5;
    let horizontal_half = (vertical_half.tan() * aspect.max(f32::EPSILON)).atan();
    let half = vertical_half.min(horizontal_half);
    extent.max(f32::EPSILON) * FIT_MARGIN / half.sin()
}

/// The greatest distance of the surface of a node from the origin; [`EMPTY_EXTENT`] while
/// the layout holds no node.
pub(crate) fn layout_extent(positions: &LayoutPositions) -> f32 {
    let farthest = positions
        .nodes
        .iter()
        .map(|(id, centre)| centre.length() + positions.radii.get(id).copied().unwrap_or(0.0))
        .fold(0.0_f32, f32::max);
    if farthest > 0.0 {
        farthest
    } else {
        EMPTY_EXTENT
    }
}

/// The scene the workspace draws: the mapping of the last reading that held a graph.
///
/// The scene stays while the workspace is left and while a later read is in flight, so the
/// parts stay spawned and an equal reading changes nothing. It is never shown as the
/// reading of another observation: [`words`] hides the graph while no graph is read.
#[derive(Resource, Debug, Default)]
pub(crate) struct ClassSceneModel {
    scene: Option<ClassScene>,
    /// Why the last reading could not be drawn.
    fault: Option<String>,
    /// A count of the scenes drawn. What depends on the scene rebuilds when it moves.
    revision: u64,
}

impl ClassSceneModel {
    /// The scene to draw; `None` before the first reading and after one that was refused.
    pub(crate) fn scene(&self) -> Option<&ClassScene> {
        self.scene.as_ref()
    }

    /// The count of the scenes drawn.
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }
}

/// The words the workspace shows in place of the graph; `None` while the graph shows.
///
/// The known-only view names its refusal (UI-09). A read in flight, a refused read and a
/// reading that cannot be drawn each name themselves (UI-07). No zero stands in for them.
pub(crate) fn words(
    perspective: Perspective,
    reading: &ClassGraphReading,
    model: &ClassSceneModel,
) -> Option<String> {
    if perspective == Perspective::PlayerKnowledge {
        return Some(KNOWN_ONLY_REFUSAL.into());
    }
    reading.words().or_else(|| model.fault.clone())
}

/// The meshes and the materials of the scene.
#[derive(Resource)]
struct SceneAssets {
    /// A sphere of radius one.
    ball: Handle<Mesh>,
    /// A cylinder of radius one and height one along +Y.
    rod: Handle<Mesh>,
    /// The hull and the core of each class, in declaration order.
    classes: [(Handle<StandardMaterial>, Handle<StandardMaterial>); 6],
    group: Handle<StandardMaterial>,
    owner: Handle<StandardMaterial>,
    workforce_edge: Handle<StandardMaterial>,
    ownership_edge: Handle<StandardMaterial>,
}

impl SceneAssets {
    fn class(
        &self,
        relation: ClassRelation,
    ) -> &(Handle<StandardMaterial>, Handle<StandardMaterial>) {
        let index = ClassRelation::ALL
            .iter()
            .position(|other| *other == relation)
            .expect("ALL holds every relation");
        &self.classes[index]
    }

    fn edge(&self, kind: EdgeKind) -> Handle<StandardMaterial> {
        match kind {
            EdgeKind::Workforce => self.workforce_edge.clone(),
            EdgeKind::Ownership => self.ownership_edge.clone(),
        }
    }
}

/// The colour that names a class.
pub(crate) const fn class_colour(relation: ClassRelation) -> Color {
    match relation {
        ClassRelation::Proletariat => theme::CLASS_PROLETARIAT,
        ClassRelation::LabourAristocracy => theme::CLASS_LABOUR_ARISTOCRACY,
        ClassRelation::LabourReserve => theme::CLASS_LABOUR_RESERVE,
        ClassRelation::Lumpen => theme::CLASS_LUMPEN,
        ClassRelation::Ownership => theme::CLASS_OWNERSHIP,
        ClassRelation::PublicRevenue => theme::CLASS_PUBLIC_REVENUE,
    }
}

/// A translucent shell that glows a little in its own colour, seen from both sides.
fn hull(colour: Color) -> StandardMaterial {
    StandardMaterial {
        base_color: colour.with_alpha(HULL_ALPHA),
        emissive: colour.to_linear() * 0.35,
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.35,
        cull_mode: None,
        double_sided: true,
        ..default()
    }
}

/// A solid body that keeps its colour on its unlit side.
fn solid(colour: Color) -> StandardMaterial {
    StandardMaterial {
        base_color: colour,
        emissive: colour.to_linear() * 0.25,
        perceptual_roughness: 0.6,
        ..default()
    }
}

/// A relation: lighter than a body, so the eye reads the bodies first.
fn relation(colour: Color) -> StandardMaterial {
    StandardMaterial {
        base_color: colour.with_alpha(0.7),
        emissive: colour.to_linear() * 0.15,
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.8,
        ..default()
    }
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let layer = RenderLayers::layer(CLASSES_LAYER);
    let assets = SceneAssets {
        ball: meshes.add(Sphere::new(1.0).mesh().uv(48, 24)),
        rod: meshes.add(Cylinder::new(1.0, 1.0)),
        classes: ClassRelation::ALL.map(|relation| {
            let colour = class_colour(relation);
            (materials.add(hull(colour)), materials.add(solid(colour)))
        }),
        group: materials.add(solid(theme::CLASS_WORKFORCE_GROUP)),
        owner: materials.add(solid(theme::CLASS_OWNER)),
        workforce_edge: materials.add(relation(theme::GRAY)),
        ownership_edge: materials.add(relation(theme::CLASS_OWNER)),
    };
    commands.insert_resource(assets);
    commands
        .spawn((
            ClassesScene,
            DeclaredSurface::new(SurfaceId::ClassHypergraph),
            Transform::default(),
            Visibility::Hidden,
            layer.clone(),
        ))
        .with_children(|scene| {
            scene.spawn((
                GraphRoot,
                Transform::default(),
                Visibility::Hidden,
                layer.clone(),
            ));
            scene.spawn((
                DirectionalLight {
                    color: theme::PAPER,
                    illuminance: 7000.0,
                    ..default()
                },
                Transform::from_xyz(-6.0, 12.0, 8.0).looking_at(Vec3::ZERO, Vec3::Y),
                layer.clone(),
            ));
            scene.spawn((
                DirectionalLight {
                    color: theme::BLUE,
                    illuminance: 2200.0,
                    ..default()
                },
                Transform::from_xyz(8.0, -4.0, -8.0).looking_at(Vec3::ZERO, Vec3::Y),
                layer.clone(),
            ));
        });
    let orbit = ClassesOrbit::default();
    commands.spawn((
        Camera3d::default(),
        // The client ships no tone-mapping tables, so the camera takes the curve that
        // needs none, as the map's camera does.
        Tonemapping::AcesFitted,
        Camera {
            is_active: false,
            clear_color: ClearColorConfig::Custom(theme::INK),
            ..default()
        },
        Projection::Perspective(PerspectiveProjection {
            fov: FIELD_OF_VIEW,
            near: 0.1,
            far: 2000.0,
            ..default()
        }),
        orbit.rig.transform(),
        layer,
        Msaa::Sample4,
        ClassesCamera,
    ));
}

/// Takes the scene of a new reading, and gives the layout its graph when the scene differs.
fn model(
    reading: Res<ClassGraphReading>,
    mut model: ResMut<ClassSceneModel>,
    mut layout: ResMut<LayoutGraph>,
) {
    if !reading.is_changed() {
        return;
    }
    let Some(graph) = reading.graph() else {
        return;
    };
    // The reading also serves the wiki page of a class, which can be of another county. The
    // workspace draws Wayne County alone.
    if graph.county != read::wayne() {
        return;
    }
    let scene = ClassScene::of(graph);
    if model.fault.is_none() && model.scene.as_ref() == Some(&scene) {
        return;
    }
    let revision = model.revision + 1;
    match scene.layout() {
        Ok(next) => {
            // A write restarts the layout, so an equal graph is not written.
            if *layout != next {
                *layout = next;
            }
            *model = ClassSceneModel {
                scene: Some(scene),
                fault: None,
                revision,
            };
        }
        Err(error) => {
            log::error!("class hypergraph: the reading is not a layout graph: {error}");
            if !layout.is_empty() {
                *layout = LayoutGraph::default();
            }
            *model = ClassSceneModel {
                scene: None,
                fault: Some(format!(
                    "The class hypergraph of Wayne County cannot be drawn: {error}."
                )),
                revision,
            };
        }
    }
}

/// The square root of `part / whole`, from 0 to 1; 0 when `whole` is 0.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "a display share needs no more than the 24 bits of an f32, and it lies in 0..=1"
)]
fn root_share(part: u64, whole: u64) -> f32 {
    if whole == 0 {
        return 0.0;
    }
    (part.min(whole) as f64 / whole as f64).sqrt() as f32
}

fn between(range: (f32, f32), share: f32) -> f32 {
    range.0 + (range.1 - range.0) * share
}

/// Replaces the drawn parts when the scene changes.
fn rebuild(
    mut commands: Commands,
    model: Res<ClassSceneModel>,
    assets: Res<SceneAssets>,
    roots: Query<Entity, With<GraphRoot>>,
    parts: Query<Entity, With<GraphPart>>,
) {
    if !model.is_changed() {
        return;
    }
    for part in &parts {
        commands.entity(part).despawn();
    }
    let (Ok(root), Some(scene)) = (roots.single(), model.scene()) else {
        return;
    };
    spawn_parts(&mut commands, root, scene, &assets);
}

/// What every drawn part carries: its place in the scene, hidden until the layout places it.
fn part(root: Entity) -> impl Bundle {
    (
        GraphPart,
        DeclaredSurface::new(SurfaceId::ClassHypergraph),
        Transform::default(),
        Visibility::Hidden,
        RenderLayers::layer(CLASSES_LAYER),
        ChildOf(root),
    )
}

/// Spawns one sphere for each node, and one hub and its rods for each hyperedge.
fn spawn_parts(commands: &mut Commands, root: Entity, scene: &ClassScene, assets: &SceneAssets) {
    for node in &scene.nodes {
        spawn_node(commands, root, node, assets);
    }
    let heaviest_edge = scene
        .edges
        .iter()
        .map(|edge| edge.weight)
        .max()
        .unwrap_or(0);
    let heaviest_spoke = scene
        .edges
        .iter()
        .flat_map(|edge| &edge.spokes)
        .map(|spoke| spoke.households)
        .max()
        .unwrap_or(0);
    for edge in &scene.edges {
        spawn_edge(
            commands,
            root,
            edge,
            (heaviest_edge, heaviest_spoke),
            assets,
        );
    }
}

fn spawn_node(commands: &mut Commands, root: Entity, node: &SceneNode, assets: &SceneAssets) {
    let ball = NodeBall {
        id: node.id.clone(),
        kind: node.kind,
    };
    let Some(relation) = node.class else {
        let material = match node.kind {
            NodeKind::Owner | NodeKind::OtherOwners => assets.owner.clone(),
            NodeKind::Class | NodeKind::WorkforceGroup => assets.group.clone(),
        };
        commands.spawn((
            part(root),
            ball,
            Mesh3d(assets.ball.clone()),
            MeshMaterial3d(material),
        ));
        return;
    };
    let (hull, core) = assets.class(relation);
    commands
        .spawn((
            part(root),
            ball,
            Mesh3d(assets.ball.clone()),
            MeshMaterial3d(hull.clone()),
        ))
        .with_child((
            DeclaredSurface::new(SurfaceId::ClassHypergraph),
            Mesh3d(assets.ball.clone()),
            MeshMaterial3d(core.clone()),
            Transform::from_scale(Vec3::splat(CORE_SHARE)),
            RenderLayers::layer(CLASSES_LAYER),
        ));
}

fn spawn_edge(
    commands: &mut Commands,
    root: Entity,
    edge: &SceneEdge,
    (heaviest_edge, heaviest_spoke): (u64, u64),
    assets: &SceneAssets,
) {
    let material = assets.edge(edge.kind);
    commands.spawn((
        part(root),
        EdgeHub {
            id: edge.id.clone(),
            kind: edge.kind,
            radius: between(HUB_RADIUS, root_share(edge.weight, heaviest_edge)),
        },
        Mesh3d(assets.ball.clone()),
        MeshMaterial3d(material.clone()),
    ));
    for spoke in &edge.spokes {
        commands.spawn((
            part(root),
            EdgeRod {
                edge: edge.id.clone(),
                node: spoke.node.clone(),
                radius: between(ROD_RADIUS, root_share(spoke.households, heaviest_spoke)),
            },
            Mesh3d(assets.rod.clone()),
            MeshMaterial3d(material.clone()),
        ));
    }
}

/// Shows the graph only while no words stand in its place.
fn show_graph(
    position: Navigation,
    reading: Res<ClassGraphReading>,
    model: Res<ClassSceneModel>,
    mut roots: Query<&mut Visibility, With<GraphRoot>>,
) {
    let next = if words(position.perspective(), &reading, &model).is_none() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut shown in &mut roots {
        shown.set_if_neq(next);
    }
}

/// The transform of a rod of this radius from `hub` to `member`; `None` when the two meet.
pub(crate) fn rod_transform(hub: Vec3, member: Vec3, radius: f32) -> Option<Transform> {
    let span = member - hub;
    let length = span.length();
    if length <= f32::EPSILON || !length.is_finite() {
        return None;
    }
    Some(Transform {
        translation: hub + span * 0.5,
        rotation: Quat::from_rotation_arc(Vec3::Y, span / length),
        scale: Vec3::new(radius, length, radius),
    })
}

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

type Placed = (&'static mut Transform, &'static mut Visibility);
type Balls<'w, 's> =
    Query<'w, 's, (&'static NodeBall, Placed), (Without<EdgeHub>, Without<EdgeRod>)>;
type Hubs<'w, 's> =
    Query<'w, 's, (&'static EdgeHub, Placed), (Without<NodeBall>, Without<EdgeRod>)>;
type Rods<'w, 's> =
    Query<'w, 's, (&'static EdgeRod, Placed), (Without<NodeBall>, Without<EdgeHub>)>;

/// Moves each part to where the layout put it. A part the layout has not placed is hidden.
fn place(positions: Res<LayoutPositions>, mut balls: Balls, mut hubs: Hubs, mut rods: Rods) {
    for (ball, part) in &mut balls {
        let placed = positions
            .nodes
            .get(&ball.id)
            .zip(positions.radii.get(&ball.id))
            .map(|(centre, radius)| {
                Transform::from_translation(*centre).with_scale(Vec3::splat(*radius))
            });
        put(part, placed);
    }
    for (hub, part) in &mut hubs {
        let placed = positions
            .hubs
            .get(&hub.id)
            .map(|centre| Transform::from_translation(*centre).with_scale(Vec3::splat(hub.radius)));
        put(part, placed);
    }
    for (rod, part) in &mut rods {
        let placed = positions
            .hubs
            .get(&rod.edge)
            .zip(positions.nodes.get(&rod.node))
            .and_then(|(hub, member)| rod_transform(*hub, *member, rod.radius));
        put(part, placed);
    }
}

#[derive(SystemParam)]
struct Pointer<'w, 's> {
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    viewport: Res<'w, ObserverViewport>,
    mouse: Res<'w, ButtonInput<MouseButton>>,
    motion: Res<'w, AccumulatedMouseMotion>,
    scroll: Res<'w, AccumulatedMouseScroll>,
}

impl Pointer<'_, '_> {
    /// What the pointer asks of the camera; `None` while it is outside the scene.
    fn gesture(&self) -> Option<PointerGesture> {
        let cursor = self.windows.single().ok()?.cursor_position()?;
        self.viewport.0?.contains(cursor).then(|| PointerGesture {
            drag: PointerDrag {
                turns: self.mouse.pressed(MouseButton::Right),
                pans: self.mouse.pressed(MouseButton::Middle),
            },
            motion: self.motion.delta,
            wheel: orbit::wheel_zoom(&self.scroll),
        })
    }
}

/// Turns the pointer and the keys into the camera's pose, as the map does: right-drag
/// turns, middle-drag pans, the wheel and the equals and minus keys zoom, W, A, S and D
/// turn, and Home returns to the fitted pose.
fn steer(
    position: Navigation,
    pointer: Pointer,
    keys: Res<ButtonInput<KeyCode>>,
    claim: Option<Res<ObserverKeyboardClaim>>,
    time: Res<Time>,
    mut orbit: ResMut<ClassesOrbit>,
) {
    if position.workspace() != Some(Workspace::Classes) || !position.world_clear() {
        return;
    }
    let mut next = *orbit;
    let keyboard = !claim.is_some_and(|claim| claim.blocks_world_shortcuts());
    if keyboard && keys.just_pressed(KeyCode::Home) {
        next = next.home();
    }
    let before = next.rig;
    if keyboard {
        next.rig = next.rig.with_keys(&keys, time.delta_secs().min(0.1));
    }
    if let Some(gesture) = pointer.gesture() {
        next.rig = next.rig.with_pointer(gesture);
    }
    // A turn keeps the fit. A zoom or a pan is the player's own framing.
    if next.rig.distance.to_bits() != before.distance.to_bits() || next.rig.target != before.target
    {
        next.framing = Framing::Held;
    }
    next.bound();
    // A write marks the resource changed, so the pose is written only when it moves.
    if *orbit != next {
        *orbit = next;
    }
}

/// The part of the window the camera draws to, in physical pixels.
fn physical_viewport(rect: Rect, window: &Window) -> Viewport {
    Viewport {
        physical_position: (rect.min * window.scale_factor()).as_uvec2(),
        physical_size: (rect.size() * window.scale_factor()).as_uvec2(),
        ..default()
    }
}

/// Keeps the camera on its pose and its viewport, and active only in the workspace.
fn sync_camera(
    position: Navigation,
    viewport: Res<ObserverViewport>,
    windows: Query<&Window, With<PrimaryWindow>>,
    positions: Res<LayoutPositions>,
    mut orbit: ResMut<ClassesOrbit>,
    mut cameras: Query<(&mut Camera, &mut Transform), With<ClassesCamera>>,
) {
    let Ok((mut camera, mut transform)) = cameras.single_mut() else {
        return;
    };
    let active = position.workspace() == Some(Workspace::Classes);
    if camera.is_active != active {
        camera.is_active = active;
    }
    let rect = viewport
        .0
        .filter(|rect| rect.width() >= 1.0 && rect.height() >= 1.0);
    if let (Some(rect), Ok(window)) = (rect, windows.single()) {
        let next = physical_viewport(rect, window);
        if camera.viewport.as_ref().is_none_or(|old| {
            old.physical_position != next.physical_position
                || old.physical_size != next.physical_size
        }) {
            camera.viewport = Some(next);
        }
    }
    let aspect = rect.map_or(UNMEASURED_ASPECT, |rect| rect.width() / rect.height());
    let mut next = *orbit;
    next.frame(layout_extent(&positions), aspect);
    if *orbit != next {
        *orbit = next;
    }
    transform.set_if_neq(orbit.rig.transform());
}

/// Registers the scene: its root, its camera, and the systems that draw the reading.
pub(crate) fn install(app: &mut App) {
    app.init_resource::<ClassSceneModel>()
        .init_resource::<ClassesOrbit>()
        .init_resource::<ObserverViewport>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<AccumulatedMouseMotion>()
        .init_resource::<AccumulatedMouseScroll>()
        .insert_resource(LayoutSettings {
            steps_per_frame: SETTLE_STEPS_PER_FRAME,
            class_ring: Some(CLASS_RING),
            // The ring faces the camera's home pose, so the classes stand round the groups
            // and the owners on screen, and no class hides behind them.
            class_ring_axis: OrbitRig::new(Vec3::ZERO, HOME_YAW, HOME_PITCH, 1.0)
                .transform()
                .translation,
            ..default()
        })
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            steer.after(ObserverSet::Input).before(ObserverSet::Paint),
        )
        .add_systems(
            Update,
            (model, rebuild, show_graph, place.after(LayoutSystems))
                .chain()
                .in_set(ScenePaint)
                .in_set(ObserverSet::Paint),
        )
        .add_systems(
            Update,
            sync_camera
                .in_set(ScenePose)
                .after(ObserverSet::Paint)
                .after(LayoutSystems),
        );
}

#[cfg(test)]
#[path = "scene_tests.rs"]
mod tests;
