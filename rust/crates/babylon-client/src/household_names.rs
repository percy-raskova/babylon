//! The household groups of a county, in the words the player reads. The books name a group by its budget's key.

use babylon_persistence::national_household_allocation::HouseholdBudgetKey;

const ALL: [HouseholdBudgetKey; 8] = [
    HouseholdBudgetKey::EarningNonowner,
    HouseholdBudgetKey::EarningOwner,
    HouseholdBudgetKey::NoEarnerNonowner,
    HouseholdBudgetKey::NoEarnerOwner,
    HouseholdBudgetKey::CollectiveResidence,
    HouseholdBudgetKey::PooledExternal,
    HouseholdBudgetKey::EarningLowerPaidHalf,
    HouseholdBudgetKey::EarningBetterPaidForty,
];

/// The plain name of a budget group. A group is told by how its homes stood as the game opened, and keeps that name when
/// somebody in it is hired or let go.
pub(crate) const fn name(group: HouseholdBudgetKey) -> &'static str {
    match group {
        HouseholdBudgetKey::EarningNonowner => "Paid households",
        HouseholdBudgetKey::EarningOwner => "Paid households with a business",
        HouseholdBudgetKey::NoEarnerNonowner => "Households that started unpaid",
        HouseholdBudgetKey::NoEarnerOwner => "Business owners who started unpaid",
        HouseholdBudgetKey::CollectiveResidence => "Shelters and group homes",
        HouseholdBudgetKey::PooledExternal => "People outside the county",
        HouseholdBudgetKey::EarningLowerPaidHalf => "The lower-paid half",
        HouseholdBudgetKey::EarningBetterPaidForty => "The better-paid 40%",
    }
}

/// The homes in Wayne that the game sets apart as it opens, by what they are. Each is a few people with books of their own,
/// and a budget group's name would say "others" of them.
const SET_APART: [(&str, &str); 3] = [
    ("wayne-aid-donor", "Homes that give mutual aid"),
    ("wayne-aid-recipient", "Homes that get mutual aid"),
    (
        "wayne-household-support-claimants",
        "Homes that ask for county relief",
    ),
];

/// The plain name of a group of homes: what it is where the game set it apart, else its budget's, else its own.
pub(crate) fn of(local_name: &str, budget: Option<HouseholdBudgetKey>) -> String {
    let apart = SET_APART.into_iter().find(|(key, _)| *key == local_name);
    apart
        .map(|(_, plain)| plain)
        .or_else(|| budget.map(name))
        .unwrap_or(local_name)
        .to_owned()
}

/// The name a county's book gives a line, with a budget's key in it said in plain words. A role after the key, such as
/// the claimants', stays. Any other name is returned as it stands.
pub(crate) fn plain(label: &str) -> String {
    let (key, role) = label
        .split_once(" (")
        .map_or((label, None), |(key, role)| (key, Some(role)));
    ALL.into_iter()
        .find(|group| group.label() == key)
        .map_or_else(
            || label.to_owned(),
            |group| match role {
                Some(role) => format!("{} ({role}", name(group)),
                None => name(group).to_owned(),
            },
        )
}

#[cfg(test)]
mod tests {
    use super::{name, of, plain, HouseholdBudgetKey, ALL};

    #[test]
    fn homes_set_apart_go_by_what_they_are_and_every_other_group_by_its_budget() {
        let unpaid = Some(HouseholdBudgetKey::NoEarnerNonowner);
        assert_eq!(
            of("wayne-aid-recipient", unpaid),
            "Homes that get mutual aid"
        );
        assert_eq!(of("7f3a", unpaid), "Households that started unpaid");
        assert_eq!(of("7f3a", None), "7f3a");
    }

    #[test]
    fn no_budget_key_is_left_in_a_name_and_every_other_name_stands() {
        for group in ALL {
            assert_eq!(plain(group.label()), name(group));
            assert!(!name(group).contains('-') || name(group).contains("-paid"));
        }
        assert_eq!(
            plain("no-earner-nonowner (claimants)"),
            "Households that started unpaid (claimants)"
        );
        for other in [
            "City PD payroll",
            "Wayne County: Public provisioning (state)",
        ] {
            assert_eq!(plain(other), other);
        }
    }
}
