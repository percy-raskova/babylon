//! City PD detains a known organizer (ADR344, PER-385).
//!
//! The Director approved `DETAIN_KNOWN_ORGANIZER` on 2026-12-09 (ADR344 R1
//! and R2). City PD may detain only a participant of an organization its own
//! case file documents with an open case. Among those it picks the participant
//! its file links to the most documented ties: contacts, commitments and
//! public activities, counted with no weights between them. Ties in that count
//! go to the lower participant identity, so the choice is exact on replay.
//!
//! A participant's identity is the 32 bytes the organization's member roster
//! gives them. This module takes those bytes as they are and compares them as
//! bytes; it does not derive them.
//!
//! City PD never detains the organization's organizer. The Wayne collective
//! opens with the organizer alone, so detaining the organizer would strip all
//! the player's hours, which the Director did not approve. The file may still
//! document the organizer, as [`ParticipantStanding::Organizer`], but the
//! ranking leaves them out, however well documented they are.
//!
//! City PD weighs an arrest against what watching still brings in (ADR361 R1.1,
//! the Director's choice of 2026-12-23). For each member it reads two sides
//! from its own file, over the last [`DETENTION_WATCH_PERIODS`] periods. The
//! yield is the ties the file first linked through the member: the people named
//! beside them, and their contacts and commitments. The acts are the member's
//! public activities. It detains the first member of its ranking whose acts
//! outrun their yield, and watches while no member's do. Both counts are on
//! every row of the ranking, so god mode can show them.
//!
//! It pays from its own hours and money; with too little of either it holds.
//! A detention lasts one to three periods, drawn the same for everyone from
//! the campaign's seed. While it holds, the participant gives the
//! organization no hours. It reaches the organization as an agenda item at the
//! next monthly meeting, where paying support releases the participant one
//! period early, though never before the meeting itself.
//!
//! A detention also leaves the ties the participant carried cold: for
//! [`COLD_CONTACT_PERIODS`] periods from its start the organization gets no
//! hours through the participant's household for a visit or other practice,
//! though a participant freed sooner does assigned work again.
//!
//! Once the State holds the fusion center and federal charges, the state force
//! and the federal force weigh members too (ADR347 C.4). The forces weigh in
//! [`DETENTION_WEIGHING_ORDER`], highest tier first, and each takes the first
//! member of the ranking no force before it took at that close
//! ([`decide_force_detentions`]). The state force watches while the file still
//! gains records that name its own candidate; the federal force watches while it
//! gains any on any member ([`ForceKind::watches_the_organization`]). Each force draws its lengths from
//! its own stream, one to its longest detention with exact odds
//! ([`draw_force_detention_length`]); a federal detention allows no support.
//!
//! Everything here is a pure value: no graph mutation and no I/O. Lapsing the
//! participant's commitments and withholding the household's hours belong to
//! the organizer's period, which reads [`Detention::holds`] and
//! [`Detention::contacts_cold`].

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::fmt::{Display, Formatter, Result as FormatResult};

use babylon_kernel::content_digest;
use babylon_kernel::opposition::{Pole, Sides};
use babylon_kernel::replay::{ReplayIdentityError, ReplaySeed, ReplaySessionId, RngDomain};
use babylon_kernel::rng::KernelRng;
use serde::{Deserialize, Serialize};

use crate::{
    ActEvents, CausalEvent, CityPdCase, CityPdCaseStatus, DrawOdds, DrawOutcomeOdds, EventActor,
    EventCause, EventCost, EventDraw, EventError, EventId, EventKind, EventPractice, EventTarget,
    ForceKind, GridCell, DETENTION_WEIGHING_ORDER,
};

/// Domain of the content digest that names a detention decision.
pub const DETENTION_DECISION_DOMAIN_BYTES: &[u8] = b"babylon.city-pd-detention-decision.v2";
/// Domain of the digest that names one detention decision in the record of events.
pub const DETENTION_EVENT_DECISION_DOMAIN_BYTES: &[u8] =
    b"babylon.city-pd-detention-event-decision.v1";
