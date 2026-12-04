//! How the counties' service providers plan and commit (PER-370), read after each close and never asserted.
//!
//! For each service named in `BABYLON_TICK_PROVIDERS` (leisure and utility unless set), one line a close over the
//! counties' providers of it: what households and workplaces asked of them and were admitted in the closed
//! period, what their markets offered and what the buyers could pay for at the quote, the plan the close made
//! for the next period, and what the close committed for it. A provider that commits fewer batches than its
//! plan and its capacity is put to the term its commitment equals: the batches the hours staffed for the next
//! period cover, or the batches its goods on hand feed; else to neither. The hours are beside it: what the plan
//! needs, what the bound on hiring was asked, what it allowed and what is staffed. Of the providers short, the
//! line counts those whose scarcest good (the fewest batches on hand and in transit) was not restocked in full
//! at the close, with what that restocking asked and was admitted. A good named among the services is read
//! the same way over its makers, with the close's production plan for the plan and what the equipment runs for
//! the capacity; `BABYLON_TICK_PROVIDER_REGION` reads the workplaces of the holders whose name starts with it
//! (`abroad's`) in place of the counties'. `BABYLON_TICK_PROVIDER_ROWS` prints that many
//! of a service's short providers one by one, the most units short first: every term of the process in
//! batches, and each restocking row of a good that was not admitted in full, by its maker. Every figure is the
//! engine's own, from the receipts and the state after the close; whole numbers, ordered maps only.
use super::country_bench::BenchPeriod;
use super::money_by_holder::{HolderFacts, HOLDERS};
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, CircuitAccounting, GoodId, MarketMoment, MaterialCatalog,
    MaterialCircuitState, ProcessId, SiteId, UnitId,
};
use std::collections::BTreeMap;
use std::ops::RangeInclusive;

const TAG: &str = "TICK-PROVIDERS";
/// The counties' kinds of workplace among the holders: goods makers to public-owned workplaces.
const COUNTIES: RangeInclusive<usize> = 2..=5;

type Product = (SiteId, GoodId, UnitId);

/// What the catalog says of each process: its labor a batch by unit, and its goods a batch.
pub struct ProviderFacts {
    labor: BTreeMap<ProcessId, Vec<(UnitId, u64)>>,
    goods: BTreeMap<ProcessId, Vec<(GoodId, UnitId, u64)>>,
    services: BTreeMap<ProcessId, Vec<(GoodId, UnitId, u64)>>,
    asked: Vec<String>,
    /// The start of the name of the holders whose workplaces are read: the counties' unless set.
    region: String,
    /// The providers short of their plan that a close prints one by one, the most units short first.
    rows: usize,
}

/// One service over the counties' providers of it, in units of the service unless it says hours.
#[derive(Default)]
struct Sum {
    providers: u64,
    asked: [u128; 2],
    admitted: [u128; 2],
    supply: u128,
    demand_at_quote: u128,
    sold: u128,
    at_quote_micros: u128,
    paid_micros: u128,
    capacity: u128,
    plan: u128,
    committed: u128,
    /// Providers that committed under plan and capacity, and the units short, by the term: hours, goods,
    /// neither.
    short_providers: [u64; 3],
    short_units: [u128; 3],
    /// Of the providers short: those whose scarcest good's restocking at the close was not admitted in full,
    /// the units short at them, and that restocking in units of the service: asked, admitted, and asked of
    /// the makers that admitted under a tenth of what they were asked.
    unfed_providers: u64,
    unfed_short: u128,
    unfed: [u128; 3],
    hours_needed: u128,
    hours_asked: u128,
    hours_allowed: u128,
    hours_staffed: u128,
}

