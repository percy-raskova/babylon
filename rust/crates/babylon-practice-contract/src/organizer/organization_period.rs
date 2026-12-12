//! One period of the organization's internal life (PER-401): the meeting, the households'
//! membership decisions, the invitations and the liberal acts that become the next agenda.
//!
//! The order inside a period follows PF8 and the Director's ruling of 2026-12-08:
//!
//! 1. The meeting sits and answers every item raised for this period. An item the accepted order
//!    names is struggled over while the organizer household's free hours last, in item-key order;
//!    every other item slides. A shortage of hours never refuses the period.
//! 2. Each household invited last period weighs its invitation, and each member that is not the
//!    organizer weighs staying, from the aid receipts of the last year and its own pay.
//! 3. The organization invites the households it reached this period through a completed
//!    contact, a hearing invitation or delivered local aid. Where agitation left readiness at the
//!    workplace's hex, a completed contact reaches further and uses it. They decide next period.
//! 4. Each cadre and supporter that was a member before this period is assigned the Designed
//!    hours. The hours its household had free are what it delivered; a shortfall is a liberal act
//!    and an item of the next meeting. The organizer is not assigned: its shortfall is
//!    `InsufficientTime` on its own receipt.
//!
//! 5. Each organizer receipt of the period names the members it involves, by its digest.
//!
//! No doctrine tag has a source yet, so only skipped assigned work is recognized.

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use babylon_kernel::clock::TICKS_PER_YEAR;

use super::contract;
use super::naming;
use super::{
    ColdContacts, OrganizationBook, OrganizationInvitation, OrganizerAidCashStatus,
    OrganizerAidSupportStatus, OrganizerAssignedWorkRow, OrganizerChoice, OrganizerCommitment,
    OrganizerConfig, OrganizerDetentionAnswerBasis, OrganizerDetentionAnswerRow, OrganizerError,
    OrganizerMeetingChoiceBasis, OrganizerMeetingChoiceRow, OrganizerMeetingReceipt,
    OrganizerMembershipRow, OrganizerOrganizationTerms, OrganizerOutcome, OrganizerPeriodJournal,
    OrganizerPeriodJournalEntries, OrganizerPeriodTimeResources, OrganizerRefusal, OrganizerState,
    OrganizerTimeBindingMode, OrganizerTimeUse, ResolvedOrganizerPeriod,
};
use crate::{
    AgendaItemId, AssignedWorkObservation, BenefitKind, CausalEvent, Detention,
    DetentionAgendaItem, DetentionAnswer, EventActor, EventCause, EventCost, EventId, EventKind,
    GridCell, HouseholdStanding, MeetingChoice, MeetingObservations, MeetingSitting, MeetingTerms,
    MemberRole, MembershipBenefit, MembershipChange, MembershipDecision, OrganizationDues,
    OrganizationMemberId, OrganizationRoster, ORGANIZATION_MEMBER_JOINED, ORGANIZATION_MEMBER_LEFT,
};

/// The effect the sitting act writes.
pub const ORGANIZATION_MEETING_SAT: &str = "organization_meeting_sat";

/// The effect the outcome of a split pressure writes.
pub const ORGANIZATION_SPLIT_PRESSURE: &str = "split_pressure";

/// What the period's closed receipts show of one household the organization counts or invited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrganizationHouseholdFacts {
    /// The household's principal identity.
    pub household: [u8; 32],
    /// The wages its members accrued this period, in micros; zero for a household with no pay.
    pub pay_per_period_micros: i128,
    /// The hours its time receipt left free for contribution this period, less the contributions
    /// already debited before the organizer's own practice.
    pub contribution_free_hours: u64,
}

/// What City PD's detentions put before one period of the organization (ADR344 R1 and R2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrganizationDetentions<'a> {
    /// Every detention of one of the organization's members that City PD's register shows for
    /// this period, the one that begins in it included.
    pub in_force: &'a [Detention],
    /// The Designed price of support for a detention that begins this period, in micros for
    /// each hour a period the detained member can give the organization.
    pub support_hourly_micros: i128,
    /// The money the organization can pay toward support at this period's meeting, in micros.
    pub support_funds_micros: i128,
}

impl OrganizationDetentions<'_> {
    /// A period City PD detains no one in.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            in_force: &[],
            support_hourly_micros: 0,
            support_funds_micros: 0,
        }
    }
}

/// A public-venue record of a contact the organizer completed this period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PublicContactRecord {
    /// The organizer receipt of the completed contact.
    pub receipt_id: [u8; 32],
    /// The public record's digest, its `source_id`.
    pub record: [u8; 32],
}

