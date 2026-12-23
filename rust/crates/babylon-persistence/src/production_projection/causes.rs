//! Why a workplace's work changed at a close (ADR343, criterion 5): the stop rule, the restart and the bound on
//! hiring as they acted on it, the inputs it wanted and could not get, a plan of goods that fell below what it
//! made, a service sold where people were let go, and a plan of nothing where people are employed.
//! Read from the period's receipts; nothing is rerun. Only a workplace one of these touched has a row.

use super::ProductionProjectionError;
use crate::michigan_economy;
use babylon_material_circuit::{
    technique, AdjustmentReceipt, GoodId, HiringLimit, MaterialCatalog, MaterialCircuitState,
    ProcessId, RestartTest, SiteId, StopHold, UnitId,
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
    /// Steps to a technique of fewer hours a batch (PER-388): one the workplace paid for at this close, one whose
    /// machines came into use at this close, or one it already works at, where it let people go at this close.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub techniques: Vec<ProductionTechniqueStep>,
}

/// Where a step of a process stands at a close.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ProductionTechniqueStage {
    /// Paid for out of its surplus at this close; it waits for its machines.
    PaidFor,
    /// Its machines came in at this close; the next period works at it.
    CameIn,
    /// The workplace already worked at it as the period opened.
    InUse,
}

/// One step of one process: the hours a batch took before it and takes with it. For a step in use, `hours_before`
/// is the opening's.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionTechniqueStep {
    pub process_id: String,
    pub stage: ProductionTechniqueStage,
    pub hours_before: u64,
    pub hours_after: u64,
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

