//! Why a workplace's work changed at a close (ADR343, criterion 5): the stop rule, the restart and the bound on
//! hiring as they acted on it, the inputs it wanted and could not get, a plan of goods that fell below what it
//! made, a service sold where people were let go, and a plan of nothing where people are employed.
//! Read from the period's receipts; nothing is rerun. Only a workplace one of these touched has a row.

use crate::michigan_economy;
use babylon_material_circuit::{
    AdjustmentReceipt, GoodId, HiringLimit, MaterialCatalog, ProcessId, RestartTest, SiteId,
    StopHold, UnitId,
};
use babylon_tick::material_world::MaterialTickReceipts;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What acted on one workplace at a close.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionWorkplaceCause {
    pub site_id: String,
    /// The stop rule's verdict, when it could not pay, holds it back or limits whom it may employ.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop: Option<ProductionStopCause>,
    /// The restart's test of a quiet workplace, when it was tested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restart: Option<ProductionRestartCause>,
    /// Bounds on hiring that cut the hours asked, one a labor unit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hiring_cuts: Vec<ProductionHiringCut>,
    /// Inputs it ordered and could not get in full, one a supplier and good.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs_short: Vec<ProductionInputShort>,
    /// Processes whose plan for the next period is below what they made in this one, or nothing at a workplace
    /// that employed people as the period opened.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plans_fell: Vec<ProductionPlanFall>,
    /// Services of a workplace that let people go at this close, with what its buyers asked and what it plans
    /// for the next period, or that plan nothing at a workplace that employed people as the period opened. A
    /// service's plan is never below what its buyers asked, so its fall shows in the people let go.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub services_fell: Vec<ProductionServiceFall>,
}

/// The stop rule at one workplace.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionStopCause {
    /// Some of its people's hours were not paid this period.
    pub could_not_pay: bool,
    /// Held back after the close: it hires nobody until it pays everyone it employs.
    pub held: bool,
    /// The most persons it may employ after the close; absent when not limited.
    pub limit: Option<u64>,
}

/// What the restart's test made of a quiet workplace.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ProductionRestartOutcome {
    /// Not restarted: its turned-away buyers do not cover a batch, a batch's inputs cannot be had, or the
    /// restart would put in nothing.
    Failed,
    /// It passed, and its owner has not the spare money.
    NoBuyer,
    /// Its owner put money in.
    Restarted,
    /// Under one dollar, holding a batch's inputs and turning buyers away: its owner was asked for wages.
    WithoutCash,
}

/// The restart's test of one workplace.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionRestartCause {
    pub outcome: ProductionRestartOutcome,
    /// It passed on its sales and failed because a batch's inputs could not be had.
    pub inputs_short: bool,
    /// Units its buyers could pay for at its price and were not sold.
    pub turned: u64,
    /// What its owner put in, in micro-units.
    pub owner_money_micro_units: i128,
}

/// What set a cut in the hours a workplace may hire for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ProductionHiringLimit {
    /// The batches its capacity can run.
    Capacity,
    /// The batches its inputs can feed, or what there is to handle.
    Inputs,
    /// The hours and inputs its money can pay for.
    Money,
    /// Hours that were not a whole number of batches, or another rule's limit.
    Other,
}

/// One labor unit's bound on hiring that cut the hours asked.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionHiringCut {
    pub unit_id: String,
    pub asked_hours: u64,
    pub bound_hours: u64,
    pub limit: ProductionHiringLimit,
}

/// An input ordered from one supplier and not had in full.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionInputShort {
    pub good_id: String,
    pub unit_id: String,
    pub good: String,
    pub unit: String,
    pub supplier_site_id: String,
    pub on_hand: u64,
    pub wanted: u64,
    pub had: u64,
}

/// A process whose plan for the next period is below what it made in this one, with what it sold and holds.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionPlanFall {
    pub process_id: String,
    pub produced_batches: u64,
    pub planned_batches: u64,
    /// Output dispatched to buyers this period.
    pub sold: u64,
    /// Output its buyers ordered and it did not ship.
    pub unshipped: u64,
    pub closing_stock: u64,
    /// The output stock its plan keeps in hand.
    pub buffer: u64,
}

