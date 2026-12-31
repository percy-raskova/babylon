//! The topology of the county: the plate of wells with the people on it, and the names of everything (ADR500, ADR573).
//!
//! [`super::standing`] says where the people of each group stand, [`super::topology`] says what they gave their hours
//! to, and [`super::things`] draws those things and the hours. This module draws the plate and the people, names every
//! part, and lays the card of what is picked beside it. It computes no figure. Nothing moves here between two
//! readings: a part is spawned where it stands, and a new reading replaces the parts. What
//! moved between two periods read one after the other is a tail, from where a group stood to
//! where it stands ([`Tail`]).
//!
//! The known-only view withholds where persons stand, so its plate is level, and it holds the crews and the workplaces
//! that the organization knows from the inside (UI-09). Without an organization there is nothing to draw, and words stand
//! in place of the picture.

use std::collections::BTreeMap;
use std::f32::consts::TAU;

use babylon_interface::kit::key::{self, KeyKind};
use babylon_interface::kit::{
    card_table, TooltipAnchor, TooltipBodyRequested, TooltipKey, TooltipState, TooltipSystems,
};
use babylon_interface::theme::{
    text, ColorToken, InterfaceFonts, Theme, ThemedBackground, TypeStyle, SPACE_4, SPACE_8,
};
use babylon_kernel::geography::CountyGeoid;
use babylon_persistence::identity::CampaignId;
use babylon_persistence::observer_reader::ClassRelation;
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::RenderLayers;
use bevy::ecs::system::SystemParam;
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;
use bevy::ui::UiTransform;
use bevy::ui_widgets::Activate;
use bevy::window::PrimaryWindow;

use super::callouts::{self, Edge, Leader, Name};
use super::labels::{self, LabelBox};
use super::scene::{self, ClassesCamera};
use super::standing::{BodyKind, Side, Standing, WellKind, DEEPEST, FRONT, PLATE_REACH};
use super::things::{self, Asked, Pen, Picture, ThingAssets};
use super::topology::{Board, Spot};
use super::topology_card::{self, Question};
use super::{ropes, survival, ClassesScene};
use crate::class_graph::read::{self, ClassGraph, ClassGraphReading};
use crate::class_layout::{LayoutPositions, NodeKind};
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::glance::named::{self, Names};
use crate::human_numbers;
use crate::navigation::{ClassesPlate, Navigation};
use crate::observer_io::ObserverSet;
use crate::observer_map3d::CLASSES_LAYER;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverViewport;
use crate::selection::{Selection, Thing};
use crate::tooltip::{self, Composed, Span};

/// The words of the key that turns the plate to its next side.
const TURN_LABEL: &str = "Everybody's hours [G]";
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
/// The radius of the mark that a line of what the order or the State pays runs from.
const PAYER_MARK: f32 = 0.07;
/// The radius of a tail.
const TAIL_RADIUS: f32 = 0.035;

/// How far before the middle of its side the name of the side hangs.
const NAME_REACH: f32 = 2.3;
/// Where the names of the stranded end and the names of the people in a well begin, in parts of
/// the scene's width: clear of the plate at each side.
const STRANDED_NAMES: f32 = 0.165;
const WELL_NAMES: f32 = 0.835;
/// The figure that sizes the largest name of each kind. The wells are named first, then the
/// things that hours go to, then the groups by their people.
const THING_FIRST: u64 = 1 << 62;
/// How many groups the plate names: the largest. The card names any other that is picked.
const NAMED_GROUPS: usize = 8;

/// The parent of every drawn part of this side of the plate.
#[derive(Component)]
pub(crate) struct WellsRoot;

/// A drawn part. It leaves when another reading is drawn.
#[derive(Component)]
pub(super) struct WellsPart;

