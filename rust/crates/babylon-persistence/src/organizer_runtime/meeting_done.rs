//! What the organization's own meeting did in the period that closed: whom it invited and through whom, who
//! answered an invitation, and what became of each member the police held (ADR344 R1, ADR348 R3, ADR360 R3).
//!
//! The meeting's receipt in the organization's journal holds all of it already. The player's news needs it to tell
//! an act that reached people from one that reached nobody.

use babylon_practice_contract::{
    MemberSlice, MembershipDecision, OrganizationMemberId, OrganizerDetentionAnswerBasis,
    OrganizerMeetingReceipt, OrganizerPeriodJournal, OrganizerStrikeTerms,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The households invited at one workplace, and who reached them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvitedThere {
    pub workplace: OrganizerStrikeTerms,
    /// The households our organizer's own contact reached: each took one unit of readiness.
    pub by_contact: u64,
    /// The households our members there reached on their own contact hours.
    pub by_members: u64,
}

/// What the meeting did about one member the police held.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeldMemberAnswer {
    pub member: OrganizationMemberId,
    pub basis: OrganizerDetentionAnswerBasis,
    /// The price of support, paid only where the basis is `Ordered`.
    #[serde(with = "super::decimal_i128")]
    pub support_micros: i128,
    /// The first period the member is free without support.
    pub release_period: u64,
}

/// What the meeting of one period did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeetingDone {
    pub period: u64,
    /// The invitations it sent out at workplaces, in workplace order: each household answers in the next period.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub invited: Vec<InvitedThere>,
    /// The homes it asked through the members' care program (ADR190): those where nobody is paid, and those it carried
    /// whose worker it asked at their workplace.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub asked_at_home: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub asked_for_care: u64,
    /// The households invited a period earlier that said no.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub declined: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub held: Vec<HeldMemberAnswer>,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes the field by reference"
)]
const fn is_zero(count: &u64) -> bool {
    *count == 0
}

/// The households an invitation or a decision is of: those of a slice, or one whole group.
fn households(slice: Option<MemberSlice>) -> u64 {
    slice.map_or(1, |slice| slice.households)
}

/// Whom the meeting invited at each workplace. An invitation names one receipt even where the organizer and the
/// members both reached people there, so the members' own contacts are taken from the sum.
fn invited(receipt: &OrganizerMeetingReceipt) -> Option<Vec<InvitedThere>> {
    let mut all: BTreeMap<_, u64> = BTreeMap::new();
    let met = receipt.invitations.iter().filter(|row| row.care.is_none());
    for slice in met.filter_map(|row| row.slice) {
        let sum = all.entry((slice.site_id, slice.unit_id)).or_default();
        *sum = sum.checked_add(slice.households)?;
    }
    all.into_iter()
        .map(|((site_id, unit_id), reached)| {
            let workplace = OrganizerStrikeTerms { site_id, unit_id };
            let by_members = receipt
                .member_contacts
                .iter()
                .filter(|row| row.workplace == workplace)
                .filter(|row| row.at_work())
                .map(|row| row.households_reached)
                .sum();
            Some(InvitedThere {
                workplace,
                by_contact: reached.checked_sub(by_members)?,
                by_members,
            })
        })
        .collect()
}

fn of(receipt: &OrganizerMeetingReceipt) -> Option<MeetingDone> {
    let declined = receipt
        .membership
        .iter()
        .filter(|row| row.decision == MembershipDecision::Decline)
        .try_fold(0_u64, |sum, row| sum.checked_add(households(row.slice)))?;
    let asked = |at_home: bool| {
        let through_care = receipt.invitations.iter().filter(|row| row.care.is_some());
        through_care
            .filter_map(|row| row.slice)
            .filter(|slice| slice.is_at_home() == at_home)
            .try_fold(0_u64, |sum, slice| sum.checked_add(slice.households))
    };
    let held = receipt
        .detentions
        .iter()
        .map(|row| {
            let held = &row.item.detention;
            Some(HeldMemberAnswer {
                member: OrganizationMemberId::from_bytes(held.participant_id),
                basis: row.basis,
                support_micros: row.item.support_micros,
                release_period: held.from_period.checked_add(held.periods)?,
            })
        })
        .collect::<Option<_>>()?;
    Some(MeetingDone {
        period: receipt.period,
        invited: invited(receipt)?,
        asked_at_home: asked(true)?,
        asked_for_care: asked(false)?,
        declined,
        held,
    })
}

