//! Pointing a card at a group or a tie, and moving the parts of the board after a play.
//!
//! The board draws where each part stands and never moves it. Here a part goes from where it
//! stood to where it stands over [`GLIDE`] seconds, so the player sees whom a card moved.

use std::f32::consts::TAU;

use babylon_card_table::{Aim, Facing, Group, Mover, Stand, Target};
use babylon_interface::kit::card_table as lay_out;
use babylon_interface::theme::{
    text, ColorToken, InterfaceFonts, Theme, ThemedBackground, TypeStyle,
};
use bevy::camera::visibility::RenderLayers;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use bevy::ui::UiSystems;
use bevy::window::PrimaryWindow;

use super::ground::Sign;
use super::lay::HandCard;
use super::panels::LookedAt;
use super::play::{Ask, Table};
use super::press::SIDES;
use super::ties;
use super::TableSet;
use crate::class_layout::LayoutPositions;
use crate::classes::scene::{self, ClassesCamera, ClassesOrbit, ScenePose};
use crate::classes::standing::{Standing, FRONT};
use crate::classes::wells::{self, ParticleBall, PullLine, StandingModel, TailLine, WellsRoot};
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::kit_surface::KitSurface;
use crate::observer_map3d::CLASSES_LAYER;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverViewport;

/// The seconds a part takes from where it stood to where it stands.
const GLIDE: f32 = 0.55;
/// The seconds the ring round what an event touched takes to spread.
const RING: f32 = 0.6;
/// How near the pointer must come to a target, in logical pixels.
const REACH: f32 = 74.0;

/// Where the parts of the board are on their way.
#[derive(Resource, Debug, Default)]
pub(super) struct Glide {
    from: Vec<Vec3>,
    to: Vec<Vec3>,
    gone: f32,
    /// How deep the wells of the board on show are.
    pub(super) depths: [f32; 3],
}

impl Glide {
    pub(super) fn at(&self, group: usize) -> Option<Vec3> {
        let (from, to) = (self.from.get(group)?, self.to.get(group)?);
        let left = 1.0 - (self.gone / GLIDE).clamp(0.0, 1.0);
        Some(to.lerp(*from, left * left * left))
    }
}

/// Follows the board on show: each group sets out from where it is now.
fn set_out(time: Res<Time>, model: Res<StandingModel>, mut glide: ResMut<Glide>) {
    glide.gone += time.delta_secs();
    let Some(standing) = model.standing().filter(|_| model.is_changed()) else {
        return;
    };
    let depths = standing.depths();
    let to: Vec<Vec3> = standing.balls.iter().map(|ball| ball.at).collect();
    if to == glide.to {
        return;
    }
    let from = (0..to.len())
        .map(|group| glide.at(group).unwrap_or(to[group]))
        .collect();
    *glide = Glide {
        from,
        to,
        gone: 0.0,
        depths,
    };
}

type Moving<'w, 's, Of, Not> = Query<'w, 's, (&'static Of, &'static mut Transform), Not>;

/// A line of the board that is none of the parts that move.
type NoOtherPart = (Without<ParticleBall>, Without<PullLine>);

/// Puts every part where it is on its way: the balls, the lines that end at them.
fn move_the_parts(
    glide: Res<Glide>,
    mut balls: Moving<ParticleBall, Without<PullLine>>,
    mut pulls: Moving<PullLine, ()>,
    mut tails: Moving<TailLine, NoOtherPart>,
) {
    // The table shows a move as it happens, so the board's line from last turn is not drawn.
    for (_, mut tail) in &mut tails {
        tail.set_if_neq(Transform::from_scale(Vec3::ZERO));
    }

    for (ball, mut transform) in &mut balls {
        if let Some(at) = glide.at(ball.0) {
            if transform.translation != at {
                transform.translation = at;
            }
        }
    }
    for (pull, mut transform) in &mut pulls {
        let width = transform.scale.x;
        if let Some(rod) = glide
            .at(pull.to)
            .and_then(|at| scene::rod_transform(pull.from.place(), at, width))
        {
            transform.set_if_neq(rod);
        }
    }
}

