//! One period of the organization's internal life (PER-401): the meeting, the households'
//! membership decisions, the invitations and the liberal acts that become the next agenda.
//!
//! The order inside a period follows PF8 and the Director's ruling of 2026-12-08:
//!
//! 1. The meeting sits and answers every item raised for this period. An item the accepted order
//!    names is struggled over while the organizer household's free hours last, in item-key order;
//!    every other item slides. A shortage of hours never refuses the period.
//! 2. Each household invited last period weighs its invitation, and each member that is not the
//!    organizer weighs staying, from its own pay net of the wage tax and what the organization
//!    brought it within the last year: its aid, its fund's strike pay and the rise of a contract
//!    it won (ADR348 R5).
//! 3. The organization invites the households it reached this period through a completed
//!    contact, a hearing invitation or delivered local aid. Where agitation left readiness at the
//!    workplace's hex, a completed contact reaches further and uses it: the bound households
//!    first, then a few households of each household group at the organization's workplace, one
//!    unit a household, each group's as one slice (ADR348 R3). They decide next period.
//! 4. The member the order names begins a year of work toward cadre, coming out of its crew where it
//!    is in one (ADR503). Each cadre, each learner and each supporter that is a whole group and was a
//!    member before this period is assigned the Designed
//!    hours. The hours its household had free are what it delivered; a shortfall is a liberal act
//!    and an item of the next meeting. The organizer is not assigned: its shortfall is
//!    `InsufficientTime` on its own receipt.
//!
//! 5. Each organizer receipt of the period names the members it involves in public, by its digest, and the
//!    standing call's receipt names those who walked out under it (ADR509).
//!
//! No doctrine tag has a source yet, so only skipped assigned work is recognized.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::ops::Range;

use babylon_kernel::clock::TICKS_PER_YEAR;

use super::cadre::Began;
use super::contract;
use super::members_hours::HoursWeighed;
use super::naming;
use super::OrganizationCareFacts;
use super::OrganizerMemberHours;
use super::{
    ColdContacts, OrganizationBook, OrganizationInvitation, OrganizerAidCashStatus,
    OrganizerAidSupportStatus, OrganizerAssignedWorkRow, OrganizerChoice, OrganizerCommitment,
    OrganizerConfig, OrganizerDetentionAnswerBasis, OrganizerDetentionAnswerRow, OrganizerError,
    OrganizerInquiry, OrganizerInvestigatedWorkplace, OrganizerMeetingChoiceBasis,
    OrganizerMeetingChoiceRow, OrganizerMeetingReceipt, OrganizerMembershipRow, OrganizerOutcome,
    OrganizerPeriodJournal, OrganizerPeriodJournalEntries, OrganizerPeriodTimeResources,
    OrganizerRefusal, OrganizerState, OrganizerStrikeTerms, OrganizerTimeBindingMode,
    OrganizerTimeUse, ResolvedOrganizerPeriod,
};
use super::{
    OrganizationBrought, OrganizationContract, OrganizationOffTheJobFacts,
    OrganizerMemberContactHours, OrganizerMemberContacts, OrganizerOrganizingDemand,
    OrganizerPrisonWork, ORGANIZING_DEMAND_STEPS,
};
use crate::{
    AgendaItemId, AssignedWorkObservation, BenefitKind, CausalEvent, Detention,
    DetentionAgendaItem, DetentionAnswer, EventActor, EventCause, EventCost, EventId, EventKind,
    EventTarget, ForceKind, GridCell, GroupAtWorkplace, HouseholdStanding, LiberalActKind,
    MeetingChoice, MeetingObservations, MeetingSitting, MeetingTerms, MemberRole, MemberSlice,
    MembershipBenefit, MembershipChange, MembershipDecision, OrganizationDues, OrganizationMember,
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
    /// The wages its members accrued this period net of the wage tax to come, in micros; zero
    /// for a household with no pay.
    pub pay_per_period_micros: i128,
    /// The hours its time receipt left free for contribution this period, less the contributions
    /// already debited before the organizer's own practice.
    pub contribution_free_hours: u64,
}

/// One household group with people paid a wage at the organization's workplace and unit, as the
/// period's receipts show it (ADR348 R3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrganizationPoolFacts {
    /// The group's principal identity.
    pub household: [u8; 32],
    /// The workplace (`SiteId` bytes).
    pub site_id: [u8; 32],
    /// Its unit of hours (`UnitId` bytes).
    pub unit_id: [u8; 32],
    /// The group's workers there as the next period opens.
    pub workers: u64,
    /// The hours a period one of them has on the rolls there.
    pub hours_per_worker: u64,
}

/// What the period's receipts show of one slice: a member, or one the organization invited last
/// period (ADR348 R5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrganizationSliceFacts {
    /// The slice's member identity, or the one its invitation would give it.
    pub member: OrganizationMemberId,
    /// The slice's share of its group's pay of the period at the workplace, net of the wage tax
    /// to come, in micros; zero where its people were out.
    pub pay_per_period_micros: i128,
    /// For an invited slice, what membership would bring it: the strike pay the organization's
    /// fund would pay it for the next period out while the call stands, where it would stop.
    pub offered: Option<MembershipBenefit>,
    /// For an invited slice or a member slice, the rise an hour above its rate that a call
    /// standing at its workplace asks, in micros; none where no call stands there (ADR348 R10).
    pub asked_rise_micros_per_hour: Option<i128>,
    /// One step of pay an hour on its rate at its workplace, in micros: what an organizing demand
    /// standing there asks for each step (ADR363 R1). None where its people there are paid no
    /// wage.
    pub demand_step_micros_per_hour: Option<i128>,
    /// For a member slice, its households' part of the hours its group's time receipt left free
    /// for contribution this period: the most it can give to contacts (ADR363 R2). A cadre who works for the
    /// organization full time has the job's hours besides, as far as its group had them free (ADR505).
    pub contact_free_hours: u64,
    /// For a cadre off the job in the period, its hours there and the keep it was paid (ADR505); none for anyone else,
    /// and for one whose group has nobody on the rolls there.
    pub off_the_job: Option<OrganizationOffTheJobFacts>,
}

/// What the period's receipts show of the organization's workplace and of what its fund paid
/// (ADR348). A campaign without slices passes [`OrganizationWorkplace::none`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrganizationWorkplace<'a> {
    /// The household groups paid a wage at the workplace and unit, in principal order. A
    /// campaign that does not weigh the pay fight or take dues has none, and invites no slice.
    pub pools: &'a [OrganizationPoolFacts],
    /// Each member slice's and each invited slice's facts, in member order.
    pub slices: &'a [OrganizationSliceFacts],
    /// What the fund paid each member as strike pay at the period's opening, in member order.
    pub strike_pay: &'a [OrganizationBrought],
    /// The members whose hours the period's receipts show withheld where the call stood as it opened.
    pub walked_out: &'a [OrganizationMemberId],
    /// The care of each household group of the organization's county, in principal order. None where its members have
    /// no care program.
    pub care: &'a [OrganizationCareFacts],
}

impl OrganizationWorkplace<'_> {
    /// A period with no workplace facts: nothing is invited in slices and nothing is paid.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            pools: &[],
            slices: &[],
            strike_pay: &[],
            walked_out: &[],
            care: &[],
        }
    }
}

/// What the forces' detentions put before one period of the organization (ADR344 R1 and R2,
/// ADR347 C.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrganizationDetentions<'a> {
    /// Every detention of one of the organization's members that City PD's register shows for
    /// this period, by any force, those that begin in it included.
    pub in_force: &'a [Detention],
    /// The members held in this period since a street fight took them. No force decided their detention, so the
    /// meeting answers none and pays no support for them; they give no hours, teach nobody and learn nothing (ADR503).
    pub taken_in_fights: &'a [Detention],
    /// The Designed price of support for a detention City PD begins this period, in micros for
    /// each hour a period the detained member can give the organization: City PD's own terms.
    pub support_hourly_micros: i128,
    /// The same price in the state force's own terms, for a detention it begins this period
    /// (ADR347 C.7); None where the campaign carries no state force that detains.
    pub state_support_hourly_micros: Option<i128>,
    /// The money the organization's account can pay this period, in micros: the same figure the
    /// period's practice was given (`OrganizerMaterialSupport::funds_micros`). Support pays from
    /// what the period's doctrine declaration left of it.
    pub support_funds_micros: i128,
}

