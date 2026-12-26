//! Where the orders act inside the close: rates before anything reads one, payments from a fund at the opening, shares
//! of wages when wages are paid. Payments and shares are mutual aid and are posted in the cost book as gifts, as
//! `collection` posts a collected gift.

use super::attendance::OrderedHours;
use super::model::{PeriodOrders, ShareDuesOrder, WageShareOrder};
use super::receipts::{
    FundPaymentReceipt, OffTheJobReceipt, OrderReceipt, OrganizationPaymentReceipt, RateReceipt,
    WageShareReceipt,
};
use crate::financial;
use crate::valuation::CostClose;
use crate::{
    AccountId, CashTransferPurpose, CircuitAccounting, FinalDemandPrincipalId, LaborCompensation,
    MaterialCircuitError, MaterialCircuitState, MoneyTransferReceipt, TaxBasis, WageAccrualReceipt,
};
use babylon_kernel::currency::Currency;
use std::result::Result as StdResult;

type Result<T> = StdResult<T, MaterialCircuitError>;

/// The index the next transfer will have in the period's list.
fn next_ordinal(money_transfers: &[MoneyTransferReceipt]) -> Result<u32> {
    let ordinal =
        u32::try_from(money_transfers.len()).map_err(|_| MaterialCircuitError::RowLimit)?;
    if ordinal == u32::MAX {
        return Err(MaterialCircuitError::RowLimit);
    }
    Ok(ordinal)
}

/// PF1: each rate, in key order, set on every row of its workplace's unit paid a wage, before any rule of the period
/// reads a rate. The receipt's old rate is the first such row's, in the order of the rows.
///
/// # Errors
/// `MonetaryInvariant` when the state holds no money or a rate names no row paid a wage (the check refuses
/// both first); `RowLimit` past `u32::MAX` rows.
pub(crate) fn set_rates(
    state: &mut MaterialCircuitState,
    orders: &PeriodOrders,
) -> Result<Vec<OrderReceipt>> {
    let period = state.period;
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Err(MaterialCircuitError::MonetaryInvariant);
    };
    let mut receipts = Vec::with_capacity(orders.rates.len());
    for order in &orders.rates {
        let mut old_rate = None;
        let mut rows: u32 = 0;
        for terms in &mut economy.employment {
            if (terms.site_id, terms.unit_id) != (order.site_id, order.unit_id) {
                continue;
            }
            if let LaborCompensation::Wage(rate) = terms.compensation {
                old_rate.get_or_insert(rate);
                terms.compensation = LaborCompensation::Wage(order.rate);
                rows = rows.checked_add(1).ok_or(MaterialCircuitError::RowLimit)?;
            }
        }
        let old_rate = old_rate.ok_or(MaterialCircuitError::MonetaryInvariant)?;
        receipts.push(OrderReceipt::Rate(RateReceipt {
            period,
            site_id: order.site_id,
            unit_id: order.unit_id,
            old_rate,
            new_rate: order.rate,
            rows,
        }));
    }
    Ok(receipts)
}

/// Each payment of an organization to an account that is not a household's (PER-385), in key order, from the
/// organization's account to the payee's, as an organization payment, before any payment from a fund. The cost
/// book posts it as a gift, as it posts a payment from a fund.
///
/// # Errors
/// The monetary book's refusal, `RowLimit` or `MonetaryInvariant` when the state holds no money.
fn pay_organizations(
    state: &mut MaterialCircuitState,
    costs: &mut CostClose,
    orders: &PeriodOrders,
    money_transfers: &mut Vec<MoneyTransferReceipt>,
) -> Result<Vec<OrderReceipt>> {
    let period = state.period;
    let mut receipts = Vec::with_capacity(orders.organization_payments.len());
    for order in &orders.organization_payments {
        let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
            return Err(MaterialCircuitError::MonetaryInvariant);
        };
        let transfer_ordinal = next_ordinal(money_transfers)?;
        let sender = AccountId::Organization(order.organization);
        money_transfers.push(economy.book.transfer_cash(
            sender,
            order.payee,
            order.amount,
            CashTransferPurpose::OrganizationPayment,
        )?);
        costs.cash_gift(sender, order.payee, order.amount)?;
        receipts.push(OrderReceipt::OrganizationPayment(
            OrganizationPaymentReceipt {
                period,
                order: *order,
                transfer_ordinal,
            },
        ));
    }
    Ok(receipts)
}

/// The payments of the opening: an organization's own payments (bail, purchases) first, then the keep of those it
/// feeds (ADR505), then strike pay, which has what is left.
///
/// # Errors
/// As `pay_organizations`, `feed` and `pay_funds`.
pub(crate) fn pay_at_opening(
    state: &mut MaterialCircuitState,
    costs: &mut CostClose,
    orders: &PeriodOrders,
    money_transfers: &mut Vec<MoneyTransferReceipt>,
) -> Result<Vec<OrderReceipt>> {
    let mut receipts = pay_organizations(state, costs, orders, money_transfers)?;
    receipts.extend(feed(state, costs, orders, money_transfers)?);
    receipts.extend(pay_funds(state, costs, orders, money_transfers)?);
    Ok(receipts)
}

