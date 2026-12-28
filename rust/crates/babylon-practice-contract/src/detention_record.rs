//! City PD's saved detention record (ADR344 R1 and R2, PER-385): the Designed
//! terms of the act, the file of members its leads document, the detention it
//! decided for the next period and the detentions in force.
//!
//! The file is the case source for members, and two things feed it. A monthly
//! meeting that lets loose talk or an unmandated action slide leaves a
//! [`DocumentableLead`], and City PD files each lead it reads. A public-venue
//! record that City PD captured as a case documents each member the
//! organization's roster shows that record to name, by the record's digest or
//! by the organizer receipt the record publishes ([`DocumentedRecord`]).
//! Nothing else documents a member: no rule here weighs a lead or a record,
//! and a member neither names is not in the file.
//!
//! The file is pooled: once the State holds the fusion center and federal
//! charges, the state and federal forces weigh members from it too, and the
//! record keeps each one's watch or decision beside City PD's
//! ([`ForceDetentionChoice`], ADR347 E.1). Detentions by all three forces share
//! the held rows, so a member is held at most once.
//!
//! The canonical bytes are the domain, a zero separator and the record as
//! JSON, as the other City PD contracts are written. A field the forces above
//! City PD add is absent while unused, so a City PD-only record keeps its bytes. A record reads back only
//! through [`validate_city_pd_detention_record`].

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Display, Formatter, Result as FormatResult};

use serde::{Deserialize, Serialize};

use crate::detention;
use crate::state_opponent;
use crate::{
    CityPdConfig, CityPdDecision, CityPdDecisionReceipt, Detention, DetentionDecision,
    DocumentableLead, DocumentedParticipant, DrawOdds, EventCost, EventId, ForceKind,
    LiberalActKind, OrganizationMemberId, ParticipantStanding, RankedParticipant, CITY_PD_MAX_COST,
    CITY_PD_MAX_ROWS, DETENTION_WATCH_PERIODS, PUBLIC_ACT_MEMORY_PERIODS,
};

/// Domain of the detention record's canonical bytes.
pub const CITY_PD_DETENTION_RECORD_DOMAIN_BYTES: &[u8] = b"babylon.city-pd-detention-record.v1";
// A single Wayne case named 188 members. One such case per period over
// 260 periods needs 48,880 (member, record) pairs. Reserve the organizer
// history's row budget for those pairs. The rest still has one MiB.
const MAX_RECORD_NAMES: usize = 65_536;
const BASE_BYTES: usize = 1024 * 1024;
// Two 32-byte arrays, two u64s, JSON field names and a separating comma
// at their longest spelling. Bound the input before deserializing.
const MAX_BYTES: usize = BASE_BYTES + MAX_RECORD_NAMES * 358;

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
    /// The watch is not one this record's file makes, or stands beside a decision.
    Watch,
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

/// The force's paid hours one detention takes under the recommended terms.
///
/// Designed. The Director approved it by card on 2026-12-10 07:27Z: a
/// detention costs 8 force hours at the force's hourly wage, one officer's
/// shift. ADR344 R1 gives the act "a higher Designed cost" than the visit and
/// names no number. A campaign authors the number in its `[city_pd]` content;
/// this constant is the approved value its tests compare that content with.
pub const RECOMMENDED_DETENTION_HOURS: u64 = 8;

/// The periods of a member's lost hours support pays for under the
/// recommended terms.
///
/// Designed, approved by the same card: support is the member's lost hours
/// for one period at their local wage.
pub const RECOMMENDED_SUPPORT_PERIODS: u64 = 1;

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
    /// What the organization pays, for each hour a period the detained member
    /// can give it, to release the member one period early.
    #[serde(with = "crate::state_opponent_decimal")]
    pub support_hourly_micros: i128,
}

