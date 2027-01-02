//! How each nation's people of a household group pick their side (ADR487).
//!
//! The Director's core rule of 2026-12-17 asks what someone survives by, and the design of 2026-12-24 has the people of
//! one group answer it by what they themselves lose: "A threatened Settler household can turn fascist. A threatened
//! Black one can't, unless it is paid by the police." The group stays one group with one purse. What the order paid it
//! is read here by who drew it, and no money moves by it: pay beyond their own hours by who worked, relief by who looked
//! for work, less what the settler program took from them, the program by the settlers it pays, what owning pays by who
//! owns, and profit and budget transfers by people alike. Then the one rule of `leaning` runs for each nation with a
//! memory of its own.
//!
//! Nation is no leaning. It decides here what its people lost, which are counts, and whether the fascist program pays
//! them. Two nations with the same counts whom the program does not pay come out alike.

use crate::leaning::{Leaning, Part};
use crate::material_world::PERSON;
use babylon_material_circuit::{self as circuit, StaffingError};

/// A nation's people by how they lean: of the nation, and of each of its groups, in the order of `LEANINGS`.
pub const BODY_SIDES: [&str; 4] = [
    "nation-body/liberal",
    "nation-body/revolutionary",
    "nation-body/fascist",
    "nation-body/stranded",
];
pub const MEMBER_SIDES: [&str; 4] = [
    "nation/liberal",
    "nation/revolutionary",
    "nation/fascist",
    "nation/stranded",
];

/// One nation's people of a household group as the period closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NationPart {
    /// Whether the settler program pays the nation.
    pub settler: bool,
    /// The group's persons that the nation alone stands for.
    pub own: u64,
    pub at_work: u64,
    pub looking: u64,
    /// Those of any age who neither work nor look for work.
    pub outside: u64,
    /// Its households that own their home.
    pub owns: u64,
    /// Those whom the group's relief was for.
    pub on_relief: u64,
    /// What the settler program took out of their relief and what it paid them, in micro-units.
    pub taken: u128,
    pub paid: u128,
}

/// What the order paid a whole group, by what it was paid for, in micro-units.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct OrderPaid {
    /// Pay beyond their own hours, and what a won raise adds to it.
    pub work: u128,
    /// Profit, and what public budgets paid the group whatever its people did.
    pub alike: u128,
    /// What public programs paid it, the settler program among them.
    pub programs: u128,
    pub homes: u128,
}

fn all(parts: &[NationPart], of: fn(&NationPart) -> u64) -> Vec<u64> {
    parts.iter().map(of).collect()
}

/// `weights`, or each nation's own people where no nation has any.
fn or_own(weights: Vec<u64>, parts: &[NationPart]) -> Vec<u64> {
    if weights.iter().all(|weight| *weight == 0) {
        all(parts, |part| part.own)
    } else {
        weights
    }
}

/// The part of `amount` that falls on each of `weights`, rounded down. A few millionths of a dollar are nobody's.
fn by(amount: u128, weights: &[u64]) -> Vec<u128> {
    let sum = weights
        .iter()
        .map(|weight| u128::from(*weight))
        .sum::<u128>();
    let (each, rest) = (amount / sum.max(1), amount % sum.max(1));
    let part = |weight: &u64| {
        let weight = u128::from(*weight);
        each * weight + rest * weight / sum.max(1)
    };
    weights.iter().map(part).collect()
}

/// What going along paid each nation's people of the group, in micro-units.
pub(crate) fn paid(parts: &[NationPart], order: &OrderPaid) -> Vec<u128> {
    let settled: u128 = parts.iter().map(|part| part.paid).sum();
    let taken: u128 = parts.iter().map(|part| part.taken).sum();
    // Relief as it was owed: what was paid of it and what the settler program took.
    let owed = order.programs.saturating_sub(settled).saturating_add(taken);
    let work = by(order.work, &or_own(all(parts, |part| part.at_work), parts));
    let relief = by(owed, &or_own(all(parts, |part| part.on_relief), parts));
    let homes = by(order.homes, &or_own(all(parts, |part| part.owns), parts));
    let alike = by(order.alike, &all(parts, |part| part.own));
    parts
        .iter()
        .enumerate()
        .map(|(at, part)| {
            work[at]
                .saturating_add(relief[at].saturating_sub(part.taken))
                .saturating_add(part.paid)
                .saturating_add(homes[at])
                .saturating_add(alike[at])
        })
        .collect()
}

/// Where in the labour market a count of a group's people stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stand {
    /// At work, with nothing to lose by it or with something.
    AtWork,
    Looking,
    Outside,
}

/// Deal `people` who stand at `stand` over the nations, in whole people.
pub(crate) fn deal(
    people: u64,
    stand: Stand,
    parts: &[NationPart],
) -> Result<Vec<u64>, StaffingError> {
    let weights = all(
        parts,
        match stand {
            Stand::AtWork => |part| part.at_work,
            Stand::Looking => |part| part.looking,
            Stand::Outside => |part| part.outside,
        },
    );
    let room = vec![people; parts.len()];
    circuit::capped_shares(people, &or_own(weights, parts), &room)
}

/// `people` of those counted in `among`, each by its share, and never more than there are.
pub(crate) fn part_of(people: u64, among: &[u64]) -> Result<Vec<u64>, StaffingError> {
    circuit::capped_shares(people.min(among.iter().sum()), among, among)
}

/// The part of a nation's `people` of a group to whom the fascist program is made (R2 of ADR367): all of the nation it
/// pays, and of any other those of them who are paid to keep the order. `police` are the group's people at work for the
/// police, and `at_work` its people at work anywhere.
pub(crate) fn offered(part: &NationPart, people: u64, police: u64, at_work: u64) -> Part {
    if part.settler {
        return Part::ALL;
    }
    // Whom of its workers a workplace holds is counted by group, so the police are of its nations as its workers are.
    let police = Part {
        part: u128::from(police),
        whole: u128::from(at_work.max(1)),
    }
    .of(part.at_work.saturating_mul(PERSON));
    Part {
        part: u128::from(police),
        whole: u128::from(people.max(1)) * u128::from(PERSON),
    }
}

/// The sides of several counts of people together.
pub(crate) fn sum(rows: impl Iterator<Item = Leaning>) -> Leaning {
    rows.fold(Leaning::default(), |mut all, row| {
        all.liberal += row.liberal;
        all.revolutionary += row.revolutionary;
        all.fascist += row.fascist;
        all.stranded += row.stranded;
        all
    })
}

#[cfg(test)]
#[path = "nation_sides_tests.rs"]
mod tests;
