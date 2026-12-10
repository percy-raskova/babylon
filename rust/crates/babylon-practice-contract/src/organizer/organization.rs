//! The organization's book in the organizer's saved state, the meeting order and the meeting
//! receipt (PER-401).
//!
//! A campaign whose config carries [`OrganizerOrganizationTerms`] keeps an [`OrganizationBook`]:
//! the member roster, the record of acts let slide, the agenda of the next meeting and the
//! invitations the invited households have yet to weigh. A campaign without the terms keeps no
//! book, and its saved bytes are what they were before the book existed.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::nonnegative_decimal_i128;
use super::{
    OrganizerConfig, OrganizerError, OrganizerPeriodJournalEntries, OrganizerRefusal,
    OrganizerState, OrganizerTimeUse,
};
use crate::{
    AgendaItem, AgendaItemId, AgendaItemKey, DocumentableLead, EventId, LiberalAct, LiberalActKind,
    MeetingChoice, MemberRole, MembershipDecision, OrganizationMemberId, OrganizationRoster,
    SlideRecord, SplitPressure,
};

/// Designed: the most agenda items one order may name for struggle.
pub const ORGANIZER_MEETING_ORDER_MAX_ITEMS: usize = 32;

/// The Designed terms of the organization's internal life, captured when the campaign opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerOrganizationTerms {
    /// The most whole hours a period one member gives.
    pub member_hours_cap: u64,
    /// The hours a period the organization assigns each cadre and supporter.
    pub member_assignment_hours: u64,
    /// Organizer hours that struggle over one agenda item costs.
    pub struggle_hours_per_item: u64,
    /// The slide count of one member at which the meeting names split pressure.
    pub split_threshold: u32,
    /// The flat dues a period of a member household with pay, in micros.
    #[serde(with = "nonnegative_decimal_i128")]
    pub dues_per_period_micros: i128,
}

/// An invitation a household has yet to weigh.
///
/// The organization invites a household it reached in a period; the household decides at the
/// next period's resolution, from the receipts closed by then (PF8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizationInvitation {
    /// The invited household's principal identity.
    pub household: [u8; 32],
    /// The period the organization reached the household.
    pub invited_period: u64,
    /// The organizer receipt that reached the household.
    pub reached_by: [u8; 32],
    /// The sitting act of the meeting that issued the invitation; a join names it as its cause.
    pub invitation_event: EventId,
}

/// The organization's own record: who its members are and what its meetings left open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizationBook {
    pub roster: OrganizationRoster,
    pub slide_record: SlideRecord,
    /// The items the next period's meeting takes up, in key order.
    pub agenda: Vec<AgendaItem>,
    /// The invitations issued in the state's period, in household order.
    pub pending_invitations: Vec<OrganizationInvitation>,
}

/// The part of an order that decides the next meeting: the agenda items to struggle over.
///
/// Every due item the order does not name slides. An empty order is not written, so a command
/// without one keeps the bytes and the commitment identity it had before meetings existed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerMeetingOrder {
    pub struggle: BTreeSet<AgendaItemId>,
}

impl OrganizerMeetingOrder {
    /// Whether the order names no item.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.struggle.is_empty()
    }
}

/// One agenda item as the organizer sees it before the meeting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerMeetingNoticeItem {
    /// The name an order gives the item.
    pub id: AgendaItemId,
    pub member: OrganizationMemberId,
    pub kind: LiberalActKind,
}

/// One member's slides so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerMemberSlides {
    pub member: OrganizationMemberId,
    pub slides: u32,
}

/// What the organizer sees of the next meeting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerMeetingNotice {
    /// The items the next meeting takes up, in key order.
    pub items: Vec<OrganizerMeetingNoticeItem>,
    pub struggle_hours_per_item: u64,
    /// The organizer's standing hours a period. What is really free is known only when the period
    /// resolves: the meeting struggles while the household's free hours last.
    pub hours_available: u64,
    /// The members with at least one slide, in member order.
    pub slides: Vec<OrganizerMemberSlides>,
    pub split_threshold: u32,
    pub member_count: u32,
}

