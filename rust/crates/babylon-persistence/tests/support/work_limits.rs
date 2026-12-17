//! What stops work inside a period (Task 14r of the stage 5 plan), read on the rebuilt country after each close:
//! (A) what bound first inside the period, process by process, with the short of the hours attended split by
//! amounts and the short of a service input split by its stage; (D) the providers' nameplate from one close to the
//! next; (E) the public-owned household services the limit from suppliers cuts; (G) the short of the buyers' orders,
//! split by what the provider's customers took under the period before and by the term of the bound on hiring
//! that cut each of them at the last close (PER-370, the repair's first mend). Read from the state at the open of
//! the period, the step's receipts, the state after it and the catalog only. Whole numbers: hours, units and batches
//! are summed as `u128`, money as `i128`, a division names its rounding (down unless it says up), no floating
//! point, and ordered maps only. Nothing here is asserted but A's own reading of the engine (decision 3).
use super::country_bench::BenchPeriod;
use super::economy_health;
use super::first_periods;
use super::first_periods::Facts;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, CommodityKind, GoodId, HiringLimit, LaborUseReceipt,
    MaterialCatalog, MaterialCircuitState, OrderId, ProcessId, SiteId, UnitId,
};
use babylon_persistence::economic_catalog::EconomicOpening;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// The trade whose public workplaces E lists.
const HOUSEHOLD_SERVICES: &str = "HouseholdServices";
/// The closes at which E is printed.
const PUBLIC_CLOSES: [u64; 2] = [2, 8];
/// How many of the public household services E lists one by one.
const PUBLIC_LISTED: usize = 10;

/// A site's stock of one good in one unit.
type StockKey = (SiteId, GoodId, UnitId);
/// The key of a line: the trade and whether it is a public workplace's.
type LineKey = (String, bool);
/// One input row of a process: the good, its unit and the quantity a batch takes.
type InputRow = (GoodId, UnitId, u64);

/// The batches each term of a process's run allows, as decision 2 of Task 14r reads them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RunTerms {
    pub committed: u64,
    pub capacity: u64,
    pub attended: Option<u64>,
    pub service: Option<u64>,
    pub orders: Option<u64>,
    pub goods: Option<u64>,
}

/// What bound a run first: the first term, in decision 2's order, whose batches equal the run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bound {
    /// The run is the commitment.
    NoShort,
    Capacity,
    Attended,
    Service,
    Orders,
    Goods,
    /// No term equals the run; `goods_under` where a goods input was read under it.
    NotRead {
        goods_under: bool,
    },
}

impl Bound {
    /// The bucket of the short, in the print's order; `None` where there is no short.
    const fn bucket(self) -> Option<usize> {
        match self {
            Self::NoShort => None,
            Self::Capacity => Some(0),
            Self::Attended => Some(1),
            Self::Service => Some(2),
            Self::Orders => Some(3),
            Self::Goods => Some(4),
            Self::NotRead { .. } => Some(5),
        }
    }
}

/// The first stage, in decision 2's order (c4, c1, c2, c3, c5, c6), at which a service input's short holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceShort {
    /// c1: not admitted all it asked, a provider's market short and that provider at its commitment.
    MarketShortAtCommitment,
    /// c2: as c1, the provider under its commitment.
    MarketShortUnderCommitment,
    /// c3: not admitted all it asked, with no provider's market short.
    NotAdmitted,
    /// c4: admitted and not performed.
    NotPerformed,
    /// c5: asked under what the commitment needs.
    AskedUnderNeed,
    /// c6: none of these.
    NoneOfThese,
}

impl ServiceShort {
    /// The bucket in the print's order, c1 to c6.
    const fn bucket(self) -> usize {
        match self {
            Self::MarketShortAtCommitment => 0,
            Self::MarketShortUnderCommitment => 1,
            Self::NotAdmitted => 2,
            Self::NotPerformed => 3,
            Self::AskedUnderNeed => 4,
            Self::NoneOfThese => 5,
        }
    }
}

/// What is read of the state at the open of a period, before the step (decision 1).
pub struct RunOpen {
    period: u64,
    /// `(process, site)`: the batches committed for the period.
    commitments: BTreeMap<(ProcessId, SiteId), u64>,
    /// `(site, process)`: the capacity row of the period.
    capacities: BTreeMap<(SiteId, ProcessId), u64>,
    /// The maintenance's batches of the period, if the state carries them.
    maintenance: Option<u64>,
    stock: BTreeMap<StockKey, u64>,
    /// The lots due in the period: their order and where they go.
    lots_due: BTreeMap<OrderId, StockKey>,
    /// The recurring economy's plan, by process.
    plans: BTreeMap<ProcessId, u128>,
    /// Every workplace's cash, in micros.
    cash: BTreeMap<SiteId, i128>,
}

impl RunOpen {
    /// Reads the state at the open of its period.
    pub fn read(state: &MaterialCircuitState) -> Self {
        let period = state.period;
        let economy = economy_health::economy(state);
        let mut plans: BTreeMap<ProcessId, u128> = BTreeMap::new();
        for plan in economy.recurring.iter().flat_map(|r| r.production.iter()) {
            *plans.entry(plan.process_id).or_default() += u128::from(plan.planned_batches);
        }
        Self {
            period,
            commitments: state
                .production_commitments
                .iter()
                .filter(|row| row.period == period)
                .map(|row| ((row.process_id, row.site_id), row.planned_batches))
                .collect(),
            capacities: state
                .capacities
                .iter()
                .filter(|row| row.period == period)
                .map(|row| ((row.site_id, row.process_id), row.available_batches))
                .collect(),
            maintenance: state
                .maintenance_service
                .filter(|service| service.period == period)
                .map(|service| service.available_batches),
            stock: state
                .inventory
                .iter()
                .map(|row| ((row.site_id, row.good_id, row.unit_id), row.quantity))
                .collect(),
            lots_due: state
                .freight
                .iter()
                .filter(|lot| lot.stage_arrival_period == period)
                .map(|lot| {
                    (
                        lot.order_id,
                        (lot.destination_site_id, lot.good_id, lot.unit_id),
                    )
                })
                .collect(),
            plans,
            cash: economy
                .book
                .snapshot()
                .accounts
                .iter()
                .filter_map(|account| match account.id {
                    AccountId::Site(site) => Some((site, account.cash.micro_units())),
                    _ => None,
                })
                .collect(),
        }
    }

    fn stock(&self, key: StockKey) -> u128 {
        self.stock.get(&key).copied().map_or(0, u128::from)
    }
}

/// One process of the catalog, as A reads it.
struct ProcessFacts {
    site: SiteId,
    /// The output's quantity a batch, and whether it is a service.
    per_batch: u64,
    provides: bool,
    /// The process's one labor row: its unit and the hours of a batch (`L`).
    labor_unit: UnitId,
    labor: u64,
    services: Vec<InputRow>,
    goods: Vec<InputRow>,
}

/// What is read of the opening and the catalog once.
pub struct LimitFacts {
    /// Every process with its one labor row.
    processes: BTreeMap<ProcessId, ProcessFacts>,
    /// Every process's output, at its site.
    outputs: BTreeMap<ProcessId, StockKey>,
    /// The rows of the service inputs: `(buyer site, good, unit)` to the providers' sites.
    service_rows: BTreeMap<StockKey, Vec<SiteId>>,
    labels: BTreeMap<(GoodId, UnitId), String>,
    locations: BTreeMap<SiteId, String>,
    maintenance_consumer: Option<ProcessId>,
}

