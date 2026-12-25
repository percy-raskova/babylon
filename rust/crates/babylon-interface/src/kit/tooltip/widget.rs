//! The tooltip widget: its components, messages and systems.

use bevy::ecs::system::SystemParam;
use bevy::input::ButtonInput;
use bevy::picking::events::PointerClick;
use bevy::picking::hover::Hovered;
use bevy::picking::Pickable;
use bevy::prelude::{
    ChildOf, Commands, Component, ComputedNode, Entity, FlexDirection, FlexWrap, Message,
    MessageWriter, MouseButton, Node, On, PositionType, Query, Rect, Res, ResMut, Resource,
    SystemSet, Time, UiGlobalTransform, UiRect, UiScale, Val, Vec2, Visibility, Window, With,
    Without,
};
use bevy::ui::GlobalZIndex;
use bevy::window::PrimaryWindow;

use super::stack::{AnchorPlace, Change, Hover, HoveredAnchor, Layer, TooltipStack};
use super::TooltipTiming;

use crate::kit::cut_part::PartState;
use crate::kit::plate::{self, BodyPadding, PlateSpec};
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

/// Where a box opened from, and what layout has measured of the box while it is hidden.
#[derive(Clone, Copy, Component, Debug, PartialEq)]
pub(crate) struct OpenedFrom {
    /// The rectangle of the anchor when the box opened, in logical pixels of the window. The
    /// kit places the box beside it and keeps the box off it.
    anchor: Rect,
    /// The size layout last gave the box while it was hidden; zero before the first layout.
    measured: Vec2,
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
    /// Puts each box beside its anchor, inside the window, and keeps the anchors' reach
    /// current.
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

