//! The drawn side of the plate: what it spawns from a reading, and when it holds its tongue.

use babylon_interface::kit::missing_state::MissingState;
use babylon_persistence::identity::CampaignId;
use babylon_persistence::observer_reader::{
    ClassOrientation, CountyClassGraph, ObserverEconomyReader,
};
use bevy::prelude::*;
use uuid::Uuid;

use super::{
    PartName, ParticleBall, PullLine, StandingModel, StandingTip, TailLine, TieLine, WellsRoot,
    READING,
};
use crate::class_graph::read::support as reading;
use crate::class_graph::read::{Answer, ClassGraph, ClassGraphKey};
use crate::class_layout::NodeKind;
use crate::classes::labels::{ClassesOverlay, LabelBox, TurnKey};
use crate::classes::mapping::fixture;
use crate::classes::standing::tests as plates;
use crate::classes::standing::{BodyKind, Side, Standing, WellKind, DEEPEST, PLATE_REACH};
use crate::classes::{support, survival, wells, ClassesCommand};
use crate::navigation::{
    support as navigation, ClassesPlate, NavigationSnapshot as At, Perspective, Place,
};
use crate::observer_theme as theme;
use crate::tooltip::{Composed, Span};

/// The county of [`plates::county`]; from period 2 on, ten of its people have turned to fascism.
#[expect(
    clippy::unnecessary_wraps,
    reason = "the function stands in for the read, which can refuse"
)]
fn wayne(_: Option<ObserverEconomyReader>, key: &ClassGraphKey) -> Answer {
    Ok(match key.turn.context.perspective {
        Perspective::FullObserver => ClassGraph::Full(Box::new(if key.turn.context.tick < 2 {
            plates::county()
        } else {
            later()
        })),
        Perspective::PlayerKnowledge => ClassGraph::Public(fixture::wayne_public()),
    })
}

fn later() -> CountyClassGraph {
    let mut graph = plates::county();
    graph.groups[0].orientation = ClassOrientation {
        liberal: 65,
        fascist: 10,
        stranded: 25,
        ..ClassOrientation::default()
    };
    graph
}

fn draw(app: &mut App) {
    reading::settle(app);
    for _ in 0..3 {
        app.update();
    }
}

/// The workspace at period 1 in this view, with its plate turned.
fn turned_in(view: Perspective) -> App {
    let mut app = support::app();
    reading::read_with(&mut app, wayne);
    reading::observe(&mut app, 1);
    app.update();
    navigation::put_at(&mut app, At::in_game_at(Place::MAP));
    navigation::view(&mut app, view);
    reading::observe(&mut app, 1);
    navigation::show(&mut app, Place::CLASSES);
    draw(&mut app);
    turn(&mut app);
    app
}

fn turn(app: &mut App) {
    app.world_mut()
        .resource_mut::<Messages<ClassesCommand>>()
        .write(ClassesCommand::Turn);
    for _ in 0..3 {
        app.update();
    }
}

fn count<C: Component>(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query::<&C>().iter(world).count()
}

fn shown<C: Component>(app: &mut App) -> Visibility {
    let world = app.world_mut();
    *world
        .query_filtered::<&Visibility, With<C>>()
        .single(world)
        .expect("one entity")
}

fn lines(composed: &Composed) -> Vec<String> {
    composed
        .lines
        .iter()
        .flatten()
        .map(|span| match span {
            Span::Words(words) | Span::Link { words, .. } => words.clone(),
        })
        .collect()
}

#[test]
fn turning_the_plate_trades_one_picture_for_the_other() {
    let mut app = turned_in(Perspective::FullObserver);
    assert_eq!(
        *app.world().resource::<State<ClassesPlate>>().get(),
        ClassesPlate::Standing
    );
    assert_eq!(shown::<WellsRoot>(&mut app), Visibility::Inherited);
    assert_eq!(
        shown::<crate::classes::scene::GraphRoot>(&mut app),
        Visibility::Hidden
    );
    assert_eq!(count::<ClassesOverlay>(&mut app), 0);
    assert_eq!(count::<TurnKey>(&mut app), 1, "the way on shows");
    turn(&mut app);
    assert_eq!(
        *app.world().resource::<State<ClassesPlate>>().get(),
        ClassesPlate::Ties
    );
    assert_eq!(shown::<WellsRoot>(&mut app), Visibility::Hidden);
    assert_eq!(count::<PartName>(&mut app), 0);
    turn(&mut app);
    assert_eq!(count::<ClassesOverlay>(&mut app), 1);
    assert_eq!(count::<TurnKey>(&mut app), 1);
}