/// The roster after the period's public contact records name the members they show.
///
/// A completed contact that the venue publishes shows the households of the partner bodies that
/// gave it time. Each of those households that the organization counted as a member when the
/// period opened, and still counts, is named by the record's digest. The organizer is not named:
/// the record is of the organizer's own contact.
fn name_public_contacts(
    config: &OrganizerConfig,
    opening: &OrganizationRoster,
    mut roster: OrganizationRoster,
    entries: &OrganizerPeriodJournalEntries,
    public_contacts: &[PublicContactRecord],
) -> Result<OrganizationRoster, OrganizerError> {
    if public_contacts.is_empty() {
        return Ok(roster);
    }
    let OrganizerTimeBindingMode::Household { bindings } = &config.time_binding else {
        return Err(OrganizerError::TimeBindingMismatch);
    };
    for published in public_contacts {
        let receipt = entries
            .receipts
            .iter()
            .find(|receipt| {
                receipt.receipt_id == published.receipt_id
                    && receipt.choice == OrganizerChoice::Reinforce
                    && receipt.outcome == OrganizerOutcome::ContactCompleted
            })
            .ok_or(OrganizerError::InvalidState)?;
        for usage in &receipt.time_use {
            if usage.actor_id == config.controlled_actor_id {
                continue;
            }
            let household = bindings
                .iter()
                .find(|binding| binding.contributor_id == usage.contributor_id)
                .ok_or(OrganizerError::TimeBindingMismatch)?
                .principal_id;
            let id = OrganizationMemberId::derive(roster.organization(), household);
            let counted = |roster: &OrganizationRoster| {
                roster
                    .member(id)
                    .is_some_and(|member| member.role != MemberRole::Organizer)
            };
            if counted(opening) && counted(&roster) {
                roster = roster
                    .name(id, published.record)
                    .map_err(|_| OrganizerError::InvalidState)?;
            }
        }
    }
    Ok(roster)
}

/// The meeting's answer to each detention due at `period`, in the book's member order, and the
/// detentions as the answers left them.
///
/// A detention the accepted order names is paid support while the organization's money lasts,
/// in member order, where the force that holds the member allows support; every other one is
/// absorbed. A shortage of money never refuses the period.
fn answer_detentions(
    due: &[DetentionAgendaItem],
    ordered: &BTreeSet<OrganizationMemberId>,
    funds_micros: i128,
    period: u64,
) -> Result<(Vec<OrganizerDetentionAnswerRow>, Vec<Detention>), OrganizerError> {
    let mut funds = funds_micros.max(0);
    let mut rows = Vec::with_capacity(due.len());
    let mut answered = Vec::with_capacity(due.len());
    for item in due {
        let held = &item.detention;
        let named = ordered.contains(&OrganizationMemberId::from_bytes(held.participant_id));
        let holds = held.holds(period).map_err(|_| OrganizerError::Arithmetic)?;
        let (answer, basis) = if !named {
            (
                DetentionAnswer::Absorb,
                OrganizerDetentionAnswerBasis::NotOrdered,
            )
        } else if !held.force_kind().allows_support() {
            (
                DetentionAnswer::Absorb,
                OrganizerDetentionAnswerBasis::NoSupport,
            )
        } else if !holds {
            (
                DetentionAnswer::Absorb,
                OrganizerDetentionAnswerBasis::NotHeld,
            )
        } else if funds < item.support_micros {
            (
                DetentionAnswer::Absorb,
                OrganizerDetentionAnswerBasis::FundsShort,
            )
        } else {
            (
                DetentionAnswer::PaySupport,
                OrganizerDetentionAnswerBasis::Ordered,
            )
        };
        let (after, paid) = item
            .answer(answer)
            .map_err(|_| OrganizerError::InvalidState)?;
        funds = funds
            .checked_sub(paid.money_micros)
            .ok_or(OrganizerError::Arithmetic)?;
        answered.push(after);
        rows.push(OrganizerDetentionAnswerRow {
            item: *item,
            answer,
            basis,
        });
    }
    Ok((rows, answered))
}

/// The organization's act of sitting: the meeting of `period`, decided by `decision_digest`.
///
/// The sitting is the earlier event the period's other internal events name: an invitation it
/// issues, a member's leave, and the delivery it checked for a skipped assignment.
fn sitting_event(
    organization: u64,
    decision_digest: [u8; 32],
    period: u64,
    ordinal: u32,
) -> CausalEvent {
    CausalEvent {
        kind: EventKind::Act,
        actor: Some(EventActor::Organization(organization)),
        cell: Some(GridCell {
            row: GridCell::ROW_BUILD_ORGANIZATION,
            column: GridCell::COLUMN_ORGANIZATION,
        }),
        practice: None,
        target: None,
        site: None,
        causes: vec![EventCause::Decision(decision_digest)],
        draws: Vec::new(),
        writes: vec![ORGANIZATION_MEETING_SAT.to_owned()],
        cost: EventCost::default(),
        period,
        ordinal,
    }
}

