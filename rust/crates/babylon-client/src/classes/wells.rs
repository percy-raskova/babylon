//! The other side of the class plate, drawn: wells, particles, pulls and ties (ADR500).
//!
//! [`super::standing`] says what one committed reading holds and where each part stands. This
//! module draws it and names it, and computes no figure. Nothing moves here between two
//! readings: a part is spawned where it stands, and a new reading replaces the parts. What
//! moved between two periods read one after the other is a tail, from where a group stood to
//! where it stands ([`Tail`]).
//!
//! The known-only view withholds where persons stand, so words stand in place of the picture
//! there (UI-09).
//!
//! The place over the middle is Φ's. The look of Φ itself is not drawn here: the plate keeps
//! its place, its number and the lines that run from it.

use std::collections::BTreeMap;
use std::f32::consts::TAU;

use babylon_interface::kit::{
    card_table, TooltipAnchor, TooltipBodyRequested, TooltipKey, TooltipState, TooltipSystems,
};
use babylon_interface::theme::{
    text, ColorToken, InterfaceFonts, Theme, ThemedBackground, TypeStyle, SPACE_4, SPACE_8,
};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::observer_reader::ClassRelation;
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::RenderLayers;
use bevy::ecs::system::SystemParam;
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use super::labels::{self, LabelBox};
use super::scene::{self, ClassesCamera};
use super::standing::{moved, share, BodyKind, Standing, TieKind, WellKind, PLATE_REACH};
use super::{survival, ClassesScene};
use crate::class_graph::read::{self, ClassGraph, ClassGraphReading};
use crate::class_layout::{LayoutPositions, NodeKind};
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::human_numbers;
use crate::navigation::{ClassesPlate, Navigation};
use crate::observer_io::ObserverSet;
use crate::observer_map3d::CLASSES_LAYER;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverViewport;
use crate::tooltip::{self, Composed, Span};

/// The name of this side of the plate.
const PLATE_TITLE: &str = "Where the people of Wayne County stand";
/// The words of the key that turns the plate back.
const TURN_LABEL: &str = "The county's body [G]";
/// The name of the box that says how to read the plate.
const HOW_TO: &str = "How to read this";

/// The gap between two lines of the drawn plate, and the length of one straight piece of them.
const LINE_GAP: f32 = 0.7;
const LINE_STEP: f32 = 0.175;
/// How far under its lines the surface of the plate lies, so the lines never sink into it.
const SURFACE_DROP: f32 = 0.02;
/// The rings and the spokes the surface of the plate is cut into.
const SURFACE_RINGS: u16 = 60;
const SURFACE_SPOKES: u16 = 96;
/// The radius of the largest body.
const BODY_RADIUS: f32 = 0.72;
/// The radius of the mark that keeps Φ's place, where its lines meet.
const PHI_MARK: f32 = 0.07;
/// The radius of the thinnest and of the widest pull, and of the thinnest and widest tie.
const PULL_RADIUS: (f32, f32) = (0.012, 0.11);
const TIE_RADIUS: (f32, f32) = (0.012, 0.06);
/// How far above the plate a tail is drawn.
const TAIL_RADIUS: f32 = 0.035;

/// The figure that sizes the largest name of each kind. The wells are named first, then the
/// bodies, then the groups by their people.
const BODY_FIRST: u64 = 1 << 62;

/// The parent of every drawn part of this side of the plate.
#[derive(Component)]
pub(crate) struct WellsRoot;

/// A drawn part. It leaves when another reading is drawn.
#[derive(Component)]
struct WellsPart;

/// The ball of a group, by its place in [`Standing::particles`].
#[derive(Component, Debug, PartialEq, Eq)]
pub(crate) struct ParticleBall(pub(crate) usize);

/// The line of one pull.
#[derive(Component, Debug, PartialEq, Eq)]
pub(crate) struct PullLine {
    pub(crate) from: BodyKind,
    pub(crate) to: usize,
}

/// The line of one tie, by its place in [`Standing::ties`].
#[derive(Component, Debug, PartialEq, Eq)]
pub(crate) struct TieLine(pub(crate) usize);

/// The line from where a group stood the period before to where it stands.
#[derive(Component, Debug, PartialEq, Eq)]
pub(crate) struct TailLine(pub(crate) usize);

/// The persons of a group who changed sides since the period before, and where it stood.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Tail {
    pub(crate) particle: usize,
    pub(crate) persons: u64,
    pub(crate) from: Vec3,
}

/// The reading this side of the plate shows, and the one before it.
#[derive(Resource, Debug, Default)]
pub(crate) struct StandingModel {
    owner: Option<CampaignId>,
    /// The last two readings of the campaign, by period.
    read: BTreeMap<u64, Standing>,
    /// The period on screen.
    shown: Option<u64>,
    revision: u64,
}

