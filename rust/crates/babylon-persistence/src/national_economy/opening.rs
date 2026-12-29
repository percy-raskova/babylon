//! Regenerate one national opening from supplied source captures and Designed policy.
//! This module owns no mutable runtime or filesystem fallback.

mod actors;
mod adjusted;

mod cash;

mod custom;

mod dealing;

pub mod aid;
pub mod claimant;

mod equipment;

mod external;

pub(super) mod financial;

mod fund;

mod household_time;
mod lifecycle;

mod markets;

mod mechanization;

mod pace;

mod routes;

mod seekers;

mod targets;

mod technique;

mod templates;

mod ways;

#[path = "opening/build.rs"]
mod build;

mod detail;

pub use adjusted::{adjust_market_clearing, ADJUSTED_EQUIPMENT_MAKERS, ADJUSTMENT_RULES};
use build::{amount, quantity, stock_for, sum_amount, ActorContext, Builder, Result};
pub use build::{
    build_national_opening, NationalOpening, NationalOpeningError, NationalOpeningPolicy,
};
pub use dealing::{crossing_region, crossing_regions};
pub use fund::fund_account;
pub use seekers::seeker_member_id;

#[cfg(test)]
mod grain_controls;
