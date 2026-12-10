//! What the orders of a period did (ADR323), in receipt format 24: hours withheld (PF2), rates set (PF1) and
//! payments from a fund (PF3). Three families: each withheld row a member's withheld hours of the period, in member
//! order; each rate row a workplace and unit's rate before and after, in workplace and unit order; each payment
//! row what an organization paid a household and the transfer that moved it, in organization and household order.
//! A close with any other kind of order is refused before it is encoded.
use super::{MaterialWorldError, ReceiptCursor};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, CashTransferPurpose, FinalDemandPrincipalId, FundPaymentOrder, FundPaymentReceipt,
    MemberLaborUseReceipt, MoneyLocation, MoneyTransferPurpose, MoneyTransferReceipt, OrderReceipt,
    OrganizationAccountId, RateReceipt, SiteId, StaffingMemberId, StaffingMemberReceipt, UnitId,
    WithheldReceipt,
};
use std::collections::BTreeMap;
use std::result::Result as StdResult;

type Result<T> = StdResult<T, MaterialWorldError>;

/// One withheld row: the member, its workplace, its payee, the rolls' hours and the hours withheld.
pub const WITHHELD_BYTES: usize = 3 * 32 + 8 + 8;

/// One rate row: the workplace, its unit, the rate before and after, and the employment rows changed.
pub const RATE_BYTES: usize = 2 * 32 + 2 * 16 + 4;

/// One payment row: the organization, the household, the amount and the index of its transfer.
pub const FUND_PAYMENT_BYTES: usize = 2 * 32 + 16 + 4;

/// The withheld receipts of the orders, in member order; `Wire` for a kind of order the format cannot carry.
///
/// # Errors
/// `Wire` for an order the format cannot carry.
pub(super) fn withheld_of(orders: &[OrderReceipt]) -> Result<Vec<WithheldReceipt>> {
    let mut rows = Vec::new();
    for row in orders {
        match row {
            OrderReceipt::Withheld(withheld) => rows.push(*withheld),
            OrderReceipt::Rate(_) | OrderReceipt::FundPayment(_) => {}
            OrderReceipt::AboveRolls(_)
            | OrderReceipt::Floor(_)
            | OrderReceipt::Staffing(_)
            | OrderReceipt::WageShare(_) => return Err(MaterialWorldError::Wire),
        }
    }
    Ok(rows)
}

/// The rate receipts of the orders, in the order the close set them (workplace and unit).
pub(super) fn rates_of(orders: &[OrderReceipt]) -> Vec<RateReceipt> {
    orders
        .iter()
        .filter_map(|row| match row {
            OrderReceipt::Rate(rate) => Some(*rate),
            _ => None,
        })
        .collect()
}

/// The payments from a fund among the orders, in the order the close paid them (organization and household).
pub(super) fn fund_payments_of(orders: &[OrderReceipt]) -> Vec<FundPaymentReceipt> {
    orders
        .iter()
        .filter_map(|row| match row {
            OrderReceipt::FundPayment(payment) => Some(*payment),
            _ => None,
        })
        .collect()
}

/// A payment row's own rule: of the tick, a positive amount, organizations and households in increasing order.
fn validate_fund_payment_rows(rows: &[FundPaymentReceipt], tick: u64) -> Result<()> {
    let nothing = Currency::from_micro_units(0);
    if rows
        .iter()
        .any(|row| row.period != tick || row.order.amount <= nothing)
        || rows.windows(2).any(|pair| {
            (pair[0].order.organization, pair[0].order.household)
                >= (pair[1].order.organization, pair[1].order.household)
        })
    {
        return Err(MaterialWorldError::Wire);
    }
    Ok(())
}

pub(super) fn encode_fund_payments(
    rows: &[FundPaymentReceipt],
    tick: u64,
    out: &mut Vec<u8>,
) -> Result<()> {
    validate_fund_payment_rows(rows, tick)?;
    for row in rows {
        out.extend_from_slice(&row.order.organization.as_bytes());
        out.extend_from_slice(&row.order.household.as_bytes());
        out.extend_from_slice(&row.order.amount.micro_units().to_be_bytes());
        out.extend_from_slice(&row.transfer_ordinal.to_be_bytes());
    }
    Ok(())
}

