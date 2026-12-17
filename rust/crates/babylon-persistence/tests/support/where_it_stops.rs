//! Where the goods and the services of the rebuilt country stop (PER-378), read after each close and never
//! asserted.
//!
//! Four tables beside the money by kind of holder, each from the engine's own state and receipts: (1) the
//! counties' goods makers' stock beside the orders they have not sent, by product, and whose orders those are;
//! (2) the plans of the processes that have unsent orders, beside the terms the plan rule reads and what the
//! close then commits; (3) the cash of the workplaces whose hiring the money cut, beside the rest's; (4) what
//! the service providers were asked and did not admit, by cause, and what the short markets charged above the
//! posted prices. A class named here that no receipt names is this reader's own and its line says so. Whole
//! numbers; ordered maps only.
use super::country_bench::BenchPeriod;
use super::economy_health;
use super::money_by_holder::{self, HolderFacts, Valued, HOLDERS, MAKERS, REGIONS};
use super::money_circuit;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, GoodId, HiringLimit, MarketClearingReceipt, MarketMoment,
    MaterialCircuitState, OrderId, ProcessId, SiteId, UnitId,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

const TAG: &str = "WHERE-IT-STOPS";
const LIMITS: [&str; 5] = ["none", "capacity", "inputs", "money", "other"];
const EVERY: &str = "EVERY PRODUCT";

type Product = (SiteId, GoodId, UnitId);
/// A maker's product: its stock at the close and what it was asked and has not sent, as its plan receipt
/// carries them.
type Stocks = BTreeMap<Product, (u64, u64)>;

const fn limit_index(limit: HiringLimit) -> usize {
    match limit {
        HiringLimit::None => 0,
        HiringLimit::Capacity => 1,
        HiringLimit::Inputs => 2,
        HiringLimit::Money => 3,
        HiringLimit::Other => 4,
    }
}

/// The plans the production policies stand at.
fn plans(state: &MaterialCircuitState) -> BTreeMap<ProcessId, u64> {
    economy_health::economy(state)
        .recurring
        .iter()
        .flat_map(|recurring| recurring.production.iter())
        .map(|policy| (policy.process_id, policy.planned_batches))
        .collect()
}

/// What the installed equipment runs in a period, by process.
fn capacities(state: &MaterialCircuitState, period: u64) -> BTreeMap<ProcessId, u64> {
    state
        .capacities
        .iter()
        .filter(|row| row.period == period)
        .map(|row| (row.process_id, row.available_batches))
        .collect()
}

/// What is read of the state at the open of a period, before the step.
pub struct StopsOpen {
    period: u64,
    prices: BTreeMap<Product, i128>,
    capacities: BTreeMap<ProcessId, u64>,
    plans: BTreeMap<ProcessId, u64>,
    orders: BTreeSet<OrderId>,
}

impl StopsOpen {
    /// Reads the state at the open of its period.
    pub fn read(state: &MaterialCircuitState) -> Self {
        Self {
            period: state.period,
            prices: money_by_holder::prices(state),
            capacities: capacities(state, state.period),
            plans: plans(state),
            orders: state.orders.iter().map(|row| row.order_id).collect(),
        }
    }
}

/// What one close hands the next.
#[derive(Default)]
pub struct StopsCarried {
    /// The hours the bound on hiring cut for the period that opened, by workplace and the engine's limit.
    cuts: BTreeMap<SiteId, [u128; 5]>,
    /// The processes that had unsent orders and a plan no higher at the close before, with the batches the close
    /// committed for the period that opened.
    held: BTreeMap<ProcessId, u64>,
}

/// The hours the bound on hiring cut at this close, by workplace and the engine's limit.
fn hiring_cuts(stepped: &BenchPeriod) -> BTreeMap<SiteId, [u128; 5]> {
    let mut cuts: BTreeMap<SiteId, [u128; 5]> = BTreeMap::new();
    for adjustment in &stepped.adjustments {
        if let AdjustmentReceipt::HiringBound(row) = adjustment {
            cuts.entry(row.site_id).or_default()[limit_index(row.limit)] +=
                u128::from(row.asked_hours.saturating_sub(row.bound_hours));
        }
    }
    cuts
}

/// The limit that cut the most hours at a workplace; none where nothing was cut.
fn worst_limit(cuts: &BTreeMap<SiteId, [u128; 5]>, site: SiteId) -> usize {
    let Some(hours) = cuts.get(&site) else {
        return 0;
    };
    (1..LIMITS.len())
        .filter(|at| hours[*at] > 0)
        .max_by_key(|at| hours[*at])
        .unwrap_or(0)
}

