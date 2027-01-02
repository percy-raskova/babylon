//! Captured resident eligibility reaches the sole material-time account.
use super::{Builder, NationalOpeningError, Result};
use crate::economic_catalog::EconomicHouseholdSeed;
use crate::national_household_allocation::HouseholdBudgetKey;
use crate::national_household_time_allocation::NationalHouseholdTimeAllocation;
use babylon_material_circuit::AccountId;

use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    FinalDemandPrincipalId, HouseholdKind, HouseholdNeedBasis, HouseholdTimeAccounting,
    HouseholdTimeBasis, HouseholdTimeBook, HouseholdTimeCommitment, HouseholdTimePolicy,
    HouseholdUnmetTimeBurden,
};
use std::collections::BTreeMap;

/// The day of an eligible person of one household, and the first claims on it.
struct DayTerms {
    hours: u64,
    protected: HouseholdTimeCommitment,
    routine: HouseholdTimeCommitment,
}

/// The day of one household's people: longer by its survey's hours where one covers it, so that what is left over to
/// give stays the same to the hour (ADR461).
fn day_terms(builder: &Builder<'_>, household: &EconomicHouseholdSeed) -> Result<DayTerms> {
    let time = &builder.policy.household_time;
    let per_basis = |basis, hours_per_basis| HouseholdTimeCommitment {
        basis,
        hours_per_basis,
    };
    if household.kind == HouseholdKind::CollectiveResidence {
        let basis = HouseholdTimeBasis::Persons;
        return Ok(DayTerms {
            hours: time.hours_per_eligible_person,
            protected: per_basis(basis, time.collective_protected_hours_per_person),
            routine: per_basis(basis, time.collective_provisioning_hours_per_person),
        });
    }
    let basis = HouseholdTimeBasis::Households;
    let protected = time.ordinary_protected_hours_per_household;
    let provisioning = time.ordinary_provisioning_hours_per_household;
    let Some(work) = &time.unpaid_work else {
        return Ok(DayTerms {
            hours: time.hours_per_eligible_person,
            protected: per_basis(basis, protected),
            routine: per_basis(basis, provisioning),
        });
    };
    let surveyed = work
        .hours_at(household.location)
        .ok_or(NationalOpeningError::Policy)?;
    // The hours the day already kept for housework stay kept.
    let kept = protected
        .checked_add(provisioning)
        .ok_or(NationalOpeningError::Arithmetic)?;
    Ok(DayTerms {
        hours: time
            .hours_per_eligible_person
            .checked_add(surveyed)
            .ok_or(NationalOpeningError::Arithmetic)?,
        protected: per_basis(basis, kept),
        routine: per_basis(HouseholdTimeBasis::EligiblePersons, surveyed),
    })
}

pub(super) fn wire(
    builder: &mut Builder<'_>,
    domestic: &NationalHouseholdTimeAllocation,
) -> Result<()> {
    let mut workforce = BTreeMap::<FinalDemandPrincipalId, u64>::new();
    for pool in &builder.opening.staffing {
        for member in &pool.members {
            let total = workforce.entry(member.member.household_id()).or_default();
            *total = total
                .checked_add(member.member.labor_force())
                .ok_or(NationalOpeningError::Arithmetic)?;
        }
    }
    let mut policies = Vec::with_capacity(builder.opening.households.len());
    for household in &builder.opening.households {
        let key = *builder
            .household_keys
            .get(&household.principal_id)
            .ok_or(NationalOpeningError::Identity)?;
        let force = workforce.get(&household.principal_id).copied().unwrap_or(0);
        let eligible = eligibility(builder, household, key, force, domestic)?;
        let terms = day_terms(builder, household)?;
        super::quantity(eligible, terms.hours)?;
        let mut burdens = Vec::new();
        for (key, hours) in &builder.policy.household_time.unmet_hours_per_unit {
            let need = builder
                .policy
                .household_needs
                .iter()
                .find(|need| need.key == *key)
                .ok_or(NationalOpeningError::Policy)?;
            if household.kind == HouseholdKind::CollectiveResidence
                && need.basis == HouseholdNeedBasis::Households
            {
                continue;
            }
            let good = builder.commodity(key)?;
            burdens.push(HouseholdUnmetTimeBurden {
                good_id: good.good_id,
                unit_id: good.unit_id,
                hours_per_unmet_unit: *hours,
            });
        }
        policies.push(HouseholdTimePolicy {
            principal_id: household.principal_id,
            labor_unit_id: builder.labor_unit,
            eligible_persons: eligible,
            hours_per_eligible_person: terms.hours,
            protected: terms.protected,
            routine_provisioning: terms.routine,
            unmet_burdens: burdens,
            hours_without_a_home: hours_without_a_home(builder, household),
        });
    }
    builder.opening.policies.household_time_policy = policies;
    builder.opening.policies.household_time =
        HouseholdTimeAccounting::Modeled(HouseholdTimeBook::default());
    Ok(())
}

/// The hours a household of the group loses in a period without a home: none away from the county with homes.
fn hours_without_a_home(builder: &Builder<'_>, household: &EconomicHouseholdSeed) -> u64 {
    let Some(homes) = &builder.policy.homes else {
        return 0;
    };
    let here = EconomicLocation::domestic_county(homes.county)
        .is_ok_and(|county| county == household.location);
    if here && household.kind == HouseholdKind::Ordinary {
        homes.without.hours_lost
    } else {
        0
    }
}

fn eligibility(
    builder: &Builder<'_>,
    household: &EconomicHouseholdSeed,
    key: HouseholdBudgetKey,
    workforce: u64,
    domestic: &NationalHouseholdTimeAllocation,
) -> Result<u64> {
    let eligible = if let Some(eligible) = builder.eligible_overrides.get(&household.principal_id) {
        *eligible
    } else {
        if builder
            .domain(
                AccountId::Household(household.principal_id),
                household.location,
            )?
            .representative
            .is_some()
        {
            return Err(NationalOpeningError::Identity);
        }
        match household.location {
            EconomicLocation::County(county) => {
                let rows = domestic
                    .county(county.geoid())
                    .map_err(NationalOpeningError::HouseholdTime)?
                    .budgets();
                rows.binary_search_by_key(&key, |row| row.key)
                    .map(|index| rows[index].eligible_16_plus)
                    .map_err(|_| NationalOpeningError::Identity)?
            }
            EconomicLocation::Foreign(_) | EconomicLocation::Dependency(_) => {
                let owners_abroad =
                    builder.policy.abroad_owning_class && key == HouseholdBudgetKey::NoEarnerOwner;
                if key != HouseholdBudgetKey::PooledExternal && !owners_abroad {
                    return Err(NationalOpeningError::Identity);
                }
                let share = match builder.policy.lives(household.location) {
                    Some(lives) => 10_000 - lives.ages_bps[0],
                    None => builder
                        .policy
                        .household_time
                        .external_eligible_persons_bps
                        .ok_or(NationalOpeningError::Policy)?,
                };
                let designed =
                    u64::try_from(u128::from(household.persons) * u128::from(share) / 10_000)
                        .map_err(|_| NationalOpeningError::Arithmetic)?;
                designed.max(workforce)
            }
        }
    };
    if workforce > eligible || eligible > household.persons {
        return Err(NationalOpeningError::SourceScope);
    }
    super::quantity(
        eligible,
        builder.policy.household_time.hours_per_eligible_person,
    )?;
    Ok(eligible)
}
