//! The organization's internal life in one material period (PER-401): what the period's closed
//! receipts show of the member and invited households, and the resolution that reads them.
//!
//! The rules live in `babylon_practice_contract::resolve_organization_period`. This module only
//! reads the material facts those rules weigh: a household's pay is the wages its members accrued
//! in the period, and its free hours are what its time receipt left for contribution, less the
//! contributions the close already debited.
use std::collections::BTreeMap;
use std::collections::BTreeSet;

use babylon_material_circuit::{
    FinalDemandPrincipalId, MaterialCircuitState, MemberLaborUseReceipt,
};
use babylon_practice_contract::{
    OrganizationHouseholdFacts, OrganizerCommitment, OrganizerConfig, OrganizerPeriodJournal,
    OrganizerState, ResolvedOrganizerPeriod,
};

use super::organizer_time;
use super::MaterialWorldError;

/// The wages each household's members accrued in the closed period, in micros, by household.
pub(super) fn household_pay(
    labor: &[MemberLaborUseReceipt],
) -> Result<Vec<(FinalDemandPrincipalId, i128)>, MaterialWorldError> {
    let mut pay = BTreeMap::<FinalDemandPrincipalId, i128>::new();
    for row in labor {
        let total = pay.entry(row.payee).or_default();
        *total = total
            .checked_add(row.accrued_wages.micro_units())
            .ok_or(MaterialWorldError::Arithmetic)?;
    }
    Ok(pay.into_iter().collect())
}

/// What the closed period's receipts show of each member and each invited household.
///
/// A household with no time receipt of the period has no row: nothing decides for it and no
/// assignment is checked against it. A household with a time receipt and no wage row has no pay.
fn household_facts(
    state: &MaterialCircuitState,
    period: u64,
    pay: &[(FinalDemandPrincipalId, i128)],
    opening: &OrganizerState,
) -> Result<Vec<OrganizationHouseholdFacts>, MaterialWorldError> {
    let Some(book) = &opening.organization else {
        return Ok(Vec::new());
    };
    let households: BTreeSet<[u8; 32]> = book
        .roster
        .members()
        .map(|member| member.household)
        .chain(book.pending_invitations.iter().map(|row| row.household))
        .collect();
    let time = organizer_time::book(state)?;
    let mut facts = Vec::with_capacity(households.len());
    for household in households {
        let principal = FinalDemandPrincipalId::from_bytes(household);
        let Some(receipt) = time
            .receipts
            .iter()
            .find(|row| row.principal_id == principal && row.period == period)
        else {
            continue;
        };
        let mut spent = 0_u64;
        for row in &time.contributions {
            if row.period == period && row.contribution.principal_id == principal {
                spent = spent
                    .checked_add(row.contribution.hours)
                    .ok_or(MaterialWorldError::Arithmetic)?;
            }
        }
        facts.push(OrganizationHouseholdFacts {
            household,
            pay_per_period_micros: pay
                .iter()
                .find(|(payee, _)| *payee == principal)
                .map_or(0, |(_, micros)| *micros),
            contribution_free_hours: receipt
                .contribution_available_hours
                .checked_sub(spent)
                .ok_or(MaterialWorldError::Arithmetic)?,
        });
    }
    Ok(facts)
}

/// Everything the organization's period reads beside the candidate's material state.
pub(crate) struct OrganizationPeriod<'a> {
    pub(crate) config: &'a OrganizerConfig,
    pub(crate) opening: &'a OrganizerState,
    pub(crate) opening_journal: &'a OrganizerPeriodJournal,
    pub(crate) commitment: Option<&'a OrganizerCommitment>,
}

/// Resolve the organization's internal life after the period's practice resolved.
///
/// A campaign that keeps no organization book is returned unchanged.
pub(super) fn resolve(
    state: &MaterialCircuitState,
    period: u64,
    pay: &[(FinalDemandPrincipalId, i128)],
    inputs: &OrganizationPeriod<'_>,
    resolved: ResolvedOrganizerPeriod,
) -> Result<ResolvedOrganizerPeriod, MaterialWorldError> {
    if inputs.config.organization.is_none() {
        return Ok(resolved);
    }
    let resources = organizer_time::resources(state, inputs.config, period)?;
    let households = household_facts(state, period, pay, inputs.opening)?;
    babylon_practice_contract::resolve_organization_period(
        inputs.config,
        inputs.opening,
        inputs.opening_journal,
        inputs.commitment,
        resolved,
        &resources,
        &households,
    )
    .map_err(MaterialWorldError::Organizer)
}
