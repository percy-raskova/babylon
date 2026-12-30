use super::{HouseholdLifecycleReceipt, ResidentAges};
use crate::{
    AdjustmentReceipt, FinalDemandPrincipalId, JailReceipt, StaffingError, StaffingMemberId,
    StaffingMemberState, StaffingPoolId,
};
use std::collections::{BTreeMap, BTreeSet};
/// The rows of a close that say who went to jail and who came home (ADR493), in the order of the household accounts.
#[must_use]
pub fn jail_rows(adjustments: &[AdjustmentReceipt]) -> Vec<JailReceipt> {
    adjustments
        .iter()
        .filter_map(|row| match row {
            AdjustmentReceipt::Jail(row) => Some(*row),
            _ => None,
        })
        .collect()
}
/// One member's people who left the workforce or joined it at a close: who died, retired or were taken to jail, and who
/// came of age or came home. Whoever joins looks for work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResidentWorkforceAttrition {
    pub principal_id: FinalDemandPrincipalId,
    pub pool_id: StaffingPoolId,
    pub member_id: StaffingMemberId,
    pub opening_employed: u64,
    pub opening_reserve: u64,
    pub employed_removed: u64,
    pub reserve_removed: u64,
    /// More people who came of age (ADR476) or came home from jail or prison (ADR493) than left the people looking for
    /// work: where fewer came, `reserve_removed` holds the rest.
    pub reserve_returned: u64,
}
impl ResidentWorkforceAttrition {
    /// # Errors
    /// Refuses impossible or empty losses.
    pub fn validate(&self) -> Result<(), StaffingError> {
        if self.employed_removed > self.opening_employed
            || self.reserve_removed > self.opening_reserve
            || (self.reserve_removed > 0 && self.reserve_returned > 0)
            || (self.employed_removed == 0
                && self.reserve_removed == 0
                && self.reserve_returned == 0)
        {
            return Err(StaffingError::PopulationInvariant);
        }
        Ok(())
    }
}
/// Bring the graph's memberships to the people of the next opening.
/// Those who retire or die leave the job and reserve stocks in proportion, and whoever an account has no longer among
/// its people of 16 and over leaves them in any case. Those who come of age join the reserve, shared over the account's
/// members by the people each has; nobody starts hired. Of the people taken to jail, those who looked for work
/// leave the reserve and the others leave their jobs; where one of the two runs short the other gives the rest, and
/// whoever is left was in neither.
/// # Errors
/// Refuses repeated members/households, excess initial membership or overflow.
pub fn reconcile_resident_workforce(
    receipts: &[HouseholdLifecycleReceipt],
    jail: &[JailReceipt],
    members: &[(StaffingPoolId, StaffingMemberState)],
) -> Result<Vec<ResidentWorkforceAttrition>, StaffingError> {
    if members.len() > crate::MAX_STAFFING_MEMBERS
        || receipts.len() > crate::MAX_MATERIAL_CIRCUIT_ROWS
    {
        return Err(StaffingError::RowLimit);
    }
    let mut by_household = BTreeMap::<_, Vec<_>>::new();
    let mut seen = BTreeSet::new();
    for (pool, member) in members {
        if !seen.insert(member.binding().member_id()) {
            return Err(StaffingError::DuplicateMember);
        }
        by_household
            .entry(member.binding().household_id())
            .or_default()
            .push((*pool, member));
    }
    let mut loss = Vec::new();
    let mut principals = BTreeSet::new();
    for r in receipts {
        r.validate()
            .map_err(|_| StaffingError::PopulationInvariant)?;
        if !principals.insert(r.principal_id) {
            return Err(StaffingError::DuplicateMember);
        }
        let Some(group) = by_household.get_mut(&r.principal_id) else {
            continue;
        };
        group.sort_unstable_by_key(|(pool, m)| (*pool, m.binding().member_id()));
        let weights: Vec<_> = group
            .iter()
            .flat_map(|(_, m)| [m.employed(), m.reserve()])
            .collect();
        let force = weights.iter().try_fold(0u64, |n, p| {
            n.checked_add(*p).ok_or(StaffingError::Arithmetic)
        })?;
        if force
            > r.opening
                .eligible()
                .map_err(|_| StaffingError::Arithmetic)?
        {
            return Err(StaffingError::PopulationInvariant);
        }
        let before_jail = r
            .before_jail()
            .and_then(ResidentAges::eligible)
            .map_err(|_| StaffingError::Arithmetic)?;
        let gone = r.workforce_left.min(force);
        let excess = force.saturating_sub(before_jail).max(gone);
        let mut removed = crate::staffing::proportional_shares(excess, &weights)?;
        let mut home = 0;
        if let Some(row) = jail.iter().find(|row| row.principal_id == r.principal_id) {
            take_to_jail(row, &weights, &mut removed)?;
            home = row.home;
        }
        let closing = r
            .closing
            .eligible()
            .map_err(|_| StaffingError::Arithmetic)?;
        let staying = force - removed.iter().sum::<u64>();
        let young = r
            .workforce_joined
            .min(closing.saturating_sub(staying).saturating_sub(home));
        let returned = join(home + young, group)?;
        for (at, (pool, m)) in group.iter().enumerate() {
            let row = ResidentWorkforceAttrition {
                principal_id: r.principal_id,
                pool_id: *pool,
                member_id: m.binding().member_id(),
                opening_employed: m.employed(),
                opening_reserve: m.reserve(),
                employed_removed: removed[2 * at],
                reserve_removed: removed[2 * at + 1].saturating_sub(returned[at]),
                reserve_returned: returned[at].saturating_sub(removed[2 * at + 1]),
            };
            if row.validate().is_ok() {
                loss.push(row);
            }
        }
    }
    loss.sort_unstable_by_key(|r| (r.principal_id, r.pool_id, r.member_id));
    Ok(loss)
}