impl DetentionTerms {
    /// The terms a campaign's content authors.
    ///
    /// A detention costs the force `force_hours` of its paid hours and those
    /// hours at `force`'s hourly wage. Support costs the organization the
    /// hours the detained member can give it in `support_periods` periods at
    /// `local_hourly_wage_micros`, the hourly wage where the member lives.
    ///
    /// # Errors
    ///
    /// Returns [`DetentionRecordError::Terms`] when a price is negative or
    /// past the largest exact money.
    pub fn priced(
        force: &CityPdConfig,
        force_hours: u64,
        support_periods: u64,
        local_hourly_wage_micros: i128,
    ) -> Result<Self, DetentionRecordError> {
        let money_micros = force
            .hourly_wage_micros
            .checked_mul(i128::from(force_hours))
            .ok_or(DetentionRecordError::Terms)?;
        let support_hourly_micros = local_hourly_wage_micros
            .checked_mul(i128::from(support_periods))
            .ok_or(DetentionRecordError::Terms)?;
        let terms = Self {
            price: EventCost {
                hours: force_hours,
                money_micros,
            },
            support_hourly_micros,
        };
        terms.validate()?;
        Ok(terms)
    }

    /// The recommended terms, which the Director approved by card on
    /// 2026-12-10 07:27Z: [`RECOMMENDED_DETENTION_HOURS`] of the force's paid
    /// hours at its hourly wage, and the member's hours for
    /// [`RECOMMENDED_SUPPORT_PERIODS`] period at `local_hourly_wage_micros`.
    ///
    /// The shipped national campaigns author these numbers in `[city_pd]`.
    ///
    /// # Errors
    ///
    /// Returns [`DetentionRecordError::Terms`] when a price is negative or
    /// past the largest exact money.
    pub fn recommended(
        force: &CityPdConfig,
        local_hourly_wage_micros: i128,
    ) -> Result<Self, DetentionRecordError> {
        Self::priced(
            force,
            RECOMMENDED_DETENTION_HOURS,
            RECOMMENDED_SUPPORT_PERIODS,
            local_hourly_wage_micros,
        )
    }

    /// The price of support for a member who can give `available_hours` a period.
    ///
    /// # Errors
    ///
    /// Returns [`DetentionRecordError::Terms`] when the price overflows or is
    /// past the largest exact money.
    pub fn support_micros(&self, available_hours: u64) -> Result<i128, DetentionRecordError> {
        self.support_hourly_micros
            .checked_mul(i128::from(available_hours))
            .filter(|price| (0..=CITY_PD_MAX_COST).contains(price))
            .ok_or(DetentionRecordError::Terms)
    }

    fn validate(&self) -> Result<(), DetentionRecordError> {
        if (0..=CITY_PD_MAX_COST).contains(&self.price.money_micros)
            && (0..=CITY_PD_MAX_COST).contains(&self.support_hourly_micros)
        {
            Ok(())
        } else {
            Err(DetentionRecordError::Terms)
        }
    }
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

/// One captured public record in City PD's file and a member it names.
///
/// City PD holds the record as a case, and the organization's roster shows
/// the record to name the member: the member is named by the record's digest
/// or by the organizer receipt the record publishes. City PD's file has one
/// row for the member and the record, from the first period both are true.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentedRecord {
    pub member: OrganizationMemberId,
    /// The public record's digest, the source of City PD's case.
    pub record: [u8; 32],
    /// The organization whose roster the member is on.
    pub organization_id: u64,
    /// The period the file gained the row.
    pub acquired_period: u64,
}