impl OrganizationDetentions<'_> {
    /// A period City PD detains no one in.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            in_force: &[],
            taken_in_fights: &[],
            support_hourly_micros: 0,
            state_support_hourly_micros: None,
            support_funds_micros: 0,
        }
    }

    /// The price of support for each hour a period a member `force` detains can give, from
    /// that force's own terms (ADR347 C.7); None for a force that allows no support.
    ///
    /// # Errors
    ///
    /// Returns [`OrganizerError::InvalidState`] for a force that allows support in a campaign
    /// that carries no terms of its own for it, so no force's detention is priced from
    /// another's terms.
    fn support_hourly_of(&self, force: ForceKind) -> Result<Option<i128>, OrganizerError> {
        if !force.allows_support() {
            return Ok(None);
        }
        let own = match force {
            ForceKind::CityPd => Some(self.support_hourly_micros),
            ForceKind::StatePolice => self.state_support_hourly_micros,
            ForceKind::Federal => None,
        };
        own.map(Some).ok_or(OrganizerError::InvalidState)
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

/// The hours a period whose price buys back a detained member: a whole household's own
/// available hours, and for a slice each of its households' hours (the Director's ruling of
/// 2026-12-16). A slice gives the organization no practice hours of its own (ADR348 R7), so each
/// of its households is priced at the hours a household that joins whole gives, `hours_cap`, the
/// same rule a whole member's bail uses. A participant who has left the roster gives no hours.
fn bail_hours(member: Option<&OrganizationMember>, hours_cap: u64) -> Result<u64, OrganizerError> {
    match member {
        None => Ok(0),
        Some(member) => match member.slice {
            None => Ok(member.available_hours),
            Some(slice) => slice
                .households
                .checked_mul(hours_cap)
                .ok_or(OrganizerError::Arithmetic),
        },
    }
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
        target: Some(EventTarget::Actor(EventActor::Organization(organization))),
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
        slice: row.slice,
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
            crate::SettledItem {
                member: row.key.member,
                act_event: row.act_event,
                choice: row.choice,
                hours,
            },
            receipt.decision_digest,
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
    contact: Option<[u8; 32]>,
    roster: &OrganizationRoster,
    reached: &mut BTreeMap<[u8; 32], [u8; 32]>,
) -> Result<(), OrganizerError> {
    let OrganizerTimeBindingMode::Household { bindings } = &config.time_binding else {
        return Err(OrganizerError::TimeBindingMismatch);
    };
    let Some(contact) = contact else {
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
        reached.insert(household, contact);
    }
    Ok(())
}

/// The workplaces the organization has investigated after `period`'s receipts (ADR360 R7): the
/// opening's, with the workplace of each question about a county workplace the period answered,
/// at this period, in site and unit order.
fn investigated(
    opening: &[OrganizerInvestigatedWorkplace],
    entries: &OrganizerPeriodJournalEntries,
) -> Result<Vec<OrganizerInvestigatedWorkplace>, OrganizerError> {
    let mut rows: BTreeMap<([u8; 32], [u8; 32]), OrganizerInvestigatedWorkplace> = opening
        .iter()
        .map(|row| ((row.workplace.site_id, row.workplace.unit_id), *row))
        .collect();
    for receipt in &entries.receipts {
        if let (
            OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(workplace)),
            OrganizerOutcome::WorkplaceInvestigated,
        ) = (receipt.choice, receipt.outcome)
        {
            if receipt.period != entries.period {
                return Err(OrganizerError::PeriodMismatch);
            }
            rows.insert(
                (workplace.site_id, workplace.unit_id),
                OrganizerInvestigatedWorkplace {
                    workplace,
                    period: entries.period,
                },
            );
        }
    }
    Ok(rows.into_values().collect())
}

/// A completed contact of the period, and the workplace its reach goes on to (ADR348 R3, ADR360
/// R3).
#[derive(Clone, Copy)]
struct ContactReach {
    /// The receipt a reached household is reached by.
    receipt: [u8; 32],
    /// The workplace whose household groups readiness reaches; none for a workplace contact in a
    /// campaign that offers no call.
    workplace: Option<OrganizerStrikeTerms>,
    /// Whether readiness reaches the bound households first: only after the workplace contact.
    bound: bool,
}

/// The first completed contact of the period: the workplace contact, whose reach goes on to the
/// organization's own workplace after the bound households, or a contact made at another
/// workplace of the county, whose reach goes on to that workplace alone. A workplace contact in a
/// campaign without strike terms reaches the bound households only.
fn completed_contact(
    config: &OrganizerConfig,
    entries: &OrganizerPeriodJournalEntries,
) -> Option<ContactReach> {
    entries
        .receipts
        .iter()
        .find_map(|receipt| match (receipt.choice, receipt.outcome) {
            (OrganizerChoice::Reinforce, OrganizerOutcome::ContactCompleted) => {
                Some(ContactReach {
                    receipt: receipt.receipt_id,
                    workplace: config.strike,
                    bound: true,
                })
            }
            (OrganizerChoice::OrganizeAt { workplace }, OrganizerOutcome::WorkplaceContactMade) => {
                Some(ContactReach {
                    receipt: receipt.receipt_id,
                    workplace: Some(workplace),
                    bound: false,
                })
            }
            _ => None,
        })
}

/// The organizing demands that stand after `period` (ADR363 R1): the opening's, with a demand at
/// the workplace of each contact the period made at a workplace the organization had investigated
/// before it, from this period; less a demand at the workplace where a call stands after the
/// period's practice, whose own ask takes its place (ADR348 R10), and less each whose last contact
/// is a year old. In site and unit order.
fn demands_after(
    book: &OrganizationBook,
    entries: &OrganizerPeriodJournalEntries,
    called: &[OrganizerStrikeTerms],
    period: u64,
) -> Vec<OrganizerOrganizingDemand> {
    let mut rows: BTreeMap<([u8; 32], [u8; 32]), OrganizerOrganizingDemand> = book
        .organizing_demands
        .iter()
        .map(|row| ((row.workplace.site_id, row.workplace.unit_id), *row))
        .collect();
    for receipt in &entries.receipts {
        if let (OrganizerChoice::OrganizeAt { workplace }, OrganizerOutcome::WorkplaceContactMade) =
            (receipt.choice, receipt.outcome)
        {
            if book
                .investigated_workplaces
                .iter()
                .any(|known| known.workplace == workplace)
            {
                rows.insert(
                    (workplace.site_id, workplace.unit_id),
                    OrganizerOrganizingDemand { workplace, period },
                );
            }
        }
    }
    rows.into_values()
        .filter(|row| !called.contains(&row.workplace) && row.stands_after(period))
        .collect()
}

/// A workplace and its unit of hours, as bytes.
type Place = ([u8; 32], [u8; 32]);

/// Each group paid a wage at a workplace, with its workers there who are not members.
type FreeGroups<'a> = Vec<(&'a OrganizationPoolFacts, u64)>;

/// The hours or homes of members that a rule of their own sets.
type HoursByMember = BTreeMap<OrganizationMemberId, u64>;

/// The hours each household of a crew took on as it weighed them at the meeting whose rows are `membership`.
fn taken_on(organization: u64, membership: &[OrganizerMembershipRow]) -> HoursByMember {
    membership
        .iter()
        .map(|row| {
            let id = OrganizationMemberId::of(organization, row.household, row.slice.as_ref());
            (id, row.hours_given)
        })
        .collect()
}

/// The contact hours the member slices offer at each workplace, in member order.
type ContactOffers = BTreeMap<Place, Vec<ContactOffer>>;

/// The hours one member slice can give to contacts at its workplace this period (ADR363 R2).
#[derive(Clone, Copy)]
struct ContactOffer {
    member: OrganizationMemberId,
    household: [u8; 32],
    hours: u64,
}

