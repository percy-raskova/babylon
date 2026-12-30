//! The organization's internal life in one material period (PER-401): what the period's closed
//! receipts show of the member and invited households, and the resolution that reads them.
//!
//! The rules live in `babylon_practice_contract::resolve_organization_period`. This module only
//! reads the material facts those rules weigh: a household's pay is the wages its members accrued
//! in the period, and its free hours are what its time receipt left for contribution, less the
//! contributions the close already debited.
use std::collections::BTreeMap;
use std::collections::BTreeSet;

use babylon_kernel::currency::Currency;
use babylon_kernel::replay::RngSeedContext;
use babylon_material_circuit::{
    AccountId, CircuitAccounting, FinalDemandPrincipalId, MaterialCircuitState,
    MemberLaborUseReceipt, OrganizationAccountId, OrganizationPaymentOrder, PublicAccountId,
};
use babylon_practice_contract::{
    CityPdConfig, Detention, DetentionAnswer, OrganizationBook, OrganizationDetentions,
    OrganizationHouseholdFacts, OrganizationMemberId, OrganizationRoster, OrganizerChoice,
    OrganizerCommitment, OrganizerConfig, OrganizerDetentionAnswerRow, OrganizerOutcome,
    OrganizerPeriodJournal, OrganizerState, PublicContactRecord, PublicVenuePolicy,
    ResolvedOrganizerPeriod, StateForces,
};

use super::city_pd_detention;
use super::organization_workplace::{self, WorkplaceFacts};
use super::organizer_time;
use super::pay_fight::PayFightReceipts;
use super::CityPdRegister;
use super::MaterialWorldError;
use super::PayFightRegister;

/// What the forces' detentions put before the organization in one period (ADR344 R1 and R2,
/// ADR347 C.7).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PeriodDetentions {
    /// The detentions of the organization's members in force in the period, by any force, in
    /// member order.
    pub(crate) in_force: Vec<Detention>,
    /// The Designed price of support for each hour a period a member City PD detains can give,
    /// from City PD's captured terms.
    pub(crate) support_hourly_micros: i128,
    /// The same price for a member the state force detains, from the state force's own terms;
    /// None where the campaign carries no state force that detains.
    pub(crate) state_support_hourly_micros: Option<i128>,
    /// The households whose hours are withheld from the period's practice: those of the
    /// members held as the period opens, and those of the members whose ties are still cold.
    pub(crate) quiet_households: Vec<[u8; 32]>,
    /// The members City PD holds from an engagement the organization lost (Contact), in member
    /// order. They give no hours, but the meeting answers no support for them: no force
    /// decided their detention, so no outcome stands for a support act to cite.
    pub(crate) captured: Vec<Detention>,
}

impl PeriodDetentions {
    /// Every member held in the period, by a force's decision or from an engagement.
    pub(crate) fn held_members(&self) -> BTreeSet<OrganizationMemberId> {
        self.in_force
            .iter()
            .chain(&self.captured)
            .map(|held| OrganizationMemberId::from_bytes(held.participant_id))
            .collect()
    }
}

/// The price the state force's own terms put on support, for each hour a period a member it
/// detains can give (ADR347 C.7): None where the campaign carries no state force, or one whose
/// content authors no detention terms. No other force's terms stand in for it.
fn state_support_hourly(forces: &StateForces) -> Option<i128> {
    forces
        .state_police
        .and_then(|force| force.detention)
        .and_then(|terms| terms.support_hourly_micros)
}

