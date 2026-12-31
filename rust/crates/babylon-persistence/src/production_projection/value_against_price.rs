//! Value against price as a period closed (ADR461): by country, the hours its workplaces and its homes gave, the money
//! they got and the profit that crossed its border. Read from the period's receipts; nothing is stored for it and no
//! rule reads it.

use crate::national_economy::{Holder, ProfitFromAbroad, ValueOpening, World};
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_kernel::opposition::Sides;
use babylon_material_circuit::{
    AccountId, CashTransferPurpose, MoneyLocation, MoneyTransferPurpose, MoneyTransferReceipt,
};
use babylon_tick::material_world::MaterialTickReceipts;
use babylon_tick::value_accounts::{
    self, ValueAccountsError, ValueAgainstPricePage, ValueReceipts,
};
use babylon_tick::value_price::{LabourAndMoney, Melt};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The accounts of one period, one row a country. The rate between money and hours is the whole world's, so a reader
/// takes it from all the rows together.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionValueAgainstPrice {
    /// The United States first, then the countries and regions abroad, then its dependencies.
    pub places: Vec<ProductionPlaceValue>,
}

/// What one country's people gave in hours and got in money over the period.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionPlaceValue {
    /// Absent for the United States, whose counties stand together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<EconomicLocation>,
    /// Who held the country as the game opened. Absent for a dependency, which the United States holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opened_held_by: Option<Holder>,
    /// How many people lived there as the game opened.
    pub people: u64,
    /// Micro-hours that made value in its workplaces.
    pub workplace_micro_hours: u64,
    /// Micro-hours of unpaid work in its homes, which got no money.
    pub home_micro_hours: u64,
    /// The period's new money of its workplaces, in micro-units: wages and operating income. Below zero after a
    /// loss larger than the wages.
    pub money_micro_units: i128,
    /// Profit its owners got from other countries less what went to owners abroad, in micro-units.
    pub profit_from_abroad_micro_units: i128,
    /// Profit its owners got from other countries, in micro-units, with nothing taken off.
    pub profit_drawn_micro_units: u64,
}

impl ProductionPlaceValue {
    /// The profit its owners drew from other countries, and its people.
    #[must_use]
    pub const fn drawn(&self) -> ProfitFromAbroad {
        ProfitFromAbroad {
            micros: self.profit_drawn_micro_units,
            people: self.people,
        }
    }

    /// Its hours, paid and unpaid, and its workplaces' money. None past the integers' range.
    #[must_use]
    pub fn labour_and_money(&self) -> Option<LabourAndMoney> {
        Some(LabourAndMoney {
            micro_hours: self
                .workplace_micro_hours
                .checked_add(self.home_micro_hours)?,
            money_micros: self.money_micro_units,
        })
    }
}

impl ProductionValueAgainstPrice {
    /// The accounts of the period the receipts closed.
    ///
    /// # Errors
    /// `Statement` for a workplace whose statement does not add up; `Unplaced` for an account the opening does not
    /// place; `Arithmetic`.
    pub fn read(
        receipts: &MaterialTickReceipts,
        opening: &ValueOpening,
    ) -> Result<Self, ValueAccountsError> {
        let page = value_accounts::read(
            &ValueReceipts {
                labor_use: &receipts.member_labor_use,
                wages: &receipts.wage_accruals,
                income: &receipts.income,
                household_time: &receipts.household_time,
            },
            &opening.trades,
        )?;
        Self::by_place(&page, &receipts.money_transfers, opening)
    }

    /// The page's workplaces and homes and the period's payouts to owners, added up by country.
    pub(crate) fn by_place(
        page: &ValueAgainstPricePage,
        transfers: &[MoneyTransferReceipt],
        opening: &ValueOpening,
    ) -> Result<Self, ValueAccountsError> {
        let mut places = Places {
            opening,
            rows: BTreeMap::new(),
        };
        let overflow = ValueAccountsError::Arithmetic;
        for (site, member) in &page.workplaces {
            let row = places.of(AccountId::Site(*site))?;
            row.workplace_micro_hours = row
                .workplace_micro_hours
                .checked_add(member.micro_hours)
                .ok_or(overflow)?;
            row.money_micro_units = row
                .money_micro_units
                .checked_add(member.money_micros)
                .ok_or(overflow)?;
        }
        for (home, member) in &page.homes {
            let row = places.of(AccountId::Household(*home))?;
            row.home_micro_hours = row
                .home_micro_hours
                .checked_add(member.micro_hours)
                .ok_or(overflow)?;
        }
        for (from, to, micros) in transfers.iter().filter_map(payout) {
            if places.country(from)? != places.country(to)? {
                let row = places.of(to)?;
                row.profit_drawn_micro_units = u64::try_from(micros)
                    .ok()
                    .and_then(|micros| row.profit_drawn_micro_units.checked_add(micros))
                    .ok_or(overflow)?;
            }
            for (account, change) in [(from, -micros), (to, micros)] {
                let row = places.of(account)?;
                row.profit_from_abroad_micro_units = row
                    .profit_from_abroad_micro_units
                    .checked_add(change)
                    .ok_or(overflow)?;
            }
        }
        Ok(Self {
            places: places.rows.into_values().collect(),
        })
    }