/// What the meeting of `period` did. `None` for a campaign that keeps no organization book, and before its first
/// close.
pub(super) fn read(journal: &OrganizerPeriodJournal, period: u64) -> Option<MeetingDone> {
    let closed = journal.periods.last().filter(|row| row.period == period)?;
    of(closed.meeting.as_ref()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use babylon_practice_contract::{
        Detention, DetentionAgendaItem, DetentionAnswer, EventId, OrganizationInvitation,
        OrganizerDetentionAnswerRow, OrganizerMemberContacts, OrganizerMembershipRow,
    };

    const PLACE: OrganizerStrikeTerms = OrganizerStrikeTerms {
        site_id: [0x15; 32],
        unit_id: [12; 32],
    };

    fn slice(households: u64) -> MemberSlice {
        MemberSlice {
            site_id: PLACE.site_id,
            unit_id: PLACE.unit_id,
            households,
            invited_period: 7,
            apart: None,
        }
    }

    fn receipt() -> OrganizerMeetingReceipt {
        OrganizerMeetingReceipt {
            members_give: Vec::new(),
            hours_left_over: 0,
            receipt_id: [1; 32],
            period: 7,
            decision_digest: [2; 32],
            first_ordinal: 0,
            choices: vec![],
            hours_spent: 0,
            time_use: vec![],
            leads: vec![],
            split_pressures: vec![],
            membership: vec![],
            invitations: vec![],
            assigned_work: vec![],
            acts: vec![],
            detentions: vec![],
            member_contacts: vec![],
            learners: vec![],
            full_time: vec![],
        }
    }

    fn contacts(households_reached: u64, at_doors: bool) -> OrganizerMemberContacts {
        OrganizerMemberContacts {
            workplace: PLACE,
            receipt_id: [4; 32],
            hours: vec![],
            households_reached,
            at_doors,
            at_prison: None,
            on_common_land: false,
            standing: false,
            giving_care: false,
        }
    }

    /// The two groups invited there name one receipt, though the members' own hours reached three of the nine.
    #[test]
    fn the_organizers_invitations_are_told_from_the_members() {
        let mut meeting = receipt();
        meeting.invitations = [(3_u8, 5), (6, 4)]
            .map(|(household, households)| OrganizationInvitation {
                household: [household; 32],
                invited_period: 7,
                reached_by: [9; 32],
                invitation_event: EventId([8; 32]),
                slice: Some(slice(households)),
                care: None,
            })
            .to_vec();
        meeting.member_contacts = vec![contacts(3, false)];
        let there = |by_contact, by_members| {
            vec![InvitedThere {
                workplace: PLACE,
                by_contact,
                by_members,
            }]
        };
        assert_eq!(of(&meeting).expect("the meeting").invited, there(6, 3));
        // Hours given at doors invite nobody at the workplace.
        meeting.member_contacts = vec![contacts(3, true)];
        assert_eq!(of(&meeting).expect("the meeting").invited, there(9, 0));
        meeting.invitations.clear();
        assert_eq!(of(&meeting).expect("the meeting").invited, Vec::new());
    }

    #[test]
    fn those_who_said_no_and_the_support_not_paid_are_kept() {
        let mut meeting = receipt();
        meeting.membership = [
            (Some(slice(4)), MembershipDecision::Decline),
            (None, MembershipDecision::Decline),
            (Some(slice(2)), MembershipDecision::Join),
        ]
        .map(|(slice, decision)| OrganizerMembershipRow {
            would_bring_micros: 0,
            hour_micros: 0,
            hours_given: 0,
            let_down: 0,
            household: [3; 32],
            slice,
            decision,
            decision_receipt: [5; 32],
            prompted_by: EventId([8; 32]),
            pay_per_period_micros: 0,
            brought_micros: 0,
        })
        .to_vec();
        meeting.detentions = vec![OrganizerDetentionAnswerRow {
            item: DetentionAgendaItem {
                detention: Detention {
                    participant_id: [0xa1; 32],
                    organization_id: 90,
                    from_period: 6,
                    periods: 2,
                    supported_at: None,
                    force: None,
                },
                meeting_period: 7,
                support_micros: 40_000_000,
            },
            answer: DetentionAnswer::Absorb,
            basis: OrganizerDetentionAnswerBasis::FundsShort,
        }];
        let done = of(&meeting).expect("the meeting");
        assert_eq!(done.declined, 5);
        assert_eq!(
            done.held,
            [HeldMemberAnswer {
                member: OrganizationMemberId::from_bytes([0xa1; 32]),
                basis: OrganizerDetentionAnswerBasis::FundsShort,
                support_micros: 40_000_000,
                release_period: 8,
            }]
        );
    }
}