const fn membership_write(decision: MembershipDecision) -> Option<&'static str> {
    match decision {
        MembershipDecision::Join => Some(ORGANIZATION_MEMBER_JOINED),
        MembershipDecision::Leave => Some(ORGANIZATION_MEMBER_LEFT),
        MembershipDecision::Decline | MembershipDecision::Stay => None,
    }
}

const fn change_of(row: &OrganizerMembershipRow) -> MembershipChange {
    MembershipChange {
        household: row.household,
        decision: row.decision,
        decision_receipt: row.decision_receipt,
        prompted_by: row.prompted_by,
    }
}

fn next_ordinal(ordinal: u32) -> Result<u32, OrganizerError> {
    ordinal.checked_add(1).ok_or(OrganizerError::Arithmetic)
}

/// The ordinal after `count` events that start at `first`.
fn ordinal_after(first: u32, count: usize) -> Result<u32, OrganizerError> {
    u32::try_from(count)
        .ok()
        .and_then(|count| first.checked_add(count))
        .ok_or(OrganizerError::Arithmetic)
}

/// The outcome of one split pressure: no actor, caused by each act of this meeting that let an
/// act of the member slide.
fn split_pressure_event(causes: Vec<EventCause>, period: u64, ordinal: u32) -> CausalEvent {
    CausalEvent {
        kind: EventKind::Outcome,
        actor: None,
        cell: None,
        practice: None,
        target: None,
        site: None,
        causes,
        draws: Vec::new(),
        writes: vec![ORGANIZATION_SPLIT_PRESSURE.to_owned()],
        cost: EventCost::default(),
        period,
        ordinal,
    }
}

/// The causal events of one meeting receipt, in ordinal order from `receipt.first_ordinal`.
///
/// First the sitting act; then one organization act a choice, each caused by its item's
/// liberal-act outcome of the period before and by the decision; then one outcome a join or a
/// leave; then one outcome a recognized liberal act, caused by the sitting; last one outcome a
/// split pressure, caused by the meeting's slides of that member. A join names the sitting that
/// invited the household, an event of the period before, so the events of one period validate
/// only in a log that also holds the earlier period's.
///
/// The register stores the identities of the sitting and of the liberal-act outcomes, so the
/// split pressures come last: no stored identity depends on their ordinals.
///
/// # Errors
///
/// [`OrganizerError::InvalidState`] for a campaign without organization terms, a receipt whose
/// acts no rule recorded or a split pressure on a member no choice let slide;
/// [`OrganizerError::Arithmetic`] when an ordinal overflows.
pub fn organization_meeting_events(
    config: &OrganizerConfig,
    receipt: &OrganizerMeetingReceipt,
) -> Result<Vec<CausalEvent>, OrganizerError> {
    let terms = config
        .organization
        .as_ref()
        .ok_or(OrganizerError::InvalidState)?;
    let organization = config.controlled_actor_id;
    let mut ordinal = receipt.first_ordinal;
    let mut events = vec![sitting_event(
        organization,
        receipt.decision_digest,
        receipt.period,
        ordinal,
    )];
    let mut slides = Vec::new();
    for row in &receipt.choices {
        ordinal = next_ordinal(ordinal)?;
        let hours = match row.choice {
            MeetingChoice::Struggle => terms.struggle_hours_per_item,
            MeetingChoice::LetSlide => 0,
        };
        let event = crate::meeting_choice_event(
            organization,
            row.act_event,
            receipt.decision_digest,
            row.choice,
            hours,
            receipt.period,
            ordinal,
        );
        if row.choice == MeetingChoice::LetSlide {
            slides.push((row.key.member, event.event_id()));
        }
        events.push(event);
    }
    for row in &receipt.membership {
        let Some(write) = membership_write(row.decision) else {
            continue;
        };
        ordinal = next_ordinal(ordinal)?;
        events.push(crate::membership_change_event(
            &change_of(row),
            write,
            receipt.period,
            ordinal,
        ));
    }
    if !receipt.acts.is_empty() {
        let record = crate::record_liberal_acts(&receipt.acts, next_ordinal(ordinal)?)
            .map_err(|_| OrganizerError::InvalidState)?;
        events.extend(record.events().iter().cloned());
    }
    for pressure in &receipt.split_pressures {
        let causes: Vec<_> = slides
            .iter()
            .filter(|(member, _)| *member == pressure.member)
            .map(|(_, slide)| EventCause::Event(*slide))
            .collect();
        if causes.is_empty() {
            return Err(OrganizerError::InvalidState);
        }
        let last = events.last().map_or(ordinal, |event| event.ordinal);
        events.push(split_pressure_event(
            causes,
            receipt.period,
            next_ordinal(last)?,
        ));
    }
    Ok(events)
}

