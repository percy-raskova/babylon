//! How the goods makers' plans for the next period were set (PER-370), read after each close and never asserted.
//! The engine's rule is `plan_production` (`recurring/firms.rs`): for a process whose product is a storable good,
//! `planned_batches = ceil(max(0, sent + waiting + buffer - stock) / units a batch)`, where `sent` is what the
//! seller sent in the closed period, `waiting` what it was asked and has not sent, `buffer` the policy's fixed
//! output buffer and `stock` its stock of the product at the close; rule A6 (`recurring/spare_money.rs`) may then
//! raise it. Every term is the engine's own, from the plan receipt; the print values them at the price the seller
//! posted at the open of the closed period. Whole numbers: units as `i128`, money as `i128` micros printed in
//! thousand millions of dollars, a division names its rounding (down), and ordered maps only.
use super::country_bench::BenchPeriod;
use super::economy_health;
use super::first_periods::Facts;
use super::money_circuit;
use super::money_circuit::CircuitFacts;
use babylon_material_circuit::{
    CommodityKind, GoodId, MaterialCatalog, MaterialCircuitState, OrderId, ProcessId, SiteId,
    UnitId,
};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

type OfferKey = (SiteId, GoodId, UnitId);

/// What is read of the catalog once: the processes whose product is a storable good.
pub struct PlanFacts {
    /// A process's product and its units a batch.
    outputs: BTreeMap<ProcessId, (GoodId, UnitId, u64)>,
    storable: BTreeSet<(GoodId, UnitId)>,
    /// Every process of the catalog with its workplace, its labor and its storable inputs a batch.
    processes: Vec<Process>,
}

/// One process of the catalog: what a batch takes of its workplace's shared resources.
struct Process {
    id: ProcessId,
    site: SiteId,
    labor: Option<(UnitId, u64)>,
    inputs: Vec<(GoodId, UnitId, u64)>,
}

impl PlanFacts {
    /// Reads the catalog.
    pub fn read(catalog: &MaterialCatalog) -> Self {
        let storable: BTreeSet<(GoodId, UnitId)> = catalog
            .commodities
            .iter()
            .filter(|c| matches!(c.kind, CommodityKind::Storable { .. }))
            .map(|c| (c.good_id, c.unit_id))
            .collect();
        let outputs = catalog
            .process_outputs
            .iter()
            .filter(|o| storable.contains(&(o.good_id, o.unit_id)))
            .map(|o| (o.process_id, (o.good_id, o.unit_id, o.quantity_per_batch)))
            .collect();
        let processes = catalog
            .process_outputs
            .iter()
            .map(|o| Process {
                id: o.process_id,
                site: o.site_id,
                labor: catalog
                    .labor_coefficients
                    .iter()
                    .find(|row| row.process_id == o.process_id)
                    .map(|row| (row.unit_id, row.quantity_per_batch)),
                inputs: catalog
                    .input_coefficients
                    .iter()
                    .filter(|row| {
                        row.process_id == o.process_id
                            && storable.contains(&(row.good_id, row.unit_id))
                    })
                    .map(|row| (row.good_id, row.unit_id, row.quantity_per_batch))
                    .collect(),
            })
            .collect();
        Self {
            outputs,
            storable,
            processes,
        }
    }
}

/// Every seller's posted price in a state, in micros.
fn prices(state: &MaterialCircuitState) -> BTreeMap<OfferKey, i128> {
    economy_health::economy(state)
        .recurring
        .iter()
        .flat_map(|recurring| recurring.offers.iter())
        .map(|offer| {
            (
                (offer.site_id, offer.good_id, offer.unit_id),
                offer.unit_price.micro_units(),
            )
        })
        .collect()
}

fn stock(state: &MaterialCircuitState) -> BTreeMap<OfferKey, u64> {
    state
        .inventory
        .iter()
        .map(|row| ((row.site_id, row.good_id, row.unit_id), row.quantity))
        .collect()
}

/// The plan of each process in a state's recurring economy.
fn plans(state: &MaterialCircuitState) -> BTreeMap<ProcessId, u64> {
    economy_health::economy(state)
        .recurring
        .iter()
        .flat_map(|recurring| recurring.production.iter())
        .map(|plan| (plan.process_id, plan.planned_batches))
        .collect()
}

/// The seller and product of each order of a state.
fn orders(state: &MaterialCircuitState) -> BTreeMap<OrderId, OfferKey> {
    state
        .orders
        .iter()
        .map(|o| (o.order_id, (o.supplier_site_id, o.good_id, o.unit_id)))
        .collect()
}