/// Replay stream from which a detention's length is drawn.
pub const DETENTION_LENGTH_DOMAIN: &str = "city-pd/detention-length";
/// Name of the length draw in an outcome's draws.
pub const DETENTION_LENGTH_SLOT: &str = "detention-length";
/// The longest detention, in periods (ADR344 R2). The shortest is one.
pub const DETENTION_LONGEST_PERIODS: u64 = 3;
/// How many periods back a force counts what its file gained on a member when
/// it weighs watching that member against detaining them: 3 periods, the
/// period it decides in and the two before it.
///
/// Designed under Amendment AO. It facilitates interesting gameplay: a player
/// who learns that City PD holds off while a member still leads it to new
/// people, and moves on one who acts in public with the same few, can choose
/// who stands in front and with whom. It does not detract from the realism: a
/// force leaves a known member free while watching them still produces
/// intelligence and moves once they only cost it. Making a principled simulation-grade number would be
/// way more effort than the reward: it would need a model of how the force
/// values a record against an arrest, which nothing in the circuit holds.
pub const DETENTION_WATCH_PERIODS: u64 = 3;
/// How many periods a detained participant's contacts and agreements stay
/// quiet, counted from the first period of the detention: 3 periods.
///
/// Designed under Amendment AO. It facilitates interesting gameplay: a raid
/// costs the organization the ties one member carried for a known time, so
/// the player must plan around the gap or spread ties over several members.
/// It does not detract from the realism: people the detained member dealt
/// with keep away for a while after an arrest, even when the member is soon
/// out. Making a principled simulation-grade number would be way more effort
/// than the reward: it would need each contact's own fear and trust modelled
/// per household, where the circuit holds only hours and money.
pub const COLD_CONTACT_PERIODS: u64 = 3;

/// Why a detention value cannot be formed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DetentionError {
    /// The file names one participant twice.
    DuplicateParticipant([u8; 32]),
    /// A count or period overflowed.
    Arithmetic,
    /// Support was already paid for this detention.
    AlreadySupported,
    /// The detention does not hold at the meeting, so there is nothing to shorten.
    NotHeldAtMeeting,
    /// Support has a negative price.
    NegativeSupport,
    /// The force that holds the participant allows no support (ADR347 C.7).
    SupportRefused,
    /// The replay identity cannot key the draw.
    Replay(ReplayIdentityError),
}

impl Display for DetentionError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        write!(f, "City PD detention: {self:?}")
    }
}

impl std::error::Error for DetentionError {}

/// Whether a documented participant is the organization's organizer, another member, or someone
/// who has left it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParticipantStanding {
    /// The organization's organizer, whom City PD never detains.
    Organizer,
    /// Any other member of the organization.
    Member,
    /// Someone the file names who is no longer on the organization's roster. The forces weigh
    /// them after every current member (the Director's ruling of 2026-12-16).
    FormerMember,
}

/// One participant City PD's file documents, with the ties it links to them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocumentedParticipant {
    /// The member identity the organization's roster gives the participant.
    pub participant_id: [u8; 32],
    /// The organization the file places the participant in.
    pub organization_id: u64,
    pub standing: ParticipantStanding,
    pub contacts: u64,
    pub commitments: u64,
    pub public_activities: u64,
    /// How many captured public records newly named the participant in City
    /// PD's file in the last [`DETENTION_WATCH_PERIODS`] periods: what
    /// watching them still yields to a state or federal force.
    pub recent_records: u64,
    /// The ties the file first linked through the participant in the same
    /// periods: people named beside them, contacts and commitments.
    pub new_ties: u64,
    /// The participant's public activities the file documented in the same
    /// periods.
    pub new_acts: u64,
}

/// A participant City PD may detain, with the count that ranks them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RankedParticipant {
    /// The member identity the organization's roster gives the participant.
    pub participant_id: [u8; 32],
    pub organization_id: u64,
    /// Contacts, commitments and public activities together, unweighted.
    pub documented_ties: u64,
    /// The captured public records that newly named the participant in the last
    /// [`DETENTION_WATCH_PERIODS`] periods, what a state or federal force weighs.
    pub recent_records: u64,
    /// What watching the participant still yields City PD: the ties the file first linked
    /// through them in those periods.
    pub new_ties: u64,
    /// The participant's public activities the file documented in those periods.
    pub new_acts: u64,
    /// Whether the participant has left the organization's roster. A current member ranks
    /// before every former one (the Director's ruling of 2026-12-16). Not written when false,
    /// so a ranking of current members keeps its bytes.
    #[serde(default, skip_serializing_if = "is_false")]
    pub former_member: bool,
}

impl RankedParticipant {
    /// City PD's watch against its detain over this participant (ADR361 R1.1): pole A is what
    /// watching still yields, pole B the public acts.
    #[must_use]
    pub const fn watch_against_detain(&self) -> Sides {
        Sides {
            a: self.new_ties as u128,
            b: self.new_acts as u128,
        }
    }

