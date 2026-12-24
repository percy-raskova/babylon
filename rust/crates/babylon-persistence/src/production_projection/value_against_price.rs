//! Value against price as a period closed (ADR461): by country, the hours its workplaces and its homes gave and the
//! money they got. Read from the period's receipts; nothing is stored for it and no rule reads it.

use super::{ProductionProjectionError, Result};
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::opposition::Sides;
use babylon_material_circuit::{FinalDemandPrincipalId, SiteId};
use babylon_tick::material_world::MaterialTickReceipts;
use babylon_tick::value_accounts::{
    self, ValueAccountsError, ValueAgainstPricePage, ValueReceipts, ValueTerms,
};
use babylon_tick::value_price::{LabourAndMoney, Melt};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The accounts of one period, one row a country. The rate between money and hours is the whole world's, so a reader
/// takes it from all the rows together.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionValueAgainstPrice {
    /// The United States first, then its dependencies and the countries and regions abroad.
    pub places: Vec<ProductionPlaceValue>,
}

/// What one country's people gave in hours and got in money over the period.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionPlaceValue {
    /// Absent for the United States, whose counties stand together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<EconomicLocation>,
    /// Micro-hours that made value in its workplaces.
    pub workplace_micro_hours: u64,
    /// Micro-hours of unpaid work in its homes, which got no money.
    pub home_micro_hours: u64,
    /// The period's new money of its workplaces, in micro-units: wages and operating income. Below zero after a
    /// loss larger than the wages.
    pub money_micro_units: i128,
}

impl ProductionPlaceValue {
    /// Its hours, paid and unpaid, and its money. None past the integers' range.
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
    /// The page's workplaces and homes, added up by country.
    fn by_place(
        page: &ValueAgainstPricePage,
        site_place: &BTreeMap<SiteId, EconomicLocation>,
        home_place: &BTreeMap<FinalDemandPrincipalId, EconomicLocation>,
    ) -> Result<Self> {
        let mut places = BTreeMap::<Option<EconomicLocation>, ProductionPlaceValue>::new();
        let overflow = ProductionProjectionError::Arithmetic;
        for (site, member) in &page.workplaces {
            let location = *site_place
                .get(site)
                .ok_or(ProductionProjectionError::State)?;
            let row = places.entry(country(location)).or_default();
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
            let location = *home_place
                .get(home)
                .ok_or(ProductionProjectionError::State)?;
            let row = places.entry(country(location)).or_default();
            row.home_micro_hours = row
                .home_micro_hours
                .checked_add(member.micro_hours)
                .ok_or(overflow)?;
        }
        Ok(Self {
            places: places
                .into_iter()
                .map(|(place, row)| ProductionPlaceValue { place, ..row })
                .collect(),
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

/// The country a location is accounted in; none for the United States.
const fn country(location: EconomicLocation) -> Option<EconomicLocation> {
    match location {
        EconomicLocation::County(_) => None,
        abroad => Some(abroad),
    }
}

/// The accounts of the period the receipts closed.
///
/// # Errors
/// `State` for a workplace whose statement does not add up, or a home or workplace the opening does not place;
/// `Arithmetic`.
pub(super) fn project(
    receipts: &MaterialTickReceipts,
    terms: &BTreeMap<SiteId, ValueTerms>,
    site_place: &BTreeMap<SiteId, EconomicLocation>,
    home_place: &BTreeMap<FinalDemandPrincipalId, EconomicLocation>,
) -> Result<ProductionValueAgainstPrice> {
    let page = value_accounts::read(
        &ValueReceipts {
            labor_use: &receipts.member_labor_use,
            wages: &receipts.wage_accruals,
            income: &receipts.income,
            household_time: &receipts.household_time,
        },
        terms,
    )
    .map_err(|error| match error {
        ValueAccountsError::Arithmetic => ProductionProjectionError::Arithmetic,
        ValueAccountsError::Statement(_) => ProductionProjectionError::State,
    })?;
    ProductionValueAgainstPrice::by_place(&page, site_place, home_place)
}

#[cfg(test)]
#[path = "value_against_price_tests.rs"]
mod tests;
