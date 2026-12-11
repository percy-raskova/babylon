//! Actual residual household time, shared by every organizational alias.
use super::MaterialWorldError;
use babylon_kernel::content_digest;
use babylon_material_circuit::{
    CircuitAccounting, FinalDemandPrincipalId, HouseholdContributionUse, HouseholdTimeAccounting,
    HouseholdTimeBook, MaterialCircuitState,
};
use babylon_practice_contract::OrganizerChoice;
use babylon_practice_contract::{
    OrganizerConfig, OrganizerError, OrganizerHouseholdBinding, OrganizerPeriodJournalEntries,
    OrganizerPeriodTimeResources, OrganizerState, OrganizerTimeBinding, OrganizerTimeBindingMode,
    PracticeResourceAllocationMode, PracticeResourceCapacity, PracticeResourceId,
    PracticeResourceOwner, PracticeUnitId,
};
use std::collections::BTreeMap;
use std::collections::BTreeSet;

pub(super) fn book(state: &MaterialCircuitState) -> Result<&HouseholdTimeBook, MaterialWorldError> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Err(MaterialWorldError::Organizer(
            OrganizerError::TimeBindingMismatch,
        ));
    };
    let HouseholdTimeAccounting::Modeled(book) = &economy.household_time else {
        return Err(MaterialWorldError::Organizer(
            OrganizerError::TimeBindingMismatch,
        ));
    };
    Ok(book)
}

/// Empty the budget of each household in `households`: those City PD holds a member of
/// (ADR344 R1). The budget stays in `resources`, so the period still names the household, and
/// the member gives no hours.
pub(super) fn withhold(
    resources: &mut OrganizerPeriodTimeResources,
    bindings: &[OrganizerHouseholdBinding],
    households: &[[u8; 32]],
) {
    for binding in bindings {
        if !households.contains(&binding.principal_id) {
            continue;
        }
        let budgets: Vec<_> = resources
            .bindings
            .iter()
            .filter(|row| row.contributor_id == binding.contributor_id)
            .map(|row| row.budget_id)
            .collect();
        for capacity in &mut resources.capacities {
            if budgets.contains(&capacity.resource_id) {
                capacity.available = 0;
            }
        }
    }
}

/// The period's household time budgets, with the hours of each household in `withheld` held
/// back.
pub(super) fn resources(
    state: &MaterialCircuitState,
    config: &OrganizerConfig,
    period: u64,
    withheld: &[[u8; 32]],
) -> Result<OrganizerPeriodTimeResources, MaterialWorldError> {
    let OrganizerTimeBindingMode::Household { bindings } = &config.time_binding else {
        return Err(MaterialWorldError::Organizer(
            OrganizerError::TimeBindingMismatch,
        ));
    };
    let time = book(state)?;
    let rows: BTreeMap<_, _> = time
        .receipts
        .iter()
        .map(|row| (row.principal_id, row))
        .collect();
    let mut spent = BTreeMap::<_, u64>::new();
    for receipt in &time.contributions {
        if receipt.period != period {
            return Err(MaterialWorldError::PeriodMismatch);
        }
        let value = spent.entry(receipt.contribution.principal_id).or_default();
        *value = value
            .checked_add(receipt.contribution.hours)
            .ok_or(MaterialWorldError::Arithmetic)?;
    }
    let mut capacities = BTreeMap::new();
    let mut linked = Vec::with_capacity(bindings.len());
    let mut unit = None;
    for binding in bindings {
        let principal = FinalDemandPrincipalId::from_bytes(binding.principal_id);
        let row = rows.get(&principal).ok_or(MaterialWorldError::Organizer(
            OrganizerError::TimeCapacityMissing,
        ))?;
        if row.period != period || unit.is_some_and(|value| value != row.labor_unit_id) {
            return Err(MaterialWorldError::Organizer(
                OrganizerError::TimeUnitMismatch,
            ));
        }
        unit = Some(row.labor_unit_id);
        let mut identity = b"babylon.household-organizer-budget.v1\0".to_vec();
        identity.extend_from_slice(&principal.as_bytes());
        identity.extend_from_slice(&row.labor_unit_id.as_bytes());
        let resource_id = PracticeResourceId::from_bytes(content_digest::sha256_of(&identity));
        let available = row
            .contribution_available_hours
            .checked_sub(*spent.get(&principal).unwrap_or(&0))
            .ok_or(MaterialWorldError::Arithmetic)?;
        capacities.insert(
            resource_id,
            PracticeResourceCapacity {
                resource_id,
                owner: PracticeResourceOwner::Shared,
                unit_id: PracticeUnitId::from_bytes(row.labor_unit_id.as_bytes()),
                mode: PracticeResourceAllocationMode::DivisibleProRata,
                available,
            },
        );
        linked.push(OrganizerTimeBinding {
            contributor_id: binding.contributor_id,
            budget_id: resource_id,
        });
    }
    let unit = unit.ok_or(MaterialWorldError::Organizer(
        OrganizerError::TimeCapacityMissing,
    ))?;
    let mut resources = OrganizerPeriodTimeResources {
        period,
        unit_id: PracticeUnitId::from_bytes(unit.as_bytes()),
        bindings: linked,
        capacities: capacities.into_values().collect(),
    };
    withhold(&mut resources, bindings, withheld);
    Ok(resources)
}