/// The contact hours the member slices offer at each workplace, in workplace and member order
/// (ADR363 R2): each slice that joined before `period` and that City PD does not hold offers the
/// hours that stand (R261231) for each of its households, or once the members are sent to a program those the crew took on (ADR441),
/// and no more than the hours its households have free. A cadre who works for the organization full time offers there
/// what is left of the hours in `full_time` after its assigned ones (ADR505).
/// A campaign whose terms write no contact hours, or that offers no call or takes no dues (the
/// campaigns ADR348 R4 invites no slice in), offers none.
fn contact_offers(
    config: &OrganizerConfig,
    state: &OrganizerState,
    roster: &OrganizationRoster,
    facts: &[OrganizationSliceFacts],
    held: &BTreeSet<[u8; 32]>,
    (full_time, taken_on): (&HoursByMember, &HoursByMember),
    period: u64,
) -> Result<ContactOffers, OrganizerError> {
    let mut offers = ContactOffers::new();
    let Some(terms) = &config.organization else {
        return Ok(offers);
    };
    if terms.member_contact_hours == 0 || config.strike.is_none() || config.dues.is_none() {
        return Ok(offers);
    }
    let hours = super::members_hours::weighed(config, state);
    let to = super::campaign::members_go(config, state);
    let program = super::members_hours::program_hours(terms, to);
    for member in roster.members() {
        let Some(slice) = member.slice else {
            continue;
        };
        if member.joined_period >= period || held.contains(&member.id.to_bytes()) {
            continue;
        }
        let free = facts
            .iter()
            .find(|row| row.member == member.id)
            .map_or(0, |row| row.contact_free_hours);
        let hours = if let Some(given) = full_time.get(&member.id) {
            given
                .min(&free)
                .saturating_sub(terms.member_assignment_hours)
        } else if member.is_assigned() {
            // Other cadre and learners give their hours to the organization's own work (ADR503).
            continue;
        } else {
            let household_gives = match (hours, program) {
                // A crew gives a program what it took on when it weighed it.
                (HoursWeighed::TakenOn(_), _) => taken_on.get(&member.id).copied().unwrap_or(0),
                (HoursWeighed::None, Some(hours)) => hours,
                _ => super::members_hours::gives(terms, state),
            };
            slice
                .households
                .checked_mul(household_gives)
                .ok_or(OrganizerError::Arithmetic)?
                .min(free)
        };
        if hours > 0 {
            offers
                .entry((slice.site_id, slice.unit_id))
                .or_default()
                .push(ContactOffer {
                    member: member.id,
                    household: member.household,
                    hours,
                });
        }
    }
    Ok(offers)
}

/// `offers` once the members are sent to a strike: those of a workplace where it doesn't stand are made where they
/// were sent, in member order (ADR506 R7). With no such order they stay as they are.
fn offers_at_the_strike(
    config: &OrganizerConfig,
    state: &OrganizerState,
    mut offers: ContactOffers,
) -> ContactOffers {
    let OrganizerMemberHours::Strike(to) = super::campaign::members_go(config, state) else {
        return offers;
    };
    let struck: BTreeSet<Place> = super::strike_stands_at(config, state)
        .into_iter()
        .map(|at| (at.site_id, at.unit_id))
        .collect();
    let elsewhere: Vec<Place> = offers
        .keys()
        .filter(|place| !struck.contains(*place))
        .copied()
        .collect();
    let sent: Vec<ContactOffer> = elsewhere
        .iter()
        .filter_map(|place| offers.remove(place))
        .flatten()
        .collect();
    if !sent.is_empty() {
        let there = offers.entry((to.site_id, to.unit_id)).or_default();
        there.extend(sent);
        there.sort_by_key(|offer| offer.member);
    }
    offers
}

/// The receipt identity of the contacts the member slices at one workplace made in `period`.
fn member_contacts_receipt(
    config: &OrganizerConfig,
    period: u64,
    site_id: [u8; 32],
    unit_id: [u8; 32],
) -> Result<[u8; 32], OrganizerError> {
    contract::identity(
        b"babylon.org-member-contacts.v1",
        &(
            config.campaign_id,
            config.controlled_actor_id,
            period,
            site_id,
            unit_id,
        ),
    )
}

/// The receipt identity of the hours that the member slices at one workplace gave at doors in `period`, once they had
/// talked with everyone where they work.
fn left_over_receipt(
    config: &OrganizerConfig,
    period: u64,
    place: Place,
) -> Result<[u8; 32], OrganizerError> {
    contract::identity(
        b"babylon.org-member-doors.v1",
        &(
            config.campaign_id,
            config.controlled_actor_id,
            period,
            place.0,
            place.1,
        ),
    )
}

/// Everything the period's reach into the workplaces reads.
struct WorkplaceReach<'a> {
    config: &'a OrganizerConfig,
    /// The period's completed contact, whose readiness reaches its workplace.
    contact: Option<ContactReach>,
    roster: &'a OrganizationRoster,
    /// The households the period invites whole.
    whole: &'a BTreeMap<[u8; 32], [u8; 32]>,
    pools: &'a [OrganizationPoolFacts],
    /// The contact hours the member slices offer at each workplace.
    offers: &'a ContactOffers,
    /// The hours of members' contact that reach one household.
    contact_cost_hours: u64,
    /// Where the members' hours go, but for those the order sends to a prison: at doors and on common land they
    /// invite nobody.
    members_go: OrganizerMemberHours,
    /// The prison the members' hours go to instead, where the order sends them to one (ADR452).
    at_prison: Option<OrganizerPrisonWork>,
    /// Whether the hours that members have left at work go to doors.
    left_over_to_doors: bool,
    sitting: EventId,
}

/// The households a period's reach invites at their workplaces, the members' contacts, and the hours the members had
/// left at work.
type Reached = (
    Vec<OrganizationInvitation>,
    Vec<OrganizerMemberContacts>,
    u64,
);

/// The period's reach into the workplaces (ADR348 R3, ADR360 R3, ADR363 R2): at each workplace,
/// the households of each group paid a wage there that are not yet members.
///
/// At the workplace of the period's completed contact, the readiness left after the bound
/// households reaches one household a unit, while the stock lasts. At each workplace where member
/// slices offer contact hours, each `contact_cost_hours` of them reaches one household more, while
/// households are left to reach; only the hours of whole contacts are taken, in member order. The
/// households reached at a workplace are given to its groups by cumulative floors over their
/// workers who are not members, in principal order, and each group that gets any is invited as
/// one slice. A group that is a member whole, or that the period invites whole, gets none.
///
/// `pools` holds one row a group at a workplace, in workplace and principal order.
fn reach_the_workplaces(
    reach: &WorkplaceReach<'_>,
    state: &mut OrganizerState,
) -> Result<Reached, OrganizerError> {
    let WorkplaceReach { config, pools, .. } = *reach;
    if pools.windows(2).any(|pair| {
        (pair[0].site_id, pair[0].unit_id, pair[0].household)
            >= (pair[1].site_id, pair[1].unit_id, pair[1].household)
    }) {
        return Err(OrganizerError::InvalidState);
    }
    let shares = reach.roster.shares().ok_or(OrganizerError::Arithmetic)?;
    let contact = reach.contact.and_then(|contact| {
        contact
            .workplace
            .map(|terms| ((terms.site_id, terms.unit_id), contact.receipt))
    });
    let mut places: BTreeSet<Place> = reach.offers.keys().copied().collect();
    places.extend(contact.map(|(place, _)| place));
    let mut invited = Vec::new();
    let mut made = Vec::new();
    let mut left_over = 0_u64;
    for place in places {
        let (groups, free_total) = free_at(reach, &shares, place)?;
        // The organizer's contact: one unit of readiness a household.
        let by_contact = contact
            .filter(|(at, _)| *at == place)
            .map(|(_, receipt)| receipt);
        let mut spent: u64 = 0;
        if by_contact.is_some() {
            while spent < free_total && super::agitation::spend_workplace_unit(config, state)? {
                spent += 1;
            }
        }
        let receipt = member_contacts_receipt(config, state.period, place.0, place.1)?;
        let members_go = reach.members_go;
        // At doors the members' hours reach households of the home district, not of their
        // workplace, and common land, a care program and a prison have room for them all: no workplace's count limits them and
        // they invite nobody there. Where members of other workplaces give their hours to the strike, they all talk
        // with everyone who works there, joined or not, and first with those who haven't (ADR506).
        let left_to_reach = match members_go {
            _ if reach.at_prison.is_some() => u64::MAX,
            OrganizerMemberHours::Doors
            | OrganizerMemberHours::CommonLand
            | OrganizerMemberHours::Care => u64::MAX,
            OrganizerMemberHours::Strike(to) if (to.site_id, to.unit_id) == place => {
                workers_at(pools, place)? - spent
            }
            OrganizerMemberHours::Strike(_) | OrganizerMemberHours::Workplaces => {
                free_total - spent
            }
        };
        let contacts = members_contacts_at(reach, place, receipt, left_to_reach)?;
        let reached = spent
            + contacts
                .as_ref()
                .filter(|contacts| contacts.at_work())
                .map_or(0, |contacts| {
                    contacts.households_reached.min(free_total - spent)
                });
        let (left, doors) = left_over_at(reach, state.period, place, contacts.as_ref())?;
        left_over = left_over
            .checked_add(left)
            .ok_or(OrganizerError::Arithmetic)?;
        made.extend(contacts);
        made.extend(doors);
        if reached == 0 {
            continue;
        }
        let free: Vec<u64> = groups.iter().map(|(_, free)| *free).collect();
        let split =
            babylon_kernel::shares::cumulative_floor_shares(u128::from(reached), &free, free_total)
                .ok_or(OrganizerError::Arithmetic)?;
        for ((pool, _), households) in groups.iter().zip(split.parts) {
            let households = u64::try_from(households).map_err(|_| OrganizerError::Arithmetic)?;
            if households == 0 {
                continue;
            }
            invited.push(OrganizationInvitation {
                household: pool.household,
                invited_period: state.period,
                // The organizer's contact where it reached anyone there, else the members'.
                reached_by: by_contact.filter(|_| spent > 0).unwrap_or(receipt),
                invitation_event: reach.sitting,
                care: None,
                slice: Some(MemberSlice {
                    site_id: pool.site_id,
                    unit_id: pool.unit_id,
                    households,
                    invited_period: state.period,
                    apart: None,
                }),
            });
        }
    }
    Ok((invited, made, left_over))
}