fn maker_stocks(facts: &HolderFacts, stepped: &BenchPeriod) -> Stocks {
    let mut stocks = Stocks::new();
    for row in &stepped.receipts.production_plans {
        let Some((site, good, unit, _)) = facts.output(row.process_id) else {
            continue;
        };
        if facts.seller(site) == MAKERS && facts.is_good(good, unit) {
            stocks.insert(
                (site, good, unit),
                (row.closing_output_stock, row.unshipped_quantity),
            );
        }
    }
    stocks
}

/// One product's makers by what they hold: both stock and unsent orders, stock only, unsent orders only.
#[derive(Default)]
struct Backlog {
    makers: [u64; 3],
    stock: [Valued; 3],
    unsent: [Valued; 3],
    neither: u64,
    /// Units of stock above the maker's own unsent orders, and of unsent orders above the maker's own stock.
    spare: u128,
    short: u128,
    /// The unsent orders by whose they are, and the orders placed in the period among them.
    sources: BTreeMap<String, Valued>,
    placed: Valued,
}

fn backlogs(facts: &HolderFacts, open: &StopsOpen, stocks: &Stocks) -> BTreeMap<String, Backlog> {
    let mut sums: BTreeMap<String, Backlog> = BTreeMap::new();
    for (key, (stock, unsent)) in stocks {
        let price = open.prices.get(key).copied();
        for label in [facts.label(key.1, key.2), EVERY.to_owned()] {
            let sum = sums.entry(label).or_default();
            let class = match (*stock > 0, *unsent > 0) {
                (true, true) => 0,
                (true, false) => 1,
                (false, true) => 2,
                (false, false) => {
                    sum.neither += 1;
                    continue;
                }
            };
            sum.makers[class] += 1;
            sum.stock[class].add(*stock, price);
            sum.unsent[class].add(*unsent, price);
            sum.spare += u128::from(stock.saturating_sub(*unsent));
            sum.short += u128::from(unsent.saturating_sub(*stock));
        }
    }
    sums
}

/// Adds unsent units of one maker's product to its product's sources, where the seller is one of the makers.
fn add_source(
    context: (&HolderFacts, &StopsOpen, &Stocks),
    sums: &mut BTreeMap<String, Backlog>,
    key: Product,
    source: &str,
    quantity: u64,
) -> bool {
    let (facts, open, stocks) = context;
    if quantity == 0 || !stocks.contains_key(&key) {
        return false;
    }
    let price = open.prices.get(&key).copied();
    for label in [facts.label(key.1, key.2), EVERY.to_owned()] {
        sums.entry(label)
            .or_default()
            .sources
            .entry(source.to_owned())
            .or_default()
            .add(quantity, price);
    }
    true
}

/// Whose the unsent orders are: the terms the plan rule sums, each read where the engine leaves it.
fn sources(
    context: (&HolderFacts, &StopsOpen, &Stocks),
    stepped: &BenchPeriod,
    state: &MaterialCircuitState,
    sums: &mut BTreeMap<String, Backlog>,
) {
    let (facts, open, _) = context;
    for row in &state.orders {
        let key = (row.supplier_site_id, row.good_id, row.unit_id);
        let quantity = row.ordered.saturating_sub(row.shipped);
        let source = if facts.is_equipment(row.good_id, row.unit_id) {
            "equipment orders".to_owned()
        } else {
            format!("orders of {}", HOLDERS[facts.seller(row.buyer_site_id)])
        };
        if add_source(context, sums, key, &source, quantity) && !open.orders.contains(&row.order_id)
        {
            let price = open.prices.get(&key).copied();
            for label in [facts.label(key.1, key.2), EVERY.to_owned()] {
                sums.entry(label).or_default().placed.add(quantity, price);
            }
        }
    }
    for row in &stepped.receipts.household_demand {
        let key = (row.retailer_site_id, row.good_id, row.unit_id);
        add_source(
            context,
            sums,
            key,
            "households' demand that expired at the maker",
            row.expired_quantity,
        );
    }
    for row in &state.final_demand_orders {
        let key = (row.retailer_site_id, row.good_id, row.unit_id);
        add_source(
            context,
            sums,
            key,
            "households' orders at the maker not handed over",
            row.ordered.saturating_sub(row.fulfilled),
        );
    }
    for row in &stepped.market_clearings {
        let source = match row.moment {
            MarketMoment::Restocking => {
                "businesses that could pay the posted price at restocking and were priced out"
            }
            MarketMoment::HouseholdGoods => {
                "households that could pay the posted price and were priced out"
            }
            MarketMoment::Utility | MarketMoment::LocalService => continue,
        };
        let key = (row.site_id, row.good_id, row.unit_id);
        add_source(
            context,
            sums,
            key,
            source,
            row.demand_at_quote.saturating_sub(row.sold_quantity),
        );
    }
    for adjustment in &stepped.adjustments {
        if let AdjustmentReceipt::GoodsOffer(row) = adjustment {
            let key = (row.site_id, row.good_id, row.unit_id);
            add_source(
                context,
                sums,
                key,
                "the gain a stepped-down price plans for",
                row.planned_gain,
            );
        }
    }
}