/// Each process's labour hours and output a batch, for a process with one labour coefficient and one output; the
/// hours at the step the process stands at in `state` (PER-388).
///
/// # Errors
/// A step the state does not stand on, or an overflow.
pub(super) fn batches(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<BTreeMap<ProcessId, (u64, u64)>, ProductionProjectionError> {
    let mut labour: BTreeMap<ProcessId, Option<u64>> = BTreeMap::new();
    for row in technique::labour_rows(catalog, state)
        .map_err(ProductionProjectionError::of_technique)?
        .iter()
    {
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
    Ok(labour
        .into_iter()
        .filter_map(|(process, hours)| Some((process, (hours?, output.get(&process).copied()??))))
        .collect())
}

/// Every step to a technique of fewer hours a batch that stands between the period's opening state and its closing
/// one, with the workplace of its process: none where no process has stepped.
///
/// # Errors
/// A step without a range, or a process with no workplace.
pub(super) fn techniques(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
    closing: &MaterialCircuitState,
) -> Result<Vec<(SiteId, ProductionTechniqueStep)>, ProductionProjectionError> {
    let before = &opening.capacity_reservations.equipment;
    let after = &closing.capacity_reservations.equipment;
    let mut steps = Vec::new();
    if after.techniques.is_empty() {
        return Ok(steps);
    }
    let sites: BTreeMap<ProcessId, SiteId> = catalog
        .process_outputs
        .iter()
        .map(|output| (output.process_id, output.site_id))
        .collect();
    for row in &after.techniques {
        let process = row.process_id;
        let site = *sites
            .get(&process)
            .ok_or(ProductionProjectionError::Content)?;
        let was = technique::standing(before, process);
        let hours = |step: u16| hours_at(catalog, process, step);
        let mut push = |stage, from: u16, to: u16| -> Result<(), ProductionProjectionError> {
            steps.push((
                site,
                ProductionTechniqueStep {
                    process_id: michigan_economy::digest_hex(&process.as_bytes()),
                    stage,
                    hours_before: hours(from)?,
                    hours_after: hours(to)?,
                },
            ));
            Ok(())
        };
        if row.step > was.step {
            push(ProductionTechniqueStage::CameIn, was.step, row.step)?;
        } else if row.step > 0 {
            push(ProductionTechniqueStage::InUse, 0, row.step)?;
        }
        if row.pending && (!was.pending || row.step > was.step) {
            push(
                ProductionTechniqueStage::PaidFor,
                row.step,
                row.step.saturating_add(1),
            )?;
        }
    }
    Ok(steps)
}

/// The hours of a batch of a process at a step of its range.
fn hours_at(
    catalog: &MaterialCatalog,
    process: ProcessId,
    step: u16,
) -> Result<u64, ProductionProjectionError> {
    let rows = &catalog.labor_coefficients;
    let index = rows
        .binary_search_by_key(&process, |row| row.process_id)
        .map_err(|_| ProductionProjectionError::Content)?;
    let range = technique::range_of(catalog, process).ok_or(ProductionProjectionError::Content)?;
    technique::hours(range, rows[index].quantity_per_batch, step)
        .map_err(ProductionProjectionError::of_technique)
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
///
/// `techniques` are the steps of the close (`techniques`), with the workplace of each.
pub(super) fn project(
    receipts: &MaterialTickReceipts,
    labels: impl Fn(GoodId, UnitId) -> Option<(String, String)>,
    batch: impl Fn(ProcessId) -> Option<(u64, u64)>,
    techniques: Vec<(SiteId, ProductionTechniqueStep)>,
) -> Vec<ProductionWorkplaceCause> {
    let labels = |good: GoodId, unit: UnitId| {
        labels(good, unit).unwrap_or_else(|| {
            (
                michigan_economy::digest_hex(&good.as_bytes()),
                michigan_economy::digest_hex(&unit.as_bytes()),
            )
        })
    };
    let people = People::of(receipts);
    let mut rows: BTreeMap<SiteId, ProductionWorkplaceCause> = BTreeMap::new();
    adjustments(&mut rows, receipts);
    inputs_short(&mut rows, receipts, &labels);
    plans_fell(&mut rows, receipts, &people);
    services_fell(&mut rows, receipts, &people, (&labels, &batch));
    for (site, step) in techniques {
        // A step long in use explains a close only where people went.
        if step.stage != ProductionTechniqueStage::InUse || people.shed(site) {
            row(&mut rows, site).techniques.push(step);
        }
    }
    rows.into_values()
        .map(|mut cause| {
            cause.hiring_cuts.sort_unstable();
            cause.inputs_short.sort_unstable();
            cause.plans_fell.sort_unstable();
            cause.services_fell.sort_unstable();
            cause.techniques.sort_unstable();
            cause
        })
        .collect()
}

/// Each workplace's people at the open and at the close, and the hours they offered at the open.
struct People(BTreeMap<SiteId, (u64, u64, u64)>);

impl People {
    fn of(receipts: &MaterialTickReceipts) -> Self {
        let mut people: BTreeMap<SiteId, (u64, u64, u64)> = BTreeMap::new();
        for row in &receipts.staffing_members {
            let (open, close, hours) = people.entry(row.site_id).or_default();
            *open = open.saturating_add(row.opening_employed);
            *close = close.saturating_add(row.closing_employed);
            *hours =
                hours.saturating_add(row.opening_employed.saturating_mul(row.hours_per_person));
        }
        Self(people)
    }

    /// It employed people as the period opened.
    fn staffed(&self, site: SiteId) -> bool {
        self.0.get(&site).is_some_and(|&(open, _, _)| open > 0)
    }

    /// It let people go at this close.
    fn shed(&self, site: SiteId) -> bool {
        self.0
            .get(&site)
            .is_some_and(|&(open, close, _)| close < open)
    }

    /// The hours its people offered at the open.
    fn hours(&self, site: SiteId) -> u64 {
        self.0.get(&site).map_or(0, |&(_, _, hours)| hours)
    }
}

/// The stop rule, the restart and the bounds on hiring, as they acted.
fn adjustments(
    rows: &mut BTreeMap<SiteId, ProductionWorkplaceCause>,
    receipts: &MaterialTickReceipts,
) {
    for receipt in &receipts.adjustments {
        match receipt {
            AdjustmentReceipt::Stop(stop)
                if stop.could_not_pay || stop.hold == StopHold::Held || stop.limit.is_some() =>
            {
                row(rows, stop.site_id).stop = Some(ProductionStopCause {
                    could_not_pay: stop.could_not_pay,
                    held: stop.hold == StopHold::Held,
                    limit: stop.limit,
                });
            }
            AdjustmentReceipt::Restart(restart) => {
                if let Some(outcome) = restart_outcome(restart.test) {
                    row(rows, restart.site_id).restart = Some(ProductionRestartCause {
                        outcome,
                        inputs_short: restart.inputs_short,
                        turned: restart.turned,
                        owner_money_micro_units: restart.money.micro_units(),
                    });
                }
            }
            AdjustmentReceipt::HiringBound(bound) if bound.bound_hours < bound.asked_hours => {
                if let Some(limit) = hiring_limit(bound.limit) {
                    row(rows, bound.site_id)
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
}

/// The inputs a workplace ordered and could not get in full.
fn inputs_short(
    rows: &mut BTreeMap<SiteId, ProductionWorkplaceCause>,
    receipts: &MaterialTickReceipts,
    labels: &impl Fn(GoodId, UnitId) -> (String, String),
) {
    for order in &receipts.procurement {
        if order.admitted_quantity < order.desired_quantity {
            let (good, unit) = labels(order.good_id, order.unit_id);
            row(rows, order.buyer_site_id)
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
}

/// Plans of goods below what they made, or of nothing where people are employed.
fn plans_fell(
    rows: &mut BTreeMap<SiteId, ProductionWorkplaceCause>,
    receipts: &MaterialTickReceipts,
    people: &People,
) {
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
        if plan.planned_batches < made
            || (plan.planned_batches == 0 && people.staffed(plan.site_id))
        {
            row(rows, plan.site_id).plans_fell.push(ProductionPlanFall {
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
}

/// Services of a workplace that let people go, or that plan nothing where people are employed.
fn services_fell(
    rows: &mut BTreeMap<SiteId, ProductionWorkplaceCause>,
    receipts: &MaterialTickReceipts,
    people: &People,
    (labels, batch): (
        &impl Fn(GoodId, UnitId) -> (String, String),
        &impl Fn(ProcessId) -> Option<(u64, u64)>,
    ),
) {
    for market in &receipts.service_markets {
        let site = market.site_id;
        if people.shed(site) || (market.planned_quantity == 0 && people.staffed(site)) {
            let (good, unit) = labels(market.good_id, market.unit_id);
            let could = batch(market.process_id)
                .filter(|&(labour, _)| labour > 0)
                .map(|(labour, output)| (people.hours(site) / labour).saturating_mul(output));
            row(rows, site).services_fell.push(ProductionServiceFall {
                process_id: michigan_economy::digest_hex(&market.process_id.as_bytes()),
                good,
                unit,
                could,
                made: market.performed_quantity,
                planned: market.planned_quantity,
                asked: market.requested_quantity,
            });
        }
    }
}

#[cfg(test)]
#[path = "causes_tests.rs"]
mod tests;