impl StandingModel {
    pub(crate) fn standing(&self) -> Option<&Standing> {
        self.read.get(&self.shown?)
    }

    /// Keeps one reading. Nothing is set against a period that was not read.
    pub(crate) fn take(&mut self, campaign: CampaignId, period: u64, standing: Standing) {
        if self.owner != Some(campaign) {
            self.owner = Some(campaign);
            self.read.clear();
        }
        if self.shown == Some(period) && self.read.get(&period) == Some(&standing) {
            return;
        }
        self.read.insert(period, standing);
        self.read
            .retain(|kept, _| *kept == period || Some(*kept) == period.checked_sub(1));
        self.shown = Some(period);
        self.revision += 1;
    }

    /// The groups whose people changed sides since the period before, where that was read.
    pub(crate) fn tails(&self) -> Vec<Tail> {
        let before = self
            .shown
            .and_then(|period| self.read.get(&period.checked_sub(1)?));
        let (Some(before), Some(now)) = (before, self.standing()) else {
            return Vec::new();
        };
        now.particles
            .iter()
            .enumerate()
            .filter_map(|(particle, group)| {
                let was = before
                    .particles
                    .iter()
                    .position(|found| found.id == group.id)?;
                let persons = moved(&before.particles[was].split, &group.split);
                (persons != 0).then_some(Tail {
                    particle,
                    persons,
                    from: before.place(was)?,
                })
            })
            .collect()
    }
}

/// The words that stand in place of the picture; `None` while it shows.
fn words(reading: &ClassGraphReading, model: &StandingModel) -> Option<String> {
    if let Some(words) = reading.words() {
        return Some(words);
    }
    match reading.graph() {
        Some(ClassGraph::Public(_)) => Some(survival::WITHHELD.to_owned()),
        Some(ClassGraph::Full(_)) | None => model
            .standing()
            .is_none()
            .then(|| "Where the people stand hasn't been read yet.".to_owned()),
    }
}

/// Takes a new full reading of the county the workspace draws.
fn model(reading: Res<ClassGraphReading>, mut model: ResMut<StandingModel>) {
    if !reading.is_changed() {
        return;
    }
    let (Some(key), Some(ClassGraph::Full(graph))) = (reading.key(), reading.graph()) else {
        return;
    };
    if graph.county == read::wayne() {
        model.take(key.context.campaign, key.context.tick, Standing::of(graph));
    }
}

/// The meshes and the materials of this side of the plate.
#[derive(Resource)]
struct WellsAssets {
    ball: Handle<Mesh>,
    rod: Handle<Mesh>,
    lines: Handle<StandardMaterial>,
    surface: Handle<StandardMaterial>,
    contour: Handle<StandardMaterial>,
    /// The solid of each class, in declaration order.
    classes: [Handle<StandardMaterial>; 6],
    pull: Handle<StandardMaterial>,
    side_by_side: Handle<StandardMaterial>,
    bought_off: Handle<StandardMaterial>,
    tail: Handle<StandardMaterial>,
    businesses: Handle<StandardMaterial>,
    state: Handle<StandardMaterial>,
    organization: Handle<StandardMaterial>,
}

impl WellsAssets {
    fn class(&self, relation: ClassRelation) -> &Handle<StandardMaterial> {
        let index = ClassRelation::ALL
            .iter()
            .position(|other| *other == relation)
            .expect("ALL holds every relation");
        &self.classes[index]
    }

    fn tie(&self, kind: TieKind) -> &Handle<StandardMaterial> {
        match kind {
            TieKind::SideBySide => &self.side_by_side,
            TieKind::BoughtOff => &self.bought_off,
        }
    }
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(WellsAssets {
        ball: meshes.add(Sphere::new(1.0).mesh().uv(48, 24)),
        rod: meshes.add(Cylinder::new(1.0, 1.0)),
        lines: materials.add(scene::flow(theme::PRINT_MUTED, 1.0)),
        surface: materials.add(StandardMaterial {
            cull_mode: None,
            ..scene::flow(theme::SHEET, 1.0)
        }),
        contour: materials.add(scene::shell(theme::PRINT)),
        classes: ClassRelation::ALL
            .map(|relation| materials.add(scene::solid(scene::class_colour(relation)))),
        pull: materials.add(scene::flow(theme::FLOW_HOURS, 0.75)),
        side_by_side: materials.add(scene::relation(theme::PRINT_MUTED)),
        bought_off: materials.add(scene::relation(theme::CLASS_OWNER)),
        tail: materials.add(scene::flow(theme::PRINT, 0.6)),
        businesses: materials.add(scene::solid(theme::CLASS_OWNER)),
        state: materials.add(scene::solid(theme::CLASS_PUBLIC_REVENUE)),
        organization: materials.add(scene::solid(theme::PRINT_RED)),
    });
}

