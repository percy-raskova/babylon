//! The capacity account and the service chain of the first periods (PER-370), read after each close and never
//! asserted. Capacity is the engine's own row, in batches a period: a process's installed cohorts give
//! `min(units x batches a unit a period, remaining service batches)` (`capacity::process_available`), production
//! takes its batches off the remaining service of the cohorts (`valuation/equipment.rs::wear`), and a cohort is
//! taken out when its service is spent. The equipment decision is `equipment/investment.rs::decision`. The service
//! markets are `services/admission.rs::admit_stage`. Whole numbers: units and batches as counted, money as `i128`
//! micros printed in thousand millions of dollars, a division names its rounding, and ordered maps only.
use super::country_bench::BenchPeriod;
use super::economy_health;
use super::first_periods::Facts;
use super::money_circuit;
use babylon_material_circuit::{
    AccountId, CommodityKind, EquipmentCohortId, GoodId, MarketMoment, MaterialCatalog,
    MaterialCircuitState, OrderId, ProcessId, SiteId, UnitId,
};
use std::collections::{BTreeMap, BTreeSet};

type Product = (SiteId, GoodId, UnitId);

/// The broad sectors of the account, in the order they are printed.
const SECTORS: [&str; 6] = [
    "goods makers",
    "capital goods makers",
    "utilities",
    "business services",
    "other services",
    "merchants",
];
/// The sectors whose markets are read.
const CHAIN: [usize; 2] = [2, 3];
/// Who buys of a service provider, in the order printed.
const BUYERS: [&str; 5] = [
    "goods makers",
    "capital goods makers",
    "service providers",
    "merchants and other workplaces",
    "households and other accounts",
];

/// What the equipment rule holds for one process.
#[derive(Clone, Copy)]
struct Instrument {
    /// Batches a period one unit runs, and the service batches of one unit's life.
    per_period: u64,
    life: u64,
    /// The policy's replacement target and the most units it installs; `None` with no investment policy.
    policy: Option<(u64, u64)>,
}

/// What is read of the catalog once.
pub struct ChainFacts {
    sector: BTreeMap<ProcessId, usize>,
    site_sector: BTreeMap<SiteId, usize>,
    instrument: BTreeMap<ProcessId, Instrument>,
    /// A service product's process.
    service: BTreeMap<Product, ProcessId>,
    /// The cash floor of a workplace's service input at a provider.
    floors: BTreeMap<(SiteId, Product), i128>,
}

impl ChainFacts {
    /// Reads the catalog: the counties' processes by sector and their equipment.
    pub fn read(facts: &Facts, catalog: &MaterialCatalog) -> Self {
        let kinds: BTreeMap<(GoodId, UnitId), CommodityKind> = catalog
            .commodities
            .iter()
            .map(|c| ((c.good_id, c.unit_id), c.kind))
            .collect();
        let merchants: BTreeSet<SiteId> = catalog.merchants.iter().map(|m| m.site_id).collect();
        let mut sector = BTreeMap::new();
        let mut site_sector = BTreeMap::new();
        let mut service = BTreeMap::new();
        for site in &merchants {
            if facts.trade(*site).is_some() {
                site_sector.insert(*site, 5);
            }
        }
        for output in &catalog.process_outputs {
            let Some(trade) = facts.trade(output.site_id) else {
                continue;
            };
            let storable = matches!(
                kinds.get(&(output.good_id, output.unit_id)),
                Some(CommodityKind::Storable { .. })
            );
            let index = if merchants.contains(&output.site_id) {
                5
            } else {
                match (storable, trade) {
                    (true, "CapitalGoods") => 1,
                    (true, _) => 0,
                    (false, "EnergyUtilities") => 2,
                    (false, "BusinessServices") => 3,
                    (false, _) => 4,
                }
            };
            sector.insert(output.process_id, index);
            site_sector.insert(output.site_id, index);
            if !storable {
                service.insert(
                    (output.site_id, output.good_id, output.unit_id),
                    output.process_id,
                );
            }
        }
        let mut instrument = BTreeMap::new();
        if let Some(content) = catalog.equipment_content() {
            let definitions: BTreeMap<_, _> =
                content.definitions.iter().map(|d| (d.id, d)).collect();
            let policies: BTreeMap<_, _> = content
                .investment_policies
                .iter()
                .map(|p| {
                    (
                        p.process_id,
                        (p.replacement_target_units, p.maximum_installed_units),
                    )
                })
                .collect();
            for binding in &content.bindings {
                if let Some(definition) = definitions.get(&binding.definition_id) {
                    instrument.insert(
                        binding.process_id,
                        Instrument {
                            per_period: definition.batches_per_unit_per_period,
                            life: definition.service_batches_per_unit,
                            policy: policies.get(&binding.process_id).copied(),
                        },
                    );
                }
            }
        }
        let floors = catalog
            .service_inputs
            .iter()
            .map(|p| {
                (
                    (p.buyer_site_id, (p.provider_site_id, p.good_id, p.unit_id)),
                    p.cash_floor.micro_units(),
                )
            })
            .collect();
        Self {
            sector,
            site_sector,
            instrument,
            service,
            floors,
        }
    }
}

