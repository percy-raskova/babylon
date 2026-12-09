//! Liberal acts of members and the monthly meeting that answers them (PER-401, Director's ruling
//! of 2026-12-08, Q5, thin version).
//!
//! A member sometimes commits a liberal act: skipping assigned work, talking loosely to a
//! contact, or acting without the meeting's decision. No die decides that. The act is recognized
//! from receipts and records the caller observes, by the rules [`LiberalActKind::rule_text`]
//! states. Each act is an outcome in its own period and an agenda item at the meeting of the next
//! four-week period. The meeting struggles over the item (criticism and self-criticism, paid in
//! organizer hours this period) or lets it slide (free now).
//!
//! A slid act of loose talk or of action without a decision leaves a [`DocumentableLead`]: a
//! public trace in the world that City PD can open a case from. This is how letting an act slide
//! raises City PD's odds of documenting the organization. City PD's case work (lane B) reads these
//! leads as a case source; this module only writes them. Struggle leaves no lead. Skipped work
//! leaves no public trace, so it never leaves a lead. A member whose slides reach the Designed
//! split threshold is named in a [`SplitPressure`]; the split itself is a later rule.
//!
//! The doctrine tags are read by slug (`closed-cells`, `meeting-binds-members`), the tags the
//! doctrine tree's democratic-centralism nodes set.
//!
//! This module is pure. Neither the tick nor persistence reads it yet.
use std::collections::btree_map::Entry;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fmt::{Display, Formatter, Result as FmtResult};

use crate::{
    CausalEvent, EventActor, EventCause, EventCost, EventId, EventKind, GridCell, NodeTag,
    OrganizationMemberId, OrganizationRoster,
};

/// Slug of the tag that the closed-cells doctrine node sets.
const CLOSED_CELLS_SLUG: &str = "closed-cells";
/// Slug of the tag that the binding-meetings doctrine node sets.
const MEETING_BINDS_MEMBERS_SLUG: &str = "meeting-binds-members";

/// The written effect of a recognized liberal act.
const LIBERAL_ACT_WRITE: &str = "liberal_act";
/// The written effect of a meeting that struggled over an item.
const STRUGGLED_WRITE: &str = "struggled";
/// The written effect of a meeting that let an item slide.
const LET_SLIDE_WRITE: &str = "let_slide";

/// What kind of liberal act a member committed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LiberalActKind {
    /// The member delivered fewer hours than the organization assigned for the period.
    SkippedAssignedWork,
    /// A public record from a contact conversation names the member and the organization's work.
    LooseTalk,
    /// The member's household took an organizing action that nothing the organization decided
    /// named.
    ActedWithoutDecision,
}

impl LiberalActKind {
    /// The recognition rule, as the god-mode event page shows it.
    #[must_use]
    pub const fn rule_text(self) -> &'static str {
        match self {
            Self::SkippedAssignedWork => {
                "Skipped assigned work: a member the organization assigned hours to for the \
                 period delivered fewer hours than assigned, by the shift receipts. Each \
                 shortfall is one act, raised at the next period's meeting. It is recognized \
                 under every doctrine. Skipped work leaves no public trace, so letting it slide \
                 leaves City PD no lead."
            }
            Self::LooseTalk => {
                "Loose talk: under closed cells, a public record that names a member and came \
                 from a contact conversation about the organization's work is one act, raised \
                 at the next period's meeting. Without closed cells the same record is ordinary \
                 public organizing and is not raised. A record of public organizing is never \
                 loose talk."
            }
            Self::ActedWithoutDecision => {
                "Acting without a decision: under binding meetings, an organizing action by a \
                 member's household that no meeting decision and no accepted commitment named \
                 is one act, raised at the next period's meeting. Without binding meetings there \
                 is no decision to act without, and no act is recognized."
            }
        }
    }
}

/// One period's assigned hours of a member and the hours its receipts show delivered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssignedWorkObservation {
    pub member: OrganizationMemberId,
    /// Digest of the commitment that assigned the hours.
    pub commitment: [u8; 32],
    pub assigned_hours: u64,
    /// Digest of the shift receipt evidence of the hours delivered.
    pub delivery: [u8; 32],
    pub delivered_hours: u64,
    /// The recorded event of the delivery evidence.
    pub delivery_event: EventId,
}

