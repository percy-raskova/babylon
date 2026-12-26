//! What each order did, in the order the orders acted (ADR323). Derived: each figure is read from the close.

use super::model::{
    AboveRollsCause, FundPaymentOrder, OffTheJobOrder, OrganizationPaymentOrder, StaffingOrder,
    WageShareOrder,
};
use crate::{
    FinalDemandPrincipalId, GoodId, MaterialCircuitError, ResidentWorkforceAttrition, SiteId,
    StaffingMemberId, StaffingPoolId, StaffingState, UnitId,
};
use babylon_kernel::currency::Currency;
use std::collections::BTreeMap;

/// One receipt of an order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OrderReceipt {
    /// A rate set.
    Rate(RateReceipt),
    /// Hours withheld.
    Withheld(WithheldReceipt),
    /// Hours above the rolls.
    AboveRolls(AboveRollsReceipt),
    /// A floor on the rolls.
    Floor(FloorReceipt),
    /// Persons moved.
    Staffing(StaffingOrderReceipt),
    /// A payment from a fund.
    FundPayment(FundPaymentReceipt),
    /// A share of wages.
    WageShare(WageShareReceipt),
    /// A payment of an organization to an account that is not a household's.
    OrganizationPayment(OrganizationPaymentReceipt),
    /// Goods grown on common land that one household took.
    CommonHarvest(CommonHarvestReceipt),
    /// An organization's people off the job, and their keep.
    OffTheJob(OffTheJobReceipt),
}

/// A rate order applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RateReceipt {
    /// The period.
    pub period: u64,
    /// The workplace.
    pub site_id: SiteId,
    /// Its unit.
    pub unit_id: UnitId,
    /// The rate before.
    pub old_rate: Currency,
    /// The rate after.
    pub new_rate: Currency,
    /// The employment rows changed.
    pub rows: u32,
}

/// Hours a member withheld.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WithheldReceipt {
    /// The period.
    pub period: u64,
    /// The member.
    pub member_id: StaffingMemberId,
    /// Its workplace.
    pub site_id: SiteId,
    /// The household that is paid.
    pub payee: FinalDemandPrincipalId,
    /// The hours the member had on the rolls, less those of people an organization took off the job (ADR505).
    pub rolls_hours: u64,
    /// The hours withheld.
    pub withheld_hours: u64,
}

/// Hours above the rolls. `attended_hours`: the member's attended hours beyond its rolls' hours offered this
/// period (the rolls' hours are attended first): `attended.saturating_sub(capacity - withheld).min(hours)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AboveRollsReceipt {
    /// The period.
    pub period: u64,
    /// The member.
    pub member_id: StaffingMemberId,
    /// Its workplace.
    pub site_id: SiteId,
    /// The household that is paid.
    pub payee: FinalDemandPrincipalId,
    /// The hours ordered.
    pub hours: u64,
    /// The hours attended above the rolls.
    pub attended_hours: u64,
    /// Why.
    pub cause: AboveRollsCause,
}

/// A floor on the rolls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FloorReceipt {
    /// The period.
    pub period: u64,
    /// The pool.
    pub pool_id: StaffingPoolId,
    /// The persons ordered.
    pub persons: u64,
    /// Whether it held.
    pub held: FloorHeld,
    /// The hours the plan paid.
    pub paid_hours: u64,
}

/// Whether a floor held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FloorHeld {
    /// It held.
    Held,
    /// The stop rule's limit was lower.
    GaveWayToStop {
        /// The limit.
        limit: u64,
    },
}

/// `moved`: the persons the order moved (or called back); `displaced`: those it displaced, by member. An order
/// that moves nothing still has its receipt, with `moved: 0`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StaffingOrderReceipt {
    /// The period.
    pub period: u64,
    /// The order.
    pub order: StaffingOrder,
    /// The household of the host's member.
    pub household_id: FinalDemandPrincipalId,
    /// The persons moved.
    pub moved: u64,
    /// The persons displaced, by member.
    pub displaced: Vec<(StaffingMemberId, u64)>,
}

/// A payment from a fund, and where it stands in the period's money transfers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FundPaymentReceipt {
    /// The period.
    pub period: u64,
    /// The order.
    pub order: FundPaymentOrder,
    /// The index of its transfer in the period's `money_transfers`.
    pub transfer_ordinal: u32,
}

/// A payment of an organization to an account that is not a household's, and where it stands in the period's
/// money transfers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrganizationPaymentReceipt {
    /// The period.
    pub period: u64,
    /// The order.
    pub order: OrganizationPaymentOrder,
    /// The index of its transfer in the period's `money_transfers`.
    pub transfer_ordinal: u32,
}

/// What one household took of a harvest from common land (ADR441).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommonHarvestReceipt {
    /// The period.
    pub period: u64,
    /// The household.
    pub household: FinalDemandPrincipalId,
    /// The good.
    pub good_id: GoodId,
    /// Its unit.
    pub unit_id: UnitId,
    /// How much it took, at least one unit.
    pub quantity: u64,
    /// The hours of work in what it took.
    pub hours: u64,
}

