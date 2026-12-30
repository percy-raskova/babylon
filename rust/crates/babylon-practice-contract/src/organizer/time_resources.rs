//! Period-specific finite time; aliases bind one shared supply exactly once.
use super::{
    OrganizerChoice, OrganizerConfig, OrganizerError, OrganizerParticipant, OrganizerPartner,
    OrganizerPeriodJournalEntries, OrganizerTimeBindingMode, OrganizerTimeUse,
};
use crate::{
    PracticeIntent, PracticeResourceAllocationContract, PracticeResourceAllocationMode,
    PracticeResourceCapacity, PracticeResourceId, PracticeResourceLocator, PracticeResourceOwner,
    PracticeResourceRequirement, PracticeUnitId,
};
use babylon_kernel::content_digest;

use super::OrganizerAidBinding;
use std::collections::{BTreeMap, BTreeSet};

/// An organizational alias draws only from this explicitly bound time budget.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrganizerTimeBinding {
    pub contributor_id: u64,
    pub budget_id: PracticeResourceId,
}

/// Caller-supplied opening capacity for exactly one resolving period and unit.
/// Capacities contain one row per shared budget, never one copy per alias.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrganizerPeriodTimeResources {
    pub period: u64,
    pub unit_id: PracticeUnitId,
    pub bindings: Vec<OrganizerTimeBinding>,
    pub capacities: Vec<PracticeResourceCapacity>,
}

/// Named unit for explicit fixed-time controls. Captured material resources use
/// their supplied physical unit without conversion to this control identity.
#[must_use]
pub fn organizer_time_unit_id() -> PracticeUnitId {
    PracticeUnitId::from_bytes(content_digest::sha256_of(
        b"babylon.organizer-whole-hour.v1",
    ))
}

/// Explicit fixed-time control inputs, separate from the real resource path.
/// # Errors
/// Refuses invalid captured commitments or a zero resolving period.
pub fn organizer_fixed_time_resources(
    config: &OrganizerConfig,
    period: u64,
) -> Result<OrganizerPeriodTimeResources, OrganizerError> {
    super::validate_organizer_config(config)?;
    if config.time_binding != OrganizerTimeBindingMode::FixedTimeControl {
        return Err(OrganizerError::TimeBindingMismatch);
    }
    if period == 0 {
        return Err(OrganizerError::TimePeriodMismatch);
    }
    let unit_id = organizer_time_unit_id();
    let mut bindings = Vec::with_capacity(config.participants.len());
    let mut capacities = Vec::with_capacity(config.participants.len());
    for participant in &config.participants {
        let mut bytes = b"babylon.organizer-contributor.v1".to_vec();
        bytes.extend_from_slice(&participant.contributor_id.to_be_bytes());
        let budget_id = PracticeResourceId::from_bytes(content_digest::sha256_of(&bytes));
        bindings.push(OrganizerTimeBinding {
            contributor_id: participant.contributor_id,
            budget_id,
        });
        capacities.push(PracticeResourceCapacity {
            owner: PracticeResourceOwner::Shared,
            resource_id: budget_id,
            unit_id,
            mode: PracticeResourceAllocationMode::DivisibleProRata,
            available: participant.available_hours,
        });
    }
    Ok(OrganizerPeriodTimeResources {
        period,
        unit_id,
        bindings,
        capacities,
    })
}

