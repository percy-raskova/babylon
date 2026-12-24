//! Where the county's people stand is read from the count alone, and every hour and person of it
//! adds up.

use babylon_persistence::national_household_allocation::HouseholdBudgetKey;
use babylon_persistence::observer_reader::{
    ClassOrientation, ClassRelation, ClassSurvival, CountyClassGraph, HouseholdGroup, HouseholdTie,
    MovementStanding, SurvivalWeighing,
};

use super::{moved, share, BodyKind, Standing, TieKind, WellKind, DEEPEST};
use crate::classes::mapping::fixture;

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
fn a_group_floats_among_its_people_and_one_nobody_read_floats_nowhere() {
    let standing = Standing::of(&county());
    let split = standing.place(0).expect("its people are read");
    let fascist = standing.place(1).expect("its people are read");
    let near = |at: bevy::prelude::Vec3, kind: WellKind| {
        bevy::prelude::Vec2::new(at.x, at.z).distance(kind.centre())
    };
    assert!(near(split, WellKind::GoingAlong) < near(split, WellKind::Fascism));
    assert!(near(fascist, WellKind::Fascism) < near(fascist, WellKind::GoingAlong));
    assert_eq!(standing.place(2), None);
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
    assert_eq!(pulls(1), [(BodyKind::Phi, Some(200_000_000))]);
    assert_eq!(pulls(2), []);
    assert_eq!(standing.strongest_pull(), 200_000_000);
    let phi = standing
        .bodies
        .iter()
        .find(|body| body.kind == BodyKind::Phi)
        .expect("Φ always stands");
    assert_eq!(phi.hours, 200, "Φ is as large as the hours it hands out");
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
fn people_who_changed_sides_are_counted_once() {
    let before = ClassOrientation {
        liberal: 100,
        ..ClassOrientation::default()
    };
    let now = ClassOrientation {
        liberal: 60,
        fascist: 30,
        stranded: 10,
        ..ClassOrientation::default()
    };
    assert_eq!(moved(&before, &now), 40);
    assert_eq!(moved(&now, &now), 0);
}

#[test]
fn a_share_never_leaves_its_range() {
    assert!(share(3, 0).abs() < f32::EPSILON);
    assert!((share(9, 3) - 1.0).abs() < f32::EPSILON);
}