/// The household hours the period's practices and hearing already spent, without collection
/// hours, which the material close debited itself.
fn practice_uses(entries: &OrganizerPeriodJournalEntries) -> Vec<&OrganizerTimeUse> {
    entries
        .receipts()
        .filter(|receipt| receipt.choice != OrganizerChoice::Collect)
        .flat_map(|receipt| &receipt.time_use)
        .chain(entries.hearing.iter().flat_map(|hearing| &hearing.time_use))
        .chain(entries.doctrine.iter().flat_map(|upkeep| &upkeep.time_use))
        .collect()
}

fn sum_hours<'a>(
    mut rows: impl Iterator<Item = &'a OrganizerTimeUse>,
) -> Result<u64, OrganizerError> {
    rows.try_fold(0_u64, |sum, row| {
        sum.checked_add(row.hours).ok_or(OrganizerError::Arithmetic)
    })
}

/// The organizer body's contributor identity and the hours its household really has free for
/// the meeting: what its shared budget has left after the period's practices, within what the
/// body itself can still give.
fn organizer_free_hours(
    config: &OrganizerConfig,
    resources: &OrganizerPeriodTimeResources,
    uses: &[&OrganizerTimeUse],
) -> Result<(u64, u64), OrganizerError> {
    let body = config
        .participants
        .iter()
        .find(|participant| {
            participant
                .commitments
                .iter()
                .any(|commitment| commitment.actor_id == config.controlled_actor_id)
        })
        .ok_or(OrganizerError::InvalidConfig)?;
    let budget_of = |contributor_id: u64| {
        resources
            .bindings
            .iter()
            .find(|binding| binding.contributor_id == contributor_id)
            .map(|binding| binding.budget_id)
    };
    let budget = budget_of(body.contributor_id).ok_or(OrganizerError::TimeBindingMismatch)?;
    let capacity = resources
        .capacities
        .iter()
        .find(|capacity| capacity.resource_id == budget)
        .ok_or(OrganizerError::TimeCapacityMissing)?
        .available;
    let on_budget = sum_hours(
        uses.iter()
            .copied()
            .filter(|row| budget_of(row.contributor_id) == Some(budget)),
    )?;
    let own = sum_hours(
        uses.iter()
            .copied()
            .filter(|row| row.contributor_id == body.contributor_id),
    )?;
    let free = capacity
        .saturating_sub(on_budget)
        .min(body.available_hours.saturating_sub(own));
    Ok((body.contributor_id, free))
}

/// What the organization's aid paid `household`, one benefit an original gift, from the retained
/// journal's aid receipts.
fn aid_benefits(journal: &OrganizerPeriodJournal, household: [u8; 32]) -> Vec<MembershipBenefit> {
    let mut originals = BTreeSet::new();
    let mut benefits = Vec::new();
    for entries in &journal.periods {
        for row in &entries.aid_receipts {
            let cash = row.support.material_postings.payer_cash_granted_micros;
            if row.support.recipient_principal_id == household
                && row.support.cash_status == OrganizerAidCashStatus::Granted
                && cash > 0
                && originals.insert(row.support.original_commitment_id)
            {
                benefits.push(MembershipBenefit {
                    source_receipt: row.practice.receipt_id,
                    period: entries.period,
                    kind: BenefitKind::AidPaid,
                    money_micros: cash,
                });
            }
        }
    }
    benefits
}

/// The households the organization reached this period, each with the receipt that reached it.
///
/// A completed contact reaches the households of the partner bodies that gave it time; a hearing
/// invitation reaches the households of the claimants' and the partner's bodies; delivered local
/// aid reaches its recipient. A review contact names a county position, which is no household
/// principal, so it reaches no household this rule can name.
fn reached_households(
    config: &OrganizerConfig,
    entries: &OrganizerPeriodJournalEntries,
) -> Result<BTreeMap<[u8; 32], [u8; 32]>, OrganizerError> {
    let mut reached = BTreeMap::<[u8; 32], [u8; 32]>::new();
    let mut reach = |household: [u8; 32], receipt_id: [u8; 32]| {
        let by = reached.entry(household).or_insert(receipt_id);
        *by = (*by).min(receipt_id);
    };
    for receipt in &entries.receipts {
        match (receipt.choice, receipt.outcome) {
            (OrganizerChoice::Reinforce, OrganizerOutcome::ContactCompleted) => {
                for usage in &receipt.time_use {
                    if usage.actor_id != config.controlled_actor_id {
                        let household = naming::household_of(config, usage.contributor_id)?;
                        reach(household, receipt.receipt_id);
                    }
                }
            }
            (OrganizerChoice::InviteToHearing(_), OrganizerOutcome::HearingInvitationIssued) => {
                for household in naming::hearing_households(config)? {
                    reach(household, receipt.receipt_id);
                }
            }
            _ => {}
        }
    }
    for row in &entries.aid_receipts {
        let delivered = matches!(
            row.support.status,
            OrganizerAidSupportStatus::Granted { .. }
        ) || row.support.cash_status == OrganizerAidCashStatus::Granted;
        if row.authorization.gift.commitment.command.choice == OrganizerChoice::LocalAid
            && row.support.period == entries.period
            && delivered
        {
            reach(row.support.recipient_principal_id, row.practice.receipt_id);
        }
    }
    Ok(reached)
}

