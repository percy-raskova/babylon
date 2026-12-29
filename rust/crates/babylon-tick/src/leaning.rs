//! How the people of a household group lean, as counts of people (ADR425 C4 to C6; the Director's core rule of
//! 2026-12-17: "what determines the orientation of a class is if it rates its probability of survival with a
//! revolutionary movement as being higher than the probability of survival of acquiescence to fascism").
//!
//! What going along pays decides it. Where it pays and holds steady, people acquiesce. Where it pays less than it
//! did, the part of it that is gone is the part of the people who are threatened. They defend it, and fascism is who
//! offers to; those whom the movement met beforehand count themselves with the people below them instead. Where it
//! pays nothing there is nothing to defend: those people go along while their needs are met, and meeting them wins
//! them to a movement that has proven itself.
//!
//! Every figure is a count or a ratio of two measured amounts, and none of them is tuned.

use crate::material_world::{
    GroupMemory, WorkplaceMemory, PERSON, REMEMBERED_PERIODS, YEAR_PERIODS,
};
use babylon_material_circuit::FinalDemandPrincipalId;
use std::collections::BTreeMap;

/// A part of a whole, both measured. A whole of nothing is read as no part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub part: u128,
    pub whole: u128,
}

impl Part {
    /// The larger of two parts. Products past the integers' range compare as equal.
    #[must_use]
    pub const fn max(self, other: Self) -> Self {
        if other.part.saturating_mul(self.whole) > self.part.saturating_mul(other.whole) {
            other
        } else {
            self
        }
    }

    /// Nothing of anything.
    pub const NONE: Self = Self { part: 0, whole: 1 };

    /// All of it.
    pub const ALL: Self = Self { part: 1, whole: 1 };

    /// The whole people of `people` that the part covers, rounded down.
    #[must_use]
    pub fn of(self, people: u64) -> u64 {
        let covered = u128::from(people)
            .saturating_mul(self.part.min(self.whole))
            .checked_div(self.whole)
            .unwrap_or(0);
        u64::try_from(covered).unwrap_or(people)
    }

    /// As `of`, to the nearest whole person.
    #[must_use]
    pub fn nearest(self, people: u64) -> u64 {
        let twice = u128::from(people)
            .saturating_mul(self.part.min(self.whole))
            .saturating_mul(2)
            .saturating_add(self.whole);
        u64::try_from(twice.checked_div(self.whole.saturating_mul(2)).unwrap_or(0))
            .unwrap_or(people)
    }
}

/// How much of what going along paid is gone: the last year's average against the best year of the last two. None
/// until a whole year is remembered, since a shorter one has nothing to compare with.
#[must_use]
pub fn fall(paid: &[u64]) -> Part {
    let year = |slices: &[u64]| slices.iter().map(|paid| u128::from(*paid)).sum::<u128>();
    let now = paid
        .len()
        .checked_sub(YEAR_PERIODS)
        .map(|at| year(&paid[at..]));
    let best = paid.windows(YEAR_PERIODS).map(year).max();
    match (now, best) {
        (Some(now), Some(best)) if best > 0 => Part {
            part: best - now,
            whole: best,
        },
        _ => Part::NONE,
    }
}

/// Add a period to a memory of at most `length` periods, dropping the oldest.
pub fn remember(memory: &mut Vec<u64>, length: usize, value: u64) {
    memory.push(value);
    let extra = memory.len().saturating_sub(length);
    memory.drain(..extra);
}

/// What one household group shows this period.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Showing {
    /// Its people in the classes: at work, looking for work and shut out.
    pub people: u64,
    /// Those of them whom going along pays.
    pub holding: u64,
    /// What going along paid each of its people, in micro-units.
    pub paid_each: u64,
    /// The part of those it pays whom the movement's members met at work in the last year.
    pub met: Part,
    /// Those who went without something they need: the fewest it can be.
    pub without: u64,
    /// Those who came over to the movement because it met them and they had nothing to lose.
    pub won: u64,
    /// Those whom the movement gives at least what they give up.
    pub provided_for: u64,
    /// Whether the movement has proven that it can keep people alive (`proven`).
    pub proven: bool,
    /// The part of them to whom the fascist program is made.
    pub offered: Part,
}

