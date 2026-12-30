//! The check of the orders against the opening state, as a whole and before anything closes.

use super::error::{OrderKind, PeriodOrderError};
use super::model::PeriodOrders;
use crate::{
    AccountId, CircuitAccounting, EmploymentTerms, LaborCompensation, MaterialCatalog,
    MaterialCircuitState, MonetaryCircuit, StaffingMemberId,
};
use babylon_kernel::currency::Currency;
use std::collections::BTreeMap;

/// Whether every key of the rows is greater than the one before: sorted, and no key twice.
fn increasing<T, K: Ord>(rows: &[T], key: impl Fn(&T) -> K) -> bool {
    rows.windows(2).all(|pair| key(&pair[0]) < key(&pair[1]))
}

/// Every list strictly increasing by its key (the keys are those of `PeriodOrders`).
///
/// # Errors
/// `NotCanonical` for a list out of its key order or a key twice.
pub(crate) fn canonical(orders: &PeriodOrders) -> Result<(), PeriodOrderError> {
    let held = increasing(&orders.rates, |r| (r.site_id, r.unit_id))
        && increasing(&orders.withheld, |r| r.member_id)
        && increasing(&orders.above_rolls, |r| r.member_id)
        && increasing(&orders.floors, |r| r.pool_id)
        && increasing(&orders.moves, |r| (r.host_pool, r.to_member, r.from_member))
        && increasing(&orders.fund_payments, |r| (r.organization, r.household))
        && increasing(&orders.wage_shares, |r| (r.payer, r.organization))
        && increasing(&orders.organization_payments, |r| (r.organization, r.payee))
        && increasing(&orders.withheld_hours, |r| r.member_id)
        && increasing(&orders.share_dues, |r| {
            (r.payer, r.organization, r.member_id)
        })
        && increasing(&orders.common_harvests, |r| {
            (r.location, r.good_id, r.unit_id)
        })
        && increasing(&orders.off_the_job, |r| (r.organization, r.person));
    // A member withholds a share of its hours or exact hours, never both; a household pays an organization
    // dues on its whole pay or on a member share's, never both (ADR348).
    let apart = orders.withheld_hours.iter().all(|row| {
        orders
            .withheld
            .binary_search_by_key(&row.member_id, |other| other.member_id)
            .is_err()
    }) && orders.share_dues.iter().all(|row| {
        orders
            .wage_shares
            .binary_search_by_key(&(row.payer, row.organization), |other| {
                (other.payer, other.organization)
            })
            .is_err()
    });
    if held && apart {
        Ok(())
    } else {
        Err(PeriodOrderError::NotCanonical)
    }
}

/// The first kind of order, in the order of the plan, that is not built and is asked for.
fn first_not_built(orders: &PeriodOrders) -> Option<OrderKind> {
    [
        (!orders.above_rolls.is_empty(), OrderKind::AboveRolls),
        (!orders.floors.is_empty(), OrderKind::Floor),
        (!orders.moves.is_empty(), OrderKind::Staffing),
    ]
    .into_iter()
    .find_map(|(asked, kind)| asked.then_some(kind))
}

/// Rates (PF1): each positive, at a workplace and unit with at least one row paid a wage.
///
/// # Errors
/// `RateNotPositive`, `NoWageAt`.
fn check_rates(economy: &MonetaryCircuit, orders: &PeriodOrders) -> Result<(), PeriodOrderError> {
    for order in &orders.rates {
        if order.rate.micro_units() <= 0 {
            return Err(PeriodOrderError::RateNotPositive {
                site_id: order.site_id,
            });
        }
        let waged = economy.employment.iter().any(|terms| {
            (terms.site_id, terms.unit_id) == (order.site_id, order.unit_id)
                && matches!(terms.compensation, LaborCompensation::Wage(_))
        });
        if !waged {
            return Err(PeriodOrderError::NoWageAt {
                site_id: order.site_id,
                unit_id: order.unit_id,
            });
        }
    }
    Ok(())
}

