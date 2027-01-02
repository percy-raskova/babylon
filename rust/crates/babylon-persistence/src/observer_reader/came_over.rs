//! What brought the people of each household group to the movement, as the class layer remembers it at a close (ADR425).
//!
//! The turn keeps this memory for its own next one, and a save holds it for its newest two periods alone. The view of a
//! turn is made while the turn still has it, so a view that the game kept can say it. One read again from the save can't.

use babylon_material_circuit::FinalDemandPrincipalId;
use babylon_tick::class_orientation;
use babylon_tick::material_world::{ClassHoursRegister, MaterialWorldRegister};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use super::saved_readings::wire;
use crate::michigan_economy;

/// The people of one group whom each thing reached. Somebody may have been reached by more than one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CameOver {
    /// Those whom its programs gave all they were short of, in the period of the last year that had the most.
    pub kept: u64,
    /// Those with nothing to lose whom its members talked with at work, once it had proven itself.
    pub met: u64,
    /// Those whose pay stopped buying what it did, and whom its members had met before.
    pub looking_down: u64,
}

/// What brought the people of every group that anything did.
pub(crate) type EveryGroup = BTreeMap<FinalDemandPrincipalId, CameOver>;

/// `None` where the register no longer holds the memory.
pub(super) fn read(register: &MaterialWorldRegister) -> Option<EveryGroup> {
    register.class_hours().map(of)
}

fn of(memory: &ClassHoursRegister) -> EveryGroup {
    let mut groups = EveryGroup::new();
    let by_nation = memory.nations.iter();
    let by_nation =
        by_nation.flat_map(|(home, nations)| nations.iter().map(move |row| (home, row)));
    for (home, group) in memory.groups.iter().chain(by_nation) {
        let row = groups.entry(*home).or_default();
        row.kept = row.kept.saturating_add(group.kept_in_a_year());
        row.looking_down = row.looking_down.saturating_add(group.looking_down);
    }
    for (home, met) in class_orientation::won_over(memory) {
        groups.entry(home).or_default().met = met;
    }
    groups.retain(|_, row| *row != CameOver::default());
    groups
}

/// The same as a saved view keeps it.
#[derive(Serialize, Deserialize)]
pub(super) struct Remembered(Vec<(String, CameOver)>);

impl From<&EveryGroup> for Remembered {
    fn from(groups: &EveryGroup) -> Self {
        let rows = groups.iter();
        Self(
            rows.map(|(home, row)| (michigan_economy::digest_hex(&home.as_bytes()), *row))
                .collect(),
        )
    }
}

impl Remembered {
    /// `None` where a row names no group.
    pub(super) fn groups(self) -> Option<EveryGroup> {
        let rows = self.0.into_iter();
        rows.map(|(home, row)| {
            Some((
                FinalDemandPrincipalId::from_bytes(wire::digest(&home)?),
                row,
            ))
        })
        .collect()
    }
}

#[cfg(test)]
#[path = "came_over_tests.rs"]
mod tests;