    /// The money an hour of labour stands for, the world over, unpaid hours included. None where nothing was
    /// worked or earned.
    #[must_use]
    pub fn melt(&self) -> Option<Melt> {
        let members = self
            .places
            .iter()
            .map(ProductionPlaceValue::labour_and_money)
            .collect::<Option<Vec<_>>>()?;
        Melt::of(&members)
    }

    /// Where every country stood in the period, dependencies left out: `broken_away` are the regions that their working
    /// people hold by now. None past the integers' range.
    #[must_use]
    pub fn worlds(
        &self,
        broken_away: &BTreeSet<ForeignCounterpart>,
    ) -> Option<Vec<(Option<EconomicLocation>, World)>> {
        let line = self
            .places
            .iter()
            .filter(|row| row.opened_held_by == Some(Holder::RulersOnACut))
            .try_fold(ProfitFromAbroad::default(), |sum, row| {
                sum.with(row.drawn())
            })?;
        let holds_itself = |row: &ProductionPlaceValue| match row.place {
            Some(EconomicLocation::Foreign(country)) => broken_away.contains(&country),
            _ => false,
        };
        let worlds = self
            .places
            .iter()
            .filter_map(|row| {
                let holder = if holds_itself(row) {
                    Holder::WorkingPeople
                } else {
                    row.opened_held_by?
                };
                Some((row.place, World::read(holder, row.drawn(), line)))
            })
            .collect();
        Some(worlds)
    }

    /// Each country's hours given against the hours its money stands for, on the world's rate. Where B leads, it
    /// gets labour from others.
    #[must_use]
    pub fn sides(&self) -> Option<Vec<(Option<EconomicLocation>, Sides)>> {
        let melt = self.melt()?;
        self.places
            .iter()
            .map(|row| Some((row.place, row.labour_and_money()?.sides(&melt)?)))
            .collect()
    }
}

/// The rows as they fill.
struct Places<'a> {
    opening: &'a ValueOpening,
    rows: BTreeMap<Option<EconomicLocation>, ProductionPlaceValue>,
}

impl Places<'_> {
    /// The country the opening puts an account in.
    fn country(&self, account: AccountId) -> Result<Option<EconomicLocation>, ValueAccountsError> {
        self.opening
            .countries
            .get(&account)
            .copied()
            .ok_or(ValueAccountsError::Unplaced(account))
    }

    fn of(&mut self, account: AccountId) -> Result<&mut ProductionPlaceValue, ValueAccountsError> {
        let place = self.country(account)?;
        let opened_held_by = match place {
            Some(EconomicLocation::Foreign(country)) => self.opening.holders.get(&country).copied(),
            Some(EconomicLocation::Dependency(_)) => None,
            Some(EconomicLocation::County(_)) | None => Some(Holder::OwnOwners),
        };
        let people = self.opening.people.get(&place).copied().unwrap_or(0);
        Ok(self
            .rows
            .entry(place)
            .or_insert_with(|| ProductionPlaceValue {
                place,
                opened_held_by,
                people,
                workplace_micro_hours: 0,
                home_micro_hours: 0,
                money_micro_units: 0,
                profit_from_abroad_micro_units: 0,
                profit_drawn_micro_units: 0,
            }))
    }
}

/// A payout of profit to an owner: who paid it, who got it, and how much.
fn payout(row: &MoneyTransferReceipt) -> Option<(AccountId, AccountId, i128)> {
    match (row.purpose, row.debit.location, row.credit.location) {
        (
            MoneyTransferPurpose::Cash(CashTransferPurpose::OwnershipDistribution),
            MoneyLocation::Cash(from),
            MoneyLocation::Cash(to),
        ) => Some((from, to, row.credit.delta.micro_units())),
        _ => None,
    }
}

#[cfg(test)]
#[path = "value_against_price_tests.rs"]
mod tests;
