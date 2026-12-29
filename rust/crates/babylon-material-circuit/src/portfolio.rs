//! Closing evidence, the rates of profit of a company's workplaces and next-period limits for captured companies.
mod evidence;
mod execution;
mod model;
mod strategy;
#[cfg(test)]
mod tests;
mod wire;
pub(crate) use execution::CompanyInvestment;
pub use model::{
    CompanyPortfolioEvidence, CompanyPortfolioPolicy, CompanyPortfolioRegister,
    CompanyPortfolioSelection, CompanyProcessEvidence, CompanyProcessPlan,
};
pub use wire::COMPANY_PORTFOLIO_DOMAIN;