/// City PD held off at the close of a period because no member's public acts
/// outrun what watching them yields. It keeps the ranking, with each member's
/// two counts, so the full view can show whom it is watching and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DetentionWatch {
    /// The period at whose close City PD chose to watch.
    pub period: u64,
    /// Everyone City PD could have picked, best-documented first.
    pub ranking: Vec<RankedParticipant>,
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
    /// The member the decision detains, or none where it is not a detention.
    #[must_use]
    pub fn target(&self) -> Option<[u8; 32]> {
        match &self.decision.decision {
            CityPdDecision::Detain(intent) => Some(intent.target_member_id),
            _ => None,
        }
    }

    /// The decision as [`detention::decide_detention`] made it.
    ///
    /// # Errors
    ///
    /// Returns [`DetentionRecordError::Pending`] when the ranking does not hold the member the
    /// decision names.
    pub fn detention_decision(&self) -> Result<DetentionDecision, DetentionRecordError> {
        let target = self
            .target()
            .and_then(|target| self.ranking.iter().find(|row| row.participant_id == target))
            .copied()
            .ok_or(DetentionRecordError::Pending)?;
        Ok(DetentionDecision::Detain {
            target,
            ranking: self.ranking.clone(),
        })
    }
}

/// The body of the decision a detention act names, as City PD's period stores it: the pending
/// detention's own fields, then the odds of each draw its resolution took.
///
/// The fields before `odds` are those of [`PendingDetention`] in its order, and `odds` is not
/// written when empty, so a body with no odds is byte for byte the pending detention.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DetentionDecisionBody {
    /// A [`CityPdDecision::Detain`] receipt.
    pub decision: CityPdDecisionReceipt,
    /// Everyone City PD could have picked, best-documented first.
    pub ranking: Vec<RankedParticipant>,
    /// What the force had left when it decided.
    pub available: EventCost,
    /// The odds of each keyed draw the resolution took, with the outcome drawn (ADR340 D4).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub odds: Vec<DrawOdds>,
}

impl DetentionDecisionBody {
    /// The body of `pending` with the odds of the draws its resolution took.
    #[must_use]
    pub fn new(pending: &PendingDetention, odds: Vec<DrawOdds>) -> Self {
        Self {
            decision: pending.decision.clone(),
            ranking: pending.ranking.clone(),
            available: pending.available,
            odds,
        }
    }

    /// The pending detention the body was written from.
    #[must_use]
    pub fn pending(&self) -> PendingDetention {
        PendingDetention {
            decision: self.decision.clone(),
            ranking: self.ranking.clone(),
            available: self.available,
        }
    }
}

/// The body of the decision a state or federal force's detention act names (ADR347 C.8): the
/// force, then the fields of City PD's [`DetentionDecisionBody`] in their order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ForceDecisionBody {
    /// The force that decided.
    pub force: ForceKind,
    /// A [`CityPdDecision::Detain`] receipt whose actor is the force.
    pub decision: CityPdDecisionReceipt,
    /// Everyone the force could have picked: those no force before it took, best-documented
    /// first.
    pub ranking: Vec<RankedParticipant>,
    /// What the force had left when it decided.
    pub available: EventCost,
    /// The odds of each keyed draw the resolution took, with the outcome drawn (ADR340 D4).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub odds: Vec<DrawOdds>,
}

impl ForceDecisionBody {
    /// The body of `force`'s `pending` detention with the odds of the draws its resolution took.
    #[must_use]
    pub fn new(force: ForceKind, pending: &PendingDetention, odds: Vec<DrawOdds>) -> Self {
        Self {
            force,
            decision: pending.decision.clone(),
            ranking: pending.ranking.clone(),
            available: pending.available,
            odds,
        }
    }

    /// The pending detention the body was written from.
    #[must_use]
    pub fn pending(&self) -> PendingDetention {
        PendingDetention {
            decision: self.decision.clone(),
            ranking: self.ranking.clone(),
            available: self.available,
        }
    }
}

/// What a force above City PD chose at the last close: to watch its candidate, or to detain
/// them in the next period (ADR347 C.4). A force that held for want of anyone or of paid time
/// has no row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ForceDetentionChoice {
    /// The state force or the federal force.
    pub force: ForceKind,
    /// The watch the force chose instead of a detention, if it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watch: Option<DetentionWatch>,
    /// The detention the force decided for the next period, if it did. The receipt's actor is
    /// the force; its campaign, authority and config are those of City PD's register, which
    /// holds the pooled file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<PendingDetention>,
}