/// Where a public record that names a member came from, as the caller marks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublicRecordSource {
    /// A conversation with a contact about organization work that was not public.
    ContactConversation,
    /// The organization's own public organizing.
    PublicOrganizing,
}

/// A public record that names a member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicRecordObservation {
    pub member: OrganizationMemberId,
    /// Digest of the public record.
    pub record: [u8; 32],
    pub source: PublicRecordSource,
    /// The recorded event of the public record.
    pub record_event: EventId,
}

/// What named an organizing action, if anything did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionMandate {
    /// A meeting decision, by its digest.
    MeetingDecision([u8; 32]),
    /// An accepted commitment, by its digest.
    AcceptedCommitment([u8; 32]),
    /// Nothing the organization decided or accepted named the action.
    Unmandated,
}

/// An organizing action a member's household took.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrganizingActionObservation {
    pub member: OrganizationMemberId,
    /// Digest of the action's receipt.
    pub receipt: [u8; 32],
    pub mandate: ActionMandate,
    /// The recorded event of the action's receipt.
    pub receipt_event: EventId,
}

/// What the caller observed in one period, built from receipts and records.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MeetingObservations {
    pub assigned_work: Vec<AssignedWorkObservation>,
    pub public_records: Vec<PublicRecordObservation>,
    pub organizing_actions: Vec<OrganizingActionObservation>,
}

/// The evidence of one liberal act.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiberalActDetail {
    SkippedAssignedWork {
        commitment: [u8; 32],
        delivery: [u8; 32],
        assigned_hours: u64,
        delivered_hours: u64,
    },
    LooseTalk {
        record: [u8; 32],
    },
    ActedWithoutDecision {
        receipt: [u8; 32],
    },
}

impl LiberalActDetail {
    const fn kind(&self) -> LiberalActKind {
        match self {
            Self::SkippedAssignedWork { .. } => LiberalActKind::SkippedAssignedWork,
            Self::LooseTalk { .. } => LiberalActKind::LooseTalk,
            Self::ActedWithoutDecision { .. } => LiberalActKind::ActedWithoutDecision,
        }
    }

    const fn evidence(&self) -> [u8; 32] {
        match self {
            Self::SkippedAssignedWork { commitment, .. } => *commitment,
            Self::LooseTalk { record } => *record,
            Self::ActedWithoutDecision { receipt } => *receipt,
        }
    }
}

/// The identity of an agenda item: the member, the kind and the evidence digest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AgendaItemKey {
    pub member: OrganizationMemberId,
    pub kind: LiberalActKind,
    pub evidence: [u8; 32],
}

/// One recognized liberal act. Only [`recognize_liberal_acts`] makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiberalAct {
    member: OrganizationMemberId,
    detail: LiberalActDetail,
    evidence_event: EventId,
    period: u64,
}

impl LiberalAct {
    /// The member who committed the act.
    #[must_use]
    pub const fn member(&self) -> OrganizationMemberId {
        self.member
    }

    /// The act's kind.
    #[must_use]
    pub const fn kind(&self) -> LiberalActKind {
        self.detail.kind()
    }

    /// The evidence digest: the broken commitment, the public record or the action's receipt.
    #[must_use]
    pub const fn evidence(&self) -> [u8; 32] {
        self.detail.evidence()
    }

    /// The full evidence.
    #[must_use]
    pub const fn detail(&self) -> &LiberalActDetail {
        &self.detail
    }

    /// The recorded event of the evidence, the cause of the act's outcome.
    #[must_use]
    pub const fn evidence_event(&self) -> EventId {
        self.evidence_event
    }

    /// The period the act happened in.
    #[must_use]
    pub const fn period(&self) -> u64 {
        self.period
    }

    /// The act's agenda identity.
    #[must_use]
    pub const fn key(&self) -> AgendaItemKey {
        AgendaItemKey {
            member: self.member,
            kind: self.kind(),
            evidence: self.evidence(),
        }
    }
}

