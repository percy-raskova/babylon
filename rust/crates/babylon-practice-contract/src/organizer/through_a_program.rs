//! How people join through the care program that the organization's members run (ADR190 point 2: mutual aid is how "you
//! actually recruit from the masses who are most oppressed").
//!
//! Homes where nobody is paid join where they live, as many as the program could carry if they all went short at once.
//! A home that the program carried and where somebody is paid joins through that worker, at their own workplace. A home
//! that joined where it lives owes no dues, so no price drives it out: it leaves when it went short and the program
//! did not come. Care goes by need and never to members first, so the part of a group's members that leaves is the part
//! of the whole group that was still short.

use std::collections::{BTreeMap, BTreeSet};

use babylon_kernel::shares;

use super::organization::{OrganizationInvitation, OrganizerMemberContacts};
use super::organization_period::{OrganizationPoolFacts, OrganizationWorkplace};
use super::{contract, OrganizerCareTerms, OrganizerConfig, OrganizerError};
use crate::{
    BenefitKind, EventId, MemberRole, MemberSlice, MembershipBenefit, OrganizationMemberId,
    OrganizationRoster,
};

/// What the period's closed receipts show of one household group of the organization's county and its care.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrganizationCareFacts {
    /// The group's principal identity.
    pub household: [u8; 32],
    pub homes: u64,
    /// Those of them where nobody is paid.
    pub unpaid_homes: u64,
    /// The units of care its people need in a period.
    pub needed: u64,
    /// The units they still went without once the paid providers and the program had come.
    pub short: u64,
    /// The units the program gave them.
    pub given: u64,
    /// What a paid provider charges for a unit, in micros.
    pub price_micros: i128,
}

impl OrganizationCareFacts {
    /// The homes whose whole need the program's care came to.
    fn carried(&self) -> Result<u64, OrganizerError> {
        part(self.given, self.homes, self.needed)
    }

    /// What a period's whole care of `homes` of them costs at a paid provider.
    fn worth(&self, homes: u64) -> Result<i128, OrganizerError> {
        let units = part(homes, self.needed, self.homes)?;
        self.price_micros
            .checked_mul(units.into())
            .ok_or(OrganizerError::Arithmetic)
    }
}

/// `amount` times `part` over `whole`, rounded down; nothing of nothing.
fn part(amount: u64, part: u64, whole: u64) -> Result<u64, OrganizerError> {
    let product = u128::from(amount) * u128::from(part);
    u64::try_from(product.checked_div(u128::from(whole)).unwrap_or(0))
        .map_err(|_| OrganizerError::Arithmetic)
}

/// A group, a workplace and a unit, as the roster keys what a group's slices there hold.
type GroupAt = ([u8; 32], [u8; 32], [u8; 32]);

/// What the period's invitations through the program read.
pub(super) struct Asking<'a> {
    pub(super) config: &'a OrganizerConfig,
    pub(super) roster: &'a OrganizationRoster,
    pub(super) workplace: &'a OrganizationWorkplace<'a>,
    /// What the members gave this period, and where.
    pub(super) contacts: &'a [OrganizerMemberContacts],
    /// What the period invites already.
    pub(super) invited: &'a [OrganizationInvitation],
    pub(super) sitting: EventId,
    pub(super) period: u64,
}