/// Everyone paid a wage at `place`, a member or not.
fn workers_at(pools: &[OrganizationPoolFacts], place: Place) -> Result<u64, OrganizerError> {
    pools
        .iter()
        .filter(|pool| (pool.site_id, pool.unit_id) == place)
        .try_fold(0_u64, |sum, pool| sum.checked_add(pool.workers))
        .ok_or(OrganizerError::Arithmetic)
}

/// Each group paid a wage at `place` with its workers who are not members there, and their sum. A
/// group that is a member whole, or that the period invites whole, has none to reach.
fn free_at<'a>(
    reach: &WorkplaceReach<'a>,
    shares: &BTreeMap<GroupAtWorkplace, u64>,
    place: Place,
) -> Result<(FreeGroups<'a>, u64), OrganizerError> {
    let organization = reach.config.controlled_actor_id;
    let mut groups = Vec::new();
    let mut free_total: u64 = 0;
    for pool in reach
        .pools
        .iter()
        .filter(|pool| (pool.site_id, pool.unit_id) == place)
    {
        let member_whole = reach
            .roster
            .member(OrganizationMemberId::derive(organization, pool.household))
            .is_some();
        let members = shares
            .get(&(pool.household, pool.site_id, pool.unit_id))
            .copied()
            .unwrap_or(0);
        let free = if member_whole || reach.whole.contains_key(&pool.household) {
            0
        } else {
            pool.workers.saturating_sub(members)
        };
        free_total = free_total
            .checked_add(free)
            .ok_or(OrganizerError::Arithmetic)?;
        groups.push((pool, free));
    }
    Ok((groups, free_total))
}

/// The contacts the member slices at `place` make (ADR363 R2): the hours they offer reach one
/// household for each `contact_cost_hours`, and no more than the `left_to_reach` there; the hours
/// of each whole contact are taken, in member order. None where they reach nobody.
fn members_contacts_at(
    reach: &WorkplaceReach<'_>,
    place: Place,
    receipt_id: [u8; 32],
    left_to_reach: u64,
) -> Result<Option<OrganizerMemberContacts>, OrganizerError> {
    let offers = reach.offers.get(&place).map_or(&[][..], Vec::as_slice);
    let made = contacts_of(
        offers,
        reach.contact_cost_hours,
        place,
        receipt_id,
        left_to_reach,
    )?;
    let goes = reach.members_go;
    let to = |there| reach.at_prison.is_none() && goes == there;
    Ok(made.map(|made| OrganizerMemberContacts {
        at_doors: to(OrganizerMemberHours::Doors),
        at_prison: reach.at_prison,
        on_common_land: to(OrganizerMemberHours::CommonLand),
        giving_care: to(OrganizerMemberHours::Care),
        ..made
    }))
}

/// What `offers` come to in contacts of `cost` hours each, `left_to_reach` at most: the hours of whole contacts, in
/// member order. None where they reach nobody.
fn contacts_of(
    offers: &[ContactOffer],
    cost: u64,
    place: Place,
    receipt_id: [u8; 32],
    left_to_reach: u64,
) -> Result<Option<OrganizerMemberContacts>, OrganizerError> {
    let offered = offers.iter().try_fold(0_u64, |sum, row| {
        sum.checked_add(row.hours).ok_or(OrganizerError::Arithmetic)
    })?;
    let contacts = offered.checked_div(cost).unwrap_or(0).min(left_to_reach);
    if contacts == 0 {
        return Ok(None);
    }
    let mut left = contacts
        .checked_mul(cost)
        .ok_or(OrganizerError::Arithmetic)?;
    let mut hours = Vec::new();
    for offer in offers {
        let given = offer.hours.min(left);
        if given > 0 {
            hours.push(OrganizerMemberContactHours {
                member: offer.member,
                household: offer.household,
                hours: given,
            });
            left -= given;
        }
    }
    Ok(Some(OrganizerMemberContacts {
        workplace: OrganizerStrikeTerms {
            site_id: place.0,
            unit_id: place.1,
        },
        receipt_id,
        hours,
        households_reached: contacts,
        at_doors: false,
        at_prison: None,
        on_common_land: false,
        standing: false,
        giving_care: false,
    }))
}

/// The hours that the members at `place` still have once they talked with everyone they could there, and what those come
/// to at doors in the home district where the organization sends them there. None are left where the members are sent
/// anywhere else, and none in a campaign that sets no hours.
fn left_over_at(
    reach: &WorkplaceReach<'_>,
    period: u64,
    place: Place,
    talked: Option<&OrganizerMemberContacts>,
) -> Result<(u64, Option<OrganizerMemberContacts>), OrganizerError> {
    let sets_hours = reach
        .config
        .organization
        .as_ref()
        .is_some_and(|terms| terms.member_hours_most > 0);
    let talks = matches!(
        reach.members_go,
        OrganizerMemberHours::Workplaces | OrganizerMemberHours::Strike(_)
    );
    if !sets_hours || !talks || reach.at_prison.is_some() {
        return Ok((0, None));
    }
    let given: BTreeMap<_, _> = talked
        .into_iter()
        .flat_map(|made| &made.hours)
        .map(|row| (row.member, row.hours))
        .collect();
    let left: Vec<_> = reach
        .offers
        .get(&place)
        .into_iter()
        .flatten()
        .map(|offer| ContactOffer {
            hours: offer.hours - given.get(&offer.member).copied().unwrap_or(0),
            ..*offer
        })
        .collect();
    let hours = left.iter().try_fold(0_u64, |sum, row| {
        sum.checked_add(row.hours).ok_or(OrganizerError::Arithmetic)
    })?;
    if !reach.left_over_to_doors {
        return Ok((hours, None));
    }
    let receipt = left_over_receipt(reach.config, period, place)?;
    let made = contacts_of(&left, reach.contact_cost_hours, place, receipt, u64::MAX)?;
    let at_doors = made.map(|made| OrganizerMemberContacts {
        at_doors: true,
        ..made
    });
    Ok((hours, at_doors))
}

