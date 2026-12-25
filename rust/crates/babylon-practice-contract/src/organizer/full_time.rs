//! Cadre who live off the organization (ADR505, the Director's pick of 2026-12-25, "Full-time cadre").
//!
//! The organization takes a cadre off the job. From the next period on they give it the hours they had there, and it
//! pays their household what those hours earned, from the account that pays strikers. The first of those hours are the
//! ones it assigns any cadre, and the rest meet people where their crew works, or go wherever the members' hours are
//! sent.
//!
//! The keep is still paid while a force holds them, for no hours. A period in which the account can't cover it ends the
//! arrangement: they look for work, as they do when the organization sends them back, and are on the job again the
//! period after. They stay cadre through all of it.
//!
//! What a period paid and which hours were off the job come from the close's own receipts.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{
    nonnegative_decimal_i128, OrganizationSliceFacts, OrganizerMeetingOrder,
    OrganizerPeriodJournalEntries, OrganizerRefusal, OrganizerState,
};
use crate::{MemberRole, OffTheJob, OrganizationMember, OrganizationMemberId, OrganizationRoster};

/// What the closed period's receipts show of one member off the job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrganizationOffTheJobFacts {
    /// The hours on the rolls at their workplace that they did not work.
    pub hours: u64,
    /// The keep the organization paid their household at the period's opening, in micros; nothing where they were
    /// looking for work.
    pub keep_micros: i128,
}

/// What a period off the job was, as the meeting's receipt keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizerFullTimeTurn {
    /// They were paid their keep and gave the organization the job's hours.
    Worked,
    /// They were paid their keep while a force held them, and gave no hours.
    Held,
    /// The account couldn't cover the keep. They looked for work and are on the job again from the next period.
    MoneyRanOut,
    /// The organization had sent them back. They looked for work and are on the job again from the next period.
    LookedForWork,
    /// Their workplace has nobody of their group on its rolls any more, so there were no hours to pay for.
    NoPlace,
}

/// One member's period off the job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerFullTimeRow {
    pub member: OrganizationMemberId,
    pub turn: OrganizerFullTimeTurn,
    /// The hours off the job.
    pub hours: u64,
    /// The keep paid, in micros.
    #[serde(with = "nonnegative_decimal_i128")]
    pub keep_micros: i128,
}

/// One cadre who is off the job, or was in the period that closed, as the organizer sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerFullTimeNotice {
    pub member: OrganizationMemberId,
    /// Whether they work for the organization or look for work in the period that opens, and the first period of it;
    /// none for one who is on the job again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub now: Option<OffTheJob>,
    /// What the period that closed was for them, where they were off the job in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<OrganizerFullTimeRow>,
}

/// What the job of one cadre gives them in a period: what the organization pays to have those hours (ADR505).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerCadreJob {
    pub member: OrganizationMemberId,
    /// The hours a period one of their group has on the rolls at their workplace.
    pub hours: u64,
    /// What those hours earn at the rate there, in micros.
    #[serde(with = "nonnegative_decimal_i128")]
    pub earns_micros: i128,
}

/// Whether the organization can take `member` off the job now: a cadre who came out of a crew and is on the job.
#[must_use]
pub fn can_go_full_time(roster: &OrganizationRoster, member: OrganizationMemberId) -> bool {
    roster.member(member).is_some_and(|row| {
        row.role == MemberRole::Cadre
            && row.slice_households() == Some(1)
            && row.off_the_job.is_none()
    })
}

/// Whether the organization can send `member` back to work now: one who works for it full time.
#[must_use]
pub fn can_go_back_to_work(roster: &OrganizationRoster, member: OrganizationMemberId) -> bool {
    roster
        .member(member)
        .is_some_and(|row| matches!(row.off_the_job, Some(OffTheJob::FullTime { .. })))
}

/// The refusal of an order that takes off the job or sends back someone it cannot.
pub(super) fn order_refusal(
    state: &OrganizerState,
    order: &OrganizerMeetingOrder,
) -> Option<OrganizerRefusal> {
    if order.full_time.is_empty() && order.back_to_work.is_empty() {
        return None;
    }
    let Some(book) = &state.organization else {
        return Some(OrganizerRefusal::InvalidCommand);
    };
    let possible = order
        .full_time
        .iter()
        .all(|member| can_go_full_time(&book.roster, *member))
        && order
            .back_to_work
            .iter()
            .all(|member| can_go_back_to_work(&book.roster, *member));
    (!possible).then_some(OrganizerRefusal::InvalidCommand)
}