/// Why a recognition, a record or a meeting is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeetingError {
    /// An observation carries a zero digest.
    ZeroEvidence,
    /// Two observations give one member the same act on the same evidence.
    DuplicateEvidence,
    /// The acts to record come from more than one period.
    MixedPeriods,
    /// An agenda item appears twice.
    DuplicateItem,
    /// An agenda item's member is not on the roster.
    UnknownMember,
    /// An agenda item is not raised at this meeting's period.
    ItemNotDue,
    /// An agenda item has no choice.
    MissingChoice,
    /// A choice names no agenda item.
    ExtraChoice,
    /// The struggle chosen needs more organizer hours than are available.
    Unaffordable { needed: u64, available: u64 },
    /// The slid evidence is already in the slide record.
    AlreadySlid,
    /// The Designed struggle hours per item are zero.
    ZeroStruggleHours,
    /// The Designed split threshold is zero.
    ZeroSplitThreshold,
    /// The meeting's decision digest is zero.
    ZeroDecision,
    /// An ordinal, a period or an hour total overflowed.
    Arithmetic,
}

impl Display for MeetingError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        write!(formatter, "organization meeting: {self:?}")
    }
}

impl std::error::Error for MeetingError {}

fn has_tag(doctrine_tags: &BTreeSet<NodeTag>, slug: &str) -> bool {
    doctrine_tags.iter().any(|tag| tag.as_str() == slug)
}

fn nonzero(digest: [u8; 32]) -> Result<[u8; 32], MeetingError> {
    if digest == [0; 32] {
        Err(MeetingError::ZeroEvidence)
    } else {
        Ok(digest)
    }
}

/// Recognize the period's liberal acts from what the caller observed.
///
/// The rules are [`LiberalActKind::rule_text`]: a delivery short of the assigned hours is
/// skipped work under every doctrine; a named public record from a contact conversation is loose
/// talk only under the `closed-cells` tag; an unmandated organizing action is acting without a
/// decision only under the `meeting-binds-members` tag. Observations of households not on the
/// roster are ignored. The acts come in (member, kind, evidence) order whatever the input order.
///
/// # Errors
///
/// `ZeroEvidence` for a zero digest in any observation of a member; `DuplicateEvidence` when two
/// observations give one member the same act on the same evidence.
pub fn recognize_liberal_acts(
    roster: &OrganizationRoster,
    observations: &MeetingObservations,
    doctrine_tags: &BTreeSet<NodeTag>,
    period: u64,
) -> Result<Vec<LiberalAct>, MeetingError> {
    let mut acts: BTreeMap<AgendaItemKey, LiberalAct> = BTreeMap::new();
    let mut admit = |member, detail, evidence_event| -> Result<(), MeetingError> {
        let act = LiberalAct {
            member,
            detail,
            evidence_event,
            period,
        };
        match acts.entry(act.key()) {
            Entry::Occupied(_) => Err(MeetingError::DuplicateEvidence),
            Entry::Vacant(slot) => {
                slot.insert(act);
                Ok(())
            }
        }
    };
    let on_roster = |member| roster.member(member).is_some();
    for work in &observations.assigned_work {
        if !on_roster(work.member) {
            continue;
        }
        let commitment = nonzero(work.commitment)?;
        let delivery = nonzero(work.delivery)?;
        if work.delivered_hours < work.assigned_hours {
            let detail = LiberalActDetail::SkippedAssignedWork {
                commitment,
                delivery,
                assigned_hours: work.assigned_hours,
                delivered_hours: work.delivered_hours,
            };
            admit(work.member, detail, work.delivery_event)?;
        }
    }
    let closed_cells = has_tag(doctrine_tags, CLOSED_CELLS_SLUG);
    for record in &observations.public_records {
        if !on_roster(record.member) {
            continue;
        }
        let digest = nonzero(record.record)?;
        if closed_cells && record.source == PublicRecordSource::ContactConversation {
            let detail = LiberalActDetail::LooseTalk { record: digest };
            admit(record.member, detail, record.record_event)?;
        }
    }
    let binding_meetings = has_tag(doctrine_tags, MEETING_BINDS_MEMBERS_SLUG);
    for action in &observations.organizing_actions {
        if !on_roster(action.member) {
            continue;
        }
        let receipt = nonzero(action.receipt)?;
        match action.mandate {
            ActionMandate::MeetingDecision(digest) | ActionMandate::AcceptedCommitment(digest) => {
                nonzero(digest)?;
            }
            ActionMandate::Unmandated => {
                if binding_meetings {
                    let detail = LiberalActDetail::ActedWithoutDecision { receipt };
                    admit(action.member, detail, action.receipt_event)?;
                }
            }
        }
    }
    Ok(acts.into_values().collect())
}

