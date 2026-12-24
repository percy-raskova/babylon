//! Recurring household needs and purchases share the authoritative material close.

pub(crate) mod closed_ways;
pub(crate) mod crews;
pub(crate) mod firms;

pub(crate) mod households;

mod model;

mod moved;

mod needs_first;

pub(crate) mod prices;

mod sizing;

pub(crate) mod spare_money;

pub use firms::{recurring_procurement_order_id, ProcurementReceipt, ProductionPlanReceipt};

pub use households::{
    household_key_is_shared, household_order_id, recurring_household_order_id,
    recurring_household_seller_order_id,
};

pub(crate) use households::{
    admit_household_orders, complete_household_orders, consume_household_needs,
    sell_household_goods,
};

pub use model::*;

pub use prices::{GoodsPriceCostBasis, GoodsPriceCostEvidence, PriceDecision, PriceReceipt};

#[cfg(test)]
pub(crate) mod households_tests;

#[path = "recurring/validation.rs"]
mod validation;

use validation::Result;
pub(crate) use validation::{canonicalize, validate};
