//! Designed, cash-funded public/ownership policy in the existing atomic close.
mod bills;
mod close;
mod company;
mod cut;
mod debt;
pub(crate) mod follow;
mod grant_opening;
mod grant_returns;
#[cfg(test)]
mod grant_returns_tests;
mod kept;
pub use company::validate_company_distributions;
pub(crate) use company::{validate_company_accounts, validate_company_policy};
pub use grant_opening::{GrantOpening, GrantOrigin, GrantPopulation};
mod office_costs;
pub use office_costs::{office_costs, OfficeCost};

mod layoffs;

mod model;

mod preference;
mod programs;

mod receipts;
mod set_aside;

mod validation;

mod vote;
pub use vote::{is_budget_period, next_budget_period};

pub(crate) use close::FinancialClose;

pub(crate) use layoffs::{
    advance_layoffs_evenly, advance_records, holds_after_layoff_program, install_records,
    layoff_due, program_window, record_holders, take_evenly,
};

pub use model::*;
pub use preference::{PreferenceClaim, PreferenceTaking};
pub(crate) use programs::ProgramClaims;
pub use set_aside::SetAsideClaim;

pub(crate) use bills::Drawn as BillsDrawn;
pub use bills::{Bill, BillEvent, BillReceipt};
pub use debt::{bound as debt_bound, room as debt_room};
pub use debt::{
    lending_floor, DebtBook, DebtClaim, DebtMemory, DebtOrder, DebtPeriod, PublicDebtBorrower,
    PublicDebtEvent, PublicDebtReceipt, PublicDebtTerms, DEBT_YEAR_PERIODS,
};
pub(crate) mod credit {
    pub(crate) use super::bills::{
        asked_for, deal, draw, return_unsent, room, settle, Lending, Owing,
    };
}

pub use receipts::validate_distribution_receipts;

pub(crate) use validation::{canonicalize, validate};

#[path = "financial/arithmetic.rs"]
mod arithmetic;

use arithmetic::available;
pub(crate) use arithmetic::fraction;
pub(crate) use arithmetic::{add, sub, zero, Result};
