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
    protected: u64,
    routine: HouseholdTimeCommitment,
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
        let (basis, protected, provisioning) = match household.kind {
            HouseholdKind::Ordinary => (
                HouseholdTimeBasis::Households,
                builder
                    .policy
                    .household_time
                    .ordinary_protected_hours_per_household,
                builder
                    .policy
                    .household_time
                    .ordinary_provisioning_hours_per_household,
            ),
            HouseholdKind::CollectiveResidence => (
                HouseholdTimeBasis::Persons,
                builder
                    .policy
                    .household_time
                    .collective_protected_hours_per_person,
                builder
                    .policy
                    .household_time
                    .collective_provisioning_hours_per_person,
            ),
        };
        let time = &builder.policy.household_time;
        let surveyed = match (household.kind, &time.unpaid_work) {
            (HouseholdKind::Ordinary, Some(work)) => Some(
                work.hours_at(household.location)
                    .ok_or(NationalOpeningError::Policy)?,
            ),
            _ => None,
        };
        let terms = match surveyed {
            None => DayTerms {
                hours: time.hours_per_eligible_person,
                protected,
                routine: HouseholdTimeCommitment {
                    basis,
                    hours_per_basis: provisioning,
                },
            },
            // The day grows by the hours of the survey, and the hours the day already kept for housework stay kept,
            // so what is left over to give is the same to the hour (ADR461).
            Some(hours) => DayTerms {
                hours: time
                    .hours_per_eligible_person
                    .checked_add(hours)
                    .ok_or(NationalOpeningError::Arithmetic)?,
                protected: protected
                    .checked_add(provisioning)
                    .ok_or(NationalOpeningError::Arithmetic)?,
                routine: HouseholdTimeCommitment {
                    basis: HouseholdTimeBasis::EligiblePersons,
                    hours_per_basis: hours,
                },
            },
        };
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
            protected: HouseholdTimeCommitment {
                basis,
                hours_per_basis: terms.protected,
            },
            routine_provisioning: terms.routine,
            unmet_burdens: burdens,
        });
    }
    builder.opening.policies.household_time_policy = policies;
    builder.opening.policies.household_time =
        HouseholdTimeAccounting::Modeled(HouseholdTimeBook::default());
    Ok(())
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
                let designed = u64::try_from(
                    u128::from(household.persons)
                        * u128::from(builder.policy.household_time.external_eligible_persons_bps)
                        / 10_000,
                )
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
