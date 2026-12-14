//! Nested tooltips, in the manner of Victoria 3.
//!
//! An entity with a [`TooltipAnchor`] opens a box when the pointer rests on it.
//! The box locks when the pointer stays on it or its anchor, or at once on a
//! middle click; a locked box shows the selected frame, and an anchor inside it
//! opens the next box. The stack is at most [`TooltipTiming::max_layers`] deep:
//! an anchor inside the last box carries [`AnchorReach::Page`] and a click on it
//! writes [`TooltipPageRequested`]. A click on an anchor in any box writes the
//! same message, so a player can always go straight to the page.
//!
//! The kit knows nothing of what a key stands for. When a box opens it writes
//! [`TooltipBodyRequested`] with the box's body; the application fills the body
//! in the same update, after [`TooltipSystems::Step`].
//!
//! A box is a UI root: it is drawn on the default UI camera. Give its root a
//! target camera on `Added<TooltipBox>` where an application has several.

mod stack;

use bevy::ecs::system::SystemParam;
use bevy::input::ButtonInput;
use bevy::picking::events::PointerClick;
use bevy::picking::hover::Hovered;
use bevy::picking::Pickable;
use bevy::prelude::{
    ChildOf, Commands, Component, ComputedNode, Entity, FlexDirection, FlexWrap, Message,
    MessageWriter, MouseButton, Node, On, PositionType, Query, Res, ResMut, Resource, SystemSet,
    Time, UiGlobalTransform, UiRect, Val, Vec2, Window, With, Without,
};
use bevy::ui::GlobalZIndex;
use bevy::window::PrimaryWindow;

pub use stack::{
    AnchorPlace, Change, Hover, HoveredAnchor, Layer, LayerPhase, TooltipStack, TooltipTiming,
};

use super::cut_part::PartState;
use super::plate::{self, BodyPadding, PlateSpec};
use crate::theme::{InterfaceFonts, Theme, SIZE_DIALOG, SPACE_16, SPACE_4, SPACE_8};

/// The stacking order of the lowest box: above the dialog backdrop, so a box
/// opened from a dialog shows over it. Each deeper box is one higher.
const TOOLTIP_Z: i32 = 2000;

/// What a tooltip shows: an opaque key the application reads back.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TooltipKey(String);

impl TooltipKey {
    /// A key from its spelling.
    #[must_use]
    pub fn new(key: impl Into<String>) -> Self {
        Self(key.into())
    }

    /// The key's spelling.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Marks an entity whose hover opens a tooltip for its key.
#[derive(Clone, Component, Debug, PartialEq, Eq)]
#[require(Hovered)]
pub struct TooltipAnchor(pub TooltipKey);

/// The root of one open box, at its layer counted from zero.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
#[require(Hovered)]
pub struct TooltipBox {
    /// The layer of the box.
    pub layer: usize,
}

/// What an anchor inside a box leads to, kept current by the kit so the
/// application can mark the last layer's links as page links.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
pub enum AnchorReach {
    /// Resting on it opens the next box once its host box is locked.
    NextBox,
    /// It sits in the last box: only a click, which opens its page.
    Page,
}

/// A box opened: fill `body` with what `key` stands for.
#[derive(Clone, Debug, Message, PartialEq, Eq)]
pub struct TooltipBodyRequested {
    /// The layer of the new box.
    pub layer: usize,
    /// What the box shows.
    pub key: TooltipKey,
    /// The body entity of the box's plate.
    pub body: Entity,
}

/// The player clicked an anchor inside a box: open the page of `key`.
#[derive(Clone, Debug, Message, PartialEq, Eq)]
pub struct TooltipPageRequested {
    /// What the page is about.
    pub key: TooltipKey,
}

/// The sets of the tooltip systems: fill a requested body after `Step`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, SystemSet)]
pub enum TooltipSystems {
    /// Steps the stack and spawns and despawns boxes.
    Step,
    /// Keeps the boxes inside the window and the anchors' reach current.
    Place,
}

/// The entities of one open box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BoxSlots {
    root: Entity,
    plate: Entity,
}

/// The stack of open boxes and their entities.
#[derive(Debug, Default, Resource)]
pub struct TooltipState {
    stack: TooltipStack,
    boxes: Vec<BoxSlots>,
}

impl TooltipState {
    /// The open boxes, lowest first.
    #[must_use]
    pub fn layers(&self) -> &[Layer] {
        self.stack.layers()
    }
}