/// The people of a group who stand in one place, by the ball's place in [`Standing::balls`].
#[derive(Component, Debug, PartialEq, Eq)]
pub(crate) struct ParticleBall(pub(crate) usize);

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
fn words(reading: &ClassGraphReading, model: &StandingModel, picture: &Picture) -> Option<String> {
    if let Some(words) = reading.words() {
        return Some(words);
    }
    match reading.graph() {
        Some(ClassGraph::Public(_)) => {
            (!picture.has_things()).then(|| survival::WITHHELD.to_owned())
        }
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
        model.take(
            key.turn.context.campaign,
            key.turn.context.tick,
            Standing::of(graph),
        );
    }
}

/// The meshes and the materials of this side of the plate.
#[derive(Resource)]
pub(super) struct WellsAssets {
    ball: Handle<Mesh>,
    pub(super) rod: Handle<Mesh>,
    lines: Handle<StandardMaterial>,
    surface: Handle<StandardMaterial>,
    contour: Handle<StandardMaterial>,
    /// The solid of each class, in declaration order.
    classes: [Handle<StandardMaterial>; 6],
    tail: Handle<StandardMaterial>,
    /// Who pays a group beside its wage.
    payer: Handle<StandardMaterial>,
}

impl WellsAssets {
    fn class(&self, relation: ClassRelation) -> &Handle<StandardMaterial> {
        let index = ClassRelation::ALL
            .iter()
            .position(|other| *other == relation)
            .expect("ALL holds every relation");
        &self.classes[index]
    }
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(ThingAssets::new(&mut materials));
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
        tail: materials.add(scene::flow(theme::PRINT, 0.6)),
        payer: materials.add(scene::solid(theme::CLASS_OWNER)),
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
pub(super) fn plate_surface(depths: [f32; 3]) -> Vec<Vec3> {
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

pub(super) fn mesh_of(topology: PrimitiveTopology, points: &[Vec3]) -> Mesh {
    let points: Vec<[f32; 3]> = points.iter().map(Vec3::to_array).collect();
    Mesh::new(topology, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; points.len()])
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
}

pub(super) fn between(range: (f32, f32), share: f32) -> f32 {
    range.0 + (range.1 - range.0) * share
}

/// What every drawn part carries. It stands where it is spawned until the next reading.
pub(super) fn part(root: Entity, at: Transform) -> impl Bundle {
    (
        WellsPart,
        DeclaredSurface::new(SurfaceId::ClassHypergraph),
        at,
        RenderLayers::layer(CLASSES_LAYER),
        ChildOf(root),
    )
}

/// What this side of the plate is drawn from.
#[derive(SystemParam)]
struct Drawn<'w> {
    model: Res<'w, StandingModel>,
    picture: Res<'w, Picture>,
    reading: Res<'w, ClassGraphReading>,
    selection: Res<'w, Selection>,
}

impl Drawn<'_> {
    /// The wells of the view: none in the own view, whose reading tells nobody's survival.
    fn standing(&self) -> Option<&Standing> {
        let whole = matches!(self.reading.graph(), Some(ClassGraph::Full(_)));
        self.model.standing().filter(|_| whole)
    }

    fn depths(&self) -> [f32; 3] {
        self.standing().map_or([0.0; 3], Standing::depths)
    }

    /// Counts what is drawn.
    fn revision(&self) -> (u64, u64) {
        (self.model.revision, self.picture.revision)
    }
}