pub(super) fn group_index(group: Group) -> usize {
    Group::ALL
        .into_iter()
        .position(|other| other == group)
        .unwrap_or(0)
}

/// What the camera of the board sees, in the pixels of the window.
#[derive(SystemParam)]
pub(super) struct Sight<'w, 's> {
    viewport: Res<'w, ObserverViewport>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    cameras: Query<'w, 's, (&'static Camera, &'static Transform), With<ClassesCamera>>,
    positions: Res<'w, LayoutPositions>,
    glide: Res<'w, Glide>,
}

impl Sight<'_, '_> {
    /// The room of the board in the window.
    pub(super) fn room(&self) -> Option<Rect> {
        self.viewport.0
    }

    /// Where a point of the plate shows.
    pub(super) fn of(&self, at: Vec3) -> Option<Vec2> {
        let (camera, transform) = self.cameras.single().ok()?;
        camera
            .world_to_viewport(
                &GlobalTransform::from(*transform),
                wells::plate_transform(&self.positions).transform_point(at),
            )
            .ok()
    }

    /// Where a target stands on the plate.
    fn place(&self, target: Target) -> Option<Vec3> {
        match target {
            Target::Nowhere => None,
            Target::Group(group) => self.glide.at(group_index(group)),
            Target::Tie(tie) => {
                let (first, second) = tie.ends();
                Some(ties::over(
                    self.glide.depths,
                    self.glide.at(group_index(first))?,
                    self.glide.at(group_index(second))?,
                    0.5,
                ))
            }
        }
    }

    /// The pointer, while it is over the board.
    fn pointer(&self) -> Option<Vec2> {
        let pointer = self.windows.single().ok()?.cursor_position()?;
        self.viewport
            .0
            .is_some_and(|room| room.contains(pointer))
            .then_some(pointer)
    }

    /// How far the pointer is from a target as it shows: from a ball, or from the whole line.
    fn far(&self, target: Target, pointer: Vec2) -> Option<f32> {
        if let Target::Tie(tie) = target {
            let ends = tie.ends();
            let first = self.of(self.glide.at(group_index(ends.0))?)?;
            let second = self.of(self.glide.at(group_index(ends.1))?)?;
            let along = second - first;
            let share = (pointer - first).dot(along) / along.length_squared().max(1.0);
            // The ends of a line belong to the balls, and other lines meet there.
            return Some(pointer.distance(first + along * share.clamp(0.25, 0.75)));
        }
        Some(pointer.distance(self.of(self.place(target)?)?))
    }
}

/// Reads out the group under the pointer while no card is held.
fn look(table: Res<Table>, sight: Sight, mut looked: ResMut<LookedAt>) {
    let near = sight
        .pointer()
        .filter(|_| table.held.is_none())
        .and_then(|pointer| {
            Group::ALL
                .into_iter()
                .filter_map(|group| Some((sight.far(Target::Group(group), pointer)?, group)))
                .filter(|(far, _)| *far < REACH * 0.6)
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, group)| group)
        });
    if looked.group != near {
        looked.group = near;
    }
}

/// Points the held card at the target nearest the pointer, and plays it on a press.
fn point(
    table: Res<Table>,
    sight: Sight,
    buttons: Res<ButtonInput<MouseButton>>,
    mut last: Local<Option<Vec2>>,
    mut asks: MessageWriter<Ask>,
) {
    let Some(held) = table.held else {
        return;
    };
    let Some(pointer) = sight.pointer() else {
        return;
    };
    if held.id.aim() == Aim::Nowhere && !held.legwork {
        if buttons.just_pressed(MouseButton::Left) {
            asks.write(Ask::Play);
        }
        return;
    }
    let near = table
        .targets()
        .into_iter()
        .filter_map(|target| Some((sight.far(target, pointer)?, target)))
        .filter(|(far, _)| *far < REACH)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, target)| target);
    // The pointer rules only while it moves, so that the keys can point too.
    let moved = last.replace(pointer) != Some(pointer);
    if moved && near.is_some() && near != table.aim {
        asks.write(Ask::Point(near));
    }
    if buttons.just_pressed(MouseButton::Left) {
        if let Some(near) = near {
            asks.write(Ask::Point(Some(near)));
            asks.write(Ask::Play);
        }
    }
    if buttons.just_pressed(MouseButton::Right) {
        asks.write(Ask::LetGo);
    }
}