/// Stock on hand with the freight lots whose stage arrives by the state's period, as the engine's planning
/// counts what will be there (but for a lot's later stages and its loss on the way, which are not read here).
fn supply(state: &MaterialCircuitState) -> BTreeMap<OfferKey, u128> {
    let mut found: BTreeMap<OfferKey, u128> = BTreeMap::new();
    for row in &state.inventory {
        *found
            .entry((row.site_id, row.good_id, row.unit_id))
            .or_default() += u128::from(row.quantity);
    }
    for lot in &state.freight {
        if lot.stage_arrival_period <= state.period {
            *found
                .entry((lot.destination_site_id, lot.good_id, lot.unit_id))
                .or_default() += u128::from(lot.quantity);
        }
    }
    found
}

/// What is read of the state at the open of a period, before the step.
pub struct PlanOpen {
    period: u64,
    prices: BTreeMap<OfferKey, i128>,
    stock: BTreeMap<OfferKey, u64>,
    orders: BTreeMap<OrderId, OfferKey>,
    /// The recurring plan of each process, and its commitment and capacity row of the period.
    plans: BTreeMap<ProcessId, u64>,
    commitments: BTreeMap<ProcessId, u64>,
    capacities: BTreeMap<ProcessId, u64>,
    /// The hours of each workplace and labor unit in the period's labor row.
    hours: BTreeMap<(SiteId, UnitId), u64>,
    /// Stock on hand with the freight lots whose stage arrives by the period.
    supply: BTreeMap<OfferKey, u128>,
}

impl PlanOpen {
    /// Reads the state at the open of its period.
    pub fn read(state: &MaterialCircuitState) -> Self {
        Self {
            period: state.period,
            prices: prices(state),
            stock: stock(state),
            orders: orders(state),
            plans: plans(state),
            commitments: state
                .production_commitments
                .iter()
                .filter(|row| row.period == state.period)
                .map(|row| (row.process_id, row.planned_batches))
                .collect(),
            capacities: state
                .capacities
                .iter()
                .filter(|row| row.period == state.period)
                .map(|row| (row.process_id, row.available_batches))
                .collect(),
            hours: state
                .labor
                .iter()
                .filter(|row| row.period == state.period)
                .map(|row| ((row.site_id, row.unit_id), row.available))
                .collect(),
            supply: supply(state),
        }
    }
}

/// The base of the price indices: each offer's price at the open of period 1 and its weight.
#[derive(Default)]
pub struct PriceBase {
    /// By index name: each offer's weight in units and its price at the open of period 1.
    weights: BTreeMap<&'static str, BTreeMap<OfferKey, (i128, i128)>>,
}

/// The sums of one line: money in micros at the prices posted at the open, batches as counted.
#[derive(Clone, Copy, Default)]
struct Terms {
    makers: u64,
    plan: i128,
    made: i128,
    stock_open: i128,
    asked: i128,
    admitted: i128,
    sent_new: i128,
    sent: i128,
    delivered: i128,
    waiting: i128,
    buffer: i128,
    stock_close: i128,
    base_next: i128,
    final_next: i128,
    /// The parts of `base_next - plan`: sent less this period's plan, waiting, buffer less closing stock, and
    /// what the floor at 0 and the whole batch add.
    by_sent: i128,
    by_stock: i128,
    by_floor: i128,
    /// Makers whose plan fell, by the more negative of the two parts, and those whose plan rose or held.
    fell: [(u64, i128, i128); 2],
    rose: (u64, i128, i128),
    held: u64,
    /// Where a maker sent less than it planned to make: the shortfall by its first cause.
    short_not_sent: i128,
    short_not_admitted: i128,
    short_not_asked: i128,
    /// What was admitted above the stock at the open and the period's product together.
    above_supply: i128,
    batches_plan: u128,
    batches_next: u128,
}

/// One seller's orders of the closed period, in units.
#[derive(Clone, Copy, Default)]
struct Ordered {
    asked: u64,
    admitted: u64,
    sent_new: u64,
    delivered: u64,
}

/// The orders of the period by seller and product: what the buyers' restocking and equipment decisions asked
/// and were admitted, what of those new orders was sent, and what was delivered of any order.
fn ordered(open: &PlanOpen, stepped: &BenchPeriod) -> BTreeMap<OfferKey, Ordered> {
    let receipts = &stepped.receipts;
    let mut by: BTreeMap<OfferKey, Ordered> = BTreeMap::new();
    let mut known = open.orders.clone();
    let mut new: BTreeSet<OrderId> = BTreeSet::new();
    for row in &receipts.procurement {
        let key = (row.supplier_site_id, row.good_id, row.unit_id);
        let entry = by.entry(key).or_default();
        entry.asked += row.desired_quantity;
        entry.admitted += row.admitted_quantity;
        known.insert(row.order_id, key);
        new.insert(row.order_id);
    }
    for row in &receipts.dispatches {
        if let (true, Some(key)) = (new.contains(&row.order_id), known.get(&row.order_id)) {
            by.entry(*key).or_default().sent_new += row.quantity;
        }
    }
    for row in &receipts.local_transfers {
        let key = (row.supplier_site_id, row.good_id, row.unit_id);
        let entry = by.entry(key).or_default();
        entry.delivered += row.quantity;
        if new.contains(&row.order_id) {
            entry.sent_new += row.quantity;
        }
    }
    for row in &receipts.deliveries {
        if let Some(key) = known.get(&row.order_id) {
            by.entry(*key).or_default().delivered += row.quantity;
        }
    }
    by
}