/// A liberal act as the next meeting takes it up. Only [`record_liberal_acts`] makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgendaItem {
    act: LiberalAct,
    act_event: EventId,
    raised_period: u64,
}

impl AgendaItem {
    /// The act the item raises.
    #[must_use]
    pub const fn act(&self) -> &LiberalAct {
        &self.act
    }

    /// The identity of the act's outcome event.
    #[must_use]
    pub const fn act_event(&self) -> EventId {
        self.act_event
    }

    /// The period of the meeting that takes the item up: the period after the act.
    #[must_use]
    pub const fn raised_period(&self) -> u64 {
        self.raised_period
    }

    /// The item's identity, by which a choice names it.
    #[must_use]
    pub const fn key(&self) -> AgendaItemKey {
        self.act.key()
    }
}

/// The outcome events of one period's liberal acts and the agenda they raise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiberalActRecord {
    events: Vec<CausalEvent>,
    agenda: Vec<AgendaItem>,
}

impl LiberalActRecord {
    /// One outcome per act, in act order.
    #[must_use]
    pub fn events(&self) -> &[CausalEvent] {
        &self.events
    }

    /// One agenda item per act, in act order.
    #[must_use]
    pub fn agenda(&self) -> &[AgendaItem] {
        &self.agenda
    }
}

/// Record each act as an outcome of its period and raise it at the next period's meeting.
///
/// Each outcome writes `liberal_act` and has one cause: the event of its evidence. The outcomes
/// take ordinals from `first_ordinal` in (member, kind, evidence) order, so the caller places them
/// after the evidence events of the same period.
///
/// # Errors
///
/// `MixedPeriods` when the acts are not all of one period; `DuplicateItem` when one act appears
/// twice; `Arithmetic` when an ordinal or the next period overflows.
pub fn record_liberal_acts(
    acts: &[LiberalAct],
    first_ordinal: u32,
) -> Result<LiberalActRecord, MeetingError> {
    let mut ordered: BTreeMap<AgendaItemKey, &LiberalAct> = BTreeMap::new();
    for act in acts {
        if act.period != acts[0].period {
            return Err(MeetingError::MixedPeriods);
        }
        if ordered.insert(act.key(), act).is_some() {
            return Err(MeetingError::DuplicateItem);
        }
    }
    let mut events = Vec::with_capacity(ordered.len());
    let mut agenda = Vec::with_capacity(ordered.len());
    let mut ordinal = first_ordinal;
    for (index, act) in ordered.into_values().enumerate() {
        if index > 0 {
            ordinal = ordinal.checked_add(1).ok_or(MeetingError::Arithmetic)?;
        }
        let event = CausalEvent {
            kind: EventKind::Outcome,
            actor: None,
            cell: None,
            practice: None,
            target: None,
            site: None,
            causes: vec![EventCause::Event(act.evidence_event)],
            draws: Vec::new(),
            writes: vec![LIBERAL_ACT_WRITE.to_owned()],
            cost: EventCost::default(),
            period: act.period,
            ordinal,
        };
        agenda.push(AgendaItem {
            act: act.clone(),
            act_event: event.event_id(),
            raised_period: act.period.checked_add(1).ok_or(MeetingError::Arithmetic)?,
        });
        events.push(event);
    }
    Ok(LiberalActRecord { events, agenda })
}

/// The meeting's answer to one agenda item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MeetingChoice {
    /// Criticism and self-criticism.
    Struggle,
    /// Let it slide.
    LetSlide,
}

impl MeetingChoice {
    /// The choice's consequence, as the god-mode event page shows it.
    #[must_use]
    pub const fn consequence_text(self) -> &'static str {
        match self {
            Self::Struggle => {
                "Struggle (criticism and self-criticism): spends the Designed struggle hours of \
                 organizer time this period on the item. The meeting cannot struggle over more \
                 items than the organizer's available hours pay for. Struggle leaves no lead and \
                 adds no slide."
            }
            Self::LetSlide => {
                "Let it slide: costs nothing now and adds one slide to the member's record. A \
                 slid act of loose talk or of acting without a decision leaves a documentable \
                 lead that City PD can open a case from; slid skipped work leaves none. When the \
                 member's slides reach the Designed split threshold, the meeting names split \
                 pressure on that member."
            }
        }
    }
}