/// Why the meeting answered an item as it did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizerMeetingChoiceBasis {
    /// The order named the item for struggle and the hours paid for it.
    Ordered,
    /// The order did not name the item, so it slid.
    NotOrdered,
    /// The order named the item, but the organizer's free hours ran out before it, so it slid.
    HoursShort,
}

/// The meeting's answer to one agenda item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerMeetingChoiceRow {
    pub item: AgendaItemId,
    pub key: AgendaItemKey,
    /// The item's liberal-act outcome, the first cause of the choice.
    pub act_event: EventId,
    pub choice: MeetingChoice,
    pub basis: OrganizerMeetingChoiceBasis,
}

/// One household's decision on its invitation or its membership, with what it weighed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerMembershipRow {
    pub household: [u8; 32],
    pub decision: MembershipDecision,
    /// The digest of the household's own decision: the root of a join's or a leave's outcome.
    pub decision_receipt: [u8; 32],
    /// The earlier event that put the weighing to the household.
    pub prompted_by: EventId,
    /// The household's pay this period, as its labor receipts show it.
    #[serde(with = "nonnegative_decimal_i128")]
    pub pay_per_period_micros: i128,
    /// What the organization's aid paid the household within the last year.
    #[serde(with = "nonnegative_decimal_i128")]
    pub brought_micros: i128,
}

/// One member's assigned hours of the period and the hours its household had free for them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerAssignedWorkRow {
    pub member: OrganizationMemberId,
    pub assigned_hours: u64,
    pub delivered_hours: u64,
}

/// What the organization's internal life wrote in one period.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerMeetingReceipt {
    pub receipt_id: [u8; 32],
    pub period: u64,
    /// The digest of the order that decided the meeting: the accepted commitment, or the
    /// period's standing-work receipt when no order was accepted.
    pub decision_digest: [u8; 32],
    /// The ordinal of the sitting act in the period's events; the choices, the membership
    /// outcomes, the liberal-act outcomes and the split pressures follow it in that order.
    pub first_ordinal: u32,
    /// The answer to each due item, in key order.
    pub choices: Vec<OrganizerMeetingChoiceRow>,
    /// Organizer hours the struggle spent.
    pub hours_spent: u64,
    /// The household hours the struggle debited.
    pub time_use: Vec<OrganizerTimeUse>,
    /// The public traces the slid acts left, for City PD's case work to read.
    pub leads: Vec<DocumentableLead>,
    pub split_pressures: Vec<SplitPressure>,
    /// Each invited household's and each member's decision, invitations first.
    pub membership: Vec<OrganizerMembershipRow>,
    /// The invitations issued to the households the organization reached this period.
    pub invitations: Vec<OrganizationInvitation>,
    /// Each assigned member's hours, in member order.
    pub assigned_work: Vec<OrganizerAssignedWorkRow>,
    /// The liberal acts recognized this period; they are the next meeting's agenda.
    pub acts: Vec<LiberalAct>,
}

/// The opening book of a config with organization terms: the organizer alone, nothing open.
pub(super) fn opening_book(
    config: &OrganizerConfig,
) -> Result<Option<OrganizationBook>, OrganizerError> {
    let Some(terms) = &config.organization else {
        return Ok(None);
    };
    let roster = crate::organization_roster::opening_roster_of(config, terms.member_hours_cap)
        .map_err(|_| OrganizerError::InvalidConfig)?;
    Ok(Some(OrganizationBook {
        roster,
        slide_record: SlideRecord::new(),
        agenda: vec![],
        pending_invitations: vec![],
    }))
}

/// Check the Designed terms and that the config can open a roster under them.
pub(super) fn validate_terms(config: &OrganizerConfig) -> Result<(), OrganizerError> {
    let Some(terms) = &config.organization else {
        return Ok(());
    };
    if terms.member_hours_cap == 0
        || terms.member_assignment_hours == 0
        || terms.member_assignment_hours > terms.member_hours_cap
        || terms.struggle_hours_per_item == 0
        || terms.split_threshold == 0
        || terms.dues_per_period_micros < 0
    {
        return Err(OrganizerError::InvalidConfig);
    }
    opening_book(config).map(|_| ())
}

/// Whether the book's rows are those of a period that has met (`Met`) or of a period whose
/// practice resolved and whose meeting is still to sit (`Pending`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum BookStage {
    Met,
    Pending,
}

