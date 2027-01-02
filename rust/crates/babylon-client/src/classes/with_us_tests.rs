//! The card gives the count of the group's ball at the movement and each thing that brought somebody, and nothing where
//! nobody came.

use crate::classes::topology::tests::{self as hours, LOWER};
use crate::classes::topology::{Group, Topology};
use crate::classes::topology_card::Part;
use crate::classes::with_us;
use crate::organizer::OurHomes;
use babylon_persistence::observer_reader::{
    CameOver, FigureUnit, MovementStanding, SocialMovement,
};
use std::collections::BTreeMap;

const NOBODY: OurHomes = OurHomes {
    at_work: 0,
    through_care: 0,
};

/// The lower-paid half, of whose hundred people `with_us` are with the movement.
fn lower(with_us: u64) -> Group {
    let board = hours::full_board();
    let index = board.group(hours::home(LOWER)).expect("a group");
    Group {
        with_the_movement: with_us,
        ..board.groups[index].clone()
    }
}

/// The turn with what it remembers of the lower-paid half.
fn turn(came_over: Option<CameOver>, standing: MovementStanding) -> Topology {
    let mut read = hours::whole();
    read.came_over = came_over.map(|row| BTreeMap::from([(hours::home(LOWER), row)]));
    read.social.movement = Some(SocialMovement {
        standing,
        given: hours::figure(5, FigureUnit::Hours),
        against: hours::figure(9, FigureUnit::Hours),
    });
    Topology::Full(Box::new(read))
}

fn lines(parts: &[Part]) -> Vec<String> {
    let line = |part: &Part| match part {
        Part::Says(words) => words.clone(),
        Part::Head(words) => format!("[{words}]"),
        Part::Row { name, figure, .. } => format!("{name}: {figure}"),
        Part::Ways(_) => panic!("the movement asks for nothing"),
    };
    parts.iter().map(line).collect()
}

#[test]
fn a_group_says_how_many_came_and_what_brought_them() {
    let brought = CameOver {
        kept: 30,
        met: 8,
        looking_down: 1,
    };
    let turn = turn(Some(brought), MovementStanding::Proven);
    assert_eq!(
        lines(&with_us::says_of_the_movement(&turn, &lower(42), NOBODY)),
        [
            "[Who is with the movement]",
            "Of its people: 42 of 100",
            "[What brought them]",
            "Our food and care: 30 people",
            "Talks at work: 8 people",
            "We give what they'd lose: 3 people",
            "Lost pay after we'd met: 1 person",
        ]
    );
    // Nobody came, so there is nothing to say.
    assert_eq!(with_us::says_of_the_movement(&turn, &lower(0), NOBODY), []);
}

#[test]
fn a_reading_from_the_save_says_the_count_and_when_the_rest_shows() {
    let turn = turn(None, MovementStanding::Proven);
    assert_eq!(
        lines(&with_us::says_of_the_movement(&turn, &lower(42), NOBODY)),
        [
            "[Who is with the movement]",
            "Of its people: 42 of 100",
            "What brought them shows once you play a turn.",
        ]
    );
}

#[test]
fn what_reached_more_people_than_came_is_no_larger_than_who_came() {
    let brought = CameOver {
        kept: 900,
        met: 20,
        looking_down: 0,
    };
    assert_eq!(
        with_us::what_brought_them(42, brought, true),
        [("Our food and care", 42), ("Talks at work", 20)]
    );
    let said = lines(&with_us::says_of_the_movement(
        &turn(Some(brought), MovementStanding::Proven),
        &lower(42),
        NOBODY,
    ));
    let last = said.last().map(String::as_str);
    assert_eq!(last, Some("Some were brought by more than one."));
}

/// Before the movement has come through a fight, whoever lost pay is stranded and with nobody.
#[test]
fn whoever_lost_pay_counts_only_with_a_movement_that_came_through() {
    let brought = CameOver {
        kept: 5,
        met: 0,
        looking_down: 7,
    };
    let care = ("Our food and care", 5);
    assert_eq!(with_us::what_brought_them(5, brought, false), [care]);
    assert_eq!(
        with_us::what_brought_them(12, brought, true),
        [("Lost pay after we'd met", 7), care]
    );
}

/// The organization knows its own roster, so the own view says it too, where it says nothing of anybody else.
#[test]
fn both_views_say_which_households_are_ours() {
    let ours = OurHomes {
        at_work: 4,
        through_care: 1,
    };
    let said = [
        "[In your organization]",
        "Joined at work: 4 households",
        "Joined through our care: 1 home",
    ];
    let known = Topology::Known(Box::new(hours::known()));
    for view in [known, turn(None, MovementStanding::Proven)] {
        assert_eq!(
            lines(&with_us::says_of_the_movement(&view, &lower(0), ours)),
            said
        );
    }
}