/// The meshes and the inks of the marks.
#[derive(Resource)]
struct Marks {
    ring: Handle<Mesh>,
    ball: Handle<Mesh>,
    rod: Handle<Mesh>,
    can: Handle<StandardMaterial>,
    aimed: Handle<StandardMaterial>,
    ours: Handle<StandardMaterial>,
    theirs: Handle<StandardMaterial>,
    state: Handle<StandardMaterial>,
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut ink = |colour, alpha| materials.add(scene::flow(colour, alpha));
    commands.insert_resource(Marks {
        ring: meshes.add(Torus::new(0.88, 1.0).mesh().major_resolution(64)),
        ball: meshes.add(Sphere::new(1.0).mesh().uv(24, 16)),
        rod: meshes.add(Cylinder::new(1.0, 1.0)),
        can: ink(theme::CLASS_OWNER, 0.9),
        aimed: ink(theme::PRINT_RED, 1.0),
        ours: ink(theme::PRINT_RED, 0.8),
        theirs: ink(theme::PRINT, 0.8),
        state: ink(theme::CLASS_LABOUR_RESERVE, 0.8),
    });
}

/// A mark round a place a card can go to.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
struct TargetMark(Target);

/// A ring that spreads round what an event touched.
#[derive(Component, Clone, Copy, Debug)]
struct Spreading {
    group: usize,
    gone: f32,
}

fn mark(root: Entity, at: Transform) -> impl Bundle {
    (
        DeclaredSurface::new(SurfaceId::CardTable),
        at,
        RenderLayers::layer(CLASSES_LAYER),
        ChildOf(root),
    )
}

/// Rings every place the held card can go to.
fn ring_the_targets(
    mut commands: Commands,
    table: Res<Table>,
    marks: Res<Marks>,
    roots: Query<Entity, With<WellsRoot>>,
    old: Query<Entity, With<TargetMark>>,
    mut ringed: Local<Vec<Target>>,
) {
    let targets = table.targets();
    let Ok(root) = roots.single() else {
        return;
    };
    if *ringed == targets {
        return;
    }
    for entity in &old {
        commands.entity(entity).despawn();
    }
    for target in &targets {
        let mesh = match target {
            Target::Nowhere => continue,
            Target::Group(_) => &marks.ring,
            Target::Tie(_) => &marks.rod,
        };
        commands.spawn((
            mark(root, Transform::from_scale(Vec3::ZERO)),
            TargetMark(*target),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(marks.can.clone()),
        ));
        if let Target::Tie(_) = target {
            commands.spawn((
                mark(root, Transform::from_scale(Vec3::ZERO)),
                TargetMark(*target),
                Knot,
                Mesh3d(marks.ball.clone()),
                MeshMaterial3d(marks.can.clone()),
            ));
        }
    }
    *ringed = targets;
}

/// The ball in the middle of a tie that a card can go to.
#[derive(Component)]
struct Knot;

