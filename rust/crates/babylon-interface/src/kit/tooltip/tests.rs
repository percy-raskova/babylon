//! The tooltip widget in an app: boxes spawn, lock, nest and ask for pages.

use std::time::Duration;

use bevy::app::{HierarchyPropagatePlugin, PostUpdate, PropagateSet, TaskPoolPlugin};
use bevy::camera::{ComputedCameraValues, NormalizedRenderTarget, RenderTargetInfo, Viewport};
use bevy::ecs::schedule::ApplyDeferred;
use bevy::input::mouse::MouseButtonInput;
use bevy::input::ButtonState;
use bevy::math::{Rect, UVec2, Vec2};
use bevy::picking::backend::{HitData, PointerHits};
use bevy::picking::events::{Pointer, PointerClick};
use bevy::picking::hover::Hovered;
use bevy::picking::pointer::{
    Location, PointerAction, PointerButton, PointerId, PointerInput, PointerLocation,
};
use bevy::picking::{InteractionPlugin, PickingPlugin};
use bevy::prelude::{
    App, Camera, Camera2d, ChildOf, Commands, ComputedNode, Entity, IntoScheduleConfigs,
    MessageReader, MouseButton, Node, PositionType, Res, ResMut, Resource, UiGlobalTransform,
    UiScale, Update, Val, Visibility, With,
};
use bevy::text::{FontCx, RemSize};
use bevy::time::{TimePlugin, TimeUpdateStrategy};
use bevy::ui::ui_surface::UiSurface;
use bevy::ui::{self, update, ComputedUiRenderTargetInfo, ComputedUiTargetCamera, GlobalZIndex};
use bevy::window::{PrimaryWindow, Window, WindowResolution};

use super::widget;
use super::{
    AnchorReach, TooltipAnchor, TooltipBodyRequested, TooltipBox, TooltipKey, TooltipPageRequested,
    TooltipState, TooltipSystems,
};
use crate::kit::cut_part::PartState;
use crate::kit::plate::Plate;
use crate::kit::test_support;
use crate::theme::{SPACE_4, SPACE_8};

/// What the application side saw: requested bodies and pages.
#[derive(Default, Resource)]
struct Seen {
    bodies: Vec<TooltipBodyRequested>,
    pages: Vec<TooltipPageRequested>,
}

fn record(
    mut seen: ResMut<Seen>,
    mut bodies: MessageReader<TooltipBodyRequested>,
    mut pages: MessageReader<TooltipPageRequested>,
) {
    seen.bodies.extend(bodies.read().cloned());
    seen.pages.extend(pages.read().cloned());
}

fn app() -> App {
    let mut app = test_support::kit_plugin_app();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            50,
        )))
        .init_resource::<Seen>()
        .add_systems(Update, record.after(TooltipSystems::Step));
    app
}

/// Runs `updates` updates of 50 ms each.
fn run_for(app: &mut App, updates: usize) {
    for _ in 0..updates {
        app.update();
    }
}

fn anchor(app: &mut App, key: &str, parent: Option<Entity>) -> Entity {
    let mut entity = app
        .world_mut()
        .spawn((Node::default(), TooltipAnchor(TooltipKey::new(key))));
    if let Some(parent) = parent {
        entity.insert(ChildOf(parent));
    }
    entity.id()
}

fn hover(app: &mut App, entity: Entity, hovered: bool) {
    app.world_mut().entity_mut(entity).insert(Hovered(hovered));
}

fn boxes(app: &mut App) -> Vec<(Entity, TooltipBox)> {
    let mut query = app.world_mut().query::<(Entity, &TooltipBox)>();
    let mut found: Vec<_> = query
        .iter(app.world())
        .map(|(entity, found)| (entity, *found))
        .collect();
    found.sort_by_key(|(_, found)| found.layer);
    found
}

fn plate_state(app: &mut App, root: Entity) -> Option<PartState> {
    let mut query = app
        .world_mut()
        .query_filtered::<(&ChildOf, &PartState), With<Plate>>();
    query
        .iter(app.world())
        .find(|(parent, _)| parent.parent() == root)
        .map(|(_, state)| *state)
}

