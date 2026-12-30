//! Where the county's people stand is read from the count alone, and every hour and person of it
//! adds up.

use babylon_persistence::national_household_allocation::HouseholdBudgetKey;
use babylon_persistence::observer_reader::{
    ClassOrientation, ClassRelation, ClassSurvival, CountyClassGraph, HouseholdGroup, HouseholdTie,
    MovementStanding, SurvivalWeighing,
};

use bevy::prelude::Vec2;

use super::{Ball, BodyKind, Side, Standing, TieKind, WellKind, BALL_GAP, DEEPEST, LEAST_RADIUS};
use crate::classes::mapping::fixture;
use crate::classes::standing;

/// Three groups: one split between going along and stranded, one fascist, one read nowhere.
pub(crate) fn county() -> CountyClassGraph {
    let group = |name: &str, classes, orientation, hours, wages, commanded| HouseholdGroup {
        name: name.to_owned(),
        budget: None,
        classes,
        orientation,
        hours,
        wages_micros: wages,
        hours_commanded_micros: commanded,
        rent_share_micros: Some(0),
        transfers_micros: 0,
    };
    let mut graph = fixture::wayne_graph();
    graph.groups = vec![
        HouseholdGroup {
            budget: Some(HouseholdBudgetKey::EarningLowerPaidHalf),
            transfers_micros: 30_000_000,
            ..group(
                "lower",
                vec![
                    (ClassRelation::Proletariat, 90),
                    (ClassRelation::LabourReserve, 10),
                ],
                ClassOrientation {
                    liberal: 75,
                    stranded: 25,
                    ..ClassOrientation::default()
                },
                1_000,
                2_000_000_000,
                800_000_000,
            )
        },
        HouseholdGroup {
            rent_share_micros: Some(500_000_000),
            ..group(
                "better",
                vec![(ClassRelation::LabourAristocracy, 40)],
                ClassOrientation {
                    fascist: 40,
                    ..ClassOrientation::default()
                },
                400,
                1_500_000_000,
                600_000_000,
            )
        },
        group(
            "unread",
            vec![(ClassRelation::Lumpen, 7)],
            ClassOrientation {
                unread: 7,
                ..ClassOrientation::default()
            },
            0,
            0,
            0,
        ),
    ];
    graph.ties = vec![HouseholdTie {
        first: "better".to_owned(),
        second: "lower".to_owned(),
        workplaces: 3,
        workers: (20, 30),
    }];
    for class in &mut graph.classes {
        class.survival = Some(ClassSurvival {
            now: SurvivalWeighing {
                organization_hours: 12,
                repression_hours: 40,
                ..SurvivalWeighing::default()
            },
            before: None,
            won_raise_in_rent_micros: 0,
            movement: MovementStanding::Unproven,
        });
    }
    graph
}

#[test]
fn a_well_holds_the_people_who_stand_in_it_and_their_hours() {
    let standing = Standing::of(&county());
    let found: Vec<_> = standing
        .wells
        .iter()
        .map(|well| (well.kind, well.persons, well.hours))
        .collect();
    assert_eq!(
        found,
        [
            (WellKind::GoingAlong, 75, 750),
            (WellKind::Fascism, 40, 400),
            (WellKind::Movement, 0, 0),
        ],
        "a quarter of the split group is stranded, and its hours stand in no well"
    );
    assert_eq!((standing.stranded, standing.unread), (25, 7));
}

#[test]
fn a_well_is_as_deep_as_its_hours_and_an_empty_one_is_level() {
    let standing = Standing::of(&county());
    let depths = standing.depths();
    assert!((depths[0] - DEEPEST).abs() < 1e-6);
    assert!((depths[1] - DEEPEST * 400.0 / 750.0).abs() < 1e-5);
    assert!(depths[2].abs() < f32::EPSILON);
    let floor = Standing::height(depths, WellKind::GoingAlong.centre());
    let rim = Standing::height(depths, WellKind::GoingAlong.centre() * 2.2);
    assert!(floor < -DEEPEST * 0.95 && rim > -0.2, "{floor} {rim}");
}

#[test]
fn a_group_has_a_ball_where_its_people_stand_and_nowhere_else() {
    let standing = Standing::of(&county());
    let found: Vec<_> = standing
        .balls
        .iter()
        .map(|ball| (ball.particle, ball.side, ball.persons))
        .collect();
    assert_eq!(
        found,
        [
            (0, Side::Well(WellKind::GoingAlong), 75),
            (1, Side::Well(WellKind::Fascism), 40),
            (0, Side::Stranded, 25),
        ],
        "the group nobody read has no ball"
    );
    for ball in &standing.balls {
        let at = Vec2::new(ball.at.x, ball.at.z);
        assert!(at.distance(ball.side.centre()) < 1e-5, "{ball:?}");
        let floor = Standing::height(standing.depths(), at);
        assert!((ball.at.y - floor - ball.radius).abs() < 1e-5);
    }
    let main = standing.main_ball(0).expect("its people are read");
    assert_eq!(main.side, Side::Well(WellKind::GoingAlong));
    assert_eq!(standing.main_ball(2), None);
}