/// The detentions City PD's opening register puts before the organization in `period`, those of
/// the state and federal forces of `forces` among them.
///
/// The organizer's period runs before City PD's, so a detention that begins in `period` is
/// drawn here as its force's own resolution draws it. Each force's detention is priced from that
/// force's terms. The ties a detained member carried stay cold for a set time from the
/// detention's start, so the book's cold rows of the period are read with them. A campaign with
/// no detention record, or with no organization book, has none.
pub(super) fn period_detentions(
    city_pd: Option<&CityPdRegister>,
    forces: &StateForces,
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
        support_hourly_micros: record.terms.support_hourly_micros,
        state_support_hourly_micros: state_support_hourly(forces),
        ..PeriodDetentions::default()
    };
    for row in city_pd_detention::in_force(record, rng, period)? {
        if row.detention.organization_id == config.controlled_actor_id {
            detentions.in_force.push(row.detention);
        }
    }
    detentions.captured = city_pd_detention::captured_in_force(record, period)?;
    let held: Vec<Detention> = detentions
        .in_force
        .iter()
        .chain(&detentions.captured)
        .copied()
        .collect();
    detentions.quiet_households = quiet_households(book, &held, period);
    Ok(detentions)
}

/// The households whose hours the practice of `period` does not get: those of the members
/// held in it, and those of the members whose ties the book still keeps cold in it.
fn quiet_households(book: &OrganizationBook, in_force: &[Detention], period: u64) -> Vec<[u8; 32]> {
    let mut quiet = held_households(&book.roster, in_force);
    for row in &book.cold {
        if row.quiet(period) && !quiet.contains(&row.household) {
            quiet.push(row.household);
        }
    }
    quiet
}

/// The households of the roster's members among `in_force`. A detained participant who has
/// left the roster has no household the organization counts hours from, and a detained slice
/// gives it no practice hours to withhold (ADR348 R7).
fn held_households(roster: &OrganizationRoster, in_force: &[Detention]) -> Vec<[u8; 32]> {
    in_force
        .iter()
        .filter_map(|held| roster.member(OrganizationMemberId::from_bytes(held.participant_id)))
        .filter(|member| member.slice.is_none())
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

/// What the closed period's receipts show of each member and each invited household that is a
/// group whole; a slice's facts are its workplace's (ADR348).
///
/// A household with no time receipt of the period has no row: nothing decides for it and no
/// assignment is checked against it. A household with a time receipt and no wage row has no pay.
/// Its pay is net of the wage tax to come, as the close takes dues on it (PF3).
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
        .filter(|member| member.slice.is_none())
        .map(|member| member.household)
        .chain(
            book.pending_invitations
                .iter()
                .filter(|row| row.slice.is_none())
                .map(|row| row.household),
        )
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
        let gross = pay
            .iter()
            .find(|(payee, _)| *payee == principal)
            .map_or(0, |(_, micros)| *micros);
        let net = match &state.accounting {
            CircuitAccounting::Monetary(_) => babylon_material_circuit::wages_net_of_tax(
                state,
                principal,
                Currency::from_micro_units(gross),
            )
            .map_err(|_| MaterialWorldError::Arithmetic)?
            .micro_units(),
            CircuitAccounting::PhysicalControl => gross,
        };
        facts.push(OrganizationHouseholdFacts {
            household,
            pay_per_period_micros: net,
            contribution_free_hours: receipt
                .contribution_available_hours
                .checked_sub(spent)
                .ok_or(MaterialWorldError::Arithmetic)?,
        });
    }
    Ok(facts)
}

/// The closed period the organization's meeting reads: the state after the close, the wages each
/// household's members accrued, what the organization's account can pay, and, where the world
/// weighs the pay fight, the close's receipts the weighings read and their book.
pub(super) struct ClosedPeriod<'a> {
    pub(super) state: &'a MaterialCircuitState,
    pub(super) period: u64,
    pub(super) pay: &'a [(FinalDemandPrincipalId, i128)],
    pub(super) support_funds_micros: i128,
    pub(super) pay_fight: Option<(&'a PayFightReceipts, &'a PayFightRegister)>,
}

/// Everything the organization's period reads beside the candidate's material state.
pub(crate) struct OrganizationPeriod<'a> {
    pub(crate) config: &'a OrganizerConfig,
    pub(crate) opening: &'a OrganizerState,
    pub(crate) opening_journal: &'a OrganizerPeriodJournal,
    pub(crate) commitment: Option<&'a OrganizerCommitment>,
    pub(crate) detentions: &'a PeriodDetentions,
}