/// The keep of those an organization feeds off the job (ADR505), in key order, from the organization's account to
/// their household's, as mutual aid; each receipt with the hours on the rolls they are off.
///
/// # Errors
/// The monetary book's refusal, `RowLimit`, `PayrollInvariant` for a member with no terms or no labor row of the
/// period, or `MonetaryInvariant` when the state holds no money.
fn feed(
    state: &mut MaterialCircuitState,
    costs: &mut CostClose,
    orders: &PeriodOrders,
    money_transfers: &mut Vec<MoneyTransferReceipt>,
) -> Result<Vec<OrderReceipt>> {
    let period = state.period;
    let mut receipts = Vec::with_capacity(orders.off_the_job.len());
    for order in &orders.off_the_job {
        let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
            return Err(MaterialCircuitError::MonetaryInvariant);
        };
        let terms = economy
            .employment
            .iter()
            .find(|row| row.member_id == order.member_id)
            .ok_or(MaterialCircuitError::PayrollInvariant)?;
        let (site_id, household) = (terms.site_id, terms.payee);
        let on_the_rolls = economy
            .member_labor
            .iter()
            .find(|row| row.period == period && row.member_id == order.member_id)
            .ok_or(MaterialCircuitError::PayrollInvariant)?
            .available_hours;
        let transfer_ordinal = if order.keep.micro_units() > 0 {
            let ordinal = next_ordinal(money_transfers)?;
            let sender = AccountId::Organization(order.organization);
            let recipient = AccountId::Household(household);
            money_transfers.push(economy.book.transfer_cash(
                sender,
                recipient,
                order.keep,
                CashTransferPurpose::MutualAid,
            )?);
            costs.cash_gift(sender, recipient, order.keep)?;
            Some(ordinal)
        } else {
            None
        };
        receipts.push(OrderReceipt::OffTheJob(OffTheJobReceipt {
            period,
            order: *order,
            site_id,
            household,
            hours: order.hours.min(on_the_rolls),
            transfer_ordinal,
        }));
    }
    Ok(receipts)
}

/// PF3: each payment from a fund, in key order, from the organization's account to the household's, as mutual aid.
///
/// # Errors
/// The monetary book's refusal, `RowLimit` or `MonetaryInvariant` when the state holds no money.
fn pay_funds(
    state: &mut MaterialCircuitState,
    costs: &mut CostClose,
    orders: &PeriodOrders,
    money_transfers: &mut Vec<MoneyTransferReceipt>,
) -> Result<Vec<OrderReceipt>> {
    let period = state.period;
    let mut receipts = Vec::with_capacity(orders.fund_payments.len());
    for order in &orders.fund_payments {
        let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
            return Err(MaterialCircuitError::MonetaryInvariant);
        };
        let transfer_ordinal = next_ordinal(money_transfers)?;
        let sender = AccountId::Organization(order.organization);
        let recipient = AccountId::Household(order.household);
        money_transfers.push(economy.book.transfer_cash(
            sender,
            recipient,
            order.amount,
            CashTransferPurpose::MutualAid,
        )?);
        costs.cash_gift(sender, recipient, order.amount)?;
        receipts.push(OrderReceipt::FundPayment(FundPaymentReceipt {
            period,
            order: *order,
            transfer_ordinal,
        }));
    }
    Ok(receipts)
}

/// The period's wages of a household net of the wage taxes it will be assessed on them: the same arithmetic
/// `collect_taxes` uses, on the accruals of the period (the cost book's tax base is 0 at this point of the close).
fn net_wages(
    state: &MaterialCircuitState,
    accruals: &[WageAccrualReceipt],
    payer: AccountId,
) -> Result<Currency> {
    let mut base = 0_i128;
    for accrual in accruals
        .iter()
        .filter(|a| a.payee == payer && a.period == state.period)
    {
        base = base
            .checked_add(accrual.amount.micro_units())
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    net_of_wage_tax(state, payer, Currency::from_micro_units(base))
}

/// `wages` less the wage taxes `payer` will be assessed on them, never less than nothing: each of its wage-income
/// taxes' share of them, rounded down, as `collect_taxes` assesses it.
fn net_of_wage_tax(
    state: &MaterialCircuitState,
    payer: AccountId,
    wages: Currency,
) -> Result<Currency> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Err(MaterialCircuitError::MonetaryInvariant);
    };
    let mut taxes = 0_i128;
    for row in economy
        .financial
        .taxes
        .iter()
        .filter(|row| row.payer == payer && row.basis == TaxBasis::WageIncome)
    {
        taxes = taxes
            .checked_add(financial::fraction(wages, u64::from(row.rate_bps), 10_000)?.micro_units())
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    let net = wages
        .micro_units()
        .checked_sub(taxes)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(Currency::from_micro_units(net.max(0)))
}