/// Draws the reading on screen, when it or what is picked on it changes. Nothing is drawn before the plate is first
/// turned over.
fn rebuild(
    mut commands: Commands,
    position: Navigation,
    plate: Drawn,
    (assets, things): (Res<WellsAssets>, Res<ThingAssets>),
    mut meshes: ResMut<Assets<Mesh>>,
    (roots, parts): (
        Query<Entity, With<WellsRoot>>,
        Query<Entity, With<WellsPart>>,
    ),
    mut drawn: Local<(u64, u64)>,
) {
    let (Ok(root), Some(_)) = (roots.single(), plate.reading.graph()) else {
        return;
    };
    if *drawn == plate.revision() || position.classes_plate() != Some(ClassesPlate::Standing) {
        return;
    }
    *drawn = plate.revision();
    for part in &parts {
        commands.entity(part).despawn();
    }
    let depths = plate.depths();
    spawn_plate(&mut commands, root, depths, (&assets, &mut meshes));
    if let Some(standing) = plate.standing() {
        for (index, ball) in standing.balls.iter().enumerate() {
            let material = assets.class(standing.particles[ball.particle].class);
            let at = (ball.at, ball.radius);
            let drawn = spawn_ball(&mut commands, root, at, material, &assets);
            commands.entity(drawn).insert(ParticleBall(index));
        }
        spawn_tails(&mut commands, root, &plate.model, (&assets, &mut meshes));
    } else {
        for (index, group) in plate.picture.board.groups.iter().enumerate() {
            let Some(at) = group.ball else {
                continue;
            };
            let drawn = spawn_ball(&mut commands, root, at, &things.known_group, &assets);
            commands.entity(drawn).insert(ParticleBall(index));
        }
    }
    let mut pen = Pen {
        commands: &mut commands,
        root,
        meshes: &mut meshes,
        things: &things,
        shapes: &assets,
    };
    pen.draw(&plate.picture);
    let board = &plate.picture.board;
    if let Some(topology) = plate.reading.topology() {
        pen.ties((board, topology), &plate.selection, depths);
    }
    if let Some(standing) = plate.standing() {
        pen.pulls((board, standing), &plate.selection);
        for (kind, _) in payers(board, standing, &plate.selection) {
            let at = (kind.place(), PAYER_MARK);
            spawn_ball(&mut commands, root, at, &assets.payer, &assets);
        }
    }
}

/// Who pays the picked group beside its wage.
fn payers(board: &Board, standing: &Standing, selection: &Selection) -> Vec<(BodyKind, Vec3)> {
    let picked = selection.group().and_then(|home| board.group(home));
    picked.map_or_else(Vec::new, |index| {
        things::reaching(&board.groups[index], standing)
    })
}

/// Lays the plate: its surface, with the ink of each well, and the lines on it.
fn spawn_plate(
    commands: &mut Commands,
    root: Entity,
    depths: [f32; 3],
    (assets, meshes): (&WellsAssets, &mut Assets<Mesh>),
) {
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
}

/// Lays the lines of the people who changed sides.
fn spawn_tails(
    commands: &mut Commands,
    root: Entity,
    model: &StandingModel,
    (assets, meshes): (&WellsAssets, &mut Assets<Mesh>),
) {
    let depths = model.standing().map_or([0.0; 3], Standing::depths);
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
pub(super) fn spawn_ball(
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

/// Where the plate stands and how large it is drawn: the camera is fitted to the layout of the
/// other side.
pub(super) fn plate_transform(positions: &LayoutPositions) -> Transform {
    let scale = scene::layout_extent(positions) / PLATE_REACH * FILL;
    Transform::from_xyz(0.0, LIFT * scale, 0.0).with_scale(Vec3::splat(scale))
}

/// Shows the picture only on its own side of the plate, as large as the camera expects.
fn show(
    position: Navigation,
    (reading, model, picture): (Res<ClassGraphReading>, Res<StandingModel>, Res<Picture>),
    positions: Res<LayoutPositions>,
    mut roots: Query<(&mut Visibility, &mut Transform), With<WellsRoot>>,
) {
    let next = if position.classes_plate() == Some(ClassesPlate::Standing)
        && words(&reading, &model, &picture).is_none()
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
const PAYERS: [BodyKind; 2] = [BodyKind::Order, BodyKind::State];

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
            "body" => PAYERS
                .into_iter()
                .find(|body| body.name() == name)
                .map(Self::Body),
            "group" if !name.is_empty() => Some(Self::Group(name.to_owned())),
            _ => None,
        }
    }
}