fn sum_of(values: &[Valued; 3]) -> Valued {
    let mut sum = Valued::default();
    for value in values {
        sum.units += value.units;
        sum.value += value.value;
    }
    sum
}

/// Whether the unsent orders above the makers' own stock fit in the other makers' stock above their own unsent
/// orders, in units of the product and without regard to which maker a buyer has a way to.
fn verdict(sum: &Backlog) -> String {
    if sum.short == 0 {
        "no unsent order is above its own maker's stock".to_owned()
    } else if sum.short <= sum.spare {
        format!(
            "YES in units: {} units are unsent above their own makers' stock and {} units of stock are above their own makers' unsent orders",
            sum.short, sum.spare
        )
    } else {
        format!(
            "NO: {} units are unsent above their own makers' stock and only {} units of stock are above their own makers' unsent orders",
            sum.short, sum.spare
        )
    }
}

/// The table 1: the counties' goods makers' stock beside their unsent orders, by product.
fn backlog_lines(period: u64, sums: &BTreeMap<String, Backlog>) -> Vec<String> {
    let mut lines = Vec::new();
    for (label, sum) in sums {
        let stock = sum_of(&sum.stock);
        let unsent = sum_of(&sum.unsent);
        lines.push(format!(
            "{TAG} {period} 1 {label}: stock {}; asked and not sent {}; makers with both ({}): stock {} unsent {}; makers with stock and no unsent order ({}): stock {}; makers with unsent orders and no stock ({}): unsent {}; makers with neither {}",
            stock.text(),
            unsent.text(),
            sum.makers[0],
            sum.stock[0].text(),
            sum.unsent[0].text(),
            sum.makers[1],
            sum.stock[1].text(),
            sum.makers[2],
            sum.unsent[2].text(),
            sum.neither,
        ));
        lines.push(format!(
            "{TAG} {period} 1-FILL {label}: could other makers' stock of the product fill the unsent orders? {}",
            verdict(sum)
        ));
        let mut text = format!("{TAG} {period} 1-WHOSE {label}:");
        let mut named = 0_u128;
        for (source, value) in &sum.sources {
            named += value.units;
            let _ = write!(text, " {source} {};", value.text());
        }
        let _ = write!(
            text,
            " the receipts' unsent units less the units named here {}; of the orders, placed in the period {}",
            i128::try_from(unsent.units).unwrap_or(i128::MAX)
                - i128::try_from(named).unwrap_or(i128::MAX),
            sum.placed.text()
        );
        lines.push(text);
    }
    lines
}

/// The plan rule's terms of the processes of one class, summed.
#[derive(Clone, Copy, Default)]
struct PlanSum {
    processes: u64,
    sent: Valued,
    unsent: Valued,
    stock: Valued,
    buffer: Valued,
    /// Batches: the plan the policy stood at at the open, the rule's plan, the plan after the close, what the
    /// close committed for the next period and what the equipment runs in it.
    opened: u128,
    ruled: u128,
    closed: u128,
    committed: u128,
    equipment: u128,
    /// Processes that made fewer batches in the period than the period's commitment.
    made_fewer: u64,
}

/// The classes of a held plan by the rule's own terms, and of what the close committed beside the plan.
const RULE: [&str; 3] = [
    "the stock above the buffer holds the plan down (sent plus unsent alone would plan more than the open's plan)",
    "sent plus unsent plans no more than the open's plan, whatever the stock",
    "neither (the rule's plan is above the open's and the plan after the close is not)",
];
const STAFFED: [&str; 3] = [
    "the hours staffed for the next period are below the hours the bound allowed (labour)",
    "the hours staffed are all the bound allowed (inputs, by elimination)",
    "the workplace has no bound row",
];
const AFTER: usize = 3 + LIMITS.len() * STAFFED.len();

fn after_name(class: usize) -> String {
    match class {
        0 => "committed in full".to_owned(),
        1 => "committed what the equipment runs, below the plan".to_owned(),
        2 => "committed above the plan".to_owned(),
        _ => format!(
            "committed below the plan and the equipment; the bound on hiring at the workplace cut most by: {}; {}",
            LIMITS[(class - 3) / STAFFED.len()],
            STAFFED[(class - 3) % STAFFED.len()]
        ),
    }
}