/// A household's `wages` of a period less the wage taxes it will be assessed on them, never less than nothing: the
/// arithmetic the close takes dues on (PF3), for a caller that weighs a part of a household group's pay (ADR348).
///
/// # Errors
/// `MonetaryInvariant` for a state without money; `Arithmetic` on overflow.
pub fn wages_net_of_tax(
    state: &MaterialCircuitState,
    household: FinalDemandPrincipalId,
    wages: Currency,
) -> Result<Currency> {
    net_of_wage_tax(state, AccountId::Household(household), wages)
}

/// The pay of a member share's own hours this period (ADR348 R6): the wages its group's member accrued, times the
/// share's hours over the hours the member offered, rounded down; nothing where the member offered none.
fn share_wages(
    state: &MaterialCircuitState,
    accruals: &[WageAccrualReceipt],
    order: &ShareDuesOrder,
    hours: &OrderedHours,
) -> Result<Currency> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Err(MaterialCircuitError::MonetaryInvariant);
    };
    let terms = economy
        .employment
        .iter()
        .find(|row| row.member_id == order.member_id)
        .ok_or(MaterialCircuitError::PayrollInvariant)?;
    let capacity = economy
        .member_labor
        .iter()
        .find(|row| row.period == state.period && row.member_id == order.member_id)
        .map_or(0, |row| row.available_hours);
    let offered = hours.offered(order.member_id, capacity)?;
    if offered == 0 {
        return Ok(Currency::from_micro_units(0));
    }
    let shift = crate::payments::member_shift_id(state.period, terms);
    let mut wages = 0_i128;
    for accrual in accruals
        .iter()
        .filter(|a| a.shift == shift && a.period == state.period)
    {
        wages = wages
            .checked_add(accrual.amount.micro_units())
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    wages
        .checked_mul(i128::from(order.hours.min(offered)))
        .map(|product| product / i128::from(offered))
        .map(Currency::from_micro_units)
        .ok_or(MaterialCircuitError::Arithmetic)
}

/// One share of wages the close takes: a household's dues on its whole pay, or a member share's on its own.
enum Taken<'a> {
    Whole(&'a WageShareOrder),
    Share(&'a ShareDuesOrder),
}

/// PF3, PF18: each share of wages, in key order: `share_bps` of the payer's wages of the period net of the taxes
/// to come, household to organization, as mutual aid; for a member share (ADR348 R6), of the pay of its own hours.
/// The receipts of both are shares of wages, in order of payer and organization, a group's shares in member order
/// (ADR360 R5): one receipt for each order. Nothing owed (no pay) moves nothing.
///
/// # Errors
/// The monetary book's refusal, `RowLimit`, `Arithmetic`, `PayrollInvariant` or `MonetaryInvariant` when the state
/// holds no money.
pub(crate) fn take_wage_shares(
    state: &mut MaterialCircuitState,
    costs: &mut CostClose,
    orders: &PeriodOrders,
    hours: &OrderedHours,
    wage_accruals: &[WageAccrualReceipt],
    money_transfers: &mut Vec<MoneyTransferReceipt>,
) -> Result<Vec<OrderReceipt>> {
    let period = state.period;
    let mut taken: Vec<Taken<'_>> = orders
        .wage_shares
        .iter()
        .map(Taken::Whole)
        .chain(orders.share_dues.iter().map(Taken::Share))
        .collect();
    // A household pays an organization dues whole or through its shares, never both; its shares come in member
    // order, one for each workplace where it has one (ADR360 R5).
    taken.sort_by_key(|row| match row {
        Taken::Whole(order) => (order.payer, order.organization, None),
        Taken::Share(order) => (order.payer, order.organization, Some(order.member_id)),
    });
    let mut receipts = Vec::with_capacity(taken.len());
    for row in taken {
        let (order, net) = match row {
            Taken::Whole(order) => (
                *order,
                net_wages(state, wage_accruals, AccountId::Household(order.payer))?,
            ),
            Taken::Share(order) => {
                let wages = share_wages(state, wage_accruals, order, hours)?;
                (
                    WageShareOrder {
                        payer: order.payer,
                        organization: order.organization,
                        share_bps: order.share_bps,
                    },
                    net_of_wage_tax(state, AccountId::Household(order.payer), wages)?,
                )
            }
        };
        let sender = AccountId::Household(order.payer);
        let recipient = AccountId::Organization(order.organization);
        let amount = financial::fraction(net, u64::from(order.share_bps), 10_000)?;
        let transfer_ordinal = if amount.micro_units() == 0 {
            None
        } else {
            let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
                return Err(MaterialCircuitError::MonetaryInvariant);
            };
            let ordinal = next_ordinal(money_transfers)?;
            money_transfers.push(economy.book.transfer_cash(
                sender,
                recipient,
                amount,
                CashTransferPurpose::MutualAid,
            )?);
            costs.cash_gift(sender, recipient, amount)?;
            Some(ordinal)
        };
        receipts.push(OrderReceipt::WageShare(WageShareReceipt {
            period,
            order,
            net_wages: net,
            amount,
            transfer_ordinal,
        }));
    }
    Ok(receipts)
}
