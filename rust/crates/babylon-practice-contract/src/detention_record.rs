//! City PD's saved detention record (ADR344 R1 and R2, PER-385): the Designed
//! terms of the act, the file of members its leads document, the detention it
//! decided for the next period and the detentions in force.
//!
//! The file is the case source for members. A monthly meeting that lets loose
//! talk or an unmandated action slide leaves a [`DocumentableLead`]; City PD
//! files each lead it reads, and a member is documented by the leads that name
//! them. Nothing else documents a member: no rule here weighs a lead, and a
//! member no lead names is not in the file.
//!
//! The canonical bytes are the domain, a zero separator and the record as
//! JSON, as the other City PD contracts are written. A record reads back only
//! through [`validate_city_pd_detention_record`].

use std::collections::BTreeMap;
use std::fmt::{Display, Formatter, Result as FormatResult};

use serde::{Deserialize, Serialize};

use crate::detention;
use crate::state_opponent;
use crate::{
    CityPdDecision, CityPdDecisionReceipt, Detention, DetentionDecision, DocumentableLead,
    DocumentedParticipant, EventCost, LiberalActKind, ParticipantStanding, RankedParticipant,
    CITY_PD_MAX_COST, CITY_PD_MAX_ROWS, DETENTION_LONGEST_PERIODS,
};

/// Domain of the detention record's canonical bytes.
pub const CITY_PD_DETENTION_RECORD_DOMAIN_BYTES: &[u8] = b"babylon.city-pd-detention-record.v1";
const MAX_BYTES: usize = 1024 * 1024;

/// Why a detention record is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetentionRecordError {
    /// A price is negative or past the largest exact money.
    Terms,
    /// A file row has a zero identity, or the rows are repeated or out of order.
    File,
    /// The decision is not a valid detention decision of this record's terms.
    Pending,
    /// A held row is malformed, repeated or out of order.
    Held,
    /// The record is larger than its bound.
    SizeLimit,
    /// The bytes are not a record.
    Codec,
    /// The bytes are a record, but not in its one canonical spelling.
    NonCanonical,
}

impl Display for DetentionRecordError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        write!(f, "City PD detention record: {self:?}")
    }
}

impl std::error::Error for DetentionRecordError {}

/// The Designed terms of the detention act, captured when the campaign opens.
///
/// ADR344 R1 gives the act "a higher Designed cost" than the visit and lets
/// the organization pay support, and names neither number. A campaign keeps a
/// detention record only once both are authored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DetentionTerms {
    /// What one detention costs the force, in its paid hours and payroll money.
    pub price: EventCost,
    /// What the organization pays to release a member one period early.
    #[serde(with = "crate::state_opponent_decimal")]
    pub support_micros: i128,
}

/// One meeting lead in City PD's file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentedLead {
    pub lead: DocumentableLead,
    /// The organization whose meeting left the lead.
    pub organization_id: u64,
    /// The period City PD filed the lead, the period of the meeting.
    pub acquired_period: u64,
}

/// The detention City PD decided at the close of a period, with the ranking
/// it decided from, so the full view can show whom it could have picked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PendingDetention {
    /// A [`CityPdDecision::Detain`] receipt.
    pub decision: CityPdDecisionReceipt,
    /// Everyone City PD could have picked, best-documented first.
    pub ranking: Vec<RankedParticipant>,
    /// What the force had left when it decided.
    pub available: EventCost,
}

impl PendingDetention {
    /// The decision as [`detention::decide_detention`] made it.
    ///
    /// # Errors
    ///
    /// Returns [`DetentionRecordError::Pending`] when the ranking is empty.
    pub fn detention_decision(&self) -> Result<DetentionDecision, DetentionRecordError> {
        let target = *self.ranking.first().ok_or(DetentionRecordError::Pending)?;
        Ok(DetentionDecision::Detain {
            target,
            ranking: self.ranking.clone(),
        })
    }
}