/// Where some people stand. The four come to all of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Leaning {
    /// They go along, and it holds.
    pub liberal: u64,
    /// They survive with the movement.
    pub revolutionary: u64,
    /// They lost ground, and took the offer to win it back.
    pub fascist: u64,
    /// They went without, or lost ground, and nobody who can help them has reached them.
    pub stranded: u64,
}

impl Leaning {
    /// All of its people.
    #[must_use]
    pub const fn people(self) -> u64 {
        self.liberal
            .saturating_add(self.revolutionary)
            .saturating_add(self.fascist)
            .saturating_add(self.stranded)
    }

    /// The counts, in the order of the fields.
    pub(crate) const fn counts(self) -> [u64; 4] {
        [
            self.liberal,
            self.revolutionary,
            self.fascist,
            self.stranded,
        ]
    }

    /// Take `people` of these out, each count by its share, in whole people: the rest that rounding leaves come from
    /// the first counts that still hold somebody. No count ever goes below nothing.
    #[must_use]
    pub fn take(&mut self, people: u64) -> Self {
        let all = self.people();
        let people = people.min(all);
        let mut left = self.counts();
        let mut taken = left.map(|count| {
            Part {
                part: u128::from(people),
                whole: u128::from(all.max(1)),
            }
            .of(count)
        });
        let mut short = people - taken.iter().sum::<u64>();
        for (count, taken) in left.iter_mut().zip(&mut taken) {
            let more = short.min(*count - *taken);
            *taken += more;
            short -= more;
            *count -= *taken;
        }
        let of = |[liberal, revolutionary, fascist, stranded]: [u64; 4]| Self {
            liberal,
            revolutionary,
            fascist,
            stranded,
        };
        *self = of(left);
        of(taken)
    }

    /// Strand up to `people` of those in `count`; returns how many are still to be stranded.
    fn strand(&mut self, people: u64, count: fn(&mut Self) -> &mut u64) -> u64 {
        let held = count(self);
        let moved = people.min(*held);
        *held -= moved;
        self.stranded += moved;
        people - moved
    }
}

/// How one household group leans: the people whom going along pays, and those with nothing to lose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GroupLeaning {
    pub holding: Leaning,
    pub nothing_to_lose: Leaning,
}

impl GroupLeaning {
    /// All of its people.
    #[must_use]
    pub const fn people(self) -> u64 {
        self.holding
            .people()
            .saturating_add(self.nothing_to_lose.people())
    }
}

