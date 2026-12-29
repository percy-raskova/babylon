//! Every workplace's and every home's labour against its money in one closed period (ADR461), read from the
//! period's own receipts. Nothing is stored for it and no rule reads it.
//!
//! A workplace gives the hours worked in it, idle hours left out, by the share of its trade's hours that makes
//! value. It gets the period's new money: the wages it accrued and its operating income, which stands after its
//! supplies and its machines' wear at the prices paid for them. So what was paid for inputs is on neither side, and
//! no rate between hours and money of another period is used. The part of a trade that only takes a share gets
//! besides what it used up, because that passes into no good and is paid out of the share.
//!
//! A home gives the unpaid hours worked in it and gets nothing. Public provision, which no price pays for, is left
//! out.

use crate::value_price::{LabourAndMoney, Melt};
use babylon_material_circuit::{
    AccountId, FinalDemandPrincipalId, HouseholdTimeReceipt, IncomeReceipt, MemberLaborUseReceipt,
    SiteId, TradeTerms, WageAccrualReceipt,
};
use std::collections::BTreeMap;

/// The receipts of one closed period that the accounts read.
#[derive(Clone, Copy, Debug)]
pub struct ValueReceipts<'a> {
    /// The hours of every member of every workplace.
    pub labor_use: &'a [MemberLaborUseReceipt],
    /// The wages accrued.
    pub wages: &'a [WageAccrualReceipt],
    /// Every account's statement.
    pub income: &'a [IncomeReceipt],
    /// Every household's day.
    pub household_time: &'a [HouseholdTimeReceipt],
}

/// Closed refusals of the accounts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueAccountsError {
    /// A figure left the range of the numbers.
    Arithmetic,
    /// A statement whose flows do not add up.
    Statement(SiteId),
    /// An account that stands in no country.
    Unplaced(AccountId),
}

/// Value against price as one period closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValueAgainstPricePage {
    /// The money an hour of labour stands for, homes included; none where nothing was earned or worked.
    pub melt: Option<Melt>,
    /// Every workplace that sells, by its site.
    pub workplaces: BTreeMap<SiteId, LabourAndMoney>,
    /// Every home, by its household.
    pub homes: BTreeMap<FinalDemandPrincipalId, LabourAndMoney>,
}

#[derive(Clone, Copy, Default)]
struct Worked {
    hours: u64,
    wages_micros: i128,
}

/// Read the accounts of one period. `trades` names every workplace that sells; one that no trade names, or whose
/// trade no price pays for, is left out.
///
/// # Errors
/// `Statement` for a workplace whose statement does not add up; `Arithmetic`.
pub fn read(
    receipts: &ValueReceipts<'_>,
    trades: &[TradeTerms],
) -> Result<ValueAgainstPricePage, ValueAccountsError> {
    let worked = worked_by_site(receipts)?;
    let terms = terms_by_site(trades);
    let mut workplaces = BTreeMap::new();
    for row in receipts.income {
        let AccountId::Site(site) = row.account else {
            continue;
        };
        let Some((making_bps, sells_a_service)) = terms.get(&site).copied() else {
            continue;
        };
        let worked = worked.get(&site).copied().unwrap_or_default();
        let earned = row
            .statement
            .operating_income()
            .map_err(|_| ValueAccountsError::Statement(site))?
            .micro_units();
        let new_money = add(worked.wages_micros, earned)?;
        let used_up = if sells_a_service {
            let beyond = row
                .statement
                .sales
                .micro_units()
                .checked_sub(new_money)
                .ok_or(ValueAccountsError::Arithmetic)?;
            u64::try_from(beyond.max(0)).map_err(|_| ValueAccountsError::Arithmetic)?
        } else {
            0
        };
        let member =
            LabourAndMoney::workplace(worked.hours, u64::from(making_bps), new_money, used_up)
                .ok_or(ValueAccountsError::Arithmetic)?;
        workplaces.insert(site, member);
    }
    let homes: BTreeMap<_, _> = receipts
        .household_time
        .iter()
        .map(|row| {
            let home = LabourAndMoney::home(row.unpaid_allocated_hours)
                .ok_or(ValueAccountsError::Arithmetic)?;
            Ok((row.principal_id, home))
        })
        .collect::<Result<_, _>>()?;
    let members: Vec<_> = workplaces.values().chain(homes.values()).copied().collect();
    Ok(ValueAgainstPricePage {
        melt: Melt::of(&members),
        workplaces,
        homes,
    })
}

/// Every workplace that sells: the part of its hours that makes value, and whether it sells a service.
fn terms_by_site(trades: &[TradeTerms]) -> BTreeMap<SiteId, (u16, bool)> {
    trades
        .iter()
        .filter_map(|trade| Some((trade, trade.making_bps?)))
        .flat_map(|(trade, making)| {
            trade
                .sites
                .iter()
                .map(move |site| (*site, (making, trade.sells_a_service)))
        })
        .collect()
}

/// Each workplace's hours worked, idle ones left out, and the wages it accrued.
fn worked_by_site(
    receipts: &ValueReceipts<'_>,
) -> Result<BTreeMap<SiteId, Worked>, ValueAccountsError> {
    let mut worked = BTreeMap::<SiteId, Worked>::new();
    for row in receipts.labor_use {
        let hours = [
            row.production_hours,
            row.handling_hours,
            row.maintenance_hours,
            row.installation_hours,
        ]
        .into_iter()
        .try_fold(0_u64, u64::checked_add)
        .ok_or(ValueAccountsError::Arithmetic)?;
        let site = worked.entry(row.site_id).or_default();
        site.hours = site
            .hours
            .checked_add(hours)
            .ok_or(ValueAccountsError::Arithmetic)?;
    }
    for row in receipts.wages {
        if let AccountId::Site(site) = row.employer {
            let site = worked.entry(site).or_default();
            site.wages_micros = add(site.wages_micros, row.amount.micro_units())?;
        }
    }
    Ok(worked)
}

fn add(a: i128, b: i128) -> Result<i128, ValueAccountsError> {
    a.checked_add(b).ok_or(ValueAccountsError::Arithmetic)
}

#[cfg(test)]
#[path = "value_accounts_tests.rs"]
pub(crate) mod tests;