impl LimitFacts {
    /// Reads the catalog's processes, their inputs and labor, the service rows, the labels and the locations.
    pub fn read(opening: &EconomicOpening, catalog: &MaterialCatalog) -> Self {
        let kinds: BTreeMap<_, _> = catalog
            .commodities
            .iter()
            .map(|c| ((c.good_id, c.unit_id), c.kind))
            .collect();
        let is_service = |good: GoodId, unit: UnitId| {
            matches!(
                kinds.get(&(good, unit)),
                Some(CommodityKind::PeriodService { .. })
            )
        };
        let labor: BTreeMap<_, _> = catalog
            .labor_coefficients
            .iter()
            .map(|row| (row.process_id, (row.unit_id, row.quantity_per_batch)))
            .collect();
        let mut processes = BTreeMap::new();
        let mut outputs = BTreeMap::new();
        for output in &catalog.process_outputs {
            outputs.insert(
                output.process_id,
                (output.site_id, output.good_id, output.unit_id),
            );
            let Some((labor_unit, hours)) = labor.get(&output.process_id) else {
                continue;
            };
            processes.insert(
                output.process_id,
                ProcessFacts {
                    site: output.site_id,
                    per_batch: output.quantity_per_batch,
                    provides: is_service(output.good_id, output.unit_id),
                    labor_unit: *labor_unit,
                    labor: *hours,
                    services: Vec::new(),
                    goods: Vec::new(),
                },
            );
        }
        for input in &catalog.input_coefficients {
            if let Some(process) = processes.get_mut(&input.process_id) {
                let row = (input.good_id, input.unit_id, input.quantity_per_batch);
                if is_service(input.good_id, input.unit_id) {
                    process.services.push(row);
                } else {
                    process.goods.push(row);
                }
            }
        }
        let mut service_rows: BTreeMap<StockKey, Vec<SiteId>> = BTreeMap::new();
        for row in &catalog.service_inputs {
            service_rows
                .entry((row.buyer_site_id, row.good_id, row.unit_id))
                .or_default()
                .push(row.provider_site_id);
        }
        Self {
            processes,
            outputs,
            service_rows,
            labels: opening
                .commodity_labels
                .iter()
                .map(|r| ((r.good_id, r.unit_id), r.key.clone()))
                .collect(),
            locations: opening
                .sites
                .iter()
                .map(|s| (s.site_id, s.location.to_string()))
                .collect(),
            maintenance_consumer: catalog
                .maintenance_binding
                .as_ref()
                .map(|binding| binding.consumer_process_id),
        }
    }

    fn label(&self, good: GoodId, unit: UnitId) -> String {
        self.labels
            .get(&(good, unit))
            .cloned()
            .unwrap_or_else(|| format!("{good:?}/{unit:?}"))
    }
}

/// The first term, in decision 2's order, whose batches equal the run, and how many terms equal it.
///
/// # Errors
/// A run above its commitment, or a capacity, hours-attended or service term under the run: the count read the
/// engine wrong.
fn first_bound(run: u64, terms: &RunTerms) -> Result<(Bound, u32), String> {
    if run > terms.committed {
        return Err(format!(
            "the run of {run} batches is above the {} committed",
            terms.committed
        ));
    }
    let asserted = [
        ("capacity", Some(terms.capacity)),
        ("hours attended", terms.attended),
        ("a service input", terms.service),
    ];
    for (name, term) in asserted {
        if let Some(allows) = term.filter(|allows| *allows < run) {
            return Err(format!(
                "the term {name} allows {allows} batches, under the run of {run}"
            ));
        }
    }
    if run == terms.committed {
        return Ok((Bound::NoShort, 0));
    }
    let ordered = [
        (Bound::Capacity, Some(terms.capacity)),
        (Bound::Attended, terms.attended),
        (Bound::Service, terms.service),
        (Bound::Orders, terms.orders),
        (Bound::Goods, terms.goods),
    ];
    let equal: Vec<Bound> = ordered
        .iter()
        .filter(|(_, term)| *term == Some(run))
        .map(|(bound, _)| *bound)
        .collect();
    let ties = u32::try_from(equal.len()).map_err(|_| "more terms than a u32".to_owned())?;
    Ok(equal.first().map_or_else(
        || {
            (
                Bound::NotRead {
                    goods_under: terms.goods.is_some_and(|goods| goods < run),
                },
                0,
            )
        },
        |bound| (*bound, ties),
    ))
}

/// The short that went to the hours attended, split by amounts: the attendance plan takes what the plan left under
/// the commitment's need, the payroll's cash what was left of it up to the unfunded hours, neither the rest.
fn attended_short(short: u128, need: u128, planned: u128, unfunded: u128) -> (u128, u128, u128) {
    // The plan's part is 0 where the plan reaches the need.
    let plan = short.min(need.saturating_sub(planned));
    let rest = short - plan;
    let cash = rest.min(unfunded);
    (plan, cash, rest - cash)
}

/// The first stage at which a service input's short holds.
fn service_short(
    need: u128,
    requested: u128,
    admitted: u128,
    performed: u128,
    market_short: bool,
    provider_at_commitment: bool,
) -> ServiceShort {
    if performed < admitted {
        ServiceShort::NotPerformed
    } else if admitted < requested && market_short && provider_at_commitment {
        ServiceShort::MarketShortAtCommitment
    } else if admitted < requested && market_short {
        ServiceShort::MarketShortUnderCommitment
    } else if admitted < requested {
        ServiceShort::NotAdmitted
    } else if requested < need {
        ServiceShort::AskedUnderNeed
    } else {
        ServiceShort::NoneOfThese
    }
}

/// How many parts the short of the buyers' orders is split into (G).
const CUSTOMER_PARTS: usize = 11;
/// G's parts, in the print's order.
const NO_CLOSE_BEFORE: usize = 0;
const HOUSEHOLDS_NOT_ADMITTED: usize = 1;
const WORKPLACES_NOT_ADMITTED: usize = 2;
const HOUSEHOLDS_ASKED_LESS: usize = 3;
/// The four terms of the bound on hiring follow, in the bound's own order: capacity, inputs, money, other.
const BOUND_TERMS: usize = 4;
const BOUND_CUT_NOTHING: usize = 8;
const OTHER_BUYERS_ASKED_LESS: usize = 9;
const NO_CUSTOMER_UNDER: usize = 10;

/// How far a customer is under what it asked of the provider in the period before, in two parts: what it asked
/// now and was not admitted (up to the fall), and what it asked less. Nothing where it was admitted as much.
fn fall_parts(before: u128, requested: u128, admitted: u128) -> (u128, u128) {
    let fall = before.saturating_sub(admitted);
    let not_admitted = fall.min(requested.saturating_sub(admitted));
    (not_admitted, fall - not_admitted)
}

/// `short` dealt over `weights` in proportion, in whole numbers that sum to it: each part is the difference of
/// two running quotients rounded down. All 0 where the weights sum to 0.
fn dealt(short: u128, weights: &[u128; CUSTOMER_PARTS]) -> [u128; CUSTOMER_PARTS] {
    let mut weights = *weights;
    // Weights too large for the product are halved together (rounded down), which keeps their proportion.
    while short.checked_mul(weights.iter().sum::<u128>()).is_none() {
        for weight in &mut weights {
            *weight /= 2;
        }
    }
    let total: u128 = weights.iter().sum();
    let mut parts = [0; CUSTOMER_PARTS];
    let (mut running, mut given) = (0_u128, 0_u128);
    for (part, weight) in parts.iter_mut().zip(weights) {
        running += weight;
        let upto = (short * running).checked_div(total).unwrap_or(0);
        *part = upto - given;
        given = upto;
    }
    parts
}