#[test]
fn each_part_of_the_reading_is_drawn_once_and_nothing_else_is() {
    let mut app = turned_in(Perspective::FullObserver);
    // One group stands on two sides. The third was read nowhere, so it has no ball, and its lack is
    // said in words.
    assert_eq!(count::<ParticleBall>(&mut app), 3);
    assert_eq!(count::<PullLine>(&mut app), 2);
    assert_eq!(count::<TieLine>(&mut app), 1);
    assert_eq!(count::<TailLine>(&mut app), 0, "no period before was read");
    // Three wells and the stranded, four bodies, and a name for each ball.
    assert_eq!(count::<PartName>(&mut app), 11);
}

#[test]
fn a_tail_shows_only_the_group_whose_people_changed_sides() {
    let mut app = turned_in(Perspective::FullObserver);
    reading::observe(&mut app, 2);
    draw(&mut app);
    let world = app.world_mut();
    let tails: Vec<(usize, Side)> = world
        .query::<&TailLine>()
        .iter(world)
        .map(|tail| (tail.particle, tail.to))
        .collect();
    assert_eq!(tails, [(0, Side::Well(WellKind::Fascism))]);
    assert_eq!(count::<ParticleBall>(&mut app), 4, "the parts are replaced");
    let model = app.world().resource::<StandingModel>();
    let said = wells::compose(&StandingTip::Group("lower".into()), model, true);
    assert!(
        lines(&said).contains(
            &"Fascism gained 10 of them this turn, and going along lost the most".to_owned()
        ),
        "{said:?}"
    );
}

#[test]
fn the_known_only_view_shows_words_and_no_figure() {
    let mut app = turned_in(Perspective::PlayerKnowledge);
    assert_eq!(shown::<WellsRoot>(&mut app), Visibility::Hidden);
    assert_eq!(count::<PartName>(&mut app), 0);
    assert_eq!(count::<MissingState>(&mut app), 1);
    let world = app.world_mut();
    let texts: Vec<String> = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.clone())
        .collect();
    assert!(texts.contains(&survival::WITHHELD.to_owned()), "{texts:?}");
}

#[test]
fn a_reading_is_set_against_the_period_before_it_alone() {
    let campaign = CampaignId::from_uuid(Uuid::from_u128(7));
    let other = CampaignId::from_uuid(Uuid::from_u128(8));
    let (first, second) = (Standing::of(&plates::county()), Standing::of(&later()));
    let mut model = StandingModel::default();
    model.take(campaign, 4, first.clone());
    model.take(campaign, 6, second.clone());
    assert!(model.tails().is_empty(), "period 5 was not read");
    model.take(campaign, 5, first.clone());
    assert!(
        model.tails().is_empty(),
        "a step back has no period before it"
    );
    model.take(campaign, 6, second.clone());
    assert_eq!(model.tails().len(), 1);
    assert_eq!(model.tails()[0].persons, 10);
    assert_eq!(model.tails()[0].left, Side::Well(WellKind::GoingAlong));
    model.take(other, 7, first);
    assert!(
        model.tails().is_empty(),
        "another campaign's past is not its own"
    );
}