/// The public-venue record of the contact `commitment` completed in `resolved`, if the venue
/// publishes one: the record the tick appends to the venue's history after the organizer's
/// period is sealed, named here by the digest it will carry.
fn public_contacts(
    venue: Option<&PublicVenuePolicy>,
    commitment: Option<&OrganizerCommitment>,
    resolved: &ResolvedOrganizerPeriod,
) -> Result<Vec<PublicContactRecord>, MaterialWorldError> {
    let (Some(policy), Some(commitment)) = (venue, commitment) else {
        return Ok(vec![]);
    };
    if commitment.command.choice != OrganizerChoice::Reinforce {
        return Ok(vec![]);
    }
    let Some(receipt) = resolved.journal.receipts.iter().find(|receipt| {
        receipt.commitment_id == Some(commitment.commitment_id)
            && receipt.outcome == OrganizerOutcome::ContactCompleted
    }) else {
        return Ok(vec![]);
    };
    // The same record the tick publishes once the organizer's period is sealed.
    let record = crate::public_venue::contact_record(
        policy,
        resolved.journal.period,
        receipt.receipt_id,
        receipt.contact_product_id.ok_or(MaterialWorldError::Wire)?,
    )
    .map_err(|_| MaterialWorldError::Wire)?;
    Ok(vec![PublicContactRecord {
        receipt_id: receipt.receipt_id,
        record: record.source_id,
    }])
}

/// Resolve the organization's internal life after the period's practice resolved.
///
/// A campaign that keeps no organization book is returned unchanged.
pub(super) fn resolve(
    closed: &ClosedPeriod<'_>,
    inputs: &OrganizationPeriod<'_>,
    venue: Option<&PublicVenuePolicy>,
    resolved: ResolvedOrganizerPeriod,
) -> Result<ResolvedOrganizerPeriod, MaterialWorldError> {
    if inputs.config.organization.is_none() {
        return Ok(resolved);
    }
    let (state, period) = (closed.state, closed.period);
    let support_funds_micros = closed.support_funds_micros;
    let published = public_contacts(venue, inputs.commitment, &resolved)?;
    let resources = organizer_time::resources(
        state,
        inputs.config,
        period,
        &inputs.detentions.quiet_households,
    )?;
    let households = household_facts(state, period, closed.pay, inputs.opening)?;
    let workplace = match closed.pay_fight {
        Some((receipts, register)) => {
            organization_workplace::facts(&organization_workplace::Reading {
                state,
                period,
                config: inputs.config,
                opening: inputs.opening,
                calls: &resolved.state.standing_calls().collect::<Vec<_>>(),
                receipts,
                book: register.book(),
                organized_at: inputs.commitment.and_then(|commitment| {
                    match commitment.command.choice {
                        OrganizerChoice::OrganizeAt { workplace } => Some(workplace),
                        _ => None,
                    }
                }),
            })?
        }
        None => WorkplaceFacts::default(),
    };
    babylon_practice_contract::resolve_organization_period(
        inputs.config,
        inputs.opening,
        inputs.opening_journal,
        inputs.commitment,
        resolved,
        &resources,
        &households,
        &workplace.workplace(),
        &OrganizationDetentions {
            in_force: &inputs.detentions.in_force,
            taken_in_fights: &inputs.detentions.captured,
            support_hourly_micros: inputs.detentions.support_hourly_micros,
            state_support_hourly_micros: inputs.detentions.state_support_hourly_micros,
            // Support is bail the organization pays the county's public account, by order at the
            // next opening (PER-385); the meeting can pay what the organization's account holds.
            support_funds_micros,
        },
        &published,
    )
    .map_err(MaterialWorldError::Organizer)
}

