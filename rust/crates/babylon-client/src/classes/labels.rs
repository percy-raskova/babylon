//! The words over the scene of the class hypergraph: a label at each node, or the reason
//! no graph shows.
//!
//! The overlay is a kit surface. It is spawned with this side of the plate and leaves with it
//! (UI-04). It covers the part of the window the scene is drawn to. While a graph shows, it
//! holds one kit text for each node, placed where the camera sees the node: the name of the
//! class, the workforce group or the owner, over its measured amount, and under a class the
//! hours it worked and the hours it commanded through wages. While no graph shows, it holds
//! one kit missing-state frame with the words of [`scene::words`], and no number (UI-07).
//!
//! One more kit text, in the lower left corner of the overlay, holds the scene's note
//! ([`SceneNote`]): the way to what the arrows show, what the known-only view's public reading
//! withholds, and the classes no household stands in, which have no node and no label.
//!
//! The labels wait until the renderer has drawn the parts of the scene for the first time
//! ([`PartsDrawn`]). Then a label shows only where it covers no label placed before it:
//! the classes come first, then the larger node before the smaller ([`uncluttered`]). The
//! label of the node nearest to the pointer always shows. The names of the workforce groups and the
//! owners stand at the sides of the plate, each with a ruled line to its node ([`callouts`]).
//!
//! A label takes the pointer and anchors the tooltip of its node ([`super::tooltip`]). The
//! camera of the scene reads the mouse itself, so a label does not stop a turn or a pan.
//!
//! Two nodes of the overlay are hand-built, because the kit has no part that places a child
//! at a point: the root, and the absolute box ([`pinned`]) of a label or of the line of the
//! empty classes.

use babylon_interface::kit::key::{self, KeyKind};
use babylon_interface::kit::{card_table, missing_state, TooltipAnchor};
use babylon_interface::theme::{
    text, ColorToken, InterfaceFonts, Theme, ThemedBackground, TypeStyle, SPACE_4, SPACE_8,
};
use std::cmp::Reverse;
use std::collections::BTreeMap;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::state::state_scoped::DespawnOnExit;
use bevy::ui::UiTransform;
use bevy::ui_widgets::Activate;
use bevy::window::PrimaryWindow;

use super::callouts::{self, Leader, Name};
use super::drawn::{self, PartsDrawn};
use super::mapping::{ClassScene, FlowEnd, FlowMedium, SceneNode};
use super::plugin::ClassesCommand;
use super::scene::{self, ClassSceneModel, ClassesCamera};
use super::survival;
use super::tooltip::Tip;
use super::visuals;
use crate::class_graph::read::ClassGraphReading;
use crate::class_layout::{LayoutPositions, NodeKind};
use crate::decision_surface::SurfaceId;
use crate::kit_surface::KitSurface;
use crate::navigation::ClassesPlate;
use crate::observer_io::ObserverSet;
use crate::observer_ui::ObserverViewport;

/// The name of the plate.
const PLATE_TITLE: &str = "The body of Wayne County";
/// The words of the key that turns the plate to its next side.
const TURN_LABEL: &str = "Where they stand [G]";
/// The line over the words that stand in place of the graph.
pub(super) const MISSING_KIND: &str = "The classes of Wayne County";
/// The gap between the foot of a node and the top of its label, in window pixels.
const LABEL_DROP: f32 = 3.0;
/// How near the pointer must be to the centre of a node to pin its label, in window pixels.
const HOVER_REACH: f32 = 48.0;
/// The gap between the pinned label and the edge of the scene it stands against, in window
/// pixels.
const TOOLTIP_MARGIN: f32 = 16.0;

/// How far the words at the corners of the plate stand in from its edge, clear of its printed frame.
pub(super) const PLATE_MARGIN: f32 = 32.0;

/// The paper either side of the words of a label.
const SLIP_PADDING: f32 = 5.0;

/// The width of the ink in the key of the plate, and its height for a flow and for a tendril.
pub(super) const KEY_WIDTH: f32 = 26.0;
pub(super) const KEY_HEIGHT: f32 = 6.0;
pub(super) const KEY_THREAD: f32 = 2.0;

/// What the name of a workplace in the county ends in.
const HERE: &str = " · in county";

/// The key that turns the plate over.
#[derive(Component)]
pub(crate) struct TurnKey;

/// The root of the overlay.
#[derive(Component)]
pub(crate) struct ClassesOverlay;