/// The term of the bound on hiring that cut the most hours at a workplace, the first in the bound's order on a
/// tie, as an index from 0 (capacity, inputs, money, other); `None` where the bound cut nothing.
fn bound_term(cuts: [u128; 4]) -> Option<usize> {
    let mut most: Option<(usize, u128)> = None;
    for (term, cut) in cuts.into_iter().enumerate() {
        if cut > 0 && most.is_none_or(|(_, hours)| cut > hours) {
            most = Some((term, cut));
        }
    }
    most.map(|(term, _)| term)
}

/// What one customer asked of a provider's product in a period, and was admitted.
#[derive(Clone, Copy, Default)]
struct Asked {
    requested: u128,
    admitted: u128,
}

/// Every provider's product with its customers of one period.
type Custom = BTreeMap<StockKey, BTreeMap<AccountId, Asked>>;

fn custom_of(stepped: &BenchPeriod) -> Custom {
    let mut custom = Custom::new();
    for row in stepped
        .receipts
        .service_performance
        .iter()
        .filter(|r| r.period == stepped.period)
    {
        let asked = custom
            .entry((row.provider_site_id, row.good_id, row.unit_id))
            .or_default()
            .entry(row.buyer)
            .or_default();
        asked.requested += u128::from(row.requested_quantity);
        asked.admitted += u128::from(row.admitted_quantity);
    }
    custom
}

/// What G carries from one close to the next, and its sums over every close read.
#[derive(Default)]
pub struct Customers {
    /// The period the last close closed; 0 before the first.
    period: u64,
    /// What every customer asked and was admitted in that period.
    custom: Custom,
    /// The hours the bound on hiring cut at each workplace for the period after it, by term (capacity, inputs,
    /// money, other).
    cuts: BTreeMap<SiteId, [u128; 4]>,
    /// The parts of G over every close read, and the short they split.
    parts: [u128; CUSTOMER_PARTS],
    short: u128,
    closes: u64,
}

impl Customers {
    /// Takes a closed period: its customers and the bound's rows for the period after it.
    ///
    /// # Errors
    /// A bound row that allows more hours than it was asked.
    fn take(&mut self, stepped: &BenchPeriod, custom: Custom) -> Result<(), String> {
        self.period = stepped.period;
        self.custom = custom;
        self.cuts.clear();
        for adjustment in &stepped.adjustments {
            let AdjustmentReceipt::HiringBound(row) = adjustment else {
                continue;
            };
            let term = match row.limit {
                HiringLimit::None => continue,
                HiringLimit::Capacity => 0,
                HiringLimit::Inputs => 1,
                HiringLimit::Money => 2,
                HiringLimit::Other => 3,
            };
            let cut = row
                .asked_hours
                .checked_sub(row.bound_hours)
                .ok_or_else(|| {
                    format!(
                        "the bound of {:?} allows {} hours of the {} asked",
                        row.site_id, row.bound_hours, row.asked_hours
                    )
                })?;
            self.cuts.entry(row.site_id).or_default()[term] += u128::from(cut);
        }
        Ok(())
    }
}

/// How far a provider's nameplate fell and rose from the last close; nothing where it had none.
fn nameplate_change(last: Option<u64>, now: u64) -> (u64, u64) {
    last.map_or((0, 0), |last| {
        (last.saturating_sub(now), now.saturating_sub(last))
    })
}

/// A service's units at the buyer: asked, admitted, performed and used, over its rows of the period.
#[derive(Clone, Copy, Default)]
struct Taken {
    requested: u128,
    admitted: u128,
    performed: u128,
    used: u128,
}

/// The step's receipts, each list read once into an ordered map.
struct PeriodReads<'a> {
    /// By `(buyer site, good, unit)`.
    performed: BTreeMap<StockKey, Taken>,
    /// A service process's admitted units.
    admitted: BTreeMap<ProcessId, u128>,
    /// The sellers' markets that cleared short.
    short: BTreeSet<StockKey>,
    /// What arrived of the lots due, at their destination.
    arrived: BTreeMap<StockKey, u128>,
    /// Every process's output: batches committed and run.
    provided: BTreeMap<StockKey, (u128, u128)>,
    labor: BTreeMap<(SiteId, UnitId), &'a LaborUseReceipt>,
    /// Every provider's customers of the period.
    custom: Custom,
}

impl<'a> PeriodReads<'a> {
    fn read(limits: &LimitFacts, open: &RunOpen, stepped: &'a BenchPeriod) -> Self {
        let period = stepped.period;
        let receipts = &stepped.receipts;
        let mut performed: BTreeMap<StockKey, Taken> = BTreeMap::new();
        for row in receipts
            .service_performance
            .iter()
            .filter(|r| r.period == period)
        {
            if let AccountId::Site(site) = row.buyer {
                let taken = performed
                    .entry((site, row.good_id, row.unit_id))
                    .or_default();
                taken.requested += u128::from(row.requested_quantity);
                taken.admitted += u128::from(row.admitted_quantity);
                taken.performed += u128::from(row.performed_quantity);
                taken.used += u128::from(row.used_quantity);
            }
        }
        let mut admitted: BTreeMap<ProcessId, u128> = BTreeMap::new();
        for row in receipts
            .service_markets
            .iter()
            .filter(|r| r.period == period)
        {
            *admitted.entry(row.process_id).or_default() += u128::from(row.admitted_quantity);
        }
        let mut arrived: BTreeMap<StockKey, u128> = BTreeMap::new();
        for row in &receipts.arrivals {
            if let Some(key) = open.lots_due.get(&row.order_id) {
                *arrived.entry(*key).or_default() += u128::from(row.quantity);
            }
        }
        let mut provided: BTreeMap<StockKey, (u128, u128)> = BTreeMap::new();
        for row in &receipts.production {
            if let Some(key) = limits.outputs.get(&row.process_id) {
                let sums = provided.entry(*key).or_default();
                sums.0 += u128::from(row.planned_batches);
                sums.1 += u128::from(row.produced_batches);
            }
        }
        Self {
            performed,
            admitted,
            short: stepped
                .market_clearings
                .iter()
                .filter(|c| c.period == period)
                .map(|c| (c.site_id, c.good_id, c.unit_id))
                .collect(),
            arrived,
            provided,
            custom: custom_of(stepped),
            labor: receipts
                .labor_use
                .iter()
                .filter(|r| r.period == period)
                .map(|r| ((r.site_id, r.unit_id), r))
                .collect(),
        }
    }
}

/// One service's part of the service bucket.
#[derive(Default)]
struct ServiceSum {
    hours: u128,
    processes: u128,
    rows: u128,
    needed: u128,
    requested: u128,
    admitted: u128,
    performed: u128,
}

/// The sums of one line of A (a trade of one ownership, or all).
#[derive(Default)]
struct RunLine {
    processes: u128,
    planned: u128,
    committed: u128,
    run: u128,
    present: u128,
    planned_hours: u128,
    attended: u128,
    cash: i128,
    committed_hours: u128,
    run_hours: u128,
    short_hours: u128,
    /// Capacity, hours attended, a service input, the buyers' orders, a goods input on hand, not read.
    buckets: [u128; 6],
    /// The attendance plan, the payroll's cash, neither.
    attended_split: [u128; 3],
    /// c1 to c6.
    service_split: [u128; 6],
    service_multi: u128,
    no_row: u128,
    by_service: BTreeMap<String, ServiceSum>,
    goods_under: u128,
    ties: u128,
    /// G: the short of the buyers' orders by what its customers took less.
    customers: [u128; CUSTOMER_PARTS],
}