/// What the households took of the harvests from common land among the orders of a close, by household, good and
/// unit.
#[must_use]
pub fn common_harvests_of(orders: &[OrderReceipt]) -> Vec<CommonHarvestReceipt> {
    let mut rows: Vec<_> = orders
        .iter()
        .filter_map(|row| match row {
            OrderReceipt::CommonHarvest(harvest) => Some(*harvest),
            _ => None,
        })
        .collect();
    rows.sort_unstable_by_key(|row| (row.household, row.good_id, row.unit_id));
    rows
}

/// An organization's people off the job (ADR505), and where their keep stands in the period's money transfers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OffTheJobReceipt {
    /// The period.
    pub period: u64,
    /// The order.
    pub order: OffTheJobOrder,
    /// The workplace they are off.
    pub site_id: SiteId,
    /// Their household.
    pub household: FinalDemandPrincipalId,
    /// The hours of the member's that they were off the job.
    pub hours: u64,
    /// The index of the keep's transfer in the period's `money_transfers`; none where there was no keep.
    pub transfer_ordinal: Option<u32>,
}

/// Organizations' people off the job among the orders of a close, in the order the close paid their keep
/// (organization and member).
#[must_use]
pub fn off_the_job_of(orders: &[OrderReceipt]) -> Vec<OffTheJobReceipt> {
    orders
        .iter()
        .filter_map(|row| match row {
            OrderReceipt::OffTheJob(fed) => Some(*fed),
            _ => None,
        })
        .collect()
}

/// A share of wages taken. `transfer_ordinal` is `None` when nothing was owed (no pay).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WageShareReceipt {
    /// The period.
    pub period: u64,
    /// The order.
    pub order: WageShareOrder,
    /// The payer's wages of the period net of its wage tax to come.
    pub net_wages: Currency,
    /// What was taken.
    pub amount: Currency,
    /// The index of its transfer, when money moved.
    pub transfer_ordinal: Option<u32>,
}

