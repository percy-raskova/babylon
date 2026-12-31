//! The tooltips of the class hypergraph: their keys, what each composes from the scene, and
//! the way from a label to the wiki page of its class, with the mouse.

use std::time::Duration;

use babylon_interface::kit::{TooltipAnchor, TooltipBox, TooltipKey};
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_persistence::observer_reader::{
    ClassLink, ClassLinkTarget, ClassRelation, CountyClassGraph, WorkforceGroup, WorkforceGroupKey,
    WorkplacePlacement,
};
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
use crate::class_graph::read::{Access, Answer, ClassGraph, ClassGraphKey};
use crate::classes::mapping::{self, fixture, ClassScene};
use crate::classes::support;
use crate::navigation::{
    support as navigation, MapRail, NavigationSnapshot as At, Perspective, Place,
};
use crate::tooltip::{Composed, Span};
use crate::wiki::card::CardOutcome;
use crate::wiki::cards::class_ties;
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
    tips.push(Tip::Arrows);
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
fn the_box_of_the_arrows_tells_every_line_the_scene_has_on_them() {
    let scene = scene();
    let told = shown(&super::compose(&Tip::Arrows, Some(&scene)));
    let lines = scene.flows_note().expect("the fixture draws arrows");
    assert_eq!(told.join("\n"), lines);
    assert_eq!(Tip::Arrows.page(Some(&scene)), None, "it has no page");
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
            "25,000 household groups work in Manufacturing \u{b7} in county",
            "500 household groups hold a claim on forge-motor",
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
        lines.contains(&"25,000 household groups shared with Labour aristocracy".to_owned()),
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

// ---- Fault 15 of the play check: a box that fits the window, and what a count counts ----

const PROLETARIAT: ClassRelation = ClassRelation::Proletariat;

fn tie(class: ClassRelation, target: ClassLinkTarget, households: u64) -> ClassLink {
    ClassLink {
        class,
        target,
        households,
    }
}

/// The Wayne graph with the proletariat tied to five workforce groups, one named owner and
/// the other owners: seven ties, three of them of seven household groups each.
fn many_ties() -> CountyClassGraph {
    let mut graph = fixture::wayne_graph();
    for (function, households) in [
        (EconomicFunction::Food, 7),
        (EconomicFunction::Extraction, 9),
        (EconomicFunction::BusinessServices, 7),
    ] {
        let key = WorkforceGroupKey {
            function: Some(function),
            placement: WorkplacePlacement::InCounty,
        };
        graph.workforces.push(WorkforceGroup {
            key,
            workplaces: 1,
            households,
            employed: households,
            left_out: 0,
            hours: 0,
            wages_micros: 0,
        });
        graph.links.push(tie(
            PROLETARIAT,
            ClassLinkTarget::Workforce(key),
            households,
        ));
    }
    graph.links.push(tie(
        PROLETARIAT,
        ClassLinkTarget::Owner("forge-motor".into()),
        7,
    ));
    graph
        .links
        .push(tie(PROLETARIAT, ClassLinkTarget::OtherOwners, 2));
    graph
}

#[test]
fn a_class_with_many_ties_shows_its_four_strongest_then_how_many_more_then_its_wiki_page() {
    let graph = many_ties();
    let scene = ClassScene::of(&graph);
    let composed = super::compose(&class_tip(PROLETARIAT), Some(&scene));
    assert_eq!(
        shown(&composed),
        vec![
            "1,200,000 persons",
            "60,000 household groups work in Manufacturing \u{b7} in county",
            "30,000 household groups work in Household services \u{b7} outside county",
            "9 household groups work in Extraction \u{b7} in county",
            // Three ties count seven: the first in the scene's order stands for them.
            "7 household groups work in Food \u{b7} in county",
            "And 3 more ties. The wiki page lists every one.",
            "Its record: the wiki page",
        ]
    );
    assert_eq!(
        links(&composed).last(),
        Some(&Tip::Page(PROLETARIAT).key()),
        "the box ends with the way to the wiki page"
    );
    // The page does list every one: the card of the class's ties has a row for each.
    let CardOutcome::Rows(rows) = class_ties::compose(PROLETARIAT, &graph) else {
        panic!("the class has ties");
    };
    assert_eq!(rows.len(), 4 + 3);
}

#[test]
fn a_class_with_one_tie_over_four_shows_them_all() {
    let mut graph = many_ties();
    graph.links.retain(|link| {
        link.class != PROLETARIAT
            || !matches!(
                link.target,
                ClassLinkTarget::Owner(_) | ClassLinkTarget::OtherOwners
            )
    });
    let scene = ClassScene::of(&graph);
    let lines = shown(&super::compose(&class_tip(PROLETARIAT), Some(&scene)));
    assert_eq!(lines.len(), 1 + 5 + 1, "{lines:?}");
    assert!(
        lines.iter().all(|line| !line.contains("more")),
        "a line that stands for one tie saves no room: {lines:?}"
    );
}

#[test]
fn a_group_many_classes_share_shows_the_four_strongest_and_how_many_more() {
    let mut graph = fixture::wayne_graph();
    graph.classes[5].households = 3;
    for (class, households) in [
        (ClassRelation::Lumpen, 40),
        (ClassRelation::Ownership, 40),
        (ClassRelation::PublicRevenue, 3),
    ] {
        graph.links.push(tie(
            class,
            ClassLinkTarget::Workforce(fixture::MAKING),
            households,
        ));
    }
    let scene = ClassScene::of(&graph);
    let group = node_named(&scene, "Manufacturing \u{b7} in county");
    let composed = super::compose(&Tip::Node(group), Some(&scene));
    assert_eq!(
        shown(&composed),
        vec![
            "90,000 employed",
            "60,000 household groups shared with Proletariat",
            "25,000 household groups shared with Labour aristocracy",
            "5,000 household groups shared with Labour reserve",
            // Two classes share forty: the first in class order stands for them.
            "40 household groups shared with Lumpen",
            "And 2 more classes. Each class's wiki page lists its own ties.",
        ]
    );
}

#[test]
fn one_household_group_takes_the_singular() {
    let mut graph = fixture::wayne_graph();
    for link in &mut graph.links {
        if link.class == ARISTOCRACY {
            link.households = 1;
        }
    }
    let scene = ClassScene::of(&graph);
    let lines = shown(&super::compose(&class_tip(ARISTOCRACY), Some(&scene)));
    assert_eq!(
        lines[1..3],
        [
            "1 household group works in Manufacturing \u{b7} in county",
            "1 household group holds a claim on forge-motor",
        ]
    );
}

/// Every tip of the scene: each node's, and each class's page.
fn every_tip(scene: &ClassScene) -> Vec<Composed> {
    scene
        .nodes
        .iter()
        .map(|node| Tip::Node(node.id.clone()))
        .chain(ClassRelation::ALL.map(Tip::Page))
        .map(|tip| super::compose(&tip, Some(scene)))
        .collect()
}

#[test]
fn no_piece_that_can_wrap_onto_a_line_of_its_own_starts_with_punctuation() {
    let scene = ClassScene::of(&many_ties());
    for composed in every_tip(&scene) {
        for spans in &composed.lines {
            // The pieces of a line wrap as wholes, so each piece after the first can open a
            // line of the box.
            for span in spans.iter().skip(1) {
                let (Span::Words(words) | Span::Link { words, .. }) = span;
                assert!(
                    words.starts_with(char::is_alphanumeric),
                    "{:?} can open a line of the box {:?}",
                    words,
                    composed.heading
                );
            }
        }
    }
}

#[test]
fn every_count_of_households_a_tip_shows_is_named_as_household_groups() {
    let scene = ClassScene::of(&many_ties());
    for composed in every_tip(&scene) {
        for line in shown(&composed) {
            assert!(
                !line.replace("household group", "").contains("household"),
                "the reader counts household groups, and the box {:?} says: {line}",
                composed.heading
            );
        }
    }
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

#[test]
fn a_class_of_the_public_reading_shows_its_ties_and_no_page() {
    let scene = ClassScene::of_public(&fixture::wayne_public());
    for node in &scene.nodes {
        let tip = Tip::Node(node.id.clone());
        let composed = super::compose(&tip, Some(&scene));
        assert_eq!(composed.heading, node.name);
        assert_eq!(tip.page(Some(&scene)), None, "{} opens no page", node.name);
        let text = shown(&composed).join("\n");
        assert!(!text.contains("wiki page"), "{text}");
        assert!(
            links(&composed)
                .iter()
                .all(|key| matches!(Tip::from_key(key), Some(Tip::Node(_)))),
            "{text}"
        );
    }
    assert_eq!(Tip::Page(ARISTOCRACY).page(Some(&scene)), None);
}

// ---- The workspace under its own plugins, with Bevy's own pointer pipeline ----

#[expect(
    clippy::unnecessary_wraps,
    reason = "the function stands in for the read, which can refuse"
)]
fn wayne(_: Access, _: &ClassGraphKey) -> Answer {
    Ok(ClassGraph::Full(Box::new(fixture::wayne_graph())).into())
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
    support::turn_to_the_body(&mut app);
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
    assert!(text.contains("25,000 household groups"), "{text}");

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