pub(super) fn validate_resources(
    config: &OrganizerConfig,
    period: u64,
    resources: &OrganizerPeriodTimeResources,
) -> Result<(), OrganizerError> {
    if resources.period != period || resources.period == 0 {
        return Err(OrganizerError::TimePeriodMismatch);
    }
    if resources.unit_id.as_bytes() == [0; 32] {
        return Err(OrganizerError::TimeUnitMismatch);
    }
    if resources.bindings.len() != config.participants.len() {
        return Err(OrganizerError::TimeBindingMismatch);
    }
    if resources.capacities.len() > 16 {
        return Err(OrganizerError::SizeLimit);
    }
    let mut capacities = BTreeSet::new();
    for capacity in &resources.capacities {
        if !capacities.insert(capacity.resource_id) {
            return Err(OrganizerError::TimeCapacityDuplicate);
        }
        if capacity.unit_id != resources.unit_id {
            return Err(OrganizerError::TimeUnitMismatch);
        }
        if capacity.owner != PracticeResourceOwner::Shared
            || capacity.mode != PracticeResourceAllocationMode::DivisibleProRata
            || capacity.resource_id.as_bytes() == [0; 32]
        {
            return Err(OrganizerError::TimeCapacityScope);
        }
    }
    if resources.capacities.len() > config.participants.len() {
        return Err(OrganizerError::TimeCapacityScope);
    }
    let participants: BTreeSet<_> = config
        .participants
        .iter()
        .map(|row| row.contributor_id)
        .collect();
    let mut contributors = BTreeSet::new();
    let mut bound = BTreeSet::new();
    for binding in &resources.bindings {
        if !participants.contains(&binding.contributor_id)
            || !contributors.insert(binding.contributor_id)
        {
            return Err(OrganizerError::TimeBindingMismatch);
        }
        if !capacities.contains(&binding.budget_id) {
            return Err(OrganizerError::TimeCapacityMissing);
        }
        bound.insert(binding.budget_id);
    }
    validate_captured_aliases(config, resources)?;
    if bound != capacities {
        return Err(OrganizerError::TimeCapacityScope);
    }
    Ok(())
}

fn validate_captured_aliases(
    config: &OrganizerConfig,
    resources: &OrganizerPeriodTimeResources,
) -> Result<(), OrganizerError> {
    let OrganizerTimeBindingMode::Household { bindings } = &config.time_binding else {
        return Ok(());
    };
    let transient: BTreeMap<_, _> = resources
        .bindings
        .iter()
        .map(|row| (row.contributor_id, row.budget_id))
        .collect();
    let mut principals = BTreeMap::new();
    let mut budgets = BTreeMap::new();
    for binding in bindings {
        let budget = *transient
            .get(&binding.contributor_id)
            .ok_or(OrganizerError::TimeBindingMismatch)?;
        if principals
            .insert(binding.principal_id, budget)
            .is_some_and(|previous| previous != budget)
            || budgets
                .insert(budget, binding.principal_id)
                .is_some_and(|previous| previous != binding.principal_id)
        {
            return Err(OrganizerError::TimeBindingMismatch);
        }
    }
    Ok(())
}

/// What each body's standing hours keep once the period's uses so far took their part. No act draws a body past it: the
/// upkeep of the line held comes first, and one body can serve both sides of a practice (`aid::validate_period_allocations`).
pub(super) struct StandingHours(BTreeMap<u64, u64>);

impl StandingHours {
    /// After `used`, the hours already given this period, whatever they were given to.
    pub(super) fn after<'a>(
        config: &OrganizerConfig,
        used: impl IntoIterator<Item = &'a OrganizerTimeUse>,
    ) -> Self {
        let mut left: BTreeMap<u64, u64> = config
            .participants
            .iter()
            .map(|row| (row.contributor_id, row.available_hours))
            .collect();
        for row in used {
            if let Some(hours) = left.get_mut(&row.contributor_id) {
                *hours = hours.saturating_sub(row.hours);
            }
        }
        Self(left)
    }

    fn of(&self, contributor_id: u64) -> u64 {
        self.0.get(&contributor_id).copied().unwrap_or(0)
    }

    fn take(&mut self, contributor_id: u64, hours: u64) {
        if let Some(left) = self.0.get_mut(&contributor_id) {
            *left = left.saturating_sub(hours);
        }
    }

    /// The hours the bodies promised to `actor_id` can still give it, up to `cost`, once taken from what they keep.
    pub(super) fn give(&mut self, config: &OrganizerConfig, actor_id: u64, cost: u64) -> u64 {
        let mut given = 0;
        for participant in &config.participants {
            let hours = promised_to(participant, actor_id)
                .min(self.of(participant.contributor_id))
                .min(cost - given);
            self.take(participant.contributor_id, hours);
            given += hours;
        }
        given
    }
}

fn promised_to(participant: &OrganizerParticipant, actor_id: u64) -> u64 {
    participant
        .commitments
        .iter()
        .find(|row| row.actor_id == actor_id)
        .map_or(0, |row| row.hours)
}

type Selected = BTreeMap<(u64, PracticeResourceId), Vec<OrganizerTimeUse>>;

