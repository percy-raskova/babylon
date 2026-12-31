//! The hours the organization's members gave in a period by who gave them, and those of them that count for holding its
//! county.
//!
//! The Director's ruling of 2026-12-31 (R261231): "Only members who are with the movement would count toward holding the
//! county, so winning a raise doesn't win it by itself." The class rules say how many of a household group's people are
//! with the movement (`class/revolutionary`) and not which: its members are taken for the first of them. The organizer
//! and the cadre are the movement's own, and all their hours count.

use babylon_material_circuit::FinalDemandPrincipalId;
use std::collections::BTreeMap;

/// What the member households of one group gave in a period.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CrewGave {
    /// The group's member households.
    pub households: u64,
    /// Their hours for meetings' tasks, talks and struck work.
    pub hours: u64,
    /// Their hours at a program that takes hours of its own: common land or care.
    pub at_programs: u64,
}

/// The hours the organization's members gave in a period.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MembersGave {
    /// Those of the organizer and the cadre.
    pub cadre: u64,
    /// Those of every other member, by household group.
    pub crews: BTreeMap<FinalDemandPrincipalId, CrewGave>,
}

impl MembersGave {
    /// The hours that count for holding the county, where `with` is how many people of a group are with the movement
    /// and a household is asked for `most` hours a period at the most: no program's own hours count beyond those.
    #[must_use]
    pub fn hold(&self, most: u64, with: impl Fn(FinalDemandPrincipalId) -> u64) -> u64 {
        self.crews.iter().fold(self.cadre, |sum, (group, crew)| {
            let at_programs = crew.at_programs.min(crew.households.saturating_mul(most));
            let given = u128::from(crew.hours.saturating_add(at_programs));
            let with = u128::from(with(*group).min(crew.households));
            let counted = given * with / u128::from(crew.households.max(1));
            sum.saturating_add(u64::try_from(counted).unwrap_or(u64::MAX))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn group(byte: u8) -> FinalDemandPrincipalId {
        FinalDemandPrincipalId::from_bytes([byte; 32])
    }

    fn gave(households: u64, hours: u64, at_programs: u64) -> MembersGave {
        let crew = CrewGave {
            households,
            hours,
            at_programs,
        };
        MembersGave {
            cadre: 40,
            crews: BTreeMap::from([(group(1), crew)]),
        }
    }

    #[test]
    fn a_crew_that_only_won_a_raise_counts_nothing_and_the_cadre_still_do() {
        assert_eq!(gave(100, 300, 0).hold(3, |_| 0), 40);
    }

    #[test]
    fn a_crew_counts_for_the_part_of_it_that_is_with_the_movement() {
        assert_eq!(gave(100, 300, 0).hold(3, |_| 25), 40 + 75);
        // More of the group than its members changes nothing: only members give hours.
        assert_eq!(gave(100, 300, 0).hold(3, |_| 5_000), 40 + 300);
    }

    #[test]
    fn a_programs_own_hours_count_up_to_the_most_a_household_is_asked_for() {
        assert_eq!(gave(100, 0, 2_000).hold(3, |_| 100), 40 + 300);
        assert_eq!(gave(100, 0, 200).hold(3, |_| 100), 40 + 200);
    }

    #[test]
    fn a_group_whose_members_all_left_counts_nothing() {
        assert_eq!(gave(0, 300, 0).hold(3, |_| 100), 40);
    }
}
