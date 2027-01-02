//! Source age controls reach the admitted material account, not only authoring text.
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::HouseholdTimePolicy;
use babylon_material_circuit::{CircuitAccounting, HouseholdTimeAccounting, HouseholdTimeBasis};
use babylon_persistence::economic_catalog::EconomicHouseholdSeed;
use babylon_persistence::economic_catalog::EconomicOpening;
use babylon_persistence::national_economy::NationalGamePolicy;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn assert_time(
    opening: &EconomicOpening,
    policy: &NationalGamePolicy,
    catchments: usize,
) {
    let compiled = opening.compile().expect("the authored scenario compiles");
    let CircuitAccounting::Monetary(economy) = &compiled.state.accounting else {
        panic!("national play needs funded household accounts");
    };
    let HouseholdTimeAccounting::Modeled(book) = &economy.household_time else {
        panic!("captured national time controls must reach the material engine");
    };
    assert!(book.receipts.is_empty() && book.contributions.is_empty());
    assert_eq!(
        compiled.catalog.household_time_policy.len(),
        opening.households.len()
    );
    assert!(compiled
        .catalog
        .household_time_policy
        .windows(2)
        .all(|pair| pair[0].principal_id < pair[1].principal_id));
    let residents: BTreeMap<_, _> = opening
        .households
        .iter()
        .map(|household| (household.principal_id, household))
        .collect();
    let mut workforce = BTreeMap::<_, u64>::new();
    for workplace in &opening.staffing {
        for member in &workplace.members {
            let count = workforce.entry(member.member.household_id()).or_default();
            *count = count
                .checked_add(member.member.labor_force())
                .expect("the fixture arithmetic stays in range");
        }
    }
    let mut domestic_eligible = 0_u64;
    let mut domestic_locations = BTreeSet::new();
    let mut external = 0;
    for time in &compiled.catalog.household_time_policy {
        let household = residents[&time.principal_id];
        let counted_force = workforce
            .get(&time.principal_id)
            .copied()
            .unwrap_or_default();
        assert_household_time(time, household, counted_force, policy);
        if matches!(household.location, EconomicLocation::County(_)) {
            domestic_eligible = domestic_eligible
                .checked_add(time.eligible_persons)
                .expect("the fixture arithmetic stays in range");
            domestic_locations.insert(household.location);
        } else {
            external += 1;
            let share = policy
                .lives(household.location)
                .map(|lives| 10_000 - lives.ages_bps[0])
                .or(policy.household_time.external_eligible_persons_bps)
                .expect("a region's own ages, or the one mix");
            let designed =
                u64::try_from(u128::from(household.persons) * u128::from(share) / 10_000)
                    .expect("the fixture value fits the target range");
            assert_eq!(time.eligible_persons, designed.max(counted_force));
        }
    }
    assert_eq!(domestic_eligible, 270_181_636);
    assert_eq!(
        domestic_locations.len(),
        catchments,
        "one real hub per final catchment"
    );
    assert_eq!(external, 17);
}

fn assert_household_time(
    time: &HouseholdTimePolicy,
    household: &EconomicHouseholdSeed,
    counted_force: u64,
    policy: &NationalGamePolicy,
) {
    assert!(time.eligible_persons <= household.persons);
    assert!(counted_force <= time.eligible_persons);
    assert_eq!(
        time.hours_per_eligible_person,
        policy.household_time.hours_per_eligible_person
    );
    assert!(
        counted_force
            .checked_mul(policy.work_hours_per_person)
            .expect("the fixture arithmetic stays in range")
            <= time
                .eligible_persons
                .checked_mul(time.hours_per_eligible_person)
                .expect("the fixture arithmetic stays in range")
    );
    let collective = household.households == 0;
    assert_eq!(
        time.protected.basis,
        if collective {
            HouseholdTimeBasis::Persons
        } else {
            HouseholdTimeBasis::Households
        }
    );
    assert_eq!(time.routine_provisioning.basis, time.protected.basis);
    assert_eq!(
        time.protected.hours_per_basis,
        if collective {
            32
        } else {
            policy.household_time.ordinary_protected_hours_per_household
        }
    );
    assert_eq!(
        time.routine_provisioning.hours_per_basis,
        if collective {
            64
        } else {
            policy
                .household_time
                .ordinary_provisioning_hours_per_household
        }
    );
    let food = &policy.commodities["food"];
    assert_eq!(time.unmet_burdens.len(), 1);
    assert_eq!(
        (time.unmet_burdens[0].good_id, time.unmet_burdens[0].unit_id),
        (food.good_id, food.unit_id)
    );
    assert_eq!(time.unmet_burdens[0].hours_per_unmet_unit, 20);
}
