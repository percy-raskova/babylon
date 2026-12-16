//! The tooltips of the class hypergraph: their keys, what each composes from the scene, and
//! the way from a label to the wiki page of its class, with the mouse.

use std::time::Duration;

use babylon_interface::kit::{TooltipAnchor, TooltipBox, TooltipKey};
use babylon_persistence::observer_reader::{ClassRelation, ObserverEconomyReader};
use babylon_persistence::ArchivePageRef;
use bevy::camera::NormalizedRenderTarget;
use bevy::picking::backend::{HitData, PointerHits};
use bevy::picking::pointer::{
    Location, PointerAction, PointerButton, PointerId, PointerInput, PointerLocation,
};
use bevy::picking::{InteractionPlugin, PickingPlugin};
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;

use super::Tip;
use crate::class_graph::read::support as reading;
use crate::class_graph::read::{Answer, ClassGraphKey};
use crate::classes::mapping::{self, fixture, ClassScene};
use crate::classes::support;
use crate::navigation::{
    support as navigation, MapRail, NavigationSnapshot as At, Perspective, Place,
};
use crate::tooltip::{Composed, Span};
use crate::wiki::nav::WikiPageRequested;

const ARISTOCRACY: ClassRelation = ClassRelation::LabourAristocracy;

fn scene() -> ClassScene {
    ClassScene::of(&fixture::wayne_graph())
}

fn class_tip(relation: ClassRelation) -> Tip {
    Tip::Node(mapping::class_id(relation))
}

/// The id of the node the scene names `name`.
fn node_named(scene: &ClassScene, name: &str) -> String {
    scene
        .nodes
        .iter()
        .find(|node| node.name == name)
        .unwrap_or_else(|| panic!("the fixture scene holds no node named {name}"))
        .id
        .clone()
}

/// Each line of a composed tooltip as text.
fn shown(composed: &Composed) -> Vec<String> {
    composed
        .lines
        .iter()
        .map(|spans| {
            spans
                .iter()
                .map(|span| match span {
                    Span::Words(words) | Span::Link { words, .. } => words.as_str(),
                })
                .collect()
        })
        .collect()
}

/// The key of each link of a composed tooltip, in order.
fn links(composed: &Composed) -> Vec<TooltipKey> {
    composed
        .lines
        .iter()
        .flatten()
        .filter_map(|span| match span {
            Span::Link { key, .. } => Some(key.clone()),
            Span::Words(_) => None,
        })
        .collect()
}

#[test]
fn every_tip_survives_its_key() {
    let mut tips = vec![
        class_tip(ARISTOCRACY),
        Tip::Node("workforce:manufacturing:in-county".into()),
    ];
    tips.extend(ClassRelation::ALL.map(Tip::Page));
    for tip in tips {
        assert_eq!(Tip::from_key(&tip.key()), Some(tip.clone()), "{tip:?}");
    }
    for foreign in [
        "organizer/county",
        "classes/node/",
        "classes/page/no-such-class",
    ] {
        assert_eq!(Tip::from_key(&TooltipKey::new(foreign)), None, "{foreign}");
    }
}

#[test]
fn a_class_lists_whom_it_shares_households_with_and_links_its_wiki_page() {
    let scene = scene();
    let composed = super::compose(&class_tip(ARISTOCRACY), Some(&scene));
    assert_eq!(composed.heading, "Labour aristocracy");
    assert_eq!(
        shown(&composed),
        vec![
            "300,000 persons",
            "Works in Manufacturing \u{b7} in county: 25,000 households",
            "Holds a claim on forge-motor: 500 households",
            "Its record: the wiki page",
        ]
    );
    assert_eq!(
        links(&composed),
        vec![
            Tip::Node(node_named(&scene, "Manufacturing \u{b7} in county")).key(),
            Tip::Node(node_named(&scene, "forge-motor")).key(),
            Tip::Page(ARISTOCRACY).key(),
        ]
    );
}

#[test]
fn a_workforce_group_lists_its_classes_and_links_each_class() {
    let scene = scene();
    let group = node_named(&scene, "Manufacturing \u{b7} in county");
    let composed = super::compose(&Tip::Node(group), Some(&scene));
    assert_eq!(composed.heading, "Manufacturing \u{b7} in county");
    let lines = shown(&composed);
    assert_eq!(lines[0], "90,000 employed");
    assert!(
        lines.contains(&"Shares households with Labour aristocracy: 25,000 households".to_owned()),
        "{lines:?}"
    );
    assert!(
        links(&composed).contains(&class_tip(ARISTOCRACY).key()),
        "each class of the group links its own tooltip"
    );
    assert!(
        links(&composed)
            .iter()
            .all(|key| matches!(Tip::from_key(key), Some(Tip::Node(_)))),
        "a group has no page of its own"
    );
}

#[test]
fn a_tip_the_scene_does_not_hold_says_so_and_shows_no_value() {
    let scene = scene();
    for composed in [
        super::compose(&Tip::Node("class:no-such".into()), Some(&scene)),
        super::compose(&class_tip(ARISTOCRACY), None),
    ] {
        assert_eq!(composed.heading, "Not in this reading");
        let text = shown(&composed).join("\n");
        assert!(
            !text.bytes().any(|byte| byte.is_ascii_digit()),
            "no value shows: {text}"
        );
        assert_eq!(links(&composed), vec![]);
    }
}

#[test]
fn only_a_class_has_a_page() {
    let scene = scene();
    assert_eq!(class_tip(ARISTOCRACY).page(Some(&scene)), Some(ARISTOCRACY));
    assert_eq!(Tip::Page(ARISTOCRACY).page(None), Some(ARISTOCRACY));
    let group = Tip::Node(node_named(&scene, "Manufacturing \u{b7} in county"));
    assert_eq!(group.page(Some(&scene)), None);
    assert_eq!(
        class_tip(ARISTOCRACY).page(None),
        None,
        "a node is a class only in a scene that holds it"
    );
}