/// The hours the bound on hiring allowed each workplace at this close, and the hours staffed there for the
/// period that opens.
fn staffing(
    stepped: &BenchPeriod,
    state: &MaterialCircuitState,
    next: u64,
) -> (BTreeMap<SiteId, u128>, BTreeMap<SiteId, u128>) {
    let mut allowed: BTreeMap<SiteId, u128> = BTreeMap::new();
    for adjustment in &stepped.adjustments {
        if let AdjustmentReceipt::HiringBound(row) = adjustment {
            *allowed.entry(row.site_id).or_default() += u128::from(row.bound_hours);
        }
    }
    let mut staffed: BTreeMap<SiteId, u128> = BTreeMap::new();
    for row in state.labor.iter().filter(|row| row.period == next) {
        *staffed.entry(row.site_id).or_default() += u128::from(row.available);
    }
    (allowed, staffed)
}

/// One goods process of the makers at a close.
struct Planned {
    rule: Option<usize>,
    after: usize,
    has_unsent: bool,
    sum: PlanSum,
}

fn batches_for(units: u64, per_batch: u64) -> u64 {
    units.div_ceil(per_batch.max(1))
}

fn planned_rows(
    facts: &HolderFacts,
    open: &StopsOpen,
    stepped: &BenchPeriod,
    state: &MaterialCircuitState,
    cuts: &BTreeMap<SiteId, [u128; 5]>,
) -> BTreeMap<ProcessId, Planned> {
    let closed = plans(state);
    let equipment = capacities(state, open.period + 1);
    let committed: BTreeMap<ProcessId, u64> = state
        .production_commitments
        .iter()
        .filter(|row| row.period == open.period + 1)
        .map(|row| (row.process_id, row.planned_batches))
        .collect();
    let ran: BTreeMap<ProcessId, (u64, u64)> = stepped
        .receipts
        .production
        .iter()
        .map(|row| (row.process_id, (row.planned_batches, row.produced_batches)))
        .collect();
    let (allowed, staffed) = staffing(stepped, state, open.period + 1);
    let mut rows = BTreeMap::new();
    for row in &stepped.receipts.production_plans {
        let Some((site, good, unit, per_batch)) = facts.output(row.process_id) else {
            continue;
        };
        if facts.seller(site) != MAKERS || !facts.is_good(good, unit) {
            continue;
        }
        let price = open.prices.get(&(site, good, unit)).copied();
        let opened = open.plans.get(&row.process_id).copied().unwrap_or(0);
        let after_close = closed.get(&row.process_id).copied().unwrap_or(0);
        let commitment = committed.get(&row.process_id).copied().unwrap_or(0);
        let runs = equipment.get(&row.process_id).copied();
        let mut sum = PlanSum {
            processes: 1,
            opened: u128::from(opened),
            ruled: u128::from(row.planned_batches),
            closed: u128::from(after_close),
            committed: u128::from(commitment),
            equipment: u128::from(runs.unwrap_or(0)),
            ..PlanSum::default()
        };
        sum.sent.add(row.dispatched_quantity, price);
        sum.unsent.add(row.unshipped_quantity, price);
        sum.stock.add(row.closing_output_stock, price);
        sum.buffer.add(row.output_buffer, price);
        sum.made_fewer = u64::from(
            ran.get(&row.process_id)
                .is_some_and(|(planned, produced)| produced < planned),
        );
        let asked = batches_for(
            row.dispatched_quantity
                .saturating_add(row.unshipped_quantity),
            per_batch,
        );
        let rule = (row.unshipped_quantity > 0 && after_close <= opened).then_some({
            if asked <= opened {
                1
            } else if row.closing_output_stock > row.output_buffer {
                0
            } else {
                2
            }
        });
        let after = if commitment == after_close {
            0
        } else if commitment > after_close {
            2
        } else if runs == Some(commitment) {
            1
        } else {
            let staff = allowed.get(&site).map_or(2, |hours| {
                usize::from(staffed.get(&site).copied().unwrap_or(0) >= *hours)
            });
            3 + worst_limit(cuts, site) * STAFFED.len() + staff
        };
        rows.insert(
            row.process_id,
            Planned {
                rule,
                after,
                has_unsent: row.unshipped_quantity > 0,
                sum,
            },
        );
    }
    rows
}

fn add_plan(sum: &mut PlanSum, row: &PlanSum) {
    sum.processes += row.processes;
    for (to, from) in [
        (&mut sum.sent, row.sent),
        (&mut sum.unsent, row.unsent),
        (&mut sum.stock, row.stock),
        (&mut sum.buffer, row.buffer),
    ] {
        to.units += from.units;
        to.value += from.value;
    }
    sum.opened += row.opened;
    sum.ruled += row.ruled;
    sum.closed += row.closed;
    sum.committed += row.committed;
    sum.equipment += row.equipment;
    sum.made_fewer += row.made_fewer;
}