    /// Whether the participant's public acts outrun what watching them yields. One with neither
    /// is watched.
    #[must_use]
    pub fn acts_outrun_yield(&self) -> bool {
        self.watch_against_detain().leading() == Some(Pole::B)
    }
}

#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes the field by reference"
)]
const fn is_false(value: &bool) -> bool {
    !*value
}

/// The order a ranking keeps: every current member before every former one, then most
/// documented ties first, then the lower participant identity, compared as bytes.
#[must_use]
pub fn ranking_order(a: &RankedParticipant, b: &RankedParticipant) -> Ordering {
    a.former_member
        .cmp(&b.former_member)
        .then(b.documented_ties.cmp(&a.documented_ties))
        .then(a.participant_id.cmp(&b.participant_id))
}

/// Every participant City PD may detain, best-documented first.
///
/// Only participants of an organization that is the subject of an open case
/// qualify, and never its organizer. The order is [`ranking_order`]: current
/// members before former ones (the Director's ruling of 2026-12-16), then most
/// documented ties first, then lower participant identity, compared as bytes,
/// which god mode shows as the ranking of whom PD could have picked.
///
/// # Errors
///
/// Returns [`DetentionError::DuplicateParticipant`] when the file names a
/// participant twice, organizers included, or [`DetentionError::Arithmetic`] when a tie count
/// overflows.
pub fn rank_detention_targets(
    cases: &[CityPdCase],
    file: &[DocumentedParticipant],
) -> Result<Vec<RankedParticipant>, DetentionError> {
    let documented: BTreeSet<u64> = cases
        .iter()
        .filter(|case| case.status == CityPdCaseStatus::Open)
        .map(|case| case.subject_id)
        .collect();
    let mut seen = BTreeSet::new();
    let mut ranking = Vec::new();
    for row in file {
        if !seen.insert(row.participant_id) {
            return Err(DetentionError::DuplicateParticipant(row.participant_id));
        }
        if row.standing == ParticipantStanding::Organizer
            || !documented.contains(&row.organization_id)
        {
            continue;
        }
        let documented_ties = row
            .contacts
            .checked_add(row.commitments)
            .and_then(|sum| sum.checked_add(row.public_activities))
            .ok_or(DetentionError::Arithmetic)?;
        ranking.push(RankedParticipant {
            participant_id: row.participant_id,
            organization_id: row.organization_id,
            documented_ties,
            recent_records: row.recent_records,
            new_ties: row.new_ties,
            new_acts: row.new_acts,
            former_member: row.standing == ParticipantStanding::FormerMember,
        });
    }
    ranking.sort_by(ranking_order);
    Ok(ranking)
}

/// Why City PD detains no one this period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetentionHold {
    /// No open case documents an organization with a participant in the file
    /// other than its organizer.
    NoOneDocumented,
    /// Watching still pays: for City PD no participant's acts outrun their yield, and for a
    /// force above it the file still gains records in the last [`DETENTION_WATCH_PERIODS`]
    /// periods.
    Watching,
    /// Its available hours or money do not cover the detention's price.
    CannotPay,
}

/// What City PD decided, with the ranking it decided from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DetentionDecision {
    Hold {
        reason: DetentionHold,
        ranking: Vec<RankedParticipant>,
    },
    Detain {
        target: RankedParticipant,
        ranking: Vec<RankedParticipant>,
    },
}

impl DetentionDecision {
    /// The ranking of whom City PD could have picked.
    #[must_use]
    pub fn ranking(&self) -> &[RankedParticipant] {
        match self {
            Self::Hold { ranking, .. } | Self::Detain { ranking, .. } => ranking,
        }
    }
}

/// Decide whether City PD detains, and whom.
///
/// The caller decides only once the State holds the tree node that opens the
/// act. `price` is the detention's Designed cost in investigator hours and
/// money; `available` is what City PD has this period.
///
/// City PD takes the first participant of its ranking whose public acts outrun
/// what watching them yields. While there is none it holds as
/// [`DetentionHold::Watching`], whatever it could pay. This is [`decide_force_detentions`] with City PD weighing alone.
///
/// # Errors
///
/// Returns the [`DetentionError`] of [`rank_detention_targets`].
pub fn decide_detention(
    cases: &[CityPdCase],
    file: &[DocumentedParticipant],
    available: EventCost,
    price: EventCost,
) -> Result<DetentionDecision, DetentionError> {
    let ranking = rank_detention_targets(cases, file)?;
    Ok(weigh(ForceKind::CityPd, ranking, available, price))
}

