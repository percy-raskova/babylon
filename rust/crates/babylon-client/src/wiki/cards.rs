//! One file per card kind; each file owns its read and its composition.
//!
//! The shared seams live in `access`, the leaf module every card reads
//! through: the reader capability selected by the page's declared view, and
//! the published-period identity check that binds each read to the exact
//! committed observation. The page's owning-company binding reads through it
//! too, so every database visibility decision stays in one leaf.

pub(crate) mod access;
#[cfg(test)]
pub(crate) mod fixtures;

pub mod agency_acts;
pub mod agency_record;
pub mod business_accounts;
pub mod business_balance_sheet;
pub mod business_bills;
pub mod business_cash_flow;
pub mod business_cover;
pub mod business_hours;
pub mod business_identity;
pub mod business_income;
pub mod business_money_flows;
pub mod business_money_use;
pub mod business_procurement;
pub mod business_sites;
pub mod business_staff;
pub mod business_stock;
pub mod business_work_change;
pub mod class_standing;
pub mod class_ties;
pub mod country_bills;
pub mod country_work_change;
pub mod county_commutes;
pub mod county_industries;
pub mod county_land;
pub mod county_utilities;
pub mod county_work_change;
pub mod organization_report;
pub mod stoppage_call;
pub mod stoppage_record;
