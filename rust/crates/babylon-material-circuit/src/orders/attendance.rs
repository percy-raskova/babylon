//! What the orders change in the funded attendance: the hours each member offers and the least hours a plan pays.

use super::model::PeriodOrders;
use super::receipts::{OrderReceipt, WithheldReceipt};
use crate::{
    CircuitAccounting, MaterialCircuitError, MaterialCircuitState, SiteId, StaffingMemberId, UnitId,
};
use std::collections::BTreeMap;

/// `floor(capacity * share_bps / 10_000)`, in u128. Designed (PF2, call 8): whole hours, rounded down.
///
/// # Errors
/// `Arithmetic` when the result does not fit.
pub(crate) fn withheld_hours(capacity: u64, share_bps: u16) -> Result<u64, MaterialCircuitError> {
    let hours = u128::from(capacity)
        .checked_mul(u128::from(share_bps))
        .ok_or(MaterialCircuitError::Arithmetic)?
        / 10_000;
    u64::try_from(hours).map_err(|_| MaterialCircuitError::Arithmetic)
}

/// The hours each workplace whose people withheld hours had on its rolls as the period opened, and the hours it
/// kept (PF2): every member it employs counted at its rolls' hours, but for those of people an organization feeds off
/// the job (ADR505), less the hours its `Withheld` receipts take.
/// Only a workplace with hours withheld has a row: `(kept, rolls)`. Read before attendance changes the rows.
///
/// # Errors
/// `Arithmetic` on overflow; `PayrollInvariant` without monetary accounting where hours were withheld.
pub(crate) fn kept_hours_by_site(
    state: &MaterialCircuitState,
    receipts: &[OrderReceipt],
) -> Result<BTreeMap<SiteId, (u64, u64)>, MaterialCircuitError> {
    let withheld = super::receipts::withheld_by_site(receipts)?;
    if withheld.values().all(|hours| *hours == 0) {
        return Ok(BTreeMap::new());
    }
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Err(MaterialCircuitError::PayrollInvariant);
    };
    let site_of: BTreeMap<StaffingMemberId, SiteId> = economy
        .employment
        .iter()
        .map(|terms| (terms.member_id, terms.site_id))
        .collect();
    let mut rolls: BTreeMap<SiteId, u64> = BTreeMap::new();
    for row in economy
        .member_labor
        .iter()
        .filter(|row| row.period == state.period)
    {
        let Some(site) = site_of.get(&row.member_id) else {
            continue;
        };
        if withheld.contains_key(site) {
            let sum = rolls.entry(*site).or_insert(0);
            *sum = sum
                .checked_add(row.available_hours)
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
    }
    for receipt in receipts {
        if let OrderReceipt::OffTheJob(fed) = receipt {
            if let Some(sum) = rolls.get_mut(&fed.site_id) {
                *sum = sum.saturating_sub(fed.hours);
            }
        }
    }
    withheld
        .into_iter()
        .filter(|(_, hours)| *hours > 0)
        .map(|(site, hours)| {
            let on_rolls = rolls.get(&site).copied().unwrap_or(0).max(hours);
            Ok((site, (on_rolls - hours, on_rolls)))
        })
        .collect()
}

/// What the orders of the period ask of the attendance close.
pub(crate) struct OrderedHours {
    withheld_bps: BTreeMap<StaffingMemberId, u16>,
    withheld_exact: BTreeMap<StaffingMemberId, u64>,
    /// The hours of people an organization took off the job (ADR505).
    off_the_job: BTreeMap<StaffingMemberId, u64>,
    above: BTreeMap<StaffingMemberId, u64>,
    paid_floor: BTreeMap<(SiteId, UnitId), u64>,
}

impl OrderedHours {
    /// No order: every member offers its capacity and no plan has a floor.
    pub(crate) const fn none() -> Self {
        Self {
            withheld_bps: BTreeMap::new(),
            withheld_exact: BTreeMap::new(),
            off_the_job: BTreeMap::new(),
            above: BTreeMap::new(),
            paid_floor: BTreeMap::new(),
        }
    }