#[test]
fn balls_on_one_side_never_cover_each_other_and_none_is_too_small_to_see() {
    let mut graph = county();
    let crew = graph.groups[0].clone();
    for number in 0..40_u64 {
        let mut crew = crew.clone();
        crew.name = format!("crew-{number}");
        crew.orientation = ClassOrientation {
            liberal: 1 + number * number * 50,
            ..ClassOrientation::default()
        };
        crew.classes = vec![(ClassRelation::Proletariat, 1 + number * number * 50)];
        graph.groups.push(crew);
    }
    let standing = Standing::of(&graph);
    for (index, ball) in standing.balls.iter().enumerate() {
        assert!(ball.radius >= LEAST_RADIUS);
        for other in &standing.balls[index + 1..] {
            let flat = |ball: &Ball| Vec2::new(ball.at.x, ball.at.z);
            assert!(
                flat(ball).distance(flat(other)) + 1e-4 >= ball.radius + other.radius + BALL_GAP
                    || ball.side != other.side,
                "{ball:?} {other:?}"
            );
        }
    }
}

#[test]
fn the_largest_group_of_a_kind_takes_its_name_and_a_crew_out_of_it_says_so() {
    let mut graph = county();
    let mut crew = graph.groups[0].clone();
    crew.name = "crew".to_owned();
    crew.classes = vec![(ClassRelation::Proletariat, 4)];
    graph.groups.insert(0, crew);
    let standing = Standing::of(&graph);
    assert_eq!(
        standing.particles[0].name,
        "4 people from the lower-paid half"
    );
    assert_eq!(standing.particles[1].name, "The lower-paid half");
}

#[test]
fn a_pull_is_set_in_the_hours_the_groups_own_wage_buys() {
    let standing = Standing::of(&county());
    let pulls = |index: usize| {
        standing.particles[index]
            .pulls
            .iter()
            .map(|pull| (pull.from, pull.micro_hours))
            .collect::<Vec<_>>()
    };
    // $30 at $2.50 an hour bought, and $500 at $2.50.
    assert_eq!(pulls(0), [(BodyKind::State, Some(12_000_000))]);
    assert_eq!(pulls(1), [(BodyKind::Order, Some(200_000_000))]);
    assert_eq!(pulls(2), []);
    assert_eq!(standing.strongest_pull(), 200_000_000);
    let order = standing
        .bodies
        .iter()
        .find(|body| body.kind == BodyKind::Order)
        .expect("the order always stands");
    assert_eq!(
        order.hours, 200,
        "a body is as large as the sum of its lines"
    );
}

#[test]
fn a_tie_is_bought_off_where_one_side_alone_gets_more_than_it_gives() {
    let mut graph = county();
    let tie = Standing::of(&graph).ties[0];
    assert_eq!((tie.ends, tie.kind), ((1, 0), TieKind::BoughtOff));
    assert_eq!((tie.workplaces, tie.workers), (3, 50));
    graph.groups[1].hours_commanded_micros = 400_000_000;
    assert_eq!(
        Standing::of(&graph).ties[0].kind,
        TieKind::SideBySide,
        "as many hours as it gives is not more"
    );
}

#[test]
fn the_movements_well_says_why_nobody_can_come() {
    let lines = Standing::of(&county()).well_lines(WellKind::Movement);
    assert!(
        lines[1].starts_with("Nobody can come here yet."),
        "{lines:?}"
    );
    assert!(Standing::of(&county())
        .bodies
        .iter()
        .any(|body| body.kind == BodyKind::Organization && body.hours == 12));
}

#[test]
fn a_campaign_without_an_organization_shows_no_such_body() {
    let mut graph = county();
    for class in &mut graph.classes {
        if let Some(survival) = &mut class.survival {
            survival.movement = MovementStanding::NoOrganization;
        }
    }
    assert!(Standing::of(&graph)
        .bodies
        .iter()
        .all(|body| body.kind != BodyKind::Organization));
}

#[test]
fn a_share_never_leaves_its_range() {
    assert!(standing::share(3, 0).abs() < f32::EPSILON);
    assert!((standing::share(9, 3) - 1.0).abs() < f32::EPSILON);
}