/// Share `people` who begin to look for work over an account's members, by the people each has. An account with nobody
/// left at any workplace has none to look from.
fn join(
    people: u64,
    group: &[(StaffingPoolId, &StaffingMemberState)],
) -> Result<Vec<u64>, StaffingError> {
    let sizes: Vec<_> = group
        .iter()
        .map(|(_, member)| member.employed() + member.reserve())
        .collect();
    if people == 0 || sizes.iter().all(|size| *size == 0) {
        return Ok(vec![0; group.len()]);
    }
    crate::staffing::capped_shares(people, &sizes, &vec![people; sizes.len()])
}

/// Add the people that `row` took to jail to the `removed` of a household account. Both lists hold, for each member in
/// turn, its people at work and its people looking for work.
fn take_to_jail(
    row: &JailReceipt,
    weights: &[u64],
    removed: &mut [u64],
) -> Result<(), StaffingError> {
    let left = |removed: &[u64], first: usize| -> Vec<u64> {
        weights
            .iter()
            .zip(removed)
            .enumerate()
            .map(|(at, (here, gone))| if at % 2 == first { here - gone } else { 0 })
            .collect()
    };
    let total = |rows: &[u64]| rows.iter().sum::<u64>();
    let (at_work, looking) = (left(removed, 0), left(removed, 1));
    let workers = row.taken.saturating_sub(row.idle);
    let reserve = row.looking.min(total(&looking)).min(workers);
    let working = (workers - reserve).min(total(&at_work));
    let rest = (workers - reserve - working).min(total(&looking) - reserve);
    for (count, rows) in [(working, at_work), (reserve + rest, looking)] {
        if count > 0 {
            let shares = crate::staffing::proportional_shares(count, &rows)?;
            for (gone, share) in removed.iter_mut().zip(shares) {
                *gone += share;
            }
        }
    }
    Ok(())
}
