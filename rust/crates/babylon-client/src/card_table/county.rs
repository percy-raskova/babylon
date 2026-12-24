//! The made-up groups, written as the reading a committed turn gives.
//!
//! Every figure here is made up. What takes its place in a real game:
//!
//! - **The people of a group** (100 each): the persons of its `CLASS` hyperedges, by the class
//!   rules (ADR420).
//! - **Where they stand** (with whoever pulls hardest): the orientation of its persons
//!   (ADR366), by the class rules.
//! - **What a tie does**: the ties of the social topology (ADR500).
//! - **What the order pays them** (1 to 4): Φ, the hours their pay buys beyond their own.

use babylon_card_table::{Board, Group, Stand, TieId, TieKind as Tie};
use babylon_persistence::observer_reader::{
    ClassNode, ClassOrientation, ClassRelation, CountyClassGraph, HouseholdGroup, HouseholdTie,
};
use bevy::prelude::Vec3;

use super::ground;
use crate::class_graph::read;
use crate::classes::standing::{BodyKind, Standing, TieKind};

/// The people of each group.
const PEOPLE: u64 = 100;
/// The hours each of them works, so that a well is as deep as its people are many.
const HOURS: u64 = 40;
/// The hours of other people's work that one step of pay buys each of them.
const HOURS_PAID: u64 = 10;
/// How much deeper than on the class plate the wells are drawn.
const RELIEF: f32 = 1.8;
/// A whole hour, or a whole dollar: an hour is paid a dollar here.
const WHOLE: u64 = 1_000_000;

const fn class(group: Group) -> ClassRelation {
    match group {
        Group::Homeowners => ClassRelation::Ownership,
        Group::Plant => ClassRelation::LabourAristocracy,
        Group::Tenants | Group::Care => ClassRelation::Proletariat,
        Group::Temps => ClassRelation::LabourReserve,
        Group::ShutOut => ClassRelation::Lumpen,
    }
}

/// Where the people of a group stand: all of them with whoever has the group, so that a group is
/// one ball. A group nobody has stands outside every well.
fn orientation(board: &Board, group: Group) -> ClassOrientation {
    let mut stands = ClassOrientation::default();
    match board.stand(group) {
        Stand::Us => stands.revolutionary = PEOPLE,
        Stand::Order => stands.liberal = PEOPLE,
        Stand::Fash => stands.fascist = PEOPLE,
        Stand::Torn => stands.stranded = PEOPLE,
    }
    stands
}

/// The board as a reading of the county.
pub(super) fn graph(board: &Board) -> CountyClassGraph {
    let groups = Group::ALL
        .into_iter()
        .map(|group| HouseholdGroup {
            name: group.name().to_owned(),
            budget: None,
            classes: vec![(class(group), PEOPLE)],
            orientation: orientation(board, group),
            hours: PEOPLE * HOURS,
            wages_micros: PEOPLE * HOURS * WHOLE,
            hours_commanded_micros: PEOPLE * HOURS * WHOLE,
            rent_share_micros: Some(u64::from(board.at(group).pay) * PEOPLE * HOURS_PAID * WHOLE),
            transfers_micros: 0,
        })
        .collect();
    let ties = TieId::ALL
        .into_iter()
        .map(|tie| HouseholdTie {
            first: tie.ends().0.name().to_owned(),
            second: tie.ends().1.name().to_owned(),
            workplaces: 1,
            workers: (1, 1),
        })
        .collect();
    CountyClassGraph {
        county: read::wayne(),
        households: PEOPLE * 6,
        classes: ClassRelation::ALL.map(empty),
        workforces: Vec::new(),
        owners: Vec::new(),
        other_owners: None,
        links: Vec::new(),
        groups,
        ties,
    }
}

const fn empty(relation: ClassRelation) -> ClassNode {
    ClassNode {
        relation,
        households: 0,
        persons: 0,
        hours: 0,
        income_micros: 0,
        hours_commanded_micros: 0,
        hours_unknown_micros: 0,
        units_unmeasured_micros: 0,
        imperial_rent_micros: None,
        survival: None,
        banded: None,
        orientation: ClassOrientation {
            unread: 0,
            revolutionary: 0,
            fascist: 0,
            liberal: 0,
            stranded: 0,
        },
    }
}

/// Where the made-up people stand, with what each tie does. The reading can't say yet what a
/// tie does, so it is set here, as a later reading will set it.
pub(super) fn standing(board: &Board) -> Standing {
    let mut standing = Standing::of(&graph(board));
    for (tie, id) in standing.ties.iter_mut().zip(TieId::ALL) {
        tie.kind = match board.tie(id) {
            Tie::LivesOff => TieKind::BoughtOff,
            Tie::SetAgainst => TieKind::SetAgainst,
            Tie::FairTrade => TieKind::SideBySide,
            Tie::Solidarity => TieKind::Solidarity,
        };
    }
    // A well is as deep as what its side pulls with.
    for well in &mut standing.wells {
        well.hours = ground::drawn_hours(board, well.kind);
    }
    standing.relief = RELIEF;
    // The board puts a ball in the middle of its side. The table puts it where the pulls of all
    // the sides leave it, and keeps the balls in the order of the groups.
    let depths = standing.depths();
    standing.balls.sort_by_key(|ball| ball.particle);
    for (ball, at) in standing.balls.iter_mut().zip(ground::places(board)) {
        ball.at = Vec3::new(at.x, Standing::height(depths, at) + ball.radius, at.y);
    }
    // The table has no accounts of the State's or the businesses' hours.
    standing
        .bodies
        .retain(|body| body.kind == BodyKind::Phi || body.hours != 0);
    standing
}

#[cfg(test)]
mod tests {
    use babylon_card_table::{Game, Group, Setup, TieId};

    use super::{standing, PEOPLE};

    #[test]
    fn every_group_and_every_tie_of_the_table_is_on_the_board() {
        let game = Game::new("board", &Setup::default());
        let standing = standing(&game.board);
        let names: Vec<&str> = standing
            .particles
            .iter()
            .map(|particle| particle.name.as_str())
            .collect();
        assert_eq!(names, Group::ALL.map(Group::name));
        assert_eq!(standing.ties.len(), TieId::ALL.len());
        assert_eq!(standing.balls.len(), Group::ALL.len());
        for (at, particle) in standing.particles.iter().enumerate() {
            let split = &particle.split;
            let all = split.liberal + split.fascist + split.revolutionary + split.stranded;
            assert_eq!(all, PEOPLE, "{}", particle.name);
            assert_eq!(standing.balls[at].particle, at, "{}", particle.name);
        }
    }
}