/// The service input that bound a run first, as it is summed.
struct ServiceRead {
    label: String,
    stage: ServiceShort,
    rows: u128,
    no_row: u128,
    needed: u128,
    taken: Taken,
}

/// One process's run, ready to be summed into its line and the line of all.
struct ProcessRun {
    key: LineKey,
    planned: u128,
    committed: u128,
    run: u128,
    labor: u128,
    present: u128,
    planned_hours: u128,
    attended: u128,
    cash: i128,
    bound: Bound,
    ties: u32,
    attended_split: (u128, u128, u128),
    service: Option<ServiceRead>,
    customers: [u128; CUSTOMER_PARTS],
}

impl RunLine {
    fn add(&mut self, run: &ProcessRun) {
        let short = (run.committed - run.run) * run.labor;
        self.processes += 1;
        self.planned += run.planned;
        self.committed += run.committed;
        self.run += run.run;
        self.present += run.present;
        self.planned_hours += run.planned_hours;
        self.attended += run.attended;
        self.cash += run.cash;
        self.committed_hours += run.committed * run.labor;
        self.run_hours += run.run * run.labor;
        self.short_hours += short;
        if let Some(bucket) = run.bound.bucket() {
            self.buckets[bucket] += short;
        }
        if run.bound == (Bound::NotRead { goods_under: true }) {
            self.goods_under += short;
        }
        if run.ties > 1 {
            self.ties += short;
        }
        self.attended_split[0] += run.attended_split.0;
        self.attended_split[1] += run.attended_split.1;
        self.attended_split[2] += run.attended_split.2;
        for (sum, part) in self.customers.iter_mut().zip(run.customers) {
            *sum += part;
        }
        if let Some(service) = &run.service {
            self.service_split[service.stage.bucket()] += short;
            if service.rows > 1 {
                self.service_multi += short;
            }
            self.no_row += service.no_row;
            let sum = self.by_service.entry(service.label.clone()).or_default();
            sum.hours += short;
            sum.processes += 1;
            sum.rows += service.rows;
            sum.needed += service.needed;
            sum.requested += service.taken.requested;
            sum.admitted += service.taken.admitted;
            sum.performed += service.taken.performed;
        }
    }

    /// Decision 3's last check: the parts add up.
    fn check_parts(&self, name: &str) -> Result<(), String> {
        let buckets: u128 = self.buckets.iter().sum();
        let attended: u128 = self.attended_split.iter().sum();
        let service: u128 = self.service_split.iter().sum();
        let by_service: u128 = self.by_service.values().map(|s| s.hours).sum();
        let customers: u128 = self.customers.iter().sum();
        let checks = [
            ("the customers' parts", customers, self.buckets[3]),
            ("the six buckets", buckets, self.short_hours),
            ("the attended split", attended, self.buckets[1]),
            ("c1 to c6", service, self.buckets[2]),
            ("the service bucket by service", by_service, self.buckets[2]),
        ];
        for (what, parts, whole) in checks {
            if parts != whole {
                return Err(format!(
                    "{name}: {what} sum to {parts} hours, not the {whole} they split"
                ));
            }
        }
        Ok(())
    }
}

/// The batches of the inputs with the fewest, and which input it is (the first of equals).
///
/// # Errors
/// An input of 0 units a batch, or batches that do not fit a `u64`.
fn fewest(
    rows: &[InputRow],
    on_hand: impl Fn(GoodId, UnitId) -> u128,
) -> Result<Option<(u64, usize)>, String> {
    let mut best: Option<(u64, usize)> = None;
    for (at, (good, unit, per_batch)) in rows.iter().enumerate() {
        let batches = on_hand(*good, *unit)
            .checked_div(u128::from(*per_batch))
            .ok_or_else(|| format!("an input row of {good:?} takes 0 units a batch"))?;
        let batches = u64::try_from(batches)
            .map_err(|_| format!("{batches} batches of {good:?} do not fit a u64"))?;
        if best.is_none_or(|(fewest, _)| batches < fewest) {
            best = Some((batches, at));
        }
    }
    Ok(best)
}

/// What one period reads, for each process.
struct PeriodRead<'a> {
    facts: &'a Facts,
    limits: &'a LimitFacts,
    open: &'a RunOpen,
    reads: PeriodReads<'a>,
    /// The last close, as G carries it.
    last: &'a Customers,
}