impl ProviderFacts {
    pub fn read(facts: &HolderFacts, catalog: &MaterialCatalog) -> Self {
        let mut labor = BTreeMap::<ProcessId, Vec<(UnitId, u64)>>::new();
        for row in &catalog.labor_coefficients {
            labor
                .entry(row.process_id)
                .or_default()
                .push((row.unit_id, row.quantity_per_batch));
        }
        let mut goods = BTreeMap::<ProcessId, Vec<(GoodId, UnitId, u64)>>::new();
        let mut services = BTreeMap::<ProcessId, Vec<(GoodId, UnitId, u64)>>::new();
        for row in &catalog.input_coefficients {
            let kind = if facts.is_good(row.good_id, row.unit_id) {
                &mut goods
            } else {
                &mut services
            };
            kind.entry(row.process_id).or_default().push((
                row.good_id,
                row.unit_id,
                row.quantity_per_batch,
            ));
        }
        let asked = std::env::var("BABYLON_TICK_PROVIDERS")
            .unwrap_or_else(|_| "leisure,utility".to_owned())
            .split(',')
            .map(str::to_owned)
            .collect();
        let rows = std::env::var("BABYLON_TICK_PROVIDER_ROWS")
            .map_or(0, |text| text.parse().expect("a count of providers"));
        let region = std::env::var("BABYLON_TICK_PROVIDER_REGION")
            .unwrap_or_else(|_| "counties'".to_owned());
        Self {
            labor,
            goods,
            services,
            asked,
            region,
            rows,
        }
    }

    /// The fewest batches a process's terms cover: `have` gives what there is of a term, `None` where the
    /// process has no such term.
    fn covered<K: Copy>(terms: &[(K, u64)], have: impl Fn(K) -> u64) -> Option<u64> {
        terms
            .iter()
            .filter(|(_, a_batch)| *a_batch > 0)
            .map(|&(key, a_batch)| have(key) / a_batch)
            .min()
    }

    /// The lines of one close.
    pub fn close(
        &self,
        facts: &HolderFacts,
        stepped: &BenchPeriod,
        state: &MaterialCircuitState,
    ) -> Vec<String> {
        let next = stepped.period + 1;
        let read = Read::of(stepped, state, next);
        let mut sums = BTreeMap::<String, Sum>::new();
        let mut short = Vec::<(String, u64, String)>::new();
        for market in &stepped.receipts.service_markets {
            let label = facts.label(market.good_id, market.unit_id);
            if !self.asked.contains(&label) || !self.reads(facts, market.site_id) {
                continue;
            }
            let Some((_, _, _, a_batch)) = facts.output(market.process_id) else {
                continue;
            };
            let provider = Provider {
                site: market.site_id,
                process: market.process_id,
                key: (market.site_id, market.good_id, market.unit_id),
                a_batch: a_batch.max(1),
                capacity: market.available_capacity,
                planned: market.planned_quantity,
            };
            let sum = sums.entry(label.clone()).or_default();
            read.market(stepped, &provider, sum);
            self.plan(&read, &provider, sum);
            if let Some((units, terms)) = self.terms(facts, &read, &provider) {
                short.push((label, units, terms));
            }
        }
        // The makers of a good asked for: the plan is the close's production plan, in units of the good, and
        // the capacity what the equipment runs in the next period.
        for plan in &stepped.receipts.production_plans {
            let Some((site, good, unit, a_batch)) = facts.output(plan.process_id) else {
                continue;
            };
            let label = facts.label(good, unit);
            if !facts.is_good(good, unit)
                || !self.asked.contains(&label)
                || !self.reads(facts, site)
            {
                continue;
            }
            let a_batch = a_batch.max(1);
            let runs = read
                .runs
                .get(&plan.process_id)
                .copied()
                .unwrap_or(plan.planned_batches);
            let provider = Provider {
                site,
                process: plan.process_id,
                key: (site, good, unit),
                a_batch,
                capacity: runs.saturating_mul(a_batch),
                planned: plan.planned_batches.saturating_mul(a_batch),
            };
            let sum = sums.entry(label.clone()).or_default();
            read.market(stepped, &provider, sum);
            self.plan(&read, &provider, sum);
            if let Some((units, terms)) = self.terms(facts, &read, &provider) {
                short.push((label, units, terms));
            }
        }
        short.sort_by(|a, b| (&a.0, b.1).cmp(&(&b.0, a.1)));
        let mut lines: Vec<String> = sums
            .iter()
            .map(|(label, sum)| sum.line(stepped.period, label))
            .collect();
        for label in sums.keys() {
            lines.extend(
                short
                    .iter()
                    .filter(|row| &row.0 == label)
                    .take(self.rows)
                    .map(|(label, units, terms)| {
                        format!(
                            "{TAG}-ROW {} {label}: short {units} units; {terms}",
                            stepped.period
                        )
                    }),
            );
        }
        lines
    }

