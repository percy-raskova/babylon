//! How a member becomes cadre (ADR503, the Director's pick of 2026-12-25): a year of the organization's own work beside
//! someone who already is one, with a strike or a street fight in it.
//!
//! The organization names one member a period. The organizer and each cadre bring up one member at a time, the longest
//! learning first, and someone who is held neither teaches nor learns. A turn counts when the learner gave the hours the
//! organization assigned, or when the meeting struggled over the ones it skipped; a turn let slide does not. Once the
//! year is worked and a strike or fight was in it, the member is cadre.
//!
//! Whose work a turn was, and what it counted for, is written on the meeting's receipt.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::{
    naming, OrganizationBook, OrganizerConfig, OrganizerEngagementRecord, OrganizerError,
    OrganizerMeetingOrder, OrganizerPeriodJournalEntries, OrganizerRefusal, OrganizerState,
};
use crate::{
    CadreTraining, MemberRole, OrganizationMemberId, OrganizationRoster, CADRE_TRAINING_TURNS,
};

/// What one turn did for one learner, as the meeting's receipt keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizerLearnerTurn {
    /// The learner gave the assigned hours, and the turn counts.
    Worked,
    /// Its household had no hours to give: the next meeting takes that up, and the turn counts if it struggles.
    Skipped,
    /// It is held, so the year waits.
    Held,
    /// Nobody is free to teach it, so the year waits.
    NoTeacher,
}

/// One learner's year after the turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerLearnerRow {
    pub member: OrganizationMemberId,
    /// The crew the member came out of, in the turn it was named out of one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub came_out_of: Option<OrganizationMemberId>,
    pub turn: OrganizerLearnerTurn,
    /// Whether this turn's meeting struggled over work the member had skipped, which makes that turn count.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub struggled: bool,
    /// The turns that count after this one.
    pub turns: u64,
    /// The last period a strike or a street fight had the member in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub struggle: Option<u64>,
    /// Whether the member became cadre as the meeting closed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub became_cadre: bool,
}

/// One cadre as the organizer sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerCadreNotice {
    pub member: OrganizationMemberId,
    /// The period a year of work made it cadre; none for one who was cadre before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<u64>,
}

/// One learner as the organizer sees it: what is still missing before it is cadre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerLearnerNotice {
    pub member: OrganizationMemberId,
    /// The period the organization named the member.
    pub began: u64,
    /// The turns that count so far, of [`CADRE_TRAINING_TURNS`].
    pub turns: u64,
    /// The last period a strike or a street fight had the member in it; none so far.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub struggle: Option<u64>,
    /// What the last turn did for the member.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_turn: Option<OrganizerLearnerTurn>,
}

impl OrganizerLearnerNotice {
    /// The turns still to work.
    #[must_use]
    pub const fn turns_left(&self) -> u64 {
        CADRE_TRAINING_TURNS.saturating_sub(self.turns)
    }
}

/// Whether the organization can name `member` to learn now: a supporter who is not learning, with a place free beside
/// the organizer or a cadre.
#[must_use]
pub fn can_name_learner(roster: &OrganizationRoster, member: OrganizationMemberId) -> bool {
    roster
        .member(member)
        .is_some_and(|row| row.role == MemberRole::Supporter && row.training.is_none())
        && roster.learning().len() < roster.places_to_learn(|_| true)
}

/// The refusal of an order's learner: a campaign with no book, or a member the organization cannot name now.
pub(super) fn order_refusal(
    state: &OrganizerState,
    order: &OrganizerMeetingOrder,
) -> Option<OrganizerRefusal> {
    let member = order.train?;
    let named = state
        .organization
        .as_ref()
        .is_some_and(|book| can_name_learner(&book.roster, member));
    (!named).then_some(OrganizerRefusal::InvalidCommand)
}

/// Who began to learn this period.
#[derive(Clone, Copy)]
pub(super) struct Began {
    pub(super) learner: OrganizationMemberId,
    /// The crew it came out of; none for a member who learns as it is.
    pub(super) crew: Option<OrganizationMemberId>,
}

/// A roster on which the learner the order names begins, with who learns and the crew it came out of. A member who left
/// at this very meeting begins nothing.
pub(super) fn begin(
    roster: OrganizationRoster,
    named: Option<OrganizationMemberId>,
    period: u64,
) -> Result<(OrganizationRoster, Option<Began>), OrganizerError> {
    let Some(named) = named.filter(|named| can_name_learner(&roster, *named)) else {
        return Ok((roster, None));
    };
    let (roster, learner) = roster
        .with_learner(named, period)
        .map_err(|_| OrganizerError::InvalidState)?;
    let began = Began {
        learner,
        crew: (learner != named).then_some(named),
    };
    Ok((roster, Some(began)))
}

/// The learners with a place this period: the longest learning first, one beside the organizer and one beside each
/// cadre, nobody who is held on either side.
pub(super) fn placed(
    roster: &OrganizationRoster,
    held: &BTreeSet<[u8; 32]>,
) -> BTreeSet<OrganizationMemberId> {
    let free = |id: OrganizationMemberId| !held.contains(&id.to_bytes());
    roster
        .learning()
        .into_iter()
        .map(|(member, _)| member.id)
        .filter(|id| free(*id))
        .take(roster.places_to_learn(free))
        .collect()
}

