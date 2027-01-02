//! A read-only production scene: exact receipts, cohort columns and actual lots.
//! County aggregates have no invented geographic placement.

#[cfg(test)]
pub(crate) mod tests;

mod accounting;
mod begin;
mod customers;
mod orders;
mod source_codes;

pub(crate) mod maintenance;

pub(crate) mod navigation;
pub(crate) mod shared_navigation;

mod readings;
pub(crate) use navigation::county_of;
pub(crate) use readings::{business_name, retailer_name, site_subject};

#[path = "production/view.rs"]
mod view;

pub(crate) use view::{button, ProductionCountyCohorts, OPEN_LABEL};
pub use view::{
    ProductionCamera, ProductionCommand, ProductionNavigation, ProductionPage, ProductionPlugin,
    ProductionReadingSection,
};
use view::{ProductionObservation, ProductionUi};