fn lock_with_middle_click(app: &mut App) {
    let window = app.world_mut().spawn_empty().id();
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(MouseButtonInput {
            button: MouseButton::Middle,
            state,
            window,
        });
        app.update();
    }
}

fn click(app: &mut App, entity: Entity) {
    let camera = app.world_mut().spawn_empty().id();
    let location = Location {
        target: NormalizedRenderTarget::None {
            width: 1,
            height: 1,
        },
        position: Vec2::ZERO,
    };
    app.world_mut().trigger(PointerClick {
        entity,
        pointer: Pointer::new(PointerId::Mouse, location),
        button: PointerButton::Primary,
        hit: HitData::new(camera, 0.0, None, None),
        duration: Duration::from_millis(80),
        count: 1,
    });
    app.update();
}

/// Opens a box for a screen anchor and returns the anchor and the box root.
fn open_on_screen(app: &mut App) -> (Entity, Entity) {
    let screen = anchor(app, "county:26163", None);
    hover(app, screen, true);
    run_for(app, 10);
    let found = boxes(app);
    assert_eq!(found.len(), 1, "one box opens after the open delay");
    (screen, found[0].0)
}

#[test]
fn a_hovered_anchor_opens_a_box_and_asks_for_its_body() {
    let mut app = app();
    let (_, root) = open_on_screen(&mut app);
    let seen = app.world().resource::<Seen>();
    assert_eq!(seen.bodies.len(), 1);
    assert_eq!(seen.bodies[0].layer, 0);
    assert_eq!(seen.bodies[0].key, TooltipKey::new("county:26163"));
    let body = seen.bodies[0].body;
    let descendants = test_support::descendants(app.world(), root);
    assert!(descendants.contains(&body), "the body is inside the box");
    assert!(app
        .world()
        .entity(root)
        .get::<GlobalZIndex>()
        .is_some_and(|z| z.0 > 1000));
    test_support::assert_every_node_square(&mut app);
}

#[test]
fn the_box_closes_when_the_pointer_leaves() {
    let mut app = app();
    let (screen, _) = open_on_screen(&mut app);
    hover(&mut app, screen, false);
    run_for(&mut app, 10);
    assert_eq!(boxes(&mut app).len(), 0);
    assert_eq!(app.world().resource::<TooltipState>().layers().len(), 0);
}

#[test]
fn a_middle_click_locks_the_box_and_shows_the_selected_frame() {
    let mut app = app();
    let (_, root) = open_on_screen(&mut app);
    assert_eq!(plate_state(&mut app, root), Some(PartState::Neutral));
    lock_with_middle_click(&mut app);
    app.update();
    assert_eq!(plate_state(&mut app, root), Some(PartState::Selected));
}

#[test]
fn an_anchor_in_a_locked_box_opens_the_next_box_and_three_is_the_most() {
    let mut app = app();
    let (screen, root) = open_on_screen(&mut app);
    lock_with_middle_click(&mut app);
    let mut host_root = root;
    let mut host_anchor = screen;
    for layer in 1..3 {
        let body = app.world().resource::<Seen>().bodies[layer - 1].body;
        let inner = anchor(&mut app, &format!("inner:{layer}"), Some(body));
        hover(&mut app, host_anchor, false);
        hover(&mut app, host_root, true);
        hover(&mut app, inner, true);
        run_for(&mut app, 10);
        assert_eq!(boxes(&mut app).len(), layer + 1, "layer {layer} opened");
        lock_with_middle_click(&mut app);
        host_root = boxes(&mut app)[layer].0;
        host_anchor = inner;
    }
    let body = app.world().resource::<Seen>().bodies[2].body;
    let last = anchor(&mut app, "inner:3", Some(body));
    hover(&mut app, host_anchor, false);
    hover(&mut app, host_root, true);
    hover(&mut app, last, true);
    run_for(&mut app, 20);
    assert_eq!(boxes(&mut app).len(), 3, "no fourth box");
    assert_eq!(
        app.world().entity(last).get::<AnchorReach>(),
        Some(&AnchorReach::Page)
    );
    let first_inner = app.world().resource::<Seen>().bodies[0].body;
    let mut query = app.world_mut().query::<(&ChildOf, &AnchorReach)>();
    let reach_in_first = query
        .iter(app.world())
        .find(|(parent, _)| parent.parent() == first_inner)
        .map(|(_, reach)| *reach);
    assert_eq!(reach_in_first, Some(AnchorReach::NextBox));
}

