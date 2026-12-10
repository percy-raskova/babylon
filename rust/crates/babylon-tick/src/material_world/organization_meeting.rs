//! The organization's internal life in one material period (PER-401): what the period's closed
//! receipts show of the member and invited households, and the resolution that reads them.
//!
//! The rules live in `babylon_practice_contract::resolve_organization_period`. This module only
//! reads the material facts those rules weigh: a household's pay is the wages its members accrued
//! in the period, and its free hours are what its time receipt left for contribution, less the
//! contributions the close already debited.
use std::collections::BTreeMap;
use std::collections::BTreeSet;

use babylon_kernel::replay::RngSeedContext;
use babylon_material_circuit::{
    FinalDemandPrincipalId, MaterialCircuitState, MemberLaborUseReceipt,
};
use babylon_practice_contract::{
    Detention, OrganizationDetentions, OrganizationHouseholdFacts, OrganizationMemberId,
    OrganizationRoster, OrganizerCommitment, OrganizerConfig, OrganizerPeriodJournal,
    OrganizerState, ResolvedOrganizerPeriod,
};

use super::city_pd_detention;
use super::organizer_time;
use super::CityPdRegister;
use super::MaterialWorldError;

/// What City PD's detentions put before the organization in one period (ADR344 R1 and R2).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PeriodDetentions {
    /// The detentions of the organization's members in force in the period, in member order.
    pub(crate) in_force: Vec<Detention>,
    /// The Designed price of support, from City PD's captured terms.
    pub(crate) support_micros: i128,
    /// The households of the members held as the period opens, whose hours are withheld.
    pub(crate) held_households: Vec<[u8; 32]>,
}

/// The detentions City PD's opening register puts before the organization in `period`.
///
/// The organizer's period runs before City PD's, so the detention that begins in `period` is
/// drawn here as City PD's own resolution draws it. A campaign with no detention record, or
/// with no organization book, has none.
pub(super) fn period_detentions(
    city_pd: Option<&CityPdRegister>,
    rng: RngSeedContext<'_>,
    period: u64,
    config: &OrganizerConfig,
    opening: &OrganizerState,
) -> Result<PeriodDetentions, MaterialWorldError> {
    let (Some(record), Some(book)) = (
        city_pd.and_then(|pd| pd.detention.as_ref()),
        opening.organization.as_ref(),
    ) else {
        return Ok(PeriodDetentions::default());
    };
    let mut detentions = PeriodDetentions {
        support_micros: record.terms.support_micros,
        ..PeriodDetentions::default()
    };
    for row in city_pd_detention::in_force(record, rng, period)? {
        if row.detention.organization_id == config.controlled_actor_id {
            detentions.in_force.push(row.detention);
        }
    }
    detentions.held_households = held_households(&book.roster, &detentions.in_force);
    Ok(detentions)
}

/// The households of the roster's members among `in_force`. A detained participant who has
/// left the roster has no household the organization counts hours from.
fn held_households(roster: &OrganizationRoster, in_force: &[Detention]) -> Vec<[u8; 32]> {
    in_force
        .iter()
        .filter_map(|held| roster.member(OrganizationMemberId::from_bytes(held.participant_id)))
        .map(|member| member.household)
        .collect()
}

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
    pub(crate) detentions: &'a PeriodDetentions,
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
    let resources = organizer_time::resources(
        state,
        inputs.config,
        period,
        &inputs.detentions.held_households,
    )?;
    let households = household_facts(state, period, pay, inputs.opening)?;
    babylon_practice_contract::resolve_organization_period(
        inputs.config,
        inputs.opening,
        inputs.opening_journal,
        inputs.commitment,
        resolved,
        &resources,
        &households,
        &OrganizationDetentions {
            in_force: &inputs.detentions.in_force,
            support_micros: inputs.detentions.support_micros,
            // Support is paid from the organization's money, and no posting moves that money
            // yet: the posting needs its own receipt family, and ADR344 names no price. Until
            // then the organization has nothing to pay with, so every detention is absorbed.
            support_funds_micros: 0,
        },
    )
    .map_err(MaterialWorldError::Organizer)
}

#[cfg(test)]
mod tests {
    use babylon_practice_contract::{MemberRole, OrganizationMember};

    use super::*;

    const ORGANIZATION: u64 = 101;

    fn detention(household: u8) -> Detention {
        Detention {
            participant_id: OrganizationMemberId::derive(ORGANIZATION, [household; 32]).to_bytes(),
            organization_id: ORGANIZATION,
            from_period: 3,
            periods: 2,
            supported_at: None,
        }
    }

    #[test]
    fn only_a_detained_member_on_the_roster_has_its_household_hours_withheld() {
        let members = [(1, MemberRole::Organizer), (2, MemberRole::Supporter)]
            .into_iter()
            .map(|(household, role)| {
                let member = OrganizationMember::new(ORGANIZATION, [household; 32], 0, role, 8);
                (member.id, member)
            })
            .collect();
        let roster = OrganizationRoster::new(ORGANIZATION, 16, members).expect("a roster");
        assert_eq!(held_households(&roster, &[]).len(), 0);
        assert_eq!(
            held_households(&roster, &[detention(2), detention(5)]),
            vec![[2; 32]],
            "household 5 is not on the roster, so no hours of it are counted or withheld"
        );
    }
}