impl PeriodRead<'_> {
    /// The terms of one process's run and the input that set the service term.
    fn terms(
        &self,
        process: ProcessId,
        facts: &ProcessFacts,
        committed: u64,
    ) -> Result<(RunTerms, Option<usize>), String> {
        let site = facts.site;
        let mut capacity = self
            .open
            .capacities
            .get(&(site, process))
            .copied()
            .unwrap_or(0);
        if self.limits.maintenance_consumer == Some(process) {
            capacity = capacity.min(self.open.maintenance.unwrap_or(0));
        }
        let attended = self
            .reads
            .labor
            .get(&(site, facts.labor_unit))
            .map_or(0, |r| {
                u128::from(r.funded_hours) + u128::from(r.non_wage_hours)
            });
        let attended = u64::try_from(attended / u128::from(facts.labor))
            .map_err(|_| format!("the hours attended at {site:?} do not fit a u64"))?;
        let service = fewest(&facts.services, |good, unit| {
            self.open.stock((site, good, unit))
                + self
                    .reads
                    .performed
                    .get(&(site, good, unit))
                    .map_or(0, |t| t.performed)
        })?;
        let goods = fewest(&facts.goods, |good, unit| {
            self.open.stock((site, good, unit))
                + self
                    .reads
                    .arrived
                    .get(&(site, good, unit))
                    .copied()
                    .unwrap_or(0)
        })?;
        let orders = match (facts.provides, self.reads.admitted.get(&process)) {
            (true, Some(admitted)) if facts.per_batch > 0 => {
                let batches = admitted.div_ceil(u128::from(facts.per_batch));
                Some(u64::try_from(batches).map_err(|_| {
                    format!(
                        "process {process:?} was admitted {admitted} units at {} a batch: {batches} batches pass a u64",
                        facts.per_batch
                    )
                })?)
            }
            (true, Some(_)) => return Err(format!("process {process:?} puts out 0 units a batch")),
            _ => None,
        };
        let terms = RunTerms {
            committed,
            capacity,
            attended: Some(attended),
            service: service.map(|(batches, _)| batches),
            orders,
            goods: goods.map(|(batches, _)| batches),
        };
        Ok((terms, service.map(|(_, at)| at)))
    }

    /// The short of the service input that bound first, by its stage.
    fn service_read(&self, facts: &ProcessFacts, input: InputRow, committed: u128) -> ServiceRead {
        let (good, unit, per_batch) = input;
        let key = (facts.site, good, unit);
        let taken = self.reads.performed.get(&key).copied().unwrap_or_default();
        let providers = self
            .limits
            .service_rows
            .get(&key)
            .map_or(&[][..], Vec::as_slice);
        let mut short = false;
        let mut at_commitment = false;
        let (mut rows, mut no_row) = (0_u128, 0_u128);
        for provider in providers {
            rows += 1;
            let ran = self.reads.provided.get(&(*provider, good, unit));
            if ran.is_none() {
                no_row += 1;
            }
            if self.reads.short.contains(&(*provider, good, unit)) {
                short = true;
                at_commitment |= ran.is_some_and(|(planned, run)| planned == run);
            }
        }
        let needed = committed * u128::from(per_batch);
        ServiceRead {
            label: self.limits.label(good, unit),
            stage: service_short(
                needed,
                taken.requested,
                taken.admitted,
                taken.performed,
                short,
                at_commitment,
            ),
            rows,
            no_row,
            needed,
            taken,
        }
    }

    /// G: the short of a provider whose buyers' orders bound its run, dealt over what each customer took under
    /// what it asked of the provider in the period before.
    fn customers_short(&self, provider: StockKey, short: u128) -> [u128; CUSTOMER_PARTS] {
        let mut weights = [0_u128; CUSTOMER_PARTS];
        if self.last.period == 0 || self.last.period + 1 != self.open.period {
            weights[NO_CLOSE_BEFORE] = 1;
            return dealt(short, &weights);
        }
        let none = BTreeMap::new();
        let before = self.last.custom.get(&provider).unwrap_or(&none);
        let now = self.reads.custom.get(&provider).unwrap_or(&none);
        let buyers: BTreeSet<AccountId> = before.keys().chain(now.keys()).copied().collect();
        for buyer in buyers {
            let asked = now.get(&buyer).copied().unwrap_or_default();
            let (not_admitted, less) = fall_parts(
                before.get(&buyer).map_or(0, |b| b.requested),
                asked.requested,
                asked.admitted,
            );
            let (turned, fell) = match buyer {
                AccountId::Household(_) => (HOUSEHOLDS_NOT_ADMITTED, HOUSEHOLDS_ASKED_LESS),
                AccountId::Site(site) if self.facts.trade(site).is_some() => (
                    WORKPLACES_NOT_ADMITTED,
                    self.last
                        .cuts
                        .get(&site)
                        .and_then(|cuts| bound_term(*cuts))
                        .map_or(BOUND_CUT_NOTHING, |term| BOUND_TERMS + term),
                ),
                _ => (WORKPLACES_NOT_ADMITTED, OTHER_BUYERS_ASKED_LESS),
            };
            weights[turned] += not_admitted;
            weights[fell] += less;
        }
        if weights.iter().all(|weight| *weight == 0) {
            weights[NO_CUSTOMER_UNDER] = 1;
        }
        dealt(short, &weights)
    }

    /// One process's run at a county workplace, with A's checks.
    fn process_run(
        &self,
        process: ProcessId,
        planned_batches: u64,
        produced: u64,
    ) -> Result<Option<ProcessRun>, String> {
        let Some(facts) = self.limits.processes.get(&process) else {
            return Err(format!(
                "process {process:?} has no labor row in the catalog"
            ));
        };
        let site = facts.site;
        let Some(trade) = self.facts.trade(site) else {
            return Ok(None);
        };
        let opened = self.open.commitments.get(&(process, site)).copied();
        if opened != Some(planned_batches) {
            return Err(format!(
                "process {process:?} at {site:?} ran on {planned_batches} batches committed, and the open held {opened:?}"
            ));
        }
        let (terms, service_at) = self.terms(process, facts, planned_batches)?;
        let (bound, ties) = first_bound(produced, &terms)
            .map_err(|error| format!("process {process:?} at {site:?}: {error}"))?;
        let labor = u128::from(facts.labor);
        let (committed, run) = (u128::from(planned_batches), u128::from(produced));
        let receipt = self.reads.labor.get(&(site, facts.labor_unit));
        let field = |read: fn(&LaborUseReceipt) -> u64| receipt.map_or(0, |r| u128::from(read(r)));
        let attended_split = if bound == Bound::Attended {
            attended_short(
                (committed - run) * labor,
                committed * labor,
                field(|r| r.planned_hours),
                field(|r| r.unfunded_hours),
            )
        } else {
            (0, 0, 0)
        };
        let service = match (bound, service_at) {
            (Bound::Service, Some(at)) => {
                Some(self.service_read(facts, facts.services[at], committed))
            }
            _ => None,
        };
        let customers = match (bound, self.limits.outputs.get(&process)) {
            (Bound::Orders, Some(provider)) => {
                self.customers_short(*provider, (committed - run) * labor)
            }
            (Bound::Orders, None) => {
                return Err(format!("process {process:?} has no output in the catalog"))
            }
            _ => [0; CUSTOMER_PARTS],
        };
        Ok(Some(ProcessRun {
            key: (trade.to_owned(), self.facts.is_public(site)),
            planned: self.open.plans.get(&process).copied().unwrap_or(0),
            committed,
            run,
            labor,
            present: field(|r| r.available_hours),
            planned_hours: field(|r| r.planned_hours),
            attended: field(|r| r.funded_hours) + field(|r| r.non_wage_hours),
            cash: self.open.cash.get(&site).copied().unwrap_or(0),
            bound,
            ties,
            attended_split,
            service,
            customers,
        }))
    }

    /// Decision 3's third check: what a county workplace used of each service input, with its stock at the open,
    /// is what its processes ran on.
    fn check_service_use(&self, stepped: &BenchPeriod) -> Result<(), String> {
        let produced: BTreeMap<ProcessId, u128> = stepped
            .receipts
            .production
            .iter()
            .map(|r| (r.process_id, u128::from(r.produced_batches)))
            .collect();
        let mut consumed: BTreeMap<StockKey, u128> = BTreeMap::new();
        for (process, facts) in &self.limits.processes {
            if self.facts.trade(facts.site).is_none() {
                continue;
            }
            let batches = produced.get(process).copied().unwrap_or(0);
            for (good, unit, per_batch) in &facts.services {
                *consumed.entry((facts.site, *good, *unit)).or_default() +=
                    batches * u128::from(*per_batch);
            }
        }
        for (key, ran_on) in &consumed {
            let used = self.reads.performed.get(key).map_or(0, |t| t.used);
            let stock = self.open.stock(*key);
            if used + stock != *ran_on {
                return Err(format!(
                    "the service {:?} at {:?}: used {used} with {stock} at the open, and its processes ran on {ran_on}",
                    key.1, key.0
                ));
            }
        }
        Ok(())
    }
}

/// A's lines of one period: one a line key, then the line of all.
///
/// # Errors
/// A check of decision 3 that fails, with the process, the site, the term and both figures.
fn run_lines(
    read: &PeriodRead<'_>,
    stepped: &BenchPeriod,
) -> Result<(Vec<String>, [u128; CUSTOMER_PARTS]), String> {
    let period = stepped.period;
    let mut lines: BTreeMap<LineKey, RunLine> = BTreeMap::new();
    let mut all = RunLine::default();
    for row in &stepped.receipts.production {
        let Some(run) =
            read.process_run(row.process_id, row.planned_batches, row.produced_batches)?
        else {
            continue;
        };
        lines.entry(run.key.clone()).or_default().add(&run);
        all.add(&run);
    }
    read.check_service_use(stepped)?;
    let mut printed = Vec::with_capacity(lines.len() + 1);
    for ((trade, public), line) in &lines {
        let owner = if *public { "public" } else { "private" };
        let name = format!("PERIOD {period} RUN {trade} {owner}");
        line.check_parts(&name)?;
        printed.push(run_line(&name, line));
    }
    let name = format!("PERIOD {period} RUN in all");
    all.check_parts(&name)?;
    printed.push(run_line(&name, &all));
    for ((trade, public), line) in &lines {
        if line.buckets[3] > 0 {
            let owner = if *public { "public" } else { "private" };
            printed.push(customers_line(
                &format!("PERIOD {period} CUSTOMERS TOOK LESS {trade} {owner}"),
                &line.customers,
            ));
        }
    }
    printed.push(customers_line(
        &format!("PERIOD {period} CUSTOMERS TOOK LESS in all"),
        &all.customers,
    ));
    Ok((printed, all.customers))
}