fn plan_text(sum: &PlanSum) -> String {
    format!(
        "{} processes; sent {}; unsent {}; stock {}; buffer {}; batches: the open's plan {}, the rule's plan {}, the plan after the close {}, committed for the next period {}, the next period's equipment runs {}; made fewer than committed in the period {}",
        sum.processes,
        sum.sent.text(),
        sum.unsent.text(),
        sum.stock.text(),
        sum.buffer.text(),
        sum.opened,
        sum.ruled,
        sum.closed,
        sum.committed,
        sum.equipment,
        sum.made_fewer,
    )
}

/// The table 2: the plans of the makers' goods processes beside what the plan rule reads.
fn plan_lines(period: u64, rows: &BTreeMap<ProcessId, Planned>) -> Vec<String> {
    let mut every = PlanSum::default();
    let mut with_unsent = PlanSum::default();
    let mut moved = [0_u64; 3];
    let mut ruled = [PlanSum::default(); RULE.len()];
    let mut after_held = [PlanSum::default(); AFTER];
    let mut after_every = [PlanSum::default(); AFTER];
    for row in rows.values() {
        add_plan(&mut every, &row.sum);
        add_plan(&mut after_every[row.after], &row.sum);
        if row.has_unsent {
            add_plan(&mut with_unsent, &row.sum);
            moved[usize::from(row.sum.closed >= row.sum.opened)
                + usize::from(row.sum.closed > row.sum.opened)] += 1;
        }
        if let Some(rule) = row.rule {
            add_plan(&mut ruled[rule], &row.sum);
            add_plan(&mut after_held[row.after], &row.sum);
        }
    }
    let mut lines = vec![
        format!("{TAG} {period} 2 EVERY PROCESS: {}", plan_text(&every)),
        format!(
            "{TAG} {period} 2 WITH UNSENT ORDERS: {}; the plan after the close beside the open's: {} lower, {} equal, {} higher",
            plan_text(&with_unsent),
            moved[0],
            moved[1],
            moved[2]
        ),
    ];
    for (name, sum) in RULE.iter().zip(&ruled) {
        lines.push(format!(
            "{TAG} {period} 2 HELD (unsent orders, plan no higher; this reader's classes) {name}: {}",
            plan_text(sum)
        ));
    }
    for (tag, sums) in [("HELD-AFTER", &after_held), ("EVERY-AFTER", &after_every)] {
        for (class, sum) in sums.iter().enumerate() {
            if sum.processes > 0 {
                lines.push(format!(
                    "{TAG} {period} 2 {tag} {}: {}",
                    after_name(class),
                    plan_text(sum)
                ));
            }
        }
    }
    lines
}

/// What the processes held at the close before made in the period, beside what that close committed.
fn held_line(period: u64, carried: &StopsCarried, stepped: &BenchPeriod) -> String {
    let mut committed = 0_u128;
    let mut made = 0_u128;
    let mut fewer = 0_u64;
    let mut seen = 0_u64;
    for row in &stepped.receipts.production {
        if let Some(commitment) = carried.held.get(&row.process_id) {
            seen += 1;
            committed += u128::from(*commitment);
            made += u128::from(row.produced_batches);
            fewer += u64::from(row.produced_batches < *commitment);
        }
    }
    format!(
        "{TAG} {period} 2 HELD AT THE CLOSE BEFORE: {} processes, {seen} with a production receipt in this period; committed {committed} batches and made {made}; {fewer} made fewer than committed",
        carried.held.len()
    )
}

/// The workplaces of one side of the money's cut on hiring.
#[derive(Default)]
struct Side {
    workplaces: u64,
    cash: i128,
    payroll: i128,
    stock: Valued,
    unsent: Valued,
    with_stock: u64,
    with_unsent: u64,
    hours: u128,
}