/// A detention in force and the raw draw that set its length.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeldDetention {
    pub detention: Detention,
    /// The accepted 64-bit draw under the detention-length stream.
    pub drawn: u64,
    /// The outcome event City PD's period filed when the detention began, which the
    /// organization's support act cites as its cause. None until that period resolves.
    pub outcome_event: Option<EventId>,
}

/// What City PD keeps of its detention act between periods.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CityPdDetentionRecord {
    pub terms: DetentionTerms,
    /// The leads City PD has filed, in (member, kind, evidence) order.
    pub file: Vec<DocumentedLead>,
    /// The captured public records that name a member, in (member, record) order.
    pub records: Vec<DocumentedRecord>,
    /// The watch City PD chose at the last close instead of a detention, if it did.
    pub watch: Option<DetentionWatch>,
    /// The detention decided for the next period, if City PD decided one.
    pub pending: Option<PendingDetention>,
    /// The detentions in force, by any force, in member order; a member is held at most once.
    pub held: Vec<HeldDetention>,
    /// The watch or detention each force above City PD chose at the last close, in force
    /// order; absent when none did (ADR347 E.1).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub forces: Vec<ForceDetentionChoice>,
    /// The members City PD took in an engagement the organization lost (Contact), held apart
    /// from the detentions a force decided, in member order; a member is held at most once
    /// across both lists. Absent, the record's bytes are those it had before Contact existed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub captured: Vec<HeldDetention>,
    /// The period each force first began a detention, by force; absent until one does, so a
    /// record of a campaign no force has detained in keeps its bytes. A held row leaves the
    /// record when its member is free, and the State's tree reads whether the tier below a
    /// node's payer has detained at any close after (the Director's ruling of 2026-12-16), so
    /// the fact is kept here, one period a force.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub first_detentions: BTreeMap<ForceKind, u64>,
}

impl CityPdDetentionRecord {
    /// The record of a campaign that opens with `terms`: nothing filed, decided or in force.
    #[must_use]
    pub const fn opening(terms: DetentionTerms) -> Self {
        Self {
            terms,
            file: Vec::new(),
            records: Vec::new(),
            watch: None,
            pending: None,
            held: Vec::new(),
            forces: Vec::new(),
            captured: Vec::new(),
            first_detentions: BTreeMap::new(),
        }
    }

    /// The forces that began a detention in a period before `period`: those whose detention
    /// the organization has outlasted into `period`, which the State's tree reads when it
    /// decides at the close of `period` (the Director's ruling of 2026-12-16).
    #[must_use]
    pub fn detained_before(&self, period: u64) -> BTreeSet<ForceKind> {
        self.first_detentions
            .iter()
            .filter(|(_, first)| **first < period)
            .map(|(force, _)| *force)
            .collect()
    }

    /// How many members the file names: the known members of City PD's perceived threat (ADR344
    /// R3). The file never drops anyone it has named, so the count never falls (the Director's
    /// ruling of 2026-12-17).
    #[must_use]
    pub fn known_members(&self) -> u64 {
        last_named(&self.file, &self.records).len() as u64
    }
}

/// The period of the newest row of the file that names each member, lead or record.
fn last_named(
    file: &[DocumentedLead],
    records: &[DocumentedRecord],
) -> BTreeMap<OrganizationMemberId, u64> {
    let mut last = BTreeMap::new();
    for (member, period) in file
        .iter()
        .map(|row| (row.lead.member, row.acquired_period))
        .chain(records.iter().map(|row| (row.member, row.acquired_period)))
    {
        last.entry(member)
            .and_modify(|newest: &mut u64| *newest = (*newest).max(period))
            .or_insert(period);
    }
    last
}

/// Whether the forces still pursue someone the file last named in `last` at the close of
/// `period`: named in one of the [`PUBLIC_ACT_MEMORY_PERIODS`] periods that end with `period`,
/// the window the State remembers the organization's public acts over. Pursuit pauses after it;
/// the file keeps every row.
const fn pursued(last: u64, period: u64) -> bool {
    period.saturating_sub(last) < PUBLIC_ACT_MEMORY_PERIODS
}

