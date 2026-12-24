//! The 3D scene of the class hypergraph: its camera, its lights and its drawn parts.
//!
//! The scene is an anatomy plate: the economy of the county printed on aged paper (ADR410), each
//! body with a contour of ink, so the red of the hours is the strongest thing on the sheet.
//!
//! The scene draws the [`ClassScene`] of the last reading that held a graph. A class is a
//! hull washed in its colour around a solid core, open to the eye. A workforce group and
//! an owner are smaller solid spheres. A hyperedge is a small hub with one rod to each of
//! its members, and a rod is thicker where the member shares more households. Each part
//! follows [`LayoutPositions`] in every frame, so the layout settles on screen.
//!
//! A flow is an arrow: an unlit shaft and a cone at its head, so the eye tells it from the
//! lit, translucent rods of a hyperedge. The arrows meet at the county's production, a pale
//! mark at the centre of the workforce groups ([`production_point`]). A class's arrows run
//! side by side, the hours worked in, the hours commanded through wages out, and its income in
//! money between them. An arrow takes the colour of its medium, and its shaft's radius is its
//! figure's share of the heaviest flow of the same medium in the scene ([`FlowScale`]): hours
//! on one scale, money on another, with no rate between them. The particles along the
//! arrows, the tendrils of imperial rent and the webs of the classes are `living`'s.
//!
//! Every part is a child of the graph root, on the scene's render layer. The parts stay
//! spawned: the scene root hides with the workspace, and the graph root hides while words
//! stand in place of the graph (UI-04, UI-07). A new reading replaces the parts only when
//! its scene differs, so an equal reading is not laid out again.
//!
//! The seam for the industry layer: its nodes and hyperedges join the same [`ClassScene`]
//! under a new [`EdgeKind`], [`spawn_parts`] gives them their looks from [`SceneAssets`], and
//! a lit strike path is a second material on the rods of the hyperedges it names.

use std::collections::BTreeMap;

use bevy::camera::visibility::RenderLayers;
use bevy::camera::Viewport;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::ecs::system::SystemParam;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;
use bevy::render::render_resource::Face;
use bevy::window::PrimaryWindow;

use babylon_interface::theme::CardPrints;
use babylon_persistence::identity::CampaignId;
use babylon_persistence::observer_reader::{ClassNode, ClassRelation};

use super::labels::SceneNote;
use super::mapping::{
    ClassScene, EdgeKind, FlowEnd, FlowKind, FlowMedium, SceneEdge, SceneFlow, SceneNode,
};
use super::visuals::{self, ClassPulse, FlowScale};
use super::{living, ClassesScene};
use crate::class_graph::read::{self, ClassGraph, ClassGraphReading};
use crate::class_layout::{LayoutFrame, LayoutGraph, LayoutPositions, LayoutSettings, NodeKind};
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::navigation::{ClassesPlate, Navigation, Perspective, Workspace};
use crate::observer::ObservationContext;
use crate::observer_focus::ObserverKeyboardClaim;
use crate::observer_io::ObserverSet;
use crate::observer_map3d::CLASSES_LAYER;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverViewport;
use crate::orbit::{self, OrbitRig, PointerDrag, PointerGesture};

/// The lane of the arrow of a won raise out of the owners' profit, in the lanes of
/// [`LANE_GAP`]: past the hours commanded back (lane -1), apart from the income (lane 0).
///
/// Designed, for display only.
const WON_LANE: f32 = -2.0;
/// The vertical field of view of the camera, in radians.
pub(crate) const FIELD_OF_VIEW: f32 = std::f32::consts::FRAC_PI_4;
/// The room the fitted camera leaves around the layout, as a share of its extent.
const FIT_MARGIN: f32 = 1.04;
/// The extent the camera is fitted to while no layout exists.
const EMPTY_EXTENT: f32 = 10.0;
/// The width over the height of the scene while no viewport is measured.
const UNMEASURED_ASPECT: f32 = 16.0 / 9.0;
/// The nearest and the farthest distance of the camera, as shares of the fitted distance.
const NEAREST: f32 = 0.15;
const FARTHEST: f32 = 3.0;
/// The yaw and the pitch the camera starts from and returns to with Home, in radians.
pub(crate) const HOME_YAW: f32 = 0.6;
const HOME_PITCH: f32 = 0.5;

