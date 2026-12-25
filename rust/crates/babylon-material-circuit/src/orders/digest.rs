//! The orders' own digest: SHA-256 over canonical bytes. Designed: the domain and the layout are ADR323's plan's.

use super::model::{AboveRollsCause, OffTheJobOrder, PeriodOrders, StaffingOrderKind};
use super::validate;
use super::PeriodOrderError;
use babylon_kernel::content_digest;

const DOMAIN: &[u8] = b"babylon.period-orders.v1\0";

fn length(bytes: &mut Vec<u8>, count: usize) -> Result<(), PeriodOrderError> {
    let count = u32::try_from(count).map_err(|_| PeriodOrderError::Arithmetic)?;
    bytes.extend_from_slice(&count.to_be_bytes());
    Ok(())
}

/// The people organizations feed off the job, in the orders' own order.
fn off_the_job(bytes: &mut Vec<u8>, orders: &[OffTheJobOrder]) -> Result<(), PeriodOrderError> {
    length(bytes, orders.len())?;
    for row in orders {
        bytes.extend_from_slice(&row.organization.as_bytes());
        bytes.extend_from_slice(&row.person);
        bytes.extend_from_slice(&row.member_id.as_bytes());
        bytes.extend_from_slice(&row.hours.to_be_bytes());
        bytes.extend_from_slice(&row.keep.micro_units().to_be_bytes());
    }
    Ok(())
}

/// SHA-256 of the canonical bytes of the orders (domain "babylon.period-orders.v1").
///
/// # Errors
/// `NotCanonical` for a list out of its key order or a key twice; `Arithmetic` for a list longer than u32.
pub fn period_orders_digest(orders: &PeriodOrders) -> Result<[u8; 32], PeriodOrderError> {
    validate::canonical(orders)?;
    let mut bytes = DOMAIN.to_vec();
    bytes.extend_from_slice(&orders.period.to_be_bytes());
    length(&mut bytes, orders.rates.len())?;
    for row in &orders.rates {
        bytes.extend_from_slice(&row.site_id.as_bytes());
        bytes.extend_from_slice(&row.unit_id.as_bytes());
        bytes.extend_from_slice(&row.rate.micro_units().to_be_bytes());
    }
    length(&mut bytes, orders.withheld.len())?;
    for row in &orders.withheld {
        bytes.extend_from_slice(&row.member_id.as_bytes());
        bytes.extend_from_slice(&row.share_bps.to_be_bytes());
    }
    length(&mut bytes, orders.above_rolls.len())?;
    for row in &orders.above_rolls {
        bytes.extend_from_slice(&row.member_id.as_bytes());
        bytes.extend_from_slice(&row.hours.to_be_bytes());
        bytes.push(match row.cause {
            AboveRollsCause::StruckWork => 1,
            AboveRollsCause::Named => 2,
        });
    }
    length(&mut bytes, orders.floors.len())?;
    for row in &orders.floors {
        bytes.extend_from_slice(&row.pool_id.as_bytes());
        bytes.extend_from_slice(&row.site_id.as_bytes());
        bytes.extend_from_slice(&row.unit_id.as_bytes());
        bytes.extend_from_slice(&row.persons.to_be_bytes());
        bytes.extend_from_slice(&row.paid_hours.to_be_bytes());
    }
    length(&mut bytes, orders.moves.len())?;
    for row in &orders.moves {
        bytes.extend_from_slice(&row.host_pool.as_bytes());
        bytes.extend_from_slice(&row.to_member.as_bytes());
        bytes.extend_from_slice(&row.from_pool.as_bytes());
        bytes.extend_from_slice(&row.from_member.as_bytes());
        bytes.extend_from_slice(&row.persons.to_be_bytes());
        bytes.push(match row.kind {
            StaffingOrderKind::PlaceTaken => 1,
            StaffingOrderKind::TakenOn => 2,
        });
    }
    length(&mut bytes, orders.fund_payments.len())?;
    for row in &orders.fund_payments {
        bytes.extend_from_slice(&row.organization.as_bytes());
        bytes.extend_from_slice(&row.household.as_bytes());
        bytes.extend_from_slice(&row.amount.micro_units().to_be_bytes());
    }
    length(&mut bytes, orders.wage_shares.len())?;
    for row in &orders.wage_shares {
        bytes.extend_from_slice(&row.payer.as_bytes());
        bytes.extend_from_slice(&row.organization.as_bytes());
        bytes.extend_from_slice(&row.share_bps.to_be_bytes());
    }
    // Written only where an organization pays an account that is not a household's, or a member share is
    // ordered (ADR348), so the digest of orders without either is the one before they existed. The member shares'
    // lists follow the payments' count, which a frame with shares writes even when it is nothing.
    let fed = !orders.off_the_job.is_empty();
    let grown = fed || !orders.common_harvests.is_empty();
    let shared = grown || !orders.withheld_hours.is_empty() || !orders.share_dues.is_empty();
    if !orders.organization_payments.is_empty() || shared {
        length(&mut bytes, orders.organization_payments.len())?;
        for row in &orders.organization_payments {
            let (kind, id) = row.payee.wire_parts();
            bytes.extend_from_slice(&row.organization.as_bytes());
            bytes.push(kind);
            bytes.extend_from_slice(&id);
            bytes.extend_from_slice(&row.amount.micro_units().to_be_bytes());
        }
    }
    if shared {
        length(&mut bytes, orders.withheld_hours.len())?;
        for row in &orders.withheld_hours {
            bytes.extend_from_slice(&row.member_id.as_bytes());
            bytes.extend_from_slice(&row.hours.to_be_bytes());
        }
        length(&mut bytes, orders.share_dues.len())?;
        for row in &orders.share_dues {
            bytes.extend_from_slice(&row.payer.as_bytes());
            bytes.extend_from_slice(&row.organization.as_bytes());
            bytes.extend_from_slice(&row.member_id.as_bytes());
            bytes.extend_from_slice(&row.hours.to_be_bytes());
            bytes.extend_from_slice(&row.share_bps.to_be_bytes());
        }
    }
    // Written next, and only where common land was harvested (ADR441) or a list after it is written, for the same
    // reason.
    if grown {
        length(&mut bytes, orders.common_harvests.len())?;
        for row in &orders.common_harvests {
            bytes.extend_from_slice(&row.location.canonical_bytes());
            bytes.extend_from_slice(&row.good_id.as_bytes());
            bytes.extend_from_slice(&row.unit_id.as_bytes());
            bytes.extend_from_slice(&row.quantity.to_be_bytes());
            bytes.extend_from_slice(&row.hours.to_be_bytes());
        }
    }
    // Written after them, and only where an organization feeds somebody off the job (ADR505).
    if fed {
        off_the_job(&mut bytes, &orders.off_the_job)?;
    }
    Ok(content_digest::sha256_of(&bytes))
}