/// Check the orders against the opening: nothing is changed, the first refusal is returned.
///
/// # Errors
/// A `PeriodOrderError`, in the order of the plan's Task 1, Step 6.
pub(crate) fn validate(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
    orders: &PeriodOrders,
) -> Result<(), PeriodOrderError> {
    if orders.period != opening.period {
        return Err(PeriodOrderError::WrongPeriod {
            orders: orders.period,
            opening: opening.period,
        });
    }
    if orders.is_empty() {
        return Ok(());
    }
    let CircuitAccounting::Monetary(economy) = &opening.accounting else {
        return Err(PeriodOrderError::NotMonetary);
    };
    canonical(orders)?;
    if let Some(kind) = first_not_built(orders) {
        return Err(PeriodOrderError::NotBuilt(kind));
    }
    check_rates(economy, orders)?;
    // Hours withheld (PF2): each names a member on the rolls whose terms are a wage, and a share of 1 to 10_000.
    for order in &orders.withheld {
        waged_member(economy, order.member_id)?;
        if order.share_bps == 0 || order.share_bps > 10_000 {
            return Err(PeriodOrderError::ShareOutOfRange {
                member_id: order.member_id,
                share_bps: order.share_bps,
            });
        }
    }
    // Hours withheld exactly (ADR348): each names a member paid a wage, and at least one hour.
    for order in &orders.withheld_hours {
        waged_member(economy, order.member_id)?;
        if order.hours == 0 {
            return Err(PeriodOrderError::NoHours {
                member_id: order.member_id,
            });
        }
    }
    let household_known = |household| {
        opening
            .final_demand_principals
            .iter()
            .any(|principal| principal.id == household)
    };
    for payment in &orders.fund_payments {
        if economy
            .book
            .cash(AccountId::Organization(payment.organization))
            .is_err()
        {
            return Err(PeriodOrderError::UnknownOrganization(payment.organization));
        }
        if !household_known(payment.household) {
            return Err(PeriodOrderError::UnknownHousehold(payment.household));
        }
        if payment.amount.micro_units() <= 0 {
            return Err(PeriodOrderError::PaymentNotPositive);
        }
    }
    validate_organization_payments(economy, orders)?;
    validate_off_the_job(economy, orders)?;
    check_funds(economy, orders)?;
    for share in &orders.wage_shares {
        if !household_known(share.payer) {
            return Err(PeriodOrderError::UnknownHousehold(share.payer));
        }
        if economy
            .book
            .cash(AccountId::Organization(share.organization))
            .is_err()
        {
            return Err(PeriodOrderError::UnknownOrganization(share.organization));
        }
        if share.share_bps == 0 || share.share_bps > 10_000 {
            return Err(PeriodOrderError::WageShareOutOfRange {
                payer: share.payer,
                share_bps: share.share_bps,
            });
        }
    }
    validate_share_dues(economy, orders)?;
    validate_common_harvests(catalog, opening, orders)
}

/// The member a withheld order names: on the rolls, its terms a wage.
///
/// # Errors
/// `UnknownMember`, `NotAWage`.
fn waged_member(
    economy: &MonetaryCircuit,
    member_id: StaffingMemberId,
) -> Result<&EmploymentTerms, PeriodOrderError> {
    let terms = economy
        .employment
        .iter()
        .find(|row| row.member_id == member_id)
        .ok_or(PeriodOrderError::UnknownMember(member_id))?;
    if !matches!(terms.compensation, LaborCompensation::Wage(_)) {
        return Err(PeriodOrderError::NotAWage { member_id });
    }
    Ok(terms)
}

/// Each member share's dues (ADR348): to an organization the book holds, a share of 1 to `10_000`, at least one
/// hour, through a member paid a wage that is the payer's own.
///
/// # Errors
/// `UnknownOrganization`, `WageShareOutOfRange`, `NoHours`, `UnknownMember`, `NotAWage`, `NotThePayers`.
fn validate_share_dues(
    economy: &MonetaryCircuit,
    orders: &PeriodOrders,
) -> Result<(), PeriodOrderError> {
    for share in &orders.share_dues {
        if economy
            .book
            .cash(AccountId::Organization(share.organization))
            .is_err()
        {
            return Err(PeriodOrderError::UnknownOrganization(share.organization));
        }
        if share.share_bps == 0 || share.share_bps > 10_000 {
            return Err(PeriodOrderError::WageShareOutOfRange {
                payer: share.payer,
                share_bps: share.share_bps,
            });
        }
        if share.hours == 0 {
            return Err(PeriodOrderError::NoHours {
                member_id: share.member_id,
            });
        }
        if waged_member(economy, share.member_id)?.payee != share.payer {
            return Err(PeriodOrderError::NotThePayers {
                member_id: share.member_id,
                payer: share.payer,
            });
        }
    }
    Ok(())
}