/// Where the organization stands at doors this period (ADR431) or its members take people in (ADR432), the hours
/// the member slices offer go there and none to their workplaces: each workplace's givers in one row, and the hours of them all on the act.
fn stand_at_doors(
    config: &OrganizerConfig,
    state: &mut OrganizerState,
    offers: ContactOffers,
) -> Result<(ContactOffers, Vec<OrganizerMemberContacts>), OrganizerError> {
    let period = state.period;
    let Some(act) = state
        .tenant_act
        .as_mut()
        .filter(|act| act.kind.takes_members())
    else {
        return Ok((offers, Vec::new()));
    };
    let mut rows = Vec::with_capacity(offers.len());
    for ((site_id, unit_id), offers) in offers {
        for offer in &offers {
            act.hours = act
                .hours
                .checked_add(offer.hours)
                .ok_or(OrganizerError::Arithmetic)?;
        }
        rows.push(OrganizerMemberContacts {
            workplace: OrganizerStrikeTerms { site_id, unit_id },
            receipt_id: member_contacts_receipt(config, period, site_id, unit_id)?,
            hours: offers
                .into_iter()
                .map(|offer| OrganizerMemberContactHours {
                    member: offer.member,
                    household: offer.household,
                    hours: offer.hours,
                })
                .collect(),
            households_reached: 0,
            at_doors: false,
            at_prison: None,
            on_common_land: false,
            standing: true,
            giving_care: false,
        });
    }
    Ok((ContactOffers::new(), rows))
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

/// What `offered` pays within the year that `period` begins, as PF8 counts it.
fn offered_within_year(offered: &[MembershipBenefit], period: u64) -> Result<i128, OrganizerError> {
    let end = period
        .checked_add(TICKS_PER_YEAR)
        .ok_or(OrganizerError::Arithmetic)?;
    offered
        .iter()
        .filter(|benefit| (period..end).contains(&benefit.period))
        .try_fold(0_i128, |sum, benefit| {
            sum.checked_add(benefit.money_micros)
                .ok_or(OrganizerError::Arithmetic)
        })
}

/// A rise of pay an hour at one workplace, counted as a benefit of one kind in each of some
/// periods: a won contract's over the periods it held, or a standing call's ask over the coming
/// year (ADR348 R5, R10).
struct Rise {
    site_id: [u8; 32],
    unit_id: [u8; 32],
    micros_per_hour: i128,
    periods: Range<u64>,
    kind: BenefitKind,
}

/// Everything one period's membership weighing reads.
struct Weighing<'a> {
    config: &'a OrganizerConfig,
    journal: &'a OrganizerPeriodJournal,
    /// The book the period opened with: what the fund paid each member, and the won contracts.
    book: &'a super::OrganizationBook,
    facts: &'a BTreeMap<[u8; 32], &'a OrganizationHouseholdFacts>,
    workplace: &'a OrganizationWorkplace<'a>,
    /// The workplaces where an organizing demand counts in this period's weighing (ADR363 R1):
    /// where one stood as the period opened and no call stands after the period's practice.
    demands: &'a [OrganizerStrikeTerms],
    dues: OrganizationDues,
    /// The hours a period each household of a crew weighs with its dues.
    hours: HoursWeighed,
    /// The homes of each slice that joined where it lives which went short with no program coming (ADR190).
    let_down: &'a HoursByMember,
    period: u64,
}