// Each captured record can name many members. Keep the existing limit on a
// single record and on distinct cases, independently of their accumulated names.
fn names_by_record(
    records: &[DocumentedRecord],
) -> Result<BTreeMap<[u8; 32], Vec<&DocumentedRecord>>, DetentionRecordError> {
    if records.len() > MAX_RECORD_NAMES {
        return Err(DetentionRecordError::SizeLimit);
    }
    let mut named = BTreeMap::<[u8; 32], Vec<&DocumentedRecord>>::new();
    for row in records {
        let group = named.entry(row.record).or_default();
        if group.len() == CITY_PD_MAX_ROWS {
            return Err(DetentionRecordError::SizeLimit);
        }
        group.push(row);
    }
    if named.len() > CITY_PD_MAX_ROWS {
        return Err(DetentionRecordError::SizeLimit);
    }
    Ok(named)
}

/// Count first mentions together (ADR361 R1.1). A later record cannot renew
/// an old tie. Keep only one person's neighbors in memory at a time.
fn add_new_ties(
    records: &[DocumentedRecord],
    members: &mut BTreeMap<[u8; 32], DocumentedParticipant>,
    recent: impl Fn(u64) -> bool,
) -> Result<(), DetentionRecordError> {
    let named = names_by_record(records)?;
    let mut by_member = BTreeMap::<OrganizationMemberId, Vec<&DocumentedRecord>>::new();
    for row in records {
        by_member.entry(row.member).or_default().push(row);
    }
    for (member, rows) in by_member {
        let mut first = BTreeMap::new();
        for row in rows {
            for other in &named[&row.record] {
                if other.member != member {
                    let both = row.acquired_period.max(other.acquired_period);
                    first
                        .entry(other.member)
                        .and_modify(|period: &mut u64| *period = (*period).min(both))
                        .or_insert(both);
                }
            }
        }
        let entry = members
            .get_mut(&member.to_bytes())
            .ok_or(DetentionRecordError::File)?;
        let count = first.values().filter(|&&period| recent(period)).count();
        entry.new_ties = entry
            .new_ties
            .checked_add(count as u64)
            .ok_or(DetentionRecordError::File)?;
    }
    Ok(())
}