/// G's line: the short of the buyers' orders and its parts.
fn customers_line(name: &str, parts: &[u128; CUSTOMER_PARTS]) -> String {
    let h = first_periods::hours;
    format!(
        "{name} (hours, millions, of the short the buyers' orders bound first): {}; no close before it {}; asked and not admitted: households {}, workplaces {}; asked less than the period before: households {}, workplaces by the term of the bound on hiring that cut them at the last close: capacity {}, inputs {}, money {}, other {}, workplaces the bound did not cut {}, buyers that are no workplace of the counties {}; no customer under the period before {}",
        h(parts.iter().sum()),
        h(parts[NO_CLOSE_BEFORE]),
        h(parts[HOUSEHOLDS_NOT_ADMITTED]),
        h(parts[WORKPLACES_NOT_ADMITTED]),
        h(parts[HOUSEHOLDS_ASKED_LESS]),
        h(parts[BOUND_TERMS]),
        h(parts[BOUND_TERMS + 1]),
        h(parts[BOUND_TERMS + 2]),
        h(parts[BOUND_TERMS + 3]),
        h(parts[BOUND_CUT_NOTHING]),
        h(parts[OTHER_BUYERS_ASKED_LESS]),
        h(parts[NO_CUSTOMER_UNDER]),
    )
}

/// G over every close read.
pub fn customers_total_line(customers: &Customers) -> String {
    let line = customers_line(
        &format!(
            "CLOSES 1 TO {} CUSTOMERS TOOK LESS in all",
            customers.closes
        ),
        &customers.parts,
    );
    format!(
        "{line}; the short it splits {}",
        first_periods::hours(customers.short)
    )
}

/// The service bucket by service, as the run line prints it.
fn by_service_text(line: &RunLine) -> String {
    let mut text = String::new();
    for (label, sum) in &line.by_service {
        // Providers a process with one decimal, rounded down.
        let tenths = (sum.rows * 10).checked_div(sum.processes).unwrap_or(0);
        let _ = write!(
            text,
            " {label} {} ({} processes, {}.{} providers a process; units needed {} requested {} admitted {} performed {})",
            first_periods::hours(sum.hours),
            sum.processes,
            tenths / 10,
            tenths % 10,
            sum.needed,
            sum.requested,
            sum.admitted,
            sum.performed,
        );
    }
    text
}

fn run_line(name: &str, line: &RunLine) -> String {
    let h = first_periods::hours;
    format!(
        "{name}: processes with a commitment {}; batches planned {} committed {} run {}; hours (millions) present {} planned {} attended {}; workplaces' cash at the open (millions of dollars) {}; hours (millions) of the batches committed {} run {} short {}; the short by what bound first (hours, millions): capacity {}, hours attended {} (of it, by amounts, the attendance plan {}, the payroll's cash {}, neither {}), a service input {} (the provider's market short and the provider at its commitment {}, the provider's market short and the provider under it {}, not admitted all it asked with no short market {}, admitted and not performed {}, asked under what the commitment needs {}, none of these {}; of it on inputs with more than one provider {}; providers with no production row {}; by service:{}), the buyers' orders {}, a goods input on hand {}, not read {} (of it a goods input read under the run {}); short at processes where more than one term equals the run {}",
        line.processes,
        line.planned,
        line.committed,
        line.run,
        h(line.present),
        h(line.planned_hours),
        h(line.attended),
        first_periods::money(line.cash),
        h(line.committed_hours),
        h(line.run_hours),
        h(line.short_hours),
        h(line.buckets[0]),
        h(line.buckets[1]),
        h(line.attended_split[0]),
        h(line.attended_split[1]),
        h(line.attended_split[2]),
        h(line.buckets[2]),
        h(line.service_split[0]),
        h(line.service_split[1]),
        h(line.service_split[2]),
        h(line.service_split[3]),
        h(line.service_split[4]),
        h(line.service_split[5]),
        h(line.service_multi),
        line.no_row,
        by_service_text(line),
        h(line.buckets[3]),
        h(line.buckets[4]),
        h(line.buckets[5]),
        h(line.goods_under),
        h(line.ties),
    )
}

/// The providers' nameplate for the state's own period: the county processes whose output is a service, each with
/// its capacity row of that period (0 where it has none).
fn nameplates(
    facts: &Facts,
    limits: &LimitFacts,
    state: &MaterialCircuitState,
) -> BTreeMap<ProcessId, u64> {
    let rows: BTreeMap<(SiteId, ProcessId), u64> = state
        .capacities
        .iter()
        .filter(|row| row.period == state.period)
        .map(|row| ((row.site_id, row.process_id), row.available_batches))
        .collect();
    limits
        .processes
        .iter()
        .filter(|(_, p)| p.provides && facts.trade(p.site).is_some())
        .map(|(process, p)| {
            (
                *process,
                rows.get(&(p.site, *process)).copied().unwrap_or(0),
            )
        })
        .collect()
}

/// D's sums of one line key.
#[derive(Default)]
struct NameplateLine {
    processes: u64,
    batches: u128,
    hours: u128,
    last_batches: u128,
    last_hours: u128,
    fell: u64,
    fell_batches: u128,
    fell_hours: u128,
    rose: u64,
}

fn nameplate_sums(
    facts: &Facts,
    limits: &LimitFacts,
    now: &BTreeMap<ProcessId, u64>,
    last: &BTreeMap<ProcessId, u64>,
) -> BTreeMap<LineKey, NameplateLine> {
    let mut lines: BTreeMap<LineKey, NameplateLine> = BTreeMap::new();
    for (process, batches) in now {
        let Some(p) = limits.processes.get(process) else {
            continue;
        };
        let Some(trade) = facts.trade(p.site) else {
            continue;
        };
        let labor = u128::from(p.labor);
        let line = lines
            .entry((trade.to_owned(), facts.is_public(p.site)))
            .or_default();
        let before = last.get(process).copied();
        let (fell, rose) = nameplate_change(before, *batches);
        line.processes += 1;
        line.batches += u128::from(*batches);
        line.hours += u128::from(*batches) * labor;
        line.last_batches += before.map_or(0, u128::from);
        line.last_hours += before.map_or(0, u128::from) * labor;
        if fell > 0 {
            line.fell += 1;
            line.fell_batches += u128::from(fell);
            line.fell_hours += u128::from(fell) * labor;
        }
        if rose > 0 {
            line.rose += 1;
        }
    }
    lines
}

/// D's lines at a close: the nameplate for the period after it against the last close's.
fn nameplate_lines(
    period: u64,
    facts: &Facts,
    limits: &LimitFacts,
    now: &BTreeMap<ProcessId, u64>,
    last: &BTreeMap<ProcessId, u64>,
) -> Vec<String> {
    let h = first_periods::hours;
    nameplate_sums(facts, limits, now, last)
        .iter()
        .map(|((trade, public), line)| {
            let owner = if *public { "public" } else { "private" };
            format!(
                "CLOSE {period} PROVIDERS' NAMEPLATE {trade} {owner}: {} processes; batches for period {} {} (hours of labor, millions, {}); at the last close {} ({}); fell at {} processes by {} batches ({}); rose at {}",
                line.processes,
                period + 1,
                line.batches,
                h(line.hours),
                line.last_batches,
                h(line.last_hours),
                line.fell,
                line.fell_batches,
                h(line.fell_hours),
                line.rose,
            )
        })
        .collect()
}