/// What the overlay holds now.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
    /// The overlay was spawned and is not filled yet.
    Nothing,
    /// These words stand in place of the graph.
    Words(String),
    /// The labels of the scene of this revision.
    Labels(u64),
}

/// A child of the overlay that leaves when the overlay shows something else.
#[derive(Component)]
struct OverlayPart;

/// The label of one node.
#[derive(Component, Debug, PartialEq, Eq)]
pub(crate) struct NodeLabel {
    /// The id of the node in the scene and in the layout.
    pub(crate) node: String,
    kind: NodeKind,
    /// The size weight of the node. A larger node keeps its label before a smaller one.
    size: u64,
    /// The words the label shows at a glance: the node's name.
    pub(crate) glance: String,
    /// The words the label shows while the pointer pins it: [`label_text`].
    pub(crate) full: String,
}

/// The label the pointer pins: the id of its node and the rectangle it stands in, in the pixels
/// of the overlay. `None` while no label is pinned. The survival panel hangs from it.
#[derive(Resource, Debug, Default, PartialEq)]
pub(crate) struct PinnedLabel(pub(crate) Option<(String, Rect)>);

/// The note of the scene: the way to what its arrows show, what its reading withholds, and the
/// classes no household stands in this period.
#[derive(Component)]
pub(crate) struct SceneNote;

/// The box of a kit text that the overlay places in its own rectangle, this far from its
/// left and its lower edge. A label takes `Val::Auto` for both, and follows its node.
pub(crate) fn pinned(left: Val, bottom: Val) -> impl Bundle {
    Node {
        padding: UiRect::axes(px(SLIP_PADDING), Val::ZERO),
        position_type: PositionType::Absolute,
        left,
        bottom,
        ..default()
    }
}

/// The surface over a scene that holds its words, and leaves with the state it is shown in.
pub(crate) fn overlay(surface: SurfaceId, state: impl States) -> impl Bundle {
    (
        KitSurface(surface),
        DespawnOnExit(state),
        Pickable::IGNORE,
        Node {
            position_type: PositionType::Absolute,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            overflow: Overflow::clip(),
            ..default()
        },
    )
}

fn open(mut commands: Commands) {
    commands.spawn((
        ClassesOverlay,
        Shown::Nothing,
        overlay(SurfaceId::ClassHypergraph, ClassesPlate::Economy),
    ));
}

impl NodeLabel {
    /// The words the label shows: its figures while the pointer pins it, its name otherwise.
    pub(crate) fn words(&self, pinned: Option<&str>) -> &str {
        if pinned == Some(self.node.as_str()) {
            &self.full
        } else {
            &self.glance
        }
    }
}

/// The words of a node's label at a glance: its name alone, so the labels of a crowded scene
/// stand clear of one another. A workplace in the county is where it is expected, so only one
/// outside it says where it stands. The figures and the whole name show while the pointer pins the
/// label.
pub(crate) fn glance_text(node: &SceneNode) -> String {
    let name = node.name.as_str();
    name.strip_suffix(HERE).unwrap_or(name).to_owned()
}

/// The lines of a node's pinned label: its name, its measured amount, and a class's hours.
pub(crate) fn label_text(node: &SceneNode) -> String {
    match &node.hours {
        Some(hours) => format!("{}\n{}\n{hours}", node.name, node.measure),
        None => format!("{}\n{}", node.name, node.measure),
    }
}

fn spawn_label(
    commands: &mut Commands,
    root: Entity,
    node: &SceneNode,
    theme: Theme,
    fonts: &InterfaceFonts,
) {
    let (style, token) = match node.kind {
        NodeKind::Class => (TypeStyle::Nameplate, ColorToken::Print),
        NodeKind::WorkforceGroup | NodeKind::Owner | NodeKind::OtherOwners => {
            (TypeStyle::Caption, ColorToken::Print)
        }
    };
    commands.spawn((
        OverlayPart,
        NodeLabel {
            node: node.id.clone(),
            kind: node.kind,
            size: node.size,
            glance: text::displayed(style, &glance_text(node)),
            full: label_text(node).replacen(&node.name, &text::displayed(style, &node.name), 1),
        },
        text::text(&theme, fonts, style, token, &glance_text(node)),
        TextLayout::justify(Justify::Center),
        // A slip of the plate's own paper, so no line of the graph runs through the words.
        BackgroundColor(theme.color(ColorToken::Paper)),
        ThemedBackground(ColorToken::Paper),
        pinned(Val::Auto, Val::Auto),
        Visibility::Hidden,
        TooltipAnchor(Tip::Node(node.id.clone()).key()),
        ChildOf(root),
    ));
}