fn add_maker(sums: &mut Terms, units: &MakerUnits, price: i128) {
    let worth = |quantity: i128| quantity * price;
    let plan = units.plan_batches * units.per_batch;
    let next = units.next_batches * units.per_batch;
    let by_sent = units.sent - plan;
    let by_stock = units.buffer - units.stock_close;
    sums.makers += 1;
    sums.plan += worth(plan);
    sums.made += worth(units.made_batches * units.per_batch);
    sums.stock_open += worth(units.stock_open);
    sums.asked += worth(units.asked);
    sums.admitted += worth(units.admitted);
    sums.sent_new += worth(units.sent_new);
    sums.sent += worth(units.sent);
    sums.delivered += worth(units.delivered);
    sums.waiting += worth(units.waiting);
    sums.buffer += worth(units.buffer);
    sums.stock_close += worth(units.stock_close);
    sums.base_next += worth(next);
    sums.final_next += worth(units.final_batches * units.per_batch);
    sums.by_sent += worth(by_sent);
    sums.by_stock += worth(by_stock);
    sums.by_floor += worth(next - plan - by_sent - units.waiting - by_stock);
    sums.batches_plan += units.plan_batches.unsigned_abs();
    sums.batches_next += units.next_batches.unsigned_abs();
    let change = units.next_batches - units.plan_batches;
    match change.cmp(&0) {
        Ordering::Less => {
            let slot = &mut sums.fell[usize::from(by_stock < by_sent)];
            *slot = (slot.0 + 1, slot.1 - change, slot.2 + worth(plan - next));
        }
        Ordering::Greater => {
            sums.rose = (
                sums.rose.0 + 1,
                sums.rose.1 + change,
                sums.rose.2 + worth(next - plan),
            );
        }
        Ordering::Equal => sums.held += 1,
    }
    let short = (plan - units.sent).max(0);
    let not_sent = short.min((units.admitted - units.sent_new).max(0));
    let not_admitted = (short - not_sent).min((units.asked - units.admitted).max(0));
    sums.short_not_sent += worth(not_sent);
    sums.short_not_admitted += worth(not_admitted);
    sums.short_not_asked += worth(short - not_sent - not_admitted);
    let supply = units.stock_open + units.made_batches * units.per_batch;
    sums.above_supply += worth((units.admitted - supply).max(0));
}

/// One maker's terms of one close, in units and batches.
struct MakerUnits {
    per_batch: i128,
    plan_batches: i128,
    made_batches: i128,
    next_batches: i128,
    final_batches: i128,
    stock_open: i128,
    asked: i128,
    admitted: i128,
    sent_new: i128,
    sent: i128,
    delivered: i128,
    waiting: i128,
    buffer: i128,
    stock_close: i128,
}

fn maker_line(period: u64, name: &str, t: &Terms) -> String {
    let bn = money_circuit::bn;
    format!(
        "PLAN-TERMS {period} MAKERS {name}: {} makers; this period: planned {} ({} batches), made {}, stock at the open {}; buyers' orders at this close: asked {}, admitted {}, sent of them {}, cancelled unsent {}, admitted above stock at the open and the product together {}; the plan's terms: sent {} + waiting {} + buffer {} - closing stock {}; plan for period {} {} ({} batches), after rule A6 {}; delivered in the period {}; the change of the plan {} = sent less this period's plan {} + waiting {} + buffer less closing stock {} + the floor at 0 and whole batches {}; plans fell at {} makers by {} batches ({}) where sent under plan is the larger part and at {} by {} batches ({}) where stock over the buffer is; rose at {} by {} batches ({}); held at {}; where sent was under this period's plan, the shortfall: admitted and not sent {}, asked and not admitted {}, not asked {}",
        t.makers,
        bn(t.plan),
        t.batches_plan,
        bn(t.made),
        bn(t.stock_open),
        bn(t.asked),
        bn(t.admitted),
        bn(t.sent_new),
        bn(t.admitted - t.sent_new),
        bn(t.above_supply),
        bn(t.sent),
        bn(t.waiting),
        bn(t.buffer),
        bn(t.stock_close),
        period + 1,
        bn(t.base_next),
        t.batches_next,
        bn(t.final_next),
        bn(t.delivered),
        bn(t.base_next - t.plan),
        bn(t.by_sent),
        bn(t.waiting),
        bn(t.by_stock),
        bn(t.by_floor),
        t.fell[0].0,
        t.fell[0].1,
        bn(t.fell[0].2),
        t.fell[1].0,
        t.fell[1].1,
        bn(t.fell[1].2),
        t.rose.0,
        t.rose.1,
        bn(t.rose.2),
        t.held,
        bn(t.short_not_sent),
        bn(t.short_not_admitted),
        bn(t.short_not_asked),
    )
}

