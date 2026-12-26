//! Which roster members an organizer's receipt names (PER-401).
//!
//! A receipt documents every roster member it involves: the roster records the receipt's digest
//! in the member's `named_by`, which is what a State file can know of that member. A household
//! that is not on the roster is never named, and neither is anyone by a receipt whose act did
//! not happen.
//!
//! - A workplace contact (`Reinforce`), a contact made at another workplace of the county
//!   (`OrganizeAt`, ADR360) and a review contact name the households whose bodies gave the
//!   contact time. A review contact reaches a county position, which is no household.
//! - A hearing invitation names the households that gave it time and the households of the
//!   claimants' and the partner's bodies.
//! - A strike call at the organization's own workplace names the members at the struck
//!   workplace: the households of the organization's own bodies and of the workplace partner's
//!   bodies, and every slice of a group that works there (ADR348 R7). A call at another workplace
//!   names every slice at work there and the households whose bodies gave the call time (ADR349 R4).
//! - An act of agitation names the organizer alone.

use std::collections::BTreeSet;

use super::{
    OrganizerChoice, OrganizerConfig, OrganizerError, OrganizerHouseholdBinding, OrganizerOutcome,
    OrganizerPeriodJournalEntries, OrganizerReceipt, OrganizerStrikeTerms,
    OrganizerTimeBindingMode,
};
use crate::{OrganizationMemberId, OrganizationRoster};

fn bindings(config: &OrganizerConfig) -> Result<&[OrganizerHouseholdBinding], OrganizerError> {
    match &config.time_binding {
        OrganizerTimeBindingMode::Household { bindings } => Ok(bindings),
        OrganizerTimeBindingMode::FixedTimeControl => Err(OrganizerError::TimeBindingMismatch),
    }
}

/// The household principal the body `contributor_id` is bound to.
pub(super) fn household_of(
    config: &OrganizerConfig,
    contributor_id: u64,
) -> Result<[u8; 32], OrganizerError> {
    bindings(config)?
        .iter()
        .find(|binding| binding.contributor_id == contributor_id)
        .map(|binding| binding.principal_id)
        .ok_or(OrganizerError::TimeBindingMismatch)
}

/// The households of the bodies that commit hours to any of `actors`.
fn households_of_bodies(
    config: &OrganizerConfig,
    actors: &[u64],
) -> Result<BTreeSet<[u8; 32]>, OrganizerError> {
    config
        .participants
        .iter()
        .filter(|participant| {
            participant
                .commitments
                .iter()
                .any(|commitment| actors.contains(&commitment.actor_id))
        })
        .map(|participant| household_of(config, participant.contributor_id))
        .collect()
}

/// The households a hearing invitation reaches: those of the claimants' and the partner's bodies.
pub(super) fn hearing_households(
    config: &OrganizerConfig,
) -> Result<BTreeSet<[u8; 32]>, OrganizerError> {
    let hearing = config
        .hearing
        .as_ref()
        .ok_or(OrganizerError::InvalidState)?;
    households_of_bodies(
        config,
        &[
            hearing.claimant_actor_id,
            super::hearing::partner(config)?.actor_id,
        ],
    )
}

/// The households of the bodies that gave `receipt` time.
fn giving_households(
    config: &OrganizerConfig,
    receipt: &OrganizerReceipt,
) -> Result<BTreeSet<[u8; 32]>, OrganizerError> {
    receipt
        .time_use
        .iter()
        .map(|usage| household_of(config, usage.contributor_id))
        .collect()
}

/// The slices on the roster of groups that work at the struck workplace and unit: the one the call
/// names, or the campaign's own.
pub(super) fn slices_at_the_strike(
    config: &OrganizerConfig,
    roster: &OrganizationRoster,
    workplace: Option<OrganizerStrikeTerms>,
) -> BTreeSet<OrganizationMemberId> {
    let Some(terms) = super::strike_workplace::workplace_of(config, workplace) else {
        return BTreeSet::new();
    };
    roster
        .members()
        .filter(|member| {
            member.working_slice().is_some_and(|slice| {
                (slice.site_id, slice.unit_id) == (terms.site_id, terms.unit_id)
            })
        })
        .map(|member| member.id)
        .collect()
}