    /// The orders' withheld shares and exact hours withheld (PF2, ADR348); hours above the rolls and floors stay
    /// empty until they are built.
    pub(crate) fn of(orders: &PeriodOrders) -> Self {
        Self {
            withheld_bps: orders
                .withheld
                .iter()
                .map(|order| (order.member_id, order.share_bps))
                .collect(),
            withheld_exact: orders
                .withheld_hours
                .iter()
                .map(|order| (order.member_id, order.hours))
                .collect(),
            off_the_job: orders
                .off_the_job
                .iter()
                .fold(BTreeMap::new(), |mut off, order| {
                    let hours: &mut u64 = off.entry(order.member_id).or_insert(0);
                    *hours = hours.saturating_add(order.hours);
                    off
                }),
            above: BTreeMap::new(),
            paid_floor: BTreeMap::new(),
        }
    }

    /// The hours of `capacity` left to the member's people who are on the job: all but those an organization feeds.
    pub(crate) fn on_the_job(&self, member: StaffingMemberId, capacity: u64) -> u64 {
        capacity.saturating_sub(self.off_the_job.get(&member).copied().unwrap_or(0))
    }

    /// The hours of `capacity` the member withholds: its share of those of its people on the job, or the hours
    /// ordered and never more.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub(crate) fn withheld(
        &self,
        member: StaffingMemberId,
        capacity: u64,
    ) -> Result<u64, MaterialCircuitError> {
        let capacity = self.on_the_job(member, capacity);
        match (
            self.withheld_bps.get(&member),
            self.withheld_exact.get(&member),
        ) {
            (Some(bps), _) => withheld_hours(capacity, *bps),
            (None, Some(hours)) => Ok((*hours).min(capacity)),
            (None, None) => Ok(0),
        }
    }

    /// `capacity - off the job - withheld + above` of the member.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub(crate) fn offered(
        &self,
        member: StaffingMemberId,
        capacity: u64,
    ) -> Result<u64, MaterialCircuitError> {
        let withheld = self.withheld(member, capacity)?;
        let above = self.above.get(&member).copied().unwrap_or(0);
        self.on_the_job(member, capacity)
            .checked_sub(withheld)
            .and_then(|kept| kept.checked_add(above))
            .ok_or(MaterialCircuitError::Arithmetic)
    }

    /// The least hours the `(site, unit)` plans to pay this period; 0 when no floor.
    pub(crate) fn paid_floor(&self, site: SiteId, unit: UnitId) -> u64 {
        self.paid_floor.get(&(site, unit)).copied().unwrap_or(0)
    }
}

/// One receipt per withheld order, of either kind, in member order: the member's hours on the rolls this period (its
/// labor row, read before the close changes anything) and the hours withheld of them. The orders were validated:
/// every member has terms, and none is in both lists.
///
/// # Errors
/// `PayrollInvariant` for a member with no terms or no labor row of the period; `Arithmetic` on overflow.
pub(crate) fn withheld_receipts(
    state: &MaterialCircuitState,
    orders: &PeriodOrders,
) -> Result<Vec<OrderReceipt>, MaterialCircuitError> {
    if orders.withheld.is_empty() && orders.withheld_hours.is_empty() {
        return Ok(Vec::new());
    }
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Err(MaterialCircuitError::PayrollInvariant);
    };
    let rolls: BTreeMap<StaffingMemberId, u64> = economy
        .member_labor
        .iter()
        .filter(|row| row.period == state.period)
        .map(|row| (row.member_id, row.available_hours))
        .collect();
    let ordered = OrderedHours::of(orders);
    let mut members: Vec<StaffingMemberId> = orders
        .withheld
        .iter()
        .map(|order| order.member_id)
        .chain(orders.withheld_hours.iter().map(|order| order.member_id))
        .collect();
    members.sort_unstable();
    members
        .into_iter()
        .map(|member_id| {
            let terms = economy
                .employment
                .iter()
                .find(|row| row.member_id == member_id)
                .ok_or(MaterialCircuitError::PayrollInvariant)?;
            let rolls_hours = rolls
                .get(&member_id)
                .copied()
                .ok_or(MaterialCircuitError::PayrollInvariant)?;
            Ok(OrderReceipt::Withheld(WithheldReceipt {
                period: state.period,
                member_id,
                site_id: terms.site_id,
                payee: terms.payee,
                rolls_hours: ordered.on_the_job(member_id, rolls_hours),
                withheld_hours: ordered.withheld(member_id, rolls_hours)?,
            }))
        })
        .collect()
}