fn select_contributions(
    config: &OrganizerConfig,
    resources: &OrganizerPeriodTimeResources,
    actor_id: u64,
    cost: u64,
    selected: &mut Selected,
    contributor: Option<u64>,
    standing: &mut StandingHours,
) -> Result<bool, OrganizerError> {
    let bindings: BTreeMap<_, _> = resources
        .bindings
        .iter()
        .map(|row| (row.contributor_id, row.budget_id))
        .collect();
    let mut remaining = cost;
    let mut promised = 0_u64;
    for participant in &config.participants {
        if contributor.is_some_and(|id| id != participant.contributor_id) {
            continue;
        }
        let offered = promised_to(participant, actor_id);
        promised = promised.saturating_add(offered);
        let hours = remaining
            .min(offered)
            .min(standing.of(participant.contributor_id));
        if hours == 0 {
            continue;
        }
        remaining -= hours;
        standing.take(participant.contributor_id, hours);
        let budget = *bindings
            .get(&participant.contributor_id)
            .ok_or(OrganizerError::TimeBindingMismatch)?;
        selected
            .entry((actor_id, budget))
            .or_default()
            .push(OrganizerTimeUse {
                contributor_id: participant.contributor_id,
                actor_id,
                hours,
            });
    }
    if promised < cost {
        return Err(OrganizerError::ResourceAllocation);
    }
    Ok(remaining == 0)
}

/// A valid short allocation is ordinary incompletion: return no actual debit.
pub(super) fn allocate_hours(
    config: &OrganizerConfig,
    intent: &PracticeIntent,
    partner: Option<&OrganizerPartner>,
    own_hours: u64,
    resources: &OrganizerPeriodTimeResources,
    aid: Option<&OrganizerAidBinding>,
    mut standing: StandingHours,
) -> Result<Option<Vec<OrganizerTimeUse>>, OrganizerError> {
    let contract = PracticeResourceAllocationContract::conservation_first();
    let mut actors = vec![(intent.clone(), own_hours)];
    if let Some(partner) = partner {
        actors.push((
            super::transition::response_intent(intent, config, partner)?,
            config.partner_response_hours,
        ));
    }
    let mut selected = Selected::new();
    let mut requests = Vec::new();
    for (actor_intent, cost) in actors {
        let actor_id = u64::from_be_bytes(actor_intent.actor_org_id.to_bytes());
        let contributor = aid.map(|row| {
            if actor_id == config.controlled_actor_id {
                row.donor_contributor_id
            } else {
                row.recipient_contributor_id
            }
        });
        if let Some(contributor) = contributor {
            let promised = config
                .participants
                .iter()
                .find(|row| row.contributor_id == contributor)
                .and_then(|row| row.commitments.iter().find(|row| row.actor_id == actor_id))
                .map_or(0, |row| row.hours);
            if promised < cost {
                return Ok(None);
            }
        }
        if !select_contributions(
            config,
            resources,
            actor_id,
            cost,
            &mut selected,
            contributor,
            &mut standing,
        )? {
            return Ok(None);
        }
        for ((actor, budget), aliases) in &selected {
            if *actor != actor_id {
                continue;
            }
            let quantity = aliases.iter().try_fold(0_u64, |n, row| {
                n.checked_add(row.hours).ok_or(OrganizerError::Arithmetic)
            })?;
            requests.push(
                crate::derive_practice_resource_request(
                    &contract,
                    &actor_intent,
                    &PracticeResourceRequirement {
                        practice_id: actor_intent.practice_id,
                        locator: PracticeResourceLocator::Shared,
                        resource_id: *budget,
                        unit_id: resources.unit_id,
                        quantity,
                    },
                )
                .map_err(|_| OrganizerError::ResourceAllocation)?,
            );
        }
    }
    let allocation =
        crate::allocate_practice_resources(&contract, &requests, &resources.capacities)
            .map_err(|_| OrganizerError::ResourceAllocation)?;
    if allocation
        .allocations()
        .iter()
        .any(|row| row.allocated() != row.requested())
    {
        return Ok(None);
    }
    let mut time_use: Vec<_> = selected.into_values().flatten().collect();
    time_use.sort_by_key(|row| (row.contributor_id, row.actor_id));
    Ok(Some(time_use))
}

/// Whether a receipt of `choice` paid its hours from the organizer body's own standing hours rather
/// than from a participant's promise to a practice. A doctrine declaration does (see `doctrine`), as the
/// held line's upkeep and the meeting's struggle do; `doctrine::declare` takes those hours from the
/// supplied budgets itself.
pub(super) const fn paid_from_standing_hours(choice: OrganizerChoice) -> bool {
    matches!(choice, OrganizerChoice::DeclareDoctrine { .. })
}