#[test]
fn a_click_on_an_anchor_in_a_box_asks_for_its_page_and_on_the_screen_does_not() {
    let mut app = app();
    let (screen, _) = open_on_screen(&mut app);
    click(&mut app, screen);
    assert_eq!(app.world().resource::<Seen>().pages.len(), 0);
    let body = app.world().resource::<Seen>().bodies[0].body;
    let inner = anchor(&mut app, "class:labour-aristocracy", Some(body));
    click(&mut app, inner);
    let pages = &app.world().resource::<Seen>().pages;
    assert_eq!(
        pages,
        &vec![TooltipPageRequested {
            key: TooltipKey::new("class:labour-aristocracy"),
        }]
    );
}

#[test]
fn a_page_request_closes_every_box() {
    let mut app = app();
    let (screen, root) = open_on_screen(&mut app);
    lock_with_middle_click(&mut app);
    let body = app.world().resource::<Seen>().bodies[0].body;
    let inner = anchor(&mut app, "inner:1", Some(body));
    hover(&mut app, screen, false);
    hover(&mut app, root, true);
    hover(&mut app, inner, true);
    run_for(&mut app, 10);
    assert_eq!(
        boxes(&mut app).len(),
        2,
        "two boxes are open before the click"
    );
    // The pointer is where the click was: on the link, inside both boxes.
    click(&mut app, inner);
    assert_eq!(app.world().resource::<Seen>().pages.len(), 1);
    assert_eq!(
        boxes(&mut app).len(),
        0,
        "no box stays open over what the click opened"
    );
    assert_eq!(app.world().resource::<TooltipState>().layers().len(), 0);
}

/// Where the mouse is in the tests that drive Bevy's own picking.
fn mouse_location() -> Location {
    Location {
        target: NormalizedRenderTarget::None {
            width: 1,
            height: 1,
        },
        position: Vec2::ZERO,
    }
}

/// One update with the mouse over `over`, or over nothing, and a button action if any. A
/// picking backend reports the entity under the pointer; Bevy's own hover, press and click
/// systems do the rest.
fn mouse_frame(app: &mut App, over: Option<Entity>, action: Option<PointerAction>) {
    let camera = app.world_mut().spawn_empty().id();
    let picks = over
        .map(|entity| (entity, HitData::new(camera, 0.0, None, None)))
        .into_iter()
        .collect();
    app.world_mut()
        .write_message(PointerHits::new(PointerId::Mouse, picks, 1.0));
    if let Some(action) = action {
        app.world_mut().write_message(PointerInput::new(
            PointerId::Mouse,
            mouse_location(),
            action,
        ));
    }
    app.update();
}

fn mouse_frames(app: &mut App, over: Option<Entity>, updates: usize) {
    for _ in 0..updates {
        mouse_frame(app, over, None);
    }
}