/// Hangs the root under the scene of the workspace, once.
fn hang(
    mut commands: Commands,
    scenes: Query<Entity, With<ClassesScene>>,
    roots: Query<(), With<WellsRoot>>,
) {
    if roots.is_empty() {
        if let Ok(scene) = scenes.single() {
            commands.spawn((
                WellsRoot,
                Transform::default(),
                Visibility::Hidden,
                RenderLayers::layer(CLASSES_LAYER),
                ChildOf(scene),
            ));
        }
    }
}

/// The points of the lines of the plate, two for each straight piece.
pub(crate) fn plate_lines(depths: [f32; 3]) -> Vec<Vec3> {
    let mut points = Vec::new();
    let steps = |length: f32| -> Vec<f32> {
        std::iter::successors(Some(-length), |at| Some(at + LINE_STEP))
            .take_while(|at| *at < length)
            .chain([length])
            .collect()
    };
    let mut line = |of: &dyn Fn(f32) -> Vec2, length: f32| {
        let on_plate: Vec<Vec3> = steps(length)
            .into_iter()
            .map(|at| {
                let at = of(at);
                Vec3::new(at.x, Standing::height(depths, at), at.y)
            })
            .collect();
        for piece in on_plate.windows(2) {
            points.extend_from_slice(piece);
        }
    };
    let across = std::iter::successors(Some(0.0), |at: &f32| Some(at + LINE_GAP))
        .take_while(|at| *at < PLATE_REACH);
    for off in across.flat_map(|at| if at > 0.0 { vec![at, -at] } else { vec![at] }) {
        let length = (PLATE_REACH * PLATE_REACH - off * off).sqrt();
        line(&|at| Vec2::new(at, off), length);
        line(&|at| Vec2::new(off, at), length);
    }
    line(
        &|at| Vec2::from_angle(at / PLATE_REACH) * PLATE_REACH,
        PLATE_REACH * TAU * 0.5,
    );
    points
}

/// The triangles of the surface under the lines: it hides what lies behind a wall of a well.
fn plate_surface(depths: [f32; 3]) -> Vec<Vec3> {
    let at = |ring: u16, spoke: u16| {
        let turn = TAU * f32::from(spoke) / f32::from(SURFACE_SPOKES);
        let at = Vec2::from_angle(turn) * PLATE_REACH * f32::from(ring) / f32::from(SURFACE_RINGS);
        Vec3::new(at.x, Standing::height(depths, at) - SURFACE_DROP, at.y)
    };
    let mut points = Vec::new();
    for ring in 0..SURFACE_RINGS {
        for spoke in 0..SURFACE_SPOKES {
            let (a, b) = (at(ring, spoke), at(ring, spoke + 1));
            let (c, d) = (at(ring + 1, spoke), at(ring + 1, spoke + 1));
            points.extend([a, b, c, b, d, c]);
        }
    }
    points
}

fn mesh_of(topology: PrimitiveTopology, points: &[Vec3]) -> Mesh {
    let points: Vec<[f32; 3]> = points.iter().map(Vec3::to_array).collect();
    Mesh::new(topology, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; points.len()])
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
}

fn between(range: (f32, f32), share: f32) -> f32 {
    range.0 + (range.1 - range.0) * share
}

/// The radius a body is drawn with: its volume is its hours' share of the largest body's.
pub(crate) fn body_radius(standing: &Standing, kind: BodyKind) -> f32 {
    if kind == BodyKind::Phi {
        return PHI_MARK;
    }
    let drawn = || {
        standing
            .bodies
            .iter()
            .filter(|body| body.kind != BodyKind::Phi)
    };
    let largest = drawn().map(|body| body.hours).max().unwrap_or(0);
    drawn().find(|body| body.kind == kind).map_or(0.0, |body| {
        share(body.hours.into(), largest.into()).cbrt() * BODY_RADIUS
    })
}

/// What every drawn part carries. It stands where it is spawned until the next reading.
fn part(root: Entity, at: Transform) -> impl Bundle {
    (
        WellsPart,
        DeclaredSurface::new(SurfaceId::ClassHypergraph),
        at,
        RenderLayers::layer(CLASSES_LAYER),
        ChildOf(root),
    )
}