/// A detention in force and the raw draw that set its length.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeldDetention {
    pub detention: Detention,
    /// The accepted 64-bit draw under the detention-length stream.
    pub drawn: u64,
}

/// What City PD keeps of its detention act between periods.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CityPdDetentionRecord {
    pub terms: DetentionTerms,
    /// The leads City PD has filed, in (member, kind, evidence) order.
    pub file: Vec<DocumentedLead>,
    /// The detention decided for the next period, if City PD decided one.
    pub pending: Option<PendingDetention>,
    /// The detentions in force, in member order; a member is held at most once.
    pub held: Vec<HeldDetention>,
}

impl CityPdDetentionRecord {
    /// The record of a campaign that opens with `terms`: nothing filed, decided or in force.
    #[must_use]
    pub const fn opening(terms: DetentionTerms) -> Self {
        Self {
            terms,
            file: Vec::new(),
            pending: None,
            held: Vec::new(),
        }
    }

    /// How many members the file names: the known members of City PD's
    /// perceived threat (ADR344 R3).
    #[must_use]
    pub fn known_members(&self) -> u64 {
        let mut members: Vec<_> = self.file.iter().map(|row| row.lead.member).collect();
        members.dedup();
        members.len() as u64
    }
}

/// The members City PD's file documents, one row a member in member order.
///
/// Each lead is one documented tie of the member it names: loose talk is a
/// contact, an action without a decision is a public activity and skipped
/// work, which leaves no lead today, would be a commitment. The ranking adds
/// the three with no weights, so a member's count is the number of leads that
/// name them. `organizer` is the roster identity of the organization's
/// organizer, whom the ranking leaves out.
///
/// # Errors
///
/// Returns [`DetentionRecordError::File`] when a tie count overflows.
pub fn documented_participants(
    file: &[DocumentedLead],
    organizer: Option<[u8; 32]>,
) -> Result<Vec<DocumentedParticipant>, DetentionRecordError> {
    let mut members = BTreeMap::<[u8; 32], DocumentedParticipant>::new();
    for row in file {
        let participant_id = row.lead.member.to_bytes();
        let entry = members
            .entry(participant_id)
            .or_insert(DocumentedParticipant {
                participant_id,
                organization_id: row.organization_id,
                standing: if organizer == Some(participant_id) {
                    ParticipantStanding::Organizer
                } else {
                    ParticipantStanding::Member
                },
                contacts: 0,
                commitments: 0,
                public_activities: 0,
            });
        let count = match row.lead.kind {
            LiberalActKind::LooseTalk => &mut entry.contacts,
            LiberalActKind::ActedWithoutDecision => &mut entry.public_activities,
            LiberalActKind::SkippedAssignedWork => &mut entry.commitments,
        };
        *count = count.checked_add(1).ok_or(DetentionRecordError::File)?;
    }
    Ok(members.into_values().collect())
}

fn validate_pending(
    terms: &DetentionTerms,
    pending: &PendingDetention,
) -> Result<(), DetentionRecordError> {
    use DetentionRecordError as E;
    state_opponent::validate_city_pd_decision(&pending.decision).map_err(|_| E::Pending)?;
    let CityPdDecision::Detain(intent) = &pending.decision.decision else {
        return Err(E::Pending);
    };
    let price = EventCost {
        hours: intent.price_hours,
        money_micros: intent.price_micros,
    };
    let decision = pending.detention_decision()?;
    let target = pending.ranking[0];
    if pending.ranking.len() > CITY_PD_MAX_ROWS
        || price != terms.price
        || pending.available.money_micros < 0
        || pending.available.hours < price.hours
        || pending.available.money_micros < price.money_micros
        || intent.target_member_id != target.participant_id
        || intent.organization_id != target.organization_id
        || intent.ranking_digest
            != detention::detention_decision_digest(&decision, pending.available, price)
        || pending.ranking.windows(2).any(|pair| {
            // Most documented ties first, then the lower identity.
            (pair[1].documented_ties, pair[0].participant_id)
                >= (pair[0].documented_ties, pair[1].participant_id)
        })
    {
        return Err(E::Pending);
    }
    Ok(())
}

