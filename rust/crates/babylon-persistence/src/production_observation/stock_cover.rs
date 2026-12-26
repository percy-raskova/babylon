//! How long a workplace runs on what it holds, and how long its customers do (ADR460): a reading of one
//! production snapshot, at the pace of the period that closed. It works out nothing the world keeps, and
//! it says nothing of a period to come: a stock is set against what one more period like the last would use.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::num::NonZeroU128;

use super::{ProductionInput, ProductionProcess, ProductionSite, ProductionSnapshot};

/// A workplace's stock and one period's use. Keep the fraction exact until the card prints it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cover {
    stock: u64,
    used: NonZeroU128,
}

impl Cover {
    fn new(stock: u64, used: u128) -> Option<Self> {
        Some(Self {
            stock,
            used: NonZeroU128::new(used)?,
        })
    }

    fn compare(self, other: Self) -> Ordering {
        let (a, b) = (u128::from(self.stock), u128::from(other.stock));
        if a == 0 || b == 0 {
            return a.cmp(&b);
        }
        // Compare use per unit of stock in reverse. Each remainder is smaller than its
        // u64 stock, so even when a period's use exceeds u64 the cross products fit.
        let (x, y) = (self.used.get(), other.used.get());
        (y / b)
            .cmp(&(x / a))
            .then_with(|| ((y % b) * a).cmp(&((x % a) * b)))
    }

    fn periods(self) -> String {
        let tenths = u128::from(self.stock) * 10 / self.used.get();
        let unit = if tenths == 10 { "period" } else { "periods" };
        format!("{}.{} {unit}", tenths / 10, tenths % 10)
    }
}

/// All lines in the workplace draw from one inventory per good and unit. A
/// service has no inventory, and an idle line uses none of the common stock.
fn first_supply_to_run_out(site: &ProductionSite) -> Option<(&ProductionInput, Cover)> {
    let mut demand = BTreeMap::new();
    for process in &site.processes {
        let Some(batches @ 1..) = process.planned_batches else {
            continue;
        };
        for input in &process.inputs {
            let Some(stock) = input.on_hand else {
                continue;
            };
            let key = (&input.good_id, &input.unit_id);
            let (_, _, used) = demand.entry(key).or_insert((input, stock, 0_u128));
            *used = used.checked_add(u128::from(input.quantity_per_batch) * u128::from(batches))?;
        }
    }
    // BTreeMap order breaks ties by material identity, independent of recipe order.
    demand
        .into_values()
        .filter_map(|(input, stock, used)| Some((input, Cover::new(stock, used)?)))
        .min_by(|(_, a), (_, b)| a.compare(*b))
}

fn finished_goods_cover(site: &ProductionSite, process: &ProductionProcess) -> Option<Cover> {
    let key = (&process.output_good_id, &process.output_unit_id);
    let stock = site
        .inventory
        .iter()
        .find(|stock| (&stock.good_id, &stock.unit_id) == key)?;
    let planned = site
        .processes
        .iter()
        .filter(|line| (&line.output_good_id, &line.output_unit_id) == key)
        .try_fold(0_u128, |total, line| {
            total.checked_add(
                u128::from(line.output_per_batch) * u128::from(line.planned_batches.unwrap_or(0)),
            )
        })?;
    Cover::new(stock.quantity, planned)
}

/// Shops have no production recipe. Their latest handling receipts give the units that
/// actually left the shop. A supply route connects each shop to the maker of this good.
fn merchant_sales<'a>(
    snapshot: &'a ProductionSnapshot,
    site: &ProductionSite,
    process: &ProductionProcess,
) -> Option<BTreeMap<&'a str, u128>> {
    let mut sales = BTreeMap::new();
    for account in &snapshot.merchant_handling_accounts {
        let Some(completed) = &account.completed else {
            continue;
        };
        if !account.coefficients.iter().any(|good| {
            good.good_id == process.output_good_id
                && good.unit_id == process.output_unit_id
                && good.supplier_site_ids.contains(&site.id)
        }) {
            continue;
        }
        let sold = completed
            .orders
            .iter()
            .filter(|order| {
                order.good_id == process.output_good_id && order.unit_id == process.output_unit_id
            })
            .try_fold(0_u128, |sum, order| {
                sum.checked_add(u128::from(order.handled_quantity))
            })?;
        sales.insert(account.site_id.as_str(), sold);
    }
    Some(sales)
}

