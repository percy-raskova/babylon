//! The members our strike fund has paid within the year, period by period (ADR348 R5).
//!
//! Strike pay goes only to a member whose hours a strike stopped, so these are people who walked out in the open. The
//! organization's book keeps the payments for a year, so a reopened save names the same people.

use babylon_practice_contract::{
    BenefitKind, OrganizationBook, OrganizationBrought, OrganizationMemberId, OrganizerState,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What the fund paid a member who walked out, in one period.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaidStriker {
    pub member: OrganizationMemberId,
    /// The households the member counts: a slice's own, and one for a whole group.
    pub households: u64,
    pub period: u64,
    #[serde(with = "super::decimal_i128")]
    pub money_micros: i128,
}

/// Everyone the fund paid within the year who is still a member, in member and period order.
pub(super) fn read(state: &OrganizerState) -> Vec<PaidStriker> {
    state.organization.as_ref().map_or_else(Vec::new, of)
}

fn of(book: &OrganizationBook) -> Vec<PaidStriker> {
    let mut paid: BTreeMap<(OrganizationMemberId, u64), i128> = BTreeMap::new();
    let strike_pay = |row: &&OrganizationBrought| row.benefit.kind == BenefitKind::StrikePay;
    for row in book.brought.iter().filter(strike_pay) {
        let sum = paid.entry((row.member, row.benefit.period)).or_default();
        *sum = sum.saturating_add(row.benefit.money_micros);
    }
    paid.into_iter()
        .filter_map(|((member, period), money_micros)| {
            let households = book.roster.member(member)?.slice_households().unwrap_or(1);
            Some(PaidStriker {
                member,
                households,
                period,
                money_micros,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use babylon_practice_contract::{
        BenefitKind, MemberRole, MemberSlice, MembershipBenefit, OrganizationBrought,
        OrganizationMember, OrganizationRoster, SlideRecord,
    };

    /// Two crews at one workplace and our organizer. Only a crew the fund paid is named, once for each period.
    #[test]
    fn a_member_who_drew_no_strike_pay_is_never_named() {
        let crew = |households, invited_period| {
            let slice = MemberSlice {
                site_id: [0x15; 32],
                unit_id: [12; 32],
                households,
                invited_period,
                apart: None,
            };
            OrganizationMember::slice_of(1, [7; 32], slice, invited_period + 1)
        };
        let organizer = OrganizationMember::new(1, [9; 32], 0, MemberRole::Organizer, 4);
        let (paid, stayed) = (crew(3, 1), crew(5, 3));
        let (paid_id, organizer_id) = (paid.id, organizer.id);
        let members = [organizer, paid, stayed]
            .into_iter()
            .map(|member| (member.id, member))
            .collect();
        let pay = |member, period, receipt: u8| OrganizationBrought {
            member,
            benefit: MembershipBenefit {
                source_receipt: [receipt; 32],
                period,
                kind: BenefitKind::StrikePay,
                money_micros: 1,
            },
        };
        let mut book = OrganizationBook {
            roster: OrganizationRoster::new(1, 8, members).expect("the roster"),
            slide_record: SlideRecord::new(),
            agenda: vec![],
            pending_invitations: vec![],
            detentions: vec![],
            cold: vec![],
            brought: vec![],
            contracts: vec![],
            whole_member_workplaces: vec![],
            investigated_workplaces: vec![],
            organizing_demands: vec![],
        };
        assert_eq!(of(&book), []);
        book.brought = vec![pay(paid_id, 6, 1), pay(paid_id, 5, 2), pay(paid_id, 6, 4)];
        let crew = |period, money_micros| PaidStriker {
            member: paid_id,
            households: 3,
            period,
            money_micros,
        };
        assert_eq!(of(&book), [crew(5, 1), crew(6, 2)]);
        // A whole group counts as one household.
        book.brought.push(pay(organizer_id, 5, 3));
        let whole = PaidStriker {
            member: organizer_id,
            households: 1,
            period: 5,
            money_micros: 1,
        };
        assert!(of(&book).contains(&whole));
    }
}