/// Organize reads readiness (PER-56): where the workplace's hex holds readiness for the class the
/// campaign addresses, a completed workplace contact also reaches each bound household it did not
/// reach itself and that is not yet a member, in binding order, one unit of readiness a household,
/// while the stock lasts.
///
/// The households it adds are invited as any reached household is and weigh the invitation next
/// period from the same inputs (PF8); readiness changes who is asked, never how they answer. A
/// campaign without a book, an empty stock, or a period without a completed contact adds nobody
/// and spends nothing.
fn reach_the_readied(
    config: &OrganizerConfig,
    state: &mut OrganizerState,
    entries: &OrganizerPeriodJournalEntries,
    roster: &OrganizationRoster,
    reached: &mut BTreeMap<[u8; 32], [u8; 32]>,
) -> Result<(), OrganizerError> {
    let OrganizerTimeBindingMode::Household { bindings } = &config.time_binding else {
        return Err(OrganizerError::TimeBindingMismatch);
    };
    let Some(contact) = entries.receipts.iter().find(|receipt| {
        receipt.choice == OrganizerChoice::Reinforce
            && receipt.outcome == OrganizerOutcome::ContactCompleted
    }) else {
        return Ok(());
    };
    for binding in bindings {
        let household = binding.principal_id;
        let member = OrganizationMemberId::derive(config.controlled_actor_id, household);
        if reached.contains_key(&household) || roster.member(member).is_some() {
            continue;
        }
        if !super::agitation::spend_workplace_unit(config, state)? {
            break;
        }
        reached.insert(household, contact.receipt_id);
    }
    Ok(())
}

/// The sum of the benefits dated within the last year before `period`.
fn brought_within_year(
    benefits: &[MembershipBenefit],
    period: u64,
) -> Result<i128, OrganizerError> {
    let start = period.saturating_sub(TICKS_PER_YEAR);
    benefits
        .iter()
        .filter(|benefit| (start..period).contains(&benefit.period))
        .try_fold(0_i128, |sum, benefit| {
            sum.checked_add(benefit.money_micros)
                .ok_or(OrganizerError::Arithmetic)
        })
}

/// Everything one period's membership weighing reads.
struct Weighing<'a> {
    config: &'a OrganizerConfig,
    terms: &'a OrganizerOrganizationTerms,
    journal: &'a OrganizerPeriodJournal,
    facts: &'a BTreeMap<[u8; 32], &'a OrganizationHouseholdFacts>,
    period: u64,
}

impl Weighing<'_> {
    /// One household's decision row, or none when no receipt of the period shows the household:
    /// without its receipts nothing decides for it.
    fn row(
        &self,
        household: [u8; 32],
        invited_by: Option<EventId>,
        sitting: EventId,
    ) -> Result<Option<OrganizerMembershipRow>, OrganizerError> {
        let Some(facts) = self.facts.get(&household) else {
            return Ok(None);
        };
        let dues = OrganizationDues::try_new(self.terms.dues_per_period_micros)
            .map_err(|_| OrganizerError::InvalidConfig)?;
        let standing = HouseholdStanding {
            household,
            pay_per_period_micros: facts.pay_per_period_micros,
            // No receipt yet shows a household taking work the organization's people stopped.
            struck_work_taken: None,
        };
        let benefits = aid_benefits(self.journal, household);
        let decision = match invited_by {
            Some(_) => crate::weigh_invitation(dues, &standing, &[], &benefits, self.period),
            None => crate::weigh_staying(dues, &standing, &benefits, self.period),
        }
        .map_err(|_| OrganizerError::InvalidState)?;
        Ok(Some(OrganizerMembershipRow {
            household,
            decision,
            decision_receipt: contract::identity(
                b"babylon.org-membership-decision.v1",
                &(
                    self.config.campaign_id,
                    self.config.controlled_actor_id,
                    household,
                    self.period,
                    decision,
                ),
            )?,
            prompted_by: invited_by.unwrap_or(sitting),
            pay_per_period_micros: facts.pay_per_period_micros,
            brought_micros: brought_within_year(&benefits, self.period)?,
        }))
    }
}

