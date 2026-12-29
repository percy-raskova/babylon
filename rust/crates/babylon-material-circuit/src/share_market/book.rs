//! What the plants of each line did in a period, gathered from the period's own books.

use super::model::{ShareLineId, ShareMarketTerms};
use super::plants::{self, LinePlant};
use super::price::Takings;
use crate::financial::{self, Result};
use crate::valuation::CostClose;
use crate::{AccountId, MonetaryCircuit};
use std::collections::BTreeMap;

impl Takings {
    fn none() -> Self {
        Self {
            sales: financial::zero(),
            costs: financial::zero(),
            other: financial::zero(),
            books: financial::zero(),
        }
    }

    /// Add the part of `plant` that `part` names.
    fn take(&mut self, plant: &Self, part: LinePlant) -> Result<()> {
        self.sales = financial::add(self.sales, part.of_amount(plant.sales)?)?;
        self.costs = financial::add(self.costs, part.of_amount(plant.costs)?)?;
        self.other = financial::add(self.other, part.of_amount(plant.other)?)?;
        self.books = financial::add(self.books, part.of_amount(plant.books)?)?;
        Ok(())
    }
}

/// What each line's plants did in the period, in line order. A company's own cash is on its books as well.
pub(super) fn takings(
    terms: &ShareMarketTerms,
    economy: &MonetaryCircuit,
    costs: &CostClose,
) -> Result<BTreeMap<ShareLineId, Takings>> {
    let mut rows = BTreeMap::new();
    for (line, plants) in plants::line_plants(terms, &economy.financial.ownership)? {
        let mut sum = Takings::none();
        if let ShareLineId::Company(company) = line {
            sum.books = economy.book.cash(AccountId::Company(company))?;
        }
        for part in plants {
            sum.take(&costs.takings(AccountId::Site(part.site))?, part)?;
        }
        rows.insert(line, sum);
    }
    Ok(rows)
}

impl CostClose {
    /// What an account sold and spent in the period and what it owns less what it owes, as its books stand now.
    fn takings(&self, account: AccountId) -> Result<Takings> {
        let result = self.period_result(account)?;
        Ok(Takings {
            sales: result.sales,
            costs: result.costs,
            other: result.other,
            books: result.equity,
        })
    }
}