/// One force that weighs the organization's members at a close: what it has left of its
/// paid time and what a detention costs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForceWeighing {
    pub kind: ForceKind,
    pub available: EventCost,
    pub price: EventCost,
}

/// What one force decided at a close, with the ranking it weighed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForceDetentionDecision {
    pub kind: ForceKind,
    /// The decision. Its ranking is the participants no force before it took at the close.
    pub decision: DetentionDecision,
}

impl ForceDetentionDecision {
    /// The participant the force took at the close: the one it watches or detains, or None
    /// when it holds for want of anyone or of paid time.
    #[must_use]
    pub fn taken(&self) -> Option<[u8; 32]> {
        match &self.decision {
            DetentionDecision::Detain { target, .. } => Some(target.participant_id),
            DetentionDecision::Hold {
                reason: DetentionHold::Watching,
                ranking,
            } => ranking.first().map(|row| row.participant_id),
            DetentionDecision::Hold { .. } => None,
        }
    }
}

/// Whom `kind` detains out of `ranking` where it can pay, or none while it watches.
///
/// City PD takes the first participant whose acts outrun their yield (ADR361 R1.1). A force above
/// it takes the first of all, once the file has gained no record in the window that names them,
/// or, for a force that watches the organization, that names anyone in `ranking` (ADR347 C.4).
#[must_use]
pub fn force_candidate(
    kind: ForceKind,
    ranking: &[RankedParticipant],
) -> Option<RankedParticipant> {
    if kind == ForceKind::CityPd {
        return ranking.iter().find(|row| row.acts_outrun_yield()).copied();
    }
    let watched = if kind.watches_the_organization() {
        ranking.len()
    } else {
        ranking.len().min(1)
    };
    ranking
        .first()
        .filter(|_| ranking[..watched].iter().all(|row| row.recent_records == 0))
        .copied()
}

/// One force's decision on `ranking`: hold for want of anyone, watch while watching yields,
/// detain when it can pay, and otherwise hold for want of paid time.
fn weigh(
    kind: ForceKind,
    ranking: Vec<RankedParticipant>,
    available: EventCost,
    price: EventCost,
) -> DetentionDecision {
    if ranking.is_empty() {
        return DetentionDecision::Hold {
            reason: DetentionHold::NoOneDocumented,
            ranking,
        };
    }
    let Some(target) = force_candidate(kind, &ranking) else {
        return DetentionDecision::Hold {
            reason: DetentionHold::Watching,
            ranking,
        };
    };
    if available.hours < price.hours || available.money_micros < price.money_micros {
        return DetentionDecision::Hold {
            reason: DetentionHold::CannotPay,
            ranking,
        };
    }
    DetentionDecision::Detain { target, ranking }
}

/// Decide, for each force that weighs at a close, whether it watches, detains or holds, and
/// whom (ADR347 C.4).
///
/// The forces weigh in [`DETENTION_WEIGHING_ORDER`]; a kind `forces` does not name does not
/// weigh, and only its first row weighs for a kind it names twice. All read one ranking, the
/// one [`rank_detention_targets`] makes from the pooled file. Each force's own ranking is that
/// ranking less the participants a force before it took, and its candidate is the first of
/// it. A force takes its candidate when it watches or detains, and takes no one when it holds
/// for want of anyone or of paid time, so the next force may weigh the same candidate.
///
/// With City PD weighing alone, its decision is [`decide_detention`]'s.
///
/// # Errors
///
/// Returns the [`DetentionError`] of [`rank_detention_targets`].
pub fn decide_force_detentions(
    cases: &[CityPdCase],
    file: &[DocumentedParticipant],
    forces: &[ForceWeighing],
) -> Result<Vec<ForceDetentionDecision>, DetentionError> {
    let ranking = rank_detention_targets(cases, file)?;
    let mut taken = BTreeSet::new();
    let mut decisions = Vec::new();
    for kind in DETENTION_WEIGHING_ORDER {
        let Some(force) = forces.iter().find(|force| force.kind == kind) else {
            continue;
        };
        let free = ranking
            .iter()
            .filter(|row| !taken.contains(&row.participant_id))
            .copied()
            .collect();
        let decided = ForceDetentionDecision {
            kind,
            decision: weigh(kind, free, force.available, force.price),
        };
        if let Some(participant) = decided.taken() {
            taken.insert(participant);
        }
        decisions.push(decided);
    }
    Ok(decisions)
}

