//! How many people of a picked group are with the movement, what brought them, and how many of its households are ours.
//!
//! The count is the orientation's (ADR425), the same as the group's ball at the movement is made of. What brought them is
//! what the turn remembers: whom programs kept, whom members talked with at work, and who lost pay once they had been
//! met. The rest came over because the movement gives them at least what they would lose. Somebody may have been brought by
//! more than one of these, and the game doesn't say who, so no line is taken off another.

use babylon_persistence::observer_reader::{CameOver, CountyTopology, MovementStanding};

use super::topology::{Group, Topology};
use super::topology_card::{self, Part};
use crate::human_numbers;
use crate::observer_theme as theme;
use crate::organizer::OurHomes;
use crate::tooltip;

/// What the card says where the game made its reading again out of the save, which doesn't hold what brought anybody.
const NOT_REMEMBERED: &str = "What brought them shows once you play a turn.";

/// The lines about the movement on the card of `group`, of which `ours` are households of the organization's.
pub(super) fn says_of_the_movement(
    topology: &Topology,
    group: &Group,
    ours: OurHomes,
) -> Vec<Part> {
    let mut parts = Vec::new();
    if let Topology::Full(full) = topology {
        parts.extend(who_came_over(full, group));
    }
    let joined = [
        ("Joined at work", ours.at_work, ["household", "households"]),
        (
            "Joined through our care",
            ours.through_care,
            ["home", "homes"],
        ),
    ];
    let joined = joined.into_iter().filter(|(_, count, _)| *count > 0);
    let joined: Vec<Part> = joined
        .map(|(how, count, [one, many])| {
            topology_card::row(None, how, tooltip::counted(count.into(), one, many))
        })
        .collect();
    if !joined.is_empty() {
        parts.push(Part::Head("In your organization"));
        parts.extend(joined);
    }
    parts
}

fn who_came_over(read: &CountyTopology, group: &Group) -> Vec<Part> {
    let with_us = group.with_the_movement;
    if with_us == 0 {
        return Vec::new();
    }
    let all: u64 = group.classes.iter().map(|(_, count)| count).sum();
    let mut parts = vec![
        Part::Head("Who is with the movement"),
        topology_card::row(
            Some(theme::PRINT_RED),
            "Of its people",
            format!(
                "{} of {}",
                human_numbers::grouped(with_us.into()),
                human_numbers::grouped(all.max(with_us).into())
            ),
        ),
    ];
    let Some(brought) = &read.came_over else {
        parts.push(Part::Says(NOT_REMEMBERED.to_owned()));
        return parts;
    };
    let brought = brought.get(&group.home).copied().unwrap_or_default();
    let movement = read.social.movement.as_ref();
    let proven = movement.is_some_and(|movement| movement.standing == MovementStanding::Proven);
    let reasons = what_brought_them(with_us, brought, proven);
    let sum = reasons
        .iter()
        .fold(0_u64, |sum, (_, count)| sum.saturating_add(*count));
    parts.push(Part::Head("What brought them"));
    parts.extend(
        reasons
            .into_iter()
            .map(|(why, count)| topology_card::row(None, why, topology_card::people(count))),
    );
    if sum > with_us {
        parts.push(Part::Says("Some were brought by more than one.".to_owned()));
    }
    parts
}

/// How many of `with_us` people each thing brought, the most first. Who lost pay counts only with a movement that has
/// come through a fight.
fn what_brought_them(with_us: u64, brought: CameOver, proven: bool) -> Vec<(&'static str, u64)> {
    let CameOver {
        kept,
        met,
        looking_down,
    } = brought;
    let looking_down = if proven { looking_down } else { 0 };
    let known = kept.saturating_add(met).saturating_add(looking_down);
    let mut reasons = vec![
        ("Our food and care", kept.min(with_us)),
        ("Talks at work", met.min(with_us)),
        ("Lost pay after we'd met", looking_down.min(with_us)),
        ("We give what they'd lose", with_us.saturating_sub(known)),
    ];
    reasons.retain(|(_, count)| *count > 0);
    reasons.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    reasons
}

#[cfg(test)]
#[path = "with_us_tests.rs"]
mod tests;
