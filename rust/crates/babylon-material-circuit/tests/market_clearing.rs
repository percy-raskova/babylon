//! The engine's tests of the four moments at which a short market is priced.

#[path = "market_clearing/support.rs"]
mod support;

#[path = "market_clearing/households.rs"]
mod households;

#[path = "market_clearing/service_support.rs"]
mod service_support;

#[path = "market_clearing/services.rs"]
mod services;

#[path = "market_clearing/restock_support.rs"]
mod restock_support;

#[path = "market_clearing/restocking.rs"]
mod restocking;

#[path = "market_clearing/bills.rs"]
mod bills;

#[path = "market_clearing/moved_restocking.rs"]
mod moved_restocking;

#[path = "market_clearing/plans.rs"]
mod plans;

#[path = "market_clearing/merchant_plans.rs"]
mod merchant_plans;

#[path = "market_clearing/owners_bound.rs"]
mod owners_bound;

#[path = "market_clearing/admission.rs"]
mod admission;

#[path = "market_clearing/wants.rs"]
mod wants;

#[path = "market_clearing/service_wants.rs"]
mod service_wants;

#[path = "market_clearing/unreached_wants.rs"]
mod unreached_wants;

#[path = "market_clearing/many_sellers.rs"]
mod many_sellers;

#[path = "market_clearing/handling_blocks.rs"]
mod handling_blocks;

#[path = "market_clearing/sized_restocking.rs"]
mod sized_restocking;

#[path = "market_clearing/shared_providers.rs"]
mod shared_providers;

#[path = "market_clearing/sale_hours.rs"]
mod sale_hours;

#[path = "market_clearing/public_staff.rs"]
mod public_staff;

#[path = "market_clearing/follow_labour.rs"]
mod follow_labour;

#[path = "market_clearing/every_service.rs"]
mod every_service;

#[path = "market_clearing/market_inputs.rs"]
mod market_inputs;

#[path = "market_clearing/hands_where_they_pay.rs"]
mod hands_where_they_pay;
#[path = "market_clearing/need_budget.rs"]
mod need_budget;

#[path = "market_clearing/budget_vote.rs"]
mod budget_vote;
#[path = "market_clearing/grant_returns.rs"]
mod grant_returns;