/// The table 3: the makers whose hiring the money cut at this close beside the other makers.
fn cash_lines(
    facts: &HolderFacts,
    open: &StopsOpen,
    state: &MaterialCircuitState,
    stocks: &Stocks,
    cuts: &BTreeMap<SiteId, [u128; 5]>,
) -> Vec<String> {
    let book = economy_health::economy(state).book.snapshot();
    let cash: BTreeMap<AccountId, i128> = book
        .accounts
        .iter()
        .map(|account| (account.id, account.cash.micro_units()))
        .collect();
    let mut payroll: BTreeMap<AccountId, i128> = BTreeMap::new();
    for shift in &book.shifts {
        *payroll.entry(shift.employer).or_default() += shift
            .reserved_amount()
            .expect("a valid payroll reserve")
            .micro_units();
    }
    let mut held: BTreeMap<SiteId, (Valued, Valued)> = BTreeMap::new();
    for (key, (stock, unsent)) in stocks {
        let price = open.prices.get(key).copied();
        let entry = held.entry(key.0).or_default();
        entry.0.add(*stock, price);
        entry.1.add(*unsent, price);
    }
    let mut sides = [Side::default(), Side::default()];
    for site in facts.sites_of(MAKERS) {
        let hours = cuts.get(&site).map_or(0, |row| row[3]);
        let side = &mut sides[usize::from(hours == 0)];
        let account = AccountId::Site(site);
        side.workplaces += 1;
        side.hours += hours;
        side.cash += cash.get(&account).copied().unwrap_or(0);
        side.payroll += payroll.get(&account).copied().unwrap_or(0);
        if let Some((stock, unsent)) = held.get(&site) {
            side.stock.units += stock.units;
            side.stock.value += stock.value;
            side.unsent.units += unsent.units;
            side.unsent.value += unsent.value;
            side.with_stock += u64::from(stock.units > 0);
            side.with_unsent += u64::from(unsent.units > 0);
        }
    }
    ["workplaces whose hiring the money cut", "the other workplaces"]
        .iter()
        .zip(&sides)
        .map(|(name, side)| {
            format!(
                "{TAG} {} 3 the counties' goods makers, {name}: {} workplaces; cash at the close {}; payroll reserved for them at the close {}; stock {} at {} of them; asked and not sent {} at {} of them; hours the money cut {}",
                open.period,
                side.workplaces,
                money_circuit::bn(side.cash),
                money_circuit::bn(side.payroll),
                side.stock.text(),
                side.with_stock,
                side.unsent.text(),
                side.with_unsent,
                side.hours,
            )
        })
        .collect()
}

/// The classes of a short service market by what held its provider's offer; this reader's own.
const SHORT: usize = LIMITS.len() + 3;

fn short_name(class: usize) -> String {
    match class {
        0 => "the provider's own plan, below its equipment".to_owned(),
        1 => "the provider's equipment".to_owned(),
        2 => "other".to_owned(),
        _ => format!(
            "the commitment the close before made, below the plan and the equipment (inputs or labour at that close); its bound on hiring cut most by: {}",
            LIMITS[class - 3]
        ),
    }
}

/// One kind of provider's product in a period.
#[derive(Clone, Default)]
struct ServiceSum {
    providers: u64,
    /// Asked and admitted by households and by the others, at the posted price.
    asked: [Valued; 2],
    admitted: [Valued; 2],
    /// Admitted to a business at another provider than its own.
    moved: Valued,
    /// What the equipment runs, the plan at the open, the period's commitment and what was made.
    equipment: Valued,
    plan: Valued,
    commitment: Valued,
    made: Valued,
    /// Refused where no short market was written: the buyers could not pay for it at the posted price.
    unpaid_plain: Valued,
    /// The short markets: what was asked of them, what the buyers could pay for at the posted price, the
    /// offer, what was sold, and the sale at the posted price and at the price the market set.
    short_markets: u64,
    short_asked: Valued,
    short_payable: Valued,
    short_offer: Valued,
    short_sold: Valued,
    paid: i128,
    /// What the buyers could pay for at the posted price and did not get, by what held the offer.
    refused: [Valued; SHORT],
    /// The offer below the period's commitment.
    below_commitment: Valued,
}

/// What one provider's product was asked and admitted.
#[derive(Clone, Copy, Default)]
struct Taken {
    asked: [u64; 2],
    admitted: [u64; 2],
    moved: u64,
}

fn performance(stepped: &BenchPeriod) -> BTreeMap<Product, Taken> {
    let mut sums: BTreeMap<Product, Taken> = BTreeMap::new();
    for row in &stepped.receipts.service_performance {
        let sum = sums
            .entry((row.provider_site_id, row.good_id, row.unit_id))
            .or_default();
        let at = usize::from(!matches!(row.buyer, AccountId::Household(_)));
        sum.asked[at] += row.requested_quantity;
        sum.admitted[at] += row.admitted_quantity;
        let own = babylon_material_circuit::recurring_service_order_id(
            row.period,
            row.buyer,
            row.provider_site_id,
            row.good_id,
            row.unit_id,
        );
        if at == 1 && row.order_id != own {
            sum.moved += row.admitted_quantity;
        }
    }
    sums
}

/// The class of a short market by what held its provider's offer.
fn short_class(
    open: &StopsOpen,
    carried: &StopsCarried,
    process: ProcessId,
    site: SiteId,
    commitment: u64,
) -> usize {
    let plan = open.plans.get(&process).copied().unwrap_or(0);
    let runs = open.capacities.get(&process).copied().unwrap_or(u64::MAX);
    if commitment < plan.min(runs) {
        3 + worst_limit(&carried.cuts, site)
    } else if commitment == runs {
        1
    } else if commitment == plan {
        0
    } else {
        2
    }
}