impl Weighing<'_> {
    /// The hours a period `household`'s decider has on the rolls at `site` and `unit`: a slice's
    /// households, one worker each; a whole group's workers there. None where no group there
    /// shows it.
    fn hours_at(
        &self,
        household: [u8; 32],
        slice: Option<&MemberSlice>,
        site: [u8; 32],
        unit: [u8; 32],
    ) -> Result<u64, OrganizerError> {
        let Some(pool) =
            self.workplace.pools.iter().find(|pool| {
                (pool.household, pool.site_id, pool.unit_id) == (household, site, unit)
            })
        else {
            return Ok(0);
        };
        let workers = match slice {
            Some(slice) if (slice.site_id, slice.unit_id) == (site, unit) => slice.households,
            Some(_) => return Ok(0),
            None => pool.workers,
        };
        workers
            .checked_mul(pool.hours_per_worker)
            .ok_or(OrganizerError::Arithmetic)
    }

    /// What one hour from each household of the crew comes to at its own pay after tax, `pay` of a period. None for a
    /// decider that gives no such hours: a group whole, and someone who learns to be cadre and gives the hours of that.
    /// None either where nobody weighs them.
    fn hour_of(
        &self,
        household: [u8; 32],
        slice: Option<&MemberSlice>,
        pay: i128,
    ) -> Result<Option<i128>, OrganizerError> {
        let member = OrganizationMemberId::of(self.config.controlled_actor_id, household, slice);
        let Some(slice) = slice.filter(|_| {
            self.hours != HoursWeighed::None
                && !self
                    .book
                    .roster
                    .member(member)
                    .is_some_and(OrganizationMember::is_assigned)
        }) else {
            return Ok(None);
        };
        let hours = self.hours_at(household, Some(slice), slice.site_id, slice.unit_id)?;
        // The crew's hours of work over its households are one worker's.
        let one_worker = hours.checked_div(slice.households).unwrap_or(0);
        Ok(Some(pay.checked_div(one_worker.into()).unwrap_or(0)))
    }

    /// The hours a period each household of a crew gives: those everybody is asked for, or as many of a program's as it
    /// still comes out ahead with. `gets` is what the organization brings it in a year, and `hour` what an hour from each
    /// of its households costs it in a period.
    fn hours_from(
        &self,
        standing: &HouseholdStanding,
        gets: i128,
        hour: i128,
    ) -> Result<u64, OrganizerError> {
        let most = match self.hours {
            HoursWeighed::None => return Ok(0),
            HoursWeighed::Asked(hours) => return Ok(hours),
            HoursWeighed::TakenOn(most) => most,
        };
        let dues = self
            .dues
            .year_owed_by(standing)
            .map_err(|_| OrganizerError::Arithmetic)?;
        let left = gets.checked_sub(dues).ok_or(OrganizerError::Arithmetic)?;
        let hour_a_year = hour
            .checked_mul(TICKS_PER_YEAR.into())
            .ok_or(OrganizerError::Arithmetic)?;
        Ok(super::members_hours::paid_for(left, hour_a_year, most))
    }

    /// `rise` on the decider's own hours at its workplace, one benefit for each of its periods,
    /// each named by the receipt `receipt` gives its period: the one valuation a won contract's
    /// rise and a standing call's ask share (ADR348 R5, R10). None where the decider has no hours
    /// there or the rise is nothing.
    fn rise_benefits(
        &self,
        household: [u8; 32],
        slice: Option<&MemberSlice>,
        rise: Rise,
        receipt: impl Fn(u64) -> Result<[u8; 32], OrganizerError>,
    ) -> Result<Vec<MembershipBenefit>, OrganizerError> {
        let hours = self.hours_at(household, slice, rise.site_id, rise.unit_id)?;
        if hours == 0 || rise.micros_per_hour <= 0 {
            return Ok(Vec::new());
        }
        let money = rise
            .micros_per_hour
            .checked_mul(i128::from(hours))
            .ok_or(OrganizerError::Arithmetic)?;
        rise.periods
            .map(|period| {
                Ok(MembershipBenefit {
                    source_receipt: receipt(period)?,
                    period,
                    kind: rise.kind,
                    money_micros: money,
                })
            })
            .collect()
    }

    /// The rise of each contract the organization won, on the decider's own hours, one benefit
    /// for each period of `within` the contract covers (ADR348 R5): of the last year, what it
    /// brought; of the coming one, what it is signed to bring. A contract that has ended counts
    /// no period past its last.
    fn contract_rises(
        &self,
        member: OrganizationMemberId,
        household: [u8; 32],
        slice: Option<&MemberSlice>,
        within: Range<u64>,
    ) -> Result<Vec<MembershipBenefit>, OrganizerError> {
        let mut rises = Vec::new();
        for contract in &self.book.contracts {
            let first = contract.from_period.max(within.start);
            let end = contract
                .last_period
                .checked_add(1)
                .ok_or(OrganizerError::Arithmetic)?
                .min(within.end);
            rises.extend(self.rise_benefits(
                household,
                slice,
                Rise {
                    site_id: contract.site_id,
                    unit_id: contract.unit_id,
                    micros_per_hour: contract.rise_micros_per_hour,
                    periods: first..end,
                    kind: BenefitKind::ContractRise,
                },
                |held| contract_rise_receipt(self.config, member, contract, held),
            )?);
        }
        Ok(rises)
    }

    /// The rise a call standing at a slice's workplace asks, `rise` micros an hour, on the
    /// slice's own hours, one benefit for each period of the coming year: what membership would
    /// bring it while the fight is live (ADR348 R10, the Director's ruling of 2026-12-13), to an
    /// invited slice weighing whether to join and to a member slice weighing whether to stay. It
    /// is valued as a won contract's rise is, over the year its dues are counted over.
    fn asked_rises(
        &self,
        member: OrganizationMemberId,
        household: [u8; 32],
        slice: &MemberSlice,
        rise: i128,
    ) -> Result<Vec<MembershipBenefit>, OrganizerError> {
        let year_end = self
            .period
            .checked_add(TICKS_PER_YEAR)
            .ok_or(OrganizerError::Arithmetic)?;
        self.rise_benefits(
            household,
            Some(slice),
            Rise {
                site_id: slice.site_id,
                unit_id: slice.unit_id,
                micros_per_hour: rise,
                periods: self.period..year_end,
                kind: BenefitKind::AskedRise,
            },
            |period| asked_rise_receipt(self.config, member, slice, rise, period),
        )
    }

    /// The rise an organizing demand standing at a slice's workplace asks, `rise` micros an hour,
    /// on the slice's own hours, one benefit for each period of the coming year: what membership
    /// would bring it before any call (ADR363 R1, the Director's ruling of 2026-12-15), to an
    /// invited slice and to a member slice alike. It is valued exactly as a standing call's ask is
    /// (ADR348 R10).
    fn demanded_rises(
        &self,
        member: OrganizationMemberId,
        household: [u8; 32],
        slice: &MemberSlice,
        rise: i128,
    ) -> Result<Vec<MembershipBenefit>, OrganizerError> {
        let year_end = self
            .period
            .checked_add(TICKS_PER_YEAR)
            .ok_or(OrganizerError::Arithmetic)?;
        self.rise_benefits(
            household,
            Some(slice),
            Rise {
                site_id: slice.site_id,
                unit_id: slice.unit_id,
                micros_per_hour: rise,
                periods: self.period..year_end,
                kind: BenefitKind::DemandedRise,
            },
            |period| demanded_rise_receipt(self.config, member, slice, rise, period),
        )
    }

    /// What a standing call or a demand asks for a slice over the coming year. While a call stands
    /// at its workplace the rise it asks is what membership would bring it, whether it weighs
    /// joining or staying (ADR348 R10); before any call, the steps an organizing demand standing
    /// there asks are (ADR363 R1).
    fn coming_rises(
        &self,
        member: OrganizationMemberId,
        household: [u8; 32],
        slice: &MemberSlice,
        (asked_rise, demand_step): (Option<i128>, Option<i128>),
    ) -> Result<Vec<MembershipBenefit>, OrganizerError> {
        if let Some(rise) = asked_rise {
            return self.asked_rises(member, household, slice, rise);
        }
        let demanded = self
            .demands
            .iter()
            .any(|at| (at.site_id, at.unit_id) == (slice.site_id, slice.unit_id));
        let Some(step) = demand_step.filter(|_| demanded) else {
            return Ok(Vec::new());
        };
        let rise = step
            .checked_mul(i128::from(ORGANIZING_DEMAND_STEPS))
            .ok_or(OrganizerError::Arithmetic)?;
        self.demanded_rises(member, household, slice, rise)
    }

    /// The raise the organization has won and signed at a member slice's workplace, over the
    /// periods of the coming year its contract runs: what membership brings it for as long as the
    /// contract does (ADR348 R10, amended 2026-12-24). The slice counted the same raise while the
    /// call only asked for it.
    fn signed_rises(
        &self,
        member: OrganizationMemberId,
        household: [u8; 32],
        slice: &MemberSlice,
    ) -> Result<Vec<MembershipBenefit>, OrganizerError> {
        let year_end = self
            .period
            .checked_add(TICKS_PER_YEAR)
            .ok_or(OrganizerError::Arithmetic)?;
        self.contract_rises(member, household, Some(slice), self.period..year_end)
    }

    /// The digest of a decider's own decision, the root of a join's or a leave's outcome.
    fn decision_receipt(
        &self,
        member: OrganizationMemberId,
        household: [u8; 32],
        slice: Option<MemberSlice>,
        decision: MembershipDecision,
    ) -> Result<[u8; 32], OrganizerError> {
        let organization = self.config.controlled_actor_id;
        match slice {
            None => contract::identity(
                b"babylon.org-membership-decision.v1",
                &(
                    self.config.campaign_id,
                    organization,
                    household,
                    self.period,
                    decision,
                ),
            ),
            Some(_) => contract::identity(
                b"babylon.org-membership-decision.slice.v1",
                &(
                    self.config.campaign_id,
                    organization,
                    member,
                    self.period,
                    decision,
                ),
            ),
        }
    }

    /// One decider's row, or none when no receipt of the period shows it: without its receipts
    /// nothing decides for it. A decider is a whole group (`slice` none) or a slice of one.
    fn row(
        &self,
        household: [u8; 32],
        slice: Option<MemberSlice>,
        invitation: Option<&OrganizationInvitation>,
        sitting: EventId,
    ) -> Result<Option<OrganizerMembershipRow>, OrganizerError> {
        let organization = self.config.controlled_actor_id;
        let member = OrganizationMemberId::of(organization, household, slice.as_ref());
        let (pay, offered, asked_rise, demand_step, mut benefits) = if slice.is_some() {
            let Some(facts) = self
                .workplace
                .slices
                .iter()
                .find(|facts| facts.member == member)
            else {
                return Ok(None);
            };
            (
                facts.pay_per_period_micros,
                facts.offered,
                facts.asked_rise_micros_per_hour,
                facts.demand_step_micros_per_hour,
                Vec::new(),
            )
        } else {
            let Some(facts) = self.facts.get(&household) else {
                return Ok(None);
            };
            (
                facts.pay_per_period_micros,
                None,
                None,
                None,
                aid_benefits(self.journal, household),
            )
        };
        benefits.extend(
            self.book
                .brought
                .iter()
                .filter(|row| row.member == member)
                .map(|row| row.benefit),
        );
        let last_year = self.period.saturating_sub(TICKS_PER_YEAR)..self.period;
        benefits.extend(self.contract_rises(member, household, slice.as_ref(), last_year)?);
        let mut offered: Vec<MembershipBenefit> = offered.into_iter().collect();
        // Care that came is of the last year, and care it can count on of the coming one: each counts in its own.
        let care = invitation.and_then(|invitation| invitation.care);
        benefits.extend(care.filter(|care| care.period < self.period));
        offered.extend(care.filter(|care| care.period >= self.period));
        if let Some(slice) = slice.as_ref() {
            let asks = (asked_rise, demand_step);
            offered.extend(self.coming_rises(member, household, slice, asks)?);
            // An invited slice is paid a won raise whether it joins or not.
            if invitation.is_none() {
                offered.extend(self.signed_rises(member, household, slice)?);
            }
        }
        let brought = brought_within_year(&benefits, self.period)?;
        let coming = offered_within_year(&offered, self.period)?;
        let mut standing = HouseholdStanding {
            household,
            pay_per_period_micros: pay,
            hours_given_micros: 0,
            // No receipt yet shows a household taking work the organization's people stopped.
            struck_work_taken: None,
        };
        let hour = self.hour_of(household, slice.as_ref(), pay)?;
        let hours_given = match hour {
            Some(hour) => {
                let gets = brought
                    .checked_add(coming)
                    .ok_or(OrganizerError::Arithmetic)?;
                self.hours_from(&standing, gets, hour)?
            }
            None => 0,
        };
        let hour_micros = hour.unwrap_or(0);
        standing.hours_given_micros = hour_micros
            .checked_mul(hours_given.into())
            .ok_or(OrganizerError::Arithmetic)?;
        let let_down = self.let_down.get(&member).copied().unwrap_or(0);
        let gone = invitation.is_none() && slice.is_some_and(|slice| slice.households == let_down);
        let decision = match invitation {
            _ if gone => Ok(MembershipDecision::Leave),
            Some(_) => {
                crate::weigh_invitation(self.dues, &standing, &offered, &benefits, self.period)
            }
            None => crate::weigh_staying(self.dues, &standing, &offered, &benefits, self.period),
        }
        .map_err(|_| OrganizerError::InvalidState)?;
        let decision_receipt = self.decision_receipt(member, household, slice, decision)?;
        Ok(Some(OrganizerMembershipRow {
            household,
            slice,
            decision,
            decision_receipt,
            prompted_by: invitation.map_or(sitting, |invitation| invitation.invitation_event),
            pay_per_period_micros: pay,
            brought_micros: brought,
            would_bring_micros: if self.hours == HoursWeighed::None {
                0
            } else {
                coming
            },
            hour_micros,
            hours_given,
            let_down,
        }))
    }
}

