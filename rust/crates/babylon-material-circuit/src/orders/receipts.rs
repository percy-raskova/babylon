//! What each order did, in the order the orders acted (ADR323). Derived: each figure is read from the close.

use super::model::{
    AboveRollsCause, FundPaymentOrder, OffTheJobOrder, OrganizationPaymentOrder, StaffingOrder,
    WageShareOrder,
};
use crate::{
    FinalDemandPrincipalId, GoodId, MaterialCircuitError, SiteId, StaffingMemberId, StaffingPoolId,
    UnitId,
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