/// The digest of what City PD decided from: the ranking, what it had and the
/// price, under [`DETENTION_DECISION_DOMAIN_BYTES`]. This is
/// [`force_detention_decision_digest`] of City PD.
///
/// The bytes are, in order:
///
/// 1. the domain and a zero separator;
/// 2. the ranking's length, 8 bytes;
/// 3. for each row, 72 bytes: the participant's 32-byte identity as it is,
///    then 8 bytes each for the organization, the tie count, the recent
///    records, the new ties and the new acts;
/// 4. the available hours, 8 bytes, and money, 16 bytes;
/// 5. the price's hours, 8 bytes, and money, 16 bytes;
/// 6. when any row is a former member, how many are, 8 bytes; a ranking of current members
///    writes nothing here, so it keeps the digest it had before former members ranked last.
///
/// Every integer is big-endian.
#[must_use]
pub fn detention_decision_digest(
    decision: &DetentionDecision,
    available: EventCost,
    price: EventCost,
) -> [u8; 32] {
    force_detention_decision_digest(ForceKind::CityPd, decision, available, price)
}

/// The digest of what `kind` decided from: the bytes of [`detention_decision_digest`], then,
/// for a force above City PD, its [`ForceKind::digest_byte`]. City PD's digest keeps the bytes
/// it had before the other forces, and two forces never share one (ADR347 E.1).
#[must_use]
pub fn force_detention_decision_digest(
    kind: ForceKind,
    decision: &DetentionDecision,
    available: EventCost,
    price: EventCost,
) -> [u8; 32] {
    let mut bytes = Vec::from(DETENTION_DECISION_DOMAIN_BYTES);
    bytes.push(0);
    let ranking = decision.ranking();
    bytes.extend_from_slice(&(ranking.len() as u64).to_be_bytes());
    for row in ranking {
        bytes.extend_from_slice(&row.participant_id);
        bytes.extend_from_slice(&row.organization_id.to_be_bytes());
        bytes.extend_from_slice(&row.documented_ties.to_be_bytes());
        bytes.extend_from_slice(&row.recent_records.to_be_bytes());
        bytes.extend_from_slice(&row.new_ties.to_be_bytes());
        bytes.extend_from_slice(&row.new_acts.to_be_bytes());
    }
    for cost in [available, price] {
        bytes.extend_from_slice(&cost.hours.to_be_bytes());
        bytes.extend_from_slice(&cost.money_micros.to_be_bytes());
    }
    let former = ranking.iter().filter(|row| row.former_member).count() as u64;
    if former > 0 {
        bytes.extend_from_slice(&former.to_be_bytes());
    }
    if let Some(byte) = kind.digest_byte() {
        bytes.push(byte);
    }
    content_digest::sha256_of(&bytes)
}

/// The digest that names one detention decision in the record of events (ADR340): what City PD
/// decided from, its [`detention_decision_digest`] `basis`, and the period `from_period` the
/// detention began, under [`DETENTION_EVENT_DECISION_DOMAIN_BYTES`].
///
/// City PD can decide a second detention of the same member from the same ranking, means and
/// price in a later period. The record keeps one body for each decision it names, so each
/// decision is named with the period it took effect in.
///
/// The bytes are the domain and a zero separator, the basis's 32 bytes, and the period, 8 bytes,
/// big-endian.
#[must_use]
pub fn detention_event_decision_digest(basis: [u8; 32], from_period: u64) -> [u8; 32] {
    let mut bytes = Vec::from(DETENTION_EVENT_DECISION_DOMAIN_BYTES);
    bytes.push(0);
    bytes.extend_from_slice(&basis);
    bytes.extend_from_slice(&from_period.to_be_bytes());
    content_digest::sha256_of(&bytes)
}

/// A detention's drawn length and the raw draw behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DetentionDraw {
    /// One to the force's longest detention, in periods.
    pub periods: u64,
    /// The accepted 64-bit draw, recorded on the outcome.
    pub drawn: u64,
}