fn add_short(
    sum: &mut ServiceSum,
    market: &MarketClearingReceipt,
    asked: u64,
    class: usize,
    committed_units: u64,
) {
    let price = Some(market.quote_price.micro_units());
    sum.short_markets += 1;
    sum.short_asked.add(asked, price);
    sum.short_payable.add(market.demand_at_quote, price);
    sum.short_offer.add(market.supply, price);
    sum.short_sold.add(market.sold_quantity, price);
    sum.paid += i128::from(market.sold_quantity) * market.clearing_price.micro_units();
    sum.refused[class].add(
        market.demand_at_quote.saturating_sub(market.sold_quantity),
        price,
    );
    sum.below_commitment
        .add(committed_units.saturating_sub(market.supply), price);
}

fn service_sums(
    facts: &HolderFacts,
    open: &StopsOpen,
    carried: &StopsCarried,
    stepped: &BenchPeriod,
) -> BTreeMap<(usize, String), ServiceSum> {
    let asked = performance(stepped);
    let markets: BTreeMap<Product, &MarketClearingReceipt> = stepped
        .market_clearings
        .iter()
        .filter(|row| {
            matches!(
                row.moment,
                MarketMoment::Utility | MarketMoment::LocalService
            )
        })
        .map(|row| ((row.site_id, row.good_id, row.unit_id), row))
        .collect();
    let mut sums: BTreeMap<(usize, String), ServiceSum> = BTreeMap::new();
    for row in &stepped.receipts.production {
        let Some((site, good, unit, per_batch)) = facts.output(row.process_id) else {
            continue;
        };
        if facts.is_good(good, unit) {
            continue;
        }
        let key = (site, good, unit);
        let price = open.prices.get(&key).copied();
        let sum = sums
            .entry((facts.seller(site), facts.label(good, unit)))
            .or_default();
        let units = |batches: u64| batches.saturating_mul(per_batch);
        sum.providers += 1;
        sum.equipment.add(
            units(open.capacities.get(&row.process_id).copied().unwrap_or(0)),
            price,
        );
        sum.plan.add(
            units(open.plans.get(&row.process_id).copied().unwrap_or(0)),
            price,
        );
        sum.commitment.add(units(row.planned_batches), price);
        sum.made.add(units(row.produced_batches), price);
        let got = asked.get(&key).copied().unwrap_or_default();
        for at in 0..2 {
            sum.asked[at].add(got.asked[at], price);
            sum.admitted[at].add(got.admitted[at], price);
        }
        sum.moved.add(got.moved, price);
        let all = got.asked[0] + got.asked[1];
        if let Some(market) = markets.get(&key) {
            let class = short_class(open, carried, row.process_id, site, row.planned_batches);
            add_short(sum, market, all, class, units(row.planned_batches));
        } else {
            sum.unpaid_plain
                .add(all.saturating_sub(got.admitted[0] + got.admitted[1]), price);
        }
    }
    sums
}

/// The table 4: what each kind of service provider was asked and did not admit, by cause.
fn service_lines(period: u64, sums: &BTreeMap<(usize, String), ServiceSum>) -> Vec<String> {
    let mut lines = Vec::new();
    for ((holder, label), sum) in sums {
        let name = HOLDERS[*holder];
        lines.push(format!(
            "{TAG} {period} 4 {name} {label}: {} providers; equipment runs {}; plan at the open {}; committed {}; made {}; households asked {} and were admitted {}; others asked {} and were admitted {} (of it at another provider than their own {})",
            sum.providers,
            sum.equipment.text(),
            sum.plan.text(),
            sum.commitment.text(),
            sum.made.text(),
            sum.asked[0].text(),
            sum.admitted[0].text(),
            sum.asked[1].text(),
            sum.admitted[1].text(),
            sum.moved.text(),
        ));
        let mut text = format!(
            "{TAG} {period} 4-REFUSED {name} {label}: where no market was short, asked and not paid for at the posted price (the buyer's money) {}; {} short markets: asked {}, the buyers could pay for {} at the posted price (the rest of the asking is the buyer's money), offered {}, sold {} at the posted price and paid {} at the market's price, the offer below the commitment {}; could pay and not served, by what held the offer (this reader's classes):",
            sum.unpaid_plain.text(),
            sum.short_markets,
            sum.short_asked.text(),
            sum.short_payable.text(),
            sum.short_offer.text(),
            sum.short_sold.text(),
            money_circuit::bn(sum.paid),
            sum.below_commitment.text(),
        );
        for (class, value) in sum.refused.iter().enumerate() {
            if value.units > 0 {
                let _ = write!(text, " {}: {};", short_name(class), value.text());
            }
        }
        lines.push(text);
    }
    lines
}

/// The short markets of one region's sellers of one product at one moment.
#[derive(Default)]
struct Charged {
    markets: u64,
    offered: u128,
    payable: u128,
    sold: u128,
    posted: i128,
    paid: i128,
    bidders: u64,
    served: u64,
}

