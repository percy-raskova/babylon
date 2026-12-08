//! The orders of one period (ADR323): the engine's checks, its payments to and from a fund, hours withheld, rates,
//! and the proof that empty orders close as the older entries do.

#[path = "period_orders/support.rs"]
mod support;

#[path = "period_orders/payments.rs"]
mod payments;

#[path = "period_orders/withheld.rs"]
mod withheld;

#[path = "period_orders/rates.rs"]
mod rates;