fn merge(all: &mut Terms, t: &Terms) {
    all.makers += t.makers;
    for (sum, part) in [
        (&mut all.plan, t.plan),
        (&mut all.made, t.made),
        (&mut all.stock_open, t.stock_open),
        (&mut all.asked, t.asked),
        (&mut all.admitted, t.admitted),
        (&mut all.sent_new, t.sent_new),
        (&mut all.sent, t.sent),
        (&mut all.delivered, t.delivered),
        (&mut all.waiting, t.waiting),
        (&mut all.buffer, t.buffer),
        (&mut all.stock_close, t.stock_close),
        (&mut all.base_next, t.base_next),
        (&mut all.final_next, t.final_next),
        (&mut all.by_sent, t.by_sent),
        (&mut all.by_stock, t.by_stock),
        (&mut all.by_floor, t.by_floor),
        (&mut all.short_not_sent, t.short_not_sent),
        (&mut all.short_not_admitted, t.short_not_admitted),
        (&mut all.short_not_asked, t.short_not_asked),
        (&mut all.above_supply, t.above_supply),
    ] {
        *sum += part;
    }
    for at in 0..2 {
        all.fell[at].0 += t.fell[at].0;
        all.fell[at].1 += t.fell[at].1;
        all.fell[at].2 += t.fell[at].2;
    }
    all.rose = (
        all.rose.0 + t.rose.0,
        all.rose.1 + t.rose.1,
        all.rose.2 + t.rose.2,
    );
    all.held += t.held;
    all.batches_plan += t.batches_plan;
    all.batches_next += t.batches_next;
}

/// The makers' lines of one close: one for each trade of the counties that makes a storable good, and one for all.
fn maker_lines(
    facts: &Facts,
    plan: &PlanFacts,
    open: &PlanOpen,
    stepped: &BenchPeriod,
    after: &MaterialCircuitState,
) -> Vec<String> {
    let receipts = &stepped.receipts;
    let run: BTreeMap<ProcessId, (u64, u64)> = receipts
        .production
        .iter()
        .map(|row| (row.process_id, (row.planned_batches, row.produced_batches)))
        .collect();
    let orders = ordered(open, stepped);
    let after_plans = plans(after);
    let mut by: BTreeMap<String, Terms> = BTreeMap::new();
    for row in &receipts.production_plans {
        let (Some(trade), Some((good, unit, per_batch))) = (
            facts.trade(row.site_id),
            plan.outputs.get(&row.process_id).copied(),
        ) else {
            continue;
        };
        let key = (row.site_id, good, unit);
        let Some(price) = open.prices.get(&key).copied() else {
            continue;
        };
        let (planned, made) = run.get(&row.process_id).copied().unwrap_or((0, 0));
        let order = orders.get(&key).copied().unwrap_or_default();
        let units = MakerUnits {
            per_batch: i128::from(per_batch),
            plan_batches: i128::from(planned),
            made_batches: i128::from(made),
            next_batches: i128::from(row.planned_batches),
            final_batches: i128::from(
                after_plans
                    .get(&row.process_id)
                    .copied()
                    .unwrap_or(row.planned_batches),
            ),
            stock_open: i128::from(open.stock.get(&key).copied().unwrap_or(0)),
            asked: i128::from(order.asked),
            admitted: i128::from(order.admitted),
            sent_new: i128::from(order.sent_new),
            sent: i128::from(row.dispatched_quantity),
            delivered: i128::from(order.delivered),
            waiting: i128::from(row.unshipped_quantity),
            buffer: i128::from(row.output_buffer),
            stock_close: i128::from(row.closing_output_stock),
        };
        add_maker(by.entry(trade.to_owned()).or_default(), &units, price);
    }
    let mut all = Terms::default();
    let mut lines = Vec::new();
    for (trade, terms) in &by {
        merge(&mut all, terms);
        lines.push(maker_line(stepped.period, trade, terms));
    }
    lines.push(maker_line(stepped.period, "all trades", &all));
    lines
}