/// The length `drawn` gives among `lengths` equally likely lengths, one to `lengths`
/// periods, or None when the draw is refused.
///
/// A draw is `drawn mod lengths + 1`. The values at or above 2^64 − (2^64 mod `lengths`)
/// are refused, so the values accepted are a whole multiple of `lengths` and each length
/// takes the same share of them (ADR347 C.6). For three lengths only `u64::MAX` is refused,
/// which is City PD's draw as it was; for twelve, the four highest values are. No length
/// is drawn among zero.
#[must_use]
pub fn exact_length(lengths: u64, drawn: u64) -> Option<u64> {
    const VALUES: u128 = 1 << 64;
    if lengths == 0 {
        return None;
    }
    let accepted = VALUES - VALUES % u128::from(lengths);
    (u128::from(drawn) < accepted).then(|| drawn % lengths + 1)
}

/// Draw a City PD detention's length, one to three periods with equal chance: the
/// [`draw_force_detention_length`] of City PD.
///
/// # Errors
///
/// Returns [`DetentionError::Replay`] when the replay identity cannot key the
/// stream.
pub fn draw_detention_length(
    session: &ReplaySessionId,
    seed: ReplaySeed,
    period: u64,
    participant_id: [u8; 32],
) -> Result<DetentionDraw, DetentionError> {
    draw_force_detention_length(ForceKind::CityPd, session, seed, period, participant_id)
}

/// Draw the length of a detention by `kind`, one to [`ForceKind::longest_detention_periods`]
/// periods with equal chance.
///
/// The stream is the force's own [`ForceKind::length_domain`], keyed by the session, seed,
/// period and the 32-byte identity of the participant detained, so a replay draws the same
/// length and no two forces share a stream. A value [`exact_length`] refuses is drawn again.
///
/// # Errors
///
/// Returns [`DetentionError::Replay`] when the replay identity cannot key the
/// stream.
pub fn draw_force_detention_length(
    kind: ForceKind,
    session: &ReplaySessionId,
    seed: ReplaySeed,
    period: u64,
    participant_id: [u8; 32],
) -> Result<DetentionDraw, DetentionError> {
    let domain = RngDomain::try_from(kind.length_domain()).map_err(DetentionError::Replay)?;
    let mut rng = KernelRng::for_carrier(session, seed, period, &domain, &participant_id)
        .map_err(DetentionError::Replay)?;
    loop {
        let drawn = rng.next_u64();
        if let Some(periods) = exact_length(kind.longest_detention_periods(), drawn) {
            return Ok(DetentionDraw { periods, drawn });
        }
    }
}

/// The odds a City PD `draw` was taken from: the [`force_detention_length_odds`] of City PD.
#[must_use]
pub fn detention_length_odds(draw: DetentionDraw) -> DrawOdds {
    force_detention_length_odds(ForceKind::CityPd, draw)
}

/// The odds a draw of `kind` was taken from: each length from one to the force's longest
/// detention at one chance in that many, and the length drawn.
///
/// The fraction is exact: [`exact_length`] accepts a whole multiple of the number of
/// lengths, and each length takes the same share of them.
#[must_use]
pub fn force_detention_length_odds(kind: ForceKind, draw: DetentionDraw) -> DrawOdds {
    let lengths = kind.longest_detention_periods();
    DrawOdds {
        slot: DETENTION_LENGTH_SLOT.to_owned(),
        outcomes: (1..=lengths)
            .map(|outcome| DrawOutcomeOdds {
                outcome,
                numerator: 1,
                denominator: lengths,
            })
            .collect(),
        drawn: draw.periods,
    }
}

/// A participant held by City PD, the state force or the federal force.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Detention {
    /// The member identity the organization's roster gives the participant.
    pub participant_id: [u8; 32],
    pub organization_id: u64,
    /// The first period the participant is held.
    pub from_period: u64,
    pub periods: u64,
    /// The meeting period at which support was paid, if it was.
    pub supported_at: Option<u64>,
    /// The force above City PD that holds the participant; absent for City PD, so City PD's
    /// detentions keep their bytes (ADR347 E.1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub force: Option<ForceKind>,
}

impl Detention {
    /// A City PD detention of `target` from `from_period` for the drawn length.
    #[must_use]
    pub const fn new(target: &RankedParticipant, from_period: u64, draw: DetentionDraw) -> Self {
        Self::by(ForceKind::CityPd, target, from_period, draw)
    }