/// Keeps every mark on its target. The one that is aimed at is red, and it beats.
fn hold_the_marks(
    time: Res<Time>,
    table: Res<Table>,
    model: Res<StandingModel>,
    glide: Res<Glide>,
    marks: Res<Marks>,
    mut found: Query<(
        &TargetMark,
        &mut Transform,
        &mut MeshMaterial3d<StandardMaterial>,
        Has<Knot>,
    )>,
) {
    let Some(standing) = model.standing() else {
        return;
    };
    let beat = 1.0 + 0.06 * (time.elapsed_secs() * TAU * 1.4).sin();
    for (mark, mut transform, mut ink, knot) in &mut found {
        let aimed = table.aim == Some(mark.0);
        let next = if aimed { &marks.aimed } else { &marks.can };
        if ink.0 != *next {
            ink.0 = next.clone();
        }
        let beat = if aimed { beat } else { 1.0 };
        let place = match mark.0 {
            Target::Nowhere => None,
            Target::Group(group) => ring_at(standing, &glide, group_index(group), 1.55 * beat),
            Target::Tie(between) => {
                let (first, second) = between.ends();
                glide
                    .at(group_index(first))
                    .zip(glide.at(group_index(second)))
                    .and_then(|(first, second)| {
                        let middle = ties::over(glide.depths, first, second, 0.5);
                        if knot {
                            Some(
                                Transform::from_translation(middle)
                                    .with_scale(Vec3::splat(0.17 * beat)),
                            )
                        } else {
                            // Clear of both balls, so the line reads as a line between them.
                            let along = (second - first) * 0.275;
                            scene::rod_transform(
                                middle - along,
                                middle + along,
                                if aimed { 0.085 } else { 0.06 },
                            )
                        }
                    })
            }
        };
        if let Some(place) = place {
            *transform = place;
        }
    }
}

/// A ring that lies level round a group, `times` the size of its ball.
fn ring_at(standing: &Standing, glide: &Glide, group: usize, times: f32) -> Option<Transform> {
    let radius = standing.balls.get(group)?.radius;
    Some(Transform::from_translation(glide.at(group)?).with_scale(Vec3::splat(radius * times)))
}

/// Spreads a ring round each group that the event on show touched, in the ink of who did it.
fn ring_what_happened(
    mut commands: Commands,
    time: Res<Time>,
    (table, marks): (Res<Table>, Res<Marks>),
    (model, glide): (Res<StandingModel>, Res<Glide>),
    roots: Query<Entity, With<WellsRoot>>,
    mut spreading: Query<(Entity, &mut Spreading, &mut Transform)>,
    mut seen: Local<u64>,
) {
    let (Ok(root), Some(standing)) = (roots.single(), model.standing()) else {
        return;
    };
    for (entity, mut ring, mut transform) in &mut spreading {
        ring.gone += time.delta_secs();
        let share = ring.gone / RING;
        match ring_at(standing, &glide, ring.group, 1.2 + share * 2.2) {
            Some(at) if share < 1.0 => *transform = at,
            _ => commands.entity(entity).despawn(),
        }
    }
    if *seen == table.laid {
        return;
    }
    *seen = table.laid;
    let Some(event) = table.fresh() else {
        return;
    };
    let ink = match event.mover {
        Mover::Us => &marks.ours,
        Mover::Fash => &marks.theirs,
        Mover::Order | Mover::Turn => &marks.state,
    };
    for group in &event.groups {
        commands.spawn((
            mark(root, Transform::from_scale(Vec3::ZERO)),
            Spreading {
                group: group_index(*group),
                gone: 0.0,
            },
            Mesh3d(marks.ring.clone()),
            MeshMaterial3d(ink.clone()),
        ));
    }
}

/// The slip over a group: its name, who pulls on it, and what stands there.
#[derive(Component, Clone, Copy, Debug)]
struct Slip(Group);