/// A service of a workplace that let people go, or that plans nothing while it employs people: what its people
/// could make, what it made, what its buyers asked and what it plans.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionServiceFall {
    pub process_id: String,
    pub good: String,
    pub unit: String,
    /// What its people at the open could make of it in the period, at its labour a batch, if every hour they
    /// offered went to it; absent where its labour or output a batch is unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub could: Option<u64>,
    /// What it performed this period.
    pub made: u64,
    /// What it plans for the next.
    pub planned: u64,
    /// What its buyers asked of it this period.
    pub asked: u64,
}

/// Each process's labour hours and output a batch, for a process with one labour coefficient and one output.
pub(super) fn batches(catalog: &MaterialCatalog) -> BTreeMap<ProcessId, (u64, u64)> {
    let mut labour: BTreeMap<ProcessId, Option<u64>> = BTreeMap::new();
    for row in &catalog.labor_coefficients {
        labour
            .entry(row.process_id)
            .and_modify(|hours| *hours = None)
            .or_insert(Some(row.quantity_per_batch));
    }
    let mut output: BTreeMap<ProcessId, Option<u64>> = BTreeMap::new();
    for row in &catalog.process_outputs {
        output
            .entry(row.process_id)
            .and_modify(|units| *units = None)
            .or_insert(Some(row.quantity_per_batch));
    }
    labour
        .into_iter()
        .filter_map(|(process, hours)| Some((process, (hours?, output.get(&process).copied()??))))
        .collect()
}

const fn restart_outcome(test: RestartTest) -> Option<ProductionRestartOutcome> {
    match test {
        RestartTest::NotTested => None,
        RestartTest::Failed => Some(ProductionRestartOutcome::Failed),
        RestartTest::NoBuyer => Some(ProductionRestartOutcome::NoBuyer),
        RestartTest::Restarted => Some(ProductionRestartOutcome::Restarted),
        RestartTest::WithoutCash => Some(ProductionRestartOutcome::WithoutCash),
    }
}

const fn hiring_limit(limit: HiringLimit) -> Option<ProductionHiringLimit> {
    match limit {
        HiringLimit::None => None,
        HiringLimit::Capacity => Some(ProductionHiringLimit::Capacity),
        HiringLimit::Inputs => Some(ProductionHiringLimit::Inputs),
        HiringLimit::Money => Some(ProductionHiringLimit::Money),
        HiringLimit::Other => Some(ProductionHiringLimit::Other),
    }
}

/// The row of one workplace, opened empty.
fn row(
    rows: &mut BTreeMap<SiteId, ProductionWorkplaceCause>,
    site: SiteId,
) -> &mut ProductionWorkplaceCause {
    rows.entry(site)
        .or_insert_with(|| ProductionWorkplaceCause {
            site_id: michigan_economy::digest_hex(&site.as_bytes()),
            ..ProductionWorkplaceCause::default()
        })
}

