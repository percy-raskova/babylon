//! The engine's tests of how equipment orders reach the makers of machines (PER-379).

#[path = "equipment_orders/support.rs"]
mod support;

#[path = "equipment_orders/free_cash.rs"]
mod free_cash;

#[path = "equipment_orders/any_maker.rs"]
mod any_maker;

#[path = "equipment_orders/paid_at_delivery.rs"]
mod paid_at_delivery;

#[path = "equipment_orders/without_ceiling.rs"]
mod without_ceiling;
#[path = "equipment_orders/years.rs"]
mod years;

#[path = "equipment_orders/from_surplus.rs"]
mod from_surplus;

#[path = "equipment_orders/advance.rs"]
mod advance;

#[path = "equipment_orders/fund.rs"]
mod fund;

#[path = "equipment_orders/growth.rs"]
mod growth;

#[path = "equipment_orders/at_opening.rs"]
mod at_opening;

#[path = "equipment_orders/ahead.rs"]
mod ahead;

#[path = "equipment_orders/techniques.rs"]
mod techniques;

#[path = "equipment_orders/mechanize.rs"]
mod mechanize;

#[path = "equipment_orders/sites.rs"]
mod sites;

#[path = "equipment_orders/planned_once.rs"]
mod planned_once;