/// Each harvest from common land (ADR441) and each service members give: at least one unit, of a good or service that a
/// household of the place needs.
///
/// # Errors
/// `NoHarvest`.
fn validate_common_harvests(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
    orders: &PeriodOrders,
) -> Result<(), PeriodOrderError> {
    for harvest in &orders.common_harvests {
        let needed = catalog.household_needs.iter().any(|need| {
            (need.good_id, need.unit_id) == (harvest.good_id, harvest.unit_id)
                && opening
                    .final_demand_principals
                    .iter()
                    .any(|row| row.id == need.principal_id && row.location == harvest.location)
        });
        if harvest.quantity == 0 || !needed {
            return Err(PeriodOrderError::NoHarvest {
                good_id: harvest.good_id,
            });
        }
    }
    Ok(())
}

/// An organization's people off the job (ADR505): each through a member paid a wage, at least one hour, a keep of
/// nothing or more, from an organization the book holds.
///
/// # Errors
/// `UnknownOrganization`, `UnknownMember`, `NotAWage`, `NoHours`, `PaymentNotPositive`.
fn validate_off_the_job(
    economy: &MonetaryCircuit,
    orders: &PeriodOrders,
) -> Result<(), PeriodOrderError> {
    for order in &orders.off_the_job {
        if economy
            .book
            .cash(AccountId::Organization(order.organization))
            .is_err()
        {
            return Err(PeriodOrderError::UnknownOrganization(order.organization));
        }
        waged_member(economy, order.member_id)?;
        if order.hours == 0 {
            return Err(PeriodOrderError::NoHours {
                member_id: order.member_id,
            });
        }
        if order.keep.micro_units() < 0 {
            return Err(PeriodOrderError::PaymentNotPositive);
        }
    }
    Ok(())
}

/// Each organization's payment: from an organization the book holds, a positive amount, to a workplace's, a
/// company's or a public account the book holds; never to a household's or an organization's, which have their own
/// orders (payments from a fund, shares of wages).
///
/// # Errors
/// `UnknownOrganization`, `PayeeNotPayable` or `PaymentNotPositive`.
fn validate_organization_payments(
    economy: &MonetaryCircuit,
    orders: &PeriodOrders,
) -> Result<(), PeriodOrderError> {
    for payment in &orders.organization_payments {
        if economy
            .book
            .cash(AccountId::Organization(payment.organization))
            .is_err()
        {
            return Err(PeriodOrderError::UnknownOrganization(payment.organization));
        }
        let payable = matches!(
            payment.payee,
            AccountId::Site(_) | AccountId::Company(_) | AccountId::Public(_)
        ) && economy.book.cash(payment.payee).is_ok();
        if !payable {
            return Err(PeriodOrderError::PayeeNotPayable(payment.payee));
        }
        if payment.amount.micro_units() <= 0 {
            return Err(PeriodOrderError::PaymentNotPositive);
        }
    }
    Ok(())
}

/// What each organization is ordered to pay at the opening, its own payments, the keep of those it feeds and its
/// payments from a fund together,
/// is no more than its cash.
///
/// # Errors
/// `Arithmetic` on overflow; `UnknownOrganization`; `FundShort`.
fn check_funds(economy: &MonetaryCircuit, orders: &PeriodOrders) -> Result<(), PeriodOrderError> {
    let mut ordered: BTreeMap<_, i128> = BTreeMap::new();
    let payments = orders
        .organization_payments
        .iter()
        .map(|payment| (payment.organization, payment.amount))
        .chain(
            orders
                .fund_payments
                .iter()
                .map(|payment| (payment.organization, payment.amount)),
        )
        .chain(
            orders
                .off_the_job
                .iter()
                .map(|order| (order.organization, order.keep)),
        );
    for (organization, amount) in payments {
        let sum = ordered.entry(organization).or_insert(0);
        *sum = sum
            .checked_add(amount.micro_units())
            .ok_or(PeriodOrderError::Arithmetic)?;
    }
    for (organization, sum) in ordered {
        let cash = economy
            .book
            .cash(AccountId::Organization(organization))
            .map_err(|_| PeriodOrderError::UnknownOrganization(organization))?;
        if sum > cash.micro_units() {
            return Err(PeriodOrderError::FundShort {
                organization,
                cash,
                ordered: Currency::from_micro_units(sum),
            });
        }
    }
    Ok(())
}