/// Lean one group for one period, and age its memory by it.
///
/// Those who lost ground are the fallen part of the people whom going along still pays. Someone who newly lost ground
/// looks down where the movement had met them and up where it had not. When ground is won back, those who are no
/// longer threatened leave both sides, each by its share. Someone who took the offer keeps it as long as they are
/// threatened: a tie made afterwards does not turn them, and the way back runs through losing the rest of what they
/// defend (ADR366's gate).
#[must_use]
pub fn lean(showing: &Showing, memory: &mut GroupMemory) -> GroupLeaning {
    remember(&mut memory.paid, REMEMBERED_PERIODS, showing.paid_each);
    let holding = showing.holding.min(showing.people);
    let threatened = fall(&memory.paid).of(holding);
    let before = memory.looking_down.saturating_add(memory.turned);
    if threatened < before {
        let kept = Part {
            part: u128::from(memory.looking_down),
            whole: u128::from(before),
        };
        memory.looking_down = kept.nearest(threatened);
        memory.turned = threatened - memory.looking_down;
    } else {
        let newly = threatened - before;
        let down = showing.met.nearest(newly);
        memory.looking_down += down;
        memory.turned += newly - down;
    }
    let steady = holding - threatened;
    let nothing = showing.people - holding;
    // Those with something to lose come over only for at least that much.
    let provided_for = showing.provided_for.min(steady);
    let won = showing.won.min(nothing);
    let mut leaning = GroupLeaning {
        holding: Leaning {
            liberal: steady - provided_for,
            revolutionary: provided_for,
            ..Leaning::default()
        },
        nothing_to_lose: Leaning {
            liberal: nothing - won,
            revolutionary: won,
            ..Leaning::default()
        },
    };
    if showing.proven {
        leaning.holding.revolutionary += memory.looking_down;
    } else {
        leaning.holding.stranded += memory.looking_down;
    }
    let taken = showing.offered.nearest(memory.turned);
    leaning.holding.fascist += taken;
    leaning.holding.stranded += memory.turned - taken;
    // Whoever went without is stranded where no movement keeps them. Those with nothing to lose go without first, then
    // those who only went along, then those whose offer did not feed them.
    let already = leaning.holding.stranded;
    let without = showing.without.min(showing.people).saturating_sub(already);
    let without = leaning
        .nothing_to_lose
        .strand(without, |part| &mut part.liberal);
    let without = leaning.holding.strand(without, |part| &mut part.liberal);
    leaning.holding.strand(without, |part| &mut part.fascist);
    leaning
}

/// The people whom the movement's members met at a workplace this period, and what came of it: the one place where
/// a meeting counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Meeting {
    /// The people its members reached there.
    pub reached: u64,
    /// The people who work there.
    pub workers: u64,
    /// Whether the movement has proven that it can keep people alive.
    pub proven: bool,
}

/// Age a workplace's memory by one period of meetings.
///
/// Members reach anyone who works there, so those met before are among those met now, and only the others are met for
/// the first time. Of all those reached, the ones whom the transfer misses and who have not come over yet do so once
/// the movement has proven itself, which is the rule that runs the movements abroad (ADR392). `left_out` holds each
/// household group's people there whom the transfer misses. Someone who leaves that count, by better pay or by
/// leaving, is no longer among those who came over for having nothing to lose.
pub fn meet(
    memory: &mut WorkplaceMemory,
    meeting: &Meeting,
    left_out: &BTreeMap<FinalDemandPrincipalId, u64>,
) {
    memory.won.retain(|group, won| {
        let room = left_out
            .get(group)
            .copied()
            .unwrap_or(0)
            .saturating_mul(PERSON);
        *won = (*won).min(room);
        *won > 0
    });
    let workers = u128::from(meeting.workers);
    let met = memory.met_in_a_year().min(meeting.workers);
    let newly = Part {
        part: workers - u128::from(met),
        whole: workers.max(1),
    }
    .nearest(meeting.reached.min(meeting.workers));
    remember(&mut memory.met, YEAR_PERIODS, newly);
    let first = memory.met.iter().position(|met| *met > 0);
    memory.met.drain(..first.unwrap_or(memory.met.len()));
    if !meeting.proven || meeting.reached == 0 || workers == 0 {
        return;
    }
    for (group, people) in left_out {
        let won = memory.won.get(group).copied().unwrap_or(0);
        let open = people.saturating_mul(PERSON) - won;
        let joins = u128::from(meeting.reached.min(meeting.workers)) * u128::from(open) / workers;
        let joins = u64::try_from(joins).unwrap_or(open).min(open);
        if joins > 0 {
            memory.won.insert(*group, won + joins);
        }
    }
}

/// Those met longest ago are turned back first: they count as met no longer.
pub fn turn_back(memory: &mut WorkplaceMemory, people: u64) {
    let mut left = people;
    for met in &mut memory.met {
        let gone = left.min(*met);
        *met -= gone;
        left -= gone;
    }
    let first = memory.met.iter().position(|met| *met > 0);
    memory.met.drain(..first.unwrap_or(memory.met.len()));
}

#[cfg(test)]
#[path = "leaning_tests.rs"]
mod tests;