/// Check the book's own rows against the state's period.
///
/// Between the practice resolution and the meeting of one period the state's period has
/// advanced while the book is still the opening's, so its agenda is due in the state's own
/// period and its invitations are a period old. A state is valid at either stage, never at a
/// mixture; [`validate_met_book`] holds a stored state to the later one.
pub(super) fn validate_book_shape(state: &OrganizerState) -> Result<(), OrganizerError> {
    let Some(book) = &state.organization else {
        return Ok(());
    };
    if book.agenda.len() > super::contract::MAX_ORGANIZER_ROWS
        || book.pending_invitations.len() > super::contract::MAX_ORGANIZER_ROWS
        || book.roster.len() > super::contract::MAX_ORGANIZER_ROWS
    {
        return Err(OrganizerError::SizeLimit);
    }
    if book_stage(state, book, BookStage::Met).is_err() {
        book_stage(state, book, BookStage::Pending)?;
    }
    Ok(())
}

/// Hold a stored state's book to the stage after its period's meeting.
pub(super) fn validate_met_book(state: &OrganizerState) -> Result<(), OrganizerError> {
    match &state.organization {
        Some(book) => book_stage(state, book, BookStage::Met),
        None => Ok(()),
    }
}

fn book_stage(
    state: &OrganizerState,
    book: &OrganizationBook,
    expected: BookStage,
) -> Result<(), OrganizerError> {
    let (raised_period, invited_period) = match expected {
        BookStage::Met => (state.period.checked_add(1), Some(state.period)),
        BookStage::Pending => (Some(state.period), state.period.checked_sub(1)),
    };
    let mut last_key = None;
    for item in &book.agenda {
        let key = item.key();
        let on_roster = book
            .roster
            .member(key.member)
            .is_some_and(|member| member.role != MemberRole::Organizer);
        if Some(item.raised_period()) != raised_period
            || !on_roster
            || last_key.is_some_and(|last| last >= key)
        {
            return Err(OrganizerError::InvalidState);
        }
        last_key = Some(key);
    }
    let mut last_household = None;
    for invitation in &book.pending_invitations {
        let id = OrganizationMemberId::derive(book.roster.organization(), invitation.household);
        if Some(invitation.invited_period) != invited_period
            || invitation.invited_period == 0
            || invitation.household == [0; 32]
            || invitation.reached_by == [0; 32]
            || book.roster.member(id).is_some()
            || last_household.is_some_and(|last| last >= invitation.household)
        {
            return Err(OrganizerError::InvalidState);
        }
        last_household = Some(invitation.household);
    }
    Ok(())
}

/// Check that the state keeps a book exactly when the config has terms, and that the book is
/// this organization's under these terms.
pub(super) fn validate_book_pair(
    config: &OrganizerConfig,
    state: &OrganizerState,
) -> Result<(), OrganizerError> {
    match (&config.organization, &state.organization) {
        (None, None) => Ok(()),
        (Some(terms), Some(book)) => {
            if book.roster.organization() != config.controlled_actor_id
                || book.roster.hours_cap() != terms.member_hours_cap
                || (state.period == 0 && opening_book(config)?.as_ref() != Some(book))
            {
                return Err(OrganizerError::InvalidState);
            }
            Ok(())
        }
        _ => Err(OrganizerError::InvalidState),
    }
}

/// The refusal of an order's meeting part: too many items, a campaign with no book, or an item
/// that is not on the next meeting's agenda.
pub(super) fn order_refusal(
    state: &OrganizerState,
    order: &OrganizerMeetingOrder,
) -> Option<OrganizerRefusal> {
    if order.is_empty() {
        return None;
    }
    let known: BTreeSet<AgendaItemId> = state
        .organization
        .iter()
        .flat_map(|book| &book.agenda)
        .map(|item| AgendaItemId::of(&item.key()))
        .collect();
    (order.struggle.len() > ORGANIZER_MEETING_ORDER_MAX_ITEMS
        || order.struggle.iter().any(|id| !known.contains(id)))
    .then_some(OrganizerRefusal::InvalidCommand)
}