/// What the organization's account holds after the close, all the support a meeting of this period
/// can pay (PER-385): nothing where the world cannot carry the payment, as it carries an
/// organization's payments only among the orders the pay fight's weighings write.
///
/// # Errors
/// `Wire` for an organization account the book does not hold.
pub(super) fn support_funds(
    state: &MaterialCircuitState,
    config: &OrganizerConfig,
    pay_fight: Option<&PayFightRegister>,
) -> Result<i128, MaterialWorldError> {
    let (Some(_), Some(collection), CircuitAccounting::Monetary(economy)) =
        (pay_fight, &config.collection, &state.accounting)
    else {
        return Ok(0);
    };
    let account = AccountId::Organization(OrganizationAccountId::from_bytes(
        collection.organization_account_id,
    ));
    let cash = economy
        .book
        .cash(account)
        .map_err(|_| MaterialWorldError::Wire)?;
    Ok(cash.micro_units().max(0))
}

/// The bail a meeting's answers owe: the support of each detention the meeting answered by
/// paying it, whichever force holds the member. A federal detention is never answered so, and
/// its support is priced at nothing (ADR347 C.7).
fn bail_owed(answers: &[OrganizerDetentionAnswerRow]) -> i128 {
    answers
        .iter()
        .filter(|row| row.answer == DetentionAnswer::PaySupport)
        .map(|row| row.item.support_micros.max(0))
        .sum()
}

/// The bail the meeting of this period paid (PER-385): one payment of the organization to the
/// county's public account, the support of each detention the meeting answered by paying it,
/// made at the next opening. A detention by the state force is bailed at the county as one by
/// City PD is (ADR347 C.7), so the two are one payment to one payee. None where no meeting of
/// the period paid support.
#[must_use]
pub(super) fn bail_payments(
    config: Option<&OrganizerConfig>,
    journal: Option<&OrganizerPeriodJournal>,
    county: Option<&CityPdConfig>,
    period: u64,
) -> Vec<OrganizationPaymentOrder> {
    let (Some(config), Some(journal), Some(county)) = (config, journal, county) else {
        return Vec::new();
    };
    let (Some(collection), Some(entries)) = (&config.collection, journal.latest()) else {
        return Vec::new();
    };
    let Some(meeting) = entries
        .meeting
        .as_ref()
        .filter(|meeting| meeting.period == period)
    else {
        return Vec::new();
    };
    let bail = bail_owed(&meeting.detentions);
    if bail <= 0 {
        return Vec::new();
    }
    vec![OrganizationPaymentOrder {
        organization: OrganizationAccountId::from_bytes(collection.organization_account_id),
        payee: AccountId::Public(PublicAccountId::from_bytes(county.public_account_id)),
        amount: Currency::from_micro_units(bail),
    }]
}

#[cfg(test)]
mod tests {
    use babylon_practice_contract::{
        ColdContacts, DetentionAgendaItem, ForceKind, MemberRole, OrganizationMember,
        OrganizerDetentionAnswerBasis, SlideRecord, COLD_CONTACT_PERIODS,
    };

    use super::super::state_tree_turn::tests as tree_fixture;
    use super::*;

    const ORGANIZATION: u64 = 101;