/// Draws the reading on screen, when it changes. Nothing is drawn before the plate is first
/// turned over.
fn rebuild(
    mut commands: Commands,
    (position, model): (Navigation, Res<StandingModel>),
    assets: Res<WellsAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    roots: Query<Entity, With<WellsRoot>>,
    parts: Query<Entity, With<WellsPart>>,
    mut drawn: Local<u64>,
) {
    let (Ok(root), Some(standing)) = (roots.single(), model.standing()) else {
        return;
    };
    if *drawn == model.revision || position.classes_plate() != Some(ClassesPlate::Standing) {
        return;
    }
    *drawn = model.revision;
    for part in &parts {
        commands.entity(part).despawn();
    }
    let depths = standing.depths();
    for (topology, points, material) in [
        (
            PrimitiveTopology::LineList,
            plate_lines(depths),
            &assets.lines,
        ),
        (
            PrimitiveTopology::TriangleList,
            plate_surface(depths),
            &assets.surface,
        ),
    ] {
        commands.spawn((
            part(root, Transform::default()),
            Mesh3d(meshes.add(mesh_of(topology, &points))),
            MeshMaterial3d(material.clone()),
        ));
    }
    spawn_bodies(&mut commands, root, standing, &assets);
    spawn_particles(&mut commands, root, standing, &assets);
    for tail in model.tails() {
        let Some(at) = standing
            .place(tail.particle)
            .and_then(|to| scene::rod_transform(tail.from, to, TAIL_RADIUS))
        else {
            continue;
        };
        commands.spawn((
            part(root, at),
            TailLine(tail.particle),
            Mesh3d(assets.rod.clone()),
            MeshMaterial3d(assets.tail.clone()),
        ));
    }
}

/// A solid ball with its contour of ink.
fn spawn_ball(
    commands: &mut Commands,
    root: Entity,
    (at, radius): (Vec3, f32),
    material: &Handle<StandardMaterial>,
    assets: &WellsAssets,
) -> Entity {
    commands
        .spawn((
            part(
                root,
                Transform::from_translation(at).with_scale(Vec3::splat(radius)),
            ),
            Mesh3d(assets.ball.clone()),
            MeshMaterial3d(material.clone()),
        ))
        .with_child((
            DeclaredSurface::new(SurfaceId::ClassHypergraph),
            Mesh3d(assets.ball.clone()),
            MeshMaterial3d(assets.contour.clone()),
            Transform::from_scale(Vec3::splat(scene::ORGAN_CONTOUR)),
            RenderLayers::layer(CLASSES_LAYER),
        ))
        .id()
}

fn spawn_bodies(commands: &mut Commands, root: Entity, standing: &Standing, assets: &WellsAssets) {
    for body in &standing.bodies {
        let radius = body_radius(standing, body.kind);
        if radius <= 0.0 {
            continue;
        }
        let material = match body.kind {
            BodyKind::Phi => &assets.pull,
            BodyKind::Businesses => &assets.businesses,
            BodyKind::State => &assets.state,
            BodyKind::Organization => &assets.organization,
        };
        spawn_ball(
            commands,
            root,
            (body.kind.place(), radius),
            material,
            assets,
        );
    }
}

/// Spawns each group, its pulls, and the ties between two groups.
fn spawn_particles(
    commands: &mut Commands,
    root: Entity,
    standing: &Standing,
    assets: &WellsAssets,
) {
    let strongest = standing.strongest_pull();
    for (index, particle) in standing.particles.iter().enumerate() {
        let Some(place) = standing.place(index) else {
            continue;
        };
        let radius = standing.radius(particle);
        let ball = spawn_ball(
            commands,
            root,
            (place, radius),
            assets.class(particle.class),
            assets,
        );
        commands.entity(ball).insert(ParticleBall(index));
        for pull in &particle.pulls {
            // Money that buys no hours by the group's own pay has no width to draw.
            let Some(hours) = pull.micro_hours else {
                continue;
            };
            let width = between(PULL_RADIUS, share(hours, strongest).sqrt());
            let Some(at) = scene::rod_transform(pull.from.place(), place, width) else {
                continue;
            };
            commands.spawn((
                part(root, at),
                PullLine {
                    from: pull.from,
                    to: index,
                },
                Mesh3d(assets.rod.clone()),
                MeshMaterial3d(assets.pull.clone()),
            ));
        }
    }
    let most = standing
        .ties
        .iter()
        .map(|tie| tie.workers)
        .max()
        .unwrap_or(0);
    for (index, tie) in standing.ties.iter().enumerate() {
        let width = between(TIE_RADIUS, share(tie.workers.into(), most.into()).sqrt());
        let Some(at) = standing
            .place(tie.ends.0)
            .zip(standing.place(tie.ends.1))
            .and_then(|(first, second)| scene::rod_transform(first, second, width))
        else {
            continue;
        };
        commands.spawn((
            part(root, at),
            TieLine(index),
            Mesh3d(assets.rod.clone()),
            MeshMaterial3d(assets.tie(tie.kind).clone()),
        ));
    }
}

