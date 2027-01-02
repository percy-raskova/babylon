//! How far a contradiction reaches, and the place that decides it (ADR426).
//!
//! Places nest: a household in a crew, a crew in a county, a county in a state, a state in a country, a country in the
//! world. A contradiction stands at the smallest place that holds everyone who acted in it. It is decided at the
//! smallest place whose own amounts give the answer that everybody's give, and that every wider place gives too, so
//! that a chance agreement decides nothing.
//!
//! Nothing here is drawn, weighed or rounded, and nothing says which side prevails: the caller's own rule does.

use serde::{Deserialize, Serialize};

/// How far a place reaches, narrowest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Level {
    Household,
    /// The people of one workplace, the tenants of one landlord, or the people held in one prison.
    Crew,
    County,
    State,
    /// The country, or one region abroad.
    Country,
    World,
}

impl Level {
    pub const ALL: [Self; 6] = [
        Self::Household,
        Self::Crew,
        Self::County,
        Self::State,
        Self::Country,
        Self::World,
    ];
}

/// The level that decides a question: `answers` holds the answer that the amounts from inside a place give, for the
/// place at each level, narrowest first. It is the smallest level from which every wider one gives the answer of the
/// world.
#[must_use]
pub fn decided_from<A: PartialEq>(answers: &[A; 6]) -> Level {
    let [.., whole] = answers;
    Level::ALL
        .into_iter()
        .zip(answers)
        .rev()
        .take_while(|(_, answer)| *answer == whole)
        .last()
        .map_or(Level::World, |(level, _)| level)
}

#[cfg(test)]
#[path = "level_tests.rs"]
mod tests;