    /// Whether a workplace is one of the region's read: a workplace of the counties unless another is asked.
    fn reads(&self, facts: &HolderFacts, site: SiteId) -> bool {
        let holder = facts.seller(site);
        if self.region == "counties'" {
            COUNTIES.contains(&holder)
        } else {
            HOLDERS[holder].starts_with(&self.region)
        }
    }

    /// One provider committed under its plan and its capacity: the units short and every term of its process,
    /// in batches. `None` for a provider that is not short.
    fn terms(
        &self,
        facts: &HolderFacts,
        read: &Read,
        provider: &Provider,
    ) -> Option<(u64, String)> {
        let plan = provider.planned.div_ceil(provider.a_batch);
        let capacity = provider.capacity / provider.a_batch;
        let commitment = read.committed.get(&provider.process).copied().unwrap_or(0);
        if self.rows == 0 || commitment >= plan.min(capacity) {
            return None;
        }
        let mut terms = vec![format!(
            "process {:?} at {:?}: plan {plan} batches, capacity {capacity}, committed {commitment}; committed for the closed period {} batches; cash after the close {} micros; the bound on hiring at the workplace was asked {} hours and allowed {}",
            provider.process,
            provider.site,
            read.standing.get(&provider.process).copied().unwrap_or(0),
            read.cash.get(&provider.site).copied().unwrap_or(0),
            read.bound.get(&provider.site).map_or(0, |row| row.0),
            read.bound.get(&provider.site).map_or(0, |row| row.1),
        )];
        for &(unit, a_batch) in self.labor.get(&provider.process).into_iter().flatten() {
            let key = (provider.site, unit);
            let staffed = read.staffed.get(&key).copied().unwrap_or(0);
            let labor = read.labor.get(&key).copied().unwrap_or(0);
            terms.push(format!(
                "labor {a_batch} a batch, staffed {staffed} hours ({} batches), the state's hours {labor} ({} batches)",
                staffed / a_batch.max(1),
                labor / a_batch.max(1),
            ));
        }
        for &(good, unit, a_batch) in self.goods.get(&provider.process).into_iter().flatten() {
            let key = (provider.site, good, unit);
            let stock = read.stock.get(&key).copied().unwrap_or(0);
            let coming = read.coming.get(&key).copied().unwrap_or(0);
            let [target, held, inbound, asked, admitted] =
                read.restocked.get(&key).copied().unwrap_or_default();
            terms.push(format!(
                "good {} {a_batch} a batch, on hand {stock} ({} batches), in transit {coming} (with it {} batches), restocked at the close to a target of {} batches with {} on hand and {} inbound, asked {} and admitted {}, its rows keeping {} micros of cash",
                facts.label(good, unit),
                stock / a_batch.max(1),
                (stock + coming) / a_batch.max(1),
                target / a_batch.max(1),
                held / a_batch.max(1),
                inbound / a_batch.max(1),
                asked / a_batch.max(1),
                admitted / a_batch.max(1),
                read.floors.get(&key).copied().unwrap_or(0),
            ));
            if admitted < asked {
                terms.extend(
                    read.rows
                        .get(&key)
                        .into_iter()
                        .flatten()
                        .map(|&(supplier, asked, admitted, price)| {
                            let market = read.short.get(&(supplier, good, unit)).map_or_else(
                                || "its market was not short".to_owned(),
                                |&(supply, payable, quote, cleared, bidders, served)| {
                                    format!(
                                        "its market offered {supply} units against {payable} payable at the quote of {quote} micros and cleared at {cleared}, serving {served} of {bidders} bidders"
                                    )
                                },
                            );
                            format!(
                                "from {supplier:?} of {} asked {} and admitted {} at {price} micros a unit ({market}; it holds {} units after the close)",
                                HOLDERS[facts.seller(supplier)],
                                asked / a_batch.max(1),
                                admitted / a_batch.max(1),
                                read.stock.get(&(supplier, good, unit)).copied().unwrap_or(0),
                            )
                        }),
                );
            }
        }
        for &(good, unit, a_batch) in self.services.get(&provider.process).into_iter().flatten() {
            terms.push(format!(
                "service {} {a_batch} a batch",
                facts.label(good, unit)
            ));
        }
        Some((
            (plan.min(capacity) - commitment) * provider.a_batch,
            terms.join("; "),
        ))
    }