/// How much of a class hull the eye sees through. The labels and the rods inside stay legible.
const HULL_ALPHA: f32 = 0.16;
/// How much of the paper shows through the wash behind a class, from 0 to 1.
const WASH_PAPER: f32 = 0.62;
/// The radius of the contour of an organ and of an owner's coin, as a multiple of its own.
pub(super) const ORGAN_CONTOUR: f32 = 1.035;
const COIN_CONTOUR: f32 = 1.10;
/// How far behind the graph the sheet it is printed on hangs from the camera.
const SHEET_DISTANCE: f32 = 1500.0;
/// The radius of the solid core of a class, as a share of the radius of its hull.
const CORE_SHARE: f32 = 0.22;
/// The radius of the hub of the lightest and of the heaviest hyperedge.
const HUB_RADIUS: (f32, f32) = (0.08, 0.2);
/// The radius of the rod of the lightest and of the heaviest membership.
const ROD_RADIUS: (f32, f32) = (0.015, 0.11);

/// The radius of the head of an arrow whose shaft is thinner: a head this wide still shows
/// which way the thinnest flow runs.
pub(crate) const THINNEST_HEAD: f32 = 0.03;
/// The gap between the two arrows of a class, either side of its line to production.
const LANE_GAP: f32 = 0.05;
/// The radius and the length of an arrowhead, as multiples of the radius of its shaft. A
/// shaft thinner than [`THINNEST_HEAD`] takes that head, so its way still shows.
const HEAD_WIDTH: f32 = 2.2;
const HEAD_LENGTH: f32 = 4.0;
/// The radius of the mark of the county's production, where the arrows meet.
pub(crate) const PRODUCTION_RADIUS: f32 = 0.3;
/// How much of a flow of hours commanded the eye sees through: the hours that come back are
/// drawn lighter than the hours given.
const COMMANDED_ALPHA: f32 = 0.6;

/// The radius of the ring the classes stand on, in the units of the layout.
///
/// Designed, for display only. Each class is joined to nearly every workforce group and
/// owner, so a free layout folds the classes into one point at the centre, their labels on
/// each other and the small hulls inside the large. On the ring each class has its own place,
/// and the groups and the owners settle between the classes they share households with.
const CLASS_RING: f32 = 7.0;

/// The least gap the settled layout keeps between the surfaces of two nodes, so no two read
/// as one clump.
///
/// Designed, for display only: the test of the layout holds [`REPULSION`] to it.
#[cfg(test)]
pub(crate) const NODE_GAP: f32 = 0.6;

/// The strength of the repulsion between two nodes of the scene: well above the layout's
/// default, so a county of many workforce groups and owners spreads out rather than clumping
/// about production ([`NODE_GAP`]).
///
/// Designed, for display only.
const REPULSION: f32 = 110.0;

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
pub(crate) struct GraphPart;

/// The sphere of one node.
#[derive(Component, Debug, PartialEq, Eq)]
pub(crate) struct NodeBall {
    /// The id of the node in the scene and in the layout.
    pub(crate) id: String,
    /// What the node stands for.
    pub(crate) kind: NodeKind,
    /// The class of a class node, whose hull breathes; `None` for every other kind.
    pub(crate) class: Option<ClassRelation>,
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

/// The shaft of one flow, or with [`ArrowHead`] its head.
#[derive(Component, Debug, PartialEq)]
pub(crate) struct FlowArrow {
    /// The id of the flow in the scene.
    pub(crate) id: String,
    pub(crate) kind: FlowKind,
    /// What the flow carries, which gives it its colour.
    pub(crate) medium: FlowMedium,
    from: FlowEnd,
    to: FlowEnd,
    /// The radius of the shaft.
    pub(crate) radius: f32,
}

/// The sheet the graph is printed on. It hangs behind the graph and fills the view of the camera.
#[derive(Component)]
pub(crate) struct PlateSheet;

/// The cone at the head of a flow.
#[derive(Component, Debug)]
pub(crate) struct ArrowHead;

/// The mark of the county's production, where the arrows meet.
#[derive(Component, Debug)]
pub(crate) struct ProductionMark;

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

