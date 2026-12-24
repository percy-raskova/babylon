//! How long a workplace runs on what it holds, and how long its customers do (ADR460): a reading of one
//! production snapshot, at the pace of the period that closed. It works out nothing the world keeps, and
//! it says nothing of a period to come: a stock is set against what one more period like the last would use.

use super::{ProductionInput, ProductionProcess, ProductionSite, ProductionSnapshot};

/// Basis points of one period.
const PERIOD_BPS: u128 = 10_000;

/// A stock over what a period like the last uses of it, in basis points of a period. `None` where the last
/// period used none, and where the figure does not fit.
fn cover(stock: u64, per_batch: u64, batches: u64) -> Option<u64> {
    let used = u128::from(per_batch).checked_mul(u128::from(batches))?;
    let stock = u128::from(stock).checked_mul(PERIOD_BPS)?;
    stock.checked_div(used)?.try_into().ok()
}

/// How long one supply lasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SupplyCover<'a> {
    /// The supply.
    input: &'a ProductionInput,
    /// How long it lasts, in basis points of a period.
    turns_bps: u64,
}

/// The stored supply a process runs out of first at the pace of the period that closed, and how long it
/// lasts: `None` for a process that planned no batches, and for one that uses no stored good. Among
/// supplies that last as long, the first the recipe lists.
#[must_use]
fn first_supply_to_run_out(process: &ProductionProcess) -> Option<SupplyCover<'_>> {
    let batches = process.planned_batches?;
    process
        .inputs
        .iter()
        .filter_map(|input| {
            let turns_bps = cover(input.on_hand?, input.quantity_per_batch, batches)?;
            Some(SupplyCover { input, turns_bps })
        })
        .min_by_key(|supply| supply.turns_bps)
}

/// How long what `site` holds of the process's own output lasts, set against what the process planned to
/// make in the period that closed: `None` for a service, which is never held, and where nothing was planned.
#[must_use]
fn finished_goods_cover(site: &ProductionSite, process: &ProductionProcess) -> Option<u64> {
    let stock = site.inventory.iter().find(|stock| {
        (&stock.good_id, &stock.unit_id) == (&process.output_good_id, &process.output_unit_id)
    })?;
    cover(
        stock.quantity,
        process.output_per_batch,
        process.planned_batches?,
    )
}

/// How long the customers of one workplace run on what they hold of its product.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CustomersCover<'a> {
    /// The workplaces that may buy the product of it and used some in the period that closed.
    customers: usize,
    /// Of them, those that hold less than one more period uses.
    under_one_period: usize,
    /// How long the middle customer's stock lasts, in basis points of a period; of an even number, the
    /// lower of the two in the middle.
    middle_bps: u64,
    /// The customer that runs out first, by its site; of several, the first in the snapshot's order.
    first: &'a ProductionSite,
    /// How long the first one's stock lasts, in basis points of a period.
    first_bps: u64,
}

/// Every workplace that may buy the output of a process at `site`, read together: `None` where no other
/// workplace used it in the period that closed.
#[must_use]
fn customers_cover<'a>(
    snapshot: &'a ProductionSnapshot,
    site: &ProductionSite,
    process: &ProductionProcess,
) -> Option<CustomersCover<'a>> {
    let mut covers: Vec<(u64, &ProductionSite)> = snapshot
        .sites
        .iter()
        .filter(|buyer| buyer.id != site.id)
        .filter_map(|buyer| {
            let soonest = buyer
                .processes
                .iter()
                .filter_map(|buying| Some((buying.planned_batches?, &buying.inputs)))
                .flat_map(|(batches, inputs)| inputs.iter().map(move |input| (batches, input)))
                .filter(|(_, input)| {
                    (&input.good_id, &input.unit_id)
                        == (&process.output_good_id, &process.output_unit_id)
                        && input.supplier_site_ids.contains(&site.id)
                })
                .filter_map(|(batches, input)| {
                    cover(input.on_hand?, input.quantity_per_batch, batches)
                })
                .min()?;
            Some((soonest, buyer))
        })
        .collect();
    covers.sort_by_key(|(turns, _)| *turns);
    let &(first_bps, first) = covers.first()?;
    let middle_bps = covers.get((covers.len() - 1) / 2)?.0;
    Some(CustomersCover {
        customers: covers.len(),
        under_one_period: covers
            .iter()
            .filter(|(turns, _)| u128::from(*turns) < PERIOD_BPS)
            .count(),
        middle_bps,
        first,
        first_bps,
    })
}

/// A length of time in tenths of a period, rounded down, so a stock never reads longer than it lasts.
fn periods(turns_bps: u64) -> String {
    let tenths = turns_bps / 1_000;
    format!("{}.{} periods", tenths / 10, tenths % 10)
}

/// What the process at `site` holds against what it uses and makes, and what its customers hold, in words.
fn process_lines(
    snapshot: &ProductionSnapshot,
    site: &ProductionSite,
    process: &ProductionProcess,
) -> Vec<String> {
    let good = &process.output_good;
    let mut lines = Vec::new();
    if let Some(first) = first_supply_to_run_out(process) {
        lines.push(format!(
            "Its supplies last {}; {} runs out first.",
            periods(first.turns_bps),
            first.input.good
        ));
    }
    if let Some(finished) = finished_goods_cover(site, process) {
        lines.push(format!(
            "It holds {} of finished {good}.",
            periods(finished)
        ));
    }
    if let Some(read) = customers_cover(snapshot, site, process) {
        lines.push(format!(
            "Workplaces that can buy its {good}: {}. The middle one holds {} of {good}; {} hold less than one.",
            read.customers,
            periods(read.middle_bps),
            read.under_one_period
        ));
        lines.push(format!(
            "The first to run out is {}, which holds {}.",
            read.first.name,
            periods(read.first_bps)
        ));
    }
    lines
}

/// How long the workplace `site_id` runs on what it holds and how long its customers do, in words, from the
/// sites this view shows. Empty where the view shows no such workplace, or it planned nothing in the period
/// that closed.
#[must_use]
pub fn stock_cover_lines(snapshot: &ProductionSnapshot, site_id: &str) -> Vec<String> {
    let Some(site) = snapshot.sites.iter().find(|site| site.id == site_id) else {
        return Vec::new();
    };
    site.processes
        .iter()
        .flat_map(|process| process_lines(snapshot, site, process))
        .collect()
}

#[cfg(test)]
#[path = "stock_cover_tests.rs"]
mod tests;