/// Prints the name of the plate at its upper left, and under it the ink of each flow the plate shows.
fn spawn_title(
    commands: &mut Commands,
    root: Entity,
    scene: &ClassScene,
    theme: Theme,
    fonts: &InterfaceFonts,
) {
    let carries = |medium| {
        scene
            .flows
            .iter()
            .any(|flow| flow.from != FlowEnd::Periphery && flow.medium() == medium)
    };
    let reaches_in = scene
        .flows
        .iter()
        .any(|flow| flow.from == FlowEnd::Periphery && flow.medium() == FlowMedium::Hours);
    let keys = [
        (
            carries(FlowMedium::Hours),
            FlowMedium::Hours,
            KEY_HEIGHT,
            "Hours of work",
        ),
        (
            carries(FlowMedium::Money),
            FlowMedium::Money,
            KEY_HEIGHT,
            "Money",
        ),
        (
            reaches_in,
            FlowMedium::Hours,
            KEY_THREAD,
            "Hours drawn in from the periphery",
        ),
    ]
    .into_iter()
    .filter_map(|(shown, ink, height, words)| shown.then_some((ink, height, words)));
    commands
        .spawn((
            OverlayPart,
            card_table::headed(card_table::file(SPACE_4), PLATE_MARGIN),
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
            for (ink, height, words) in keys {
                lines
                    .spawn((card_table::rank(SPACE_8), Pickable::IGNORE))
                    .with_children(|line| {
                        line.spawn((
                            card_table::high(card_table::wide(Node::default(), KEY_WIDTH), height),
                            BackgroundColor(visuals::medium_colour(ink)),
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

/// Spawns the note of the scene in the lower left corner of the overlay. It stands in the corner as a
/// file of its own lines, and the first opens the box that says how to read the arrows.
fn spawn_note(
    commands: &mut Commands,
    root: Entity,
    scene: &ClassScene,
    theme: Theme,
    fonts: &InterfaceFonts,
) {
    let arrows = scene.flows_note().is_some();
    let note = scene.note();
    if !arrows && note.is_none() {
        return;
    }
    commands
        .spawn((
            OverlayPart,
            SceneNote,
            card_table::cornered(
                Node {
                    padding: UiRect::axes(px(SLIP_PADDING), Val::ZERO),
                    ..card_table::file(SPACE_4)
                },
                PLATE_MARGIN,
            ),
            // The camera draws above the note, so the plate's paper isn't behind it. It brings a slip of its own.
            BackgroundColor(theme.color(ColorToken::Paper)),
            ThemedBackground(ColorToken::Paper),
            Pickable::IGNORE,
            ChildOf(root),
        ))
        .with_children(|lines| {
            if arrows {
                lines.spawn((
                    text::text(
                        &theme,
                        fonts,
                        TypeStyle::BodySmStrong,
                        ColorToken::PrintRed,
                        "What the arrows show",
                    ),
                    TooltipAnchor(Tip::Arrows.key()),
                ));
            }
            if let Some(note) = note {
                lines.spawn((
                    text::text(
                        &theme,
                        fonts,
                        TypeStyle::Caption,
                        ColorToken::PrintMuted,
                        &note,
                    ),
                    Pickable::IGNORE,
                ));
            }
        });
}

/// The words that stand in place of what the plate would show, on a dark plate of their own: the
/// sheet behind them is as pale as they are.
pub(super) fn stand_in(
    commands: &mut Commands,
    root: Entity,
    theme: Theme,
    fonts: &InterfaceFonts,
    (kind, words): (&str, &str),
) -> Entity {
    let frame = missing_state::missing_state(commands, &theme, fonts, kind, words);
    commands
        .entity(frame)
        .insert((
            Pickable::IGNORE,
            BackgroundColor(theme.color(ColorToken::Plate)),
            ThemedBackground(ColorToken::Plate),
            ChildOf(root),
        ))
        .id()
}

/// Spawns the key in the upper right corner that turns the plate over. It says what the other
/// side shows, and the workspace's own shortcut.
pub(super) fn spawn_turn_key(
    commands: &mut Commands,
    root: Entity,
    theme: Theme,
    fonts: &InterfaceFonts,
    words: &str,
) -> Entity {
    let corner = commands
        .spawn((
            card_table::pinned(card_table::rank(SPACE_8), PLATE_MARGIN),
            Pickable::IGNORE,
            ChildOf(root),
        ))
        .id();
    let turn = key::key(commands, &theme, fonts, KeyKind::Plain, words);
    commands
        .entity(turn)
        .insert((TurnKey, ChildOf(corner)))
        .observe(
            |_: On<Activate>, mut commands: MessageWriter<ClassesCommand>| {
                commands.write(ClassesCommand::Turn);
            },
        );
    corner
}

/// What the overlay shows, and the kit's look to show it in.
#[derive(SystemParam)]
struct Content<'w> {
    reading: Res<'w, ClassGraphReading>,
    model: Res<'w, ClassSceneModel>,
    theme: Res<'w, Theme>,
    fonts: Res<'w, InterfaceFonts>,
}

impl Content<'_> {
    fn wanted(&self) -> Shown {
        scene::words(&self.reading, &self.model)
            .map_or_else(|| Shown::Labels(self.model.revision()), Shown::Words)
    }
}

/// Fills the overlay with the labels of the scene, or with the words that stand in its place.
fn fill(
    mut commands: Commands,
    content: Content,
    mut overlays: Query<(Entity, &mut Shown), With<ClassesOverlay>>,
    parts: Query<Entity, With<OverlayPart>>,
) {
    let Ok((root, mut shown)) = overlays.single_mut() else {
        return;
    };
    let wanted = content.wanted();
    if *shown == wanted {
        return;
    }
    for part in &parts {
        commands.entity(part).despawn();
    }
    let (theme, fonts) = (*content.theme, &*content.fonts);
    let turn = spawn_turn_key(&mut commands, root, theme, fonts, TURN_LABEL);
    commands.entity(turn).insert(OverlayPart);
    match &wanted {
        Shown::Nothing => {}
        Shown::Words(words) => {
            let frame = stand_in(&mut commands, root, theme, fonts, (MISSING_KIND, words));
            commands.entity(frame).insert(OverlayPart);
        }
        Shown::Labels(_) => {
            let scene = content.model.scene();
            for node in scene.into_iter().flat_map(|scene| &scene.nodes) {
                if node.kind != NodeKind::Class {
                    commands.spawn((
                        OverlayPart,
                        callouts::leader(theme, &node.id, ColorToken::Print),
                        ChildOf(root),
                    ));
                }
                spawn_label(&mut commands, root, node, theme, fonts);
            }
            if let Some(scene) = scene {
                spawn_title(&mut commands, root, scene, theme, fonts);
                spawn_note(&mut commands, root, scene, theme, fonts);
            }
        }
    }
    *shown = wanted;
}

/// The top-left corner of a label of `size` for a node the camera sees at `anchor`, measured
/// from the corner of the scene's rectangle. All three are in window pixels.
///
/// The label hangs under the node, whose radius on screen is `reach`. A label whose node stands near an edge of the
/// rectangle moves inside it, so the overlay never cuts a label off.
pub(crate) fn label_corner(anchor: Vec2, size: Vec2, reach: f32, bounds: Rect) -> Vec2 {
    let top = anchor.y + reach + LABEL_DROP;
    let corner = Vec2::new(anchor.x - size.x * 0.5, top) - bounds.min;
    let room = (bounds.size() - size).max(Vec2::ZERO);
    corner.clamp(Vec2::ZERO, room)
}

pub(crate) fn set_box(node: &mut Mut<Node>, corner: Vec2, size: Option<Vec2>) {
    let (left, top) = (px(corner.x), px(corner.y));
    if node.left != left || node.top != top {
        node.left = left;
        node.top = top;
    }
    if let Some(size) = size {
        let (width, height) = (px(size.x), px(size.y));
        if node.width != width || node.height != height {
            node.width = width;
            node.height = height;
        }
    }
}

/// The label of a node the camera sees, in the pixels of the overlay.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LabelBox<'a> {
    /// The id of the node.
    pub(crate) id: &'a str,
    pub(crate) kind: NodeKind,
    /// The size weight of the node.
    pub(crate) size: u64,
    /// Where the camera sees the centre of the node.
    pub(crate) anchor: Vec2,
    /// The rectangle the label covers.
    pub(crate) rect: Rect,
}

/// Which labels show, one answer for each label in the order given.
///
/// The labels are placed one by one: the pinned label, then the classes, then the larger
/// node before the smaller, then by id. A label that would cover one placed before it is
/// left out. Two labels that only touch both show. The answer does not depend on the order
/// of `labels`.
pub(crate) fn uncluttered(labels: &[LabelBox], pinned: Option<usize>) -> Vec<bool> {
    let mut order: Vec<usize> = (0..labels.len()).collect();
    order.sort_by_key(|&index| {
        let label = &labels[index];
        (
            Some(index) != pinned,
            label.kind != NodeKind::Class,
            Reverse(label.size),
            label.id,
        )
    });
    let mut kept = vec![false; labels.len()];
    let mut placed: Vec<Rect> = Vec::with_capacity(labels.len());
    for index in order {
        let rect = labels[index].rect;
        if placed.iter().all(|other| other.intersect(rect).is_empty()) {
            kept[index] = true;
            placed.push(rect);
        }
    }
    kept
}

/// The top-left corner of the pinned label of `size`, while the pointer is at `pointer`, in a
/// scene of `bounds` (all in the pixels of the overlay).
///
/// The pinned label stands against the far side of the scene from the pointer, level with it
/// and held inside the scene, so it never covers the node it names or what lies around it.
pub(crate) fn tooltip_corner(pointer: Vec2, size: Vec2, bounds: Vec2) -> Vec2 {
    let left = if pointer.x < bounds.x * 0.5 {
        bounds.x - size.x - TOOLTIP_MARGIN
    } else {
        TOOLTIP_MARGIN
    };
    let room = (bounds - size).max(Vec2::ZERO);
    Vec2::new(left, pointer.y - size.y * 0.5).clamp(Vec2::ZERO, room)
}

/// Sets the names of the middle of the plate out at its sides, clear of the names of the classes.
/// A node outside the scene of `bounds` keeps its name beside it, out of view.
fn set_out(labels: &mut [LabelBox], bounds: Vec2) {
    let taken: Vec<Rect> = labels
        .iter()
        .filter(|label| label.kind == NodeKind::Class)
        .map(|label| label.rect)
        .collect();
    let (indices, names): (Vec<usize>, Vec<Name>) = labels
        .iter()
        .enumerate()
        .filter(|(_, label)| {
            label.kind != NodeKind::Class
                && Rect::from_corners(Vec2::ZERO, bounds).contains(label.anchor)
        })
        .map(|(index, label)| {
            let name = Name {
                anchor: label.anchor,
                size: label.rect.size(),
            };
            (index, name)
        })
        .unzip();
    for (index, rect) in indices
        .into_iter()
        .zip(callouts::columns(&names, &taken, bounds))
    {
        labels[index].rect = rect;
    }
}

/// The label of the node whose centre is nearest to the pointer, within [`HOVER_REACH`].
/// The id decides between two nodes at one distance.
pub(crate) fn nearest(labels: &[LabelBox], pointer: Vec2) -> Option<usize> {
    labels
        .iter()
        .enumerate()
        .map(|(index, label)| (label.anchor.distance_squared(pointer), label.id, index))
        .filter(|(distance, ..)| *distance <= HOVER_REACH * HOVER_REACH)
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(b.1)))
        .map(|(.., index)| index)
}

type LabelSizes<'w, 's> =
    Query<'w, 's, (Entity, &'static NodeLabel, &'static ComputedNode), Without<ClassesOverlay>>;
type LabelBoxes<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static NodeLabel,
        &'static mut Text,
        &'static mut Node,
        &'static mut Visibility,
    ),
    Without<ClassesOverlay>,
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
    (Without<ClassesOverlay>, Without<NodeLabel>),
>;

/// What the camera of the scene sees, and where the pointer is.
#[derive(SystemParam)]
struct View<'w, 's> {
    viewport: Res<'w, ObserverViewport>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    cameras: Query<'w, 's, (&'static Camera, &'static Transform), With<ClassesCamera>>,
    positions: Res<'w, LayoutPositions>,
}

impl View<'_, '_> {
    /// The rectangle of the scene in the window; `None` while the scene is not measured.
    fn bounds(&self) -> Option<Rect> {
        self.viewport
            .0
            .filter(|_| self.windows.single().is_ok() && self.cameras.single().is_ok())
    }

    /// The label of each node the camera sees, in id order, with its entity.
    fn labels<'a>(&self, sizes: &'a LabelSizes) -> Vec<(Entity, LabelBox<'a>)> {
        let seen = self
            .viewport
            .0
            .zip(self.windows.single().ok())
            .zip(self.cameras.single().ok());
        let Some(((bounds, window), (camera, transform))) = seen else {
            return Vec::new();
        };
        let up = transform.up();
        let transform = GlobalTransform::from(*transform);
        let mut labels: Vec<_> = sizes
            .iter()
            .filter_map(|(entity, label, computed)| {
                let size = computed.size() / window.scale_factor();
                let centre = *self.positions.nodes.get(&label.node)?;
                let anchor = camera.world_to_viewport(&transform, centre).ok()?;
                let radius = self
                    .positions
                    .radii
                    .get(&label.node)
                    .copied()
                    .unwrap_or(0.0);
                let edge = camera
                    .world_to_viewport(&transform, centre + up * radius)
                    .ok()?;
                let corner = label_corner(anchor, size, anchor.distance(edge), bounds);
                (size.min_element() > 0.0).then_some((
                    entity,
                    LabelBox {
                        id: &label.node,
                        kind: label.kind,
                        size: label.size,
                        anchor: anchor - bounds.min,
                        rect: Rect::from_corners(corner, corner + size),
                    },
                ))
            })
            .collect();
        labels.sort_by_key(|(_, label)| label.id);
        labels
    }

    /// The pointer in the pixels of the overlay; `None` while it is outside the scene.
    fn pointer(&self) -> Option<Vec2> {
        let bounds = self.viewport.0?;
        let pointer = self.windows.single().ok()?.cursor_position()?;
        bounds.contains(pointer).then(|| pointer - bounds.min)
    }
}

/// Keeps the overlay on the scene's rectangle, each class's label on its node, and each other
/// name at the side of the plate with a line to its node ([`callouts`]).
///
/// A label shows once the renderer has drawn the parts of the scene, and only where it
/// covers no label placed before it ([`uncluttered`]). A label shows its node's name; the label
/// of the node under the pointer always shows, with its figures ([`label_text`]), against the
/// far side of the scene ([`tooltip_corner`]).
fn place(
    view: View,
    (scale, drawn): (Option<Res<UiScale>>, Res<PartsDrawn>),
    mut overlays: Query<&mut Node, With<ClassesOverlay>>,
    sizes: LabelSizes,
    mut boxes: LabelBoxes,
    mut leaders: Leaders,
    mut pinned_label: ResMut<PinnedLabel>,
) {
    let Ok(mut overlay) = overlays.single_mut() else {
        return;
    };
    let scale = scale.map_or(1.0, |scale| scale.0);
    if let Some(bounds) = view.bounds() {
        set_box(
            &mut overlay,
            bounds.min / scale,
            Some(bounds.size() / scale),
        );
    }
    let mut corners = BTreeMap::new();
    let mut lines = BTreeMap::new();
    let mut pinned_now = None;
    if *drawn == PartsDrawn::Drawn {
        let (entities, mut labels): (Vec<_>, Vec<_>) = view.labels(&sizes).into_iter().unzip();
        if let Some(bounds) = view.bounds() {
            set_out(&mut labels, bounds.size());
        }
        let pointer = view.pointer();
        let pinned = pointer.and_then(|pointer| nearest(&labels, pointer));
        // The pinned label moves aside, off the node it names.
        if let (Some(index), Some(pointer), Some(bounds)) = (pinned, pointer, view.bounds()) {
            let size = labels[index].rect.size();
            let corner = tooltip_corner(pointer, size, bounds.size());
            labels[index].rect = Rect::from_corners(corner, corner + size);
        }
        pinned_now = pinned.map(|index| (labels[index].id.to_owned(), labels[index].rect));
        let kept = uncluttered(&labels, pinned);
        lines.extend(
            labels
                .iter()
                .zip(&kept)
                .filter(|(label, kept)| **kept && label.kind != NodeKind::Class)
                .map(|(label, _)| {
                    (
                        label.id.to_owned(),
                        callouts::ends(label.rect, label.anchor),
                    )
                }),
        );
        corners.extend(
            entities
                .into_iter()
                .zip(&labels)
                .zip(kept)
                .filter_map(|((entity, label), kept)| kept.then_some((entity, label.rect.min))),
        );
    }
    let pinned_id = pinned_now.as_ref().map(|(id, _)| id.clone());
    pinned_label.set_if_neq(PinnedLabel(pinned_now));
    for (leader, mut node, mut turn, mut shown) in &mut leaders {
        let line = lines.get(&leader.node);
        if let Some(&(from, to)) = line {
            callouts::rule(&mut node, &mut turn, from / scale, to / scale);
        }
        shown.set_if_neq(line.map_or(Visibility::Hidden, |_| Visibility::Inherited));
    }
    for (entity, label, mut words, mut node, mut shown) in &mut boxes {
        let wanted = label.words(pinned_id.as_deref());
        if words.0 != wanted {
            wanted.clone_into(&mut words.0);
        }
        match corners.get(&entity) {
            Some(corner) => {
                set_box(&mut node, *corner / scale, None);
                shown.set_if_neq(Visibility::Inherited);
            }
            None => {
                shown.set_if_neq(Visibility::Hidden);
            }
        }
    }
}

/// Registers the overlay and the systems that fill and place it.
pub(crate) fn install(app: &mut App) {
    app.init_resource::<PinnedLabel>()
        .add_systems(OnEnter(ClassesPlate::Economy), open)
        .add_systems(Update, fill.in_set(ObserverSet::Paint).after(scene::ScenePaint))
        // The camera takes its pose after the paint, and the labels follow the camera.
        // The labels also wait for the renderer's first frames of the parts.
        .add_systems(Update, place.after(scene::ScenePose).after(drawn::watch))
        // The survival panel hangs from the label the pointer pins.
        .add_systems(Update, survival::show.after(place));
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;

    use super::{
        glance_text, label_corner, label_text, nearest, tooltip_corner, uncluttered, LabelBox,
        NodeLabel, HOVER_REACH, LABEL_DROP, TOOLTIP_MARGIN,
    };
    use crate::class_layout::NodeKind;
    use crate::classes::mapping::{fixture, ClassScene};

    #[test]
    fn a_label_hangs_under_its_node_however_wide_the_node_is() {
        let bounds = Rect::new(100.0, 50.0, 900.0, 650.0);
        let anchor = Vec2::new(500.0, 350.0);
        let size = Vec2::new(120.0, 40.0);
        for reach in [0.0, 12.0, 60.0] {
            assert_eq!(
                label_corner(anchor, size, reach, bounds),
                Vec2::new(340.0, 300.0 + reach + LABEL_DROP),
                "the corner is measured from the corner of the scene"
            );
        }
    }

    #[test]
    fn a_label_near_an_edge_moves_inside_the_scene() {
        let bounds = Rect::new(100.0, 50.0, 500.0, 350.0);
        let size = Vec2::new(120.0, 30.0);
        // A small node by the right and the lower edge: its label hangs inside both.
        assert_eq!(
            label_corner(Vec2::new(490.0, 345.0), size, 8.0, bounds),
            Vec2::new(280.0, 270.0)
        );
        // A node above the upper edge, by the left one.
        assert_eq!(
            label_corner(Vec2::new(105.0, 20.0), size, 0.0, bounds),
            Vec2::ZERO
        );
        // A label wider than the scene keeps its left edge on the scene's.
        assert_eq!(
            label_corner(Vec2::new(300.0, 200.0), Vec2::new(500.0, 30.0), 0.0, bounds),
            Vec2::new(0.0, 150.0 + LABEL_DROP)
        );
    }

    fn boxed(id: &str, kind: NodeKind, size: u64, left: f32) -> LabelBox<'_> {
        LabelBox {
            id,
            kind,
            size,
            anchor: Vec2::new(left + 50.0, 10.0),
            rect: Rect::new(left, 0.0, left + 100.0, 20.0),
        }
    }

    #[test]
    fn a_label_gives_way_to_a_class_and_then_to_a_larger_node() {
        let labels = [
            boxed("owner:big", NodeKind::Owner, 900, 0.0),
            // Over the large owner, and a class: the class stays and the owner gives way.
            boxed("class:lumpen", NodeKind::Class, 1, 60.0),
            // Clear of every label.
            boxed("workforce:far", NodeKind::WorkforceGroup, 2, 400.0),
            // Two small nodes over each other: the larger stays.
            boxed("owner:small", NodeKind::Owner, 5, 700.0),
            boxed("workforce:large", NodeKind::WorkforceGroup, 50, 750.0),
            // Equal in kind and size: the id decides.
            boxed("owner:b", NodeKind::Owner, 7, 1000.0),
            boxed("owner:a", NodeKind::Owner, 7, 1050.0),
        ];
        assert_eq!(
            uncluttered(&labels, None),
            [false, true, true, false, true, false, true]
        );
        let mut reversed = labels.to_vec();
        reversed.reverse();
        let mut kept = uncluttered(&reversed, None);
        kept.reverse();
        assert_eq!(
            kept,
            uncluttered(&labels, None),
            "the order of the labels changes nothing"
        );
    }

    #[test]
    fn labels_that_only_touch_both_show_and_the_pinned_label_always_shows() {
        let touching = [
            boxed("class:a", NodeKind::Class, 9, 0.0),
            boxed("class:b", NodeKind::Class, 8, 100.0),
        ];
        assert_eq!(uncluttered(&touching, None), [true, true]);
        let labels = [
            boxed("class:proletariat", NodeKind::Class, 900, 0.0),
            boxed("owner:small", NodeKind::Owner, 1, 50.0),
            boxed("owner:other", NodeKind::Owner, 5, 90.0),
        ];
        assert_eq!(uncluttered(&labels, None), [true, false, false]);
        assert_eq!(
            uncluttered(&labels, Some(1)),
            [false, true, false],
            "the pinned label is placed first, and the others give way to it"
        );
        assert_eq!(uncluttered(&[], None), Vec::<bool>::new());
    }

    #[test]
    fn the_pointer_pins_the_nearest_node_within_reach() {
        let labels = [
            boxed("owner:b", NodeKind::Owner, 1, 0.0),
            boxed("owner:a", NodeKind::Owner, 1, 0.0),
            boxed("class:far", NodeKind::Class, 1, 300.0),
        ];
        // The first two stand at (50, 10) and the third at (350, 10).
        assert_eq!(
            nearest(&labels, Vec2::new(52.0, 12.0)),
            Some(1),
            "the id decides a tie"
        );
        assert_eq!(nearest(&labels, Vec2::new(340.0, 10.0)), Some(2));
        assert_eq!(
            nearest(&labels, Vec2::new(350.0, 10.0 + HOVER_REACH + 1.0)),
            None
        );
        assert_eq!(nearest(&[], Vec2::ZERO), None);
    }

    #[test]
    fn the_pinned_label_stands_against_the_far_side_from_the_pointer() {
        let bounds = Vec2::new(1000.0, 600.0);
        let size = Vec2::new(240.0, 80.0);
        // The pointer on the left: the label stands against the right edge, level with it.
        let right = tooltip_corner(Vec2::new(200.0, 300.0), size, bounds);
        assert_eq!(right, Vec2::new(1000.0 - 240.0 - TOOLTIP_MARGIN, 260.0));
        // On the right: against the left edge.
        let left = tooltip_corner(Vec2::new(800.0, 300.0), size, bounds);
        assert_eq!(left, Vec2::new(TOOLTIP_MARGIN, 260.0));
        // Near the top or the bottom it stays inside the scene.
        assert_eq!(tooltip_corner(Vec2::new(200.0, 5.0), size, bounds).y, 0.0);
        assert_eq!(
            tooltip_corner(Vec2::new(200.0, 598.0), size, bounds).y,
            600.0 - 80.0
        );
        // The label never covers the pointer, whichever side it stands.
        for x in [10.0, 300.0, 499.0, 501.0, 700.0, 990.0] {
            let pointer = Vec2::new(x, 300.0);
            let corner = tooltip_corner(pointer, size, bounds);
            assert!(
                !Rect::from_corners(corner, corner + size).contains(pointer),
                "{x}"
            );
        }
    }

    #[test]
    fn only_the_pinned_label_shows_its_figures() {
        let label = NodeLabel {
            node: "class:proletariat".to_owned(),
            kind: NodeKind::Class,
            size: 1,
            glance: "Proletariat".to_owned(),
            full: "Proletariat\n1 persons".to_owned(),
        };
        assert_eq!(label.words(None), "Proletariat");
        assert_eq!(label.words(Some("class:lumpen")), "Proletariat");
        assert_eq!(
            label.words(Some("class:proletariat")),
            "Proletariat\n1 persons"
        );
    }

    #[test]
    fn a_label_at_a_glance_is_the_name_alone() {
        let scene = ClassScene::of(&fixture::wayne_graph());
        let glances: Vec<_> = scene.nodes.iter().map(glance_text).collect();
        assert_eq!(glances[0], "Proletariat");
        assert!(glances.iter().all(|words| !words.contains('\n')));
    }

    #[test]
    fn a_label_is_the_name_over_the_measured_amount() {
        let scene = ClassScene::of(&fixture::wayne_graph());
        let texts: Vec<_> = scene.nodes.iter().map(label_text).collect();
        assert_eq!(
            texts[0],
            "Proletariat\n1,200,000 persons\n2,000,000 h worked · 1,500,000 h commanded through \
             wages"
        );
        assert!(texts.contains(&"Manufacturing · in county\n90,000 employed".to_owned()));
        assert!(texts.contains(&"forge-motor\n$8,000,000 distributed".to_owned()));
        assert!(
            texts.iter().all(|text| !text.ends_with("\n0 persons")),
            "a class with no household has no label"
        );
    }
}