#[test]
fn a_mouse_click_on_a_link_asks_for_its_page_once_and_leaves_no_box_open() {
    let mut app = app();
    app.add_plugins((PickingPlugin, InteractionPlugin));
    app.world_mut()
        .spawn((PointerId::Mouse, PointerLocation::new(mouse_location())));
    let screen = anchor(&mut app, "county:26163", None);
    // The pointer rests on the control: its box opens, then locks.
    mouse_frames(&mut app, Some(screen), 24);
    assert_eq!(boxes(&mut app).len(), 1, "the control's box is open");
    let body = app.world().resource::<Seen>().bodies[0].body;
    let link = anchor(&mut app, "agency:94", Some(body));
    // The pointer moves onto the link inside the locked box: the link's own box opens.
    mouse_frames(&mut app, Some(link), 24);
    assert_eq!(boxes(&mut app).len(), 2, "the link's box is open too");

    mouse_frame(
        &mut app,
        Some(link),
        Some(PointerAction::Press(PointerButton::Primary)),
    );
    mouse_frame(&mut app, Some(link), None);
    mouse_frame(
        &mut app,
        Some(link),
        Some(PointerAction::Release(PointerButton::Primary)),
    );
    // The link left with its box, so nothing is under the pointer where the click was.
    for frame in 0..30 {
        mouse_frame(&mut app, None, None);
        assert_eq!(
            boxes(&mut app).len(),
            0,
            "a box is open {frame} frames after the click"
        );
    }
    assert_eq!(
        app.world().resource::<Seen>().pages,
        vec![TooltipPageRequested {
            key: TooltipKey::new("agency:94"),
        }],
        "the click asked for the link's page once"
    );
    assert_eq!(app.world().resource::<TooltipState>().layers().len(), 0);
}

// ---- The play check of 2026-12-16, fault 16: a box never covers the anchor it opened from ----

/// What fills the body of the box of each layer: one block of this size, so that Bevy's
/// layout gives the box a size. A layer past the list takes the last block.
#[derive(Resource, Clone)]
struct BodyBlocks(Vec<Vec2>);

fn fill_bodies(
    mut commands: Commands,
    blocks: Res<BodyBlocks>,
    mut requests: MessageReader<TooltipBodyRequested>,
) {
    let BodyBlocks(blocks) = blocks.into_inner();
    for request in requests.read() {
        let Some(block) = blocks.get(request.layer).or(blocks.last()) else {
            continue;
        };
        commands.entity(request.body).with_child(Node {
            width: Val::Px(block.x),
            height: Val::Px(block.y),
            flex_shrink: 0.0,
            ..Node::default()
        });
    }
}

/// A block that joins the body of each box one update after the box opens, as the mark of a
/// page link joins a link one update late. `None` adds nothing.
#[derive(Resource, Clone, Default)]
struct LateBlock {
    size: Option<Vec2>,
    waiting: Vec<Entity>,
}

fn grow_late(mut commands: Commands, mut late: ResMut<LateBlock>) {
    let Some(size) = late.size else {
        return;
    };
    for body in late.waiting.drain(..) {
        commands.entity(body).with_child(Node {
            width: Val::Px(size.x),
            height: Val::Px(size.y),
            flex_shrink: 0.0,
            ..Node::default()
        });
    }
}

fn note_new_bodies(mut late: ResMut<LateBlock>, mut requests: MessageReader<TooltipBodyRequested>) {
    late.waiting
        .extend(requests.read().map(|request| request.body));
}