impl Asking<'_> {
    /// The invitations the program brings, at home and at work. None where nobody gave care this period.
    pub(super) fn invitations(&self) -> Result<Vec<OrganizationInvitation>, OrganizerError> {
        let care = self.config.organization.and_then(|terms| terms.care);
        let hours = self
            .contacts
            .iter()
            .filter(|row| row.giving_care)
            .try_fold(0_u64, |sum, row| sum.checked_add(row.hours_given()?))
            .ok_or(OrganizerError::Arithmetic)?;
        let Some(care) = care.filter(|_| hours > 0) else {
            return Ok(Vec::new());
        };
        let members = self.roster.shares().ok_or(OrganizerError::Arithmetic)?;
        let mut invited = self.at_home(&care, hours, &members)?;
        invited.extend(self.at_work(&members)?);
        Ok(invited)
    }

    /// Whether `household` is a member whole, or invited whole: nobody of it is asked again.
    fn whole(&self, household: [u8; 32]) -> bool {
        let id = OrganizationMemberId::derive(self.roster.organization(), household);
        self.roster.member(id).is_some()
            || self
                .invited
                .iter()
                .any(|row| row.household == household && row.slice.is_none())
    }

    fn invitation(
        &self,
        household: [u8; 32],
        slice: MemberSlice,
        money_micros: i128,
    ) -> Result<OrganizationInvitation, OrganizerError> {
        let receipt = contract::identity(
            b"babylon.org-care-joins.v1",
            &(
                self.config.campaign_id,
                self.config.controlled_actor_id,
                household,
                slice.site_id,
                slice.unit_id,
                self.period,
            ),
        )?;
        // A home at work weighs the care it got. One at home is asked for the care it can count on from now on.
        let period = self
            .period
            .checked_add(u64::from(slice.is_at_home()))
            .ok_or(OrganizerError::Arithmetic)?;
        Ok(OrganizationInvitation {
            household,
            invited_period: self.period,
            reached_by: receipt,
            invitation_event: self.sitting,
            slice: Some(slice),
            care: Some(MembershipBenefit {
                source_receipt: receipt,
                period,
                kind: BenefitKind::CareGiven,
                money_micros,
            }),
        })
    }

    /// The homes where nobody is paid that there is room for: as many as the hours given this period could carry if
    /// all of them went short together, less those that joined already. Each group gets its part by the homes it has
    /// left to ask.
    fn at_home(
        &self,
        care: &OrganizerCareTerms,
        hours: u64,
        members: &BTreeMap<GroupAt, u64>,
    ) -> Result<Vec<OrganizationInvitation>, OrganizerError> {
        let groups: Vec<_> = self
            .workplace
            .care
            .iter()
            .filter(|row| {
                row.unpaid_homes > 0 && row.price_micros > 0 && !self.whole(row.household)
            })
            .collect();
        let home = MemberSlice::at_home(1, self.period);
        let joined = |household| {
            members
                .get(&(household, home.site_id, home.unit_id))
                .copied()
                .unwrap_or(0)
        };
        let sum = |of: &dyn Fn(&OrganizationCareFacts) -> u64| {
            groups
                .iter()
                .try_fold(0_u64, |sum, row| sum.checked_add(of(row)))
                .ok_or(OrganizerError::Arithmetic)
        };
        let units = care.units_in(hours).ok_or(OrganizerError::Arithmetic)?;
        let room = part(units, sum(&|row| row.homes)?, sum(&|row| row.needed)?)?;
        let left: Vec<u64> = groups
            .iter()
            .map(|row| row.unpaid_homes.saturating_sub(joined(row.household)))
            .collect();
        let all_left = sum(&|row| row.unpaid_homes.saturating_sub(joined(row.household)))?;
        let asked = room
            .saturating_sub(sum(&|row| joined(row.household))?)
            .min(all_left);
        share_out(asked, &left, all_left)?
            .into_iter()
            .zip(groups)
            .filter(|(homes, _)| *homes > 0)
            .map(|(homes, row)| {
                let slice = MemberSlice::at_home(homes, self.period);
                self.invitation(row.household, slice, row.worth(homes)?)
            })
            .filter(|row| row.as_ref().map_or(true, has_worth))
            .collect()
    }

    /// The workers of the homes the program carried, at their own workplaces: each workplace of a group gets its part
    /// by the workers of the group there who are not members.
    fn at_work(
        &self,
        members: &BTreeMap<GroupAt, u64>,
    ) -> Result<Vec<OrganizationInvitation>, OrganizerError> {
        let already: BTreeSet<_> = self
            .invited
            .iter()
            .filter_map(|row| row.slice.map(|at| (row.household, at.site_id, at.unit_id)))
            .collect();
        let mut invited = Vec::new();
        for row in self.workplace.care {
            // Where nobody is paid the home joins as it is.
            if row.unpaid_homes > 0 || row.given == 0 || self.whole(row.household) {
                continue;
            }
            let at = |pool: &OrganizationPoolFacts| (pool.household, pool.site_id, pool.unit_id);
            let places: Vec<_> = self
                .workplace
                .pools
                .iter()
                .filter(|pool| pool.household == row.household && !already.contains(&at(pool)))
                .collect();
            let left: Vec<u64> = places
                .iter()
                .map(|pool| {
                    let there = members.get(&at(pool)).copied().unwrap_or(0);
                    pool.workers.saturating_sub(there)
                })
                .collect();
            let all_left = left
                .iter()
                .try_fold(0_u64, |sum, free| sum.checked_add(*free))
                .ok_or(OrganizerError::Arithmetic)?;
            let asked = row.carried()?.min(all_left);
            for (homes, pool) in share_out(asked, &left, all_left)?
                .into_iter()
                .zip(places)
                .filter(|(homes, _)| *homes > 0)
            {
                let slice = MemberSlice {
                    site_id: pool.site_id,
                    unit_id: pool.unit_id,
                    households: homes,
                    invited_period: self.period,
                    apart: None,
                };
                let asks = self.invitation(row.household, slice, row.worth(homes)?)?;
                invited.extend(Some(asks).filter(has_worth));
            }
        }
        Ok(invited)
    }
}