/// What the organizer sees of the next meeting, where the campaign keeps a book.
pub(super) fn notice(
    config: &OrganizerConfig,
    state: &OrganizerState,
) -> Result<Option<OrganizerMeetingNotice>, OrganizerError> {
    let (Some(terms), Some(book)) = (&config.organization, &state.organization) else {
        return Ok(None);
    };
    Ok(Some(OrganizerMeetingNotice {
        items: book
            .agenda
            .iter()
            .map(|item| {
                let key = item.key();
                OrganizerMeetingNoticeItem {
                    id: AgendaItemId::of(&key),
                    member: key.member,
                    kind: key.kind,
                }
            })
            .collect(),
        struggle_hours_per_item: terms.struggle_hours_per_item,
        hours_available: book.roster.organizer().available_hours,
        slides: book
            .roster
            .members()
            .map(|member| OrganizerMemberSlides {
                member: member.id,
                slides: book.slide_record.slides(member.id),
            })
            .filter(|row| row.slides > 0)
            .collect(),
        split_threshold: terms.split_threshold,
        member_count: u32::try_from(book.roster.len()).map_err(|_| OrganizerError::Arithmetic)?,
    }))
}

/// Check one period's meeting receipt against the config's terms.
pub(super) fn validate_meeting_receipt(
    config: &OrganizerConfig,
    entries: &OrganizerPeriodJournalEntries,
) -> Result<(), OrganizerError> {
    let Some(receipt) = &entries.meeting else {
        return Ok(());
    };
    let terms = config
        .organization
        .as_ref()
        .ok_or(OrganizerError::InvalidState)?;
    if receipt.choices.len() > super::contract::MAX_ORGANIZER_ROWS
        || receipt.membership.len() > super::contract::MAX_ORGANIZER_ROWS
        || receipt.invitations.len() > super::contract::MAX_ORGANIZER_ROWS
        || receipt.assigned_work.len() > super::contract::MAX_ORGANIZER_ROWS
        || receipt.acts.len() > super::contract::MAX_ORGANIZER_ROWS
    {
        return Err(OrganizerError::SizeLimit);
    }
    let struggles = receipt
        .choices
        .iter()
        .filter(|row| row.choice == MeetingChoice::Struggle)
        .count();
    let struggle_hours = u64::try_from(struggles)
        .ok()
        .and_then(|count| count.checked_mul(terms.struggle_hours_per_item))
        .ok_or(OrganizerError::Arithmetic)?;
    let debited = receipt.time_use.iter().try_fold(0_u64, |sum, row| {
        sum.checked_add(row.hours).ok_or(OrganizerError::Arithmetic)
    })?;
    let mut last_key = None;
    for row in &receipt.choices {
        let ordered = matches!(
            (row.choice, row.basis),
            (
                MeetingChoice::Struggle,
                OrganizerMeetingChoiceBasis::Ordered
            ) | (
                MeetingChoice::LetSlide,
                OrganizerMeetingChoiceBasis::NotOrdered | OrganizerMeetingChoiceBasis::HoursShort
            )
        );
        if !ordered
            || row.item != AgendaItemId::of(&row.key)
            || last_key.is_some_and(|last| last >= row.key)
        {
            return Err(OrganizerError::InvalidState);
        }
        last_key = Some(row.key);
    }
    if receipt.period != entries.period
        || receipt.receipt_id == [0; 32]
        || receipt.decision_digest == [0; 32]
        || receipt.hours_spent != struggle_hours
        || debited != receipt.hours_spent
        || receipt.time_use.len() > 1
        || receipt.time_use.iter().any(|row| {
            row.hours == 0 || row.contributor_id == 0 || row.actor_id != config.controlled_actor_id
        })
        || receipt
            .acts
            .iter()
            .any(|act| act.period() != entries.period)
        || receipt.invitations.iter().any(|row| {
            row.invited_period != entries.period
                || row.household == [0; 32]
                || row.reached_by == [0; 32]
        })
        || receipt
            .membership
            .iter()
            .any(|row| row.household == [0; 32] || row.decision_receipt == [0; 32])
        || receipt
            .assigned_work
            .iter()
            .any(|row| row.assigned_hours != terms.member_assignment_hours)
    {
        return Err(OrganizerError::InvalidState);
    }
    Ok(())
}