/// The members City PD's file documents, one row a member in member order.
///
/// Each lead is one documented tie of the member it names: loose talk is a
/// contact, an action without a decision is a public activity and skipped
/// work, which leaves no lead today, would be a commitment. Each captured
/// public record that names a member is one public activity of theirs. The
/// ranking adds the three with no weights, so a member's count is the number
/// of leads and records that name them. A record the file gained in the
/// [`DETENTION_WATCH_PERIODS`] periods that end with `period` also counts
/// toward the member's recent records. In the same periods the file's new acts
/// of a member are the public activities it filed, and its new ties the
/// contacts and commitments it filed and each person whom a record named beside
/// the member there for the first time, counted once (ADR361 R1.1). `organizer` is the roster identity of
/// the organization's organizer, whom the ranking leaves out.
///
/// Someone the file has named in none of the [`PUBLIC_ACT_MEMORY_PERIODS`]
/// periods that end with `period` is no longer actively pursued and has no row.
/// The file still holds every lead and record on them, and a new one brings them
/// back with all of it (the Director's ruling of 2026-12-17). Someone not among
/// `roster`, the identities on the organization's roster, stands as a former
/// member, whom the ranking weighs after every current member (the Director's
/// ruling of 2026-12-16). With no roster read, everyone named is a member.
///
/// # Errors
///
/// Returns [`DetentionRecordError::File`] when a tie count overflows or
/// [`DetentionRecordError::SizeLimit`] for an oversized history.
pub fn documented_participants(
    file: &[DocumentedLead],
    records: &[DocumentedRecord],
    organizer: Option<[u8; 32]>,
    roster: Option<&BTreeSet<[u8; 32]>>,
    period: u64,
) -> Result<Vec<DocumentedParticipant>, DetentionRecordError> {
    let mut members = BTreeMap::<[u8; 32], DocumentedParticipant>::new();
    let blank = |member: OrganizationMemberId, organization_id| {
        let participant_id = member.to_bytes();
        DocumentedParticipant {
            participant_id,
            organization_id,
            standing: if organizer == Some(participant_id) {
                ParticipantStanding::Organizer
            } else if roster.is_some_and(|roster| !roster.contains(&participant_id)) {
                ParticipantStanding::FormerMember
            } else {
                ParticipantStanding::Member
            },
            contacts: 0,
            commitments: 0,
            public_activities: 0,
            recent_records: 0,
            new_ties: 0,
            new_acts: 0,
        }
    };
    let recent = |acquired: u64| {
        acquired <= period
            && acquired
                .checked_add(DETENTION_WATCH_PERIODS)
                .is_none_or(|end| end > period)
    };
    let add = |count: &mut u64| -> Result<(), DetentionRecordError> {
        *count = count.checked_add(1).ok_or(DetentionRecordError::File)?;
        Ok(())
    };
    for row in file {
        let entry = members
            .entry(row.lead.member.to_bytes())
            .or_insert_with(|| blank(row.lead.member, row.organization_id));
        add(match row.lead.kind {
            LiberalActKind::LooseTalk => &mut entry.contacts,
            LiberalActKind::ActedWithoutDecision => &mut entry.public_activities,
            LiberalActKind::SkippedAssignedWork => &mut entry.commitments,
        })?;
        if recent(row.acquired_period) {
            add(match row.lead.kind {
                LiberalActKind::LooseTalk | LiberalActKind::SkippedAssignedWork => {
                    &mut entry.new_ties
                }
                LiberalActKind::ActedWithoutDecision => &mut entry.new_acts,
            })?;
        }
    }
    for row in records {
        let entry = members
            .entry(row.member.to_bytes())
            .or_insert_with(|| blank(row.member, row.organization_id));
        add(&mut entry.public_activities)?;
        if recent(row.acquired_period) {
            add(&mut entry.recent_records)?;
            add(&mut entry.new_acts)?;
        }
    }
    add_new_ties(records, &mut members, recent)?;
    let last = last_named(file, records);
    Ok(members
        .into_values()
        .filter(|row| {
            last.get(&OrganizationMemberId::from_bytes(row.participant_id))
                .is_some_and(|newest| pursued(*newest, period))
        })
        .collect())
}

/// Whether `ranking` is in City PD's order ([`detention::ranking_order`]): current members
/// first, then most documented ties, then the lower identity, with no identity twice.
fn ranked(ranking: &[RankedParticipant]) -> bool {
    ranking
        .windows(2)
        .all(|pair| detention::ranking_order(&pair[0], &pair[1]) == Ordering::Less)
}

/// Check `kind`'s pending detention. City PD's price is its record's terms; a force above City
/// PD keeps its terms outside the record, so its price is the one its receipt names.
fn validate_pending(
    kind: ForceKind,
    terms_price: Option<EventCost>,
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
    let DetentionDecision::Detain { target, .. } = decision else {
        return Err(E::Pending);
    };
    if pending.ranking.len() > CITY_PD_MAX_ROWS
        || terms_price.is_some_and(|terms| terms != price)
        || pending.available.money_micros < 0
        || pending.available.hours < price.hours
        || pending.available.money_micros < price.money_micros
        || intent.target_member_id != target.participant_id
        || intent.organization_id != target.organization_id
        || intent.ranking_digest
            != detention::force_detention_decision_digest(
                kind,
                &decision,
                pending.available,
                price,
            )
        // A force detains the one its own weighing gives, and only once that is somebody.
        || detention::force_candidate(kind, &pending.ranking) != Some(target)
        || !ranked(&pending.ranking)
    {
        return Err(E::Pending);
    }
    Ok(())
}