/// What held a commitment under its plan, in the order the print reads them.
const BOUNDS: [&str; 5] = [
    "capacity",
    "people present",
    "a goods input",
    "both people and a goods input",
    "not read",
];

/// One trade's plans at the open against the commitments the engine gave them.
#[derive(Clone, Copy, Default)]
struct Commitments {
    processes: u64,
    plan: i128,
    committed: i128,
    made: i128,
    /// By `BOUNDS`: processes committed under their plan and the cut.
    cut: [(u64, i128); 5],
}

/// What each workplace's plans ask of its shared resources at the batches the plans and capacity allow, and
/// which are short: `(asked, there)` by labor row and by stocked input.
struct Asked {
    hours: BTreeMap<(SiteId, UnitId), u128>,
    goods: BTreeMap<OfferKey, u128>,
}

fn asked_of_resources(plan: &PlanFacts, open: &PlanOpen) -> Asked {
    let mut asked = Asked {
        hours: BTreeMap::new(),
        goods: BTreeMap::new(),
    };
    for process in &plan.processes {
        let batches = u128::from(wanted_batches(open, process.id));
        if let Some((unit, per)) = process.labor {
            *asked.hours.entry((process.site, unit)).or_default() += batches * u128::from(per);
        }
        for (good, unit, per) in &process.inputs {
            *asked.goods.entry((process.site, *good, *unit)).or_default() +=
                batches * u128::from(*per);
        }
    }
    asked
}

/// The batches a process's plan asks within its capacity row (a process with no row is taken as unbounded).
fn wanted_batches(open: &PlanOpen, process: ProcessId) -> u64 {
    let plan = open.plans.get(&process).copied().unwrap_or(0);
    open.capacities
        .get(&process)
        .map_or(plan, |capacity| plan.min(*capacity))
}

/// The commitments of the period against the plans at its open, for the counties' makers of storable goods. The
/// engine commits `min(plan, capacity)` and cuts it in proportion wherever the workplace's plans together ask
/// more of a labor row or of a stocked input than is there (`derive_next_period_production`).
fn commitment_lines(
    facts: &Facts,
    plan: &PlanFacts,
    open: &PlanOpen,
    stepped: &BenchPeriod,
) -> Vec<String> {
    let asked = asked_of_resources(plan, open);
    let made: BTreeMap<ProcessId, u64> = stepped
        .receipts
        .production
        .iter()
        .map(|row| (row.process_id, row.produced_batches))
        .collect();
    let mut by: BTreeMap<String, Commitments> = BTreeMap::new();
    for process in &plan.processes {
        let (Some(trade), Some((good, unit, per_batch))) = (
            facts.trade(process.site),
            plan.outputs.get(&process.id).copied(),
        ) else {
            continue;
        };
        let Some(price) = open.prices.get(&(process.site, good, unit)).copied() else {
            continue;
        };
        let worth = |batches: u64| i128::from(batches) * i128::from(per_batch) * price;
        let planned = open.plans.get(&process.id).copied().unwrap_or(0);
        let committed = open.commitments.get(&process.id).copied().unwrap_or(0);
        for name in [trade, "all trades"] {
            let sums = by.entry(name.to_owned()).or_default();
            sums.processes += 1;
            sums.plan += worth(planned);
            sums.committed += worth(committed);
            sums.made += worth(made.get(&process.id).copied().unwrap_or(0));
            if committed >= planned {
                continue;
            }
            let within = wanted_batches(open, process.id);
            let capacity_cut = planned - within;
            if capacity_cut > 0 {
                sums.cut[0] = (sums.cut[0].0 + 1, sums.cut[0].1 + worth(capacity_cut));
            }
            if committed >= within {
                continue;
            }
            let short_of_people = process.labor.is_some_and(|(labor, _)| {
                let key = (process.site, labor);
                asked.hours.get(&key).copied().unwrap_or(0)
                    > u128::from(open.hours.get(&key).copied().unwrap_or(0))
            });
            let short_of_goods = process.inputs.iter().any(|(good, unit, _)| {
                let key = (process.site, *good, *unit);
                asked.goods.get(&key).copied().unwrap_or(0)
                    > open.supply.get(&key).copied().unwrap_or(0)
            });
            let at = match (short_of_people, short_of_goods) {
                (true, false) => 1,
                (false, true) => 2,
                (true, true) => 3,
                (false, false) => 4,
            };
            sums.cut[at] = (
                sums.cut[at].0 + 1,
                sums.cut[at].1 + worth(within - committed),
            );
        }
    }
    by.iter()
        .map(|(trade, sums)| {
            let mut text = format!(
                "PLAN-TERMS {} COMMITTED {trade}: {} processes; plan at the open {}, committed {}, made {}; committed under the plan by",
                stepped.period,
                sums.processes,
                money_circuit::bn(sums.plan),
                money_circuit::bn(sums.committed),
                money_circuit::bn(sums.made),
            );
            for (name, (count, cut)) in BOUNDS.iter().zip(sums.cut) {
                let _ = write!(text, " {name} {} ({count} processes);", money_circuit::bn(cut));
            }
            text
        })
        .collect()
}

