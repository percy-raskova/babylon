//! Company investment terms, observed period evidence and what a company puts into each use.
use crate::{CompanyId, MaterialCircuitError, ProcessId, SiteId};
use babylon_kernel::currency::Currency;
use std::result::Result as StdResult;
pub(super) type Result<T> = StdResult<T, MaterialCircuitError>;

/// Millionths in a whole: the unit of a rate of profit.
const MILLION: i128 = 1_000_000;

/// The companies' investment terms, bound to the source capture and its material catalog digest.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct CompanyPortfolioPolicy {
    /// What money costs a company for one period, in millionths. Zero until a bank lends to it.
    pub money_cost_ppm: u32,
}

/// What a company's script ordered for the next period: money goes to the uses that earn this rate or more,
/// the highest rate first.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct CompanyPortfolioSelection {
    pub company: CompanyId,
    pub evidence_period: u64,
    /// The least rate of profit of one period, in millionths, at which the company puts money in.
    pub least_rate_ppm: u64,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompanyProcessEvidence {
    pub site: SiteId,
    pub process: ProcessId,
    pub produced_batches: u64,
    pub capacity_batches: u64,
    pub unmet_accepted_units: u64,
    pub used_service_batches: u64,
    pub replacement: u64,
    pub expansion: u64,
    pub unit_price: Currency,
    pub free_cash: Currency,
    pub earnings_budget: Currency,
    /// The workplace's operating income of the period.
    pub income: Currency,
    /// The money it took to earn that: the workplace's machines at today's price and what it spent on
    /// materials, wages and wear.
    pub capital: Currency,
}
impl CompanyProcessEvidence {
    /// The workplace's rate of profit for the period in millionths, rounded down; none where it holds no
    /// capital.
    #[must_use]
    pub fn rate_ppm(&self) -> Option<i128> {
        let capital = self.capital.micro_units();
        (capital > 0)
            .then(|| self.income.micro_units().checked_mul(MILLION))
            .flatten()
            .map(|scaled| scaled.div_euclid(capital))
    }
}
/// What a company puts into one use in the next period.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompanyProcessPlan {
    pub site: SiteId,
    pub process: ProcessId,
    pub replacement: u64,
    pub expansion: u64,
    pub funding: Currency,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompanyPortfolioEvidence {
    pub company: CompanyId,
    pub period: u64,
    pub treasury_available: Currency,
    pub processes: Vec<CompanyProcessEvidence>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompanyPortfolioRegister {
    pub companies: Vec<CompanyPortfolioEvidence>,
}
pub(super) fn add(a: Currency, b: Currency) -> Result<Currency> {
    a.checked_add(b)
        .map_err(|_| MaterialCircuitError::Arithmetic)
}
pub(super) fn zero() -> Currency {
    Currency::from_micro_units(0)
}
