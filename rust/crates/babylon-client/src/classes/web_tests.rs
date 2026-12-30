//! The gates of a place, as they are named, ordered and drawn.

use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use babylon_persistence::observer_reader::{ClassRelation, CountyBooks};
use bevy::prelude::*;

use super::{Hung, WebOverlay, WebPart, WebRoot, WebTip, FRAME_GAP, LISTED};
use crate::atlas::CountyAtlas;
use crate::class_graph::read::{self, support as reading};
use crate::classes::labels::TurnKey;
use crate::classes::ties::{BothWays, Gate, People, Ties};
use crate::classes::ties_read::{self, TiesReading};
use crate::classes::{support, web, ClassesCommand};
use crate::navigation::{
    support as navigation, ClassesPlate, NavigationSnapshot as At, Perspective, Place,
};
use crate::selection::Selection;
use crate::tooltip::Span;
use crate::turn_money::{self, Money, PaidFor, TurnMoney};

fn county(code: &str) -> CountyGeoid {
    CountyGeoid::try_from(code).expect("a county")
}

fn gate(end: Option<&str>, money: u128) -> Gate {
    Gate {
        end: end.map(|end| end.parse::<EconomicLocation>().expect("a location")),
        money: BothWays {
            out: money,
            into: 0,
        },
        uses: vec![(
            PaidFor::Services(Some("Business services".into())),
            BothWays {
                out: money,
                into: 0,
            },
        )],
        goods: BothWays {
            out: 0,
            into: 2_500_000,
        },
    }
}

/// Wayne and Los Angeles on books of their own, Ingham's books with Eaton's in them.
fn books() -> CountyBooks {
    CountyBooks::of([
        (county("26163"), county("26163")),
        (county("06037"), county("06037")),
        (county("26065"), county("26065")),
        (county("26045"), county("26065")),
    ])
    .expect("the books")
}

fn wayne() -> Ties {
    Ties {
        place: county("26163"),
        books: books(),
        people: People::Here(vec![
            (ClassRelation::Proletariat, 900_000),
            (ClassRelation::LabourAristocracy, 0),
            (ClassRelation::LabourReserve, 100_000),
        ]),
        inside: 5_000_000,
        gates: vec![
            gate(None, 9_000_000),
            gate(Some("foreign:canada"), 8_000_000),
            gate(Some("county:26065"), 7_000_000),
            gate(Some("county:06037"), 6_000_000),
        ],
    }
}

fn atlas() -> CountyAtlas {
    CountyAtlas::parse(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../assets/map/county_atlas.bin"
    )))
    .expect("the atlas")
}

