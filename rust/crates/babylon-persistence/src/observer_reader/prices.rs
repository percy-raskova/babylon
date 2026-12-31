//! What the work of a period got in money, place by place, against the hours that people gave (ADR461, ADR573).
//!
//! An hour of the world's work stands for so many dollars in a period: all the new money over all the hours that make
//! value, with unpaid work at home among them. Whoever gets more dollars for an hour than that gets the work of others,
//! and from whoever gets fewer prices take work and spread it over all who get more. Nobody hands it to anybody, and over
//! the world it comes to nothing. It is not imperial rent, which is what people's pay buys. No rule reads it and the
//! save holds none of it: this adds up the accounts that the game makes of each close.
use super::hours::{Day, Everybody};
use super::ObserverEconomyError;
use crate::economic_catalog::{CapturedEconomicCatalog, EconomicSourceView};
use crate::national_economy::World;
use crate::observer_material::ClosedFrame;
use crate::production_projection::value_against_price::ProductionValueAgainstPrice;
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_material_circuit::{CompanyId, SiteId};
use babylon_tick::value_accounts::{self, ValueReceipts};
use babylon_tick::value_price::{LabourAndMoney, Melt};
use std::collections::{BTreeMap, BTreeSet};

const REFUSED: ObserverEconomyError = ObserverEconomyError::InvalidProjection;

/// The hours that make value and the new money of the workplaces that sell, by where they stand and by whose they are.
/// What people give at home is in [`Day::at_home`] and gets no money.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prices {
    pub places: BTreeMap<EconomicLocation, LabourAndMoney>,
    pub companies: BTreeMap<CompanyId, LabourAndMoney>,
    pub sites: BTreeMap<SiteId, LabourAndMoney>,
    /// Every country's own row, with who holds it and what its owners drew from others.
    pub countries: ProductionValueAgainstPrice,
}

/// The hours somebody gave against the hours that the money got for them stands for, in micro-hours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Priced {
    pub given: u64,
    /// Below zero after a loss that was larger than the wages.
    pub got: i128,
}

impl Priced {
    /// Both sides of two together. `None` past the integers' range.
    #[must_use]
    pub fn plus(&self, other: &Self) -> Option<Self> {
        Some(Self {
            given: self.given.checked_add(other.given)?,
            got: self.got.checked_add(other.got)?,
        })
    }

    /// The work of others that prices brought. Below zero where they took work away.
    #[must_use]
    pub fn gain(&self) -> i128 {
        self.got - i128::from(self.given)
    }
}

fn plus(sum: &mut LabourAndMoney, other: &LabourAndMoney) -> Result<(), ObserverEconomyError> {
    let hours = sum.micro_hours.checked_add(other.micro_hours);
    let money = sum.money_micros.checked_add(other.money_micros);
    (sum.micro_hours, sum.money_micros) = hours.zip(money).ok_or(REFUSED)?;
    Ok(())
}

const NOTHING: LabourAndMoney = LabourAndMoney {
    micro_hours: 0,
    money_micros: 0,
};

impl Prices {
    /// The accounts of a close, added up. `None` where the scenario keeps no accounts of value against price.
    pub(super) fn of(
        capture: &CapturedEconomicCatalog,
        close: &ClosedFrame<'_>,
    ) -> Result<Option<Self>, ObserverEconomyError> {
        let EconomicSourceView::National {
            value: Some(value), ..
        } = capture.view().sources
        else {
            return Ok(None);
        };
        let receipts = close.receipts;
        let page = value_accounts::read(
            &ValueReceipts {
                labor_use: &receipts.member_labor_use,
                wages: &receipts.wage_accruals,
                income: &receipts.income,
                household_time: &receipts.household_time,
            },
            &value.trades,
        )
        .map_err(|_| REFUSED)?;
        let countries =
            ProductionValueAgainstPrice::by_place(&page, &receipts.money_transfers, value)
                .map_err(|_| REFUSED)?;
        let mut sums = Self {
            countries,
            ..Self::default()
        };
        for site in &capture.opening().sites {
            if let Some(work) = page.workplaces.get(&site.site_id) {
                plus(sums.places.entry(site.location).or_insert(NOTHING), work)?;
            }
        }
        for row in capture
            .national_companies()
            .iter()
            .flat_map(|all| &all.members)
        {
            if let Some(work) = page.workplaces.get(&row.site) {
                plus(
                    sums.companies.entry(row.company.id()).or_insert(NOTHING),
                    work,
                )?;
            }
        }
        sums.sites = page.workplaces;
        Ok(Some(sums))
    }

    /// What the workplaces of some places gave and got together.
    /// # Errors
    /// Refuses a sum that leaves its range.
    pub fn over(
        &self,
        places: impl IntoIterator<Item = EconomicLocation>,
    ) -> Result<LabourAndMoney, ObserverEconomyError> {
        let mut sum = NOTHING;
        for work in places.into_iter().filter_map(|at| self.places.get(&at)) {
            plus(&mut sum, work)?;
        }
        Ok(sum)
    }

    /// Which part of the world every country stood in, dependencies left out; none inside for the United States.
    #[must_use]
    pub fn worlds(
        &self,
        apart: &BTreeSet<EconomicLocation>,
    ) -> Vec<(Option<EconomicLocation>, World)> {
        let regions = apart.iter().filter_map(|place| match place {
            EconomicLocation::Foreign(region) => Some(*region),
            _ => None,
        });
        let left: BTreeSet<ForeignCounterpart> = regions.collect();
        self.countries.worlds(&left).unwrap_or_default()
    }

    /// The money that an hour of the world's work stands for: these workplaces' money over their hours and those of
    /// every home.
    pub(super) fn melt<'a>(&self, homes: impl IntoIterator<Item = &'a Day>) -> Option<Melt> {
        let at_home = homes
            .into_iter()
            .try_fold(0_u64, |sum, day| sum.checked_add(day.at_home))?;
        let homes = LabourAndMoney::home(at_home)?;
        let mut members: Vec<_> = self.places.values().copied().collect();
        members.push(homes);
        Melt::of(&members)
    }
}

impl Everybody {
    /// The hours of `work`, and of `at_home` more that got no money, against the hours that its money stands for.
    /// `None` where the game keeps no accounts of it.
    #[must_use]
    pub fn priced(&self, work: &LabourAndMoney, at_home: u64) -> Option<Priced> {
        let melt = self.melt?;
        let stands_for = work
            .money_micros
            .unsigned_abs()
            .checked_mul(u128::from(melt.micro_hours))?
            / melt.money_micros;
        let stands_for = i128::try_from(stands_for).ok()?;
        Some(Priced {
            given: at_home
                .checked_mul(1_000_000)?
                .checked_add(work.micro_hours)?,
            got: if work.money_micros < 0 {
                -stands_for
            } else {
                stands_for
            },
        })
    }

    /// What an hour of the world's work stands for, in millionths of the currency unit.
    #[must_use]
    pub fn an_hour_stands_for(&self) -> Option<i128> {
        let melt = self.melt?;
        let rate = melt.money_micros.checked_mul(1_000_000)? / u128::from(melt.micro_hours);
        i128::try_from(rate).ok()
    }
}

#[cfg(test)]
#[path = "prices_tests.rs"]
mod tests;