/// The plans for this product draw from a single stock at each workplace.
fn customer_cover(
    buyer: &ProductionSite,
    supplier: &str,
    process: &ProductionProcess,
    sold: u128,
) -> Option<Cover> {
    let mut used = sold;
    let mut stock = None;
    for buying in &buyer.processes {
        let Some(batches) = buying.planned_batches else {
            continue;
        };
        for input in &buying.inputs {
            if input.good_id == process.output_good_id
                && input.unit_id == process.output_unit_id
                && input.supplier_site_ids.iter().any(|id| id == supplier)
            {
                stock = Some(input.on_hand?);
                used =
                    used.checked_add(u128::from(input.quantity_per_batch) * u128::from(batches))?;
            }
        }
    }
    if sold > 0 {
        // The merchant projection counts a sold good absent from closing inventory as sold out.
        stock = Some(
            buyer
                .inventory
                .iter()
                .find(|row| {
                    row.good_id == process.output_good_id && row.unit_id == process.output_unit_id
                })
                .map_or(0, |row| row.quantity),
        );
    }
    Cover::new(stock?, used)
}

struct CustomersCover<'a> {
    customers: usize,
    under_one_period: usize,
    middle: Cover,
    first: &'a ProductionSite,
    earliest: Cover,
}

/// Each visible workplace counts once. For an even set use the lower middle reading.
fn customers_cover<'a>(
    snapshot: &'a ProductionSnapshot,
    site: &ProductionSite,
    process: &ProductionProcess,
) -> Option<CustomersCover<'a>> {
    let sales = merchant_sales(snapshot, site, process)?;
    let mut covers: Vec<_> = snapshot
        .sites
        .iter()
        .filter(|buyer| buyer.id != site.id)
        .filter_map(|buyer| {
            let sold = sales.get(buyer.id.as_str()).copied().unwrap_or(0);
            Some((customer_cover(buyer, &site.id, process, sold)?, buyer))
        })
        .collect();
    covers.sort_unstable_by(|(a, left), (b, right)| {
        a.compare(*b).then_with(|| left.id.cmp(&right.id))
    });
    let &(earliest, first) = covers.first()?;
    Some(CustomersCover {
        customers: covers.len(),
        under_one_period: covers
            .iter()
            .filter(|(cover, _)| u128::from(cover.stock) < cover.used.get())
            .count(),
        middle: covers[(covers.len() - 1) / 2].0,
        first,
        earliest,
    })
}

/// What the process at `site` holds against what it uses and makes, and what its customers hold, in words.
fn product_lines(
    snapshot: &ProductionSnapshot,
    site: &ProductionSite,
    process: &ProductionProcess,
) -> Vec<String> {
    let good = &process.output_good;
    let mut lines = Vec::new();
    if let Some(finished) = finished_goods_cover(site, process) {
        lines.push(format!(
            "It holds {} of finished {good}.",
            finished.periods()
        ));
    }
    if let Some(read) = customers_cover(snapshot, site, process) {
        // A listed route may be a backup or temporarily closed (ADR392 B12–13).
        // The closing inventory records no promise of another dispatch.
        let verb = if read.under_one_period == 1 {
            "has"
        } else {
            "have"
        };
        lines.push(format!(
            "Among workplaces that list this supplier for {good}, {} of {} {verb} less than one period left. The middle one holds {}.",
            read.under_one_period,
            read.customers,
            read.middle.periods()
        ));
        lines.push(format!(
            "The first to run out is {}, which holds {}.",
            read.first.name,
            read.earliest.periods()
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
    let mut lines = Vec::new();
    if let Some((input, first)) = first_supply_to_run_out(site) {
        lines.push(format!(
            "Its supplies last {}. It runs out of {} first.",
            first.periods(),
            input.good
        ));
    }
    let mut products = BTreeMap::new();
    for process in &site.processes {
        if matches!(process.planned_batches, Some(1..)) {
            let key = (&process.output_good_id, &process.output_unit_id);
            products.entry(key).or_insert(process);
        }
    }
    for product in products.into_values() {
        lines.extend(product_lines(snapshot, site, product));
    }
    lines
}

#[cfg(test)]
#[path = "stock_cover_tests.rs"]
mod tests;