/// The stop rule (PF2) applies to the workers still on the rolls after the household
/// close. Their withheld hours cannot exceed the hours they still hold. The period's
/// receipts, pay decision and restart test keep the hours actually withheld.
pub(crate) fn withheld_for_staffing(
    receipts: &[OrderReceipt],
    attrition: &[ResidentWorkforceAttrition],
    staffing: &StaffingState,
) -> Result<BTreeMap<SiteId, u64>, MaterialCircuitError> {
    let mut sites = withheld_by_site(receipts)?;
    if sites.is_empty() || attrition.is_empty() {
        return Ok(sites);
    }
    let mut losses = BTreeMap::new();
    for loss in attrition {
        loss.validate()
            .map_err(|_| MaterialCircuitError::PayrollInvariant)?;
        if losses.insert(loss.member_id, loss).is_some() {
            return Err(MaterialCircuitError::PayrollInvariant);
        }
    }
    for receipt in receipts {
        let OrderReceipt::Withheld(row) = receipt else {
            continue;
        };
        let Some(loss) = losses.get(&row.member_id) else {
            continue;
        };
        if loss.employed_removed == 0 {
            continue;
        }
        // The receipt excludes cadre time (ADR505). Dividing it by the whole
        // roster would give a shorter workday and can refuse a valid strike.
        let pools = staffing.pools();
        let index = pools
            .binary_search_by_key(&loss.pool_id, |pool| pool.binding().pool_id())
            .map_err(|_| MaterialCircuitError::PayrollInvariant)?;
        let binding = pools[index].binding();
        let hours = binding.policy().hours_per_person();
        let scheduled = loss
            .opening_employed
            .checked_mul(hours)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        if row.payee != loss.principal_id
            || row.site_id != binding.site_id()
            || row.rolls_hours > scheduled
            || row.withheld_hours > row.rolls_hours
        {
            return Err(MaterialCircuitError::PayrollInvariant);
        }
        // Only the hours still on the job can be withheld. Keep any hours
        // already committed to the organization out of the count.
        let removed_hours = loss
            .employed_removed
            .checked_mul(hours)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let surviving = row.rolls_hours.saturating_sub(removed_hours);
        let excess = row.withheld_hours.saturating_sub(surviving);
        let total = sites
            .get_mut(&row.site_id)
            .ok_or(MaterialCircuitError::PayrollInvariant)?;
        *total = total
            .checked_sub(excess)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    Ok(sites)
}

/// The hours withheld at each workplace in a close's order receipts (PF2): the sum of its `Withheld` receipts.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(crate) fn withheld_by_site(
    receipts: &[OrderReceipt],
) -> Result<BTreeMap<SiteId, u64>, MaterialCircuitError> {
    let mut sites = BTreeMap::new();
    for receipt in receipts {
        if let OrderReceipt::Withheld(row) = receipt {
            let sum: &mut u64 = sites.entry(row.site_id).or_insert(0);
            *sum = sum
                .checked_add(row.withheld_hours)
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
    }
    Ok(sites)
}

#[cfg(test)]
mod tests {
    use super::{withheld_by_site, withheld_for_staffing, OrderReceipt, WithheldReceipt};
    use crate::{
        FinalDemandPrincipalId, MaterialCircuitError, ResidentWorkforceAttrition, SiteId,
        StaffingMemberId, StaffingPolicy, StaffingPoolBinding, StaffingPoolId, StaffingPoolState,
        StaffingState, StaffingWorkSource, UnitId,
    };

    fn survivors(site: SiteId, pool: StaffingPoolId) -> StaffingState {
        let binding = StaffingPoolBinding::try_new(
            pool,
            site,
            UnitId::from_bytes([7; 32]),
            2,
            StaffingPolicy::one_period(10).expect("ten hours"),
            vec![StaffingWorkSource::Maintenance(site)],
        )
        .expect("one workplace");
        let state = StaffingPoolState::try_new(binding, 2, 0, 0).expect("two workers remain");
        StaffingState::try_new(48, vec![state]).expect("one pool")
    }

    #[test]
    fn only_the_member_who_lost_workers_has_fewer_strikers() {
        let site = SiteId::from_bytes([1; 32]);
        let row = WithheldReceipt {
            period: 48,
            site_id: site,
            member_id: StaffingMemberId::from_bytes([2; 32]),
            payee: FinalDemandPrincipalId::from_bytes([3; 32]),
            rolls_hours: 40,
            withheld_hours: 40,
        };
        let other = WithheldReceipt {
            member_id: StaffingMemberId::from_bytes([4; 32]),
            payee: FinalDemandPrincipalId::from_bytes([5; 32]),
            withheld_hours: 10,
            ..row
        };
        let loss = ResidentWorkforceAttrition {
            principal_id: row.payee,
            pool_id: StaffingPoolId::from_bytes([6; 32]),
            member_id: row.member_id,
            opening_employed: 4,
            opening_reserve: 0,
            employed_removed: 2,
            reserve_removed: 0,
        };
        let staffing = survivors(site, loss.pool_id);
        let orders = [OrderReceipt::Withheld(row), OrderReceipt::Withheld(other)];
        let actual = withheld_by_site(&orders).expect("the period's hours");
        let staff = withheld_for_staffing(&orders, std::slice::from_ref(&loss), &staffing)
            .expect("the remaining employees");
        assert_eq!((actual[&site], staff[&site]), (50, 30));
        let partial = [OrderReceipt::Withheld(WithheldReceipt {
            withheld_hours: 15,
            ..row
        })];
        assert_eq!(
            withheld_for_staffing(&partial, std::slice::from_ref(&loss), &staffing)
                .expect("the strike fits the remaining roster")[&site],
            15
        );
        assert_eq!(
            withheld_for_staffing(&orders, &[loss.clone(), loss], &staffing),
            Err(MaterialCircuitError::PayrollInvariant),
            "a member cannot lose its workers twice"
        );
    }

    #[test]
    fn hours_given_to_an_organization_are_never_counted_as_hours_on_strike() {
        let site = SiteId::from_bytes([1; 32]);
        let loss = ResidentWorkforceAttrition {
            principal_id: FinalDemandPrincipalId::from_bytes([3; 32]),
            pool_id: StaffingPoolId::from_bytes([6; 32]),
            member_id: StaffingMemberId::from_bytes([2; 32]),
            opening_employed: 4,
            opening_reserve: 0,
            employed_removed: 2,
            reserve_removed: 0,
        };
        // Four people at ten hours each. One works for the organization, so
        // the original strike receipt covers three people. Two jobs are lost.
        let receipt = |hours| {
            OrderReceipt::Withheld(WithheldReceipt {
                period: 48,
                site_id: site,
                member_id: loss.member_id,
                payee: loss.principal_id,
                rolls_hours: hours,
                withheld_hours: hours,
            })
        };
        let staffing = survivors(site, loss.pool_id);
        let losses = std::slice::from_ref(&loss);
        assert_eq!(
            withheld_for_staffing(&[receipt(41)], losses, &staffing),
            Err(MaterialCircuitError::PayrollInvariant),
            "no more than four ten-hour shifts"
        );
        let wrong_site = survivors(SiteId::from_bytes([8; 32]), loss.pool_id);
        assert_eq!(
            withheld_for_staffing(&[receipt(30)], losses, &wrong_site),
            Err(MaterialCircuitError::PayrollInvariant),
            "another workplace cannot supply the schedule"
        );
        for (on_job, expected) in [(30, 10), (20, 0), (0, 0), (40, 20)] {
            let rows = [receipt(on_job)];
            let kept =
                withheld_for_staffing(&rows, losses, &staffing).expect("valid crew and losses");
            assert_eq!(kept[&site], expected, "{on_job} hours on the job");
            assert_eq!(
                withheld_by_site(&rows).expect("original hours")[&site],
                on_job
            );
        }
    }
}
