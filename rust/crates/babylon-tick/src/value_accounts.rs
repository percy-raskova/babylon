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
    SiteId, WageAccrualReceipt,
};
use std::collections::BTreeMap;

/// What the accounts need to know of a workplace's trade.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValueTerms {
    /// The share of its hours that makes value, in ten-thousandths.
    pub making_bps: u16,
    /// Whether it sells a service, which is used as it is made: then all it sold for beyond its new money is what
    /// it used up. A workplace that sells goods on passes their cost to the buyer, so none of it counts so.
    pub sells_a_service: bool,
}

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

/// Read the accounts of one period. `terms` names every workplace that sells; a site it does not name is left out.
///
/// # Errors
/// `Statement` for a workplace whose statement does not add up; `Arithmetic`.
pub fn read(
    receipts: &ValueReceipts<'_>,
    terms: &BTreeMap<SiteId, ValueTerms>,
) -> Result<ValueAgainstPricePage, ValueAccountsError> {
    let worked = worked_by_site(receipts)?;
    let mut workplaces = BTreeMap::new();
    for row in receipts.income {
        let AccountId::Site(site) = row.account else {
            continue;
        };
        let Some(terms) = terms.get(&site) else {
            continue;
        };
        let worked = worked.get(&site).copied().unwrap_or_default();
        let earned = row
            .statement
            .operating_income()
            .map_err(|_| ValueAccountsError::Statement(site))?
            .micro_units();
        let new_money = add(worked.wages_micros, earned)?;
        let used_up = if terms.sells_a_service {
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
        let member = LabourAndMoney::workplace(
            worked.hours,
            u64::from(terms.making_bps),
            new_money,
            used_up,
        )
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
mod tests;
