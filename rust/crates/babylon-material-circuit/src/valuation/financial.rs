//! Financial flows bridge exact cash, equity carrying amounts and retained income.
use super::CostClose;
use super::Result;
use crate::{AccountId, MaterialCircuitError, SiteId, TaxBasis};
use babylon_kernel::currency::Currency;
use std::collections::BTreeMap;

/// What an account sold and spent in the period in hand and what it owns less what it owes, as its books stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PeriodResult {
    pub(crate) sales: Currency,
    /// The costs of its operations.
    pub(crate) costs: Currency,
    /// Every gain and loss outside its operations.
    pub(crate) other: Currency,
    pub(crate) equity: Currency,
}

impl CostClose {
    /// The period's result of `account` as booked so far, nothing without the books of historical costs.
    pub(crate) fn period_result(&self, account: AccountId) -> Result<PeriodResult> {
        let Some(a) = &self.active else {
            return Ok(PeriodResult {
                sales: super::zero(),
                costs: super::zero(),
                other: super::zero(),
                equity: super::zero(),
            });
        };
        let row = a
            .book
            .accounts
            .get(&account)
            .ok_or(MaterialCircuitError::ValuationInvariant)?;
        let statement = a
            .income
            .get(&account)
            .ok_or(MaterialCircuitError::ValuationInvariant)?;
        let operating = statement.operating_income()?;
        let net = statement.net_income()?;
        let of = |rows: &BTreeMap<AccountId, Currency>| {
            rows.get(&account).copied().unwrap_or_else(super::zero)
        };
        let held = super::add(
            super::add(row.opening_capital, row.contributed_capital)?,
            super::add(row.retained_earnings, net)?,
        )?;
        let equity = super::sub(
            super::add(held, of(&a.contributions))?,
            of(&a.distributions),
        )?;
        Ok(PeriodResult {
            sales: statement.sales,
            costs: super::sub(statement.sales, operating)?,
            other: super::sub(net, operating)?,
            equity,
        })
    }
    pub(crate) fn tax_base(&self, account: AccountId, basis: TaxBasis) -> Result<Currency> {
        let Some(a) = &self.active else {
            return Ok(super::zero());
        };
        let statement = a
            .income
            .get(&account)
            .ok_or(MaterialCircuitError::ValuationInvariant)?;
        Ok(match basis {
            TaxBasis::WageIncome => statement.wage_income,
            TaxBasis::PositiveOperatingIncome => statement.operating_income()?.max(super::zero()),
        })
    }
    pub(crate) fn eligible_earnings(&self, account: AccountId) -> Result<Currency> {
        let Some(a) = &self.active else {
            return Ok(super::zero());
        };
        let row = a
            .book
            .accounts
            .get(&account)
            .ok_or(MaterialCircuitError::ValuationInvariant)?;
        let statement = a
            .income
            .get(&account)
            .ok_or(MaterialCircuitError::ValuationInvariant)?;
        Ok(super::add(row.retained_earnings, statement.net_income()?)?.max(super::zero()))
    }
    pub(crate) fn contribution(
        &mut self,
        owner: AccountId,
        issuer: SiteId,
        amount: Currency,
    ) -> Result<()> {
        let Some(a) = &mut self.active else {
            return Ok(());
        };
        let carrying = a
            .book
            .equity
            .get_mut(&(owner, issuer))
            .ok_or(MaterialCircuitError::ValuationInvariant)?;
        *carrying = super::add(*carrying, amount)?;
        let total = a
            .contributions
            .entry(AccountId::Site(issuer))
            .or_insert_with(super::zero);
        *total = super::add(*total, amount)?;
        Ok(())
    }
    pub(crate) fn distribution(
        &mut self,
        issuer: AccountId,
        beneficiary: AccountId,
        amount: Currency,
    ) -> Result<()> {
        let Some(a) = &mut self.active else {
            return Ok(());
        };
        let total = a.distributions.entry(issuer).or_insert_with(super::zero);
        *total = super::add(*total, amount)?;
        let statement = a.statement(beneficiary)?;
        statement.distribution_income = super::add(statement.distribution_income, amount)?;
        Ok(())
    }
    /// A maker writes off a bill its buyer never paid (ADR398): the maker's loss and the buyer's gain, both in the
    /// lines of what is given and received without return.
    pub(crate) fn write_off(
        &mut self,
        maker: SiteId,
        buyer: SiteId,
        amount: Currency,
    ) -> Result<()> {
        let Some(a) = &mut self.active else {
            return Ok(());
        };
        let statement = a.statement(AccountId::Site(maker))?;
        statement.gift_expense = super::add(statement.gift_expense, amount)?;
        let statement = a.statement(AccountId::Site(buyer))?;
        statement.gift_income = super::add(statement.gift_income, amount)?;
        Ok(())
    }
    pub(crate) fn tax(
        &mut self,
        payer: AccountId,
        recipient: AccountId,
        amount: Currency,
    ) -> Result<()> {
        let Some(a) = &mut self.active else {
            return Ok(());
        };
        let statement = a.statement(payer)?;
        statement.tax_expense = super::add(statement.tax_expense, amount)?;
        let statement = a.statement(recipient)?;
        statement.tax_income = super::add(statement.tax_income, amount)?;
        Ok(())
    }
    /// Rent (ADR430): spending on a final use for whoever pays it, income from property for the landlord.
    pub(crate) fn rent(
        &mut self,
        payer: AccountId,
        landlord: AccountId,
        amount: Currency,
    ) -> Result<()> {
        let Some(a) = &mut self.active else {
            return Ok(());
        };
        let statement = a.statement(payer)?;
        statement.final_demand_outlay = super::add(statement.final_demand_outlay, amount)?;
        let statement = a.statement(landlord)?;
        statement.distribution_income = super::add(statement.distribution_income, amount)?;
        Ok(())
    }
    pub(crate) fn public_transfer(
        &mut self,
        payer: AccountId,
        recipient: AccountId,
        amount: Currency,
    ) -> Result<()> {
        let Some(a) = &mut self.active else {
            return Ok(());
        };
        let statement = a.statement(payer)?;
        statement.public_transfer_expense = super::add(statement.public_transfer_expense, amount)?;
        let statement = a.statement(recipient)?;
        statement.public_transfer_income = super::add(statement.public_transfer_income, amount)?;
        Ok(())
    }
}