/// How the plate reads, one line for each thing drawn on it.
const READING: [&str; 10] = [
    "A line is hours that a group gave: brown to a workplace, red to a strike or to your organization. It's as wide as they \
     are many.",
    "A gold ball is a workplace, as large as the hours given to it. A gray one is the government's. A small ring is one \
     that you know nothing of from the inside.",
    "A strike is a red ball. The hours stand there while people are out, and the workplace keeps a red ring.",
    "The other balls are the people of one group who stand on one side, as large as they are many. Their color is the \
     class that most of the group is in. The ring around them is their unpaid hours at home.",
    "Class is counted person by person. An hour's pay buys the labor aristocracy more hours of the world's work than they \
     give for it, and it doesn't buy the proletariat that many. The petty bourgeois work for themselves. The labor reserve \
     looks for work, and the lumpen are shut out of it.",
    "A black line shows where people came from since last turn.",
    "A well is a side people can stand on. It's as deep, and as dark, as the hours of work of the people in it. Your own \
     view doesn't tell who stands where, so the plate is level there.",
    "People outside every well are stranded: they go without, and nobody has shown them a way out.",
    "Press a group to see who it's tied to and what reaches it. Press a tie on its card to read the hours behind it. \
     A tie tells what they did. Nothing in the game follows from it yet.",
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
                let mut lines = standing.particle_lines(particle);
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
                written(&particle.name, lines)
            }),
        StandingTip::HowTo => missing(),
    }
}

/// The root of the words of this side of the plate.
#[derive(Component)]
struct StandingOverlay;

/// What the overlay holds: the words in place of the picture, or the names of one reading and of what is picked on it.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
enum Shown {
    Nothing,
    Words(String),
    Names((u64, u64)),
}

/// A child of the overlay that leaves when the overlay shows something else.
#[derive(Component)]
struct OverlayPart;

/// The column at the edge of the plate that the name of a group stands in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Column {
    /// The stranded.
    Left,
    /// Everyone in a well, or on a level plate.
    Right,
}

/// The name of one part, and where the part stands on the plate.
#[derive(Component, Clone, Debug, PartialEq)]
pub(crate) struct PartName {
    id: String,
    kind: NodeKind,
    size: u64,
    at: Vec3,
    radius: f32,
    /// The column of the name of a group. Any other name hangs under its part.
    column: Option<Column>,
}

/// A name on the plate: its words, the box that it opens, and what a press on it picks.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Label {
    pub(crate) part: PartName,
    pub(crate) words: String,
    pub(crate) tip: Option<StandingTip>,
    pub(crate) picks: Option<Names>,
    ink: ColorToken,
}

fn open(mut commands: Commands) {
    commands.spawn((
        StandingOverlay,
        Shown::Nothing,
        labels::overlay(SurfaceId::ClassHypergraph, ClassesPlate::Standing),
    ));
}

/// The names of the sides, each over how many people stand there.
fn side_names(standing: &Standing) -> impl Iterator<Item = Label> + '_ {
    let depths = standing.depths();
    Side::ALL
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
        .map(move |(side, persons)| {
            let tip = StandingTip::Side(side);
            // The name of a side hangs before its balls, on the edge nearest to the camera.
            let at = side.centre() + Vec2::from_angle(FRONT) * NAME_REACH;
            Label {
                part: PartName {
                    id: tip.key().as_str().to_owned(),
                    kind: NodeKind::Class,
                    size: u64::MAX,
                    at: Vec3::new(at.x, Standing::height(depths, at), at.y),
                    radius: 0.0,
                    column: None,
                },
                words: format!(
                    "{}\n{} people",
                    side.name(),
                    human_numbers::grouped(persons.into())
                ),
                tip: Some(tip),
                picks: None,
                ink: ColorToken::Print,
            }
        })
}