/// D before period 1: the nameplate at the open, kept in `last` for the first close.
pub fn opening_nameplate_lines(
    facts: &Facts,
    limits: &LimitFacts,
    state: &MaterialCircuitState,
    last: &mut BTreeMap<ProcessId, u64>,
) -> Vec<String> {
    let now = nameplates(facts, limits, state);
    let h = first_periods::hours;
    let lines = nameplate_sums(facts, limits, &now, &now)
        .iter()
        .map(|((trade, public), line)| {
            let owner = if *public { "public" } else { "private" };
            format!(
                "OPENING PROVIDERS' NAMEPLATE {trade} {owner}: {} processes; batches for period {} {} ({})",
                line.processes,
                state.period,
                line.batches,
                h(line.hours),
            )
        })
        .collect();
    *last = now;
    lines
}

/// One public household service the limit from suppliers cut at a close.
#[derive(Default)]
struct PublicCut {
    cut: u128,
    asked: u128,
}

/// E's lines at a close.
///
/// # Errors
/// A bound row that allows more hours than it was asked.
fn public_lines(
    facts: &Facts,
    limits: &LimitFacts,
    stepped: &BenchPeriod,
) -> Result<Vec<String>, String> {
    let period = stepped.period;
    let ours =
        |site: SiteId| facts.trade(site) == Some(HOUSEHOLD_SERVICES) && facts.is_public(site);
    let universe = limits.locations.keys().filter(|site| ours(**site)).count();
    let mut cut: BTreeMap<SiteId, PublicCut> = BTreeMap::new();
    for adjustment in &stepped.adjustments {
        let AdjustmentReceipt::HiringBound(row) = adjustment else {
            continue;
        };
        if row.limit != HiringLimit::Inputs || !ours(row.site_id) {
            continue;
        }
        let hours = row
            .asked_hours
            .checked_sub(row.bound_hours)
            .ok_or_else(|| {
                format!(
                    "the bound of {:?} allows {} hours of the {} asked",
                    row.site_id, row.bound_hours, row.asked_hours
                )
            })?;
        let entry = cut.entry(row.site_id).or_default();
        entry.cut += u128::from(hours);
        entry.asked += u128::from(row.asked_hours);
    }
    let mut puts_out: BTreeMap<SiteId, Vec<String>> = BTreeMap::new();
    for (site, good, unit) in limits.outputs.values() {
        if cut.contains_key(site) {
            puts_out
                .entry(*site)
                .or_default()
                .push(limits.label(*good, *unit));
        }
    }
    let h = first_periods::hours;
    let mut by_output: BTreeMap<&str, (u64, u128)> = BTreeMap::new();
    for (site, sums) in &cut {
        for label in puts_out.get(site).into_iter().flatten() {
            let entry = by_output.entry(label.as_str()).or_default();
            entry.0 += 1;
            entry.1 += sums.cut;
        }
    }
    let mut outputs = String::new();
    for (label, (sites, hours)) in &by_output {
        let _ = write!(outputs, " {label} {sites}/{}", h(*hours));
    }
    let total: u128 = cut.values().map(|c| c.cut).sum();
    let asked: u128 = cut.values().map(|c| c.asked).sum();
    let mut lines = vec![format!(
        "CLOSE {period} PUBLIC HOUSEHOLD SERVICES CUT BY INPUTS: {} workplaces of {universe}; cut {} of {} hours asked (millions); by what they put out:{outputs}",
        cut.len(),
        h(total),
        h(asked),
    )];
    let mut largest: Vec<(&SiteId, &PublicCut)> = cut.iter().collect();
    largest.sort_by(|a, b| b.1.cut.cmp(&a.1.cut).then(a.0.cmp(b.0)));
    for (site, sums) in largest.into_iter().take(PUBLIC_LISTED) {
        let location = limits.locations.get(site).map_or("", String::as_str);
        let labels = puts_out.get(site).map(|l| l.join(",")).unwrap_or_default();
        lines.push(format!(
            "CLOSE {period} PUBLIC HOUSEHOLD SERVICE {location}: cut {} of {}; puts out {labels}",
            h(sums.cut),
            h(sums.asked),
        ));
    }
    Ok(lines)
}

/// Reads one closed period: A with G, then D, then E at closes 2 and 8. `open` is the state at the open of the
/// period, `after` the state after the step; `last` holds the last close's nameplates and takes this close's, and
/// `customers` holds what G carries from the last close and takes this close's.
///
/// # Errors
/// A check of decision 3 that fails, or a state at the open of another period than the step's.
pub fn close(
    facts: &Facts,
    limits: &LimitFacts,
    open: &RunOpen,
    stepped: &BenchPeriod,
    after: &MaterialCircuitState,
    last: &mut BTreeMap<ProcessId, u64>,
    customers: &mut Customers,
) -> Result<Vec<String>, String> {
    let period = stepped.period;
    if open.period != period {
        return Err(format!(
            "the state at the open is of period {}, the step closed period {period}",
            open.period
        ));
    }
    let read = PeriodRead {
        facts,
        limits,
        open,
        reads: PeriodReads::read(limits, open, stepped),
        last: customers,
    };
    let (mut lines, parts) = run_lines(&read, stepped)?;
    let custom = read.reads.custom;
    for (sum, part) in customers.parts.iter_mut().zip(parts) {
        *sum += part;
        customers.short += part;
    }
    customers.closes += 1;
    customers.take(stepped, custom)?;
    let now = nameplates(facts, limits, after);
    lines.extend(nameplate_lines(period, facts, limits, &now, last));
    *last = now;
    if PUBLIC_CLOSES.contains(&period) {
        lines.extend(public_lines(facts, limits, stepped)?);
    }
    Ok(lines)
}

/// The text of the new lines for a reader of the print.
pub fn header() -> String {
    "WORK-LIMITS lines (Task 14r), printed after each close's tables and never asserted. PERIOD k RUN counts every process with a commitment at a county workplace, whether or not it ran short: the batches planned (the recurring plan at the open), committed (the commitment at the open, which the production receipt repeats) and run (the receipt's produced batches); the hours present, planned and attended (funded and non-wage) of the period's labor use at the process's site and labor unit; and the short, committed less run, in hours of the process's labor a batch, given to the first term, in this order, whose batches equal the run: capacity (the capacity row at the open, and the maintenance's batches for its consumer), hours attended (attended over the labor a batch, rounded down), a service input (stock at the open plus what was performed to the workplace, over its units a batch, rounded down, the fewest of its service inputs), the buyers' orders (a service's admitted units over its units a batch, rounded up), a goods input on hand (stock at the open plus what arrived of the lots due, the fewest of its storable inputs); a short no term equals is not read, and a short where more than one term equals the run is counted again apart, so the order decides a tie. The short of the hours attended is split by amounts: the attendance plan takes what the planned hours left under the commitment's need, the payroll's cash what is left of it up to the unfunded hours, neither the rest. The short of a service input goes to the first of: admitted and not performed; not admitted all it asked with a provider's market short and that provider at its commitment; the same with the provider under it (a provider with no production row is under it); not admitted all it asked with no short market; asked under what the commitment needs; none of these. PERIOD k CUSTOMERS TOOK LESS (the repair's first mend, PER-370) splits the short given to the buyers' orders, for each provider whose run they bound: every customer of the provider's product (a household or a workplace, from the service performance rows) is read against what it asked of that provider in the period before; how far its admitted units are under that is its fall, of which the part up to what it asked now and was not admitted is asked and not admitted, and the rest is asked less. The provider's short, in hours, is dealt over the falls of its customers in proportion, in whole hours that add up. A workplace of the counties that asked less goes to the term of the bound on hiring that cut the most hours at it at the last close (the bound's rows for this period: capacity, inputs, which is the limit from suppliers, money, other; the first in that order on a tie), or to the workplaces the bound did not cut. Period 1 has no close before it. A provider none of whose customers is under the period before is counted apart: its plan was above what it was asked. The parts add up to the short of the buyers' orders, which is asserted. CLOSE k INPUTS CUT splits (a) at the hours offered: the inputs cut is the top of the ask, and its part above the hours offered lets nobody go. CLOSE k PROVIDERS' NAMEPLATE sums, for the county processes whose output is a service, the capacity row of the next period in the state after the step (0 where there is none), the hours of labor it holds, and the same at the last close, with how many fell and by how much and how many rose. At closes 2 and 8, CLOSE k PUBLIC HOUSEHOLD SERVICES CUT BY INPUTS counts the public-owned household services whose bound row the inputs limit set, their cut and ask, by what they put out, and the ten with the largest cut; each has an inputs row, which the engine writes only for a process that is not a public provision, so none is a public provision in the engine's sense. Only A's reading of the engine is asserted: a production receipt has its commitment at the open, capacity, hours attended and a service input never allow fewer batches than were run, a workplace's service used with its stock at the open is what its processes ran on, and the parts add up.".to_owned()
}

