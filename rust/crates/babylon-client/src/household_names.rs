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

/// The plain name of a budget group.
pub(crate) const fn name(group: HouseholdBudgetKey) -> &'static str {
    match group {
        HouseholdBudgetKey::EarningNonowner => "Paid households",
        HouseholdBudgetKey::EarningOwner => "Paid households with a business",
        HouseholdBudgetKey::NoEarnerNonowner => "Households nobody pays",
        HouseholdBudgetKey::NoEarnerOwner => "Business owners nobody pays",
        HouseholdBudgetKey::CollectiveResidence => "Shelters and group homes",
        HouseholdBudgetKey::PooledExternal => "People outside the county",
        HouseholdBudgetKey::EarningLowerPaidHalf => "The lower-paid half",
        HouseholdBudgetKey::EarningBetterPaidForty => "The better-paid 40%",
    }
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
    use super::{name, plain, ALL};

    #[test]
    fn no_budget_key_is_left_in_a_name_and_every_other_name_stands() {
        for group in ALL {
            assert_eq!(plain(group.label()), name(group));
            assert!(!name(group).contains('-') || name(group).contains("-paid"));
        }
        assert_eq!(
            plain("no-earner-nonowner (claimants)"),
            "Households nobody pays (claimants)"
        );
        for other in [
            "City PD payroll",
            "Wayne County: Public provisioning (state)",
        ] {
            assert_eq!(plain(other), other);
        }
    }
}