/// The Designed terms of every meeting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeetingTerms {
    /// Designed: organizer hours that struggle over one item costs.
    pub struggle_hours_per_item: u64,
    /// Designed: the slide count of one member at which the meeting names split pressure.
    pub split_threshold: u32,
}

/// One meeting's sitting: when it meets, what decided it and what it can spend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeetingSitting {
    pub period: u64,
    /// The ordinal of the meeting's first choice event in its period.
    pub first_ordinal: u32,
    /// Digest of the player's order that set the meeting's choices.
    pub decision_digest: [u8; 32],
    /// The organizer hours left this period.
    pub available_organizer_hours: u64,
}

/// The acts each member's meetings let slide, by evidence digest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlideRecord {
    slides: BTreeMap<OrganizationMemberId, BTreeSet<[u8; 32]>>,
}

impl SlideRecord {
    /// A record with no slide.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            slides: BTreeMap::new(),
        }
    }

    /// How many acts of `member` were let slide.
    ///
    /// # Panics
    ///
    /// Never: a record holds at most `u32::MAX` slides of one member.
    #[must_use]
    pub fn slides(&self, member: OrganizationMemberId) -> u32 {
        self.slides.get(&member).map_or(0, |slid| {
            u32::try_from(slid.len()).expect("a meeting admits at most u32::MAX slides a member")
        })
    }

    /// The evidence digests of the acts of `member` that were let slide.
    pub fn evidence(&self, member: OrganizationMemberId) -> impl Iterator<Item = [u8; 32]> + '_ {
        self.slides.get(&member).into_iter().flatten().copied()
    }

    fn with_slide(
        &mut self,
        member: OrganizationMemberId,
        evidence: [u8; 32],
    ) -> Result<u32, MeetingError> {
        let slid = self.slides.entry(member).or_default();
        if slid.contains(&evidence) {
            return Err(MeetingError::AlreadySlid);
        }
        let count = u32::try_from(slid.len())
            .ok()
            .and_then(|count| count.checked_add(1))
            .ok_or(MeetingError::Arithmetic)?;
        slid.insert(evidence);
        Ok(count)
    }
}

/// A slid act's public trace: a record City PD can open a case from (read by lane B).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct DocumentableLead {
    pub member: OrganizationMemberId,
    pub kind: LiberalActKind,
    pub evidence: [u8; 32],
}

/// A member whose slides reached the split threshold at this meeting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SplitPressure {
    pub member: OrganizationMemberId,
    pub slides: u32,
}

/// What one meeting decided and wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeetingResolution {
    /// Organizer hours the struggle spent.
    pub hours_spent: u64,
    /// The slide record after the meeting.
    pub slide_record: SlideRecord,
    /// Leads in (member, kind, evidence) order.
    pub leads: Vec<DocumentableLead>,
    /// Members who slid at this meeting and whose slides are at or past the threshold, in member
    /// order.
    pub split_pressures: Vec<SplitPressure>,
    /// One organization act per item, in (member, kind, evidence) order.
    pub events: Vec<CausalEvent>,
}

/// The agenda in key order with each item's choice, and the organizer hours its struggle needs.
type ChosenAgenda<'items> = BTreeMap<AgendaItemKey, (&'items AgendaItem, MeetingChoice)>;

/// Check the meeting's terms, items and choices, and price the struggle chosen.
fn admit_agenda<'items>(
    roster: &OrganizationRoster,
    items: &'items [AgendaItem],
    choices: &BTreeMap<AgendaItemKey, MeetingChoice>,
    terms: MeetingTerms,
    sitting: &MeetingSitting,
) -> Result<(ChosenAgenda<'items>, u64), MeetingError> {
    if terms.struggle_hours_per_item == 0 {
        return Err(MeetingError::ZeroStruggleHours);
    }
    if terms.split_threshold == 0 {
        return Err(MeetingError::ZeroSplitThreshold);
    }
    if sitting.decision_digest == [0; 32] {
        return Err(MeetingError::ZeroDecision);
    }
    let mut agenda: ChosenAgenda<'items> = BTreeMap::new();
    for item in items {
        if agenda.contains_key(&item.key()) {
            return Err(MeetingError::DuplicateItem);
        }
        if roster.member(item.act.member).is_none() {
            return Err(MeetingError::UnknownMember);
        }
        if item.raised_period != sitting.period {
            return Err(MeetingError::ItemNotDue);
        }
        let choice = *choices
            .get(&item.key())
            .ok_or(MeetingError::MissingChoice)?;
        agenda.insert(item.key(), (item, choice));
    }
    if choices.keys().any(|key| !agenda.contains_key(key)) {
        return Err(MeetingError::ExtraChoice);
    }
    let struggles = agenda
        .values()
        .filter(|(_, choice)| *choice == MeetingChoice::Struggle)
        .count();
    let needed = u64::try_from(struggles)
        .ok()
        .and_then(|count| count.checked_mul(terms.struggle_hours_per_item))
        .ok_or(MeetingError::Arithmetic)?;
    if needed > sitting.available_organizer_hours {
        return Err(MeetingError::Unaffordable {
            needed,
            available: sitting.available_organizer_hours,
        });
    }

    Ok((agenda, needed))
}