/// What the slips were written with.
fn write_the_slips(
    mut commands: Commands,
    table: Res<Table>,
    (theme, fonts): (Res<Theme>, Res<InterfaceFonts>),
    slips: Query<(Entity, &Slip)>,
    mut written: Local<Option<babylon_card_table::Board>>,
) {
    if slips.is_empty() {
        for group in Group::ALL {
            let mut node = lay_out::headed(lay_out::file(0.0), 0.0);
            node.align_items = AlignItems::Center;
            commands.spawn((
                Slip(group),
                KitSurface(SurfaceId::CardTable),
                node,
                Visibility::Hidden,
                Pickable::IGNORE,
                ZIndex(1),
            ));
        }
        *written = None;
        return;
    }
    if written.as_ref() == Some(&table.board) {
        return;
    }
    *written = Some(table.board.clone());
    for (entity, slip) in &slips {
        commands.entity(entity).despawn_related::<Children>();
        let pull = table.board.pull(slip.0);
        let stand = table.board.stand(slip.0);
        commands.entity(entity).with_children(|on| {
            on.spawn((
                lay_out::rank(0.0),
                BackgroundColor(theme.color(ColorToken::Paper)),
                ThemedBackground(ColorToken::Paper),
                Pickable::IGNORE,
            ))
            .with_children(|row| {
                let mut cell = lay_out::rank(0.0);
                cell.padding = UiRect::horizontal(px(6.0));
                row.spawn((cell, Pickable::IGNORE)).with_child((
                    text::text(
                        &theme,
                        &fonts,
                        TypeStyle::BodySmStrong,
                        ColorToken::Print,
                        slip.0.name(),
                    ),
                    Pickable::IGNORE,
                ));
                for ((count, side), (ground, ink)) in [
                    (pull.us(), Stand::Us),
                    (pull.order(), Stand::Order),
                    (pull.fash(), Stand::Fash),
                ]
                .into_iter()
                .zip(SIDES)
                {
                    let mut cell = lay_out::centred(lay_out::rank(0.0));
                    // The side a group stands with is the tall one.
                    let tall = stand == side;
                    cell.padding = UiRect::axes(px(6.0), px(if tall { 4.0 } else { 0.0 }));
                    row.spawn((
                        cell,
                        BackgroundColor(theme.color(ground)),
                        ThemedBackground(ground),
                        Pickable::IGNORE,
                    ))
                    .with_child((
                        text::text(
                            &theme,
                            &fonts,
                            TypeStyle::BodySmStrong,
                            ink,
                            &count.to_string(),
                        ),
                        Pickable::IGNORE,
                    ));
                }
            });
            let words = holds(&table, slip.0);
            if !words.is_empty() {
                let mut node = lay_out::rank(0.0);
                node.padding = UiRect::horizontal(px(4.0));
                on.spawn((
                    node,
                    BackgroundColor(theme.color(ColorToken::Paper)),
                    ThemedBackground(ColorToken::Paper),
                    Pickable::IGNORE,
                ))
                .with_child((
                    text::text(
                        &theme,
                        &fonts,
                        TypeStyle::Caption,
                        ColorToken::PrintRed,
                        &words,
                    ),
                    Pickable::IGNORE,
                ));
            }
        });
    }
}