/// Check a record's own shape: its terms, file order, decision and held rows.
///
/// # Errors
///
/// Returns the [`DetentionRecordError`] of the first part that fails.
pub fn validate_city_pd_detention_record(
    record: &CityPdDetentionRecord,
) -> Result<(), DetentionRecordError> {
    use DetentionRecordError as E;
    let terms = &record.terms;
    if terms.price.money_micros < 0
        || terms.price.money_micros > CITY_PD_MAX_COST
        || terms.support_micros < 0
        || terms.support_micros > CITY_PD_MAX_COST
    {
        return Err(E::Terms);
    }
    if record.file.len() > CITY_PD_MAX_ROWS
        || record
            .file
            .iter()
            .any(|row| row.lead.evidence == [0; 32] || row.organization_id == 0)
        || record
            .file
            .windows(2)
            .any(|pair| pair[0].lead >= pair[1].lead)
    {
        return Err(E::File);
    }
    if let Some(pending) = &record.pending {
        validate_pending(terms, pending)?;
    }
    if record.held.len() > CITY_PD_MAX_ROWS
        || record.held.iter().any(|row| {
            let held = &row.detention;
            held.participant_id == [0; 32]
                || held.organization_id == 0
                || row.drawn == u64::MAX
                || held.periods != row.drawn % DETENTION_LONGEST_PERIODS + 1
                || held.release_period().is_err()
                || held.supported_at.is_some_and(|meeting| {
                    meeting <= held.from_period
                        || held
                            .from_period
                            .checked_add(held.periods)
                            .is_none_or(|end| meeting >= end)
                })
        })
        || record
            .held
            .windows(2)
            .any(|pair| pair[0].detention.participant_id >= pair[1].detention.participant_id)
    {
        return Err(E::Held);
    }
    Ok(())
}

/// The record's canonical bytes.
///
/// # Errors
///
/// Returns the record's validation error, [`DetentionRecordError::Codec`] when
/// it does not serialize, or [`DetentionRecordError::SizeLimit`] past the bound.
pub fn encode_city_pd_detention_record(
    record: &CityPdDetentionRecord,
) -> Result<Vec<u8>, DetentionRecordError> {
    validate_city_pd_detention_record(record)?;
    canonical(record)
}

fn canonical(record: &CityPdDetentionRecord) -> Result<Vec<u8>, DetentionRecordError> {
    let mut bytes = Vec::from(CITY_PD_DETENTION_RECORD_DOMAIN_BYTES);
    bytes.push(0);
    serde_json::to_writer(&mut bytes, record).map_err(|_| DetentionRecordError::Codec)?;
    if bytes.len() > MAX_BYTES {
        return Err(DetentionRecordError::SizeLimit);
    }
    Ok(bytes)
}

/// Read a record back from its canonical bytes.
///
/// # Errors
///
/// Returns [`DetentionRecordError::Codec`] for bytes that are not a record,
/// [`DetentionRecordError::NonCanonical`] for another spelling of one, and the
/// record's validation error.
pub fn decode_city_pd_detention_record(
    bytes: &[u8],
) -> Result<CityPdDetentionRecord, DetentionRecordError> {
    if bytes.len() > MAX_BYTES {
        return Err(DetentionRecordError::SizeLimit);
    }
    let payload = bytes
        .strip_prefix(CITY_PD_DETENTION_RECORD_DOMAIN_BYTES)
        .and_then(|rest| rest.strip_prefix(&[0]))
        .ok_or(DetentionRecordError::Codec)?;
    let record: CityPdDetentionRecord =
        serde_json::from_slice(payload).map_err(|_| DetentionRecordError::Codec)?;
    if canonical(&record)? != bytes {
        return Err(DetentionRecordError::NonCanonical);
    }
    validate_city_pd_detention_record(&record)?;
    Ok(record)
}