/// Resolve the organization's internal life for the period `resolved` closed.
///
/// `opening` and `opening_journal` are the state and the retained evidence the period opened
/// from; `accepted` is the order accepted for it; `resources` are the period's household time
/// budgets, as the practice resolution read them; `households` holds what the period's closed
/// receipts show of each member and each invited household; `detentions` holds what City PD's
/// detentions put before the period; `public_contacts` names the public-venue record of each
/// contact of the period that the venue publishes, and each member such a record shows is
/// named by it on the roster. A campaign without organization terms is returned
/// unchanged.
///
/// A member City PD holds this period (`Detention::holds`) is assigned no hours: the assignment
/// lapses, so no shortfall is recognized. The meeting answers each detention that began the
/// period before, paying support for those the order names while the organization's money lasts,
/// and a detention that begins this period comes to the next meeting. A member the meeting's
/// support frees is assigned again from this period. The caller withholds from `resources` the
/// household hours of a member held as the period opens, so the period's practice gets none.
///
/// The ties a detained member carried stay cold for `COLD_CONTACT_PERIODS` periods from the
/// detention's start: the book keeps a row for each such member, and the caller withholds that
/// household's hours from the period's practice while the row is quiet. A member freed sooner
/// is assigned work again, since assignment reads the household's free hours, not `resources`.
///
/// The meeting's struggle hours are debited as one household time use of the organizer's body,
/// and the period's time witness names that use exactly once.
///
/// # Errors
///
/// [`OrganizerError::PeriodMismatch`] when `resolved` does not follow `opening` or already holds
/// a meeting; [`OrganizerError::Refused`] with `HouseholdTimeAlreadySpent` when the meeting's
/// hour identity was debited in the period before; [`OrganizerError::InvalidState`] when the
/// book and the receipts disagree; the pair and entry faults of the final validation.
#[allow(
    clippy::too_many_lines,
    reason = "one ordered resolution keeps the meeting, the decisions, the invitations and the acts in causal sequence"
)]
#[allow(
    clippy::too_many_arguments,
    reason = "each witness of the period is supplied explicitly by the tick that owns it"
)]
pub fn resolve_organization_period(
    config: &OrganizerConfig,
    opening: &OrganizerState,
    opening_journal: &OrganizerPeriodJournal,
    accepted: Option<&OrganizerCommitment>,
    resolved: ResolvedOrganizerPeriod,
    resources: &OrganizerPeriodTimeResources,
    households: &[OrganizationHouseholdFacts],
    detentions: &OrganizationDetentions<'_>,
    public_contacts: &[PublicContactRecord],
) -> Result<ResolvedOrganizerPeriod, OrganizerError> {
    let (Some(terms), Some(book)) = (&config.organization, &opening.organization) else {
        return Ok(resolved);
    };
    let ResolvedOrganizerPeriod {
        mut state,
        mut journal,
    } = resolved;
    let period = state.period;
    if opening.period.checked_add(1) != Some(period)
        || journal.period != period
        || journal.meeting.is_some()
    {
        return Err(OrganizerError::PeriodMismatch);
    }
    let organization = config.controlled_actor_id;
    // An accepted order decides the meeting; with none, the period's standing-work receipt is
    // its own decision, as it is for the receipt's own act.
    let decision_digest = match accepted {
        Some(commitment) => commitment.commitment_id,
        None => {
            journal
                .receipts
                .first()
                .ok_or(OrganizerError::InvalidState)?
                .receipt_id
        }
    };
    // Each organizer receipt of the period is an act and its outcome; the meeting follows them.
    let first_ordinal = ordinal_after(0, journal.receipts.len())
        .and_then(|count| count.checked_mul(2).ok_or(OrganizerError::Arithmetic))?;
    let sitting = sitting_event(organization, decision_digest, period, first_ordinal).event_id();

    // 1. The meeting.
    let uses = practice_uses(&journal);
    let (organizer_contributor, free_hours) = organizer_free_hours(config, resources, &uses)?;
    let affordable = free_hours / terms.struggle_hours_per_item;
    let empty = BTreeSet::new();
    let ordered = accepted.map_or(&empty, |commitment| &commitment.command.meeting.struggle);
    let mut struggles = 0_u64;
    let mut choices = BTreeMap::new();
    let mut rows = Vec::with_capacity(book.agenda.len());
    for item in &book.agenda {
        let key = item.key();
        let id = AgendaItemId::of(&key);
        let (choice, basis) = if !ordered.contains(&id) {
            (
                MeetingChoice::LetSlide,
                OrganizerMeetingChoiceBasis::NotOrdered,
            )
        } else if struggles < affordable {
            struggles += 1;
            (
                MeetingChoice::Struggle,
                OrganizerMeetingChoiceBasis::Ordered,
            )
        } else {
            (
                MeetingChoice::LetSlide,
                OrganizerMeetingChoiceBasis::HoursShort,
            )
        };
        choices.insert(key, choice);
        rows.push(OrganizerMeetingChoiceRow {
            item: id,
            key,
            act_event: item.act_event(),
            choice,
            basis,
        });
    }
    let held = crate::hold_meeting(
        &book.roster,
        &book.agenda,
        &choices,
        MeetingTerms {
            struggle_hours_per_item: terms.struggle_hours_per_item,
            split_threshold: terms.split_threshold,
        },
        &book.slide_record,
        &MeetingSitting {
            period,
            first_ordinal: next_ordinal(first_ordinal)?,
            decision_digest,
            available_organizer_hours: free_hours,
        },
    )
    .map_err(|_| OrganizerError::InvalidState)?;
    let no_support = BTreeSet::new();
    let (detention_rows, answered) = answer_detentions(
        &book.detentions,
        accepted.map_or(&no_support, |commitment| {
            &commitment.command.meeting.support
        }),
        detentions.support_funds_micros,
        period,
    )?;
    // A detention the meeting just answered stands as answered; every other one as City PD
    // holds it.
    let mut held_members = BTreeSet::new();
    let mut next_detentions = Vec::new();
    // A member's ties stay quiet for a set time from the detention's start, held or not.
    let mut cold: BTreeMap<_, _> = book.cold.iter().map(|row| (row.member, *row)).collect();
    for row in detentions.in_force {
        if row.organization_id != organization
            || row.participant_id == book.roster.organizer().id.to_bytes()
        {
            return Err(OrganizerError::InvalidState);
        }
        let standing = answered
            .iter()
            .find(|after| {
                after.participant_id == row.participant_id && after.from_period == row.from_period
            })
            .unwrap_or(row);
        if standing
            .holds(period)
            .map_err(|_| OrganizerError::Arithmetic)?
        {
            held_members.insert(row.participant_id);
        }
        if row.from_period == period {
            let id = OrganizationMemberId::from_bytes(row.participant_id);
            // A detained participant who has left the roster gives no hours and carries no tie.
            let member = book.roster.member(id);
            next_detentions.push(DetentionAgendaItem {
                detention: *row,
                meeting_period: period.checked_add(1).ok_or(OrganizerError::Arithmetic)?,
                // Support buys back the hours the member can give in one period, where the
                // force allows it; a federal detention allows none (ADR347 C.7).
                support_micros: if row.force_kind().allows_support() {
                    detentions
                        .support_hourly_micros
                        .checked_mul(i128::from(
                            member.map_or(0, |member| member.available_hours),
                        ))
                        .ok_or(OrganizerError::Arithmetic)?
                } else {
                    0
                },
            });
            if let Some(member) = member {
                cold.insert(
                    id,
                    ColdContacts {
                        member: id,
                        household: member.household,
                        from_period: period,
                    },
                );
            }
        }
    }
    next_detentions.sort_by_key(|item| item.detention.participant_id);
    let next_period = period.checked_add(1).ok_or(OrganizerError::Arithmetic)?;
    let cold: Vec<_> = cold
        .into_values()
        .filter(|row| row.quiet(next_period))
        .collect();
    let time_use = if held.hours_spent > 0 {
        vec![OrganizerTimeUse {
            contributor_id: organizer_contributor,
            actor_id: organization,
            hours: held.hours_spent,
        }]
    } else {
        vec![]
    };

    // 2. The households decide.
    let facts: BTreeMap<_, _> = households.iter().map(|row| (row.household, row)).collect();
    let weighing = Weighing {
        config,
        terms,
        journal: opening_journal,
        facts: &facts,
        period,
    };
    let mut membership = Vec::new();
    for invitation in &book.pending_invitations {
        let id = OrganizationMemberId::derive(organization, invitation.household);
        if book.roster.member(id).is_some() {
            return Err(OrganizerError::InvalidState);
        }
        membership.extend(weighing.row(
            invitation.household,
            Some(invitation.invitation_event),
            sitting,
        )?);
    }
    for member in book.roster.members() {
        if member.role != MemberRole::Organizer {
            membership.extend(weighing.row(member.household, None, sitting)?);
        }
    }
    let changes: Vec<_> = membership.iter().map(change_of).collect();
    let membership_ordinal = ordinal_after(next_ordinal(first_ordinal)?, rows.len())?;
    let (roster, membership_events) = crate::apply_decisions(
        &book.roster,
        &changes,
        period,
        terms.member_hours_cap,
        membership_ordinal,
    )
    .map_err(|_| OrganizerError::InvalidState)?;
    let roster = name_public_contacts(config, &book.roster, roster, &journal, public_contacts)?;

    // 3. The organization invites the households it reached, and those readiness let it reach.
    let mut reached = reached_households(config, &journal)?;
    reach_the_readied(config, &mut state, &journal, &roster, &mut reached)?;
    let invitations: Vec<_> = reached
        .into_iter()
        .filter(|(household, _)| {
            roster
                .member(OrganizationMemberId::derive(organization, *household))
                .is_none()
        })
        .map(|(household, reached_by)| OrganizationInvitation {
            household,
            invited_period: period,
            reached_by,
            invitation_event: sitting,
        })
        .collect();

    // 4. Assigned work and the liberal acts of the period.
    let OrganizerTimeBindingMode::Household { bindings } = &config.time_binding else {
        return Err(OrganizerError::TimeBindingMismatch);
    };
    let mut assigned_work = Vec::new();
    let mut observations = MeetingObservations::default();
    for member in roster.members() {
        if member.role == MemberRole::Organizer || member.joined_period >= period {
            continue;
        }
        // A member City PD holds gives no hours, and their assignment lapses (ADR344 R1).
        if held_members.contains(&member.id.to_bytes()) {
            continue;
        }
        let Some(row) = facts.get(&member.household) else {
            continue;
        };
        let spent = sum_hours(uses.iter().copied().filter(|usage| {
            bindings.iter().any(|binding| {
                binding.contributor_id == usage.contributor_id
                    && binding.principal_id == member.household
            })
        }))?;
        let free = row.contribution_free_hours.saturating_sub(spent);
        let assigned_hours = terms.member_assignment_hours;
        let delivered_hours = assigned_hours.min(free);
        assigned_work.push(OrganizerAssignedWorkRow {
            member: member.id,
            assigned_hours,
            delivered_hours,
        });
        observations.assigned_work.push(AssignedWorkObservation {
            member: member.id,
            commitment: contract::identity(
                b"babylon.org-assignment.v1",
                &(
                    config.campaign_id,
                    organization,
                    member.id,
                    period,
                    assigned_hours,
                ),
            )?,
            assigned_hours,
            delivery: contract::identity(
                b"babylon.org-delivery.v1",
                &(config.campaign_id, member.household, period, free),
            )?,
            delivered_hours,
            delivery_event: sitting,
        });
    }
    let acts = crate::recognize_liberal_acts(&roster, &observations, &BTreeSet::new(), period)
        .map_err(|_| OrganizerError::InvalidState)?;
    let acts_ordinal = ordinal_after(membership_ordinal, membership_events.len())?;
    let agenda = crate::record_liberal_acts(&acts, acts_ordinal)
        .map_err(|_| OrganizerError::InvalidState)?
        .agenda()
        .to_vec();

    journal.meeting = Some(OrganizerMeetingReceipt {
        receipt_id: contract::identity(
            b"babylon.organizer-meeting-receipt.v1",
            &(config.campaign_id, organization, period, decision_digest),
        )?,
        period,
        decision_digest,
        first_ordinal,
        choices: rows,
        hours_spent: held.hours_spent,
        time_use,
        leads: held.leads,
        split_pressures: held.split_pressures,
        membership,
        invitations: invitations.clone(),
        assigned_work,
        acts,
        detentions: detention_rows,
    });
    state.organization = Some(OrganizationBook {
        // Each receipt of the period documents the members it involves.
        roster: naming::name_the_involved(config, &journal, roster)?,
        slide_record: held.slide_record,
        agenda,
        pending_invitations: invitations,
        detentions: next_detentions,
        cold,
    });
    // The practice resolution wrote the period's witness before the meeting spent its hours.
    if let Some(witness) = &mut state.last_period_time_witness {
        if witness.period != period {
            return Err(OrganizerError::PeriodMismatch);
        }
        let charged = contract::charged_time_ids(&journal);
        if opening
            .last_period_time_witness
            .as_ref()
            .is_some_and(|previous| {
                previous
                    .contribution_use_ids
                    .iter()
                    .any(|id| charged.contains(id))
            })
        {
            return Err(OrganizerError::Refused(
                OrganizerRefusal::HouseholdTimeAlreadySpent,
            ));
        }
        witness.contribution_use_ids = charged.into_iter().collect();
    }
    contract::validate_organizer_pair(config, &state)?;
    contract::validate_organizer_period_entries(config, &journal)?;
    Ok(ResolvedOrganizerPeriod { state, journal })
}