    /// Holds the camera at this pose, looking at `target` in scene units, `share` of the distance at which the whole layout fits.
    pub(crate) fn hold(&mut self, target: Vec3, yaw: f32, pitch: f32, share: f32) {
        self.rig = OrbitRig::new(target, yaw, pitch, self.fitted_distance * share);
        self.framing = Framing::Held;
    }

    /// The distance at which the whole layout fits.
    pub(crate) const fn fitted(&self) -> f32 {
        self.fitted_distance
    }

    /// Takes the extent of the layout and the shape of the viewport. A fitted camera follows
    /// them. A held camera keeps its pose inside the new bounds.
    pub(crate) fn frame(&mut self, extent: f32, aspect: f32) {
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
/// A read in flight, a refused read and a reading that cannot be drawn each name themselves
/// (UI-07). No zero stands in for them. Each view reads its own graph (UI-09), so neither
/// view refuses here.
pub(crate) fn words(reading: &ClassGraphReading, model: &ClassSceneModel) -> Option<String> {
    reading.words().or_else(|| model.fault.clone())
}

/// The meshes and the materials of the scene.
#[derive(Resource)]
struct SceneAssets {
    /// A sphere of radius one.
    ball: Handle<Mesh>,
    /// A cylinder of radius one and height one along +Y.
    rod: Handle<Mesh>,
    /// A cone of radius one and height one, its tip towards +Y, centred between tip and base.
    cone: Handle<Mesh>,
    /// The arrows of hours given, in the colour of hours.
    hours: Handle<StandardMaterial>,
    /// The arrows of hours commanded back, lighter than the hours given.
    hours_back: Handle<StandardMaterial>,
    /// The arrows of money, income and distributions alike.
    money: Handle<StandardMaterial>,
    production: Handle<StandardMaterial>,
    /// The hull, the wash behind it and the core of each class, in declaration order.
    classes: [[Handle<StandardMaterial>; 3]; 6],
    /// The ink of every contour.
    contour: Handle<StandardMaterial>,
    /// The hull, the wash and the core of a workforce group.
    group: [Handle<StandardMaterial>; 3],
    owner: Handle<StandardMaterial>,
    workforce_edge: Handle<StandardMaterial>,
    ownership_edge: Handle<StandardMaterial>,
}

impl SceneAssets {
    fn class(&self, relation: ClassRelation) -> &[Handle<StandardMaterial>; 3] {
        let index = ClassRelation::ALL
            .iter()
            .position(|other| *other == relation)
            .expect("ALL holds every relation");
        &self.classes[index]
    }

    fn flow(&self, flow: &SceneFlow) -> Handle<StandardMaterial> {
        match (flow.medium(), flow.kind) {
            (FlowMedium::Hours, FlowKind::Commanded) => self.hours_back.clone(),
            (FlowMedium::Hours, _) => self.hours.clone(),
            (FlowMedium::Money | FlowMedium::Commodities, _) => self.money.clone(),
        }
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
pub(crate) fn hull(colour: Color) -> StandardMaterial {
    StandardMaterial {
        base_color: colour.with_alpha(HULL_ALPHA),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.35,
        cull_mode: None,
        double_sided: true,
        ..default()
    }
}

/// The far side of a sphere alone, unlit: what stands before it and inside the sphere still shows. A
/// shell a little wider than a body draws the contour of the body.
pub(super) fn shell(colour: Color) -> StandardMaterial {
    StandardMaterial {
        base_color: colour,
        unlit: true,
        cull_mode: Some(Face::Front),
        ..default()
    }
}

/// A solid body that keeps its colour on its unlit side.
pub(crate) fn solid(colour: Color) -> StandardMaterial {
    StandardMaterial {
        base_color: colour,
        emissive: colour.to_linear() * 0.25,
        perceptual_roughness: 0.6,
        ..default()
    }
}

/// The three inks of an organ of the plate: its hull, its wash and its core.
fn organ(materials: &mut Assets<StandardMaterial>, colour: Color) -> [Handle<StandardMaterial>; 3] {
    [
        materials.add(hull(colour)),
        materials.add(shell(colour.mix(&theme::SHEET, WASH_PAPER))),
        materials.add(solid(colour)),
    ]
}

/// A relation: lighter than a body, so the eye reads the bodies first.
pub(super) fn relation(colour: Color) -> StandardMaterial {
    StandardMaterial {
        base_color: colour.with_alpha(0.7),
        emissive: colour.to_linear() * 0.15,
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.8,
        ..default()
    }
}

/// A flow: unlit and opaque, or with `alpha` below one see-through, so no light makes it
/// read as a body or as the lit rod of a hyperedge.
pub(crate) fn flow(colour: Color, alpha: f32) -> StandardMaterial {
    StandardMaterial {
        base_color: colour.with_alpha(alpha),
        unlit: true,
        alpha_mode: if alpha < 1.0 {
            AlphaMode::Blend
        } else {
            AlphaMode::Opaque
        },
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
        cone: meshes.add(Cone::new(1.0, 1.0)),
        hours: materials.add(flow(visuals::medium_colour(FlowMedium::Hours), 1.0)),
        hours_back: materials.add(flow(
            visuals::medium_colour(FlowMedium::Hours),
            COMMANDED_ALPHA,
        )),
        money: materials.add(flow(visuals::medium_colour(FlowMedium::Money), 1.0)),
        production: materials.add(solid(theme::PRINT)),
        classes: ClassRelation::ALL.map(|relation| organ(&mut materials, class_colour(relation))),
        group: organ(&mut materials, theme::CLASS_WORKFORCE_GROUP),
        owner: materials.add(solid(theme::CLASS_OWNER)),
        contour: materials.add(shell(theme::PRINT)),
        workforce_edge: materials.add(relation(theme::PRINT_MUTED)),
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
    let sheet = materials.add(StandardMaterial {
        base_color: theme::SHEET,
        unlit: true,
        ..default()
    });
    let sheet_mesh = meshes.add(Rectangle::new(1.0, 1.0));
    commands
        .spawn((
            Camera3d::default(),
            // The plate is printed in the theme's own inks, so no curve bends them.
            Tonemapping::None,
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
            layer.clone(),
            Msaa::Sample4,
            ClassesCamera,
        ))
        .with_child((
            PlateSheet,
            DeclaredSurface::new(SurfaceId::ClassHypergraph),
            Mesh3d(sheet_mesh),
            MeshMaterial3d(sheet),
            sheet_place(UNMEASURED_ASPECT),
            layer,
        ));
}

/// Where the sheet hangs so that it fills a view of this shape.
fn sheet_place(aspect: f32) -> Transform {
    let height = 2.0 * SHEET_DISTANCE * (FIELD_OF_VIEW * 0.5).tan();
    Transform::from_xyz(0.0, 0.0, -SHEET_DISTANCE).with_scale(Vec3::new(
        height * aspect,
        height,
        1.0,
    ))
}

/// Keeps the sheet the size of the view, and prints it once the sheets are loaded.
fn hang_sheet(
    prints: Option<Res<CardPrints>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    cameras: Query<&Camera, With<ClassesCamera>>,
    mut sheets: Query<(&mut Transform, &MeshMaterial3d<StandardMaterial>), With<PlateSheet>>,
) {
    let aspect = cameras
        .single()
        .ok()
        .and_then(|camera| camera.viewport.as_ref())
        .map_or(UNMEASURED_ASPECT, |viewport| {
            viewport.physical_size.as_vec2().x / viewport.physical_size.as_vec2().y.max(1.0)
        });
    for (mut place, material) in &mut sheets {
        place.set_if_neq(sheet_place(aspect));
        let Some(prints) = prints.as_ref().filter(|prints| prints.is_changed()) else {
            continue;
        };
        if let Some(mut material) = materials.get_mut(&material.0) {
            material.base_color = StandardMaterial::default().base_color;
            material.base_color_texture = Some(prints.plate().clone());
        }
    }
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
    if matches!(graph, ClassGraph::Full(full) if full.county != read::wayne()) {
        return;
    }
    let scene = ClassScene::of_reading(graph);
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

/// How each class breathes this period: its pulse against the period before, by class. A class
/// with no pulse is still.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub(crate) struct ClassPulses(pub(crate) BTreeMap<ClassRelation, ClassPulse>);

/// The periods kept to set a reading against the period before it.
const PERIODS_KEPT: usize = 4;

/// The class nodes of the last readings taken in this session, by period, for one campaign and
/// one view. A pulse sets a reading against the period before it only when that period was
/// read too, so no breath is drawn from a figure the client never read.
#[derive(Resource, Debug, Default)]
pub(crate) struct ReadPeriods {
    owner: Option<(CampaignId, Perspective)>,
    classes: BTreeMap<u64, Vec<ClassNode>>,
}

impl ReadPeriods {
    /// Keeps the classes of a reading at `context`, and returns the pulses against the period
    /// before it; none when the period before was not read.
    pub(crate) fn take(
        &mut self,
        context: &ObservationContext,
        classes: &[ClassNode],
    ) -> BTreeMap<ClassRelation, ClassPulse> {
        let owner = (context.campaign, context.perspective);
        if self.owner != Some(owner) {
            self.owner = Some(owner);
            self.classes.clear();
        }
        self.classes.insert(context.tick, classes.to_vec());
        while self.classes.len() > PERIODS_KEPT {
            self.classes.pop_first();
        }
        context
            .tick
            .checked_sub(1)
            .and_then(|before| self.classes.get(&before))
            .map(|before| visuals::class_pulses(before, classes))
            .unwrap_or_default()
    }
}

/// Sets each class's pulse from a new reading against the period before it.
fn pulse(
    reading: Res<ClassGraphReading>,
    mut periods: ResMut<ReadPeriods>,
    mut pulses: ResMut<ClassPulses>,
) {
    if !reading.is_changed() {
        return;
    }
    let (Some(key), Some(graph)) = (reading.key(), reading.graph()) else {
        return;
    };
    let next = ClassPulses(periods.take(&key.context, graph.classes()));
    if *pulses != next {
        *pulses = next;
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
pub(crate) fn part(root: Entity) -> impl Bundle {
    (
        GraphPart,
        DeclaredSurface::new(SurfaceId::ClassHypergraph),
        Transform::default(),
        Visibility::Hidden,
        RenderLayers::layer(CLASSES_LAYER),
        ChildOf(root),
    )
}

/// Spawns the shaft and the head of each flow between a node and production, and the mark of
/// production where they meet. A flow from the periphery is a tendril, which `living` draws.
fn spawn_flows(commands: &mut Commands, root: Entity, scene: &ClassScene, assets: &SceneAssets) {
    let arrows: Vec<&SceneFlow> = scene
        .flows
        .iter()
        .filter(|flow| flow.from != FlowEnd::Periphery)
        .collect();
    if arrows.is_empty() {
        return;
    }
    commands.spawn((
        part(root),
        ProductionMark,
        Mesh3d(assets.ball.clone()),
        MeshMaterial3d(assets.production.clone()),
    ));
    let scale = FlowScale::of(&scene.flows);
    for flow in arrows {
        let arrow = || FlowArrow {
            id: flow.id.clone(),
            kind: flow.kind,
            medium: flow.medium(),
            from: flow.from.clone(),
            to: flow.to.clone(),
            radius: scale.radius(flow.amount),
        };
        let material = MeshMaterial3d(assets.flow(flow));
        commands.spawn((
            part(root),
            arrow(),
            Mesh3d(assets.rod.clone()),
            material.clone(),
        ));
        commands.spawn((
            part(root),
            arrow(),
            ArrowHead,
            Mesh3d(assets.cone.clone()),
            material,
        ));
    }
}

/// Spawns one sphere for each node, one hub and its rods for each hyperedge, and the arrows of
/// the flows.
fn spawn_parts(commands: &mut Commands, root: Entity, scene: &ClassScene, assets: &SceneAssets) {
    spawn_flows(commands, root, scene, assets);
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
        class: node.class,
    };
    // An owner is a solid coin. A class and a workforce group are organs: the eye sees into them,
    // so what runs behind and through them is never hidden.
    let organ = match (node.class, node.kind) {
        (Some(relation), _) => assets.class(relation),
        (None, NodeKind::Class | NodeKind::WorkforceGroup) => &assets.group,
        (None, NodeKind::Owner | NodeKind::OtherOwners) => {
            commands
                .spawn((
                    part(root),
                    ball,
                    Mesh3d(assets.ball.clone()),
                    MeshMaterial3d(assets.owner.clone()),
                ))
                .with_child(inner(assets, &assets.contour, COIN_CONTOUR));
            return;
        }
    };
    let [hull, wash, core] = organ;
    commands
        .spawn((
            part(root),
            ball,
            Mesh3d(assets.ball.clone()),
            MeshMaterial3d(hull.clone()),
        ))
        .with_children(|class| {
            class.spawn(inner(assets, &assets.contour, ORGAN_CONTOUR));
            class.spawn(inner(assets, wash, 1.0));
            class.spawn(inner(assets, core, CORE_SHARE));
        });
}

/// A sphere about the centre of a body, `share` times as wide as the body.
fn inner(assets: &SceneAssets, material: &Handle<StandardMaterial>, share: f32) -> impl Bundle {
    (
        DeclaredSurface::new(SurfaceId::ClassHypergraph),
        Mesh3d(assets.ball.clone()),
        MeshMaterial3d(material.clone()),
        Transform::from_scale(Vec3::splat(share)),
        RenderLayers::layer(CLASSES_LAYER),
    )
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

/// Shows the graph only on its own side of the plate, while no words stand in its place.
fn show_graph(
    position: Navigation,
    reading: Res<ClassGraphReading>,
    model: Res<ClassSceneModel>,
    mut roots: Query<&mut Visibility, With<GraphRoot>>,
) {
    let next = if position.classes_plate() != Some(ClassesPlate::Standing)
        && words(&reading, &model).is_none()
    {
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

/// The county's production: the centre of the workforce groups the layout placed, or the
/// centre of the layout while it placed none.
pub(crate) fn production_point(scene: &ClassScene, positions: &LayoutPositions) -> Vec3 {
    let groups: Vec<Vec3> = scene
        .nodes
        .iter()
        .filter(|node| node.kind == NodeKind::WorkforceGroup)
        .filter_map(|node| positions.nodes.get(&node.id).copied())
        .collect();
    if groups.is_empty() {
        return Vec3::ZERO;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "a count of drawn groups is far below the 24 bits of an f32"
    )]
    let count = groups.len() as f32;
    groups.iter().sum::<Vec3>() / count
}

/// Where the arrow of a flow starts and ends: from the surface of its node to the surface of
/// the mark of production, or back, on the lane of its kind; `None` while its node is not
/// placed or stands on production.
///
/// A class's two arrows run either side of the line from the class to production, on the
/// side `axis` sets: the hours worked on one, the hours commanded on the other. A flow of
/// distributions runs on the line itself.
pub(crate) fn flow_ends(
    arrow: &FlowArrow,
    positions: &LayoutPositions,
    production: Vec3,
    axis: Vec3,
) -> Option<(Vec3, Vec3)> {
    let (node, outward) = match (&arrow.from, &arrow.to) {
        (FlowEnd::Node(node), FlowEnd::Production) => (node, false),
        (FlowEnd::Production, FlowEnd::Node(node)) => (node, true),
        _ => return None,
    };
    let centre = *positions.nodes.get(node)?;
    let radius = positions.radii.get(node).copied().unwrap_or(0.0);
    let towards = production - centre;
    let length = towards.length();
    if length <= radius + PRODUCTION_RADIUS || !length.is_finite() {
        return None;
    }
    let direction = towards / length;
    let side = direction
        .cross(axis)
        .try_normalize()
        .unwrap_or_else(|| direction.any_orthonormal_vector());
    let lane = match arrow.kind {
        FlowKind::Worked => 1.0,
        FlowKind::Commanded => -1.0,
        FlowKind::Distributed | FlowKind::Income | FlowKind::Rent | FlowKind::WonFromRent => 0.0,
        // Out of production beside the class's income, which already holds it: a lane of its
        // own, past the hours commanded back, so the two arrows of money do not lie on one line.
        FlowKind::WonFromProfit => WON_LANE,
    };
    let offset = side * lane * (arrow.radius + LANE_GAP);
    let at_node = centre + direction * radius + offset;
    let at_production = production - direction * PRODUCTION_RADIUS + offset;
    Some(if outward {
        (at_production, at_node)
    } else {
        (at_node, at_production)
    })
}

/// The transforms of an arrow's shaft and of its head, from `tail` to the tip at `tip`;
/// `None` when the two meet.
pub(crate) fn arrow_transforms(
    tail: Vec3,
    tip: Vec3,
    radius: f32,
) -> Option<(Transform, Transform)> {
    let span = tip - tail;
    let length = span.length();
    if length <= f32::EPSILON || !length.is_finite() {
        return None;
    }
    let direction = span / length;
    let head_radius = radius.max(THINNEST_HEAD) * HEAD_WIDTH;
    let head_length = (radius.max(THINNEST_HEAD) * HEAD_LENGTH).min(length * 0.5);
    let neck = tip - direction * head_length;
    let shaft = rod_transform(tail, neck, radius)?;
    let head = Transform {
        translation: tip - direction * (head_length * 0.5),
        rotation: Quat::from_rotation_arc(Vec3::Y, direction),
        scale: Vec3::new(head_radius, head_length, head_radius),
    };
    Some((shaft, head))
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
///
/// A class's hull breathes by its pulse ([`visuals::breath_scale`]): a class whose figures did not move
/// since the period before stands at its laid-out radius.
fn place(
    positions: Res<LayoutPositions>,
    breath: Breath,
    mut balls: Balls,
    mut hubs: Hubs,
    mut rods: Rods,
) {
    let seconds = breath.time.elapsed_secs();
    for (ball, part) in &mut balls {
        let pulse = ball
            .class
            .and_then(|class| breath.pulses.0.get(&class).copied())
            .unwrap_or_default();
        let swell = visuals::breath_scale(pulse, seconds);
        let placed = positions
            .nodes
            .get(&ball.id)
            .zip(positions.radii.get(&ball.id))
            .map(|(centre, radius)| {
                Transform::from_translation(*centre).with_scale(Vec3::splat(*radius * swell))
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

type Arrows<'w, 's> =
    Query<'w, 's, (&'static FlowArrow, Has<ArrowHead>, Placed), Without<ProductionMark>>;
type Marks<'w, 's> = Query<'w, 's, Placed, (With<ProductionMark>, Without<FlowArrow>)>;

/// Moves the mark of production to the centre of the workforce groups, and each arrow between
/// it and its node. An arrow whose node the layout has not placed is hidden.
fn place_flows(
    positions: Res<LayoutPositions>,
    settings: Res<LayoutSettings>,
    model: Res<ClassSceneModel>,
    mut arrows: Arrows,
    mut marks: Marks,
) {
    let Some(scene) = model.scene() else {
        return;
    };
    let production = production_point(scene, &positions);
    for mark in &mut marks {
        let placed =
            Transform::from_translation(production).with_scale(Vec3::splat(PRODUCTION_RADIUS));
        put(mark, Some(placed));
    }
    for (arrow, head, part) in &mut arrows {
        let placed = flow_ends(arrow, &positions, production, settings.class_ring_axis)
            .and_then(|(tail, tip)| arrow_transforms(tail, tip, arrow.radius))
            .map(|(shaft, cone)| if head { cone } else { shaft });
        put(part, placed);
    }
}

/// The clock and the pulses the hulls breathe by.
#[derive(SystemParam)]
struct Breath<'w> {
    time: Res<'w, Time>,
    pulses: Res<'w, ClassPulses>,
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

/// The gap kept between the drawn scene and the note under it, in logical pixels.
const NOTE_GAP: f32 = 8.0;

/// The part of the scene's rectangle the camera draws in: all of it, or the part above the
/// note of the scene where the note would lie over the graph. The graph is fitted to a circle about
/// the centre of the rectangle, so a note in the corner outside that circle lies on bare paper. The
/// rectangle keeps its top left corner, where the overlay's labels are measured from. A note that
/// would leave the camera less than half the scene is not made room for.
pub(crate) fn above_note(rect: Rect, note: Option<Rect>) -> Rect {
    let Some(note) = note else {
        return rect;
    };
    let radius = rect.size().min_element() * 0.5;
    let below = note.min.y - rect.center().y;
    let half_chord = (radius * radius - below * below).max(0.0).sqrt();
    let foot = note.min.y - NOTE_GAP;
    if note.max.x + NOTE_GAP <= rect.center().x - half_chord
        || foot >= rect.max.y
        || foot < rect.center().y
    {
        return rect;
    }
    Rect::from_corners(rect.min, Vec2::new(rect.max.x, foot))
}

/// Keeps the camera on its pose and its viewport, and active only in the workspace.
fn sync_camera(
    position: Navigation,
    viewport: Res<ObserverViewport>,
    windows: Query<&Window, With<PrimaryWindow>>,
    positions: Res<LayoutPositions>,
    notes: Query<(&ComputedNode, &UiGlobalTransform), With<SceneNote>>,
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
    let note = windows.single().ok().and_then(|window| {
        let (node, place) = notes.single().ok()?;
        let scale = window.scale_factor();
        (node.size().y > 0.0).then(|| {
            Rect::from_center_size(place.affine().translation / scale, node.size() / scale)
        })
    });
    let rect = viewport
        .0
        .map(|rect| above_note(rect, note))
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
    living::install(app);
    app.init_resource::<ClassSceneModel>()
        .init_resource::<ClassPulses>()
        .init_resource::<ReadPeriods>()
        .init_resource::<ClassesOrbit>()
        .init_resource::<ObserverViewport>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<AccumulatedMouseMotion>()
        .init_resource::<AccumulatedMouseScroll>()
        .insert_resource(LayoutSettings {
            steps_per_frame: SETTLE_STEPS_PER_FRAME,
            repulsion: REPULSION,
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
            // The layout takes the graph of `model` and steps it in the same frame, and the
            // parts follow the positions of that frame.
            (
                (model, pulse).before(LayoutFrame),
                rebuild,
                living::spawn,
                show_graph,
                place.after(LayoutFrame),
                place_flows,
                living::trace,
                living::place,
            )
                .chain()
                .in_set(ScenePaint)
                .in_set(ObserverSet::Paint),
        )
        .add_systems(
            Update,
            (sync_camera, hang_sheet)
                .chain()
                .in_set(ScenePose)
                .after(ObserverSet::Paint)
                .after(LayoutFrame),
        );
}

#[cfg(test)]
#[path = "scene_tests.rs"]
mod tests;