/// The timing the kit steps the stack with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Resource)]
pub struct TooltipSettings(pub TooltipTiming);

/// What the step reads of the world.
#[derive(SystemParam)]
pub(crate) struct HoverReads<'w, 's> {
    anchors: Query<'w, 's, (Entity, &'static TooltipAnchor, &'static Hovered)>,
    boxes: Query<'w, 's, (&'static TooltipBox, &'static Hovered)>,
    box_of: Query<'w, 's, &'static TooltipBox>,
    parents: Query<'w, 's, &'static ChildOf>,
}

impl HoverReads<'_, '_> {
    /// Where an entity sits: inside the nearest box among its ancestors, or on
    /// the screen.
    fn place_of(&self, entity: Entity) -> AnchorPlace {
        let mut current = entity;
        loop {
            if let Ok(found) = self.box_of.get(current) {
                return AnchorPlace::InLayer(found.layer);
            }
            match self.parents.get(current) {
                Ok(parent) => current = parent.parent(),
                Err(_) => return AnchorPlace::Screen,
            }
        }
    }

    /// The deepest hovered anchor and the hovered boxes.
    fn hover(&self) -> Hover {
        let anchor = self
            .anchors
            .iter()
            .filter(|(_, _, hovered)| hovered.get())
            .map(|(entity, anchor, _)| HoveredAnchor {
                entity,
                key: anchor.0.clone(),
                place: self.place_of(entity),
            })
            .max_by_key(|anchor| match anchor.place {
                AnchorPlace::Screen => 0,
                AnchorPlace::InLayer(layer) => layer + 1,
            });
        let mut boxes: Vec<usize> = self
            .boxes
            .iter()
            .filter(|(_, hovered)| hovered.get())
            .map(|(found, _)| found.layer)
            .collect();
        boxes.sort_unstable();
        Hover { anchor, boxes }
    }
}

/// What the step reads to place a new box: the anchors' layout and the window.
#[derive(SystemParam)]
pub(crate) struct Placement<'w, 's> {
    layout: Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform)>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
}

/// The anchors that may sit inside a box, with the reach the kit last marked.
type BoxAnchors<'w, 's> = Query<
    'w,
    's,
    (Entity, Option<&'static AnchorReach>),
    (With<TooltipAnchor>, Without<TooltipBox>),
>;

/// Where a box for `anchor` opens, in logical pixels: under a UI anchor's left
/// edge, else beside the pointer, else at the window's corner.
fn opening_point(anchor: Entity, placement: &Placement) -> Vec2 {
    if let Ok((node, transform)) = placement.layout.get(anchor) {
        let scale = node.inverse_scale_factor();
        let size = node.size();
        let centre = transform.translation;
        return Vec2::new(
            (centre.x - size.x / 2.0) * scale,
            (centre.y + size.y / 2.0) * scale + SPACE_4,
        );
    }
    placement
        .windows
        .single()
        .ok()
        .and_then(Window::cursor_position)
        .map_or(Vec2::splat(SPACE_8), |cursor| {
            cursor + Vec2::splat(SPACE_16)
        })
}

/// Steps the stack and applies its changes.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
#[expect(
    clippy::too_many_arguments,
    reason = "a Bevy system: the stack reads hover, time, input and layout and spawns themed boxes"
)]
pub(crate) fn step_tooltips(
    mut commands: Commands,
    reads: HoverReads,
    time: Option<Res<Time>>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    settings: Res<TooltipSettings>,
    mut state: ResMut<TooltipState>,
    (theme, fonts): (Res<Theme>, Res<InterfaceFonts>),
    placement: Placement,
    mut bodies: MessageWriter<TooltipBodyRequested>,
) {
    let Some(time) = time else {
        return;
    };
    let hover = reads.hover();
    let lock_pressed = mouse.is_some_and(|mouse| mouse.just_pressed(MouseButton::Middle));
    let now = time.elapsed_secs_f64();
    let changes = state.stack.step(now, &hover, lock_pressed, &settings.0);
    for change in changes {
        match change {
            Change::Closed { from } => {
                for slots in state.boxes.drain(from..) {
                    commands.entity(slots.root).despawn();
                }
            }
            Change::Opened { layer, anchor, key } => {
                let at = opening_point(anchor, &placement);
                let slots = spawn_box(&mut commands, *theme, &fonts, layer, at);
                state.boxes.push(BoxSlots {
                    root: slots.0,
                    plate: slots.1,
                });
                bodies.write(TooltipBodyRequested {
                    layer,
                    key,
                    body: slots.2,
                });
            }
            Change::Locked { layer } => {
                if let Some(slots) = state.boxes.get(layer) {
                    commands.entity(slots.plate).insert(PartState::Selected);
                }
            }
        }
    }
}