/// `asked` homes over the parts `left` of `whole`, cumulative floors in their order.
fn share_out(asked: u64, left: &[u64], whole: u64) -> Result<Vec<u64>, OrganizerError> {
    if whole == 0 {
        return Ok(vec![0; left.len()]);
    }
    shares::cumulative_floor_shares(u128::from(asked), left, whole)
        .ok_or(OrganizerError::Arithmetic)?
        .parts
        .into_iter()
        .map(|homes| u64::try_from(homes).map_err(|_| OrganizerError::Arithmetic))
        .collect()
}

/// Whether the care an invitation names comes to any money: an offer of nothing is none.
fn has_worth(invitation: &OrganizationInvitation) -> bool {
    invitation.care.is_some_and(|care| care.money_micros > 0)
}

/// The homes of each member slice that joined where it lives and that were let down this period: of a group's member
/// homes the part of the whole group's need that nobody met, to the nearest home, over its slices in member order.
pub(super) fn let_down(
    roster: &OrganizationRoster,
    care: &[OrganizationCareFacts],
) -> Result<BTreeMap<OrganizationMemberId, u64>, OrganizerError> {
    let mut leaving = BTreeMap::new();
    for row in care.iter().filter(|row| row.short > 0 && row.needed > 0) {
        let homes: Vec<(OrganizationMemberId, u64)> = roster
            .members()
            .filter(|member| {
                member.household == row.household
                    && member.role == MemberRole::Supporter
                    && !member.is_assigned()
            })
            .filter_map(|member| {
                let at_home = member.slice.filter(MemberSlice::is_at_home)?;
                Some((member.id, at_home.households))
            })
            .collect();
        let parts: Vec<u64> = homes.iter().map(|(_, homes)| *homes).collect();
        let all = parts
            .iter()
            .try_fold(0_u64, |sum, homes| sum.checked_add(*homes))
            .ok_or(OrganizerError::Arithmetic)?;
        if all == 0 {
            continue;
        }
        let (short, needed) = (
            u128::from(row.short.min(row.needed)),
            u128::from(row.needed),
        );
        let nearest = (u128::from(all) * short * 2 + needed) / (needed * 2);
        let nearest = u64::try_from(nearest).map_err(|_| OrganizerError::Arithmetic)?;
        for ((member, _), gone) in homes.iter().zip(share_out(nearest, &parts, all)?) {
            if gone > 0 {
                leaving.insert(*member, gone);
            }
        }
    }
    Ok(leaving)
}

/// The member homes that joined where they live, and how many of them leave where people go as short of care as `care`
/// says and nobody of ours comes.
///
/// # Errors
/// `Arithmetic` where a sum does not fit.
pub fn homes_let_down(
    roster: &OrganizationRoster,
    care: &[OrganizationCareFacts],
) -> Result<(u64, u64), OrganizerError> {
    let joined = roster
        .members()
        .filter_map(|member| member.slice.filter(MemberSlice::is_at_home))
        .try_fold(0_u64, |sum, slice| sum.checked_add(slice.households))
        .ok_or(OrganizerError::Arithmetic)?;
    let leaving = let_down(roster, care)?
        .into_values()
        .try_fold(0_u64, u64::checked_add)
        .ok_or(OrganizerError::Arithmetic)?;
    Ok((joined, leaving))
}

/// Whether the care an invitation names is the program's own, for the slice it asks: of the period that asked for a
/// crew at work, and of the next one for homes where nobody is paid, who are asked for nothing else.
pub(super) fn care_is_valid(invitation: &OrganizationInvitation) -> bool {
    let at_home = invitation
        .slice
        .is_some_and(|slice| MemberSlice::is_at_home(&slice));
    invitation.care.map_or(!at_home, |care| {
        invitation.slice.is_some()
            && care.kind == BenefitKind::CareGiven
            && care.money_micros > 0
            && care.source_receipt != [0; 32]
            && invitation.invited_period.checked_add(u64::from(at_home)) == Some(care.period)
    })
}