/// How large the plate is drawn: the camera is fitted to the layout of the other side.
fn scale_of(positions: &LayoutPositions) -> f32 {
    scene::layout_extent(positions) / PLATE_REACH
}

/// Shows the picture only on its own side of the plate, as large as the camera expects.
fn show(
    position: Navigation,
    reading: Res<ClassGraphReading>,
    model: Res<StandingModel>,
    positions: Res<LayoutPositions>,
    mut roots: Query<(&mut Visibility, &mut Transform), With<WellsRoot>>,
) {
    let next = if position.classes_plate() == Some(ClassesPlate::Standing)
        && words(&reading, &model).is_none()
    {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for (mut shown, mut transform) in &mut roots {
        shown.set_if_neq(next);
        transform.set_if_neq(Transform::from_scale(Vec3::splat(scale_of(&positions))));
    }
}

/// What a box of this side of the plate stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StandingTip {
    Well(WellKind),
    Body(BodyKind),
    /// A household group, by the local name of its graph node.
    Group(String),
    HowTo,
}

const KEY_PREFIX: &str = "classes/standing/";
const BODIES: [BodyKind; 4] = [
    BodyKind::Phi,
    BodyKind::Businesses,
    BodyKind::State,
    BodyKind::Organization,
];

impl StandingTip {
    pub(crate) fn key(&self) -> TooltipKey {
        TooltipKey::new(match self {
            Self::Well(kind) => format!("{KEY_PREFIX}well/{}", kind.name()),
            Self::Body(kind) => format!("{KEY_PREFIX}body/{}", kind.name()),
            Self::Group(id) => format!("{KEY_PREFIX}group/{id}"),
            Self::HowTo => format!("{KEY_PREFIX}how-to"),
        })
    }

    /// The tip a key spells, or `None` for a key this module did not write.
    pub(crate) fn from_key(key: &TooltipKey) -> Option<Self> {
        let rest = key.as_str().strip_prefix(KEY_PREFIX)?;
        if rest == "how-to" {
            return Some(Self::HowTo);
        }
        let (kind, name) = rest.split_once('/')?;
        match kind {
            "well" => WellKind::ALL
                .into_iter()
                .find(|well| well.name() == name)
                .map(Self::Well),
            "body" => BODIES
                .into_iter()
                .find(|body| body.name() == name)
                .map(Self::Body),
            "group" if !name.is_empty() => Some(Self::Group(name.to_owned())),
            _ => None,
        }
    }
}

/// How the plate reads, one line for each thing drawn on it.
const READING: [&str; 7] = [
    "A ball is a group of households, as large as its people. It floats among the places they \
     stand, and a black line shows where it came from since last turn.",
    "A well is a side people can stand on. It's as deep as the hours of work of the people in it.",
    "People outside every well are stranded: they go without, and nobody has shown them a way out.",
    "A red line is what the order pays a group, in the hours that group's own pay buys.",
    "A gray line joins two groups that work side by side. It's as wide as the workers it joins.",
    "A gold line joins two of them where pay buys only one side more hours than it works.",
    "Nothing here is a force. Each ball is placed where the turn's count put its people.",
];

/// Composes a box from the reading on screen; what it does not hold is said, not made up.
pub(crate) fn compose(tip: &StandingTip, model: &StandingModel, shown: bool) -> Composed {
    let written = |heading: &str, lines: Vec<String>| Composed {
        heading: heading.to_owned(),
        lines: lines
            .into_iter()
            .map(|line| vec![Span::Words(line)])
            .collect(),
    };
    if *tip == StandingTip::HowTo {
        return written(HOW_TO, READING.map(str::to_owned).to_vec());
    }
    let missing = || {
        written(
            "Not in this reading",
            vec!["The plate on screen holds no such part.".to_owned()],
        )
    };
    let Some(standing) = model.standing().filter(|_| shown) else {
        return missing();
    };
    match tip {
        StandingTip::Well(kind) => written(kind.name(), standing.well_lines(*kind)),
        StandingTip::Body(kind) => written(kind.name(), standing.body_lines(*kind)),
        StandingTip::Group(id) => standing
            .particles
            .iter()
            .position(|particle| &particle.id == id)
            .map_or_else(missing, |index| {
                let particle = &standing.particles[index];
                let mut lines = standing.particle_lines(particle);
                if let Some(tail) = model
                    .tails()
                    .into_iter()
                    .find(|tail| tail.particle == index)
                {
                    lines.push(format!(
                        "{} of them changed sides this turn",
                        human_numbers::grouped(tail.persons.into())
                    ));
                }
                lines.extend(standing.tie_lines(index));
                written(&particle.name, lines)
            }),
        StandingTip::HowTo => missing(),
    }
}