fn said(tip: &WebTip, ties: Option<&Ties>) -> String {
    let composed = web::compose(tip, ties, &atlas());
    let words = composed.lines.iter().flatten().map(|span| match span {
        Span::Words(words) | Span::Link { words, .. } => words.as_str(),
    });
    std::iter::once(composed.heading.as_str())
        .chain(words)
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_bearing_runs_as_a_clock_from_north() {
    let turn = |x, y| web::bearing(Vec2::ZERO, Vec2::new(x, y));
    assert!(turn(0.0, 1.0).abs() < 1e-6);
    assert!((turn(1.0, 0.0) - 0.25).abs() < 1e-6, "east");
    assert!((turn(0.0, -1.0) - 0.5).abs() < 1e-6, "south");
    assert!((turn(-1.0, 0.0) - 0.75).abs() < 1e-6, "west");
}

#[test]
fn places_of_the_country_stand_near_their_bearing_and_the_rest_keep_together() {
    let mut ties = wayne();
    ties.gates.extend([
        gate(Some("county:11001"), 5_000_000),
        gate(Some("county:26125"), 4_000_000),
    ]);
    let atlas = atlas();
    let ring = web::around(&ties, &atlas);
    let turn = |start: &str| {
        ring.iter()
            .find(|(gate, _)| web::gate_name(&ties, gate, &atlas).starts_with(start))
            .map(|(_, turn)| *turn)
            .expect("the gate")
    };
    // From Wayne, Washington lies southeast, Los Angeles west by south, and Ingham west by north.
    assert!((0.0..0.5).contains(&turn("Washington")), "{ring:?}");
    assert!((0.5..1.0).contains(&turn("Los Angeles")), "{ring:?}");
    assert!((0.5..1.0).contains(&turn("Ingham")), "{ring:?}");
    assert!(turn("Los Angeles") < turn("Ingham"));
    let apart = (turn("Canada") - turn("Companies")).abs();
    assert!(
        (apart.min(1.0 - apart) - 1.0 / 6.0).abs() < 1e-5,
        "{ring:?}"
    );
    let mut turns: Vec<f32> = ring.iter().map(|(_, turn)| *turn).collect();
    turns.sort_by(f32::total_cmp);
    assert!((turns[0] - 1.0 / 12.0).abs() < 1e-5, "{turns:?}");
    ties.gates.clear();
    assert_eq!(web::around(&ties, &atlas), []);
}

#[test]
fn a_gate_to_shared_books_names_every_county_in_them() {
    let ties = wayne();
    let words = said(&WebTip::Gate("county:26065".into()), Some(&ties));
    assert!(words.contains("One set of books for 2 counties"), "{words}");
    assert!(
        words.contains("Eaton") && words.contains("Ingham"),
        "{words}"
    );
    let words = said(&WebTip::Gate("county:06037".into()), Some(&ties));
    assert!(!words.contains("set of books"), "{words}");
}

#[test]
fn a_box_reads_the_web_on_screen_and_says_when_a_part_left() {
    let ties = wayne();
    let words = said(&WebTip::Middle, Some(&ties));
    assert!(words.contains("900,000 people"), "{words}");
    assert!(!words.contains(": 0 people"), "{words}");
    for (tip, web) in [
        (WebTip::Middle, None),
        (WebTip::Gate("county:17031".into()), Some(&ties)),
    ] {
        assert!(said(&tip, web).starts_with("Not in this reading"));
    }
}

#[test]
fn a_gate_says_what_its_money_is_for_and_why_goods_come_without_any() {
    let ties = wayne();
    let atlas = atlas();
    let ring = web::around(&ties, &atlas);
    let (canada, _) = ring
        .iter()
        .find(|(gate, _)| web::gate_name(&ties, gate, &atlas) == "Canada")
        .expect("the gate");
    let lines = web::glance(canada);
    assert_eq!(lines, ["Money out $8, services", "Goods in 2 tonnes"]);
    let words = said(&WebTip::Gate("foreign:canada".into()), Some(&ties));
    assert!(
        words.contains("For services (business services): $8 out"),
        "{words}"
    );
    assert!(words.contains("paid for when they arrive"), "{words}");
    let words = said(&WebTip::Gate(String::new()), Some(&ties));
    assert!(words.contains("for all its workplaces"), "{words}");
    let mut empty = canada.clone();
    empty.money = BothWays::default();
    empty.goods = BothWays::default();
    assert_eq!(
        web::glance(&empty),
        ["No money either way", "No goods sent either way"]
    );
}

#[test]
fn a_web_without_its_people_yet_says_nothing_of_them() {
    let mut ties = wayne();
    ties.people = People::Awaited;
    assert_eq!(web::people(&ties).len(), 0);
    assert!(!said(&WebTip::Middle, Some(&ties)).contains("people"));
    ties.people = People::Unread("The game keeps them for two turns.".into());
    assert!(said(&WebTip::Middle, Some(&ties)).contains("for two turns"));
}

#[test]
fn the_list_of_the_others_sums_what_it_does_not_name() {
    let mut ties = wayne();
    ties.gates = (0..30)
        .map(|_| gate(Some("county:06037"), 1_000_000))
        .collect();
    let composed = web::compose(&WebTip::Rest, Some(&ties), &atlas());
    assert_eq!(composed.lines.len(), LISTED + 1);
    let words = said(&WebTip::Rest, Some(&ties));
    assert!(words.contains("And 8 more, with $8"), "{words}");
}

#[test]
fn every_tip_reads_back_from_its_key() {
    for tip in [
        WebTip::Gate("county:26125".into()),
        WebTip::Gate(String::new()),
        WebTip::Rest,
        WebTip::Middle,
        WebTip::HowTo,
    ] {
        assert_eq!(WebTip::from_key(&tip.key()), Some(tip));
    }
}

#[test]
fn goods_are_told_by_their_weight() {
    assert_eq!(web::weight(0), "none");
    assert_eq!(web::weight(999_999), "under a tonne");
    assert_eq!(web::weight(1_000_000), "1 tonne");
    assert_eq!(web::weight(12_345_000_000), "12,345 tonnes");
}

#[test]
fn a_class_with_nobody_has_no_ball_and_the_largest_stands_first() {
    let balls = web::people(&wayne());
    assert_eq!(balls.len(), 2);
    assert_eq!(balls[0].0, ClassRelation::Proletariat);
    assert!(balls[0].2 > balls[1].2);
}

#[test]
fn a_name_hangs_away_from_the_middle_and_stays_in_the_frame() {
    let (middle, size, bounds) = (
        Vec2::new(500.0, 300.0),
        Vec2::new(100.0, 40.0),
        Vec2::new(1000.0, 600.0),
    );
    let right = web::name_corner(Vec2::new(800.0, 300.0), middle, size, true, bounds);
    assert!(right.x > 800.0 && (right.y - 280.0).abs() < 1.0, "{right}");
    let above = web::name_corner(Vec2::new(500.0, 100.0), middle, size, true, bounds);
    assert!(above.y + size.y < 100.0, "{above}");
    let edge = web::name_corner(Vec2::new(995.0, 595.0), middle, size, true, bounds);
    assert_eq!(edge, bounds - size - Vec2::splat(FRAME_GAP));
}

#[test]
fn a_gate_wears_the_short_name_and_says_how_many_share_its_books() {
    let (ties, atlas) = (wayne(), atlas());
    let label = |end| web::gate_label(&ties, &gate(end, 1), &atlas);
    assert_eq!(
        label(Some("county:26065")),
        ("Ingham County, MI".into(), Some("and 1 more county".into()))
    );
    assert_eq!(
        label(Some("county:06037")),
        ("Los Angeles County, CA".into(), None)
    );
    assert_eq!(label(None), ("Companies in many places".into(), None));
}

#[test]
fn names_move_off_each_other_and_off_the_words_in_the_corners() {
    let at = |x: f32, y: f32| Rect::new(x, y, x + 200.0, y + 60.0);
    let bounds = Vec2::new(1300.0, 600.0);
    let title = Rect::new(30.0, 30.0, 400.0, 100.0);
    let mut names = [
        at(500.0, 80.0),
        at(560.0, 90.0),
        at(300.0, 80.0),
        at(900.0, 300.0),
    ];
    web::apart(&mut names, &[title], bounds);
    assert_eq!(names[3], at(900.0, 300.0), "a name alone stays");
    for (one, name) in names.iter().enumerate() {
        assert!((name.size() - Vec2::new(200.0, 60.0)).abs().max_element() < 0.01);
        assert!(name.intersect(title).is_empty(), "{name:?}");
        for other in &names[..one] {
            assert!(name.intersect(*other).is_empty(), "{name:?} {other:?}");
        }
    }
}

/// The workspace at period 1 in this view, on the side of the ties.
fn at_the_ties(view: Perspective, ties: Option<Ties>) -> App {
    let mut app = support::app();
    app.insert_resource(atlas());
    reading::observe(&mut app, 1);
    app.update();
    navigation::put_at(&mut app, At::in_game_at(Place::MAP));
    navigation::view(&mut app, view);
    reading::observe(&mut app, 1);
    if let Some(ties) = ties {
        let world = app.world();
        let key = turn_money::wanted(world.resource(), world.resource())
            .and_then(Result::ok)
            .expect("the plate asks for a period");
        let of = ties_read::at(&key, read::wayne());
        app.insert_resource(TurnMoney::read(Some(key), Ok(Money::default())));
        app.insert_resource(TiesReading::of(of, Ok(ties)));
    }
    send(&mut app, ClassesCommand::Web(read::wayne()));
    app
}

fn send(app: &mut App, command: ClassesCommand) {
    app.world_mut()
        .resource_mut::<Messages<ClassesCommand>>()
        .write(command);
    for _ in 0..4 {
        app.update();
    }
}

fn count<C: Component>(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query::<&C>().iter(world).count()
}

#[test]
fn the_web_opens_from_the_map_and_draws_each_gate_once() {
    let mut app = at_the_ties(Perspective::FullObserver, Some(wayne()));
    assert_eq!(
        *app.world().resource::<State<ClassesPlate>>().get(),
        ClassesPlate::Ties
    );
    // Four gates and the middle have names; one key turns the plate.
    assert_eq!(count::<Hung>(&mut app), 5);
    assert_eq!(count::<TurnKey>(&mut app), 1);
    // The plate's two meshes, two balls, and three posts and two lines for each gate.
    assert_eq!(count::<WebPart>(&mut app), 2 + 2 + 4 * 5);
    let world = app.world_mut();
    let shown = *world
        .query_filtered::<&Visibility, With<WebRoot>>()
        .single(world)
        .expect("one root");
    assert_eq!(shown, Visibility::Inherited);
}

#[test]
fn the_known_only_view_says_why_there_is_no_web() {
    let mut app = at_the_ties(Perspective::PlayerKnowledge, None);
    assert_eq!(count::<WebOverlay>(&mut app), 1);
    assert_eq!(count::<Hung>(&mut app), 0);
    let words = app.world().resource::<TiesReading>().words();
    assert!(words.is_some_and(|words| words.contains("doesn't know")));
}

#[test]
fn turning_the_plate_leaves_the_player_where_they_stand() {
    let mut app = at_the_ties(Perspective::FullObserver, Some(wayne()));
    send(&mut app, ClassesCommand::Web(county("06037")));
    assert!(app.world().resource::<Selection>().is_in(county("06037")));
    send(&mut app, ClassesCommand::Turn);
    assert_eq!(
        *app.world().resource::<State<ClassesPlate>>().get(),
        ClassesPlate::Economy
    );
    assert!(app.world().resource::<Selection>().is_in(county("06037")));
}