/// The receipt identity of the rise `contract` brought `member` in `period`.
fn contract_rise_receipt(
    config: &OrganizerConfig,
    member: OrganizationMemberId,
    contract: &OrganizationContract,
    period: u64,
) -> Result<[u8; 32], OrganizerError> {
    contract::identity(
        b"babylon.org-contract-rise.v1",
        &(
            config.campaign_id,
            config.controlled_actor_id,
            member,
            contract.site_id,
            contract.unit_id,
            contract.from_period,
            period,
        ),
    )
}

/// The receipt identity of the rise a call standing at `slice`'s workplace asks, `rise` micros
/// an hour, as what membership would bring `member` in `period` (ADR348 R10).
fn asked_rise_receipt(
    config: &OrganizerConfig,
    member: OrganizationMemberId,
    slice: &MemberSlice,
    rise: i128,
    period: u64,
) -> Result<[u8; 32], OrganizerError> {
    contract::identity(
        b"babylon.org-asked-rise.v1",
        &(
            config.campaign_id,
            config.controlled_actor_id,
            member,
            slice.site_id,
            slice.unit_id,
            rise,
            period,
        ),
    )
}

/// The receipt identity of the rise an organizing demand standing at `slice`'s workplace asks,
/// `rise` micros an hour, as what membership would bring `member` in `period` (ADR363 R1).
fn demanded_rise_receipt(
    config: &OrganizerConfig,
    member: OrganizationMemberId,
    slice: &MemberSlice,
    rise: i128,
    period: u64,
) -> Result<[u8; 32], OrganizerError> {
    contract::identity(
        b"babylon.org-demanded-rise.v1",
        &(
            config.campaign_id,
            config.controlled_actor_id,
            member,
            slice.site_id,
            slice.unit_id,
            rise,
            period,
        ),
    )
}

/// The book's record of what the fund paid each member after the period: the opening's, with
/// the period's strike pay, kept for members still on the roster and within the year that ends
/// at `period`, in member, period and receipt order.
fn brought_after(
    opening: &[OrganizationBrought],
    paid: &[OrganizationBrought],
    roster: &OrganizationRoster,
    period: u64,
) -> Result<Vec<OrganizationBrought>, OrganizerError> {
    let mut rows: BTreeMap<(OrganizationMemberId, u64, [u8; 32]), OrganizationBrought> =
        BTreeMap::new();
    for row in opening.iter().chain(paid) {
        let benefit = &row.benefit;
        if !matches!(
            benefit.kind,
            BenefitKind::StrikePay | BenefitKind::CareGiven
        ) || benefit.money_micros <= 0
            || benefit.source_receipt == [0; 32]
            || benefit.period > period
        {
            return Err(OrganizerError::InvalidState);
        }
        let kept = roster.member(row.member).is_some() && period - benefit.period < TICKS_PER_YEAR;
        let key = (row.member, benefit.period, benefit.source_receipt);
        if kept && rows.insert(key, *row).is_some() {
            return Err(OrganizerError::InvalidState);
        }
    }
    Ok(rows.into_values().collect())
}

/// `roster` without the homes that `membership` says were let down, but for a slice that left whole.
fn without_the_let_down(
    roster: &OrganizationRoster,
    membership: &[OrganizerMembershipRow],
) -> Result<OrganizationRoster, OrganizerError> {
    let leaving = membership
        .iter()
        .filter(|row| row.let_down > 0 && row.decision == MembershipDecision::Stay)
        .map(|row| {
            let id =
                OrganizationMemberId::of(roster.organization(), row.household, row.slice.as_ref());
            (id, row.let_down)
        })
        .collect();
    roster
        .with_fewer(&leaving)
        .map_err(|_| OrganizerError::InvalidState)
}

/// The care that each crew invited for it got, as what the organization brought it: [`brought_after`] keeps it for
/// those that joined. Homes where nobody is paid weigh nothing against it, so nothing is kept for them.
fn care_that_won(
    organization: u64,
    invitations: &[OrganizationInvitation],
) -> impl Iterator<Item = OrganizationBrought> + '_ {
    invitations.iter().filter_map(move |invitation| {
        let at_work = invitation.slice.is_some_and(|slice| !slice.is_at_home());
        Some(OrganizationBrought {
            member: invitation.member_id(organization),
            benefit: invitation.care.filter(|_| at_work)?,
        })
    })
}

/// The hours one household out of a crew had free this period: its own share of its group's, or in the period it came out
/// its part of the crew's. None where no receipt of the period shows them.
fn free_out_of_a_crew(
    facts: &[OrganizationSliceFacts],
    opening: &OrganizationRoster,
    member: &OrganizationMember,
    began: Option<Began>,
) -> u64 {
    let of = |id: OrganizationMemberId| {
        facts
            .iter()
            .find(|row| row.member == id)
            .map_or(0, |row| row.contact_free_hours)
    };
    let crew = began
        .filter(|began| began.learner == member.id)
        .and_then(|began| began.crew);
    match crew {
        Some(crew) => opening
            .member(crew)
            .and_then(OrganizationMember::slice_households)
            .and_then(|households| of(crew).checked_div(households))
            .unwrap_or(0),
        None => of(member.id),
    }
}