/// Spawns one box at `at` and returns its root, its plate and its body.
fn spawn_box(
    commands: &mut Commands,
    theme: Theme,
    fonts: &InterfaceFonts,
    layer: usize,
    at: Vec2,
) -> (Entity, Entity, Entity) {
    let plate = plate::plate(
        commands,
        &theme,
        fonts,
        PlateSpec {
            title: None,
            state: PartState::Neutral,
            body: BodyPadding::Padded,
            footer: false,
        },
    );
    let z = TOOLTIP_Z + i32::try_from(layer).unwrap_or(i32::MAX - TOOLTIP_Z);
    let root = commands
        .spawn((
            TooltipBox { layer },
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(at.x),
                top: Val::Px(at.y),
                max_width: Val::Px(SIZE_DIALOG),
                ..Node::default()
            },
            GlobalZIndex(z),
            Pickable::default(),
        ))
        .add_child(plate.root)
        .id();
    (root, plate.root, plate.body)
}

/// Spawns one line of a tooltip body: a row that wraps, `SPACE_4` below the
/// line above. Put words and anchors in it as children, then add it to the body.
pub fn tooltip_line(commands: &mut Commands) -> Entity {
    commands
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            margin: UiRect::top(Val::Px(SPACE_4)),
            ..Node::default()
        })
        .id()
}

/// Keeps every box inside the primary window, and every anchor inside a box
/// marked with where it leads.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
pub(crate) fn place_tooltips(
    mut commands: Commands,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut boxes: Query<(&mut Node, &ComputedNode), With<TooltipBox>>,
    anchors: BoxAnchors,
    reads: HoverReads,
    settings: Res<TooltipSettings>,
) {
    if let Ok(window) = windows.single() {
        let room = Vec2::new(window.width(), window.height());
        for (mut node, computed) in &mut boxes {
            let size = computed.size() * computed.inverse_scale_factor();
            keep_inside(&mut node, size, room);
        }
    }
    let last = settings.0.max_layers.saturating_sub(1);
    for (entity, reach) in &anchors {
        let wanted = match reads.place_of(entity) {
            AnchorPlace::Screen => None,
            AnchorPlace::InLayer(layer) if layer >= last => Some(AnchorReach::Page),
            AnchorPlace::InLayer(_) => Some(AnchorReach::NextBox),
        };
        if wanted != reach.copied() {
            match wanted {
                Some(found) => commands.entity(entity).insert(found),
                None => commands.entity(entity).remove::<AnchorReach>(),
            };
        }
    }
}

/// Moves a box of `size` so it stays `SPACE_8` inside a window of `room`.
fn keep_inside(node: &mut Node, size: Vec2, room: Vec2) {
    let clamp = |at: Val, extent: f32, limit: f32| -> Val {
        let Val::Px(at) = at else { return at };
        let most = (limit - extent - SPACE_8).max(SPACE_8);
        let placed = at.min(most).max(SPACE_8);
        if (placed - at).abs() < f32::EPSILON {
            Val::Px(at)
        } else {
            Val::Px(placed)
        }
    };
    let left = clamp(node.left, size.x, room.x);
    let top = clamp(node.top, size.y, room.y);
    if left != node.left {
        node.left = left;
    }
    if top != node.top {
        node.top = top;
    }
}

/// A click on an anchor inside a box asks for its page.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy observer parameters are taken by value"
)]
pub(crate) fn request_page_on_click(
    click: On<PointerClick>,
    anchors: Query<&TooltipAnchor>,
    reads: HoverReads,
    mut pages: MessageWriter<TooltipPageRequested>,
) {
    let Ok(anchor) = anchors.get(click.entity) else {
        return;
    };
    if matches!(reads.place_of(click.entity), AnchorPlace::InLayer(_)) {
        pages.write(TooltipPageRequested {
            key: anchor.0.clone(),
        });
    }
}

#[cfg(test)]
mod tests;