/// The tooltip app with Bevy's own layout, in a window of `room` logical pixels at scale 1.
/// The body of each box is filled in the update the box opens, as an application fills it.
fn layout_app(room: UVec2, blocks: &[Vec2]) -> App {
    let mut app = app();
    app.add_plugins((
        TaskPoolPlugin::default(),
        HierarchyPropagatePlugin::<ComputedUiTargetCamera>::new(PostUpdate),
        HierarchyPropagatePlugin::<ComputedUiRenderTargetInfo>::new(PostUpdate),
    ))
    .init_resource::<UiScale>()
    .init_resource::<UiSurface>()
    .init_resource::<FontCx>()
    .init_resource::<RemSize>()
    .insert_resource(BodyBlocks(blocks.to_vec()))
    .init_resource::<LateBlock>()
    .add_systems(
        Update,
        (
            grow_late.before(TooltipSystems::Step),
            (fill_bodies, note_new_bodies).after(TooltipSystems::Step),
        ),
    )
    .add_systems(
        PostUpdate,
        (
            ApplyDeferred,
            update::propagate_ui_target_cameras,
            ui::ui_layout_system,
        )
            .chain(),
    )
    .configure_sets(
        PostUpdate,
        (
            PropagateSet::<ComputedUiTargetCamera>::default(),
            PropagateSet::<ComputedUiRenderTargetInfo>::default(),
        )
            .after(update::propagate_ui_target_cameras)
            .before(ui::ui_layout_system),
    );
    app.world_mut().spawn((
        Camera2d,
        Camera {
            computed: ComputedCameraValues {
                target_info: Some(RenderTargetInfo {
                    physical_size: room,
                    scale_factor: 1.0,
                }),
                ..ComputedCameraValues::default()
            },
            viewport: Some(Viewport {
                physical_size: room,
                ..Viewport::default()
            }),
            ..Camera::default()
        },
    ));
    app.world_mut().spawn((
        Window {
            resolution: WindowResolution::new(room.x, room.y),
            ..Window::default()
        },
        PrimaryWindow,
    ));
    app
}

/// An anchor that fills `place` on the screen.
fn anchor_at(app: &mut App, key: &str, place: Rect) -> Entity {
    app.world_mut()
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(place.min.x),
                top: Val::Px(place.min.y),
                width: Val::Px(place.width()),
                height: Val::Px(place.height()),
                ..Node::default()
            },
            TooltipAnchor(TooltipKey::new(key)),
        ))
        .id()
}

/// A link of `size` inside the body of an open box.
fn link_in(app: &mut App, key: &str, body: Entity, size: Vec2) -> Entity {
    app.world_mut()
        .spawn((
            Node {
                width: Val::Px(size.x),
                height: Val::Px(size.y),
                flex_shrink: 0.0,
                ..Node::default()
            },
            TooltipAnchor(TooltipKey::new(key)),
            ChildOf(body),
        ))
        .id()
}

/// Where the last layout put a node, in logical pixels of the window.
fn laid_out(app: &App, entity: Entity) -> Rect {
    let node = app
        .world()
        .get::<ComputedNode>(entity)
        .expect("a UI node has a computed layout");
    let transform = app
        .world()
        .get::<UiGlobalTransform>(entity)
        .expect("a UI node has a transform");
    let scale = node.inverse_scale_factor();
    Rect::from_center_size(transform.translation * scale, node.size() * scale)
}

/// Whether a box is drawn: the kit may hold a box back until its size is known.
fn drawn(app: &App, root: Entity) -> bool {
    app.world().get::<Visibility>(root) != Some(&Visibility::Hidden)
}

/// Runs `updates` updates with the pointer resting on `anchor`, and returns where its box
/// stands at the end. In each update, a box that is drawn has a size and does not cover
/// `anchor`: the box is never drawn over the pointer on the way to its place.
fn open_and_watch(app: &mut App, anchor: Entity, layer: usize, updates: usize) -> Rect {
    hover(app, anchor, true);
    let mut placed = None;
    for update in 0..updates {
        app.update();
        let Some((root, _)) = boxes(app)
            .into_iter()
            .find(|(_, found)| found.layer == layer)
        else {
            continue;
        };
        if !drawn(app, root) {
            continue;
        }
        let at = laid_out(app, root);
        let from = laid_out(app, anchor);
        assert!(
            at.width() > 0.0 && at.height() > 0.0,
            "update {update}: a drawn box has a size: {at:?}"
        );
        assert!(
            at.intersect(from).is_empty(),
            "update {update}: the box at {at:?} covers its anchor at {from:?}"
        );
        placed = Some(at);
    }
    placed.expect("the box of the anchor is drawn")
}

const ROOM: UVec2 = UVec2::new(1280, 720);

fn inside_the_window(at: Rect, room: UVec2) -> bool {
    let room = room.as_vec2();
    at.min.x >= 0.0 && at.min.y >= 0.0 && at.max.x <= room.x && at.max.y <= room.y
}