/// Everything one turn did for the learners.
pub(super) struct LearningTurn<'a> {
    pub(super) period: u64,
    pub(super) held: &'a BTreeSet<[u8; 32]>,
    pub(super) began: Option<Began>,
    /// The members who gave all their assigned hours.
    pub(super) worked: &'a BTreeSet<OrganizationMemberId>,
    /// The members whose skipped work the meeting struggled over.
    pub(super) struggled: &'a BTreeSet<OrganizationMemberId>,
    /// The members in a strike this period.
    pub(super) struck: &'a BTreeSet<OrganizationMemberId>,
}

/// Count the turn for every learner, make cadre of each whose year is complete, and say what the turn did.
pub(super) fn count(
    roster: &OrganizationRoster,
    turn: &LearningTurn<'_>,
) -> Result<(OrganizationRoster, Vec<OrganizerLearnerRow>), OrganizerError> {
    let placed = placed(roster, turn.held);
    let mut next = roster.clone();
    let mut rows = Vec::new();
    for (member, _) in roster.learning() {
        let id = member.id;
        let has_place = placed.contains(&id);
        let what = if turn.held.contains(&id.to_bytes()) {
            OrganizerLearnerTurn::Held
        } else if !has_place {
            OrganizerLearnerTurn::NoTeacher
        } else if turn.worked.contains(&id) {
            OrganizerLearnerTurn::Worked
        } else {
            OrganizerLearnerTurn::Skipped
        };
        let struggled = has_place && turn.struggled.contains(&id);
        let mut after = member.training.ok_or(OrganizerError::InvalidState)?;
        let counted = u64::from(what == OrganizerLearnerTurn::Worked) + u64::from(struggled);
        after.turns = (after.turns + counted).min(CADRE_TRAINING_TURNS);
        if turn.struck.contains(&id) {
            after.struggle = Some(turn.period);
        }
        next = next
            .with_training(&BTreeSet::from([id]), turn.period, |training| {
                *training = after;
            })
            .map_err(|_| OrganizerError::InvalidState)?;
        rows.push(OrganizerLearnerRow {
            member: id,
            came_out_of: turn
                .began
                .filter(|began| began.learner == id)
                .and_then(|began| began.crew),
            turn: what,
            struggled,
            turns: after.turns,
            struggle: after.struggle,
            became_cadre: after.is_complete(),
        });
    }
    rows.sort_by_key(|row| row.member);
    Ok((next, rows))
}

/// The members a strike has in it this period: those a call of the period names, and every slice at the workplace of
/// the call that stands after it.
pub(super) fn struck_members(
    config: &OrganizerConfig,
    state: &OrganizerState,
    entries: &OrganizerPeriodJournalEntries,
    roster: &OrganizationRoster,
) -> Result<BTreeSet<OrganizationMemberId>, OrganizerError> {
    let mut struck = naming::named_by_a_strike_call(config, entries, roster)?;
    if let Some(call) = &state.strike_call {
        struck.extend(naming::slices_at_the_strike(config, roster, call.workplace));
    }
    Ok(struck)
}

/// Write a street fight into the year of each learner who was in the hand, and make cadre of each whose year that
/// completes.
pub(super) fn fought(
    book: &mut OrganizationBook,
    record: &OrganizerEngagementRecord,
) -> Result<(), OrganizerError> {
    let hand: BTreeSet<OrganizationMemberId> =
        record.hand.iter().filter_map(|card| card.member).collect();
    book.roster = book
        .roster
        .with_training(&hand, record.period, |training: &mut CadreTraining| {
            training.struggle = Some(record.period);
        })
        .map_err(|_| OrganizerError::InvalidState)?;
    Ok(())
}

/// The learners as the organizer sees them, the longest learning first, each with what the last meeting's receipt says
/// its turn did.
pub(super) fn learner_notices(
    book: &OrganizationBook,
    last: Option<&OrganizerPeriodJournalEntries>,
) -> Vec<OrganizerLearnerNotice> {
    let rows = last
        .and_then(|entries| entries.meeting.as_ref())
        .map_or(&[][..], |meeting| meeting.learners.as_slice());
    book.roster
        .learning()
        .into_iter()
        .map(|(member, training)| OrganizerLearnerNotice {
            member: member.id,
            began: training.began,
            turns: training.turns,
            struggle: training.struggle,
            last_turn: rows
                .iter()
                .find(|row| row.member == member.id)
                .map(|row| row.turn),
        })
        .collect()
}

/// A receipt's learners are in member order, each within the year, and cadre only with the year worked and a strike or
/// fight in it.
pub(super) fn rows_valid(period: u64, rows: &[OrganizerLearnerRow]) -> bool {
    rows.windows(2).all(|pair| pair[0].member < pair[1].member)
        && rows.iter().all(|row| {
            row.turns <= CADRE_TRAINING_TURNS
                && row.struggle.is_none_or(|fought| fought <= period)
                && row.became_cadre == (row.turns == CADRE_TRAINING_TURNS && row.struggle.is_some())
        })
}