/// The table 4's second part: what the short markets sold, at the posted price and at the price they set.
fn price_lines(facts: &HolderFacts, stepped: &BenchPeriod) -> Vec<String> {
    let mut sums: BTreeMap<(usize, u8, String), Charged> = BTreeMap::new();
    for row in &stepped.market_clearings {
        let region = money_by_holder::region(facts.seller(row.site_id));
        let sum = sums
            .entry((
                region,
                row.moment as u8,
                facts.label(row.good_id, row.unit_id),
            ))
            .or_default();
        sum.markets += 1;
        sum.offered += u128::from(row.supply);
        sum.payable += u128::from(row.demand_at_quote);
        sum.sold += u128::from(row.sold_quantity);
        sum.posted += i128::from(row.sold_quantity) * row.quote_price.micro_units();
        sum.paid += i128::from(row.sold_quantity) * row.clearing_price.micro_units();
        sum.bidders += u64::from(row.bidders);
        sum.served += u64::from(row.served_bidders);
    }
    let mut lines: Vec<String> = top_lines(facts, stepped);
    lines.extend(sums.iter().map(|((region, moment, label), sum)| {
            let moment = moment_name(*moment);
            format!(
                "{TAG} {} 4-PRICE sellers of {} at {moment}, {label}: {} short markets offered {} units, the buyers could pay for {} at the posted price, sold {}; the sale at the posted price {} and at the market's price {}; {} bidders, {} served",
                stepped.period,
                REGIONS[*region],
                sum.markets,
                sum.offered,
                sum.payable,
                sum.sold,
                money_circuit::bn(sum.posted),
                money_circuit::bn(sum.paid),
                sum.bidders,
                sum.served,
            )
    }));
    lines
}

fn moment_name(moment: u8) -> &'static str {
    match moment {
        1 => "households' goods",
        2 => "utilities",
        3 => "local services",
        _ => "restocking",
    }
}

/// For each region and moment, the short market whose price stands highest over its posted price: the ratio in
/// parts in a million, and how short it was.
fn top_lines(facts: &HolderFacts, stepped: &BenchPeriod) -> Vec<String> {
    let mut tops: BTreeMap<(usize, u8), (i128, String)> = BTreeMap::new();
    for row in &stepped.market_clearings {
        if row.supply == 0 || row.quote_price.micro_units() <= 0 {
            continue;
        }
        let ratio = row.clearing_price.micro_units() * 1_000_000 / row.quote_price.micro_units();
        let region = money_by_holder::region(facts.seller(row.site_id));
        let top = tops.entry((region, row.moment as u8)).or_default();
        if ratio > top.0 {
            *top = (
                ratio,
                format!(
                    "{}: offered {} units, the buyers could pay for {} at the posted price ({} parts in a million of it on offer); {} bidders, {} served",
                    facts.label(row.good_id, row.unit_id),
                    row.supply,
                    row.demand_at_quote,
                    u128::from(row.supply) * 1_000_000 / u128::from(row.demand_at_quote.max(1)),
                    row.bidders,
                    row.served_bidders,
                ),
            );
        }
    }
    tops.iter()
        .map(|((region, moment), (ratio, text))| {
            format!(
                "{TAG} {} 4-TOP sellers of {} at {}: the highest price over the posted one is {} parts in a million of it, at {text}",
                stepped.period,
                REGIONS[*region],
                moment_name(*moment),
                ratio,
            )
        })
        .collect()
}

/// The four tables of the close just stepped.
pub fn close(
    facts: &HolderFacts,
    open: &StopsOpen,
    stepped: &BenchPeriod,
    state: &MaterialCircuitState,
    carried: &mut StopsCarried,
) -> Vec<String> {
    let period = open.period;
    let stocks = maker_stocks(facts, stepped);
    let cuts = hiring_cuts(stepped);
    let mut sums = backlogs(facts, open, &stocks);
    sources((facts, open, &stocks), stepped, state, &mut sums);
    let mut lines = backlog_lines(period, &sums);
    let rows = planned_rows(facts, open, stepped, state, &cuts);
    lines.push(held_line(period, carried, stepped));
    lines.extend(plan_lines(period, &rows));
    lines.extend(cash_lines(facts, open, state, &stocks, &cuts));
    lines.extend(service_lines(
        period,
        &service_sums(facts, open, carried, stepped),
    ));
    lines.extend(price_lines(facts, stepped));
    carried.held = rows
        .iter()
        .filter(|(_, row)| row.rule.is_some())
        .map(|(process, row)| {
            (
                *process,
                u64::try_from(row.sum.committed).unwrap_or(u64::MAX),
            )
        })
        .collect();
    carried.cuts = cuts;
    lines
}