/// The root of the words of this side of the plate.
#[derive(Component)]
struct StandingOverlay;

/// What the overlay holds: the words in place of the picture, or the names of one reading.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
enum Shown {
    Nothing,
    Words(String),
    Names(u64),
}

/// A child of the overlay that leaves when the overlay shows something else.
#[derive(Component)]
struct OverlayPart;

/// The name of one part, and where the part stands on the plate.
#[derive(Component, Clone, Debug, PartialEq)]
pub(crate) struct PartName {
    id: String,
    kind: NodeKind,
    size: u64,
    at: Vec3,
    radius: f32,
}

fn open(mut commands: Commands) {
    commands.spawn((
        StandingOverlay,
        Shown::Nothing,
        labels::overlay(ClassesPlate::Standing),
    ));
}

/// Every name on the plate: its words, its place and the box it opens.
pub(crate) fn names(standing: &Standing) -> Vec<(PartName, StandingTip, String)> {
    let depths = standing.depths();
    let wells = standing.wells.iter().map(|well| {
        let centre = well.kind.centre();
        // The name of a well hangs at its near rim, clear of the balls inside.
        let at = centre * 1.0;
        let tip = StandingTip::Well(well.kind);
        (
            PartName {
                id: tip.key().as_str().to_owned(),
                kind: NodeKind::Class,
                size: u64::MAX,
                at: Vec3::new(at.x, Standing::height(depths, at), at.y),
                radius: 1.4,
            },
            tip,
            format!(
                "{}\n{} people",
                well.kind.name(),
                human_numbers::grouped(well.persons.into())
            ),
        )
    });
    let bodies = standing.bodies.iter().map(|body| {
        let tip = StandingTip::Body(body.kind);
        (
            PartName {
                id: tip.key().as_str().to_owned(),
                kind: NodeKind::Owner,
                size: BODY_FIRST,
                at: body.kind.place(),
                radius: body_radius(standing, body.kind),
            },
            tip,
            format!(
                "{}\n{} hours",
                body.kind.name(),
                human_numbers::grouped(body.hours.into())
            ),
        )
    });
    let groups = standing
        .particles
        .iter()
        .enumerate()
        .filter_map(|(index, particle)| {
            let tip = StandingTip::Group(particle.id.clone());
            Some((
                PartName {
                    id: tip.key().as_str().to_owned(),
                    kind: NodeKind::WorkforceGroup,
                    size: particle.persons.min(BODY_FIRST - 1),
                    at: standing.place(index)?,
                    radius: standing.radius(particle),
                },
                tip,
                particle.name.clone(),
            ))
        });
    wells.chain(bodies).chain(groups).collect()
}

fn spawn_name(
    commands: &mut Commands,
    root: Entity,
    (name, tip, words): &(PartName, StandingTip, String),
    theme: Theme,
    fonts: &InterfaceFonts,
) {
    let style = match name.kind {
        NodeKind::Class => TypeStyle::Nameplate,
        NodeKind::WorkforceGroup | NodeKind::Owner | NodeKind::OtherOwners => TypeStyle::Caption,
    };
    commands.spawn((
        OverlayPart,
        name.clone(),
        text::text(&theme, fonts, style, ColorToken::Print, words),
        TextLayout::justify(Justify::Center),
        BackgroundColor(theme.color(ColorToken::Paper)),
        ThemedBackground(ColorToken::Paper),
        labels::pinned(Val::Auto, Val::Auto),
        Visibility::Hidden,
        TooltipAnchor(tip.key()),
        ChildOf(root),
    ));
}