/// The workplaces of one kind that open a period with less of a stored supply than their plans use in it.
#[derive(Default)]
struct Shelves {
    working: u64,
    short: u64,
    /// The hours of the plans, and those a short supply leaves without it, by the supply that leaves the most.
    hours: u128,
    cut: u128,
    by_good: BTreeMap<GoodId, u128>,
}

/// Who runs short of a stored supply, at home and abroad (ADR460): every process with a plan, against its stock
/// on hand with the freight whose stage arrives by the period. Each short workplace of a dependency has a line of
/// its own, with its place, its trade and the supply that leaves the most undone.
fn shelf_lines(circuit: &CircuitFacts, plan: &PlanFacts, open: &PlanOpen) -> Vec<String> {
    let asked = asked_of_resources(plan, open);
    let mut wants: BTreeMap<GoodId, Want> = BTreeMap::new();
    let mut by: BTreeMap<&'static str, Shelves> = BTreeMap::new();
    let mut places = Vec::new();
    for process in &plan.processes {
        let hours = process.labor.map_or(0, |(_, per)| {
            u128::from(wanted_batches(open, process.id)) * u128::from(per)
        });
        if hours == 0 || process.inputs.is_empty() {
            continue;
        }
        let shelves = by.entry(circuit.place_kind(process.site)).or_default();
        shelves.working += 1;
        shelves.hours += hours;
        if circuit.is_domestic(process.site) {
            for (good, unit, _) in &process.inputs {
                let key = (process.site, *good, *unit);
                let need = asked.goods.get(&key).copied().unwrap_or(0);
                let there = open.supply.get(&key).copied().unwrap_or(0);
                let want = wants.entry(*good).or_default();
                want.plants += 1;
                want.need += need;
                want.there += there.min(need);
                want.short += u64::from(there < need);
                want.stopped += u64::from(there * 10 < need);
                want.cut += (hours * (need - there.min(need)))
                    .checked_div(need)
                    .unwrap_or(0);
            }
        }
        let worst = process
            .inputs
            .iter()
            .filter_map(|(good, unit, _)| {
                let key = (process.site, *good, *unit);
                let need = asked.goods.get(&key).copied().unwrap_or(0);
                let there = open.supply.get(&key).copied().unwrap_or(0);
                (need > there).then(|| (hours * (need - there) / need, *good, need, there))
            })
            .max();
        if let Some((cut, good, need, there)) = worst {
            if let Some(place) = circuit.dependency(process.site) {
                places.push(format!(
                    "PLAN-TERMS {} SHORT AT {place}: {there} of the {need} {} its plan uses; hours planned {hours}, left without it {cut}",
                    open.period,
                    circuit.good(good)
                ));
            }
            shelves.short += 1;
            shelves.cut += cut;
            *shelves.by_good.entry(good).or_default() += cut;
        }
    }
    by.iter()
        .map(|(kind, shelves)| {
            let mut text = format!(
                "PLAN-TERMS {} SHELVES {kind}: {} processes with a plan, {} short of a stored supply; hours planned {}, left without it {}; by the supply",
                open.period, shelves.working, shelves.short, shelves.hours, shelves.cut
            );
            for (good, cut) in &shelves.by_good {
                let [a, b, ..] = good.as_bytes();
                let _ = write!(text, " {a:02x}{b:02x}:{cut}");
            }
            text
        })
        .chain(places)
        .chain(wants.iter().map(|(good, want)| {
            format!(
                "PLAN-TERMS {} WANT {} at home: {} plants plan with it, {} short of it, {} with less than a tenth; they need {} and have {} of it; hours left without it {}",
                open.period,
                circuit.good(*good),
                want.plants,
                want.short,
                want.stopped,
                want.need,
                want.there,
                want.cut,
            )
        }))
        .collect()
}

/// What the counties' plants need of one good for the plans they open a period with, and how many go short of it.
#[derive(Default)]
struct Want {
    plants: u64,
    short: u64,
    stopped: u64,
    need: u128,
    there: u128,
    cut: u128,
}

/// The restocking decisions of one kind of buyer at one kind of seller, in micros at the decision's price.
#[derive(Clone, Copy, Default)]
struct Restock {
    rows: u64,
    asking_nothing: u64,
    target: i128,
    on_hand: i128,
    inbound: i128,
    asked: i128,
    admitted: i128,
}