/// What stands at a group, in a few words.
fn holds(table: &Table, group: Group) -> String {
    let state = table.board.at(group);
    let many = |count: u8, one: &str, more: &str| match count {
        0 => None,
        1 => Some(format!("1 {one}")),
        _ => Some(format!("{count} {more}")),
    };
    let facing = match state.facing {
        Facing::Us => Some("facing you".to_owned()),
        Facing::Fash => Some("facing them".to_owned()),
        Facing::Order => None,
    };
    [
        many(state.members, "member", "members"),
        many(state.programs, "program", "programs"),
        state.bail.then(|| "bail".to_owned()),
        facing,
        table
            .game
            .hall(group)
            .then(|| "they hold the hall".to_owned()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ")
}

/// The gap between a ball and its slip, in logical pixels.
const GAP: f32 = 3.0;
/// What a slip pays for leaving its side, so that it does not flicker between two.
const STAY: f32 = 260.0;

/// The room two boxes share.
fn shared(first: Rect, second: Rect) -> f32 {
    let both = first.intersect(second);
    if both.is_empty() {
        0.0
    } else {
        both.width() * both.height()
    }
}

/// The boxes a slip of `size` can take beside a ball: over it, under it, and at each side.
fn beside(ball: Rect, size: Vec2) -> [Rect; 6] {
    let middle = ball.center();
    let half = size * 0.5;
    let (over, under) = (ball.min.y - half.y - GAP, ball.max.y + half.y + GAP);
    let (left, right) = (ball.min.x - half.x - GAP, ball.max.x + half.x + GAP);
    [
        Vec2::new(middle.x, over),
        Vec2::new(middle.x, under),
        Vec2::new(right, middle.y),
        Vec2::new(left, middle.y),
        Vec2::new(right, over),
        Vec2::new(left, over),
    ]
    .map(|at| Rect::from_center_size(at, size))
}

type Slips<'w, 's> = Query<
    'w,
    's,
    (
        &'static Slip,
        &'static ComputedNode,
        &'static mut Node,
        &'static mut Visibility,
    ),
    Without<Sign>,
>;

/// Keeps each slip beside its ball, where it covers the least: no ball, no sign, no other slip.
fn hold_the_slips(
    sight: Sight,
    model: Res<StandingModel>,
    signs: Query<(&Node, &ComputedNode), With<Sign>>,
    mut slips: Slips,
    mut sides: Local<[usize; 6]>,
) {
    let (Some(standing), Some(room)) = (model.standing(), sight.room()) else {
        return;
    };
    let up = sight
        .cameras
        .single()
        .map_or(Vec3::Y, |(_, transform)| *transform.up());
    let balls: Vec<Option<Rect>> = standing
        .balls
        .iter()
        .enumerate()
        .map(|(group, ball)| {
            let at = sight.glide.at(group)?;
            let middle = sight.of(at)?;
            let radius = middle.distance(sight.of(at + up * ball.radius)?);
            Some(Rect::from_center_size(middle, Vec2::splat(radius * 2.0)))
        })
        .collect();
    let mut taken: Vec<Rect> = signs
        .iter()
        .filter_map(|(node, computed)| {
            let (Val::Px(left), Val::Px(top)) = (node.left, node.top) else {
                return None;
            };
            let corner = Vec2::new(left, top);
            let size = computed.size() * computed.inverse_scale_factor();
            Some(Rect::from_corners(corner, corner + size))
        })
        .collect();
    // The board writes its own key in the upper corner.
    let key = room.min + KEY_AT;
    taken.push(Rect::from_corners(key, key + KEY_SIZE));
    let mut found: Vec<_> = slips.iter_mut().collect();
    found.sort_by_key(|(slip, ..)| group_index(slip.0));
    for (slip, computed, node, shown) in &mut found {
        let group = group_index(slip.0);
        let size = computed.size() * computed.inverse_scale_factor();
        let Some(ball) = balls[group].filter(|_| size.min_element() > 0.0) else {
            shown.set_if_neq(Visibility::Hidden);
            continue;
        };
        let boxes = beside(ball, size);
        let cost = |side: usize| {
            let at = boxes[side];
            let covers: f32 = taken.iter().map(|other| shared(at, *other)).sum();
            let hides: f32 = balls.iter().flatten().map(|other| shared(at, *other)).sum();
            let outside = size.x * size.y - shared(at, room);
            let moves = if side == sides[group] { 0.0 } else { STAY };
            covers * 2.0 + hides + outside * 4.0 + moves
        };
        let best = (0..boxes.len())
            .min_by(|a, b| cost(*a).total_cmp(&cost(*b)))
            .unwrap_or(0);
        sides[group] = best;
        let at = boxes[best];
        taken.push(at);
        let next = (px(at.min.x), px(at.min.y));
        if (node.left, node.top) != next {
            (node.left, node.top) = next;
        }
        shown.set_if_neq(Visibility::Inherited);
    }
}

/// Where the board writes its name and its key, from the upper left corner of its room.
const KEY_AT: Vec2 = Vec2::new(24.0, 30.0);
const KEY_SIZE: Vec2 = Vec2::new(210.0, 150.0);

/// The pose the table is seen from: higher than the plate's own, so that a tie behind a ball
/// shows, and nearer, since the plate lies flat.
const EYE: (f32, f32, f32) = (scene::HOME_YAW, 1.04, 0.77);
/// How far it looks from the middle of the plate, toward the player.
const LOOKS_AT: f32 = 0.7;

/// Takes that pose when the room for the board changes. After that the camera is the player's.
fn take_the_eye(
    positions: Res<LayoutPositions>,
    mut orbit: ResMut<ClassesOrbit>,
    mut fitted: Local<f32>,
) {
    if fitted.to_bits() == orbit.fitted().to_bits() {
        return;
    }
    *fitted = orbit.fitted();
    let at = Vec2::from_angle(FRONT) * LOOKS_AT;
    let at = wells::plate_transform(&positions).transform_point(Vec3::new(at.x, 0.0, at.y));
    orbit.hold(at, EYE.0, EYE.1, EYE.2);
}

/// The line from the held card to what it points at.
#[derive(Component)]
struct AimLine;

/// How thick the line is, and how far under a card's head it starts, in logical pixels.
const LINE: f32 = 5.0;
const HEAD: f32 = 14.0;

/// Draws the line from the held card to the target, or to the pointer over the board.
fn draw_the_line(
    mut commands: Commands,
    table: Res<Table>,
    sight: Sight,
    theme: Res<Theme>,
    hand: Query<(&HandCard, &ComputedNode, &UiGlobalTransform)>,
    mut lines: Query<
        (
            &mut Node,
            &mut UiTransform,
            &mut Visibility,
            &mut BackgroundColor,
        ),
        With<AimLine>,
    >,
) {
    let Ok((mut node, mut turn, mut shown, mut ink)) = lines.single_mut() else {
        commands.spawn((
            AimLine,
            lay_out::high(lay_out::headed(Node::default(), 0.0), LINE),
            UiTransform::IDENTITY,
            BackgroundColor(theme.color(ColorToken::PrintRed)),
            Visibility::Hidden,
            Pickable::IGNORE,
        ));
        return;
    };
    let from = table.held.and_then(|held| {
        let (_, computed, at) = hand.iter().find(|(card, ..)| card.is(held.number))?;
        let scale = computed.inverse_scale_factor();
        Some(at.translation * scale - Vec2::Y * (computed.size().y * scale * 0.5 - HEAD))
    });
    let aimed = table.aim.and_then(|aim| sight.of(sight.place(aim)?));
    let Some((from, to)) = from.zip(aimed.or_else(|| sight.pointer())) else {
        shown.set_if_neq(Visibility::Hidden);
        return;
    };
    let along = to - from;
    let middle = from.midpoint(to);
    let next = (
        px(middle.x - along.length() * 0.5),
        px(middle.y - LINE * 0.5),
        px(along.length()),
    );
    if (node.left, node.top, node.width) != next {
        (node.left, node.top, node.width) = next;
    }
    turn.set_if_neq(UiTransform::from_rotation(Rot2::radians(along.to_angle())));
    let token = if aimed.is_some() {
        ColorToken::PrintRed
    } else {
        ColorToken::PrintMuted
    };
    ink.set_if_neq(BackgroundColor(theme.color(token)));
    shown.set_if_neq(Visibility::Inherited);
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Glide>()
        .add_systems(Update, take_the_eye.after(ScenePose))
        .add_systems(Startup, setup)
        .add_systems(Update, (point, look).in_set(TableSet::Ask))
        .add_systems(
            Update,
            (ring_the_targets, write_the_slips).in_set(TableSet::Lay),
        )
        .add_systems(
            PostUpdate,
            (
                set_out,
                (
                    move_the_parts,
                    ties::lay_the_ties,
                    hold_the_marks,
                    ring_what_happened,
                    hold_the_slips,
                    draw_the_line,
                ),
            )
                .chain()
                .before(TransformSystems::Propagate)
                .before(UiSystems::Layout),
        );
}