#[test]
fn every_name_opens_its_own_box_and_a_box_makes_nothing_up() {
    let campaign = CampaignId::from_uuid(Uuid::from_u128(7));
    let standing = Standing::of(&plates::county());
    let mut model = StandingModel::default();
    model.take(campaign, 1, standing.clone());
    for (_, tip, _) in wells::names(&standing) {
        assert_eq!(StandingTip::from_key(&tip.key()), Some(tip.clone()));
        assert_ne!(
            wells::compose(&tip, &model, true).heading,
            "Not in this reading"
        );
        assert_eq!(
            wells::compose(&tip, &model, false).heading,
            "Not in this reading"
        );
    }
    for tip in [
        StandingTip::Group("nobody".into()),
        StandingTip::Group("unread".into()),
    ] {
        let named = wells::compose(&tip, &model, true).heading;
        assert_eq!(
            named == "Not in this reading",
            tip.key().as_str().ends_with("nobody")
        );
    }
    let how = wells::compose(&StandingTip::HowTo, &model, true);
    assert_eq!(lines(&how), READING.map(str::to_owned));
}

#[test]
fn the_order_has_no_figure_where_the_countys_hours_are_missing() {
    let standing = Standing::of(&plates::county());
    let mut words: Vec<String> = wells::names(&standing)
        .into_iter()
        .map(|(_, _, words)| words)
        .filter(|words| words.starts_with(BodyKind::Order.name()))
        .chain(standing.body_lines(BodyKind::Order))
        .collect();
    for particle in &standing.particles {
        let paid = particle
            .pulls
            .iter()
            .any(|pull| pull.from == BodyKind::Order);
        let lines = standing.particle_lines(particle);
        words.extend(
            lines
                .into_iter()
                .filter(|line| paid && line.contains("own labor")),
        );
    }
    assert_eq!(
        words.len(),
        4,
        "its name, its box and the group it pays: {words:#?}"
    );
    for line in words {
        assert!(
            !line.contains(|letter: char| letter.is_ascii_digit()),
            "the class rules (ADR425) set these hours, and a county read in part has none: {line}"
        );
    }
}

#[test]
fn the_plate_keeps_the_orders_place_and_gives_its_number() {
    let standing = Standing::of(&measured_county());
    let (part, _, words) = wells::names(&standing)
        .into_iter()
        .find(|(_, tip, _)| *tip == StandingTip::Body(BodyKind::Order))
        .expect("the order always has its place");
    assert_eq!(words, "What the order pays\n200 hours");
    assert_eq!(part.at, BodyKind::Order.place());
}

#[test]
fn the_lines_of_the_plate_dip_only_at_the_wells() {
    let level = wells::plate_lines([0.0; 3]);
    assert_eq!(level.len() % 2, 0);
    assert!(level.iter().all(|point| point.y.abs() < f32::EPSILON));
    assert!(level
        .iter()
        .all(|point| Vec2::new(point.x, point.z).length() < PLATE_REACH + 1e-3));
    let one = wells::plate_lines([2.0, 0.0, 0.0]);
    let lowest = one
        .iter()
        .min_by(|a, b| a.y.total_cmp(&b.y))
        .expect("the plate has lines");
    let near = Vec2::new(lowest.x, lowest.z).distance(WellKind::GoingAlong.centre());
    assert!(near < 0.5 && lowest.y < -1.9, "{lowest} {near}");
}

#[test]
fn the_names_of_the_balls_stand_clear_of_one_another_beside_the_plate() {
    let bounds = Vec2::new(1880.0, 866.0);
    let boxes: Vec<(Side, LabelBox)> = (0..14_u16)
        .map(|index| {
            let (side, x) = if index % 2 == 0 {
                (Side::Stranded, 480.0)
            } else {
                (Side::ALL[1], 740.0)
            };
            let anchor = Vec2::new(x + f32::from(index), 420.0 + f32::from(index * 7 % 40));
            let label = LabelBox {
                id: "ball",
                kind: NodeKind::WorkforceGroup,
                size: 1,
                anchor,
                rect: Rect::from_corners(Vec2::ZERO, Vec2::new(190.0, 18.0)),
            };
            (side, label)
        })
        .collect();
    let placed = wells::ball_names(&boxes, &[], bounds);
    for (index, ((side, _), rect)) in boxes.iter().zip(&placed).enumerate() {
        if *side == Side::Stranded {
            assert!(
                rect.max.x <= bounds.x * 0.17,
                "{rect:?} ends left of the plate"
            );
        } else {
            assert!(rect.min.x >= bounds.x * 0.83, "{rect:?} begins right of it");
        }
        for other in &placed[index + 1..] {
            assert!(rect.intersect(*other).is_empty(), "two names overlap");
        }
    }
}