#[allow(
    clippy::too_many_lines,
    reason = "one ordered pass joins receipt, collection and witness hour identities before the material debit"
)]
pub(super) fn uses(
    config: &OrganizerConfig,
    organizer: &OrganizerState,
    entries: &OrganizerPeriodJournalEntries,
    period: u64,
    material: &MaterialCircuitState,
) -> Result<Vec<HouseholdContributionUse>, MaterialWorldError> {
    let OrganizerTimeBindingMode::Household { bindings } = &config.time_binding else {
        return Err(MaterialWorldError::Organizer(
            OrganizerError::TimeBindingMismatch,
        ));
    };
    babylon_practice_contract::validate_organizer_pair(config, organizer)?;
    if entries.period != period {
        return Err(MaterialWorldError::PeriodMismatch);
    }
    let principals: BTreeMap<_, _> = bindings
        .iter()
        .map(|binding| {
            (
                binding.contributor_id,
                FinalDemandPrincipalId::from_bytes(binding.principal_id),
            )
        })
        .collect();
    let mut result = Vec::new();
    for receipt in babylon_practice_contract::organizer_period_receipts(entries) {
        if receipt.choice == OrganizerChoice::Collect {
            let row = entries
                .collection_receipts
                .iter()
                .find(|row| row.practice == *receipt)
                .ok_or(MaterialWorldError::Wire)?;
            babylon_practice_contract::validate_organizer_collection_fact(
                config,
                &row.commitment,
                &row.fact,
            )?;
            if row.fact.performed_hours > 0 {
                let time = book(material)?;
                if time
                    .receipts
                    .iter()
                    .filter(|actual| {
                        actual.period == period
                            && actual.principal_id.as_bytes() == row.fact.household_principal_id
                            && actual.labor_unit_id.as_bytes() == row.fact.labor_unit_id
                    })
                    .count()
                    != 1
                {
                    return Err(MaterialWorldError::Wire);
                }
                if time
                    .contributions
                    .iter()
                    .filter(|actual| {
                        actual.period == period
                            && actual.contribution.use_id == row.fact.contribution_use_id
                            && actual.contribution.principal_id.as_bytes()
                                == row.fact.household_principal_id
                            && actual.contribution.actor_id == row.fact.actor_id
                            && actual.contribution.contributor_id == row.fact.contributor_id
                            && actual.contribution.hours == row.fact.performed_hours
                    })
                    .count()
                    != 1
                {
                    return Err(MaterialWorldError::Wire);
                }
            }
        }
    }
    let uses = entries
        .receipts()
        .filter(|receipt| receipt.choice != OrganizerChoice::Collect)
        .flat_map(|receipt| {
            receipt
                .time_use
                .iter()
                .map(|usage| (&receipt.receipt_id, usage))
        })
        .chain(entries.hearing.iter().flat_map(|hearing| {
            hearing
                .time_use
                .iter()
                .map(|usage| (&hearing.receipt_id, usage))
        }))
        .chain(entries.meeting.iter().flat_map(|meeting| {
            meeting
                .time_use
                .iter()
                .map(|usage| (&meeting.receipt_id, usage))
        }))
        // The held doctrine nodes' upkeep is the organizer body's own hours (PER-403).
        .chain(entries.doctrine.iter().flat_map(|upkeep| {
            upkeep
                .time_use
                .iter()
                .map(|usage| (&upkeep.receipt_id, usage))
        }));
    for (receipt_id, usage) in uses {
        let principal_id =
            *principals
                .get(&usage.contributor_id)
                .ok_or(MaterialWorldError::Organizer(
                    OrganizerError::TimeBindingMismatch,
                ))?;
        result.push(HouseholdContributionUse {
            use_id: babylon_practice_contract::household_contribution_use_id(
                receipt_id,
                usage.actor_id,
                usage.contributor_id,
            ),
            principal_id,
            actor_id: usage.actor_id,
            contributor_id: usage.contributor_id,
            hours: usage.hours,
        });
    }
    result.sort_by_key(|usage| usage.use_id);
    // The witness is independent evidence that the period's household hours
    // were debited exactly once; a missing debit must refuse rather than re-spend.
    if let Some(witness) = &organizer.last_period_time_witness {
        if witness.period == period {
            let mut charged: BTreeSet<_> = result.iter().map(|usage| usage.use_id).collect();
            for row in &entries.collection_receipts {
                if row.fact.performed_hours > 0 {
                    charged.insert(row.fact.contribution_use_id);
                }
            }
            if witness
                .contribution_use_ids
                .iter()
                .any(|id| !charged.contains(id))
            {
                return Err(MaterialWorldError::Wire);
            }
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn budget(id: u8, available: u64) -> PracticeResourceCapacity {
        PracticeResourceCapacity {
            resource_id: PracticeResourceId::from_bytes([id; 32]),
            owner: PracticeResourceOwner::Shared,
            unit_id: PracticeUnitId::from_bytes([9; 32]),
            mode: PracticeResourceAllocationMode::DivisibleProRata,
            available,
        }
    }

    #[test]
    fn a_held_members_household_gives_no_hours_and_every_other_budget_is_untouched() {
        // Contributors 1 and 2 share the budget of household 7; contributor 3 is household 8's.
        let bindings: Vec<_> = [(1, 7), (2, 7), (3, 8)]
            .into_iter()
            .map(|(contributor_id, household)| OrganizerHouseholdBinding {
                contributor_id,
                principal_id: [household; 32],
            })
            .collect();
        let open = OrganizerPeriodTimeResources {
            period: 4,
            unit_id: PracticeUnitId::from_bytes([9; 32]),
            bindings: [(1, 7), (2, 7), (3, 8)]
                .into_iter()
                .map(|(contributor_id, household)| OrganizerTimeBinding {
                    contributor_id,
                    budget_id: PracticeResourceId::from_bytes([household; 32]),
                })
                .collect(),
            capacities: vec![budget(7, 12), budget(8, 5)],
        };
        let mut none_held = open.clone();
        withhold(&mut none_held, &bindings, &[]);
        assert_eq!(
            none_held, open,
            "with no one held the budgets are unchanged"
        );

        let mut held = open.clone();
        withhold(&mut held, &bindings, &[[7; 32]]);
        assert_eq!(held.capacities, vec![budget(7, 0), budget(8, 5)]);
        assert_eq!(held.bindings, open.bindings, "the household is still named");
    }
}