/// Prints the name of the plate at its upper left, and under it the ink of each line drawn.
fn spawn_title(
    commands: &mut Commands,
    root: Entity,
    standing: &Standing,
    theme: Theme,
    fonts: &InterfaceFonts,
) {
    let tied = |kind| standing.ties.iter().any(|tie| tie.kind == kind);
    let keys = [
        (
            standing.strongest_pull() != 0,
            theme::FLOW_HOURS,
            "What the order pays them",
        ),
        (
            tied(TieKind::SideBySide),
            theme::PRINT_MUTED,
            "Side by side",
        ),
        (tied(TieKind::BoughtOff), theme::CLASS_OWNER, "Bought off"),
    ];
    commands
        .spawn((
            OverlayPart,
            card_table::headed(card_table::file(SPACE_4), labels::PLATE_MARGIN),
            Pickable::IGNORE,
            ChildOf(root),
        ))
        .with_children(|lines| {
            lines.spawn((
                text::text(
                    &theme,
                    fonts,
                    TypeStyle::CardHeading,
                    ColorToken::Print,
                    PLATE_TITLE,
                ),
                Pickable::IGNORE,
            ));
            for (_, ink, words) in keys.into_iter().filter(|(shown, ..)| *shown) {
                lines
                    .spawn((card_table::rank(SPACE_8), Pickable::IGNORE))
                    .with_children(|line| {
                        line.spawn((
                            card_table::high(
                                card_table::wide(Node::default(), labels::KEY_WIDTH),
                                labels::KEY_HEIGHT,
                            ),
                            BackgroundColor(ink),
                            Pickable::IGNORE,
                        ));
                        line.spawn((
                            text::text(
                                &theme,
                                fonts,
                                TypeStyle::BodySmStrong,
                                ColorToken::Print,
                                words,
                            ),
                            Pickable::IGNORE,
                        ));
                    });
            }
        });
}

/// The people the plate cannot put in a well, in words: none where there are none.
pub(crate) fn outside(standing: &Standing) -> Option<String> {
    let mut lines = Vec::new();
    if standing.stranded != 0 {
        lines.push(format!(
            "{} people are stranded outside every well.",
            human_numbers::grouped(standing.stranded.into())
        ));
    }
    if standing.unread != 0 {
        lines.push(format!(
            "The game hasn't read yet where {} people stand.",
            human_numbers::grouped(standing.unread.into())
        ));
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

fn spawn_note(
    commands: &mut Commands,
    root: Entity,
    standing: &Standing,
    theme: Theme,
    fonts: &InterfaceFonts,
) {
    commands
        .spawn((
            OverlayPart,
            card_table::cornered(card_table::file(SPACE_4), labels::PLATE_MARGIN),
            Pickable::IGNORE,
            ChildOf(root),
        ))
        .with_children(|lines| {
            lines.spawn((
                text::text(
                    &theme,
                    fonts,
                    TypeStyle::BodySmStrong,
                    ColorToken::PrintRed,
                    HOW_TO,
                ),
                TooltipAnchor(StandingTip::HowTo.key()),
            ));
            if let Some(words) = outside(standing) {
                lines.spawn((
                    text::text(
                        &theme,
                        fonts,
                        TypeStyle::Caption,
                        ColorToken::PrintMuted,
                        &words,
                    ),
                    Pickable::IGNORE,
                ));
            }
        });
}

/// Fills the overlay with the names of the reading, or with the words in its place.
fn fill(
    mut commands: Commands,
    (reading, model): (Res<ClassGraphReading>, Res<StandingModel>),
    (theme, fonts): (Res<Theme>, Res<InterfaceFonts>),
    mut overlays: Query<(Entity, &mut Shown), With<StandingOverlay>>,
    parts: Query<Entity, With<OverlayPart>>,
) {
    let Ok((root, mut shown)) = overlays.single_mut() else {
        return;
    };
    let wanted = words(&reading, &model).map_or(Shown::Names(model.revision), Shown::Words);
    if *shown == wanted {
        return;
    }
    for part in &parts {
        commands.entity(part).despawn();
    }
    let turn = labels::spawn_turn_key(&mut commands, root, *theme, &fonts, TURN_LABEL);
    commands.entity(turn).insert(OverlayPart);
    match &wanted {
        Shown::Nothing => {}
        Shown::Words(words) => {
            let frame = labels::stand_in(&mut commands, root, *theme, &fonts, words);
            commands.entity(frame).insert(OverlayPart);
        }
        Shown::Names(_) => {
            if let Some(standing) = model.standing() {
                for name in names(standing) {
                    spawn_name(&mut commands, root, &name, *theme, &fonts);
                }
                spawn_title(&mut commands, root, standing, *theme, &fonts);
                spawn_note(&mut commands, root, standing, *theme, &fonts);
            }
        }
    }
    *shown = wanted;
}

/// What the camera of the scene sees.
#[derive(SystemParam)]
struct View<'w, 's> {
    viewport: Res<'w, ObserverViewport>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    cameras: Query<'w, 's, (&'static Camera, &'static Transform), With<ClassesCamera>>,
    positions: Res<'w, LayoutPositions>,
}

type Names<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static PartName,
        &'static ComputedNode,
        &'static mut Node,
        &'static mut Visibility,
    ),
    Without<StandingOverlay>,
>;

/// Keeps the overlay on the scene, and each name under its part. A name that would cover one
/// placed before it hides, and the name of the part under the pointer always shows.
fn place(
    view: View,
    scale: Option<Res<UiScale>>,
    mut overlays: Query<&mut Node, With<StandingOverlay>>,
    mut found: Names,
) {
    let Ok(mut overlay) = overlays.single_mut() else {
        return;
    };
    let (Some(bounds), Ok(window), Ok((camera, transform))) = (
        view.viewport.0,
        view.windows.single(),
        view.cameras.single(),
    ) else {
        return;
    };
    let ui = scale.map_or(1.0, |scale| scale.0);
    labels::set_box(&mut overlay, bounds.min / ui, Some(bounds.size() / ui));
    let up = transform.up();
    let eye = GlobalTransform::from(*transform);
    let plate = scale_of(&view.positions);
    let mut boxes: Vec<(Entity, LabelBox)> = found
        .iter()
        .filter_map(|(entity, name, computed, ..)| {
            let size = computed.size() / window.scale_factor();
            let at = name.at * plate;
            let anchor = camera.world_to_viewport(&eye, at).ok()?;
            let edge = camera
                .world_to_viewport(&eye, at + up * name.radius * plate)
                .ok()?;
            let corner = labels::label_corner(anchor, size, anchor.distance(edge), bounds);
            (size.min_element() > 0.0).then_some((
                entity,
                LabelBox {
                    id: &name.id,
                    kind: name.kind,
                    size: name.size,
                    anchor: anchor - bounds.min,
                    rect: Rect::from_corners(corner, corner + size),
                },
            ))
        })
        .collect();
    boxes.sort_by_key(|(_, label)| label.id);
    let (entities, boxes): (Vec<_>, Vec<_>) = boxes.into_iter().unzip();
    let pinned = window
        .cursor_position()
        .filter(|pointer| bounds.contains(*pointer))
        .and_then(|pointer| labels::nearest(&boxes, pointer - bounds.min));
    let corners: BTreeMap<Entity, Vec2> = labels::uncluttered(&boxes, pinned)
        .into_iter()
        .zip(entities)
        .zip(&boxes)
        .filter_map(|((kept, entity), label)| kept.then_some((entity, label.rect.min)))
        .collect();
    for (entity, _, _, mut node, mut shown) in &mut found {
        match corners.get(&entity) {
            Some(corner) => {
                labels::set_box(&mut node, *corner / ui, None);
                shown.set_if_neq(Visibility::Inherited);
            }
            None => {
                shown.set_if_neq(Visibility::Hidden);
            }
        }
    }
}

/// Whether the picture is on screen now.
#[derive(SystemParam)]
struct OnScreen<'w> {
    position: Navigation<'w>,
    reading: Res<'w, ClassGraphReading>,
    model: Res<'w, StandingModel>,
}