    /// One provider's plan, commitment, hours and the term its commitment stops at.
    fn plan(&self, read: &Read, provider: &Provider, sum: &mut Sum) {
        let plan = provider.planned.div_ceil(provider.a_batch);
        let capacity = provider.capacity / provider.a_batch;
        let commitment = read.committed.get(&provider.process).copied().unwrap_or(0);
        sum.capacity += u128::from(provider.capacity);
        sum.plan += u128::from(provider.planned);
        sum.committed += u128::from(commitment) * u128::from(provider.a_batch);
        let labor = self
            .labor
            .get(&provider.process)
            .map_or(&[][..], Vec::as_slice);
        let goods: Vec<((GoodId, UnitId), u64)> = self
            .goods
            .get(&provider.process)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .map(|&(good, unit, a_batch)| ((good, unit), a_batch))
            .collect();
        let staffed = |unit| {
            read.staffed
                .get(&(provider.site, unit))
                .copied()
                .unwrap_or(0)
        };
        for &(unit, hours) in labor {
            sum.hours_needed += u128::from(plan) * u128::from(hours);
            sum.hours_staffed += u128::from(staffed(unit));
        }
        if let Some((hours_asked, allowed)) = read.bound.get(&provider.site) {
            sum.hours_asked += hours_asked;
            sum.hours_allowed += allowed;
        }
        if commitment >= plan.min(capacity) {
            return;
        }
        let by_goods = Self::covered(&goods, |(good, unit)| {
            read.stock
                .get(&(provider.site, good, unit))
                .copied()
                .unwrap_or(0)
        });
        let term = if Self::covered(labor, staffed) == Some(commitment) {
            0
        } else if by_goods == Some(commitment) {
            1
        } else {
            2
        };
        let short = u128::from(plan.min(capacity) - commitment) * u128::from(provider.a_batch);
        sum.short_providers[term] += 1;
        sum.short_units[term] += short;
        let scarcest = goods.iter().min_by_key(|&&((good, unit), a_batch)| {
            let key = (provider.site, good, unit);
            let held = read.stock.get(&key).copied().unwrap_or(0)
                + read.coming.get(&key).copied().unwrap_or(0);
            held / a_batch.max(1)
        });
        let Some(&((good, unit), a_batch)) = scarcest else {
            return;
        };
        let rows = read
            .rows
            .get(&(provider.site, good, unit))
            .map_or(&[][..], Vec::as_slice);
        let service =
            |units: u64| u128::from(units / a_batch.max(1)) * u128::from(provider.a_batch);
        let asked: u64 = rows.iter().map(|row| row.1).sum();
        let admitted: u64 = rows.iter().map(|row| row.2).sum();
        if admitted < asked {
            sum.unfed_providers += 1;
            sum.unfed_short += short;
            sum.unfed[0] += service(asked);
            sum.unfed[1] += service(admitted);
            sum.unfed[2] += rows
                .iter()
                .filter(|row| row.2 < row.1 / 10)
                .map(|row| service(row.1))
                .sum::<u128>();
        }
    }
}

/// One provider's market of the period.
struct Provider {
    site: SiteId,
    process: ProcessId,
    key: Product,
    a_batch: u64,
    capacity: u64,
    planned: u64,
}