#[test]
fn a_box_with_room_under_its_anchor_opens_under_it() {
    let mut app = layout_app(ROOM, &[Vec2::new(300.0, 200.0)]);
    let from = Rect::new(600.0, 100.0, 700.0, 120.0);
    let screen = anchor_at(&mut app, "county:26163", from);
    let at = open_and_watch(&mut app, screen, 0, 30);
    assert!(
        (at.min.y - (from.max.y + SPACE_4)).abs() < 0.5,
        "under the anchor: {at:?}"
    );
    assert!(
        (at.min.x - from.min.x).abs() < 0.5,
        "at its left edge: {at:?}"
    );
    assert!(inside_the_window(at, ROOM), "{at:?}");
}

#[test]
fn a_box_stays_inside_the_window_when_the_interface_is_drawn_larger() {
    // At a scale of 1.25 the window holds 1024 by 576 pixels of the interface.
    let mut app = layout_app(ROOM, &[Vec2::new(300.0, 200.0)]);
    app.world_mut().resource_mut::<UiScale>().0 = 1.25;
    for (key, from) in [
        ("right edge", Rect::new(900.0, 100.0, 1000.0, 120.0)),
        ("lower edge", Rect::new(300.0, 500.0, 400.0, 520.0)),
    ] {
        let screen = anchor_at(&mut app, key, from);
        hover(&mut app, screen, true);
        for _ in 0..30 {
            app.update();
        }
        let root = boxes(&mut app)[0].0;
        let at = laid_out(&app, root);
        assert!(at.intersect(from).is_empty(), "{key}: {at:?}");
        assert!(
            inside_the_window(at, UVec2::new(1024, 576)),
            "{key}: {at:?}"
        );
        hover(&mut app, screen, false);
        app.world_mut().despawn(screen);
        for _ in 0..30 {
            app.update();
        }
    }
}

#[test]
fn a_box_with_no_room_under_its_anchor_opens_above_it_and_never_covers_it() {
    let mut app = layout_app(ROOM, &[Vec2::new(300.0, 200.0)]);
    // Near the bottom of the window, where the play check found the fault.
    let from = Rect::new(600.0, 660.0, 700.0, 680.0);
    let screen = anchor_at(&mut app, "county:26163", from);
    let at = open_and_watch(&mut app, screen, 0, 30);
    assert!(
        (from.min.y - at.max.y - SPACE_4).abs() < 0.5,
        "above the anchor, one small step away: {at:?}"
    );
    assert!(inside_the_window(at, ROOM), "{at:?}");
}

#[test]
fn a_box_with_no_room_under_or_above_opens_beside_its_anchor() {
    for (from, side) in [
        (Rect::new(600.0, 350.0, 700.0, 370.0), "right"),
        (Rect::new(1150.0, 350.0, 1250.0, 370.0), "left"),
    ] {
        let mut app = layout_app(ROOM, &[Vec2::new(300.0, 500.0)]);
        let screen = anchor_at(&mut app, "county:26163", from);
        let at = open_and_watch(&mut app, screen, 0, 30);
        let gap = match side {
            "right" => at.min.x - from.max.x,
            _ => from.min.x - at.max.x,
        };
        assert!(
            (gap - SPACE_4).abs() < 0.5,
            "to the {side} of the anchor: {at:?}"
        );
        assert!(inside_the_window(at, ROOM), "{side}: {at:?}");
    }
}

#[test]
fn a_box_whose_body_grows_one_update_late_is_never_drawn_over_its_anchor() {
    let mut app = layout_app(ROOM, &[Vec2::new(300.0, 100.0)]);
    app.world_mut().resource_mut::<LateBlock>().size = Some(Vec2::new(300.0, 100.0));
    let from = Rect::new(600.0, 660.0, 700.0, 680.0);
    let screen = anchor_at(&mut app, "county:26163", from);
    let at = open_and_watch(&mut app, screen, 0, 30);
    assert!(at.height() >= 200.0, "the box holds both blocks: {at:?}");
    assert!(
        (from.min.y - at.max.y - SPACE_4).abs() < 0.5,
        "above the anchor: {at:?}"
    );
}

