//! What the orders of a period did (ADR323), in receipt format 24: for now hours withheld only (PF2). One family
//! of one width, each row a member's withheld hours of the period, in member order. A close with any other kind
//! of order is refused before it is encoded.
use super::{MaterialWorldError, ReceiptCursor};
use babylon_material_circuit::{
    FinalDemandPrincipalId, MemberLaborUseReceipt, OrderReceipt, SiteId, StaffingMemberId,
    StaffingMemberReceipt, WithheldReceipt,
};
use std::collections::BTreeMap;
use std::result::Result as StdResult;

type Result<T> = StdResult<T, MaterialWorldError>;

/// One withheld row: the member, its workplace, its payee, the rolls' hours and the hours withheld.
pub const WITHHELD_BYTES: usize = 3 * 32 + 8 + 8;

/// The withheld receipts of the orders, in member order; `Wire` for any other kind of order.
///
/// # Errors
/// `Wire` for an order the format cannot carry.
pub(super) fn withheld_of(orders: &[OrderReceipt]) -> Result<Vec<WithheldReceipt>> {
    orders
        .iter()
        .map(|row| match row {
            OrderReceipt::Withheld(withheld) => Ok(*withheld),
            _ => Err(MaterialWorldError::Wire),
        })
        .collect()
}

/// A row's own rule: of the tick, no more withheld than on the rolls, members in increasing order.
fn validate(rows: &[WithheldReceipt], tick: u64) -> Result<()> {
    if rows
        .iter()
        .any(|row| row.period != tick || row.withheld_hours > row.rolls_hours)
        || rows
            .windows(2)
            .any(|pair| pair[0].member_id >= pair[1].member_id)
    {
        return Err(MaterialWorldError::Wire);
    }
    Ok(())
}

pub(super) fn encode(rows: &[WithheldReceipt], tick: u64, out: &mut Vec<u8>) -> Result<()> {
    validate(rows, tick)?;
    for row in rows {
        out.extend_from_slice(&row.member_id.as_bytes());
        out.extend_from_slice(&row.site_id.as_bytes());
        out.extend_from_slice(&row.payee.as_bytes());
        out.extend_from_slice(&row.rolls_hours.to_be_bytes());
        out.extend_from_slice(&row.withheld_hours.to_be_bytes());
    }
    Ok(())
}

pub(super) fn decode(cursor: &mut ReceiptCursor<'_>, tick: u64) -> Result<WithheldReceipt> {
    Ok(WithheldReceipt {
        period: tick,
        member_id: StaffingMemberId::from_bytes(cursor.take()?),
        site_id: SiteId::from_bytes(cursor.take()?),
        payee: FinalDemandPrincipalId::from_bytes(cursor.take()?),
        rolls_hours: cursor.u64()?,
        withheld_hours: cursor.u64()?,
    })
}

/// The decoded family as a whole: its rows' own rule.
///
/// # Errors
/// `Wire` when a row breaks it.
pub(super) fn validate_family(rows: &[WithheldReceipt], tick: u64) -> Result<()> {
    validate(rows, tick)
}

/// The hours each member withheld, from the rows. Each row names a member whose use of the period is at its
/// workplace and payee and offered the rolls' hours less those withheld; in a staffed world the member's
/// staffing receipt is at the same workplace and payee too, and the workforce join checks its rolls.
///
/// # Errors
/// `Wire` when a row and the period's member receipts disagree.
pub(super) fn validate_join(
    rows: &[WithheldReceipt],
    staffing: &[StaffingMemberReceipt],
    members: &[MemberLaborUseReceipt],
) -> Result<BTreeMap<StaffingMemberId, u64>> {
    let staff: BTreeMap<_, _> = staffing.iter().map(|r| (r.member.member_id(), r)).collect();
    let used: BTreeMap<_, _> = members.iter().map(|r| (r.member_id, r)).collect();
    let mut withheld = BTreeMap::new();
    for row in rows {
        let use_row = used.get(&row.member_id).ok_or(MaterialWorldError::Wire)?;
        let claim_differs = !staff.is_empty()
            && staff.get(&row.member_id).is_none_or(|claim| {
                (claim.site_id, claim.member.household_id()) != (row.site_id, row.payee)
            });
        if claim_differs
            || (use_row.site_id, use_row.payee) != (row.site_id, row.payee)
            || row.rolls_hours.checked_sub(row.withheld_hours) != Some(use_row.available_hours)
        {
            return Err(MaterialWorldError::Wire);
        }
        withheld.insert(row.member_id, row.withheld_hours);
    }
    Ok(withheld)
}
