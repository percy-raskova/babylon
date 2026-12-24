//! The party name a member goes by (ADR412).
//!
//! The roster knows a member as a household group or a slice of one, keyed by a digest, and no
//! source gives the people in it a name. The organization still has to call each member something,
//! so it gives them a party name: a first name and a second name picked by the member's own
//! identity. It is a label the organization uses. It says nothing of who the people are, so the
//! first names suit anyone and the second names are plain things, not surnames that would
//! suggest a people or a country.
//!
//! The name is a pure function of the identity. Every reader gives a member the same one, it
//! holds for as long as the member does, and no saved byte or draw changes for it. Two members of
//! one roster can share a name, as people do: one roster of thirty in fifteen has such a pair.
use crate::OrganizationMemberId;

const FIRST: [&str; 64] = [
    "Alex", "Ari", "Ash", "Avery", "Billie", "Blake", "Bobbie", "Cam", "Casey", "Charlie", "Corey",
    "Dale", "Dana", "Devon", "Drew", "Ellis", "Emery", "Fran", "Frankie", "Gale", "Hollis",
    "Jackie", "Jamie", "Jay", "Jess", "Jo", "Jordan", "Jules", "Kai", "Kelly", "Kim", "Kit", "Lee",
    "Leslie", "Lou", "Marion", "Max", "Micah", "Morgan", "Nicky", "Noor", "Pat", "Quinn", "Ray",
    "Reese", "Remy", "Rene", "Robin", "Ronnie", "Rory", "Rowan", "Sage", "Sam", "Sandy", "Sasha",
    "Shea", "Skyler", "Stevie", "Sydney", "Taylor", "Terry", "Toni", "Tracy", "Val",
];

const SECOND: [&str; 96] = [
    "Anchor", "Anvil", "Apple", "Arrow", "Aspen", "Barley", "Beacon", "Bell", "Birch", "Bramble",
    "Brass", "Bridge", "Bright", "Brook", "Cable", "Candle", "Canyon", "Cedar", "Chalk", "Clover",
    "Coal", "Compass", "Copper", "Cotton", "Crane", "Crow", "Dawn", "Drum", "Elm", "Ember",
    "Falcon", "Fern", "Finch", "Flint", "Forge", "Frost", "Furnace", "Garnet", "Granite", "Gravel",
    "Hammer", "Harbor", "Harvest", "Hawk", "Hazel", "Heron", "Hickory", "Iron", "Juniper",
    "Kettle", "Kiln", "Ladder", "Lake", "Lantern", "Lark", "Linden", "Loom", "Magpie", "Maple",
    "March", "Marsh", "Meadow", "Mortar", "Needle", "North", "Oak", "Orchard", "Pepper", "Pine",
    "Plow", "Quarry", "Rail", "Raven", "Reed", "Ridge", "River", "Rivet", "Rust", "Saffron",
    "Salt", "Sparrow", "Spindle", "Steel", "Stone", "Storm", "Swift", "Thistle", "Thunder",
    "Timber", "Torch", "Vine", "Walnut", "Whistle", "Willow", "Winter", "Wren",
];

impl OrganizationMemberId {
    /// The name the organization calls this member by, like "Sasha Flint".
    #[must_use]
    pub fn party_name(self) -> String {
        let [first_high, first_low, second_high, second_low, ..] = self.to_bytes();
        let pick = |high, low, names: &[&'static str]| {
            let index = usize::from(u16::from_be_bytes([high, low]))
                .checked_rem(names.len())
                .unwrap_or_default();
            names.get(index).copied().unwrap_or_default()
        };
        format!(
            "{} {}",
            pick(first_high, first_low, &FIRST),
            pick(second_high, second_low, &SECOND)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{FIRST, SECOND};
    use crate::OrganizationMemberId;
    use std::collections::BTreeSet;

    #[test]
    fn a_member_keeps_one_name() {
        let member = OrganizationMemberId::derive(90, [7; 32]);
        assert_eq!(member.party_name(), member.party_name());
        assert_eq!(
            OrganizationMemberId::from_bytes([0; 32]).party_name(),
            "Alex Anchor"
        );
        assert_eq!(
            OrganizationMemberId::from_bytes([0xff; 32]).party_name(),
            "Val Needle"
        );
    }

    #[test]
    fn no_name_stands_twice_in_a_list() {
        assert_eq!(FIRST.iter().collect::<BTreeSet<_>>().len(), FIRST.len());
        assert_eq!(SECOND.iter().collect::<BTreeSet<_>>().len(), SECOND.len());
    }

    #[test]
    fn few_of_thirty_members_share_a_name() {
        let names: BTreeSet<String> = (1..=30)
            .map(|byte| OrganizationMemberId::derive(90, [byte; 32]).party_name())
            .collect();
        assert!(names.len() >= 28, "{names:?}");
    }
}