/// Opens the box of a screen anchor, locks it, and puts a link in it. Returns the link.
fn link_in_a_locked_box(app: &mut App, from: Rect) -> Entity {
    let screen = anchor_at(app, "county:26163", from);
    open_and_watch(app, screen, 0, 12);
    lock_with_middle_click(app);
    let body = app.world().resource::<Seen>().bodies[0].body;
    let link = link_in(app, "class:lumpen", body, Vec2::new(100.0, 20.0));
    let root = boxes(app)[0].0;
    hover(app, screen, false);
    hover(app, root, true);
    link
}

#[test]
fn a_box_opened_from_a_link_in_a_box_does_not_cover_the_link() {
    // The first box stands near the bottom, so the box of its link has no room under it.
    let mut app = layout_app(ROOM, &[Vec2::new(200.0, 20.0), Vec2::new(300.0, 200.0)]);
    let link = link_in_a_locked_box(&mut app, Rect::new(600.0, 560.0, 700.0, 580.0));
    let at = open_and_watch(&mut app, link, 1, 30);
    let from = laid_out(&app, link);
    assert!(
        (from.min.y - at.max.y - SPACE_4).abs() < 0.5,
        "above the link: {at:?} against {from:?}"
    );
    assert!(inside_the_window(at, ROOM), "{at:?}");
}

#[test]
fn the_pointer_crosses_from_the_anchor_to_a_box_above_it_before_the_box_closes() {
    let mut app = layout_app(ROOM, &[Vec2::new(300.0, 200.0)]);
    let screen = anchor_at(
        &mut app,
        "county:26163",
        Rect::new(600.0, 660.0, 700.0, 680.0),
    );
    open_and_watch(&mut app, screen, 0, 12);
    let root = boxes(&mut app)[0].0;
    // Three updates of 50 ms over the step between the anchor and the box: under no box
    // and on no anchor, for less than the close delay.
    hover(&mut app, screen, false);
    run_for(&mut app, 3);
    hover(&mut app, root, true);
    run_for(&mut app, 20);
    assert_eq!(boxes(&mut app).len(), 1, "the box kept the pointer");
}

fn click_at(app: &mut App, entity: Entity, position: Vec2) {
    let camera = app.world_mut().spawn_empty().id();
    let location = Location {
        target: NormalizedRenderTarget::None {
            width: 1,
            height: 1,
        },
        position,
    };
    app.world_mut().trigger(PointerClick {
        entity,
        pointer: Pointer::new(PointerId::Mouse, location),
        button: PointerButton::Primary,
        hit: HitData::new(camera, 0.0, None, None),
        duration: Duration::from_millis(80),
        count: 1,
    });
    app.update();
}

/// A window so small that the box of a link fits on no side of the link. The link's box
/// then stands over the link. Returns the link's place and the body of its box.
fn box_over_its_link(app: &mut App) -> (Rect, Entity) {
    let link = link_in_a_locked_box(app, Rect::new(20.0, 100.0, 120.0, 120.0));
    hover(app, link, true);
    run_for(app, 30);
    let found = boxes(app);
    assert_eq!(found.len(), 2, "the link's box is open");
    let from = laid_out(app, link);
    let over = laid_out(app, found[1].0);
    assert!(drawn(app, found[1].0), "the link's box is drawn");
    assert!(
        !over.intersect(from).is_empty(),
        "the fixture leaves the box no place off its link: {over:?} against {from:?}"
    );
    (from, app.world().resource::<Seen>().bodies[1].body)
}

const SMALL_ROOM: UVec2 = UVec2::new(400, 300);
const SMALL_ROOM_BLOCKS: [Vec2; 2] = [Vec2::new(200.0, 20.0), Vec2::new(300.0, 250.0)];