/// The roster members `receipt` names, in member-identity order.
fn named_members(
    config: &OrganizerConfig,
    roster: &OrganizationRoster,
    receipt: &OrganizerReceipt,
) -> Result<BTreeSet<OrganizationMemberId>, OrganizerError> {
    let households = match (receipt.choice, receipt.outcome) {
        (
            OrganizerChoice::Reinforce,
            OrganizerOutcome::ContactCompleted | OrganizerOutcome::ContactUncompleted,
        )
        | (OrganizerChoice::ReviewContact(_), OrganizerOutcome::ReviewContactMade)
        | (OrganizerChoice::OrganizeAt { .. }, OrganizerOutcome::WorkplaceContactMade) => {
            giving_households(config, receipt)?
        }
        (OrganizerChoice::InviteToHearing(_), OrganizerOutcome::HearingInvitationIssued) => {
            let mut households = giving_households(config, receipt)?;
            households.extend(hearing_households(config)?);
            households
        }
        (
            OrganizerChoice::CallStrike {
                workplace: Some(workplace),
                ..
            },
            OrganizerOutcome::StrikeCalled,
        ) => {
            let mut named = slices_at_the_strike(config, roster, Some(workplace));
            named.extend(
                giving_households(config, receipt)?
                    .into_iter()
                    .map(|household| {
                        OrganizationMemberId::derive(config.controlled_actor_id, household)
                    })
                    .filter(|member| roster.member(*member).is_some()),
            );
            return Ok(named);
        }
        (OrganizerChoice::CallStrike { .. }, OrganizerOutcome::StrikeCalled) => {
            let mut named = slices_at_the_strike(config, roster, None);
            named.extend(
                households_of_bodies(
                    config,
                    &[
                        config.controlled_actor_id,
                        config.workplace_partner.actor_id,
                    ],
                )?
                .into_iter()
                .map(|household| {
                    OrganizationMemberId::derive(config.controlled_actor_id, household)
                })
                .filter(|member| roster.member(*member).is_some()),
            );
            return Ok(named);
        }
        (OrganizerChoice::Agitate { .. }, OrganizerOutcome::AgitationHeld)
        | (OrganizerChoice::Canvass { .. }, OrganizerOutcome::CanvassMade)
        | (OrganizerChoice::MeetTenants { .. }, OrganizerOutcome::TenantsMet)
        | (OrganizerChoice::CallRentStrike { .. }, OrganizerOutcome::RentStrikeCalled)
        | (OrganizerChoice::Engage(_), OrganizerOutcome::Engaged) => {
            return Ok(BTreeSet::from([roster.organizer().id]));
        }
        // A candidacy names the person who stands (design C.3).
        (OrganizerChoice::FileCandidacy { member, .. }, OrganizerOutcome::CandidacyFiled) => {
            return Ok(roster
                .member(member)
                .map(|member| member.id)
                .into_iter()
                .collect());
        }
        _ => BTreeSet::new(),
    };
    Ok(households
        .into_iter()
        .map(|household| OrganizationMemberId::derive(config.controlled_actor_id, household))
        .filter(|member| roster.member(*member).is_some())
        .collect())
}

/// The roster members the period's strike calls name, in member-identity order.
pub(super) fn named_by_a_strike_call(
    config: &OrganizerConfig,
    entries: &OrganizerPeriodJournalEntries,
    roster: &OrganizationRoster,
) -> Result<BTreeSet<OrganizationMemberId>, OrganizerError> {
    let mut named = BTreeSet::new();
    for receipt in &entries.receipts {
        if receipt.outcome == OrganizerOutcome::StrikeCalled {
            named.extend(named_members(config, roster, receipt)?);
        }
    }
    Ok(named)
}

/// `roster` with each member the period's organizer receipts involve named by that receipt.
///
/// # Errors
///
/// [`OrganizerError::TimeBindingMismatch`] when a body that gave a receipt time is bound to no
/// household; [`OrganizerError::InvalidState`] for a hearing invitation in a campaign without a
/// hearing or a receipt with a zero digest.
pub(super) fn name_the_involved(
    config: &OrganizerConfig,
    entries: &OrganizerPeriodJournalEntries,
    mut roster: OrganizationRoster,
) -> Result<OrganizationRoster, OrganizerError> {
    for receipt in &entries.receipts {
        for member in named_members(config, &roster, receipt)? {
            roster = roster
                .name(member, receipt.receipt_id)
                .map_err(|_| OrganizerError::InvalidState)?;
        }
    }
    Ok(roster)
}
