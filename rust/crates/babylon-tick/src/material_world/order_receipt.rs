//! What the orders of a period did (ADR323), in receipt format 24: hours withheld (PF2), rates set (PF1), payments
//! from a fund (PF3) and shares of wages (PF3, dues). Four families: each withheld row a member's withheld hours of
//! the period, in member order; each rate row a workplace and unit's rate before and after, in workplace and unit
//! order; each payment row what an organization paid a household and the transfer that moved it, in organization
//! and household order; each share row what a household paid an organization of its pay and the transfer that
//! moved it, in household and organization order. A fifth family, organization payments (PER-385), holds what an
//! organization paid an account that is not a household's (bail to the county) and the transfer that moved it, in
//! organization and payee order. A sixth, the harvests from common land (ADR441), holds what each household took of
//! the food grown there and the hours in it, by household, good and unit. A seventh, people off the job (ADR505),
//! holds whom an organization took off the job, their hours and the keep it paid, by organization and person. A close with any other kind of order is refused before it is encoded.
use super::{MaterialWorldError, ReceiptCursor};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, CashTransferPurpose, CommonHarvestReceipt, FinalDemandPrincipalId, FundPaymentOrder,
    FundPaymentReceipt, GoodId, HouseholdConsumptionReceipt, HouseholdServiceReceipt,
    MemberLaborUseReceipt, MoneyLocation, MoneyTransferPurpose, MoneyTransferReceipt,
    OffTheJobOrder, OffTheJobReceipt, OrderReceipt, OrganizationAccountId,
    OrganizationPaymentOrder, OrganizationPaymentReceipt, RateReceipt, SiteId, StaffingMemberId,
    StaffingMemberReceipt, UnitId, WageShareOrder, WageShareReceipt, WithheldReceipt,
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

/// One share row: the household, the organization, the share in basis points, the household's pay net of its wage
/// tax, what was taken and the index of its transfer.
pub const WAGE_SHARE_BYTES: usize = 2 * 32 + 2 + 2 * 16 + 4;

/// One organization payment row: the organization, the payee's account kind and id, the amount and the index of its
/// transfer.
pub const ORGANIZATION_PAYMENT_BYTES: usize = 32 + 1 + 32 + 16 + 4;

/// One harvest row (ADR441): the household, the good, its unit, what it took and the hours in it.
pub const COMMON_HARVEST_BYTES: usize = 3 * 32 + 2 * 8;

/// One row of people off the job (ADR505): the organization, the person on its roster, the member, its workplace, the household, the hours,
/// the keep and the index of its transfer.
pub const OFF_THE_JOB_BYTES: usize = 5 * 32 + 8 + 16 + 4;

/// The index a share row or a row of people off the job writes where nothing was owed and no transfer was made. The close makes no transfer with
/// this index.
const NO_TRANSFER: u32 = u32::MAX;