#[test]
fn a_well_takes_the_ink_of_its_side_as_far_as_it_is_deep_and_an_empty_side_none() {
    let paper = Vec4::from_array(theme::SHEET.to_linear().to_f32_array());
    let depths = [DEEPEST, DEEPEST * 0.5, 0.0];
    let ink = |kind: WellKind| {
        Vec4::from_array(wells::surface_colour(depths, kind.centre())).distance(paper)
    };
    assert!(ink(WellKind::GoingAlong) > 0.05);
    assert!(ink(WellKind::Fascism) > 0.05);
    assert!(ink(WellKind::Movement) < 0.02, "nobody stands there");
}

fn paid_on_the_plate(graph: &CountyClassGraph) -> String {
    wells::names(&Standing::of(graph))
        .into_iter()
        .find(|(_, tip, _)| *tip == StandingTip::Body(BodyKind::Order))
        .expect("what the order pays")
        .2
}

fn measured_county() -> CountyClassGraph {
    let mut graph = plates::county();
    for (class, group) in graph.classes.iter_mut().zip(&graph.groups) {
        class.hours = group.hours;
        class.hours_commanded_micros = group.hours_commanded_micros;
    }
    for class in &mut graph.classes {
        class.hours_given_micros = Some(class.hours * 1_000_000);
        class.imperial_rent_micros = Some(0);
    }
    // The second class gives 400 hours on the clock and 100 at home.
    // Its wages command 600. The first class commands less than it gives.
    graph.classes[1].hours_given_micros = Some(500_000_000);
    graph.classes[1].imperial_rent_micros = Some(100_000_000);
    graph
}

#[test]
fn imperial_rent_is_the_transfer_between_workers_and_never_the_sum_of_the_lines() {
    let mut graph = measured_county();
    let reading = Standing::of(&graph);
    let words = reading.body_lines(BodyKind::Order);
    assert!(
        words
            .iter()
            .any(|line| line.contains("200 hours") && line.contains("profit")),
        "{words:?}"
    );
    let lines = reading.particle_lines(&reading.particles[1]);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("200 hours") && line.contains("profit")),
        "{lines:?}"
    );
    // ADR500 counts what goes to households. ADR425 counts only the wage transfer.
    graph.groups[1].rent_share_micros = Some(250_000_000);
    assert_eq!(paid_on_the_plate(&graph), "What the order pays\n100 hours");
    for item in [words, Standing::of(&graph).body_lines(BodyKind::Order)] {
        assert!(
            item.iter()
                .any(|line| line.starts_with("Φ, imperial rent, is 100 hours")),
            "{item:?}"
        );
    }
}

#[test]
fn recorded_zero_rent_is_distinct_from_an_incomplete_reading() {
    let mut graph = measured_county();
    graph.classes[1].hours_given_micros = Some(600_000_000);
    graph.classes[1].imperial_rent_micros = Some(0);
    graph.groups[1].rent_share_micros = Some(0);
    assert_eq!(paid_on_the_plate(&graph), "What the order pays\n0 hours");
    graph.classes[0].hours_given_micros = None;
    assert_eq!(paid_on_the_plate(&graph), "What the order pays");
    let mut graph = measured_county();
    graph.classes[5].imperial_rent_micros = None;
    assert_eq!(paid_on_the_plate(&graph), "What the order pays");
    let mut graph = measured_county();
    graph.groups[0].rent_share_micros = None;
    assert_eq!(paid_on_the_plate(&graph), "What the order pays");
}

#[test]
fn unwaged_households_are_paid_in_money_only() {
    let mut graph = measured_county();
    graph.groups[2].rent_share_micros = Some(75_000_000);
    let reading = Standing::of(&graph);
    let lines = reading.particle_lines(&reading.particles[2]);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("75") && line.contains("Nobody there is paid a wage")),
        "{lines:?}"
    );
    assert_eq!(paid_on_the_plate(&graph), "What the order pays\n200 hours");
}