    /// A detention of `target` by `kind` from `from_period` for the drawn length.
    #[must_use]
    pub const fn by(
        kind: ForceKind,
        target: &RankedParticipant,
        from_period: u64,
        draw: DetentionDraw,
    ) -> Self {
        Self {
            participant_id: target.participant_id,
            organization_id: target.organization_id,
            from_period,
            periods: draw.periods,
            supported_at: None,
            force: match kind {
                ForceKind::CityPd => None,
                kind => Some(kind),
            },
        }
    }

    /// The force that holds the participant.
    #[must_use]
    pub const fn force_kind(&self) -> ForceKind {
        match self.force {
            Some(kind) => kind,
            None => ForceKind::CityPd,
        }
    }

    /// The first period the participant is free again.
    ///
    /// # Errors
    ///
    /// Returns [`DetentionError::Arithmetic`] when the period overflows.
    pub fn release_period(&self) -> Result<u64, DetentionError> {
        let drawn = self
            .from_period
            .checked_add(self.periods)
            .ok_or(DetentionError::Arithmetic)?;
        Ok(match self.supported_at {
            Some(meeting) => drawn.saturating_sub(1).max(meeting),
            None => drawn,
        })
    }

    /// Whether the participant is held in `period`.
    ///
    /// # Errors
    ///
    /// Returns [`DetentionError::Arithmetic`] when the period overflows.
    pub fn holds(&self, period: u64) -> Result<bool, DetentionError> {
        Ok(self.from_period <= period && period < self.release_period()?)
    }

    /// Whether the contacts and agreements the participant carried are quiet
    /// in `period`: from the detention's first period for
    /// [`COLD_CONTACT_PERIODS`] periods, however soon the participant is free.
    ///
    /// # Errors
    ///
    /// Returns [`DetentionError::Arithmetic`] when the period overflows.
    pub fn contacts_cold(&self, period: u64) -> Result<bool, DetentionError> {
        let thaw = self
            .from_period
            .checked_add(COLD_CONTACT_PERIODS)
            .ok_or(DetentionError::Arithmetic)?;
        Ok(self.from_period <= period && period < thaw)
    }

    /// The hours the participant gives the organization in `period`: none
    /// while held, otherwise `usual`.
    ///
    /// # Errors
    ///
    /// Returns [`DetentionError::Arithmetic`] when the period overflows.
    pub fn hours_given(&self, period: u64, usual: u64) -> Result<u64, DetentionError> {
        Ok(if self.holds(period)? { 0 } else { usual })
    }
}

/// How the organization answers a detention at its monthly meeting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DetentionAnswer {
    /// Pay support to release the participant one period early.
    PaySupport,
    /// Absorb the loss and pay nothing.
    Absorb,
}

/// A detention on the organization's next monthly meeting agenda.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DetentionAgendaItem {
    pub detention: Detention,
    pub meeting_period: u64,
    /// The Designed price of support, in money.
    #[serde(with = "crate::state_opponent_decimal")]
    pub support_micros: i128,
}

impl DetentionAgendaItem {
    /// The detention after the organization's answer, and what it paid.
    ///
    /// # Errors
    ///
    /// Paying support is refused as [`DetentionError::SupportRefused`] when the
    /// force that holds the participant allows none, as
    /// [`DetentionError::AlreadySupported`] when it was already paid, as
    /// [`DetentionError::NotHeldAtMeeting`] when the participant is not held at
    /// the meeting, and as [`DetentionError::NegativeSupport`] for a negative
    /// price.
    pub fn answer(
        &self,
        answer: DetentionAnswer,
    ) -> Result<(Detention, EventCost), DetentionError> {
        if answer == DetentionAnswer::Absorb {
            return Ok((self.detention, EventCost::default()));
        }
        if !self.detention.force_kind().allows_support() {
            return Err(DetentionError::SupportRefused);
        }
        if self.detention.supported_at.is_some() {
            return Err(DetentionError::AlreadySupported);
        }
        if self.support_micros < 0 {
            return Err(DetentionError::NegativeSupport);
        }
        if !self.detention.holds(self.meeting_period)? {
            return Err(DetentionError::NotHeldAtMeeting);
        }
        let supported = Detention {
            supported_at: Some(self.meeting_period),
            ..self.detention
        };
        let paid = EventCost {
            hours: 0,
            money_micros: self.support_micros,
        };
        Ok((supported, paid))
    }
}

/// What the force had available and what the detention cost it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DetentionPayment {
    pub available: EventCost,
    pub price: EventCost,
}