/// The names of the largest groups of the full view, each at the place where most of its people stand.
fn group_names<'a>(
    standing: &'a Standing,
    picture: &'a Picture,
    county: CountyGeoid,
) -> impl Iterator<Item = Label> + 'a {
    let mut largest: Vec<usize> = (0..standing.particles.len()).collect();
    largest.sort_by_key(|index| {
        (
            std::cmp::Reverse(standing.particles[*index].persons),
            *index,
        )
    });
    largest.truncate(NAMED_GROUPS);
    largest
        .into_iter()
        .filter_map(|index| standing.main_ball(index))
        .map(move |ball| {
            let particle = &standing.particles[ball.particle];
            let tip = StandingTip::Group(particle.id.clone());
            let mut groups = picture.board.groups.iter();
            Label {
                part: PartName {
                    id: format!("{}/{}", tip.key().as_str(), ball.side.name()),
                    kind: NodeKind::WorkforceGroup,
                    size: ball.persons.min(THING_FIRST - 1),
                    at: ball.at,
                    radius: ball.radius,
                    column: Some(if ball.side == Side::Stranded {
                        Column::Left
                    } else {
                        Column::Right
                    }),
                },
                words: particle.name.clone(),
                tip: Some(tip),
                picks: groups
                    .find(|group| group.id == particle.id)
                    .map(|group| Names::of(Thing::Group(group.home), county)),
                ink: ColorToken::Print,
            }
        })
}

/// The names of the groups of the own view.
fn known_names(picture: &Picture, county: CountyGeoid) -> impl Iterator<Item = Label> + '_ {
    let groups = picture.board.groups.iter().take(NAMED_GROUPS);
    groups.filter_map(move |group| {
        let (at, radius) = group.ball?;
        Some(Label {
            part: PartName {
                id: format!("{KEY_PREFIX}known/{}", group.id),
                kind: NodeKind::WorkforceGroup,
                size: 0,
                at,
                radius,
                column: Some(Column::Right),
            },
            words: group.name.clone(),
            tip: None,
            picks: Some(Names::of(Thing::Group(group.home), county)),
            ink: ColorToken::Print,
        })
    })
}

/// The names of the things that hours go to, each over its hours.
fn thing_names(picture: &Picture, county: CountyGeoid) -> impl Iterator<Item = Label> + '_ {
    picture.named().into_iter().map(move |index| {
        let hub = &picture.board.hubs[index];
        let hours = hub.hours.map_or_else(String::new, |hours| {
            format!("\n{}", tooltip::counted(hours.into(), "hour", "hours"))
        });
        let whole = hub.hours.unwrap_or(0).saturating_add(hub.held_back);
        Label {
            part: PartName {
                id: format!("{KEY_PREFIX}thing/{index}"),
                kind: NodeKind::Owner,
                // What isn't a workplace is named before any of them, however few hours it has.
                size: match hub.spot {
                    Spot::Strike(_) | Spot::Ours => u64::MAX - 1,
                    Spot::Workplace(_) | Spot::Elsewhere => {
                        THING_FIRST.saturating_add(whole.min(THING_FIRST))
                    }
                },
                at: hub.at,
                radius: hub.radius,
                column: None,
            },
            words: format!("{}{hours}", hub.name),
            tip: None,
            picks: Picture::names_of(hub, county),
            ink: things::name_ink(hub.spot),
        }
    })
}

/// The names of whoever pays the picked group beside its wage.
fn payer_names(board: &Board, standing: &Standing, selection: &Selection) -> Vec<Label> {
    let payers = payers(board, standing, selection);
    payers
        .into_iter()
        .map(|(kind, _)| {
            let tip = StandingTip::Body(kind);
            Label {
                part: PartName {
                    id: tip.key().as_str().to_owned(),
                    kind: NodeKind::Owner,
                    size: THING_FIRST,
                    at: kind.place(),
                    radius: PAYER_MARK,
                    column: None,
                },
                words: standing.payer_name(kind),
                tip: Some(tip),
                picks: None,
                ink: ColorToken::Print,
            }
        })
        .collect()
}