/// The restocking decisions of storable goods at this close, by the buyer's kind and the seller's.
fn restock_lines(circuit: &CircuitFacts, plan: &PlanFacts, stepped: &BenchPeriod) -> Vec<String> {
    let mut by: BTreeMap<(&'static str, &'static str), Restock> = BTreeMap::new();
    for row in &stepped.receipts.procurement {
        if !plan.storable.contains(&(row.good_id, row.unit_id)) {
            continue;
        }
        let (buyer, seller) = (
            circuit.kind(row.buyer_site_id),
            circuit.kind(row.supplier_site_id),
        );
        if buyer == seller && !circuit.is_domestic(row.buyer_site_id) {
            continue;
        }
        let entry = by.entry((buyer, seller)).or_default();
        let worth = |quantity: u64| i128::from(quantity) * row.unit_price.micro_units();
        entry.rows += 1;
        entry.asking_nothing += u64::from(row.desired_quantity == 0);
        entry.target += worth(row.target_stock);
        entry.on_hand += worth(row.on_hand);
        entry.inbound += worth(row.outstanding_inbound);
        entry.asked += worth(row.desired_quantity);
        entry.admitted += worth(row.admitted_quantity);
    }
    let bn = money_circuit::bn;
    by.iter()
        .map(|((buyer, seller), r)| {
            format!(
                "PLAN-TERMS {} RESTOCK {buyer} from {seller}: {} decisions, {} asking nothing; at the decision's price: target stock {}, on hand {}, inbound {}, asked (target less both, to the most a decision buys) {}, admitted {}",
                stepped.period,
                r.rows,
                r.asking_nothing,
                bn(r.target),
                bn(r.on_hand),
                bn(r.inbound),
                bn(r.asked),
                bn(r.admitted),
            )
        })
        .collect()
}

/// Sets the base of the indices at the first close: goods makers' and services' offers weighted by the units made
/// in period 1, merchants' offers by their stock at the open of period 1; prices at the open of period 1.
fn set_base(
    circuit: &CircuitFacts,
    plan: &PlanFacts,
    open: &PlanOpen,
    stepped: &BenchPeriod,
    base: &mut PriceBase,
) {
    let mut weigh = |name: &'static str, key: OfferKey, units: u64| {
        if let (true, Some(price)) = (circuit.is_domestic(key.0), open.prices.get(&key)) {
            let entry = base
                .weights
                .entry(name)
                .or_default()
                .entry(key)
                .or_default();
            *entry = (entry.0 + i128::from(units), *price);
        }
    };
    for row in &stepped.receipts.production {
        if let Some((good, unit, per_batch)) = plan.outputs.get(&row.process_id).copied() {
            weigh(
                "goods at their makers",
                (row.site_id, good, unit),
                row.produced_batches * per_batch,
            );
        }
    }
    for row in &stepped.receipts.service_outputs {
        weigh(
            "services",
            (row.site_id, row.good_id, row.unit_id),
            row.produced_quantity,
        );
    }
    for (key, units) in &open.stock {
        if circuit.kind(key.0) == "merchants" {
            weigh("goods at the merchants", *key, *units);
        }
    }
}

/// The price lines of one close: each index of the prices posted after the close over those at the open of
/// period 1, in parts of a million rounded down; the engine's price decisions; and the short markets.
fn price_lines(
    circuit: &CircuitFacts,
    stepped: &BenchPeriod,
    after: &MaterialCircuitState,
    base: &PriceBase,
) -> Vec<String> {
    let period = stepped.period;
    let now = prices(after);
    let mut text = format!(
        "PLAN-TERMS {period} PRICES posted for period {} over the open of period 1 (ppm):",
        period + 1
    );
    for (name, weights) in &base.weights {
        let (mut then, mut at_now) = (0_i128, 0_i128);
        for (key, (units, price)) in weights {
            then += units * price;
            at_now += units * now.get(key).copied().unwrap_or(*price);
        }
        let _ = write!(
            text,
            " {name} {};",
            (at_now * 1_000_000).checked_div(then).unwrap_or(0)
        );
    }
    let mut decisions: BTreeMap<String, u64> = BTreeMap::new();
    for row in &stepped.receipts.prices {
        if circuit.is_domestic(row.site_id) {
            let kind = circuit.kind(row.site_id);
            *decisions
                .entry(format!("{kind} {:?}", row.reason))
                .or_default() += 1;
        }
    }
    for row in &stepped.receipts.service_markets {
        if circuit.is_domestic(row.site_id) {
            *decisions
                .entry(format!("service {:?}", row.reason))
                .or_default() += 1;
        }
    }
    let _ = write!(
        text,
        " the counties' sellers' price decisions {decisions:?}"
    );
    let mut short: BTreeMap<String, (u64, i128, i128, i128)> = BTreeMap::new();
    for row in &stepped.market_clearings {
        if !circuit.is_domestic(row.site_id) {
            continue;
        }
        let entry = short.entry(format!("{:?}", row.moment)).or_default();
        let (quote, cleared) = (
            row.quote_price.micro_units(),
            row.clearing_price.micro_units(),
        );
        entry.0 += 1;
        entry.1 += i128::from(row.sold_quantity) * quote;
        entry.2 += i128::from(row.sold_quantity) * cleared;
        entry.3 = entry
            .3
            .max((cleared * 1_000_000).checked_div(quote).unwrap_or(0));
    }
    let mut lines = vec![text];
    for (moment, (count, at_quote, paid, highest)) in short {
        lines.push(format!(
            "PLAN-TERMS {period} SHORT MARKETS {moment} at the counties' sellers: {count}; what was sold at the quotes {}, at the market's price {} ({} ppm of the quotes); the highest price over its quote {highest} ppm",
            money_circuit::bn(at_quote),
            money_circuit::bn(paid),
            (paid * 1_000_000).checked_div(at_quote).unwrap_or(0),
        ));
    }
    lines
}

