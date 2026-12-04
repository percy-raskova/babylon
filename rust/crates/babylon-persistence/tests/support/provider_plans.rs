//! How the counties' service providers plan and commit (PER-370), read after each close and never asserted.
//!
//! For each service named in `BABYLON_TICK_PROVIDERS` (leisure and utility unless set), one line a close over the
//! counties' providers of it: what households and workplaces asked of them and were admitted in the closed
//! period, what their markets offered and what the buyers could pay for at the quote, the plan the close made
//! for the next period, and what the close committed for it. A provider that commits fewer batches than its
//! plan and its capacity is put to the term its commitment equals: the batches the hours staffed for the next
//! period cover, or the batches its goods on hand feed; else to neither. The hours are beside it: what the plan
//! needs, what the bound on hiring was asked, what it allowed and what is staffed. Every figure is the
//! engine's own, from the receipts and the state after the close; whole numbers, ordered maps only.
use super::country_bench::BenchPeriod;
use super::money_by_holder::HolderFacts;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, GoodId, MaterialCatalog, MaterialCircuitState, ProcessId, SiteId,
    UnitId,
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
    asked: Vec<String>,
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
        for row in &catalog.input_coefficients {
            if facts.is_good(row.good_id, row.unit_id) {
                goods.entry(row.process_id).or_default().push((
                    row.good_id,
                    row.unit_id,
                    row.quantity_per_batch,
                ));
            }
        }
        let asked = std::env::var("BABYLON_TICK_PROVIDERS")
            .unwrap_or_else(|_| "leisure,utility".to_owned())
            .split(',')
            .map(str::to_owned)
            .collect();
        Self {
            labor,
            goods,
            asked,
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
        for market in &stepped.receipts.service_markets {
            let label = facts.label(market.good_id, market.unit_id);
            if !self.asked.contains(&label) || !COUNTIES.contains(&facts.seller(market.site_id)) {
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
            let sum = sums.entry(label).or_default();
            read.market(stepped, &provider, sum);
            self.plan(&read, &provider, sum);
        }
        sums.iter()
            .map(|(label, sum)| sum.line(stepped.period, label))
            .collect()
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
        sum.short_providers[term] += 1;
        sum.short_units[term] +=
            u128::from(plan.min(capacity) - commitment) * u128::from(provider.a_batch);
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
        Self {
            asked,
            staffed,
            bound,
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
            "{TAG} {period} {label}: {} providers of the counties; in the period households asked {} and were admitted {}, workplaces and others asked {} and were admitted {}; their markets offered {}, the buyers could pay for {} at the quote, sold {} (at the quotes {} micros, paid {} micros); capacity {}; the plan for period {next} {}, committed for it {}; committed under the plan and the capacity: by the hours staffed {} providers short {}, by the goods on hand {} short {}, by neither {} short {}; hours of every provider's workplace: the plans need {}, the bound on hiring was asked {}, allowed {}, staffed {}",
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
            self.hours_needed,
            self.hours_asked,
            self.hours_allowed,
            self.hours_staffed,
        )
    }
}