#[test]
fn where_a_box_must_cover_its_link_a_click_on_the_link_still_asks_for_its_page() {
    let mut app = layout_app(SMALL_ROOM, &SMALL_ROOM_BLOCKS);
    let (from, body) = box_over_its_link(&mut app);
    // The pointer has not moved: it is where the link is, and the box is over it.
    click_at(&mut app, body, from.center());
    assert_eq!(
        app.world().resource::<Seen>().pages,
        vec![TooltipPageRequested {
            key: TooltipKey::new("class:lumpen"),
        }]
    );
    assert_eq!(boxes(&mut app).len(), 0, "the click closed every box");
}

#[test]
fn a_click_on_a_covering_box_away_from_its_link_asks_for_no_page() {
    let mut app = layout_app(SMALL_ROOM, &SMALL_ROOM_BLOCKS);
    let (from, body) = box_over_its_link(&mut app);
    click_at(&mut app, body, from.max + Vec2::splat(30.0));
    assert_eq!(app.world().resource::<Seen>().pages, Vec::new());
    assert_eq!(boxes(&mut app).len(), 2, "both boxes stay open");
}

/// Whether a box of `size` at `at` covers any of `from`.
fn covers(at: Vec2, size: Vec2, from: Rect) -> bool {
    !Rect::from_corners(at, at + size).intersect(from).is_empty()
}

#[test]
fn a_box_takes_the_first_side_of_its_anchor_that_has_room() {
    let room = Vec2::new(1000.0, 600.0);
    let size = Vec2::new(300.0, 200.0);
    for (from, expected, side) in [
        (
            Rect::new(100.0, 100.0, 180.0, 120.0),
            Vec2::new(100.0, 124.0),
            "under",
        ),
        (
            Rect::new(100.0, 500.0, 180.0, 520.0),
            Vec2::new(100.0, 296.0),
            "above",
        ),
        // Under and above, a box near the right edge is moved along the anchor's edge.
        (
            Rect::new(900.0, 100.0, 980.0, 120.0),
            Vec2::new(692.0, 124.0),
            "under, moved left",
        ),
    ] {
        let at = widget::box_place(from, size, room);
        assert_eq!(at, expected, "{side}");
        assert!(!covers(at, size, from), "{side}");
    }
    // A box too tall for the room under and above its anchor stands beside it.
    let tall = Vec2::new(300.0, 500.0);
    for (from, expected, side) in [
        (
            Rect::new(100.0, 290.0, 180.0, 310.0),
            Vec2::new(184.0, 92.0),
            "right",
        ),
        (
            Rect::new(900.0, 290.0, 980.0, 310.0),
            Vec2::new(596.0, 92.0),
            "left",
        ),
    ] {
        let at = widget::box_place(from, tall, room);
        assert_eq!(at, expected, "{side}");
        assert!(!covers(at, tall, from), "{side}");
    }
}

#[test]
fn a_box_covers_its_anchor_only_where_no_side_has_room() {
    let room = Vec2::new(400.0, 300.0);
    let size = Vec2::new(332.0, 282.0);
    let from = Rect::new(36.0, 160.0, 136.0, 180.0);
    let at = widget::box_place(from, size, room);
    assert!(covers(at, size, from), "no side of the anchor has room");
    assert!(at.x >= SPACE_8 && at.y >= SPACE_8, "{at:?}");
    assert!(
        at.x + size.x <= room.x - SPACE_8 && at.y + size.y <= room.y - SPACE_8,
        "the box is moved into the window: {at:?}"
    );
    // The same box in a window with room to the right leaves its anchor uncovered.
    let wide = Vec2::new(600.0, 300.0);
    let at = widget::box_place(from, size, wide);
    assert!(!covers(at, size, from));
}

#[test]
fn a_box_with_no_window_opens_under_its_anchor() {
    let from = Rect::new(600.0, 660.0, 700.0, 680.0);
    assert_eq!(
        widget::box_place(from, Vec2::new(300.0, 200.0), Vec2::INFINITY),
        Vec2::new(600.0, 684.0)
    );
}