    /// Closes every open box at once. A click on a link does this, and so does an
    /// application when what the boxes show may no longer be shown.
    pub fn close_all(&mut self, commands: &mut Commands) {
        if self.stack.close_all().is_some() {
            for slots in self.boxes.drain(..) {
                commands.entity(slots.root).despawn();
            }
        }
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

/// What the step reads of the anchor of a new box: the anchors' layout and the window.
#[derive(SystemParam)]
pub(crate) struct Placement<'w, 's> {
    layout: Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform)>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    scale: Option<Res<'w, UiScale>>,
}

/// The anchors that may sit inside a box, with the reach the kit last marked.
type BoxAnchors<'w, 's> = Query<
    'w,
    's,
    (Entity, Option<&'static AnchorReach>),
    (With<TooltipAnchor>, Without<TooltipBox>),
>;

/// Where `anchor` stands, in logical pixels of the window: the rectangle of a UI anchor. An
/// anchor that is no UI node has no rectangle, so the pointer stands for it, with a margin
/// that a box keeps clear; with no pointer either, the window's corner does.
fn anchor_place(anchor: Entity, placement: &Placement) -> Rect {
    if let Ok((node, transform)) = placement.layout.get(anchor) {
        let scale = node.inverse_scale_factor();
        return Rect::from_center_size(transform.translation * scale, node.size() * scale);
    }
    let pointer = placement
        .windows
        .single()
        .ok()
        .and_then(Window::cursor_position)
        .unwrap_or(Vec2::ZERO);
    let scale = placement.scale.as_ref().map_or(1.0, |scale| scale.0);
    Rect::from_center_half_size(pointer / scale, Vec2::splat(SPACE_16 - SPACE_4))
}

/// Where a box of `size` opens for an anchor at `from`, in a window of `room`: its top left
/// corner, in logical pixels.
///
/// The box opens under the anchor when it fits there, else above it, else to its right, else
/// to its left. In each of those places the box leaves the anchor uncovered and stands
/// `SPACE_4` from it, a step the pointer crosses well inside the close delay. Along the
/// anchor's edge the box starts where the anchor starts and is moved to stay `SPACE_8` inside
/// the window. Only where no side has room does the box open under the anchor and move into
/// the window over it; `request_page_on_click` then keeps a click on a covered link working.
pub(super) fn box_place(from: Rect, size: Vec2, room: Vec2) -> Vec2 {
    let inside = |at: f32, extent: f32, limit: f32| at.min(limit - extent - SPACE_8).max(SPACE_8);
    let left = inside(from.min.x, size.x, room.x);
    let top = inside(from.min.y, size.y, room.y);
    let under = from.max.y + SPACE_4;
    let above = from.min.y - SPACE_4 - size.y;
    let right = from.max.x + SPACE_4;
    let before = from.min.x - SPACE_4 - size.x;
    if under + size.y <= room.y - SPACE_8 {
        Vec2::new(left, under)
    } else if above >= SPACE_8 {
        Vec2::new(left, above)
    } else if right + size.x <= room.x - SPACE_8 {
        Vec2::new(right, top)
    } else if before >= SPACE_8 {
        Vec2::new(before, top)
    } else {
        Vec2::new(left, inside(under, size.y, room.y))
    }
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
                let from = anchor_place(anchor, &placement);
                let slots = spawn_box(&mut commands, *theme, &fonts, layer, from);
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

/// Spawns one box for an anchor at `from` and returns its root, its plate and its body.
///
/// The size of a box is known only after layout, and its place depends on its size. So a box
/// is spawned hidden at the window's corner, where layout measures it at its full width, and
/// `place_tooltips` shows it in its place once its size has settled. A hidden node is laid
/// out and takes no pointer, so the box is never drawn or hovered where it will not stay.
fn spawn_box(
    commands: &mut Commands,
    theme: Theme,
    fonts: &InterfaceFonts,
    layer: usize,
    from: Rect,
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
            OpenedFrom {
                anchor: from,
                measured: Vec2::ZERO,
            },
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(SPACE_8),
                top: Val::Px(SPACE_8),
                max_width: Val::Px(SIZE_DIALOG),
                ..Node::default()
            },
            Visibility::Hidden,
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

/// The boxes the kit places: each with its layout, where it opened from and whether it shows.
type PlacedBoxes<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Node,
        &'static ComputedNode,
        &'static mut OpenedFrom,
        &'static mut Visibility,
    ),
    With<TooltipBox>,
>;

/// Puts every measured box beside the anchor it opened from, inside the primary window, and
/// shows it; and keeps every anchor inside a box marked with where it leads.
///
/// A hidden box shows once two updates in a row measure the same size. What fills a box one
/// update late, as the mark of a page link does, is then in the size the box is placed by, so
/// the box does not grow over its anchor in the update it first shows. The place is a
/// function of the anchor's rectangle when the box opened, the box's size and the window, so
/// a shown box moves again only when its size or the window changes.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
pub(crate) fn place_tooltips(
    mut commands: Commands,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut boxes: PlacedBoxes,
    anchors: BoxAnchors,
    reads: HoverReads,
    settings: Res<TooltipSettings>,
) {
    // With no window the room has no edge, and every box opens under its anchor.
    let window = windows
        .single()
        .map_or(Vec2::INFINITY, |window| window.physical_size().as_vec2());
    for (mut node, computed, mut from, mut visibility) in &mut boxes {
        let size = computed.size() * computed.inverse_scale_factor();
        // Layout has not measured the box yet: it stays hidden.
        if size.cmple(Vec2::ZERO).any() {
            continue;
        }
        // The size of a hidden box has not settled yet: it stays hidden one more update.
        if *visibility == Visibility::Hidden && from.measured != size {
            from.measured = size;
            continue;
        }
        // The box and its anchor are measured in the pixels of the interface, which its scale
        // makes larger than the window's own.
        let room = window * computed.inverse_scale_factor();
        let at = box_place(from.anchor, size, room);
        let (left, top) = (Val::Px(at.x), Val::Px(at.y));
        if node.left != left {
            node.left = left;
        }
        if node.top != top {
            node.top = top;
        }
        if *visibility != Visibility::Inherited {
            *visibility = Visibility::Inherited;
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

/// The key of the link under a box that had to open over it, when `click` is on that link.
///
/// The click reached the root of a box at a point inside the rectangle of the anchor the box
/// opened from, and no link inside the box took it. A box stands over its anchor only where
/// no side of the anchor had room for it, so the player's click on the box there is the click
/// on the link under it. A box over a screen control asks for nothing: the kit cannot perform
/// a screen's own action.
fn covered_link(
    click: &PointerClick,
    covers: &Query<(&TooltipBox, &OpenedFrom)>,
    reads: &HoverReads,
    state: &TooltipState,
) -> Option<TooltipKey> {
    let (found, from) = covers.get(click.entity).ok()?;
    let layer = state.layers().get(found.layer)?;
    if from.anchor.is_empty() || !from.anchor.contains(click.pointer.position) {
        return None;
    }
    matches!(reads.place_of(layer.anchor), AnchorPlace::InLayer(_)).then(|| layer.key.clone())
}

/// A click on an anchor inside a box asks for its page and closes every box, so no box stays
/// open over what the click opened. So does a click on a box at the link it had to cover
/// (`covered_link`).
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy observer parameters are taken by value"
)]
pub(crate) fn request_page_on_click(
    click: On<PointerClick>,
    anchors: Query<&TooltipAnchor>,
    covers: Query<(&TooltipBox, &OpenedFrom)>,
    reads: HoverReads,
    mut commands: Commands,
    mut state: ResMut<TooltipState>,
    mut pages: MessageWriter<TooltipPageRequested>,
) {
    let key = match anchors.get(click.entity) {
        Ok(anchor) => matches!(reads.place_of(click.entity), AnchorPlace::InLayer(_))
            .then(|| anchor.0.clone()),
        Err(_) => covered_link(&click, &covers, &reads, &state),
    };
    let Some(key) = key else {
        return;
    };
    pages.write(TooltipPageRequested { key });
    state.close_all(&mut commands);
}