/// The lines of one close. `open` is the state before the step, `after` the state after it; `base` takes the
/// base of the price indices at the first close it is given.
///
/// # Errors
/// A state at the open of another period than the step's.
pub fn close(
    facts: (&Facts, &CircuitFacts, &PlanFacts),
    open: &PlanOpen,
    stepped: &BenchPeriod,
    after: &MaterialCircuitState,
    base: &mut PriceBase,
) -> Result<Vec<String>, String> {
    let (first, circuit, plan) = facts;
    if open.period != stepped.period {
        return Err(format!(
            "the state at the open is of period {}, the step closed period {}",
            open.period, stepped.period
        ));
    }
    if base.weights.is_empty() {
        set_base(circuit, plan, open, stepped, base);
    }
    let mut lines = commitment_lines(first, plan, open, stepped);
    lines.extend(maker_lines(first, plan, open, stepped, after));
    lines.extend(shelf_lines(circuit, plan, open));
    lines.extend(restock_lines(circuit, plan, stepped));
    lines.extend(price_lines(circuit, stepped, after, base));
    Ok(lines)
}

/// The text of the new lines for a reader of the print.
pub fn header() -> String {
    "PLAN-TERMS lines (PER-370), printed after each close's money circuit and never asserted. Money is in thousand millions of dollars at the price the seller posted at the open of the closed period. COMMITTED k sets the plan each of the counties' makers of storable goods held at the open of period k (the plan of close k - 1 after rule A6) against the batches the engine committed for the period and those made: the engine commits the plan within the capacity row and cuts it in proportion wherever the workplace's plans together ask more of the period's labor row or of a stocked input than is there (`derive_next_period_production`). A process committed under its plan is counted under what its workplace was short of at the open: its labor row (people present), a stocked input (stock on hand with the freight whose stage arrives by the period), both, or neither read. MAKERS k reads, for the counties' processes whose product is a storable good, the engine's own plan receipt: the plan for period k + 1 is the whole batches of sent + waiting + buffer - closing stock, never under 0 (`plan_production`), where sent is what the seller sent in period k, waiting what it was asked and has not sent (open orders, households' expired demand, what buyers were priced out of, and what a price that stepped down gains), and the buffer is fixed; rule A6 may raise it from spare money, and the state after the close gives that plan. The change of the plan from this period's is given in the rule's own parts. A maker whose plan fell is counted under the more negative of two parts: sent less this period's plan, or buffer less closing stock. Where a maker sent less than it planned to make, the shortfall goes first to what it was admitted at this close and did not send (cancelled), then to what was asked of it and not admitted, and the rest was not asked. Buyers' orders are the restocking decisions of this close at the seller; equipment orders are made after the dispatch and are in waiting. SHELVES k counts, for each kind of workplace, the processes with a plan that open period k with less of a stored supply (stock on hand with the freight whose stage arrives by the period) than their workplace's plans use of it, and the hours of the plans that the supply shortest of all leaves without it. RESTOCK k gives the restocking decisions of storable goods by the buyer's kind and the seller's (those wholly abroad are left out): a decision asks its fixed target stock less what is on hand and inbound. PRICES k gives three indices of posted prices, each a fixed basket: goods at their makers and services weighted by the units made in period 1, goods at the merchants by their stock at the opening. SHORT MARKETS k gives what the short markets sold at their quotes and at the market's price.".to_owned()
}