/// The hours the period's receipts so far took from participants' promises and the supplied budgets
/// do not yet carry: what a later allocation in the same period subtracts first. A collection's hours
/// are left out because the material close debited them itself, and a declaration's because the
/// organizer body's standing hours paid them and the declaration already took them from the budgets.
pub(super) fn promised_uses(
    entries: &OrganizerPeriodJournalEntries,
) -> impl Iterator<Item = &OrganizerTimeUse> {
    entries
        .receipts()
        .filter(|receipt| {
            receipt.choice != OrganizerChoice::Collect && !paid_from_standing_hours(receipt.choice)
        })
        .flat_map(|receipt| &receipt.time_use)
}

/// Detached current-period allocation remainder. The caller supplies only
/// already-performed political uses; gift fulfillment was removed by the host.
pub(super) fn remaining_after_uses(
    config: &OrganizerConfig,
    resources: &OrganizerPeriodTimeResources,
    uses: &[OrganizerTimeUse],
) -> Result<(OrganizerConfig, OrganizerPeriodTimeResources), OrganizerError> {
    let mut remaining = config.clone();
    let mut supply = resources.clone();
    for row in uses {
        let participant = remaining
            .participants
            .iter_mut()
            .find(|p| p.contributor_id == row.contributor_id)
            .ok_or(OrganizerError::TimeBindingMismatch)?;
        let commitment = participant
            .commitments
            .iter_mut()
            .find(|p| p.actor_id == row.actor_id)
            .ok_or(OrganizerError::ResourceAllocation)?;
        commitment.hours = commitment
            .hours
            .checked_sub(row.hours)
            .ok_or(OrganizerError::ResourceAllocation)?;
        let budget = supply
            .bindings
            .iter()
            .find(|p| p.contributor_id == row.contributor_id)
            .ok_or(OrganizerError::TimeBindingMismatch)?
            .budget_id;
        let capacity = supply
            .capacities
            .iter_mut()
            .find(|p| p.resource_id == budget)
            .ok_or(OrganizerError::TimeCapacityMissing)?;
        capacity.available = capacity
            .available
            .checked_sub(row.hours)
            .ok_or(OrganizerError::ResourceAllocation)?;
    }
    for row in &mut remaining.participants {
        row.commitments.retain(|p| p.hours > 0);
    }
    // The remainder is a detached allocation view, not a campaign: the organizer's body may have
    // no promised hour left, so it cannot open a roster and carries no organization terms.
    remaining.organization = None;
    super::validate_organizer_config(&remaining)?;
    Ok((remaining, supply))
}

/// Select a full single-actor contribution (a hearing invitation or a review contact) from actual remaining budgets.
pub(super) fn allocate_single_actor_hours(
    config: &OrganizerConfig,
    intent: &PracticeIntent,
    hours: u64,
    resources: &OrganizerPeriodTimeResources,
    standing: StandingHours,
) -> Result<Option<Vec<OrganizerTimeUse>>, OrganizerError> {
    let actor_id = u64::from_be_bytes(intent.actor_org_id.to_bytes());
    let mut available: BTreeMap<_, _> = resources
        .capacities
        .iter()
        .map(|capacity| (capacity.resource_id, capacity.available))
        .collect();
    let mut funded = config.clone();
    let mut remaining = hours;
    for participant in &mut funded.participants {
        let Some(promise) = participant
            .commitments
            .iter_mut()
            .find(|row| row.actor_id == actor_id)
        else {
            continue;
        };
        let binding = resources
            .bindings
            .iter()
            .find(|row| row.contributor_id == participant.contributor_id)
            .ok_or(OrganizerError::TimeBindingMismatch)?;
        let budget = available
            .get_mut(&binding.budget_id)
            .ok_or(OrganizerError::TimeCapacityMissing)?;
        promise.hours = promise
            .hours
            .min(*budget)
            .min(remaining)
            .min(standing.of(participant.contributor_id));
        *budget -= promise.hours;
        remaining -= promise.hours;
    }
    if remaining > 0 {
        return Ok(None);
    }
    allocate_hours(&funded, intent, None, hours, resources, None, standing)
}