/// Check `kind`'s watch: a force watches only while its weighing gives nobody to detain.
fn validate_watch(kind: ForceKind, watch: &DetentionWatch) -> Result<(), DetentionRecordError> {
    if watch.ranking.len() > CITY_PD_MAX_ROWS
        || watch.ranking.is_empty()
        || detention::force_candidate(kind, &watch.ranking).is_some()
        || !ranked(&watch.ranking)
    {
        return Err(DetentionRecordError::Watch);
    }
    Ok(())
}

/// Check the choices of the forces above City PD: one row a force, in force order, each a watch
/// or a decision; and that no two decisions of the close name the same member.
fn validate_forces(record: &CityPdDetentionRecord) -> Result<(), DetentionRecordError> {
    use DetentionRecordError as E;
    if record
        .forces
        .windows(2)
        .any(|pair| pair[0].force >= pair[1].force)
    {
        return Err(E::Pending);
    }
    let mut targets = BTreeSet::new();
    if let Some(pending) = &record.pending {
        targets.insert(pending.target());
    }
    for choice in &record.forces {
        if choice.force == ForceKind::CityPd {
            return Err(E::Pending);
        }
        match (&choice.watch, &choice.pending) {
            (Some(watch), None) => validate_watch(choice.force, watch)?,
            (None, Some(pending)) => {
                validate_pending(choice.force, None, pending)?;
                if !targets.insert(pending.target()) {
                    return Err(E::Pending);
                }
            }
            _ => return Err(E::Pending),
        }
    }
    Ok(())
}

/// Whether a held row is malformed: a zero identity, a length its force's draw cannot give, a
/// release past the last period, support its force does not allow or paid outside the
/// detention, or City PD named where its absence names it.
fn malformed_held(row: &HeldDetention) -> bool {
    let held = &row.detention;
    let kind = held.force_kind();
    held.participant_id == [0; 32]
        || held.organization_id == 0
        || held.force == Some(ForceKind::CityPd)
        || detention::exact_length(kind.longest_detention_periods(), row.drawn)
            != Some(held.periods)
        || held.release_period().is_err()
        || held.supported_at.is_some_and(|meeting| {
            !kind.allows_support()
                || meeting <= held.from_period
                || held
                    .from_period
                    .checked_add(held.periods)
                    .is_none_or(|end| meeting >= end)
        })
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
    terms.validate()?;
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
    names_by_record(&record.records)?;
    if record
        .records
        .iter()
        .any(|row| row.record == [0; 32] || row.organization_id == 0)
        || record
            .records
            .windows(2)
            .any(|pair| (pair[0].member, pair[0].record) >= (pair[1].member, pair[1].record))
    {
        return Err(E::File);
    }
    if let Some(watch) = &record.watch {
        // City PD watches only while the best-documented member still yields records.
        if record.pending.is_some() {
            return Err(E::Watch);
        }
        validate_watch(ForceKind::CityPd, watch)?;
    }
    if let Some(pending) = &record.pending {
        validate_pending(ForceKind::CityPd, Some(terms.price), pending)?;
    }
    validate_forces(record)?;
    if record.held.len() > CITY_PD_MAX_ROWS
        || record.held.iter().any(malformed_held)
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
    if bytes.len() > BASE_BYTES {
        // Charge only the names to history. The empty array's two brackets
        // already belong to the base record.
        let history =
            serde_json::to_vec(&record.records).map_err(|_| DetentionRecordError::Codec)?;
        if bytes.len() > MAX_BYTES || bytes.len() + 2 > BASE_BYTES + history.len() {
            return Err(DetentionRecordError::SizeLimit);
        }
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
    validate_city_pd_detention_record(&record)?;
    if canonical(&record)? != bytes {
        return Err(DetentionRecordError::NonCanonical);
    }
    Ok(record)
}