/// Resolve the organization's internal life for the period `resolved` closed.
///
/// `opening` and `opening_journal` are the state and the retained evidence the period opened
/// from; `accepted` is the order accepted for it; `resources` are the period's household time
/// budgets, as the practice resolution read them; `households` holds what the period's closed
/// receipts show of each member and each invited household; `workplace` holds what they show of
/// the organization's workplace, its slices and what its fund paid (ADR348); `detentions` holds
/// what City PD's detentions put before the period; `public_contacts` names the public-venue
/// record of each contact of the period that the venue publishes, and each member such a record
/// shows is named by it on the roster. A campaign without organization terms is returned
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
    workplace: &OrganizationWorkplace<'_>,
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
        // The period's declaration paid first, as its practice resolved before the meeting sat.
        detentions
            .support_funds_micros
            .checked_sub(super::doctrine::owed_micros(&journal))
            .and_then(|funds| funds.checked_sub(super::campaign::owed_micros(&journal)))
            .ok_or(OrganizerError::Arithmetic)?,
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
                // Support buys back the hours the member can give in one period, at the price
                // of the force that holds them; a federal detention allows none (ADR347 C.7).
                support_micros: match detentions.support_hourly_of(row.force_kind())? {
                    Some(hourly) => hourly
                        .checked_mul(i128::from(bail_hours(member, book.roster.hours_cap())?))
                        .ok_or(OrganizerError::Arithmetic)?,
                    None => 0,
                },
            });
            // A slice gives the organization no practice hours, so it carries no tie to go cold.
            if let Some(member) = member.filter(|member| member.slice.is_none()) {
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
    for row in detentions.taken_in_fights {
        if row.organization_id != organization
            || row.participant_id == book.roster.organizer().id.to_bytes()
        {
            return Err(OrganizerError::InvalidState);
        }
        if row.holds(period).map_err(|_| OrganizerError::Arithmetic)? {
            held_members.insert(row.participant_id);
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

    // 2. The households decide, on the hours the meeting just set.
    let ordered_hours = accepted
        .map(|commitment| commitment.command.meeting.members_give.clone())
        .unwrap_or_default();
    if !ordered_hours.is_empty() {
        state.members_give.clone_from(&ordered_hours);
    }
    let facts: BTreeMap<_, _> = households.iter().map(|row| (row.household, row)).collect();
    // The dues are the organization's share of a member's pay, as the close takes them; a
    // campaign that takes no dues weighs a year of nothing.
    let dues = crate::OrganizationDues::try_new(config.dues.map_or(0, |dues| dues.share_bps))
        .map_err(|_| OrganizerError::InvalidConfig)?;
    // A demand counts where it stood as the period opened, unless the period's practice put a
    // call there (ADR363 R1).
    let called: Vec<OrganizerStrikeTerms> = state
        .standing_calls()
        .filter_map(|call| call.workplace)
        .collect();
    let standing_demands: Vec<OrganizerStrikeTerms> = book
        .organizing_demands
        .iter()
        .map(|row| row.workplace)
        .filter(|workplace| !called.contains(workplace))
        .collect();
    let let_down = super::through_a_program::let_down(&book.roster, workplace.care)?;
    let weighing = Weighing {
        config,
        journal: opening_journal,
        book,
        facts: &facts,
        workplace,
        demands: &standing_demands,
        dues,
        hours: super::members_hours::weighed(config, &state),
        let_down: &let_down,
        period,
    };
    let mut membership = Vec::new();
    for invitation in &book.pending_invitations {
        if book
            .roster
            .member(invitation.member_id(organization))
            .is_some()
        {
            return Err(OrganizerError::InvalidState);
        }
        membership.extend(weighing.row(
            invitation.household,
            invitation.slice,
            Some(invitation),
            sitting,
        )?);
    }
    for member in book.roster.members() {
        // The organizer and the cadre don't weigh their dues: a cadre is lost to a force or in a fight, and never to a
        // raise that is asked no more (ADR503 R7).
        if member.role == MemberRole::Supporter {
            membership.extend(weighing.row(member.household, member.slice, None, sitting)?);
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
    let named = accepted.and_then(|commitment| commitment.command.meeting.train);
    let (roster, began) = super::cadre::begin(roster, named, period)?;
    let roster = without_the_let_down(&roster, &membership)?;
    let paid: Vec<_> = workplace
        .strike_pay
        .iter()
        .copied()
        .chain(care_that_won(organization, &book.pending_invitations))
        .collect();
    let brought = brought_after(&book.brought, &paid, &roster, period)?;

    // 3. The organization invites the households it reached, and those readiness let it reach:
    // after a workplace contact the bound households first, then slices of the groups at its
    // workplace (ADR348 R3); after a contact at another workplace of the county, slices of the
    // groups there (ADR360 R3).
    let contact = completed_contact(config, &journal);
    let mut reached = reached_households(config, &journal)?;
    reach_the_readied(
        config,
        &mut state,
        contact
            .filter(|reach| reach.bound)
            .map(|reach| reach.receipt),
        &roster,
        &mut reached,
    )?;
    let shares = roster.shares().ok_or(OrganizerError::Arithmetic)?;
    let in_slices: BTreeSet<[u8; 32]> = shares.keys().map(|(household, _, _)| *household).collect();
    // A group that is a member whole, or through its slices, is not invited whole.
    reached.retain(|household, _| {
        roster
            .member(OrganizationMemberId::derive(organization, *household))
            .is_none()
            && !in_slices.contains(household)
    });
    // What the period was for each cadre off the job, on the roster it opened with (ADR505).
    let off_the_job = super::full_time::rows(&book.roster, workplace.slices, &held_members, period);
    let full_time = super::full_time::hours_given(&off_the_job);
    let offers = contact_offers(
        config,
        &state,
        &roster,
        workplace.slices,
        &held_members,
        (&full_time, &taken_on(organization, &membership)),
        period,
    )?;
    let (offers, standing) = stand_at_doors(config, &mut state, offers)?;
    let offers = offers_at_the_strike(config, &state, offers);
    let (at_the_workplace, mut member_contacts, hours_left_over) = reach_the_workplaces(
        &WorkplaceReach {
            config,
            contact,
            roster: &roster,
            whole: &reached,
            pools: workplace.pools,
            offers: &offers,
            contact_cost_hours: terms.member_contact_cost_hours,
            members_go: super::campaign::members_go(config, &state),
            at_prison: state.prison_work,
            left_over_to_doors: super::members_hours::left_over_to_doors(&state),
            sitting,
        },
        &mut state,
    )?;
    member_contacts.extend(standing);
    super::campaign::record_member_contacts(config, &mut state, &member_contacts)?;
    let mut invitations: Vec<_> = reached
        .into_iter()
        .map(|(household, reached_by)| OrganizationInvitation {
            household,
            invited_period: period,
            reached_by,
            invitation_event: sitting,
            slice: None,
            care: None,
        })
        .chain(at_the_workplace)
        .collect();
    let through_a_program = super::through_a_program::Asking {
        config,
        roster: &roster,
        workplace,
        contacts: &member_contacts,
        invited: &invitations,
        sitting,
        period,
    }
    .invitations()?;
    invitations.extend(through_a_program);
    invitations.sort_by_key(OrganizationInvitation::key);

    // 4. Assigned work and the liberal acts of the period.
    let OrganizerTimeBindingMode::Household { bindings } = &config.time_binding else {
        return Err(OrganizerError::TimeBindingMismatch);
    };
    let mut assigned_work = Vec::new();
    let mut observations = MeetingObservations::default();
    for member in roster.members() {
        // A crew gives the organization no practice hours of its own (ADR348 R7).
        if !member.is_assigned() || member.joined_period >= period {
            continue;
        }
        // A member City PD holds gives no hours, and their assignment lapses (ADR344 R1).
        if held_members.contains(&member.id.to_bytes()) {
            continue;
        }
        let free = if member.slice.is_some() {
            free_out_of_a_crew(workplace.slices, &book.roster, member, began)
        } else {
            let Some(row) = facts.get(&member.household) else {
                continue;
            };
            let spent = sum_hours(uses.iter().copied().filter(|usage| {
                bindings.iter().any(|binding| {
                    binding.contributor_id == usage.contributor_id
                        && binding.principal_id == member.household
                })
            }))?;
            row.contribution_free_hours.saturating_sub(spent)
        };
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

    let meeting_receipt = contract::identity(
        b"babylon.organizer-meeting-receipt.v1",
        &(config.campaign_id, organization, period, decision_digest),
    )?;
    // The meeting's receipt names each member slice that gave contact hours (ADR363 R2).
    let roster = naming::name_the_involved(config, &journal, roster)?;
    let stood: Vec<_> = opening.standing_calls().collect();
    let mut roster = naming::name_the_walkout(
        config,
        roster,
        &stood,
        opening_journal,
        workplace.walked_out,
        &held_members,
    )?;
    for giver in member_contacts.iter().flat_map(|row| &row.hours) {
        roster = roster
            .name(giver.member, meeting_receipt)
            .map_err(|_| OrganizerError::InvalidState)?;
    }
    // The turn goes into each learner's year, and a year that is complete makes a cadre (ADR503).
    let worked = assigned_work
        .iter()
        .filter(|row| row.delivered_hours == row.assigned_hours)
        .map(|row| row.member)
        .collect();
    let taken_up = rows
        .iter()
        .filter(|row| {
            row.choice == MeetingChoice::Struggle
                && row.key.kind == LiberalActKind::SkippedAssignedWork
        })
        .map(|row| row.key.member)
        .collect();
    let struck = super::cadre::struck_members(config, &state, &journal, &roster)?;
    let (roster, learners) = super::cadre::count(
        &roster,
        &super::cadre::LearningTurn {
            period,
            held: &held_members,
            began,
            worked: &worked,
            struggled: &taken_up,
            struck: &struck,
        },
    )?;
    let roster = super::full_time::next(
        &roster,
        &off_the_job,
        accepted.map(|commitment| &commitment.command.meeting),
        next_period,
    );
    let organizing_demands = demands_after(book, &journal, &called, period);
    journal.meeting = Some(OrganizerMeetingReceipt {
        receipt_id: meeting_receipt,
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
        member_contacts,
        learners,
        full_time: off_the_job,
        members_give: ordered_hours,
        hours_left_over,
    });
    state.organization = Some(OrganizationBook {
        // Each receipt of the period documents the members it involves.
        roster,
        slide_record: held.slide_record,
        agenda,
        pending_invitations: invitations,
        detentions: next_detentions,
        cold,
        brought,
        contracts: book.contracts.clone(),
        whole_member_workplaces: book.whole_member_workplaces.clone(),
        investigated_workplaces: investigated(&book.investigated_workplaces, &journal)?,
        organizing_demands,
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