/// The withheld receipts of the orders, in member order; `Wire` for a kind of order the format cannot carry.
///
/// # Errors
/// `Wire` for an order the format cannot carry.
pub(super) fn withheld_of(orders: &[OrderReceipt]) -> Result<Vec<WithheldReceipt>> {
    let mut rows = Vec::new();
    for row in orders {
        match row {
            OrderReceipt::Withheld(withheld) => rows.push(*withheld),
            OrderReceipt::Rate(_)
            | OrderReceipt::FundPayment(_)
            | OrderReceipt::WageShare(_)
            | OrderReceipt::OrganizationPayment(_)
            | OrderReceipt::CommonHarvest(_)
            | OrderReceipt::OffTheJob(_) => {}
            OrderReceipt::AboveRolls(_) | OrderReceipt::Floor(_) | OrderReceipt::Staffing(_) => {
                return Err(MaterialWorldError::Wire)
            }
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

/// The shares of wages among the orders, in the order the close took them (household and organization).
pub(super) fn wage_shares_of(orders: &[OrderReceipt]) -> Vec<WageShareReceipt> {
    orders
        .iter()
        .filter_map(|row| match row {
            OrderReceipt::WageShare(share) => Some(*share),
            _ => None,
        })
        .collect()
}

/// A share row's own rule: of the tick, a share of 1 to 10,000 basis points, pay that is not below nothing, no more
/// taken than the pay, a transfer exactly where something was taken, households and organizations in order, and
/// the transfers the rows name in increasing order, since the shares are taken in the rows' order. A household
/// with member shares at several workplaces pays an organization once for each (ADR360 R5), so a key may repeat;
/// no transfer is named twice.
fn validate_wage_share_rows(rows: &[WageShareReceipt], tick: u64) -> Result<()> {
    let nothing = Currency::from_micro_units(0);
    let mut transfers = rows.iter().filter_map(|row| row.transfer_ordinal);
    let transfers_increase = transfers.next().is_none_or(|first| {
        transfers
            .try_fold(first, |last, next| (next > last).then_some(next))
            .is_some()
    });
    if rows.iter().any(|row| {
        row.period != tick
            || !(1..=10_000).contains(&row.order.share_bps)
            || row.net_wages < nothing
            || row.amount < nothing
            || row.amount > row.net_wages
            || row.transfer_ordinal.is_some() != (row.amount > nothing)
            || row.transfer_ordinal == Some(NO_TRANSFER)
    }) || rows.windows(2).any(|pair| {
        (pair[0].order.payer, pair[0].order.organization)
            > (pair[1].order.payer, pair[1].order.organization)
    }) || !transfers_increase
    {
        return Err(MaterialWorldError::Wire);
    }
    Ok(())
}

pub(super) fn encode_wage_shares(
    rows: &[WageShareReceipt],
    tick: u64,
    out: &mut Vec<u8>,
) -> Result<()> {
    validate_wage_share_rows(rows, tick)?;
    for row in rows {
        out.extend_from_slice(&row.order.payer.as_bytes());
        out.extend_from_slice(&row.order.organization.as_bytes());
        out.extend_from_slice(&row.order.share_bps.to_be_bytes());
        out.extend_from_slice(&row.net_wages.micro_units().to_be_bytes());
        out.extend_from_slice(&row.amount.micro_units().to_be_bytes());
        out.extend_from_slice(&row.transfer_ordinal.unwrap_or(NO_TRANSFER).to_be_bytes());
    }
    Ok(())
}

pub(super) fn decode_wage_share(
    cursor: &mut ReceiptCursor<'_>,
    tick: u64,
) -> Result<WageShareReceipt> {
    let order = WageShareOrder {
        payer: FinalDemandPrincipalId::from_bytes(cursor.take()?),
        organization: OrganizationAccountId::from_bytes(cursor.take()?),
        share_bps: u16::from_be_bytes(cursor.take()?),
    };
    let net_wages = Currency::from_micro_units(i128::from_be_bytes(cursor.take()?));
    let amount = Currency::from_micro_units(i128::from_be_bytes(cursor.take()?));
    let ordinal = u32::from_be_bytes(cursor.take()?);
    Ok(WageShareReceipt {
        period: tick,
        order,
        net_wages,
        amount,
        transfer_ordinal: (ordinal != NO_TRANSFER).then_some(ordinal),
    })
}

/// The decoded share family as a whole: its rows' own rule and their transfers.
///
/// # Errors
/// `Wire` when a row breaks its rule or its transfer does not show the share taken.
pub(super) fn validate_wage_shares(
    rows: &[WageShareReceipt],
    money: &[MoneyTransferReceipt],
    tick: u64,
) -> Result<()> {
    validate_wage_share_rows(rows, tick)?;
    validate_wage_share_join(rows, money)
}

/// Each share row that took something has its transfer among the period's: mutual aid that took the amount from
/// the household's cash and gave it to the organization's.
///
/// # Errors
/// `Wire` when a row's transfer does not show the share taken.
pub(super) fn validate_wage_share_join(
    rows: &[WageShareReceipt],
    money: &[MoneyTransferReceipt],
) -> Result<()> {
    for row in rows {
        let Some(ordinal) = row.transfer_ordinal else {
            continue;
        };
        let transfer = usize::try_from(ordinal)
            .ok()
            .and_then(|index| money.get(index))
            .ok_or(MaterialWorldError::Wire)?;
        let taken = row
            .amount
            .micro_units()
            .checked_neg()
            .ok_or(MaterialWorldError::Arithmetic)?;
        if transfer.purpose != MoneyTransferPurpose::Cash(CashTransferPurpose::MutualAid)
            || transfer.debit.location != MoneyLocation::Cash(AccountId::Household(row.order.payer))
            || transfer.credit.location
                != MoneyLocation::Cash(AccountId::Organization(row.order.organization))
            || transfer.debit.delta.micro_units() != taken
            || transfer.credit.delta != row.amount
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

/// The hours each member's people did not work, from the rows: withheld in a strike, and those of an organization's
/// people off the job (`off`, ADR505), who are on no strike and whose hours the withheld rows leave out of the rolls.
/// Each withheld row names a member whose use of the period is at its
/// workplace and payee and offered the rolls' hours less those withheld; in a staffed world the member's
/// staffing receipt is at the same workplace and payee too, and the workforce join checks its rolls.
///
/// # Errors
/// `Wire` when a row and the period's member receipts disagree.
pub(super) fn validate_join(
    rows: &[WithheldReceipt],
    off: &[OffTheJobReceipt],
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
    for row in off {
        let use_row = used
            .get(&row.order.member_id)
            .ok_or(MaterialWorldError::Wire)?;
        if (use_row.site_id, use_row.payee) != (row.site_id, row.household) {
            return Err(MaterialWorldError::Wire);
        }
        let hours = withheld.entry(row.order.member_id).or_insert(0);
        *hours = hours
            .checked_add(row.hours)
            .ok_or(MaterialWorldError::Arithmetic)?;
    }
    Ok(withheld)
}

/// The organization payments among the orders, in the order the close made them (organization and payee).
pub(super) fn organization_payments_of(orders: &[OrderReceipt]) -> Vec<OrganizationPaymentReceipt> {
    orders
        .iter()
        .filter_map(|row| match row {
            OrderReceipt::OrganizationPayment(payment) => Some(*payment),
            _ => None,
        })
        .collect()
}

/// An organization payment row's own rule: of the tick, a positive amount to a workplace's, a company's or a public
/// account, organizations and payees in increasing order.
fn validate_organization_payment_rows(
    rows: &[OrganizationPaymentReceipt],
    tick: u64,
) -> Result<()> {
    let nothing = Currency::from_micro_units(0);
    if rows.iter().any(|row| {
        row.period != tick
            || row.order.amount <= nothing
            || !matches!(
                row.order.payee,
                AccountId::Site(_) | AccountId::Company(_) | AccountId::Public(_)
            )
    }) || rows.windows(2).any(|pair| {
        (pair[0].order.organization, pair[0].order.payee)
            >= (pair[1].order.organization, pair[1].order.payee)
    }) {
        return Err(MaterialWorldError::Wire);
    }
    Ok(())
}

pub(super) fn encode_organization_payments(
    rows: &[OrganizationPaymentReceipt],
    tick: u64,
    out: &mut Vec<u8>,
) -> Result<()> {
    validate_organization_payment_rows(rows, tick)?;
    for row in rows {
        let (kind, id) = row.order.payee.wire_parts();
        out.extend_from_slice(&row.order.organization.as_bytes());
        out.push(kind);
        out.extend_from_slice(&id);
        out.extend_from_slice(&row.order.amount.micro_units().to_be_bytes());
        out.extend_from_slice(&row.transfer_ordinal.to_be_bytes());
    }
    Ok(())
}

pub(super) fn decode_organization_payment(
    cursor: &mut ReceiptCursor<'_>,
    tick: u64,
) -> Result<OrganizationPaymentReceipt> {
    let organization = OrganizationAccountId::from_bytes(cursor.take()?);
    let [kind] = cursor.take()?;
    let payee = super::monetary_receipt::account(kind, cursor.take()?)?;
    Ok(OrganizationPaymentReceipt {
        period: tick,
        order: OrganizationPaymentOrder {
            organization,
            payee,
            amount: Currency::from_micro_units(i128::from_be_bytes(cursor.take()?)),
        },
        transfer_ordinal: u32::from_be_bytes(cursor.take()?),
    })
}

/// The decoded organization payment family as a whole: its rows' own rule and their transfers.
///
/// # Errors
/// `Wire` for a row against its rule or a transfer that does not show it.
pub(super) fn validate_organization_payments(
    rows: &[OrganizationPaymentReceipt],
    money: &[MoneyTransferReceipt],
    tick: u64,
) -> Result<()> {
    validate_organization_payment_rows(rows, tick)?;
    validate_organization_payment_join(rows, money)
}

/// Each organization payment row's transfer among the period's is an organization payment that took the amount
/// from the organization's cash and gave it to the payee's.
///
/// # Errors
/// `Wire` when a row's transfer does not show the payment.
pub(super) fn validate_organization_payment_join(
    rows: &[OrganizationPaymentReceipt],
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
        if transfer.purpose != MoneyTransferPurpose::Cash(CashTransferPurpose::OrganizationPayment)
            || transfer.debit.location
                != MoneyLocation::Cash(AccountId::Organization(row.order.organization))
            || transfer.credit.location != MoneyLocation::Cash(row.order.payee)
            || transfer.debit.delta.micro_units() != taken
            || transfer.credit.delta != row.order.amount
        {
            return Err(MaterialWorldError::Wire);
        }
    }
    Ok(())
}

/// A row's own rule: of the tick, at least one hour, the hours its order asked, a keep of nothing or more with a
/// transfer exactly where there was one, organizations and members in increasing order.
fn validate_off_the_job_rows(rows: &[OffTheJobReceipt], tick: u64) -> Result<()> {
    let nothing = Currency::from_micro_units(0);
    let key = |row: &OffTheJobReceipt| (row.order.organization, row.order.person);
    if rows.iter().any(|row| {
        row.period != tick
            || row.hours == 0
            || row.hours != row.order.hours
            || row.order.keep < nothing
            || row.transfer_ordinal.is_some() != (row.order.keep > nothing)
            || row.transfer_ordinal == Some(NO_TRANSFER)
    }) || rows.windows(2).any(|pair| key(&pair[0]) >= key(&pair[1]))
    {
        return Err(MaterialWorldError::Wire);
    }
    Ok(())
}

pub(super) fn encode_off_the_job(
    rows: &[OffTheJobReceipt],
    tick: u64,
    out: &mut Vec<u8>,
) -> Result<()> {
    validate_off_the_job_rows(rows, tick)?;
    for row in rows {
        out.extend_from_slice(&row.order.organization.as_bytes());
        out.extend_from_slice(&row.order.person);
        out.extend_from_slice(&row.order.member_id.as_bytes());
        out.extend_from_slice(&row.site_id.as_bytes());
        out.extend_from_slice(&row.household.as_bytes());
        out.extend_from_slice(&row.hours.to_be_bytes());
        out.extend_from_slice(&row.order.keep.micro_units().to_be_bytes());
        out.extend_from_slice(&row.transfer_ordinal.unwrap_or(NO_TRANSFER).to_be_bytes());
    }
    Ok(())
}

pub(super) fn decode_off_the_job(
    cursor: &mut ReceiptCursor<'_>,
    tick: u64,
) -> Result<OffTheJobReceipt> {
    let organization = OrganizationAccountId::from_bytes(cursor.take()?);
    let person = cursor.take()?;
    let member_id = StaffingMemberId::from_bytes(cursor.take()?);
    let site_id = SiteId::from_bytes(cursor.take()?);
    let household = FinalDemandPrincipalId::from_bytes(cursor.take()?);
    let hours = cursor.u64()?;
    let keep = Currency::from_micro_units(i128::from_be_bytes(cursor.take()?));
    let ordinal = u32::from_be_bytes(cursor.take()?);
    Ok(OffTheJobReceipt {
        period: tick,
        order: OffTheJobOrder {
            organization,
            person,
            member_id,
            hours,
            keep,
        },
        site_id,
        household,
        hours,
        transfer_ordinal: (ordinal != NO_TRANSFER).then_some(ordinal),
    })
}

/// The family as a whole: its rows' own rule, and each keep's transfer among the period's is mutual aid that took
/// it from the organization's cash and gave it to the household's.
///
/// # Errors
/// `Wire` for a row against its rule or a transfer that does not show the keep.
pub(super) fn validate_off_the_job(
    rows: &[OffTheJobReceipt],
    money: &[MoneyTransferReceipt],
    tick: u64,
) -> Result<()> {
    validate_off_the_job_rows(rows, tick)?;
    for row in rows {
        let Some(ordinal) = row.transfer_ordinal else {
            continue;
        };
        let transfer = usize::try_from(ordinal)
            .ok()
            .and_then(|index| money.get(index))
            .ok_or(MaterialWorldError::Wire)?;
        let keep = row.order.keep;
        if transfer.purpose != MoneyTransferPurpose::Cash(CashTransferPurpose::MutualAid)
            || transfer.debit.location
                != MoneyLocation::Cash(AccountId::Organization(row.order.organization))
            || transfer.credit.location != MoneyLocation::Cash(AccountId::Household(row.household))
            || transfer.debit.delta.micro_units().checked_neg() != Some(keep.micro_units())
            || transfer.credit.delta != keep
        {
            return Err(MaterialWorldError::Wire);
        }
    }
    Ok(())
}

pub(super) fn encode_common_harvests(
    rows: &[CommonHarvestReceipt],
    tick: u64,
    out: &mut Vec<u8>,
) -> Result<()> {
    validate_common_harvest_rows(rows, tick)?;
    for row in rows {
        out.extend_from_slice(&row.household.as_bytes());
        out.extend_from_slice(&row.good_id.as_bytes());
        out.extend_from_slice(&row.unit_id.as_bytes());
        out.extend_from_slice(&row.quantity.to_be_bytes());
        out.extend_from_slice(&row.hours.to_be_bytes());
    }
    Ok(())
}

pub(super) fn decode_common_harvest(
    cursor: &mut ReceiptCursor<'_>,
    tick: u64,
) -> Result<CommonHarvestReceipt> {
    Ok(CommonHarvestReceipt {
        period: tick,
        household: FinalDemandPrincipalId::from_bytes(cursor.take()?),
        good_id: GoodId::from_bytes(cursor.take()?),
        unit_id: UnitId::from_bytes(cursor.take()?),
        quantity: cursor.u64()?,
        hours: cursor.u64()?,
    })
}

/// A harvest row's own rule: of the tick, at least one unit, households, goods and units in increasing order.
fn validate_common_harvest_rows(rows: &[CommonHarvestReceipt], tick: u64) -> Result<()> {
    let key = |row: &CommonHarvestReceipt| (row.household, row.good_id, row.unit_id);
    if rows
        .iter()
        .any(|row| row.period != tick || row.quantity == 0)
        || rows.windows(2).any(|pair| key(&pair[0]) >= key(&pair[1]))
    {
        return Err(MaterialWorldError::Wire);
    }
    Ok(())
}

/// The harvest family as a whole: its rows' own rule, and each household had at least what it took to use, or was short
/// of at least as much of a service as it was given.
///
/// # Errors
/// `Wire` for a row against its rule or one that no consumption row bears out.
pub(super) fn validate_common_harvests(
    rows: &[CommonHarvestReceipt],
    consumption: &[HouseholdConsumptionReceipt],
    services: &[HouseholdServiceReceipt],
    tick: u64,
) -> Result<()> {
    validate_common_harvest_rows(rows, tick)?;
    let had = consumption.iter().map(|row| {
        let key = (row.principal_id, row.good_id, row.unit_id);
        (key, row.available_quantity)
    });
    let lacked = services.iter().map(|row| {
        let key = (row.principal_id, row.good_id, row.unit_id);
        (key, row.unmet_quantity)
    });
    let most: BTreeMap<_, _> = had.chain(lacked).collect();
    let borne_out = rows.iter().all(|row| {
        most.get(&(row.household, row.good_id, row.unit_id))
            .is_some_and(|most| *most >= row.quantity)
    });
    if borne_out {
        Ok(())
    } else {
        Err(MaterialWorldError::Wire)
    }
}