/// The hours each cadre who worked for the organization full time gave it, from the period's rows.
pub(super) fn hours_given(rows: &[OrganizerFullTimeRow]) -> BTreeMap<OrganizationMemberId, u64> {
    rows.iter()
        .filter(|row| row.turn == OrganizerFullTimeTurn::Worked)
        .map(|row| (row.member, row.hours))
        .collect()
}

/// What `period` was for each member off the job in it, in member order.
pub(super) fn rows(
    roster: &OrganizationRoster,
    facts: &[OrganizationSliceFacts],
    held: &BTreeSet<[u8; 32]>,
    period: u64,
) -> Vec<OrganizerFullTimeRow> {
    let of = |member: &OrganizationMember| {
        let now = member.off_the_job.filter(|now| now.since() <= period)?;
        let shown = facts
            .iter()
            .find(|row| row.member == member.id)
            .and_then(|row| row.off_the_job);
        let turn = match (now, shown) {
            (_, None) => OrganizerFullTimeTurn::NoPlace,
            (OffTheJob::Looking { .. }, Some(_)) => OrganizerFullTimeTurn::LookedForWork,
            (OffTheJob::FullTime { .. }, Some(shown)) if shown.keep_micros <= 0 => {
                OrganizerFullTimeTurn::MoneyRanOut
            }
            (OffTheJob::FullTime { .. }, Some(_)) if held.contains(&member.id.to_bytes()) => {
                OrganizerFullTimeTurn::Held
            }
            (OffTheJob::FullTime { .. }, Some(_)) => OrganizerFullTimeTurn::Worked,
        };
        Some(OrganizerFullTimeRow {
            member: member.id,
            turn,
            hours: shown.map_or(0, |shown| shown.hours),
            keep_micros: shown.map_or(0, |shown| shown.keep_micros),
        })
    };
    roster.members().filter_map(of).collect()
}

/// Who is off the job in the period after `period`: those whose keep was not paid in it are on the job
/// again, those `order` sends back look for work, and those it takes off begin.
pub(super) fn next(
    roster: &OrganizationRoster,
    rows: &[OrganizerFullTimeRow],
    order: Option<&OrganizerMeetingOrder>,
    next_period: u64,
) -> OrganizationRoster {
    let mut changes: BTreeMap<OrganizationMemberId, Option<OffTheJob>> = rows
        .iter()
        .filter(|row| {
            !matches!(
                row.turn,
                OrganizerFullTimeTurn::Worked | OrganizerFullTimeTurn::Held
            )
        })
        .map(|row| (row.member, None))
        .collect();
    if let Some(order) = order {
        for member in &order.back_to_work {
            changes
                .entry(*member)
                .or_insert(Some(OffTheJob::Looking { since: next_period }));
        }
        // Whoever ran out of money or was sent back this period is not taken off the job again in it.
        for member in &order.full_time {
            if can_go_full_time(roster, *member) {
                changes.insert(*member, Some(OffTheJob::FullTime { since: next_period }));
            }
        }
    }
    roster.with_off_the_job(&changes)
}

/// The cadre off the job, and those on it again who were off it in the period `last` closed, as the organizer sees them,
/// in member order.
pub(super) fn notices(
    roster: &OrganizationRoster,
    last: Option<&OrganizerPeriodJournalEntries>,
) -> Vec<OrganizerFullTimeNotice> {
    let rows = last
        .and_then(|entries| entries.meeting.as_ref())
        .map_or(&[][..], |meeting| meeting.full_time.as_slice());
    roster
        .members()
        .filter_map(|member| {
            let last = rows.iter().find(|row| row.member == member.id).copied();
            (member.off_the_job.is_some() || last.is_some()).then_some(OrganizerFullTimeNotice {
                member: member.id,
                now: member.off_the_job,
                last,
            })
        })
        .collect()
}

/// A receipt's rows are in member order, and a keep was paid exactly where they worked or were held.
pub(super) fn rows_valid(rows: &[OrganizerFullTimeRow]) -> bool {
    rows.windows(2).all(|pair| pair[0].member < pair[1].member)
        && rows.iter().all(|row| {
            let paid = matches!(
                row.turn,
                OrganizerFullTimeTurn::Worked | OrganizerFullTimeTurn::Held
            );
            let on_the_rolls = row.turn != OrganizerFullTimeTurn::NoPlace;
            (row.keep_micros > 0) == paid && (row.hours > 0) == on_the_rolls
        })
}
