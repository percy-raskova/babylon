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
//! - A strike call names the households whose bodies gave it time. A member who works at the struck
//!   workplace is named by the call when they walk out, in the period whose receipts show their hours
//!   withheld there, and never for working there (ADR509): the walkout is in the open, and who
//!   belongs to the organization is not.
//! - An act of agitation names the organizer alone.

use std::collections::BTreeSet;

use super::{
    OrganizerChoice, OrganizerConfig, OrganizerError, OrganizerHouseholdBinding, OrganizerOutcome,
    OrganizerPeriodJournal, OrganizerPeriodJournalEntries, OrganizerReceipt, OrganizerStrikeCall,
    OrganizerStrikeTerms, OrganizerTimeBindingMode,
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
        | (OrganizerChoice::OrganizeAt { .. }, OrganizerOutcome::WorkplaceContactMade)
        | (OrganizerChoice::CallStrike { .. }, OrganizerOutcome::StrikeCalled) => {
            giving_households(config, receipt)?
        }
        (OrganizerChoice::InviteToHearing(_), OrganizerOutcome::HearingInvitationIssued) => {
            let mut households = giving_households(config, receipt)?;
            households.extend(hearing_households(config)?);
            households
        }
        (OrganizerChoice::Agitate { .. }, OrganizerOutcome::AgitationHeld)
        | (OrganizerChoice::Canvass { .. }, OrganizerOutcome::CanvassMade)
        | (OrganizerChoice::MeetTenants { .. }, OrganizerOutcome::TenantsMet)
        | (OrganizerChoice::MeetOwners { .. }, OrganizerOutcome::OwnersMet)
        | (OrganizerChoice::StandAtDoors { .. }, OrganizerOutcome::DoorsHeld)
        | (OrganizerChoice::TakeIn, OrganizerOutcome::TakenIn)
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
    Ok(on_roster(config, roster, households).collect())
}

/// The members of `roster` that are `households` whole.
fn on_roster<'a>(
    config: &'a OrganizerConfig,
    roster: &'a OrganizationRoster,
    households: BTreeSet<[u8; 32]>,
) -> impl Iterator<Item = OrganizationMemberId> + 'a {
    households
        .into_iter()
        .map(|household| OrganizationMemberId::derive(config.controlled_actor_id, household))
        .filter(|member| roster.member(*member).is_some())
}

/// The members the period's strike calls are put to, in member-identity order: every slice at work where the call
/// stands, the households that gave it time and, at the organization's own workplace, those of its own bodies and of
/// the workplace partner's. The organization knows them from its roster; no State file reads this (ADR503).
pub(super) fn called_out(
    config: &OrganizerConfig,
    entries: &OrganizerPeriodJournalEntries,
    roster: &OrganizationRoster,
) -> Result<BTreeSet<OrganizationMemberId>, OrganizerError> {
    let mut called = BTreeSet::new();
    for receipt in &entries.receipts {
        let (OrganizerChoice::CallStrike { workplace, .. }, OrganizerOutcome::StrikeCalled) =
            (receipt.choice, receipt.outcome)
        else {
            continue;
        };
        called.extend(slices_at_the_strike(config, roster, workplace));
        called.extend(named_members(config, roster, receipt)?);
        if workplace.is_none() {
            let bodies = households_of_bodies(
                config,
                &[
                    config.controlled_actor_id,
                    config.workplace_partner.actor_id,
                ],
            )?;
            called.extend(on_roster(config, roster, bodies));
        }
    }
    Ok(called)
}

/// `roster` with each of `walked_out` named by the receipt of the call that stood at their workplace as the period opened
/// (ADR509), or of the first one where they work at none of them (ADR506).
///
/// `held` are the members a force holds this period. They stand in no picket line, so the walkout of the crew they
/// work beside names none of them, and it names nobody who is off the job (ADR505).
///
/// # Errors
///
/// [`OrganizerError::InvalidState`] when somebody walked out and no call stood, or `journal` lacks its receipt.
pub(super) fn name_the_walkout(
    config: &OrganizerConfig,
    mut roster: OrganizationRoster,
    calls: &[OrganizerStrikeCall],
    journal: &OrganizerPeriodJournal,
    walked_out: &[OrganizationMemberId],
    held: &BTreeSet<[u8; 32]>,
) -> Result<OrganizationRoster, OrganizerError> {
    if walked_out.is_empty() {
        return Ok(roster);
    }
    let receipt = |call: &OrganizerStrikeCall| {
        let entries = journal
            .periods
            .iter()
            .find(|entries| entries.period == call.called_period)?;
        let receipts = &mut entries.receipts.iter();
        let put = receipts.find(|receipt| receipt.outcome == OrganizerOutcome::StrikeCalled);
        put.map(|receipt| receipt.receipt_id)
    };
    let crews: Vec<_> = calls
        .iter()
        .map(|call| slices_at_the_strike(config, &roster, call.workplace))
        .collect();
    for id in walked_out {
        let theirs = crews.iter().position(|crew| crew.contains(id));
        let called = calls
            .get(theirs.unwrap_or(0))
            .and_then(receipt)
            .ok_or(OrganizerError::InvalidState)?;
        let seen = roster.member(*id).is_some_and(|member| {
            member.off_the_job.is_none() && !held.contains(&member.id.to_bytes())
        });
        if seen {
            roster = roster
                .name(*id, called)
                .map_err(|_| OrganizerError::InvalidState)?;
        }
    }
    Ok(roster)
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