/// Every name on the plate. The own view has no `standing`.
fn names(
    standing: Option<&Standing>,
    (picture, county): (&Picture, CountyGeoid),
    selection: &Selection,
) -> Vec<Label> {
    let things = thing_names(picture, county);
    match standing {
        Some(standing) => side_names(standing)
            .chain(things)
            .chain(payer_names(&picture.board, standing, selection))
            .chain(group_names(standing, picture, county))
            .collect(),
        None => things.chain(known_names(picture, county)).collect(),
    }
}

fn spawn_name(
    commands: &mut Commands,
    root: Entity,
    label: &Label,
    theme: Theme,
    fonts: &InterfaceFonts,
) {
    let style = match label.part.kind {
        NodeKind::Class => TypeStyle::Nameplate,
        NodeKind::WorkforceGroup | NodeKind::Owner | NodeKind::OtherOwners => TypeStyle::Caption,
    };
    let mut name = commands.spawn((
        OverlayPart,
        label.part.clone(),
        text::text(&theme, fonts, style, label.ink, &label.words),
        TextLayout::justify(Justify::Center),
        BackgroundColor(theme.color(ColorToken::Paper)),
        ThemedBackground(ColorToken::Paper),
        labels::pinned(Val::Auto, Val::Auto),
        Visibility::Hidden,
        ChildOf(root),
    ));
    if let Some(tip) = &label.tip {
        name.insert(TooltipAnchor(tip.key()));
    }
    if let Some(picks) = &label.picks {
        name.insert(named::on_paper(picks.clone()));
    }
    if label.part.column.is_some() {
        commands.spawn((
            OverlayPart,
            callouts::leader(theme, &label.part.id, ColorToken::PrintMuted),
            ChildOf(root),
        ));
    }
}

