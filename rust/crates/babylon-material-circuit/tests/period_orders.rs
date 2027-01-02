//! The orders of one period (ADR323): the engine's checks, its payments to and from a fund, hours withheld, rates,
//! the proof that empty orders close as the older entries do, and the weighings between periods.

#[path = "period_orders/support.rs"]
mod support;

#[path = "period_orders/payments.rs"]
mod payments;

#[path = "period_orders/withheld.rs"]
mod withheld;

#[path = "period_orders/pay.rs"]
mod pay;

#[path = "period_orders/rates.rs"]
mod rates;

#[path = "period_orders/weighings.rs"]
mod weighings;

#[path = "period_orders/shares.rs"]
mod shares;

#[path = "period_orders/off_the_job.rs"]
mod off_the_job;

#[path = "period_orders/harvests.rs"]
mod harvests;

#[path = "period_orders/forecast.rs"]
mod forecast;

#[path = "period_orders/housing.rs"]
mod housing;

#[path = "period_orders/street.rs"]
mod street;