    fn detention(household: u8) -> Detention {
        Detention {
            participant_id: OrganizationMemberId::derive(ORGANIZATION, [household; 32]).to_bytes(),
            organization_id: ORGANIZATION,
            from_period: 3,
            periods: 2,
            supported_at: None,
            force: None,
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

    #[test]
    fn a_member_held_by_any_force_has_its_household_hours_withheld() {
        let members = [1, 2, 3, 4]
            .into_iter()
            .map(|household| {
                let role = if household == 1 {
                    MemberRole::Organizer
                } else {
                    MemberRole::Supporter
                };
                let member = OrganizationMember::new(ORGANIZATION, [household; 32], 0, role, 8);
                (member.id, member)
            })
            .collect();
        let roster = OrganizationRoster::new(ORGANIZATION, 16, members).expect("a roster");
        let held: Vec<Detention> = [
            (2, None),
            (3, Some(ForceKind::StatePolice)),
            (4, Some(ForceKind::Federal)),
        ]
        .into_iter()
        .map(|(household, force)| Detention {
            force,
            ..detention(household)
        })
        .collect();
        let mut quiet = held_households(&roster, &held);
        quiet.sort_unstable();
        assert_eq!(quiet, vec![[2; 32], [3; 32], [4; 32]]);
    }

    #[test]
    fn the_state_forces_support_price_is_read_from_its_own_terms() {
        let carried = tree_fixture::forces(10, 10);
        assert_eq!(
            state_support_hourly(&carried),
            Some(20_000_000),
            "the fixture's state force prices support at 20 dollars an hour"
        );
        let mut untermed = carried;
        untermed
            .state_police
            .as_mut()
            .expect("the state force")
            .detention = None;
        assert_eq!(state_support_hourly(&untermed), None);
        assert_eq!(
            state_support_hourly(&StateForces {
                state_police: None,
                ..carried
            }),
            None,
            "the federal force's terms price no support for the state force"
        );
        assert_eq!(state_support_hourly(&StateForces::default()), None);
    }

    /// The meeting's answer to a detention of `household`'s member by `force`.
    fn answered(
        household: u8,
        force: Option<ForceKind>,
        answer: DetentionAnswer,
        support_micros: i128,
    ) -> OrganizerDetentionAnswerRow {
        OrganizerDetentionAnswerRow {
            item: DetentionAgendaItem {
                detention: Detention {
                    force,
                    ..detention(household)
                },
                meeting_period: 4,
                support_micros,
            },
            answer,
            basis: match (answer, force) {
                (DetentionAnswer::PaySupport, _) => OrganizerDetentionAnswerBasis::Ordered,
                (DetentionAnswer::Absorb, Some(ForceKind::Federal)) => {
                    OrganizerDetentionAnswerBasis::NoSupport
                }
                (DetentionAnswer::Absorb, _) => OrganizerDetentionAnswerBasis::NotOrdered,
            },
        }
    }

    #[test]
    fn bail_is_the_support_the_meeting_paid_for_city_pds_and_the_state_forces_detentions() {
        let rows = [
            answered(2, None, DetentionAnswer::PaySupport, 40_000_000),
            answered(
                3,
                Some(ForceKind::StatePolice),
                DetentionAnswer::PaySupport,
                160_000_000,
            ),
            answered(4, Some(ForceKind::Federal), DetentionAnswer::Absorb, 0),
            answered(
                5,
                Some(ForceKind::StatePolice),
                DetentionAnswer::Absorb,
                160_000_000,
            ),
        ];
        assert_eq!(
            bail_owed(&rows),
            200_000_000,
            "City PD's and the state force's paid support, and nothing for the federal detention"
        );
        assert_eq!(bail_owed(&rows[2..]), 0);
        assert_eq!(bail_owed(&[]), 0);
    }

    #[test]
    fn a_cold_household_gives_practice_no_hours_for_exactly_three_periods() {
        let supporter = OrganizationMember::new(ORGANIZATION, [2; 32], 0, MemberRole::Supporter, 8);
        let members = [
            OrganizationMember::new(ORGANIZATION, [1; 32], 0, MemberRole::Organizer, 8),
            supporter.clone(),
        ]
        .into_iter()
        .map(|member| (member.id, member))
        .collect();
        let book = OrganizationBook {
            roster: OrganizationRoster::new(ORGANIZATION, 16, members).expect("a roster"),
            slide_record: SlideRecord::new(),
            agenda: vec![],
            pending_invitations: vec![],
            detentions: vec![],
            brought: vec![],
            contracts: vec![],
            whole_member_workplaces: vec![],
            investigated_workplaces: vec![],
            organizing_demands: vec![],
            // The detention began in period 3 and held one period only.
            cold: vec![ColdContacts {
                member: supporter.id,
                household: supporter.household,
                from_period: 3,
            }],
        };
        let quiet: Vec<u64> = (2..=7)
            .filter(|period| quiet_households(&book, &[], *period) == vec![[2; 32]])
            .collect();
        assert_eq!(quiet, vec![3, 4, 5]);
        assert_eq!(COLD_CONTACT_PERIODS, 3);
        assert_eq!(quiet_households(&book, &[], 6).len(), 0);
        assert_eq!(
            quiet_households(&book, &[detention(2)], 3),
            vec![[2; 32]],
            "a household both held and cold is withheld once"
        );
    }
}