// ---- The workspace under its own plugins, with Bevy's own pointer pipeline ----

#[expect(
    clippy::unnecessary_wraps,
    reason = "the function stands in for the read, which can refuse"
)]
fn wayne(_: Option<ObserverEconomyReader>, _: &ClassGraphKey) -> Answer {
    Ok(fixture::wayne_graph())
}

/// Every wiki page asked for, copied in the frame that asked.
#[derive(Resource, Default)]
struct PagesAsked(Vec<WikiPageRequested>);

fn record_pages(mut asked: ResMut<PagesAsked>, mut pages: MessageReader<WikiPageRequested>) {
    asked.0.extend(pages.read().cloned());
}

fn mouse_location() -> Location {
    Location {
        target: NormalizedRenderTarget::None {
            width: 1,
            height: 1,
        },
        position: Vec2::ZERO,
    }
}

/// The workspace in the full view at period 1 with the Wayne graph drawn, frames of 50 ms,
/// and Bevy's own picking with a mouse pointer. A test supplies only the hit under the mouse.
fn workspace() -> App {
    let mut app = support::app();
    app.add_plugins((PickingPlugin, InteractionPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            50,
        )))
        .init_resource::<PagesAsked>()
        .add_systems(Last, record_pages);
    app.world_mut()
        .spawn((PointerId::Mouse, PointerLocation::new(mouse_location())));
    reading::read_with(&mut app, wayne);
    reading::observe(&mut app, 1);
    app.update();
    navigation::put_at(&mut app, At::in_game_at(Place::CLASSES));
    reading::settle(&mut app);
    for _ in 0..3 {
        app.update();
    }
    app
}

/// One update with the mouse over `over`, or over nothing, and a button action if any.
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

/// The entity that anchors the tooltip of `key`, if one is spawned.
fn anchor_of(app: &mut App, key: &TooltipKey) -> Option<Entity> {
    let world = app.world_mut();
    world
        .query::<(Entity, &TooltipAnchor)>()
        .iter(world)
        .find_map(|(entity, anchor)| (&anchor.0 == key).then_some(entity))
}

fn boxes(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query::<&TooltipBox>().iter(world).count()
}

/// Every word under the open boxes.
fn box_text(app: &mut App) -> String {
    let world = app.world_mut();
    let roots: Vec<Entity> = world
        .query_filtered::<Entity, With<TooltipBox>>()
        .iter(world)
        .collect();
    let mut text = String::new();
    let mut pending = roots;
    while let Some(entity) = pending.pop() {
        if let Some(shown) = world.get::<Text>(entity) {
            text.push_str(&shown.0);
            text.push('\n');
        }
        if let Some(children) = world.get::<Children>(entity) {
            pending.extend(children.iter());
        }
    }
    text
}

#[test]
fn the_mouse_goes_from_a_class_label_to_the_wiki_page_of_the_class() {
    let mut app = workspace();
    let label = anchor_of(&mut app, &class_tip(ARISTOCRACY).key())
        .expect("the label of the class anchors the tooltip of its node");
    // The pointer rests on the label: its box opens, then locks.
    for _ in 0..24 {
        mouse_frame(&mut app, Some(label), None);
    }
    assert_eq!(boxes(&mut app), 1, "the label's box is open");
    let text = box_text(&mut app);
    assert!(text.contains("Labour aristocracy"), "{text}");
    assert!(text.contains("25,000 households"), "{text}");

    let link = anchor_of(&mut app, &Tip::Page(ARISTOCRACY).key())
        .expect("the box links the wiki page of the class");
    for _ in 0..4 {
        mouse_frame(&mut app, Some(link), None);
    }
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
    for _ in 0..4 {
        mouse_frame(&mut app, None, None);
    }

    let asked = &app.world().resource::<PagesAsked>().0;
    assert_eq!(asked.len(), 1, "the click asked for one page: {asked:?}");
    let target = &asked[0].target;
    assert_eq!(
        target.subject(),
        &ArchivePageRef::class("26163", ARISTOCRACY).expect("a class identity")
    );
    assert_eq!(target.label(), Some("Labour aristocracy of Wayne County"));
    assert_eq!(
        navigation::position(&app),
        At::in_game_at(Place::Map(MapRail::Dossier)),
        "the page is a panel of the map's dossier rail"
    );
    assert_eq!(boxes(&mut app), 0, "no box stays open over the page");
}

#[test]
fn no_box_of_the_full_view_stays_open_in_the_known_only_view() {
    let mut app = workspace();
    let label = anchor_of(&mut app, &class_tip(ARISTOCRACY).key())
        .expect("the label of the class anchors the tooltip of its node");
    for _ in 0..24 {
        mouse_frame(&mut app, Some(label), None);
    }
    assert_eq!(boxes(&mut app), 1, "the label's box is open and locked");
    assert!(box_text(&mut app).contains("300,000 persons"));
    let root = {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<TooltipBox>>()
            .single(world)
            .expect("one box")
    };
    // The pointer rests inside the locked box while the player turns to the known-only view.
    mouse_frame(&mut app, Some(root), None);
    navigation::view(&mut app, Perspective::PlayerKnowledge);
    for _ in 0..6 {
        let over = app.world().get_entity(root).is_ok().then_some(root);
        mouse_frame(&mut app, over, None);
    }
    assert_eq!(boxes(&mut app), 0, "the box left with the full view");
    assert_eq!(box_text(&mut app), "");
    assert_eq!(
        anchor_of(&mut app, &class_tip(ARISTOCRACY).key()),
        None,
        "the labels leave with the full view, and their anchors with them"
    );
}