/// The causes of one closed period, one row a workplace that something acted on, in site order.
/// A good without a label is named by its identity; `batch` gives a process's labour hours and output a batch.
pub(super) fn project(
    receipts: &MaterialTickReceipts,
    labels: impl Fn(GoodId, UnitId) -> Option<(String, String)>,
    batch: impl Fn(ProcessId) -> Option<(u64, u64)>,
) -> Vec<ProductionWorkplaceCause> {
    let labels = |good: GoodId, unit: UnitId| {
        labels(good, unit).unwrap_or_else(|| {
            (
                michigan_economy::digest_hex(&good.as_bytes()),
                michigan_economy::digest_hex(&unit.as_bytes()),
            )
        })
    };
    let mut rows: BTreeMap<SiteId, ProductionWorkplaceCause> = BTreeMap::new();
    for receipt in &receipts.adjustments {
        match receipt {
            AdjustmentReceipt::Stop(stop)
                if stop.could_not_pay || stop.hold == StopHold::Held || stop.limit.is_some() =>
            {
                row(&mut rows, stop.site_id).stop = Some(ProductionStopCause {
                    could_not_pay: stop.could_not_pay,
                    held: stop.hold == StopHold::Held,
                    limit: stop.limit,
                });
            }
            AdjustmentReceipt::Restart(restart) => {
                if let Some(outcome) = restart_outcome(restart.test) {
                    row(&mut rows, restart.site_id).restart = Some(ProductionRestartCause {
                        outcome,
                        inputs_short: restart.inputs_short,
                        turned: restart.turned,
                        owner_money_micro_units: restart.money.micro_units(),
                    });
                }
            }
            AdjustmentReceipt::HiringBound(bound) if bound.bound_hours < bound.asked_hours => {
                if let Some(limit) = hiring_limit(bound.limit) {
                    row(&mut rows, bound.site_id)
                        .hiring_cuts
                        .push(ProductionHiringCut {
                            unit_id: michigan_economy::digest_hex(&bound.unit_id.as_bytes()),
                            asked_hours: bound.asked_hours,
                            bound_hours: bound.bound_hours,
                            limit,
                        });
                }
            }
            _ => {}
        }
    }
    for order in &receipts.procurement {
        if order.admitted_quantity < order.desired_quantity {
            let (good, unit) = labels(order.good_id, order.unit_id);
            row(&mut rows, order.buyer_site_id)
                .inputs_short
                .push(ProductionInputShort {
                    good_id: michigan_economy::digest_hex(&order.good_id.as_bytes()),
                    unit_id: michigan_economy::digest_hex(&order.unit_id.as_bytes()),
                    good,
                    unit,
                    supplier_site_id: michigan_economy::digest_hex(
                        &order.supplier_site_id.as_bytes(),
                    ),
                    on_hand: order.on_hand,
                    wanted: order.desired_quantity,
                    had: order.admitted_quantity,
                });
        }
    }
    let mut people: BTreeMap<SiteId, (u64, u64, u64)> = BTreeMap::new();
    for row in &receipts.staffing_members {
        let (open, close, hours) = people.entry(row.site_id).or_default();
        *open = open.saturating_add(row.opening_employed);
        *close = close.saturating_add(row.closing_employed);
        *hours = hours.saturating_add(row.opening_employed.saturating_mul(row.hours_per_person));
    }
    let staffed = |site: SiteId| people.get(&site).is_some_and(|&(open, _, _)| open > 0);
    let shed = |site: SiteId| {
        people
            .get(&site)
            .is_some_and(|&(open, close, _)| close < open)
    };
    let could = |site: SiteId, process: ProcessId| {
        let (labour, output) = batch(process).filter(|&(labour, _)| labour > 0)?;
        let hours = people.get(&site).map_or(0, |&(_, _, hours)| hours);
        Some((hours / labour).saturating_mul(output))
    };
    let fell =
        |site: SiteId, planned: u64, made: u64| planned < made || (planned == 0 && staffed(site));
    let mut produced: BTreeMap<(SiteId, ProcessId), u64> = BTreeMap::new();
    for made in &receipts.production {
        let sum = produced.entry((made.site_id, made.process_id)).or_default();
        *sum = sum.saturating_add(made.produced_batches);
    }
    for plan in &receipts.production_plans {
        let made = produced
            .get(&(plan.site_id, plan.process_id))
            .copied()
            .unwrap_or(0);
        if fell(plan.site_id, plan.planned_batches, made) {
            row(&mut rows, plan.site_id)
                .plans_fell
                .push(ProductionPlanFall {
                    process_id: michigan_economy::digest_hex(&plan.process_id.as_bytes()),
                    produced_batches: made,
                    planned_batches: plan.planned_batches,
                    sold: plan.dispatched_quantity,
                    unshipped: plan.unshipped_quantity,
                    closing_stock: plan.closing_output_stock,
                    buffer: plan.output_buffer,
                });
        }
    }
    for market in &receipts.service_markets {
        if shed(market.site_id) || (market.planned_quantity == 0 && staffed(market.site_id)) {
            let (good, unit) = labels(market.good_id, market.unit_id);
            row(&mut rows, market.site_id)
                .services_fell
                .push(ProductionServiceFall {
                    process_id: michigan_economy::digest_hex(&market.process_id.as_bytes()),
                    good,
                    unit,
                    could: could(market.site_id, market.process_id),
                    made: market.performed_quantity,
                    planned: market.planned_quantity,
                    asked: market.requested_quantity,
                });
        }
    }
    rows.into_values()
        .map(|mut cause| {
            cause.hiring_cuts.sort_unstable();
            cause.inputs_short.sort_unstable();
            cause.plans_fell.sort_unstable();
            cause.services_fell.sort_unstable();
            cause
        })
        .collect()
}

#[cfg(test)]
#[path = "causes_tests.rs"]
mod tests;