pub(super) fn decode_fund_payment(
    cursor: &mut ReceiptCursor<'_>,
    tick: u64,
) -> Result<FundPaymentReceipt> {
    Ok(FundPaymentReceipt {
        period: tick,
        order: FundPaymentOrder {
            organization: OrganizationAccountId::from_bytes(cursor.take()?),
            household: FinalDemandPrincipalId::from_bytes(cursor.take()?),
            amount: Currency::from_micro_units(i128::from_be_bytes(cursor.take()?)),
        },
        transfer_ordinal: u32::from_be_bytes(cursor.take()?),
    })
}

/// The decoded payment family as a whole: its rows' own rule and their transfers.
///
/// # Errors
/// `Wire` when a row breaks its rule or its transfer does not show the payment.
pub(super) fn validate_fund_payments(
    rows: &[FundPaymentReceipt],
    money: &[MoneyTransferReceipt],
    tick: u64,
) -> Result<()> {
    validate_fund_payment_rows(rows, tick)?;
    validate_fund_payment_join(rows, money)
}

/// Each payment row's transfer among the period's is mutual aid that took the amount from the organization's cash
/// and gave it to the household's.
///
/// # Errors
/// `Wire` when a row's transfer does not show the payment.
pub(super) fn validate_fund_payment_join(
    rows: &[FundPaymentReceipt],
    money: &[MoneyTransferReceipt],
) -> Result<()> {
    for row in rows {
        let transfer = usize::try_from(row.transfer_ordinal)
            .ok()
            .and_then(|index| money.get(index))
            .ok_or(MaterialWorldError::Wire)?;
        let taken = row
            .order
            .amount
            .micro_units()
            .checked_neg()
            .ok_or(MaterialWorldError::Arithmetic)?;
        if transfer.purpose != MoneyTransferPurpose::Cash(CashTransferPurpose::MutualAid)
            || transfer.debit.location
                != MoneyLocation::Cash(AccountId::Organization(row.order.organization))
            || transfer.credit.location
                != MoneyLocation::Cash(AccountId::Household(row.order.household))
            || transfer.debit.delta.micro_units() != taken
            || transfer.credit.delta != row.order.amount
        {
            return Err(MaterialWorldError::Wire);
        }
    }
    Ok(())
}

/// A rate row's own rule: of the tick, both rates positive, at least one row changed, workplaces and units in
/// increasing order.
fn validate_rate_rows(rows: &[RateReceipt], tick: u64) -> Result<()> {
    let nothing = Currency::from_micro_units(0);
    if rows.iter().any(|row| {
        row.period != tick || row.old_rate <= nothing || row.new_rate <= nothing || row.rows == 0
    }) || rows
        .windows(2)
        .any(|pair| (pair[0].site_id, pair[0].unit_id) >= (pair[1].site_id, pair[1].unit_id))
    {
        return Err(MaterialWorldError::Wire);
    }
    Ok(())
}

pub(super) fn encode_rates(rows: &[RateReceipt], tick: u64, out: &mut Vec<u8>) -> Result<()> {
    validate_rate_rows(rows, tick)?;
    for row in rows {
        out.extend_from_slice(&row.site_id.as_bytes());
        out.extend_from_slice(&row.unit_id.as_bytes());
        out.extend_from_slice(&row.old_rate.micro_units().to_be_bytes());
        out.extend_from_slice(&row.new_rate.micro_units().to_be_bytes());
        out.extend_from_slice(&row.rows.to_be_bytes());
    }
    Ok(())
}

pub(super) fn decode_rate(cursor: &mut ReceiptCursor<'_>, tick: u64) -> Result<RateReceipt> {
    Ok(RateReceipt {
        period: tick,
        site_id: SiteId::from_bytes(cursor.take()?),
        unit_id: UnitId::from_bytes(cursor.take()?),
        old_rate: Currency::from_micro_units(i128::from_be_bytes(cursor.take()?)),
        new_rate: Currency::from_micro_units(i128::from_be_bytes(cursor.take()?)),
        rows: u32::from_be_bytes(cursor.take()?),
    })
}

/// The decoded rate family as a whole: its rows' own rule.
///
/// # Errors
/// `Wire` when a row breaks it.
pub(super) fn validate_rates(rows: &[RateReceipt], tick: u64) -> Result<()> {
    validate_rate_rows(rows, tick)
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
