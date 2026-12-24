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
use bevy::ui::UiTransform;
use bevy::window::PrimaryWindow;

use super::callouts::{self, Edge, Leader, Name};
use super::labels::{self, LabelBox};
use super::scene::{self, ClassesCamera};
use super::standing::{
    self, BodyKind, MadeUpPlate, Side, Standing, TieKind, WellKind, DEEPEST, FRONT, PLATE_REACH,
};
use super::{mapping, ropes, survival, ClassesScene};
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
/// Its name while it shows made-up numbers.
const MADE_UP_TITLE: &str = "Where people stand · made-up numbers";
/// The words of the key that turns the plate back.
const TURN_LABEL: &str = "The county's body [G]";
/// The name of the box that says how to read the plate.
const HOW_TO: &str = "How to read this";

/// How much larger than a sphere's fit the flat plate is drawn, and how far it is lifted, in its own
/// units: the camera is fitted to a sphere, and the plate lies low in it.
const FILL: f32 = 1.4;
const LIFT: f32 = 1.3;
/// The gap between two lines of the drawn plate, and the length of one straight piece of them.
const LINE_GAP: f32 = 0.7;
const LINE_STEP: f32 = 0.175;
/// How far under its lines the surface of the plate lies, so the lines never sink into it.
const SURFACE_DROP: f32 = 0.02;
/// The rings and the spokes the surface of the plate is cut into.
const SURFACE_RINGS: u16 = 60;
const SURFACE_SPOKES: u16 = 96;
/// How much of the ink of its side the middle of the fullest well takes.
const WELL_INK: f32 = 0.5;
/// How far the paper shows through a line of what the order pays.
const PULL_INK: f32 = 0.6;
/// The radius of the largest body.
const BODY_RADIUS: f32 = 0.72;
/// The radius of the mark that keeps Φ's place, where its lines meet.
const PHI_MARK: f32 = 0.07;
/// The radius of the thinnest and of the widest pull, and of the thinnest and widest tie.
const PULL_RADIUS: (f32, f32) = (0.012, 0.11);
const TIE_RADIUS: (f32, f32) = (0.012, 0.06);
/// The radius of a tail.
const TAIL_RADIUS: f32 = 0.035;

/// How far before the middle of its side the name of the side hangs.
const NAME_REACH: f32 = 2.3;
/// The height of the swatch that names the colour of a ball.
const BALL_KEY: f32 = 14.0;
/// Where the names of the stranded end and the names of the people in a well begin, in parts of
/// the scene's width: clear of the plate at each side.
const STRANDED_NAMES: f32 = 0.165;
const WELL_NAMES: f32 = 0.835;
/// The figure that sizes the largest name of each kind. The wells are named first, then the
/// bodies, then the groups by their people.
const BODY_FIRST: u64 = 1 << 62;

/// The parent of every drawn part of this side of the plate.
#[derive(Component)]
pub(crate) struct WellsRoot;

/// A drawn part. It leaves when another reading is drawn.
#[derive(Component)]
struct WellsPart;

/// The people of a group who stand in one place, by the ball's place in [`Standing::balls`].
#[derive(Component, Debug, PartialEq, Eq)]
pub(crate) struct ParticleBall(pub(crate) usize);

/// The line of one pull, to the group at this place in [`Standing::particles`].
#[derive(Component, Debug, PartialEq, Eq)]
pub(crate) struct PullLine {
    pub(crate) from: BodyKind,
    pub(crate) to: usize,
}

/// The line of one tie, by its place in [`Standing::ties`].
#[derive(Component, Debug, PartialEq, Eq)]
pub(crate) struct TieLine(pub(crate) usize);

/// The line of the people who came to one side, by the group's place in [`Standing::particles`].
#[derive(Component, Debug, PartialEq, Eq)]
pub(crate) struct TailLine {
    pub(crate) particle: usize,
    pub(crate) to: Side,
}