/// A force's detention act and its outcome, or None when it holds.
///
/// The force is the one `detention` names. The act's actor is that force's
/// State apparatus `pd_actor_id`; it files in the tree node `node` that opened
/// it, spends `price`, and its one cause is the decision, named by
/// [`detention_event_decision_digest`] from the force's
/// [`force_detention_decision_digest`] and the period the detention began. The
/// outcome writes whom it detained and for how long under the force's
/// [`ForceKind::write_prefix`], naming the participant by their identity in
/// lowercase hex, and records the length draw. City PD's acts keep the bytes
/// they had before the other forces.
///
/// # Errors
///
/// Returns [`EventError::InputMismatch`] when `detention` is not of the
/// decision's target, or [`EventError::Arithmetic`] when `ordinal` is the
/// last one.
pub fn detention_events(
    decision: &DetentionDecision,
    detention: &Detention,
    draw: DetentionDraw,
    pd_actor_id: u64,
    node: [u8; 32],
    payment: DetentionPayment,
    ordinal: u32,
) -> Result<Option<ActEvents>, EventError> {
    let DetentionPayment { available, price } = payment;
    let DetentionDecision::Detain { target, .. } = decision else {
        return Ok(None);
    };
    if target.participant_id != detention.participant_id
        || target.organization_id != detention.organization_id
        || draw.periods != detention.periods
    {
        return Err(EventError::InputMismatch);
    }
    let act = CausalEvent {
        kind: EventKind::Act,
        actor: Some(EventActor::StateApparatus(pd_actor_id)),
        cell: None,
        practice: Some(EventPractice::TreeNode(node)),
        target: Some(member_target(detention)),
        site: None,
        causes: vec![EventCause::Decision(detention_event_decision_digest(
            force_detention_decision_digest(detention.force_kind(), decision, available, price),
            detention.from_period,
        ))],
        draws: vec![],
        writes: vec![],
        cost: price,
        period: detention.from_period,
        ordinal,
    };
    let outcome = CausalEvent {
        kind: EventKind::Outcome,
        actor: None,
        cell: None,
        practice: None,
        target: None,
        site: None,
        causes: vec![EventCause::Event(act.event_id())],
        draws: vec![EventDraw {
            slot: DETENTION_LENGTH_SLOT.to_owned(),
            value: draw.drawn,
        }],
        writes: vec![format!(
            "{}/detained/{}/{}-periods",
            detention.force_kind().write_prefix(),
            participant_hex(&detention.participant_id),
            detention.periods
        )],
        cost: EventCost::default(),
        period: detention.from_period,
        ordinal: ordinal.checked_add(1).ok_or(EventError::Arithmetic)?,
    };
    Ok(Some(ActEvents {
        act,
        outcome: Some(outcome),
    }))
}

/// The organization's act of paying support, caused by the detention's
/// outcome, or None when it absorbed the loss.
///
/// It files in the manage-resources row's organization column, as the
/// organization spends from its own account for one of its own. Its write
/// names the participant by their identity in lowercase hex.
#[must_use]
pub fn support_event(
    item: &DetentionAgendaItem,
    answer: DetentionAnswer,
    detention_outcome: EventId,
    ordinal: u32,
) -> Option<CausalEvent> {
    (answer == DetentionAnswer::PaySupport).then(|| CausalEvent {
        kind: EventKind::Act,
        actor: Some(EventActor::Organization(item.detention.organization_id)),
        cell: Some(GridCell {
            row: GridCell::ROW_MANAGE_RESOURCES,
            column: GridCell::COLUMN_ORGANIZATION,
        }),
        practice: None,
        target: Some(member_target(&item.detention)),
        site: None,
        causes: vec![EventCause::Event(detention_outcome)],
        draws: vec![],
        writes: vec![format!(
            "organization/support-paid/{}",
            participant_hex(&item.detention.participant_id)
        )],
        cost: EventCost {
            hours: 0,
            money_micros: item.support_micros,
        },
        period: item.meeting_period,
        ordinal,
    })
}

/// The member a detention holds.
const fn member_target(detention: &Detention) -> EventTarget {
    EventTarget::Member {
        organization: detention.organization_id,
        member: detention.participant_id,
    }
}

/// A participant's identity as 64 lowercase hex digits.
fn participant_hex(participant_id: &[u8; 32]) -> String {
    use std::fmt::Write;

    let mut hex = String::with_capacity(participant_id.len() * 2);
    for byte in participant_id {
        // Writing to a String cannot fail.
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}