/// The period's receipts and the state after it, keyed for the providers.
struct Read {
    asked: BTreeMap<Product, ([u128; 2], [u128; 2])>,
    staffed: BTreeMap<(SiteId, UnitId), u64>,
    bound: BTreeMap<SiteId, (u128, u128)>,
    stock: BTreeMap<Product, u64>,
    /// Goods on the way to each site, whenever they arrive.
    coming: BTreeMap<Product, u64>,
    /// What each site's restocking rows of the close read and asked of a good: the target, the stock on hand
    /// (the largest a row read), the inbound (the largest), and the units asked and admitted.
    restocked: BTreeMap<Product, [u64; 5]>,
    /// Each restocking row of the close: the supplier, the units asked and admitted, the price in micros.
    rows: BTreeMap<Product, Vec<(SiteId, u64, u64, i128)>>,
    /// Each seller's short restocking market of the close: the supply, what buyers could pay for at the quote,
    /// the quote and the clearing price in micros, the bidders and those served.
    short: BTreeMap<Product, (u64, u64, i128, i128, u32, u32)>,
    /// The most cash each buyer's restocking rows of a good keep unspent, in micros.
    floors: BTreeMap<Product, i128>,
    /// The batches each process committed for the closed period.
    standing: BTreeMap<ProcessId, u64>,
    /// Each workplace's cash after the close, in micros.
    cash: BTreeMap<SiteId, i128>,
    /// What the equipment runs of each process in the next period, in batches.
    runs: BTreeMap<ProcessId, u64>,
    /// The hours the state holds for the next period.
    labor: BTreeMap<(SiteId, UnitId), u64>,
    committed: BTreeMap<ProcessId, u64>,
}

impl Read {
    fn of(stepped: &BenchPeriod, state: &MaterialCircuitState, next: u64) -> Self {
        let receipts = &stepped.receipts;
        let mut asked = BTreeMap::<Product, ([u128; 2], [u128; 2])>::new();
        for row in &receipts.service_performance {
            let who = usize::from(!matches!(row.buyer, AccountId::Household(_)));
            let entry = asked
                .entry((row.provider_site_id, row.good_id, row.unit_id))
                .or_default();
            entry.0[who] += u128::from(row.requested_quantity);
            entry.1[who] += u128::from(row.admitted_quantity);
        }
        let mut staffed = BTreeMap::<(SiteId, UnitId), u64>::new();
        for row in &receipts.staffing_members {
            *staffed.entry((row.site_id, row.unit_id)).or_default() += row.next_opening_hours;
        }
        let mut bound = BTreeMap::<SiteId, (u128, u128)>::new();
        for row in &receipts.adjustments {
            if let AdjustmentReceipt::HiringBound(row) = row {
                let entry = bound.entry(row.site_id).or_default();
                entry.0 += u128::from(row.asked_hours);
                entry.1 += u128::from(row.bound_hours);
            }
        }
        let mut coming = BTreeMap::<Product, u64>::new();
        for lot in &state.freight {
            *coming
                .entry((lot.destination_site_id, lot.good_id, lot.unit_id))
                .or_default() += lot.quantity;
        }
        let mut restocked = BTreeMap::<Product, [u64; 5]>::new();
        let mut rows = BTreeMap::<Product, Vec<(SiteId, u64, u64, i128)>>::new();
        for row in &receipts.procurement {
            let entry = restocked
                .entry((row.buyer_site_id, row.good_id, row.unit_id))
                .or_default();
            entry[0] += row.target_stock;
            entry[1] = entry[1].max(row.on_hand);
            entry[2] = entry[2].max(row.outstanding_inbound);
            entry[3] += row.desired_quantity;
            entry[4] += row.admitted_quantity;
            rows.entry((row.buyer_site_id, row.good_id, row.unit_id))
                .or_default()
                .push((
                    row.supplier_site_id,
                    row.desired_quantity,
                    row.admitted_quantity,
                    row.unit_price.micro_units(),
                ));
        }
        let cash = match &state.accounting {
            CircuitAccounting::Monetary(economy) => economy
                .book
                .snapshot()
                .accounts
                .iter()
                .filter_map(|account| match account.id {
                    AccountId::Site(site) => Some((site, account.cash.micro_units())),
                    _ => None,
                })
                .collect(),
            CircuitAccounting::PhysicalControl => BTreeMap::new(),
        };
        Self {
            short: Self::short_markets(stepped),
            floors: Self::floors(state),
            asked,
            staffed,
            bound,
            coming,
            restocked,
            rows,
            cash,
            runs: state
                .capacities
                .iter()
                .filter(|row| row.period == next)
                .map(|row| (row.process_id, row.available_batches))
                .collect(),
            standing: receipts
                .production
                .iter()
                .map(|row| (row.process_id, row.planned_batches))
                .collect(),
            labor: state
                .labor
                .iter()
                .filter(|row| row.period == next)
                .map(|row| ((row.site_id, row.unit_id), row.available))
                .collect(),
            stock: state
                .inventory
                .iter()
                .map(|row| ((row.site_id, row.good_id, row.unit_id), row.quantity))
                .collect(),
            committed: state
                .production_commitments
                .iter()
                .filter(|row| row.period == next)
                .map(|row| (row.process_id, row.planned_batches))
                .collect(),
        }
    }