/// Hold the meeting: apply one choice to each agenda item.
///
/// Each item's choice is an act of the organization in the Build organization / Organization
/// cell, with no practice, caused by the item's liberal-act outcome and the meeting's decision.
/// A struggle costs `terms.struggle_hours_per_item`; a slide costs nothing, adds to the slide
/// record and, for loose talk or acting without a decision, leaves a lead. The inputs are not
/// changed; the resolution carries a new slide record.
///
/// # Errors
///
/// `ZeroStruggleHours`, `ZeroSplitThreshold`, `ZeroDecision`; then for each item
/// `DuplicateItem`, `UnknownMember` and `ItemNotDue`; then `MissingChoice` and `ExtraChoice`;
/// then `Unaffordable`; then `AlreadySlid`; `Arithmetic` on an overflowing total or ordinal.
pub fn hold_meeting(
    roster: &OrganizationRoster,
    items: &[AgendaItem],
    choices: &BTreeMap<AgendaItemKey, MeetingChoice>,
    terms: MeetingTerms,
    slide_record: &SlideRecord,
    sitting: &MeetingSitting,
) -> Result<MeetingResolution, MeetingError> {
    let (agenda, needed) = admit_agenda(roster, items, choices, terms, sitting)?;
    let mut next_record = slide_record.clone();
    let mut leads = Vec::new();
    let mut slid_counts: BTreeMap<OrganizationMemberId, u32> = BTreeMap::new();
    let mut events = Vec::with_capacity(agenda.len());
    let mut ordinal = sitting.first_ordinal;
    for (index, (key, (item, choice))) in agenda.into_iter().enumerate() {
        if index > 0 {
            ordinal = ordinal.checked_add(1).ok_or(MeetingError::Arithmetic)?;
        }
        let (hours, write) = match choice {
            MeetingChoice::Struggle => (terms.struggle_hours_per_item, STRUGGLED_WRITE),
            MeetingChoice::LetSlide => {
                let count = next_record.with_slide(key.member, key.evidence)?;
                slid_counts.insert(key.member, count);
                match key.kind {
                    LiberalActKind::LooseTalk | LiberalActKind::ActedWithoutDecision => {
                        leads.push(DocumentableLead {
                            member: key.member,
                            kind: key.kind,
                            evidence: key.evidence,
                        });
                    }
                    LiberalActKind::SkippedAssignedWork => {}
                }
                (0, LET_SLIDE_WRITE)
            }
        };
        events.push(CausalEvent {
            kind: EventKind::Act,
            actor: Some(EventActor::Organization(roster.organization())),
            cell: Some(GridCell {
                row: GridCell::ROW_BUILD_ORGANIZATION,
                column: GridCell::COLUMN_ORGANIZATION,
            }),
            practice: None,
            target: None,
            site: None,
            causes: vec![
                EventCause::Event(item.act_event),
                EventCause::Decision(sitting.decision_digest),
            ],
            draws: Vec::new(),
            writes: vec![write.to_owned()],
            cost: EventCost {
                hours,
                money_micros: 0,
            },
            period: sitting.period,
            ordinal,
        });
    }
    let split_pressures = slid_counts
        .into_iter()
        .filter(|(_, slides)| *slides >= terms.split_threshold)
        .map(|(member, slides)| SplitPressure { member, slides })
        .collect();
    Ok(MeetingResolution {
        hours_spent: needed,
        slide_record: next_record,
        leads,
        split_pressures,
        events,
    })
}