/// One installed cohort as the capacity row counts it.
#[derive(Clone, Copy)]
struct Cohort {
    process: ProcessId,
    units: u64,
    remaining: u64,
    usable_from: u64,
}

fn cohorts(state: &MaterialCircuitState) -> BTreeMap<EquipmentCohortId, Cohort> {
    state
        .capacity_reservations
        .equipment
        .cohorts
        .iter()
        .map(|c| {
            (
                c.id,
                Cohort {
                    process: c.process_id,
                    units: c.units,
                    remaining: c.remaining_service_batches,
                    usable_from: c.usable_from_period,
                },
            )
        })
        .collect()
}

fn capacities(state: &MaterialCircuitState) -> BTreeMap<ProcessId, u64> {
    state
        .capacities
        .iter()
        .filter(|row| row.period == state.period)
        .map(|row| (row.process_id, row.available_batches))
        .collect()
}

fn plans(state: &MaterialCircuitState) -> BTreeMap<ProcessId, u64> {
    economy_health::economy(state)
        .recurring
        .iter()
        .flat_map(|recurring| recurring.production.iter())
        .map(|plan| (plan.process_id, plan.planned_batches))
        .collect()
}

fn prices(state: &MaterialCircuitState) -> BTreeMap<Product, i128> {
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

/// What is read of the state at the open of a period, before the step.
pub struct ChainOpen {
    period: u64,
    capacities: BTreeMap<ProcessId, u64>,
    cohorts: BTreeMap<EquipmentCohortId, Cohort>,
    commitments: BTreeMap<ProcessId, u64>,
    prices: BTreeMap<Product, i128>,
    cash: BTreeMap<SiteId, i128>,
}

impl ChainOpen {
    /// Reads the state at the open of its period.
    pub fn read(state: &MaterialCircuitState) -> Self {
        Self {
            period: state.period,
            capacities: capacities(state),
            cohorts: cohorts(state),
            commitments: state
                .production_commitments
                .iter()
                .filter(|row| row.period == state.period)
                .map(|row| (row.process_id, row.planned_batches))
                .collect(),
            prices: prices(state),
            cash: economy_health::economy(state)
                .book
                .cash_accounts()
                .filter_map(|(account, cash)| match account {
                    AccountId::Site(site) => Some((*site, cash.micro_units())),
                    _ => None,
                })
                .collect(),
        }
    }
}

/// What is kept from one close to the next: each equipment order's sector and price.
#[derive(Default)]
pub struct ChainCarried {
    orders: BTreeMap<OrderId, (usize, i128)>,
}

/// The capacity of one sector over a period, in batches a period.
#[derive(Clone, Copy, Default)]
struct Capacity {
    processes: u64,
    open: u128,
    added: u128,
    close: u128,
    plan_next: u128,
    /// Processes whose capacity of the next period is under their plan for it, and by how many batches.
    under_plan: u64,
    under_batches: u128,
}

/// The equipment of one sector over a period: units as counted, worn units in thousandths, money in micros.
#[derive(Clone, Copy, Default)]
struct Equipment {
    worn_milli: u128,
    worn_cost: i128,
    retired_units: u128,
    decisions: u64,
    needing: u64,
    needed: u128,
    replacement: u128,
    expansion: u128,
    bought: u128,
    bought_value: i128,
    /// Decisions the rule's target left with no need, and those of them whose capacity is under the plan.
    no_need: u64,
    no_need_short: u64,
    no_need_short_units: u128,
    not_asked: u128,
    by_cash: u128,
    by_choice: u128,
    delivered: u128,
    delivered_value: i128,
    inbound: u128,
    started: u128,
    completed: u128,
    pending: u128,
}

fn thousandths(value: u128) -> String {
    format!("{}.{:03}", value / 1_000, value % 1_000)
}

/// The capacity of each sector: the rows at the open and at the close, and what the newly usable cohorts added.
fn capacity_sums(
    facts: &ChainFacts,
    open: &ChainOpen,
    after: &MaterialCircuitState,
) -> [Capacity; SECTORS.len()] {
    let mut sums = [Capacity::default(); SECTORS.len()];
    let close = capacities(after);
    let plan = plans(after);
    for (process, &index) in &facts.sector {
        let entry = &mut sums[index];
        let at_close = close.get(process).copied().unwrap_or(0);
        let planned = plan.get(process).copied().unwrap_or(0);
        entry.processes += 1;
        entry.open += u128::from(open.capacities.get(process).copied().unwrap_or(0));
        entry.close += u128::from(at_close);
        entry.plan_next += u128::from(planned);
        if at_close < planned {
            entry.under_plan += 1;
            entry.under_batches += u128::from(planned - at_close);
        }
    }
    for (id, cohort) in cohorts(after) {
        let new = open
            .cohorts
            .get(&id)
            .is_none_or(|before| before.usable_from > open.period);
        let (Some(&index), Some(instrument)) = (
            facts.sector.get(&cohort.process),
            facts.instrument.get(&cohort.process),
        ) else {
            continue;
        };
        if new && cohort.usable_from <= after.period {
            let nameplate = u128::from(cohort.units) * u128::from(instrument.per_period);
            sums[index].added += nameplate.min(u128::from(cohort.remaining));
        }
    }
    sums
}

/// The equipment rule's own target for a decision, and what it holds against it.
fn need(instrument: &Instrument, plan: u64, held: u64) -> u64 {
    let Some((replacement, most)) = instrument.policy else {
        return 0;
    };
    plan.div_ceil(instrument.per_period.max(1))
        .max(replacement)
        .min(most)
        .saturating_sub(held)
}

/// The equipment decisions of the period by sector, and the orders they made.
fn decision_sums(
    facts: &ChainFacts,
    stepped: &BenchPeriod,
    after: &MaterialCircuitState,
    carried: &mut ChainCarried,
    sums: &mut [Equipment; SECTORS.len()],
) {
    let close = capacities(after);
    let plan = plans(after);
    for row in &stepped.receipts.investment {
        let (Some(&index), Some(instrument)) = (
            facts.sector.get(&row.process_id),
            facts.instrument.get(&row.process_id),
        ) else {
            continue;
        };
        let entry = &mut sums[index];
        let held = row.installed_units
            + row.pending_units
            + row.on_hand_units
            + row.outstanding_inbound_units;
        let needed = need(instrument, row.captured_plan_batches, held);
        let asked = row.replacement_requested_units + row.expansion_requested_units;
        let price = row.unit_price.micro_units();
        entry.decisions += 1;
        entry.needed += u128::from(needed);
        entry.replacement += u128::from(row.replacement_requested_units);
        entry.expansion += u128::from(row.expansion_requested_units);
        entry.bought += u128::from(row.admitted_units);
        entry.bought_value += i128::from(row.admitted_units) * price;
        entry.inbound += u128::from(row.outstanding_inbound_units);
        if needed == 0 {
            entry.no_need += 1;
            let at_close = close.get(&row.process_id).copied().unwrap_or(0);
            let planned = plan.get(&row.process_id).copied().unwrap_or(0);
            if at_close < planned {
                entry.no_need_short += 1;
                entry.no_need_short_units +=
                    u128::from((planned - at_close).div_ceil(instrument.per_period.max(1)));
            }
        } else {
            entry.needing += 1;
        }
        entry.not_asked += u128::from(needed.saturating_sub(asked));
        let unbought = asked.saturating_sub(row.admitted_units);
        // What the free cash buys at the price, rounded down, is the rule's own cash term.
        let affordable = if price > 0 {
            row.free_cash.micro_units().max(0) / price
        } else {
            i128::MAX
        };
        if i128::from(asked) > affordable {
            entry.by_cash += u128::from(unbought);
        } else {
            entry.by_choice += u128::from(unbought);
        }
        if row.admitted_units > 0 {
            carried.orders.insert(
                babylon_material_circuit::equipment_purchase_order_id(row.period, row.process_id),
                (index, price),
            );
        }
    }
}

fn equipment_sums(
    facts: &ChainFacts,
    open: &ChainOpen,
    stepped: &BenchPeriod,
    after: &MaterialCircuitState,
    carried: &mut ChainCarried,
) -> [Equipment; SECTORS.len()] {
    let receipts = &stepped.receipts;
    let mut sums = [Equipment::default(); SECTORS.len()];
    for row in &receipts.equipment_wear {
        let (Some(&index), Some(instrument)) = (
            facts.sector.get(&row.process_id),
            facts.instrument.get(&row.process_id),
        ) else {
            continue;
        };
        // Rounded down to the thousandth of a unit, a row at a time.
        sums[index].worn_milli +=
            u128::from(row.used_batches) * 1_000 / u128::from(instrument.life.max(1));
        sums[index].worn_cost += row.carried_to_output.micro_units();
    }
    let still: BTreeSet<EquipmentCohortId> = cohorts(after).into_keys().collect();
    for (id, cohort) in &open.cohorts {
        if let (false, Some(&index)) = (still.contains(id), facts.sector.get(&cohort.process)) {
            sums[index].retired_units += u128::from(cohort.units);
        }
    }
    decision_sums(facts, stepped, after, carried, &mut sums);
    let arrived = receipts
        .deliveries
        .iter()
        .map(|row| (row.order_id, row.quantity))
        .chain(
            receipts
                .local_transfers
                .iter()
                .map(|row| (row.order_id, row.quantity)),
        );
    for (order, quantity) in arrived {
        if let Some(&(index, price)) = carried.orders.get(&order) {
            sums[index].delivered += u128::from(quantity);
            sums[index].delivered_value += i128::from(quantity) * price;
        }
    }
    for row in &receipts.installation {
        let Some(&index) = facts.sector.get(&row.process_id) else {
            continue;
        };
        if row.started {
            sums[index].started += u128::from(row.units);
        }
        if row.remaining_hours == 0 {
            sums[index].completed += u128::from(row.units);
        } else {
            sums[index].pending += u128::from(row.units);
        }
    }
    sums
}

fn capacity_lines(period: u64, capacity: &[Capacity], equipment: &[Equipment]) -> Vec<String> {
    let mut lines = Vec::new();
    for (index, name) in SECTORS.iter().enumerate() {
        let (c, e) = (&capacity[index], &equipment[index]);
        if c.processes == 0 {
            continue;
        }
        let lost = (c.open + c.added).saturating_sub(c.close);
        lines.push(format!(
            "CAPACITY-CHAIN {period} CAPACITY {name}: processes {}; batches a period at the open {}, lost to wear {lost}, added by equipment installed {}, at the close {}; the plans for the next period {} batches; processes whose capacity is under their plan {} by {} batches",
            c.processes, c.open, c.added, c.close, c.plan_next, c.under_plan, c.under_batches
        ));
        lines.push(format!(
            "CAPACITY-CHAIN {period} EQUIPMENT {name}: worn in the period {} units (service batches used over a unit's life) carried to output at cost {}, units of cohorts taken out {}; decisions {} of which {} needed {} units by the rule's target (asked: replacement {}, expansion {}); bought {} units for {}; no need by the rule's target at {} decisions, of them {} with capacity under the plan by {} units; needed and not asked (the earnings budget or the purchase ceiling) {} units; asked and not bought for cash {} units, by the company's choice {} units; delivered {} units worth {} at the order's price, still inbound at the decision {}; installation started {} units, completed {} units, in work at the close {} units",
            thousandths(e.worn_milli),
            money_circuit::bn(e.worn_cost),
            e.retired_units,
            e.decisions,
            e.needing,
            e.needed,
            e.replacement,
            e.expansion,
            e.bought,
            money_circuit::bn(e.bought_value),
            e.no_need,
            e.no_need_short,
            e.no_need_short_units,
            e.not_asked,
            e.by_cash,
            e.by_choice,
            e.delivered,
            money_circuit::bn(e.delivered_value),
            e.inbound,
            e.started,
            e.completed,
            e.pending,
        ));
    }
    lines
}

/// The providers and markets of one sector of services over a period.
#[derive(Clone, Copy, Default)]
struct Markets {
    providers: u64,
    committed: u128,
    run: u128,
    /// Providers that ran under their commitment, and those of them whose capacity row was under it.
    under: u64,
    asked_products: u64,
    short: u64,
    short_supply: u128,
    short_demand: u128,
    short_at_quote: i128,
    short_paid: i128,
    /// Short markets whose provider ran all it committed, and those whose provider ran under it.
    short_at_commitment: u64,
    short_under_commitment: u64,
    /// Batches the providers of the short markets committed and ran.
    short_committed: u128,
    short_run: u128,
}

/// What one kind of buyer asked and got of one sector of services, in units and at the open's posted prices.
#[derive(Clone, Copy, Default)]
struct Bought {
    requested: u128,
    admitted: u128,
    requested_value: i128,
    admitted_value: i128,
    paid: i128,
    short_requested: u128,
    short_admitted: u128,
    /// Requests that got nothing: in a short market with cash above the floor at the open, in a short market
    /// with cash at or under it, with no short market and cash above the floor, with no short market and under.
    nothing: [(u64, u128); 4],
}

fn buyer_kind(facts: &ChainFacts, buyer: AccountId) -> usize {
    match buyer {
        AccountId::Site(site) => match facts.site_sector.get(&site) {
            Some(0) => 0,
            Some(1) => 1,
            Some(2..=4) => 2,
            _ => 3,
        },
        _ => 4,
    }
}

type ServiceSums = (
    [Markets; SECTORS.len()],
    [[Bought; BUYERS.len()]; SECTORS.len()],
);

fn service_sums(facts: &ChainFacts, open: &ChainOpen, stepped: &BenchPeriod) -> ServiceSums {
    let receipts = &stepped.receipts;
    let mut markets = [Markets::default(); SECTORS.len()];
    let mut bought = [[Bought::default(); BUYERS.len()]; SECTORS.len()];
    let produced: BTreeMap<ProcessId, u64> = receipts
        .production
        .iter()
        .map(|row| (row.process_id, row.produced_batches))
        .collect();
    for (process, &committed) in &open.commitments {
        let Some(&index) = facts.sector.get(process) else {
            continue;
        };
        let run = produced.get(process).copied().unwrap_or(0);
        let entry = &mut markets[index];
        entry.providers += 1;
        entry.committed += u128::from(committed);
        entry.run += u128::from(run);
        if run < committed {
            entry.under += 1;
        }
    }
    let mut short: BTreeSet<Product> = BTreeSet::new();
    for row in &stepped.market_clearings {
        if !matches!(
            row.moment,
            MarketMoment::Utility | MarketMoment::LocalService
        ) {
            continue;
        }
        let product = (row.site_id, row.good_id, row.unit_id);
        let Some(process) = facts.service.get(&product) else {
            continue;
        };
        let Some(&index) = facts.sector.get(process) else {
            continue;
        };
        short.insert(product);
        let committed = open.commitments.get(process).copied().unwrap_or(0);
        let run = produced.get(process).copied().unwrap_or(0);
        let entry = &mut markets[index];
        entry.short += 1;
        entry.short_supply += u128::from(row.supply);
        entry.short_demand += u128::from(row.demand_at_quote);
        entry.short_at_quote += i128::from(row.sold_quantity) * row.quote_price.micro_units();
        entry.short_paid += i128::from(row.sold_quantity) * row.clearing_price.micro_units();
        entry.short_committed += u128::from(committed);
        entry.short_run += u128::from(run);
        if run < committed {
            entry.short_under_commitment += 1;
        } else {
            entry.short_at_commitment += 1;
        }
    }
    let mut asked: BTreeSet<Product> = BTreeSet::new();
    for row in &receipts.service_performance {
        let product = (row.provider_site_id, row.good_id, row.unit_id);
        let Some(&index) = facts
            .service
            .get(&product)
            .and_then(|process| facts.sector.get(process))
        else {
            continue;
        };
        if row.requested_quantity > 0 {
            asked.insert(product);
        }
        let posted = open.prices.get(&product).copied().unwrap_or(0);
        let entry = &mut bought[index][buyer_kind(facts, row.buyer)];
        entry.requested += u128::from(row.requested_quantity);
        entry.admitted += u128::from(row.admitted_quantity);
        entry.requested_value += i128::from(row.requested_quantity) * posted;
        entry.admitted_value += i128::from(row.admitted_quantity) * posted;
        entry.paid += i128::from(row.admitted_quantity) * row.unit_price.micro_units();
        let in_short = short.contains(&product);
        if in_short {
            entry.short_requested += u128::from(row.requested_quantity);
            entry.short_admitted += u128::from(row.admitted_quantity);
        }
        if row.requested_quantity > 0 && row.admitted_quantity == 0 {
            // A household's account has no floor here and is counted as above it.
            let above = match row.buyer {
                AccountId::Site(site) => {
                    let floor = facts.floors.get(&(site, product)).copied().unwrap_or(0);
                    open.cash.get(&site).copied().unwrap_or(0) > floor
                }
                _ => true,
            };
            let slot = &mut entry.nothing[usize::from(!in_short) * 2 + usize::from(!above)];
            *slot = (slot.0 + 1, slot.1 + u128::from(row.requested_quantity));
        }
    }
    for product in asked {
        if let Some(&index) = facts
            .service
            .get(&product)
            .and_then(|process| facts.sector.get(process))
        {
            markets[index].asked_products += 1;
        }
    }
    (markets, bought)
}

fn service_lines(period: u64, sums: &ServiceSums) -> Vec<String> {
    let (markets, bought) = sums;
    let mut lines = Vec::new();
    for index in CHAIN {
        let (name, m) = (SECTORS[index], &markets[index]);
        lines.push(format!(
            "CAPACITY-CHAIN {period} PROVIDERS {name}: processes with a commitment {}; batches committed {}, run {}; processes that ran under their commitment {}; products asked {}; short markets {}: on offer {} units, asked at the quotes {} units, sold worth {} at the quotes for {}; of the short markets, the provider ran all it committed at {} and under it at {}; the short markets' providers committed {} batches and ran {}",
            m.providers,
            m.committed,
            m.run,
            m.under,
            m.asked_products,
            m.short,
            m.short_supply,
            m.short_demand,
            money_circuit::bn(m.short_at_quote),
            money_circuit::bn(m.short_paid),
            m.short_at_commitment,
            m.short_under_commitment,
            m.short_committed,
            m.short_run,
        ));
        for (kind, b) in BUYERS.iter().zip(&bought[index]) {
            if b.requested == 0 {
                continue;
            }
            let n = &b.nothing;
            lines.push(format!(
                "CAPACITY-CHAIN {period} BUYERS of {name}, {kind}: requested {} units worth {} at the posted prices of the open, admitted {} units worth {} and paid {}; in the short markets requested {} admitted {}; requests that got nothing: in a short market with cash at the open above the floor {} ({} units) and at or under it {} ({} units), with no short market and cash above the floor {} ({} units) and at or under it {} ({} units)",
                b.requested,
                money_circuit::bn(b.requested_value),
                b.admitted,
                money_circuit::bn(b.admitted_value),
                money_circuit::bn(b.paid),
                b.short_requested,
                b.short_admitted,
                n[0].0,
                n[0].1,
                n[1].0,
                n[1].1,
                n[2].0,
                n[2].1,
                n[3].0,
                n[3].1,
            ));
        }
    }
    lines
}

/// The lines of one closed period.
///
/// # Errors
/// The state at the open is of another period than the step closed.
pub fn close(
    facts: &ChainFacts,
    open: &ChainOpen,
    stepped: &BenchPeriod,
    after: &MaterialCircuitState,
    carried: &mut ChainCarried,
) -> Result<Vec<String>, String> {
    if open.period != stepped.period {
        return Err(format!(
            "the state at the open is of period {}, the step closed period {}",
            open.period, stepped.period
        ));
    }
    let capacity = capacity_sums(facts, open, after);
    let equipment = equipment_sums(facts, open, stepped, after, carried);
    let mut lines = capacity_lines(stepped.period, &capacity, &equipment);
    lines.extend(service_lines(
        stepped.period,
        &service_sums(facts, open, stepped),
    ));
    Ok(lines)
}

/// Prints the lines of one closed period.
///
/// # Panics
/// Where `close` refuses the period.
pub fn print_close(
    facts: &ChainFacts,
    open: &ChainOpen,
    stepped: &BenchPeriod,
    after: &MaterialCircuitState,
    carried: &mut ChainCarried,
) {
    let lines = close(facts, open, stepped, after, carried).unwrap_or_else(|error| {
        panic!(
            "period {}'s capacity chain is refused: {error}",
            stepped.period
        )
    });
    for line in &lines {
        println!("{line}");
    }
}

/// The text of the new lines for a reader of the print.
pub fn header() -> String {
    "CAPACITY-CHAIN lines (PER-370), printed after each close's plan terms and never asserted. Money is in thousand millions of dollars, rounded toward zero. Sectors are the counties' processes: makers of storable goods (capital goods makers apart), utilities, business services, other services, and any process at a merchant. CAPACITY k gives the engine's capacity rows in batches a period (batches of different processes are added as counted): the row of period k at the open, what cohorts first usable in period k + 1 add, the row of period k + 1 at the close, and the rest as lost to wear (a cohort's row is the lower of its units' batches a period and its remaining service batches, so wear shows only when the remaining service falls under one period's batches). EQUIPMENT k gives the wear of the period in equipment units (service batches used over the service batches of a unit, rounded down to the thousandth a row) beside the units bought, and the equipment decisions (`equipment/investment.rs::decision`): the rule's target is the whole units the plan needs, at least the replacement target and at most the ceiling, less the units installed, in installation, on hand and inbound; a decision with no need asks nothing; what is needed and not asked was cut by the earnings budget of an expansion or the purchase ceiling; what is asked and not bought is put to cash where the free cash does not buy all that was asked at the price, else to the company's choice. PROVIDERS k and BUYERS k give, for utilities and business services, the batches committed and run, the short markets of the service stages (`services/admission.rs::admit_stage`), and what each kind of buyer requested and was admitted; a request that got nothing is counted by whether its market was short and whether the buyer's cash at the open was above the input's cash floor.".to_owned()
}

#[cfg(test)]
mod tests {
    use super::{need, thousandths, Instrument};

    #[test]
    fn the_need_is_the_target_less_what_is_held() {
        let instrument = Instrument {
            per_period: 10,
            life: 100,
            policy: Some((2, 5)),
        };
        assert_eq!(need(&instrument, 31, 1), 3);
        assert_eq!(need(&instrument, 0, 1), 1);
        assert_eq!(need(&instrument, 900, 1), 4);
        assert_eq!(need(&instrument, 31, 9), 0);
    }

    #[test]
    fn thousandths_are_printed_whole() {
        assert_eq!(thousandths(1_234_567), "1234.567");
        assert_eq!(thousandths(7), "0.007");
    }
}