/// Lays the two questions at the lower right of the plate. A second press on one takes it back.
fn spawn_questions(
    commands: &mut Commands,
    root: Entity,
    asked: Asked,
    theme: Theme,
    fonts: &InterfaceFonts,
) {
    let corner = commands
        .spawn((
            OverlayPart,
            card_table::pinned_low(card_table::rank(SPACE_8), labels::PLATE_MARGIN),
            Pickable::IGNORE,
            ChildOf(root),
        ))
        .id();
    for question in Question::ALL {
        let chosen = asked.0 == Some(question);
        let kind = if chosen {
            KeyKind::Primary
        } else {
            KeyKind::Plain
        };
        let key = key::key(commands, &theme, fonts, kind, question.words());
        commands
            .entity(key)
            .insert((question, ChildOf(corner)))
            .observe(
                |event: On<Activate>, keys: Query<&Question>, mut asked: ResMut<Asked>| {
                    if let Ok(question) = keys.get(event.entity) {
                        asked.0 = (asked.0 != Some(*question)).then_some(*question);
                    }
                },
            );
    }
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
    standing: Option<&Standing>,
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
            if let Some(words) = standing.and_then(outside) {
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

/// Fills the overlay with the names of the reading and the card of what is picked, or with the words in its place.
fn fill(
    mut commands: Commands,
    plate: Drawn,
    asked: Res<Asked>,
    (theme, fonts): (Res<Theme>, Res<InterfaceFonts>),
    mut overlays: Query<(Entity, &mut Shown), With<StandingOverlay>>,
    parts: Query<Entity, With<OverlayPart>>,
) {
    let Ok((root, mut shown)) = overlays.single_mut() else {
        return;
    };
    let wanted = words(&plate.reading, &plate.model, &plate.picture)
        .map_or_else(|| Shown::Names(plate.revision()), Shown::Words);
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
            let frame = labels::stand_in(
                &mut commands,
                root,
                *theme,
                &fonts,
                (labels::MISSING_KIND, words),
            );
            commands.entity(frame).insert(OverlayPart);
        }
        Shown::Names(_) => {
            let county = plate
                .reading
                .key()
                .map_or_else(read::wayne, |key| key.county);
            let named = (&*plate.picture, county);
            for label in names(plate.standing(), named, &plate.selection) {
                spawn_name(&mut commands, root, &label, *theme, &fonts);
            }
            let card = plate.picture.card(&plate.reading, &plate.selection, *asked);
            if let Some(card) = card {
                let [frame, sheet] = topology_card::lay(&mut commands, root, &card, *theme, &fonts);
                commands.entity(frame).insert(OverlayPart);
                commands.entity(sheet).insert(CardSheet);
            }
            if plate.picture.has_a_roll() {
                spawn_questions(&mut commands, root, *asked, *theme, &fonts);
            }
            spawn_note(&mut commands, root, plate.standing(), *theme, &fonts);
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

/// The card at the upper left of the plate. No name stands on it.
#[derive(Component)]
struct CardSheet;

/// The place of the card, measured from the corner of the plate.
fn card_place(
    cards: &Query<&ComputedNode, With<CardSheet>>,
    ui: f32,
    window: &Window,
) -> Option<Rect> {
    let card = cards.iter().next()?;
    let corner = Vec2::splat(topology_card::CARD_CORNER * ui);
    let size = card.size() / window.scale_factor();
    (size.min_element() > 0.0).then(|| Rect::from_corners(corner, corner + size))
}

type LaidNames<'w, 's> = Query<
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
/// plate, and everyone else at the right.
fn ball_names(boxes: &[(Column, LabelBox)], taken: &[Rect], bounds: Vec2) -> Vec<Rect> {
    let names: Vec<Name> = boxes
        .iter()
        .map(|(_, label)| Name {
            anchor: label.anchor,
            size: label.rect.size(),
        })
        .collect();
    let mut placed = vec![Rect::default(); boxes.len()];
    for (side, edge) in [
        (Column::Left, Edge::Left(STRANDED_NAMES)),
        (Column::Right, Edge::Right(WELL_NAMES)),
    ] {
        let column: Vec<usize> = (0..boxes.len())
            .filter(|&index| boxes[index].0 == side)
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
    mut found: LaidNames,
    mut leaders: Leaders,
    cards: Query<&ComputedNode, With<CardSheet>>,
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
    let mut boxes: Vec<(Entity, Option<Column>, LabelBox)> = found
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
                name.column,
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
    let card = card_place(&cards, ui, window);
    let clear = |label: &LabelBox| card.is_none_or(|card| card.intersect(label.rect).is_empty());
    let mut corners: BTreeMap<Entity, Vec2> = labels::uncluttered(&boxes, pinned)
        .into_iter()
        .zip(entities)
        .zip(&boxes)
        .filter_map(|((kept, entity), label)| {
            (kept && clear(label)).then_some((entity, label.rect.min))
        })
        .collect();
    let taken: Vec<Rect> = boxes.iter().map(|label| label.rect).chain(card).collect();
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
    picture: Res<'w, Picture>,
}

impl OnScreen<'_> {
    fn shows(&self) -> bool {
        self.position.classes_plate() == Some(ClassesPlate::Standing)
            && words(&self.reading, &self.model, &self.picture).is_none()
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
        .init_resource::<Selection>()
        .init_resource::<Picture>()
        .init_resource::<Asked>()
        .add_systems(Startup, setup)
        .add_systems(OnEnter(ClassesPlate::Standing), open)
        .add_systems(Update, things::press.in_set(ObserverSet::Input))
        .add_systems(
            Update,
            (
                hang,
                model,
                things::end_question,
                things::compose,
                rebuild,
                show,
                fill,
            )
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
pub(crate) mod tests;