impl OnScreen<'_> {
    fn shows(&self) -> bool {
        self.position.classes_plate() == Some(ClassesPlate::Standing)
            && words(&self.reading, &self.model).is_none()
    }
}

/// Closes every box when the picture leaves the screen, so no figure of the full view stays
/// open in the known-only view (UI-09).
fn close_with_the_picture(
    mut commands: Commands,
    screen: OnScreen,
    mut state: ResMut<TooltipState>,
    mut was_shown: Local<bool>,
) {
    let now = screen.shows();
    if *was_shown && !now {
        state.close_all(&mut commands);
    }
    *was_shown = now;
}

fn fill_bodies(
    mut commands: Commands,
    mut requests: MessageReader<TooltipBodyRequested>,
    screen: OnScreen,
    (theme, fonts): (Res<Theme>, Res<InterfaceFonts>),
) {
    for request in requests.read() {
        if let Some(tip) = StandingTip::from_key(&request.key) {
            let composed = compose(&tip, &screen.model, screen.shows());
            tooltip::spawn_body(&mut commands, *theme, &fonts, request.body, &composed);
        }
    }
}

/// Registers this side of the plate.
pub(crate) fn install(app: &mut App) {
    app.init_resource::<StandingModel>()
        .add_systems(Startup, setup)
        .add_systems(OnEnter(ClassesPlate::Standing), open)
        .add_systems(
            Update,
            (hang, model, rebuild, show, fill)
                .chain()
                .in_set(ObserverSet::Paint)
                .after(scene::ScenePaint),
        )
        .add_systems(Update, place.after(scene::ScenePose))
        .add_systems(
            Update,
            (
                close_with_the_picture.before(TooltipSystems::Step),
                fill_bodies.after(TooltipSystems::Step),
            ),
        );
}

#[cfg(test)]
#[path = "wells_tests.rs"]
mod tests;
