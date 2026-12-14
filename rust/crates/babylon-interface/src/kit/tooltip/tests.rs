//! The tooltip widget in an app: boxes spawn, lock, nest and ask for pages.

use std::time::Duration;

use bevy::camera::NormalizedRenderTarget;
use bevy::input::mouse::MouseButtonInput;
use bevy::input::ButtonState;
use bevy::math::Vec2;
use bevy::picking::backend::HitData;
use bevy::picking::events::{Pointer, PointerClick};
use bevy::picking::hover::Hovered;
use bevy::picking::pointer::{Location, PointerButton, PointerId};
use bevy::prelude::{
    App, ChildOf, Entity, IntoScheduleConfigs, MessageReader, MouseButton, Node, ResMut, Resource,
    Update, With,
};
use bevy::time::{TimePlugin, TimeUpdateStrategy};
use bevy::ui::GlobalZIndex;

use super::{
    AnchorReach, TooltipAnchor, TooltipBodyRequested, TooltipBox, TooltipKey, TooltipPageRequested,
    TooltipState, TooltipSystems,
};
use crate::kit::cut_part::PartState;
use crate::kit::plate::Plate;
use crate::kit::test_support;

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