    /// Each seller's short restocking market of the close.
    fn short_markets(stepped: &BenchPeriod) -> BTreeMap<Product, (u64, u64, i128, i128, u32, u32)> {
        stepped
            .receipts
            .market_clearings
            .iter()
            .filter(|row| row.moment == MarketMoment::Restocking)
            .map(|row| {
                (
                    (row.site_id, row.good_id, row.unit_id),
                    (
                        row.supply,
                        row.demand_at_quote,
                        row.quote_price.micro_units(),
                        row.clearing_price.micro_units(),
                        row.bidders,
                        row.served_bidders,
                    ),
                )
            })
            .collect()
    }

    /// The most cash each buyer's restocking rows of a good keep unspent, in micros.
    fn floors(state: &MaterialCircuitState) -> BTreeMap<Product, i128> {
        let mut floors = BTreeMap::new();
        if let CircuitAccounting::Monetary(economy) = &state.accounting {
            for row in economy.recurring.iter().flat_map(|r| &r.replenishment) {
                let floor = floors
                    .entry((row.buyer_site_id, row.good_id, row.unit_id))
                    .or_insert(0);
                *floor = row.cash_floor.micro_units().max(*floor);
            }
        }
        floors
    }

    /// What was asked of one provider and what its market offered and sold.
    fn market(&self, stepped: &BenchPeriod, provider: &Provider, sum: &mut Sum) {
        sum.providers += 1;
        if let Some((requested, admitted)) = self.asked.get(&provider.key) {
            for who in 0..2 {
                sum.asked[who] += requested[who];
                sum.admitted[who] += admitted[who];
            }
        }
        for row in stepped
            .receipts
            .market_clearings
            .iter()
            .filter(|row| (row.site_id, row.good_id, row.unit_id) == provider.key)
        {
            sum.supply += u128::from(row.supply);
            sum.demand_at_quote += u128::from(row.demand_at_quote);
            sum.sold += u128::from(row.sold_quantity);
            sum.at_quote_micros +=
                u128::from(row.sold_quantity) * row.quote_price.micro_units().unsigned_abs();
            sum.paid_micros +=
                u128::from(row.sold_quantity) * row.clearing_price.micro_units().unsigned_abs();
        }
    }
}

impl Sum {
    fn line(&self, period: u64, label: &str) -> String {
        let next = period + 1;
        format!(
            "{TAG} {period} {label}: {} providers of the region read; in the period households asked {} and were admitted {}, workplaces and others asked {} and were admitted {}; their markets offered {}, the buyers could pay for {} at the quote, sold {} (at the quotes {} micros, paid {} micros); capacity {}; the plan for period {next} {}, committed for it {}; committed under the plan and the capacity: by the hours staffed {} providers short {}, by the goods on hand {} short {}, by neither {} short {}; of all these, {} providers short {} whose scarcest good was not restocked in full at the close (in units of the service it feeds: asked {}, admitted {}, and asked of makers that admitted under a tenth {}); hours of every provider's workplace: the plans need {}, the bound on hiring was asked {}, allowed {}, staffed {}",
            self.providers,
            self.asked[0],
            self.admitted[0],
            self.asked[1],
            self.admitted[1],
            self.supply,
            self.demand_at_quote,
            self.sold,
            self.at_quote_micros,
            self.paid_micros,
            self.capacity,
            self.plan,
            self.committed,
            self.short_providers[0],
            self.short_units[0],
            self.short_providers[1],
            self.short_units[1],
            self.short_providers[2],
            self.short_units[2],
            self.unfed_providers,
            self.unfed_short,
            self.unfed[0],
            self.unfed[1],
            self.unfed[2],
            self.hours_needed,
            self.hours_asked,
            self.hours_allowed,
            self.hours_staffed,
        )
    }
}