#[cfg(test)]
mod tests {
    use super::{
        attended_short, bound_term, dealt, fall_parts, first_bound, nameplate_change,
        service_short, Bound, RunTerms, ServiceShort, CUSTOMER_PARTS,
    };

    fn terms(
        capacity: u64,
        attended: Option<u64>,
        service: Option<u64>,
        goods: Option<u64>,
    ) -> RunTerms {
        RunTerms {
            committed: 100,
            capacity,
            attended,
            service,
            orders: None,
            goods,
        }
    }

    #[test]
    fn the_run_short_goes_to_what_bound_first() {
        let cases = [
            (
                100,
                terms(100, Some(100), Some(100), None),
                Bound::NoShort,
                0,
            ),
            (60, terms(60, Some(80), Some(90), None), Bound::Capacity, 1),
            (60, terms(100, Some(60), Some(60), None), Bound::Attended, 2),
            (40, terms(100, Some(100), Some(40), None), Bound::Service, 1),
            (
                30,
                terms(100, Some(100), Some(100), Some(30)),
                Bound::Goods,
                1,
            ),
            (
                30,
                terms(100, Some(100), Some(100), Some(20)),
                Bound::NotRead { goods_under: true },
                0,
            ),
        ];
        for (run, terms, bound, ties) in cases {
            assert_eq!(
                first_bound(run, &terms),
                Ok((bound, ties)),
                "run {run} terms {terms:?}"
            );
        }
        let capacity = first_bound(50, &terms(40, None, None, None))
            .expect_err("a capacity under the run is the count's error");
        assert!(
            capacity.contains("capacity") && capacity.contains("40") && capacity.contains("50"),
            "{capacity}"
        );
        let attended = first_bound(50, &terms(100, Some(49), None, None))
            .expect_err("hours attended under the run are the count's error");
        assert!(
            attended.contains("hours attended")
                && attended.contains("49")
                && attended.contains("50"),
            "{attended}"
        );
    }

    #[test]
    fn the_attended_short_is_split_by_amounts() {
        let cases = [
            ((600, 1_000, 400, 0), (600, 0, 0)),
            ((300, 1_000, 1_000, 300), (0, 300, 0)),
            ((900, 1_000, 400, 300), (600, 300, 0)),
            ((100, 1_000, 1_000, 0), (0, 0, 100)),
            ((650, 1_000, 400, 300), (600, 50, 0)),
            ((500, 1_000, 1_200, 0), (0, 0, 500)),
        ];
        for ((short, need, planned, unfunded), expected) in cases {
            let found = attended_short(short, need, planned, unfunded);
            assert_eq!(
                found, expected,
                "short {short} need {need} planned {planned} unfunded {unfunded}"
            );
            assert_eq!(found.0 + found.1 + found.2, short);
        }
    }

    #[test]
    fn a_short_service_goes_to_its_stage() {
        let cases = [
            ((100, 100, 50, 40, false, false), ServiceShort::NotPerformed),
            (
                (100, 100, 40, 40, true, true),
                ServiceShort::MarketShortAtCommitment,
            ),
            (
                (100, 100, 40, 40, true, false),
                ServiceShort::MarketShortUnderCommitment,
            ),
            ((100, 100, 40, 40, false, false), ServiceShort::NotAdmitted),
            (
                (100, 80, 80, 80, false, false),
                ServiceShort::AskedUnderNeed,
            ),
            (
                (100, 100, 100, 100, false, false),
                ServiceShort::NoneOfThese,
            ),
        ];
        for ((need, requested, admitted, performed, short, at), expected) in cases {
            assert_eq!(
                service_short(need, requested, admitted, performed, short, at),
                expected,
                "need {need} requested {requested} admitted {admitted} performed {performed}"
            );
        }
    }

    #[test]
    fn a_customers_fall_is_split_at_what_it_asked() {
        let cases = [
            // Asked as before and admitted it all: no fall.
            ((100, 100, 100), (0, 0)),
            // Asked as before, admitted less: all of the fall was asked and not admitted.
            ((100, 100, 60), (40, 0)),
            // Asked less and admitted all of it.
            ((100, 70, 70), (0, 30)),
            // Asked less and admitted less still.
            ((100, 70, 50), (20, 30)),
            // Asked more than before: only the fall under the period before counts.
            ((100, 150, 80), (20, 0)),
            ((100, 150, 120), (0, 0)),
            // A customer that is new, and one that is gone.
            ((0, 40, 10), (0, 0)),
            ((100, 0, 0), (0, 100)),
        ];
        for ((before, requested, admitted), expected) in cases {
            assert_eq!(
                fall_parts(before, requested, admitted),
                expected,
                "before {before} requested {requested} admitted {admitted}"
            );
        }
    }

    #[test]
    fn a_short_is_dealt_in_whole_hours_that_add_up() {
        let mut weights = [0_u128; CUSTOMER_PARTS];
        assert_eq!(dealt(1_000, &weights), [0; CUSTOMER_PARTS]);
        weights[1] = 1;
        weights[4] = 1;
        weights[10] = 1;
        let thirds = dealt(100, &weights);
        assert_eq!((thirds[1], thirds[4], thirds[10]), (33, 33, 34));
        assert_eq!(thirds.iter().sum::<u128>(), 100);
        weights[4] = 0;
        weights[10] = 3;
        let quarters = dealt(10, &weights);
        assert_eq!((quarters[1], quarters[10]), (2, 8));
        // Large figures do not overflow the product of a short and a weight.
        let mut large = [0_u128; CUSTOMER_PARTS];
        large[0] = u128::from(u64::MAX);
        large[5] = u128::from(u64::MAX);
        let halves = dealt(u128::from(u64::MAX), &large);
        assert_eq!(halves.iter().sum::<u128>(), u128::from(u64::MAX));
    }

    #[test]
    fn the_bounds_term_is_the_one_that_cut_the_most() {
        assert_eq!(bound_term([0, 0, 0, 0]), None);
        assert_eq!(bound_term([0, 7, 0, 0]), Some(1));
        assert_eq!(bound_term([3, 7, 9, 1]), Some(2));
        // The first in the bound's order on a tie.
        assert_eq!(bound_term([0, 5, 5, 0]), Some(1));
    }

    #[test]
    fn a_nameplate_change_is_counted() {
        assert_eq!(nameplate_change(Some(10), 7), (3, 0));
        assert_eq!(nameplate_change(Some(7), 10), (0, 3));
        assert_eq!(nameplate_change(None, 5), (0, 0));
    }
}