/// The people of a group who changed sides since the period before.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Tail {
    pub(crate) particle: usize,
    /// The side the group lost the most people from.
    pub(crate) left: Side,
    pub(crate) to: Side,
    pub(crate) persons: u64,
    /// Where they stood, and where they stand.
    pub(crate) line: (Vec3, Vec3),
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

    /// The people who changed sides since the period before, where that was read. The count tells
    /// how many each side gained and lost and not who went where, so a tail starts at the side
    /// that lost the most of the group.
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
                Some(changes(before, now, (was, particle)))
            })
            .flatten()
            .collect()
    }
}

/// The tails of one group, at its places in the period before and in this one.
fn changes(before: &Standing, now: &Standing, (was, particle): (usize, usize)) -> Vec<Tail> {
    let (then, split) = (&before.particles[was].split, &now.particles[particle].split);
    let lost = |side: Side| side.persons(then).saturating_sub(side.persons(split));
    let ball = |standing: &Standing, particle, side| {
        standing
            .balls
            .iter()
            .find(|ball| ball.particle == particle && ball.side == side)
            .map(|ball| ball.at)
    };
    let all: u64 = Side::ALL.into_iter().map(lost).sum();
    let Some(left) = Side::ALL
        .into_iter()
        .filter(|side| lost(*side) != 0)
        .max_by_key(|side| lost(*side))
    else {
        return Vec::new();
    };
    Side::ALL
        .into_iter()
        .filter_map(|to| {
            let persons = to.persons(split).saturating_sub(to.persons(then)).min(all);
            (persons != 0).then_some(())?;
            Some(Tail {
                particle,
                left,
                to,
                persons,
                line: (ball(before, was, left)?, ball(now, particle, to)?),
            })
        })
        .collect()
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
    set_against: Handle<StandardMaterial>,
    solidarity: Handle<StandardMaterial>,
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
            TieKind::SetAgainst => &self.set_against,
            TieKind::Solidarity => &self.solidarity,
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
        // The colour is in the mesh: the paper, and the ink of each well as far as it is deep.
        surface: materials.add(StandardMaterial {
            cull_mode: None,
            unlit: true,
            ..default()
        }),
        contour: materials.add(scene::shell(theme::PRINT)),
        classes: ClassRelation::ALL
            .map(|relation| materials.add(scene::solid(scene::class_colour(relation)))),
        pull: materials.add(scene::flow(theme::CLASS_OWNER, PULL_INK)),
        side_by_side: materials.add(scene::relation(theme::PRINT_MUTED)),
        bought_off: materials.add(scene::relation(theme::CLASS_OWNER)),
        set_against: materials.add(scene::relation(theme::PRINT)),
        solidarity: materials.add(scene::relation(theme::PRINT_RED)),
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

/// The ink of a side: gold for the order, black for the fascists, red for the movement.
const fn well_colour(kind: WellKind) -> Color {
    match kind {
        WellKind::GoingAlong => theme::CLASS_OWNER,
        WellKind::Fascism => theme::PRINT,
        WellKind::Movement => theme::PRINT_RED,
    }
}

/// The colour of the surface at `at`: paper, with the ink of each well as strong as the well is
/// deep there. A side nobody works for is paper, and flat.
fn surface_colour(depths: [f32; 3], at: Vec2) -> [f32; 4] {
    WellKind::ALL
        .into_iter()
        .zip(Standing::deep(depths, at))
        .fold(theme::SHEET.to_linear(), |paper, (kind, deep)| {
            paper.mix(
                &well_colour(kind).to_linear(),
                (deep / DEEPEST).clamp(0.0, 1.0) * WELL_INK,
            )
        })
        .to_f32_array()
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
        standing::share(body.hours.into(), largest.into()).cbrt() * BODY_RADIUS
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
    let surface = plate_surface(depths);
    let inks: Vec<[f32; 4]> = surface
        .iter()
        .map(|point| surface_colour(depths, point.xz()))
        .collect();
    for (mesh, material) in [
        (
            mesh_of(PrimitiveTopology::LineList, &plate_lines(depths)),
            &assets.lines,
        ),
        (
            mesh_of(PrimitiveTopology::TriangleList, &surface)
                .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, inks),
            &assets.surface,
        ),
    ] {
        commands.spawn((
            part(root, Transform::default()),
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(material.clone()),
        ));
    }
    spawn_bodies(&mut commands, root, standing, &assets);
    spawn_particles(&mut commands, root, standing, &assets);
    spawn_ties(&mut commands, root, standing, &assets, &mut meshes);
    for tail in model.tails() {
        let Some(rope) = ropes::rope(depths, tail.line, TAIL_RADIUS) else {
            continue;
        };
        commands.spawn((
            part(root, Transform::default()),
            TailLine {
                particle: tail.particle,
                to: tail.to,
            },
            Mesh3d(meshes.add(rope)),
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

/// Spawns each ball and each group's pulls.
fn spawn_particles(
    commands: &mut Commands,
    root: Entity,
    standing: &Standing,
    assets: &WellsAssets,
) {
    for (index, ball) in standing.balls.iter().enumerate() {
        let material = assets.class(standing.particles[ball.particle].class);
        let drawn = spawn_ball(commands, root, (ball.at, ball.radius), material, assets);
        commands.entity(drawn).insert(ParticleBall(index));
    }
    let strongest = standing.strongest_pull();
    for (index, particle) in standing.particles.iter().enumerate() {
        let Some(ball) = standing.main_ball(index) else {
            continue;
        };
        for pull in &particle.pulls {
            // Money that buys no hours by the group's own pay has no width to draw.
            let Some(hours) = pull.micro_hours else {
                continue;
            };
            let width = between(PULL_RADIUS, standing::share(hours, strongest).sqrt());
            let Some(at) = scene::rod_transform(pull.from.place(), ball.at, width) else {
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
}

/// Lays the tie between each two groups over the plate.
fn spawn_ties(
    commands: &mut Commands,
    root: Entity,
    standing: &Standing,
    assets: &WellsAssets,
    meshes: &mut Assets<Mesh>,
) {
    let depths = standing.depths();
    let most = standing
        .ties
        .iter()
        .map(|tie| tie.workers)
        .max()
        .unwrap_or(0);
    for (index, tie) in standing.ties.iter().enumerate() {
        let width = between(
            TIE_RADIUS,
            standing::share(tie.workers.into(), most.into()).sqrt(),
        );
        let Some(rope) = standing
            .main_ball(tie.ends.0)
            .zip(standing.main_ball(tie.ends.1))
            .and_then(|(first, second)| ropes::rope(depths, (first.at, second.at), width))
        else {
            continue;
        };
        commands.spawn((
            part(root, Transform::default()),
            TieLine(index),
            Mesh3d(meshes.add(rope)),
            MeshMaterial3d(assets.tie(tie.kind).clone()),
        ));
    }
}

/// Where the plate stands and how large it is drawn: the camera is fitted to the layout of the
/// other side.
pub(crate) fn plate_transform(positions: &LayoutPositions) -> Transform {
    let scale = scene::layout_extent(positions) / PLATE_REACH * FILL;
    Transform::from_xyz(0.0, LIFT * scale, 0.0).with_scale(Vec3::splat(scale))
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
        transform.set_if_neq(plate_transform(&positions));
    }
}

/// What a box of this side of the plate stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StandingTip {
    Side(Side),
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
            Self::Side(side) => format!("{KEY_PREFIX}side/{}", side.name()),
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
            "side" => Side::ALL
                .into_iter()
                .find(|side| side.name() == name)
                .map(Self::Side),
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
const READING: [&str; 8] = [
    "A ball is the people of one group who stand on one side. It's as large as they are many, but \
     never too small to see. Its color is the class that most of the group is in.",
    "A black line shows where people came from since last turn.",
    "A well is a side people can stand on. It's as deep, and as dark, as the hours of work of the \
     people in it. A side with nobody in it is flat.",
    "People outside every well are stranded: they go without, and nobody has shown them a way out.",
    "A pale gold line is what the order pays a group, in the hours that group's own pay buys. It runs to \
     where most of the group stands.",
    "A gray line joins two groups that work side by side. It's as wide as the workers it joins.",
    "A solid gold line joins two of them where pay buys only one side more hours than it works.",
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
        StandingTip::Side(Side::Well(kind)) => written(kind.name(), standing.well_lines(*kind)),
        StandingTip::Side(Side::Stranded) => {
            written(Side::Stranded.name(), standing.stranded_lines())
        }
        StandingTip::Body(kind) => written(kind.name(), standing.body_lines(*kind)),
        StandingTip::Group(id) => standing
            .particles
            .iter()
            .position(|particle| &particle.id == id)
            .map_or_else(missing, |index| {
                let particle = &standing.particles[index];
                let mut lines = Standing::particle_lines(particle);
                for tail in model.tails() {
                    if tail.particle == index {
                        lines.push(format!(
                            "{} gained {} of them this turn, and {} lost the most",
                            tail.to.name(),
                            human_numbers::grouped(tail.persons.into()),
                            tail.left.name().to_lowercase()
                        ));
                    }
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
    /// The side a ball stands on, and none for a side or a body.
    ball: Option<Side>,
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
    let sides = Side::ALL
        .into_iter()
        .map(|side| {
            let persons = standing
                .balls
                .iter()
                .filter(|ball| ball.side == side)
                .map(|ball| ball.persons)
                .sum::<u64>();
            (side, persons)
        })
        // A well stands whoever is in it. Nobody stranded is no place at all.
        .filter(|(side, persons)| *side != Side::Stranded || *persons != 0)
        .map(|(side, persons)| {
            let tip = StandingTip::Side(side);
            // The name of a side hangs before its balls, on the edge nearest to the camera.
            let at = side.centre() + Vec2::from_angle(FRONT) * NAME_REACH;
            (
                PartName {
                    id: tip.key().as_str().to_owned(),
                    kind: NodeKind::Class,
                    size: u64::MAX,
                    at: Vec3::new(at.x, Standing::height(depths, at), at.y),
                    radius: 0.0,
                    ball: None,
                },
                tip,
                format!(
                    "{}\n{} people",
                    side.name(),
                    human_numbers::grouped(persons.into())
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
                ball: None,
            },
            tip,
            format!(
                "{}\n{} hours",
                body.kind.name(),
                human_numbers::grouped(body.hours.into())
            ),
        )
    });
    let groups = standing.balls.iter().map(|ball| {
        let particle = &standing.particles[ball.particle];
        let tip = StandingTip::Group(particle.id.clone());
        (
            PartName {
                id: format!("{}/{}", tip.key().as_str(), ball.side.name()),
                kind: NodeKind::WorkforceGroup,
                size: ball.persons.min(BODY_FIRST - 1),
                at: ball.at,
                radius: ball.radius,
                ball: Some(ball.side),
            },
            tip,
            particle.name.clone(),
        )
    });
    sides.chain(bodies).chain(groups).collect()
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
    if name.ball.is_some() {
        commands.spawn((
            OverlayPart,
            callouts::leader(theme, &name.id, ColorToken::PrintMuted),
            ChildOf(root),
        ));
    }
}

/// Prints the name of the plate at its upper left, and under it the ink of each line drawn.
fn spawn_title(
    commands: &mut Commands,
    root: Entity,
    (standing, made_up): (&Standing, bool),
    theme: Theme,
    fonts: &InterfaceFonts,
) {
    let tied = |kind| standing.ties.iter().any(|tie| tie.kind == kind);
    // The colour of a ball is the class most of its group is in, so each colour drawn is named.
    let classes = ClassRelation::ALL.into_iter().map(|class| {
        let drawn = standing
            .balls
            .iter()
            .any(|ball| standing.particles[ball.particle].class == class)
            // The table inks its balls by whom they stand with.
            && !made_up;
        let words = format!("Mostly {}", mapping::class_name(class).to_lowercase());
        (drawn, BALL_KEY, scene::class_colour(class), words)
    });
    let lines = [
        (
            standing.strongest_pull() != 0,
            theme::CLASS_OWNER.with_alpha(PULL_INK),
            "What the order pays them",
        ),
        (
            tied(TieKind::SideBySide),
            theme::PRINT_MUTED,
            "Side by side",
        ),
        (tied(TieKind::BoughtOff), theme::CLASS_OWNER, "Bought off"),
        (
            tied(TieKind::SetAgainst),
            theme::PRINT,
            "Against each other",
        ),
        (tied(TieKind::Solidarity), theme::PRINT_RED, "Solidarity"),
    ]
    .map(|(drawn, ink, words)| (drawn, labels::KEY_HEIGHT, ink, words.to_owned()));
    let keys: Vec<_> = classes.chain(lines).collect();
    commands
        .spawn((
            OverlayPart,
            card_table::headed(card_table::file(SPACE_4), labels::PLATE_MARGIN),
            Pickable::IGNORE,
            ChildOf(root),
        ))
        .with_children(|lines| {
            // The ground of the table runs under them, so there they are printed on slips.
            let slip = |mut line: EntityCommands| {
                if made_up {
                    line.insert((
                        BackgroundColor(theme.color(ColorToken::Paper)),
                        ThemedBackground(ColorToken::Paper),
                    ));
                }
            };
            slip(lines.spawn((
                text::text(
                    &theme,
                    fonts,
                    TypeStyle::CardHeading,
                    ColorToken::Print,
                    if made_up { MADE_UP_TITLE } else { PLATE_TITLE },
                ),
                Pickable::IGNORE,
            )));
            for (_, height, ink, words) in keys.into_iter().filter(|(shown, ..)| *shown) {
                lines
                    .spawn((card_table::rank(SPACE_8), Pickable::IGNORE))
                    .with_children(|line| {
                        line.spawn((
                            card_table::high(
                                card_table::wide(Node::default(), labels::KEY_WIDTH),
                                height,
                            ),
                            BackgroundColor(ink),
                            Pickable::IGNORE,
                        ));
                        slip(line.spawn((
                            text::text(
                                &theme,
                                fonts,
                                TypeStyle::BodySmStrong,
                                ColorToken::Print,
                                &words,
                            ),
                            Pickable::IGNORE,
                        )));
                    });
            }
        });
}

/// The people the plate cannot place, in words: none where there are none.
pub(crate) fn outside(standing: &Standing) -> Option<String> {
    (standing.unread != 0).then(|| {
        format!(
            "The game hasn't read yet where {} people stand.",
            human_numbers::grouped(standing.unread.into())
        )
    })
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
    made_up: Option<Res<MadeUpPlate>>,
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
    let made_up = made_up.is_some();
    if !made_up {
        let turn = labels::spawn_turn_key(&mut commands, root, *theme, &fonts, TURN_LABEL);
        commands.entity(turn).insert(OverlayPart);
    }
    match &wanted {
        Shown::Nothing => {}
        Shown::Words(words) => {
            let frame = labels::stand_in(&mut commands, root, *theme, &fonts, words);
            commands.entity(frame).insert(OverlayPart);
        }
        Shown::Names(_) => {
            if let Some(standing) = model.standing() {
                // The table writes its own signs and slips.
                if !made_up {
                    for name in names(standing) {
                        spawn_name(&mut commands, root, &name, *theme, &fonts);
                    }
                    spawn_note(&mut commands, root, standing, *theme, &fonts);
                }
                spawn_title(&mut commands, root, (standing, made_up), *theme, &fonts);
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

type Leaders<'w, 's> = Query<
    'w,
    's,
    (
        &'static Leader,
        &'static mut Node,
        &'static mut UiTransform,
        &'static mut Visibility,
    ),
    (
        With<OverlayPart>,
        Without<PartName>,
        Without<StandingOverlay>,
    ),
>;

/// The names of the balls, each in the column of its place: the stranded at the left of the
/// plate, and everyone in a well at the right.
fn ball_names(boxes: &[(Side, LabelBox)], taken: &[Rect], bounds: Vec2) -> Vec<Rect> {
    let names: Vec<Name> = boxes
        .iter()
        .map(|(_, label)| Name {
            anchor: label.anchor,
            size: label.rect.size(),
        })
        .collect();
    let mut placed = vec![Rect::default(); boxes.len()];
    for (stranded, edge) in [
        (true, Edge::Left(STRANDED_NAMES)),
        (false, Edge::Right(WELL_NAMES)),
    ] {
        let column: Vec<usize> = (0..boxes.len())
            .filter(|&index| (boxes[index].0 == Side::Stranded) == stranded)
            .collect();
        for (index, rect) in callouts::stacked(&column, &names, taken, bounds, edge) {
            placed[index] = rect;
        }
    }
    placed
}

/// Keeps the overlay on the scene, and the name of each side and each body under its part. One
/// that would cover another placed before it hides, and the one under the pointer always shows.
/// The balls of a place lie close together, so their names stand in a column at the edge of the
/// plate with a line from each to its ball ([`ball_names`]).
fn place(
    view: View,
    scale: Option<Res<UiScale>>,
    mut overlays: Query<&mut Node, With<StandingOverlay>>,
    mut found: Names,
    mut leaders: Leaders,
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
    let plate = plate_transform(&view.positions);
    let mut boxes: Vec<(Entity, Option<Side>, LabelBox)> = found
        .iter()
        .filter_map(|(entity, name, computed, ..)| {
            let size = computed.size() / window.scale_factor();
            let at = plate.transform_point(name.at);
            let anchor = camera.world_to_viewport(&eye, at).ok()?;
            let edge = camera
                .world_to_viewport(&eye, at + up * name.radius * plate.scale.y)
                .ok()?;
            let corner = labels::label_corner(anchor, size, anchor.distance(edge), bounds);
            (size.min_element() > 0.0).then_some((
                entity,
                name.ball,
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
    boxes.sort_by_key(|(_, _, label)| label.id);
    let (balls, parts): (Vec<_>, Vec<_>) =
        boxes.into_iter().partition(|(_, ball, _)| ball.is_some());
    let (entities, boxes): (Vec<_>, Vec<_>) = parts
        .into_iter()
        .map(|(entity, _, label)| (entity, label))
        .unzip();
    let pinned = window
        .cursor_position()
        .filter(|pointer| bounds.contains(*pointer))
        .and_then(|pointer| labels::nearest(&boxes, pointer - bounds.min));
    let mut corners: BTreeMap<Entity, Vec2> = labels::uncluttered(&boxes, pinned)
        .into_iter()
        .zip(entities)
        .zip(&boxes)
        .filter_map(|((kept, entity), label)| kept.then_some((entity, label.rect.min)))
        .collect();
    let taken: Vec<Rect> = boxes.iter().map(|label| label.rect).collect();
    let (entities, balls): (Vec<_>, Vec<_>) = balls
        .into_iter()
        .filter_map(|(entity, side, label)| Some((entity, (side?, label))))
        .unzip();
    let set_out = ball_names(&balls, &taken, bounds.size());
    corners.extend(
        entities
            .into_iter()
            .zip(set_out.iter().map(|rect| rect.min)),
    );
    let lines: BTreeMap<&str, (Vec2, Vec2)> = balls
        .iter()
        .zip(&set_out)
        .map(|((_, label), rect)| (label.id, callouts::ends(*rect, label.anchor)))
        .collect();
    for (leader, mut node, mut turn, mut shown) in &mut leaders {
        let line = lines.get(leader.node.as_str());
        if let Some(&(from, to)) = line {
            callouts::rule(&mut node, &mut turn, from / ui, to / ui);
        }
        shown.set_if_neq(line.map_or(Visibility::Hidden, |_| Visibility::Inherited));
    }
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
