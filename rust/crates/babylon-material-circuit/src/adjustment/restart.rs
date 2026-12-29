//! An owner restarts a stopped workplace with the owner's own money (A17, A19 of ADR314; ADR318 L1), as mended in
//! round ten: the restart sits at the very end of the close, before staffing.
//!
//! In the order they act: a price that rested under one unit's cost is raised to it; every workplace counts
//! its quiet periods; a workplace that employed nobody for three quiet periods is tested on what its buyers
//! would pay and on whether the inputs of one batch can be had; its owner puts in the money from the owner's
//! own spare; and the bound of the next period is reckoned again, so that a restarted workplace may hire at
//! once. The money is capital: never paid back, never earnings. Where the policy asks (ADR380), an owner whose spare
//! covers a batch but not the whole plan puts in what it has, and the workplace restarts at that size. Where the
//! policy asks, owners then put in the wages of a workplace without cash that the restart did not test
//! (`restart_wages`), before the bound is reckoned again.

use std::collections::{BTreeMap, BTreeSet};
use std::result::Result as StdResult;

use babylon_kernel::currency::Currency;

use super::bound::{self, HiringBound};
use super::policy;
use super::receipts::{
    AdjustmentReceipt, OwnerSpareReceipt, RestartReceipt, RestartTest, RestingPriceReceipt,
    RestingPriceToCostReceipt,
};
use super::rest::{self, Product};
use super::restart_wages;
use super::standing::{RestartAsk, StopHold, WorkplaceStanding, WorkplaceStandingRow};
use crate::custom::SharedCustom;
use crate::financial::credit::Owing;
use crate::financial::hold_back;
use crate::{
    AccountId, CashTransferPurpose, CircuitAccounting, CompanyId, FinalDemandPrincipalId, GoodId,
    HistoricalCostBook, IncomeReceipt, LaborCoefficient, MaterialCatalog, MaterialCircuitError,
    MaterialCircuitState, MaterialCircuitTransition, MonetaryBook, MonetaryCircuit,
    MoneyTransferReceipt, PricePolicy, ProcessId, PublicTransferTreatment, RecurringEconomy,
    ServiceInputPolicy, SiteId, UnitId,
};

type Result<T> = StdResult<T, MaterialCircuitError>;

/// The quiet periods a workplace counts before its restart is tested.
pub const RESTART_QUIET_PERIODS: u64 = 3;

/// One line of a workplace: a product, what one batch of it costs, makes and sells for. A maker has one line, a
/// merchant one for each good it handles.
pub(super) struct Line {
    good: GoodId,
    unit: UnitId,
    /// Whether the line is a maker's: it reads every market receipt of the site and every input of its process.
    maker: bool,
    /// The units of one batch: the process's output, or one unit for a merchant.
    per_batch: u64,
    /// The batches its capacity runs: the nameplate, or without limit for a merchant.
    nameplate: u64,
    /// What one batch costs.
    cost: i128,
    /// The posted price of its product.
    price: i128,
}

/// What the test of one line found.
enum LineTest {
    /// What was turned away of it is not worth more than one batch costs.
    Idle,
    /// It pays, and its inputs cannot be had.
    Short,
    /// It pays and its inputs can be had: its plan, what one batch of it costs over the same periods, and what
    /// it would earn.
    Open { plan: i128, batch: i128, earn: i128 },
}

/// One workplace that passed the sales test, with the figures its buyer reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub(crate) site: SiteId,
    /// What the batches it would run cost over the periods of outlay.
    pub(crate) plan: i128,
    /// What it would earn in a period by the test's own figures.
    pub(crate) earn: i128,
    /// What its owner puts in: the plan less the cash it holds.
    pub(crate) money: i128,
    /// The least an owner may put in: `money`, or where owners restart in part (ADR380) what the periods of
    /// outlay of one batch of its cheapest open line cost, less the cash it holds, and never under one micro-unit.
    pub(crate) least: i128,
}

/// What the restart's test found of one workplace.
struct Tried {
    site: SiteId,
    cost: i128,
    turned: u64,
    inputs_short: bool,
    candidate: Option<Candidate>,
}

/// The money a restart puts in: the plan less the cash the workplace holds. `None` when that is nothing.
pub(crate) fn money_to_put_in(plan: i128, cash: i128) -> Option<i128> {
    let money = plan.checked_sub(cash)?;
    (money > 0).then_some(money)
}

/// The least an owner may put in where owners restart in part (ADR380): what one batch of the cheapest open line
/// costs over the periods of outlay, less the cash the workplace holds. Never nothing, because a restart moves
/// money; never over the whole money.
pub(super) fn least_to_put_in(money: i128, batch: i128, cash: i128) -> i128 {
    batch.saturating_sub(cash).max(1).min(money)
}

/// Whether a candidate's owner has a better use for its money: a company puts nothing into a plant that would earn less
/// a year on it than the policy asks, where the policy has companies hold money back (ADR464, ADR318 L1).
fn passed_over(
    candidate: &Candidate,
    owner: Option<AccountId>,
    least_bps: Option<u16>,
) -> Result<bool> {
    match (owner, least_bps) {
        (Some(AccountId::Company(_)), Some(least)) => {
            Ok(!hold_back::clears(candidate.earn, candidate.plan, least)?)
        }
        _ => Ok(false),
    }
}

/// What each candidate's owner put into it: the owner and the money, or nothing.
type Seats = BTreeMap<SiteId, Option<(AccountId, i128)>>;

/// What the plants that would pay asked of each company at this close and did not get, for its next payout. What was
/// asked at the last close is gone, so money held back is judged again each period (ADR464).
fn asks_of(
    (candidates, seat_of): (&[Candidate], &Seats),
    owner_of: impl Fn(SiteId) -> Option<AccountId>,
) -> Result<BTreeMap<CompanyId, RestartAsk>> {
    let arithmetic = MaterialCircuitError::Arithmetic;
    let mut asks = BTreeMap::<CompanyId, RestartAsk>::new();
    for candidate in candidates {
        let unpaid = !matches!(seat_of.get(&candidate.site), Some(Some(_)));
        let (true, Some(AccountId::Company(company))) = (unpaid, owner_of(candidate.site)) else {
            continue;
        };
        let ask = asks.entry(company).or_default();
        let dollars = hold_back::whole_dollars(candidate.money)?;
        ask.plants = ask.plants.checked_add(1).ok_or(arithmetic)?;
        ask.dollars = ask.dollars.checked_add(dollars).ok_or(arithmetic)?;
    }
    Ok(asks)
}

/// Write on each company's receipt what its plants took of the money it held back, and keep the rest of that money out
/// of what the owners' wages may use: it was held for stopped plants alone (ADR464).
fn settle_holds(
    adjustments: &mut [AdjustmentReceipt],
    seated: &[(SiteId, Option<(AccountId, i128)>)],
    spares: &mut BTreeMap<AccountId, i128>,
) -> Result<()> {
    let arithmetic = MaterialCircuitError::Arithmetic;
    let mut taken = BTreeMap::<AccountId, i128>::new();
    for (owner, money) in seated.iter().filter_map(|(_, seat)| *seat) {
        let sum = taken.entry(owner).or_default();
        *sum = sum.checked_add(money).ok_or(arithmetic)?;
    }
    for row in adjustments {
        let AdjustmentReceipt::HeldForRestart(row) = row else {
            continue;
        };
        let owner = AccountId::Company(row.company);
        let held = row.held.micro_units();
        let put_in = taken.get(&owner).copied().unwrap_or(0).min(held);
        row.put_in = Currency::from_micro_units(put_in);
        if let Some(spare) = spares.get_mut(&owner) {
            *spare = spare.checked_sub(held - put_in).ok_or(arithmetic)?;
        }
    }
    Ok(())
}

/// Whether the catalog has an owner restart a workplace at the size its spare pays for (ADR380).
pub(super) fn in_part(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|order| order.owners_restart_in_part)
}

/// What an owner puts in out of what is left of its spare, and takes out of it: the money asked, or all that is
/// left where that is less, or nothing where it is under the least.
pub(super) fn paid_out_of(left: &mut i128, money: i128, least: i128) -> i128 {
    if *left < least {
        return 0;
    }
    let paid = money.min(*left);
    *left -= paid;
    paid
}

/// The candidates in the order of what each would earn on the money put in, highest first; ties by site.
pub(crate) fn rank(candidates: &mut [Candidate]) {
    candidates.sort_by(|a, b| {
        let left = a.earn.checked_mul(b.plan);
        let right = b.earn.checked_mul(a.plan);
        right.cmp(&left).then(a.site.cmp(&b.site))
    });
}

/// The price a resting price is raised to: one unit's cost, rounded up to the micro-unit. `None` when the price
/// stands at it or above, or the batch makes nothing.
pub(crate) fn raised_price(batch_cost: i128, per_batch: u64, price: i128) -> Option<i128> {
    let output = i128::from(per_batch);
    if output <= 0 {
        return None;
    }
    let unit = batch_cost.checked_add(output.checked_sub(1)?)? / output;
    (price < unit).then_some(unit)
}

/// Whether a workplace is tested: it offered no hours and has been quiet long enough.
pub(crate) fn is_tested(row: &WorkplaceStandingRow, offered_hours: bool) -> bool {
    !offered_hours && row.quiet_periods >= RESTART_QUIET_PERIODS
}

/// One more close of a workplace: both counters go to 0 if it made or sold anything, else up by one.
pub(crate) fn count(row: &mut WorkplaceStandingRow, made_or_sold: bool) -> Result<()> {
    if made_or_sold {
        row.periods_since_work = 0;
        row.quiet_periods = 0;
    } else {
        row.periods_since_work = row
            .periods_since_work
            .checked_add(1)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        row.quiet_periods = row
            .quiet_periods
            .checked_add(1)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    Ok(())
}

/// Seat the candidates in order: each is bought by its owner when what is left of that owner's spare covers the
/// least it may put in; the owner puts in the money, or its spare where that is less, and it is taken out of the
/// spare. A candidate whose owner cannot pay, or that has no owner, gets `None`.
pub(crate) fn seat(
    candidates: &[Candidate],
    owner_of: impl Fn(SiteId) -> Option<AccountId>,
    spare: &mut BTreeMap<AccountId, i128>,
) -> Vec<(SiteId, Option<(AccountId, i128)>)> {
    candidates
        .iter()
        .map(|candidate| {
            let seated = owner_of(candidate.site).and_then(|owner| {
                let left = spare.get_mut(&owner)?;
                let money = paid_out_of(left, candidate.money, candidate.least);
                (money > 0).then_some((owner, money))
            });
            (candidate.site, seated)
        })
        .collect()
}

/// An owner's capital paid into a workplace at the end of a close: the money moves with its receipt, the cost
/// book carries it, and the workplace's income of the period, which the close has written by then, counts it as
/// received, so its books close on what the receipt says.
///
/// # Errors
/// A circuit refusal when the owner holds less than `money`, the book does not hold the accounts or the
/// workplace has no income receipt.
pub(crate) fn put_in(
    book: &mut MonetaryBook,
    costs: &mut HistoricalCostBook,
    income: &mut [IncomeReceipt],
    (owner, site, money): (AccountId, SiteId, i128),
) -> Result<MoneyTransferReceipt> {
    let amount = Currency::from_micro_units(money);
    income
        .iter_mut()
        .find(|row| row.account == AccountId::Site(site))
        .ok_or(MaterialCircuitError::ValuationInvariant)?
        .receive_contribution(amount)?;
    let receipt = book.transfer_cash(
        owner,
        AccountId::Site(site),
        amount,
        CashTransferPurpose::CapitalContribution,
    )?;
    costs.add_contribution(owner, site, amount)?;
    Ok(receipt)
}

pub(super) fn economy_of(
    state: &MaterialCircuitState,
) -> Result<(&MonetaryCircuit, &RecurringEconomy)> {
    match &state.accounting {
        CircuitAccounting::Monetary(economy) => economy
            .recurring
            .as_deref()
            .map(|recurring| (&**economy, recurring))
            .ok_or(MaterialCircuitError::MonetaryInvariant),
        CircuitAccounting::PhysicalControl => Err(MaterialCircuitError::MonetaryInvariant),
    }
}

/// The first row of each key, in row order: what a `find` from the start of the rows returned.
fn first_by<T, K: Ord, V>(
    rows: &[T],
    key: impl Fn(&T) -> K,
    value: impl Fn(&T) -> V,
) -> BTreeMap<K, V> {
    let mut table = BTreeMap::new();
    for row in rows {
        table.entry(key(row)).or_insert_with(|| value(row));
    }
    table
}

/// Every row of each key, in row order: what a `filter` over the rows returned.
pub(super) fn all_by<T, K: Ord, V>(
    rows: &[T],
    key: impl Fn(&T) -> K,
    value: impl Fn(&T) -> V,
) -> BTreeMap<K, Vec<V>> {
    let mut table: BTreeMap<K, Vec<V>> = BTreeMap::new();
    for row in rows {
        table.entry(key(row)).or_default().push(value(row));
    }
    table
}

/// The rows of a table at a key, or none.
pub(super) fn rows_at<'a, K: Ord, V>(table: &'a BTreeMap<K, Vec<V>>, key: &K) -> &'a [V] {
    table.get(key).map_or(&[], Vec::as_slice)
}

/// The checked sum of quantities.
fn total<'a>(mut quantities: impl Iterator<Item = &'a u64>) -> Result<u64> {
    quantities
        .try_fold(0_u64, |sum, quantity| sum.checked_add(*quantity))
        .ok_or(MaterialCircuitError::Arithmetic)
}

/// What the restart reads of the offers, as they stand when the tables are made.
struct OfferTables {
    /// The price of the first offer of each product.
    first: BTreeMap<Product, i128>,
    /// The highest price among the offers of each product.
    own_top: BTreeMap<Product, i128>,
    /// The highest price of each good among all its sellers.
    top: BTreeMap<(GoodId, UnitId), i128>,
    /// The lowest `maximum` among the offers of each product whose pricing has a range.
    ceiling: BTreeMap<Product, i128>,
}

impl OfferTables {
    fn of(recurring: &RecurringEconomy) -> Self {
        let mut tables = Self {
            first: BTreeMap::new(),
            own_top: BTreeMap::new(),
            top: BTreeMap::new(),
            ceiling: BTreeMap::new(),
        };
        for offer in &recurring.offers {
            let price = offer.unit_price.micro_units();
            let product = (offer.site_id, offer.good_id, offer.unit_id);
            tables.first.entry(product).or_insert(price);
            let own = tables.own_top.entry(product).or_insert(price);
            *own = (*own).max(price);
            let top = tables
                .top
                .entry((offer.good_id, offer.unit_id))
                .or_insert(price);
            *top = (*top).max(price);
            if let PricePolicy::ServiceResponsive { maximum, .. }
            | PricePolicy::Responsive { maximum, .. } = offer.pricing
            {
                let ceiling = tables
                    .ceiling
                    .entry(product)
                    .or_insert(maximum.micro_units());
                *ceiling = (*ceiling).min(maximum.micro_units());
            }
        }
        tables
    }
}

/// What the restart reads of the catalog and of the recurring economy's policies: they stand through the close.
pub(super) struct PlantTables {
    /// The process of the first production policy of each site.
    pub(super) process_at: BTreeMap<SiteId, ProcessId>,
    /// The batches planned by the first production policy of each process.
    planned: BTreeMap<ProcessId, u64>,
    /// The hours of one batch of each process, row by row.
    labor: BTreeMap<ProcessId, Vec<u64>>,
    /// The input coefficients of each process: good, unit and units a batch.
    pub(super) inputs: BTreeMap<ProcessId, Vec<(GoodId, UnitId, u64)>>,
    /// The handling coefficients of each site: good, unit and hours a unit.
    handling: BTreeMap<SiteId, Vec<(GoodId, UnitId, u64, u64)>>,
    /// The rows of the service inputs of each (buyer, good, unit), one a provider, in provider order.
    provider: BTreeMap<Product, Vec<ServiceInputPolicy>>,
    /// The supplier of the first replenishment row of each (buyer, good, unit).
    supplier: BTreeMap<Product, SiteId>,
    /// The suppliers of every replenishment row of each (buyer, good, unit), in the rows' order; where restocking
    /// asks the soonest maker first, then the makers of its supply ways.
    suppliers: BTreeMap<Product, Vec<SiteId>>,
    /// Whether the test of inputs reads every supplier (`restart_reads_every_supplier`).
    every_supplier: bool,
    /// Whether a supplier counts for the machines it does not plan to use
    /// (`restart_counts_orders_and_idle_machines`).
    idle_machines: bool,
    /// Whether an input nobody offers costs nothing (`restart_prices_unoffered_input_free`).
    unoffered_free: bool,
    /// The first output of each process: good, unit and units a batch.
    output_of_process: BTreeMap<ProcessId, (GoodId, UnitId, u64)>,
    /// The outputs of each (site, good, unit): process and units a batch.
    outputs: BTreeMap<Product, Vec<(ProcessId, u64)>>,
    /// The retailer of the first purchase policy of each (principal, good, unit).
    retailer: BTreeMap<(FinalDemandPrincipalId, GoodId, UnitId), SiteId>,
}

impl PlantTables {
    /// The tables of a catalog and a recurring economy, with `labour` the catalog's labour rows at the steps their
    /// processes stand at (PER-388).
    fn of(
        catalog: &MaterialCatalog,
        recurring: &RecurringEconomy,
        labour: &[LaborCoefficient],
    ) -> Self {
        let policy = catalog.market_clearing.as_ref();
        let mut suppliers = all_by(
            &recurring.replenishment,
            |row| (row.buyer_site_id, row.good_id, row.unit_id),
            |row| row.supplier_site_id,
        );
        // Restocking may ask any maker the buyer has a way to for what its own do not send (ADR392 B13).
        if policy.is_some_and(|policy| policy.restock_soonest_maker_first) {
            for way in &catalog.supplier_routes {
                let product = (way.buyer_site_id, way.good_id, way.unit_id);
                if let Some(makers) = suppliers.get_mut(&product) {
                    makers.push(way.supplier_site_id);
                }
            }
        }
        Self {
            suppliers,
            every_supplier: policy.is_some_and(|policy| policy.restart_reads_every_supplier),
            idle_machines: policy
                .is_some_and(|policy| policy.restart_counts_orders_and_idle_machines),
            unoffered_free: policy.is_some_and(|policy| policy.restart_prices_unoffered_input_free),
            process_at: first_by(
                &recurring.production,
                |row| row.site_id,
                |row| row.process_id,
            ),
            planned: first_by(
                &recurring.production,
                |row| row.process_id,
                |row| row.planned_batches,
            ),
            labor: all_by(labour, |row| row.process_id, |row| row.quantity_per_batch),
            inputs: all_by(
                &catalog.input_coefficients,
                |row| row.process_id,
                |row| (row.good_id, row.unit_id, row.quantity_per_batch),
            ),
            handling: all_by(
                &catalog.handling_coefficients,
                |row| row.site_id,
                |row| (row.good_id, row.unit_id, row.hours_per_unit, row.units),
            ),
            provider: all_by(
                &catalog.service_inputs,
                |row| (row.buyer_site_id, row.good_id, row.unit_id),
                Clone::clone,
            ),
            supplier: first_by(
                &recurring.replenishment,
                |row| (row.buyer_site_id, row.good_id, row.unit_id),
                |row| row.supplier_site_id,
            ),
            output_of_process: first_by(
                &catalog.process_outputs,
                |row| row.process_id,
                |row| (row.good_id, row.unit_id, row.quantity_per_batch),
            ),
            outputs: all_by(
                &catalog.process_outputs,
                |row| (row.site_id, row.good_id, row.unit_id),
                |row| (row.process_id, row.quantity_per_batch),
            ),
            retailer: first_by(
                &recurring.household_purchases,
                |row| (row.principal_id, row.good_id, row.unit_id),
                |row| row.retailer_site_id,
            ),
        }
    }
}

/// What the restart reads of the period's receipts, row by row in the order they stand.
struct PeriodTables {
    /// What each seller's markets wanted at the quote and sold: the good, the unit and both quantities of each
    /// clearing.
    clearings: BTreeMap<SiteId, Vec<(GoodId, UnitId, u64, u64)>>,
    /// The units each supplier's local transfers moved.
    shipped_by: BTreeMap<SiteId, Vec<u64>>,
    /// The units each buyer's local transfers took in.
    received_by: BTreeMap<SiteId, Vec<u64>>,
    /// The units each retailer's local fulfillments handed over.
    retailed_by: BTreeMap<SiteId, Vec<u64>>,
    /// The units each site's service markets performed.
    performed_by: BTreeMap<SiteId, Vec<u64>>,
    /// The production receipts of each site: process and batches made.
    made_by: BTreeMap<SiteId, Vec<(ProcessId, u64)>>,
    /// The batches made, by process.
    batches_of: BTreeMap<ProcessId, Vec<u64>>,
    /// What each provider performed of a service, by buyer.
    served: BTreeMap<Product, Vec<(AccountId, u64)>>,
    /// What each supplier's local transfers moved of a product, by buyer's site.
    sent: BTreeMap<Product, Vec<(SiteId, u64)>>,
    /// What each retailer's local fulfillments handed over of a product.
    retailed: BTreeMap<Product, Vec<u64>>,
    /// What each household requires of a good or a service, goods first.
    wanted: BTreeMap<FinalDemandPrincipalId, Vec<(GoodId, UnitId, u64)>>,
}

impl PeriodTables {
    fn of(transition: &MaterialCircuitTransition) -> Self {
        let mut wanted = all_by(
            &transition.household_consumption,
            |row| row.principal_id,
            |row| (row.good_id, row.unit_id, row.required_quantity),
        );
        for row in &transition.household_services {
            wanted.entry(row.principal_id).or_default().push((
                row.good_id,
                row.unit_id,
                row.required_quantity,
            ));
        }
        Self {
            clearings: all_by(
                &transition.market_clearings,
                |row| row.site_id,
                |row| {
                    (
                        row.good_id,
                        row.unit_id,
                        row.demand_at_quote,
                        row.sold_quantity,
                    )
                },
            ),
            shipped_by: all_by(
                &transition.local_transfers,
                |row| row.supplier_site_id,
                |row| row.quantity,
            ),
            received_by: all_by(
                &transition.local_transfers,
                |row| row.buyer_site_id,
                |row| row.quantity,
            ),
            retailed_by: all_by(
                &transition.local_fulfillments,
                |row| row.retailer_site_id,
                |row| row.quantity,
            ),
            performed_by: all_by(
                &transition.service_markets,
                |row| row.site_id,
                |row| row.performed_quantity,
            ),
            made_by: all_by(
                &transition.production,
                |row| row.site_id,
                |row| (row.process_id, row.produced_batches),
            ),
            batches_of: all_by(
                &transition.production,
                |row| row.process_id,
                |row| row.produced_batches,
            ),
            served: all_by(
                &transition.service_performance,
                |row| (row.provider_site_id, row.good_id, row.unit_id),
                |row| (row.buyer, row.performed_quantity),
            ),
            sent: all_by(
                &transition.local_transfers,
                |row| (row.supplier_site_id, row.good_id, row.unit_id),
                |row| (row.buyer_site_id, row.quantity),
            ),
            retailed: all_by(
                &transition.local_fulfillments,
                |row| (row.retailer_site_id, row.good_id, row.unit_id),
                |row| row.quantity,
            ),
            wanted,
        }
    }
}

/// What buyers have on order with each maker and it has not sent, beyond the stock it holds of the product; empty
/// where the policy does not ask the restart to count orders (`restart_counts_orders_and_idle_machines`).
fn orders_it_cannot_fill(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    held: &BTreeMap<Product, u64>,
) -> Result<BTreeMap<Product, u64>> {
    let mut waiting: BTreeMap<Product, u64> = BTreeMap::new();
    let asked = catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.restart_counts_orders_and_idle_machines);
    if !asked {
        return Ok(waiting);
    }
    for order in &state.orders {
        let unsent = order
            .ordered
            .checked_sub(order.shipped)
            .ok_or(MaterialCircuitError::OrderInvariant)?;
        let units = waiting
            .entry((order.supplier_site_id, order.good_id, order.unit_id))
            .or_insert(0);
        *units = units
            .checked_add(unsent)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    for (product, units) in &mut waiting {
        *units = units.saturating_sub(held.get(product).copied().unwrap_or(0));
    }
    Ok(waiting)
}

/// What the restart reads of the state's own books: they stand through the restart.
pub(super) struct LedgerTables {
    /// The units each site holds of each product.
    pub(super) held: BTreeMap<Product, u64>,
    /// The units of each product its buyers have on order and its stock does not cover
    /// (`restart_counts_orders_and_idle_machines`).
    waiting: BTreeMap<Product, u64>,
    /// The holder of the first ownership claim of each workplace.
    holder: BTreeMap<SiteId, AccountId>,
    /// The sites named as recipients of an operating grant by some public allocation.
    granted: BTreeSet<SiteId>,
    /// The largest `Wage` rate of each site's employment terms.
    rate: BTreeMap<SiteId, i128>,
    /// The sites whose people made available any hours in the closing period.
    hours: BTreeSet<SiteId>,
}

impl LedgerTables {
    fn of(
        catalog: &MaterialCatalog,
        state: &MaterialCircuitState,
        economy: &MonetaryCircuit,
    ) -> Result<Self> {
        let mut held: BTreeMap<Product, u64> = BTreeMap::new();
        for row in &state.inventory {
            let units = held
                .entry((row.site_id, row.good_id, row.unit_id))
                .or_insert(0);
            *units = units.saturating_add(row.quantity);
        }
        let mut rate: BTreeMap<SiteId, i128> = BTreeMap::new();
        for ((site, _), wage) in crate::recurring::spare_money::wages(economy, state.period)? {
            let largest = rate.entry(site).or_insert(0);
            *largest = (*largest).max(wage);
        }
        Ok(Self {
            waiting: orders_it_cannot_fill(catalog, state, &held)?,
            held,
            holder: first_by(
                &economy.financial.ownership,
                |claim| claim.issuer_site_id,
                |claim| claim.beneficiary,
            ),
            granted: economy
                .financial
                .public_allocations
                .iter()
                .filter(|row| row.treatment == PublicTransferTreatment::ProviderOperatingGrant)
                .filter_map(|row| match row.recipient {
                    AccountId::Site(site) => Some(site),
                    _ => None,
                })
                .collect(),
            rate,
            hours: rest::sites_with_hours(state),
        })
    }
}

/// Everything the restart reads from a long list, indexed once: each table keeps the rows as the old read found
/// them, the first row of a key where the read took the first and every row of a key, in row order, where it
/// summed. It is made before the restart's first read, and the offers are made again when a price was raised;
/// nothing else the restart reads is changed before the last test of a workplace.
pub(super) struct CloseTables {
    offers: OfferTables,
    /// What each buyer pays its own suppliers for a unit of each input, at the prices they post.
    paid: BTreeMap<Product, i128>,
    pub(super) plant: PlantTables,
    period: PeriodTables,
    pub(super) ledger: LedgerTables,
    /// What each workplace owes on bills.
    pub(super) owing: Owing,
}

impl CloseTables {
    fn build(catalog: &MaterialCatalog, transition: &MaterialCircuitTransition) -> Result<Self> {
        let (economy, recurring) = economy_of(&transition.state)?;
        Ok(Self {
            offers: OfferTables::of(recurring),
            paid: crate::equipment::need::input_prices(catalog, &transition.state)?,
            plant: PlantTables::of(
                catalog,
                recurring,
                &crate::technique::labour_rows(catalog, &transition.state)?,
            ),
            period: PeriodTables::of(transition),
            ledger: LedgerTables::of(catalog, &transition.state, economy)?,
            owing: Owing::of(&economy.financial.bills)?,
        })
    }

    /// The posted price of a product: its first offer.
    fn posted(&self, site: SiteId, good: GoodId, unit: UnitId) -> Option<i128> {
        self.offers.first.get(&(site, good, unit)).copied()
    }

    /// The holder of a workplace's ownership claim: the first claim of the state's rows.
    pub(super) fn holder_of(&self, site: SiteId) -> Option<AccountId> {
        self.ledger.holder.get(&site).copied()
    }
}

/// The largest `Wage` rate of a site's employment terms.
fn rate_of(tables: &CloseTables, site: SiteId) -> i128 {
    tables.ledger.rate.get(&site).copied().unwrap_or(0)
}

/// One batch's cost of a maker: its hours at `rate`, each service at its providers' shared price, and each good
/// at what its own suppliers ask of it. A good the maker has no priced supplier of is reckoned at the highest
/// price anyone posts.
///
/// # Errors
/// `Arithmetic`.
fn maker_cost(
    tables: &CloseTables,
    site: SiteId,
    process: ProcessId,
    rate: i128,
) -> Result<Option<i128>> {
    let arithmetic = MaterialCircuitError::Arithmetic;
    let plant = &tables.plant;
    let hours = total(rows_at(&plant.labor, &process).iter())?;
    let mut cost = i128::from(hours).checked_mul(rate).ok_or(arithmetic)?;
    for &(good, unit, per_batch) in rows_at(&plant.inputs, &process) {
        let rows = rows_at(&plant.provider, &(site, good, unit));
        let price = if rows.is_empty() {
            let top = tables
                .paid
                .get(&(site, good, unit))
                .or_else(|| tables.offers.top.get(&(good, unit)))
                .copied();
            // An input nobody offers and the workplace does not restock is priced at nothing where asked.
            let unoffered = plant.unoffered_free
                && top.is_none()
                && !plant.supplier.contains_key(&(site, good, unit));
            if unoffered {
                Some(0)
            } else {
                top
            }
        } else {
            let mut prices = Vec::with_capacity(rows.len());
            for row in rows {
                let own = (row.provider_site_id, good, unit);
                let Some(&top) = tables.offers.own_top.get(&own) else {
                    return Ok(None);
                };
                prices.push(top);
            }
            let rows: Vec<&ServiceInputPolicy> = rows.iter().collect();
            Some(crate::services::shared_price(&rows, &prices)?)
        };
        let Some(price) = price else {
            return Ok(None);
        };
        cost = i128::from(per_batch)
            .checked_mul(price)
            .and_then(|inputs| cost.checked_add(inputs))
            .ok_or(arithmetic)?;
    }
    Ok(Some(cost))
}

/// The lines of a workplace. A maker has one, read as it always was: its process's first output, the units of
/// one batch, its nameplate, one batch's cost and its posted price. A merchant has one for each of its handling
/// rows, in the rows' order: the row's good, one unit a batch, no nameplate, the cost of one unit (the row's hours
/// a unit at the site's rate plus the posted price of that good at its supplier) and the site's posted price of
/// that good. A row without a supplier, a price at the supplier or an offer of the site has no line.
///
/// # Errors
/// `Arithmetic`, or the refusal of the capacity reading.
fn lines_of(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    tables: &CloseTables,
    site: SiteId,
    next_period: u64,
) -> Result<Vec<Line>> {
    let plant = &tables.plant;
    let rate = rate_of(tables, site);
    if let Some(&process) = plant.process_at.get(&site) {
        let Some(cost) = maker_cost(tables, site, process, rate)? else {
            return Ok(vec![]);
        };
        let Some(&(good, unit, per_batch)) = plant.output_of_process.get(&process) else {
            return Ok(vec![]);
        };
        let nameplate =
            crate::capacity::process_available(catalog, state, process, site, next_period)?;
        return Ok(tables
            .posted(site, good, unit)
            .map(|price| Line {
                good,
                unit,
                maker: true,
                per_batch,
                nameplate,
                cost,
                price,
            })
            .into_iter()
            .collect());
    }
    let mut lines = Vec::new();
    for &(good, unit, hours_per_unit, units) in rows_at(&plant.handling, &site) {
        let Some(supplied) = plant
            .supplier
            .get(&(site, good, unit))
            .and_then(|supplier| tables.posted(*supplier, good, unit))
        else {
            continue;
        };
        let Some(price) = tables.posted(site, good, unit) else {
            continue;
        };
        let Some(cost) = crate::transition::merchant_admission::handling_cost_per_unit(
            hours_per_unit,
            units,
            rate,
        )
        .ok()
        .and_then(|handling| handling.checked_add(supplied)) else {
            continue;
        };
        lines.push(Line {
            good,
            unit,
            maker: false,
            per_batch: 1,
            nameplate: u64::MAX,
            cost,
            price,
        });
    }
    Ok(lines)
}

/// The product a workplace makes or handles, as `output_of` reads it: the first output of its process, or the
/// first good a merchant handles.
pub(super) fn product_of(tables: &CloseTables, site: SiteId) -> Option<(GoodId, UnitId)> {
    let plant = &tables.plant;
    if let Some(process) = plant.process_at.get(&site) {
        return plant
            .output_of_process
            .get(process)
            .map(|&(good, unit, _)| (good, unit));
    }
    rows_at(&plant.handling, &site)
        .first()
        .map(|&(good, unit, ..)| (good, unit))
}

/// Every workplace the rules count: the sites of the employment terms, in site order.
fn workplaces(state: &MaterialCircuitState) -> Result<BTreeSet<SiteId>> {
    let (economy, _) = economy_of(state)?;
    Ok(economy.employment.iter().map(|row| row.site_id).collect())
}

/// Step (b): a price that rested at this close and stands under one unit's cost is raised to that cost, or to
/// the lowest ceiling of that product's offers when that is lower; a provider funded by a grant is left alone.
/// A resting price is a seller's price of one product: each line of a site whose product is itself named by a
/// resting-price receipt is raised, in the sites' order and the lines' order, and only that product's rows are
/// written. The period's price and service market receipts of the product get the new price, and each raise has
/// a receipt that names the product. Whether any price moved.
fn raise_resting_prices(
    catalog: &MaterialCatalog,
    transition: &mut MaterialCircuitTransition,
    tables: &CloseTables,
) -> Result<bool> {
    let rested: BTreeSet<Product> = transition
        .adjustments
        .iter()
        .filter_map(|row| match row {
            AdjustmentReceipt::RestingPrice(RestingPriceReceipt {
                site_id,
                good_id,
                unit_id,
                ..
            }) => Some((*site_id, *good_id, *unit_id)),
            _ => None,
        })
        .collect();
    let sites: BTreeSet<SiteId> = rested.iter().map(|&(site, _, _)| site).collect();
    let closing = transition.state.period;
    let next_period = closing
        .checked_add(1)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let mut lifts = Vec::new();
    for site in sites {
        if tables.ledger.granted.contains(&site) {
            continue;
        }
        let lines = lines_of(catalog, &transition.state, tables, site, next_period)?;
        for line in lines {
            let product = (site, line.good, line.unit);
            if !rested.contains(&product) {
                continue;
            }
            if let Some(unit) = raised_price(line.cost, line.per_batch, line.price) {
                let unit = tables
                    .offers
                    .ceiling
                    .get(&product)
                    .map_or(unit, |ceiling| unit.min(*ceiling));
                if unit > line.price {
                    lifts.push((product, line.price, unit));
                }
            }
        }
    }
    apply_lifts(transition, &lifts, closing);
    Ok(!lifts.is_empty())
}

/// Write each raise: the offers of the product, the period's price and service market receipts of the product,
/// and the raise's own receipt, in the order of the lifts. The rows of each site are found once; the site's
/// other goods keep their prices.
fn apply_lifts(
    transition: &mut MaterialCircuitTransition,
    lifts: &[(Product, i128, i128)],
    closing: u64,
) {
    if lifts.is_empty() {
        return;
    }
    let at_offers = match &transition.state.accounting {
        CircuitAccounting::Monetary(economy) => economy
            .recurring
            .as_deref()
            .map_or_else(BTreeMap::new, |recurring| {
                positions(&recurring.offers, |row| row.site_id)
            }),
        CircuitAccounting::PhysicalControl => BTreeMap::new(),
    };
    let at_prices = positions(&transition.prices, |row| row.site_id);
    let at_markets = positions(&transition.service_markets, |row| row.site_id);
    for &((site, good, unit_of), old, unit) in lifts {
        let raised = Currency::from_micro_units(unit);
        if let CircuitAccounting::Monetary(economy) = &mut transition.state.accounting {
            if let Some(recurring) = economy.recurring.as_mut() {
                for &at in rows_at(&at_offers, &site) {
                    let offer = &mut recurring.offers[at];
                    if (offer.good_id, offer.unit_id) == (good, unit_of) {
                        offer.unit_price = raised;
                    }
                }
            }
        }
        for &at in rows_at(&at_prices, &site) {
            let row = &mut transition.prices[at];
            if (row.good_id, row.unit_id) == (good, unit_of) {
                row.next_price = raised;
            }
        }
        for &at in rows_at(&at_markets, &site) {
            let row = &mut transition.service_markets[at];
            if (row.good_id, row.unit_id) == (good, unit_of) {
                row.next_price = raised;
            }
        }
        transition
            .adjustments
            .push(AdjustmentReceipt::RestingPriceToCost(
                RestingPriceToCostReceipt {
                    period: closing,
                    site_id: site,
                    good_id: good,
                    unit_id: unit_of,
                    old: Currency::from_micro_units(old),
                    raised,
                },
            ));
    }
}

/// The positions of the rows of each site, in row order.
fn positions<T>(rows: &[T], site: impl Fn(&T) -> SiteId) -> BTreeMap<SiteId, Vec<usize>> {
    let mut table: BTreeMap<SiteId, Vec<usize>> = BTreeMap::new();
    for (at, row) in rows.iter().enumerate() {
        table.entry(site(row)).or_default().push(at);
    }
    table
}

/// What a workplace sold and made in the closing period, as the prototype read them: it made or sold anything
/// when it sold something, or it has a recurring production row and made or took in something.
fn made_or_sold(tables: &CloseTables, site: SiteId) -> Result<bool> {
    let arithmetic = MaterialCircuitError::Arithmetic;
    let period = &tables.period;
    let sold = total(
        rows_at(&period.shipped_by, &site)
            .iter()
            .chain(rows_at(&period.retailed_by, &site))
            .chain(rows_at(&period.performed_by, &site)),
    )?;
    if sold > 0 {
        return Ok(true);
    }
    if !tables.plant.process_at.contains_key(&site) {
        return Ok(false);
    }
    let mut made = 0_u64;
    for &(process, batches) in rows_at(&period.made_by, &site) {
        let per_batch = tables
            .plant
            .output_of_process
            .get(&process)
            .ok_or(MaterialCircuitError::ProcessInvariant)?
            .2;
        made = batches.checked_mul(per_batch).ok_or(arithmetic)?;
    }
    let taken = total(rows_at(&period.received_by, &site).iter())?;
    Ok(made.checked_add(taken).ok_or(arithmetic)? > 0)
}

/// What a household requires at the posted prices: each product of `wanted` at its retailer. A key with share
/// rows (C1) is dealt over its sellers by `custom`'s weights and each part is priced at its own seller's posted
/// price, floors plus largest remainder; every other key is priced at its first retailer, as before. A part of
/// 0 units asks no price.
fn household_need(
    custom: &SharedCustom,
    principal: FinalDemandPrincipalId,
    wanted: &[(GoodId, UnitId, u64)],
    first_retailer: impl Fn(&(FinalDemandPrincipalId, GoodId, UnitId)) -> Option<SiteId>,
    posted: impl Fn(SiteId, GoodId, UnitId) -> Option<i128>,
) -> Result<i128> {
    let arithmetic = MaterialCircuitError::Arithmetic;
    let mut need = 0_i128;
    for &(good, unit, quantity) in wanted {
        let key = (principal, good, unit);
        let shared = custom.is_shared(&key);
        let parts = if shared {
            custom.parts(&key, quantity)?
        } else if let Some(retailer) = first_retailer(&key) {
            vec![(retailer, quantity)]
        } else {
            continue;
        };
        for (seller, part) in parts {
            if part == 0 && shared {
                continue;
            }
            let price =
                posted(seller, good, unit).ok_or(MaterialCircuitError::PurchaseInvariant)?;
            need = i128::from(part)
                .checked_mul(price)
                .and_then(|cost| need.checked_add(cost))
                .ok_or(arithmetic)?;
        }
    }
    Ok(need)
}

/// An owner's money beyond one period of its own need at the posted prices: its cash less the goods and
/// services its household requires. Each owner of a workplace, in account order.
fn owner_spares(
    transition: &MaterialCircuitTransition,
    tables: &CloseTables,
    custom: &SharedCustom,
) -> Result<BTreeMap<AccountId, i128>> {
    let arithmetic = MaterialCircuitError::Arithmetic;
    let (economy, _) = economy_of(&transition.state)?;
    let mut spares = BTreeMap::new();
    for owner in economy.financial.ownership.iter().map(|c| c.beneficiary) {
        let cash = economy.book.cash(owner)?.micro_units();
        let mut need = 0_i128;
        if let AccountId::Household(principal) = owner {
            need = household_need(
                custom,
                principal,
                rows_at(&tables.period.wanted, &principal),
                |key| tables.plant.retailer.get(key).copied(),
                |site, good, unit| tables.posted(site, good, unit),
            )?;
        }
        spares.insert(owner, cash.checked_sub(need).ok_or(arithmetic)?);
    }
    Ok(spares)
}

/// What one batch of a line needs: a maker's inputs, or one unit of a merchant's own good.
fn needs_of(tables: &CloseTables, site: SiteId, line: &Line) -> Vec<(GoodId, UnitId, u64)> {
    let plant = &tables.plant;
    match plant.process_at.get(&site) {
        Some(process) if line.maker => rows_at(&plant.inputs, process)
            .iter()
            .filter(|row| row.2 > 0)
            .copied()
            .collect(),
        _ => vec![(line.good, line.unit, 1)],
    }
}

/// Whether `needs`, the inputs of one batch of a line of `site`, can be had at this close: it holds each, or each
/// it lacks is made by a supplier that employs people and made it in the period that closed, and that the bound
/// of this close lets it buy: what the supplier plans to make for the next period (capped at nameplate and at its
/// own bound; where the policy counts idle machines, what they could make too) less what its other buyers took,
/// within the policy's caps for a service.
fn inputs_can_be_had(
    catalog: &MaterialCatalog,
    transition: &MaterialCircuitTransition,
    tables: &CloseTables,
    bound: &HiringBound,
    site: SiteId,
    needs: Vec<(GoodId, UnitId, u64)>,
) -> Result<bool> {
    for (good, unit, per_batch) in needs {
        let have = tables
            .ledger
            .held
            .get(&(site, good, unit))
            .copied()
            .unwrap_or(0);
        if have >= per_batch {
            continue;
        }
        let service = crate::services::is_service(catalog, good, unit);
        let every = tables.plant.every_supplier;
        let rows = supplier_rows(catalog, tables, site, good, unit);
        if rows.is_empty() {
            return Ok(false);
        }
        let mut available = Vec::with_capacity(rows.len());
        for &(supplier, limit) in &rows {
            let planned = planned_by(catalog, transition, tables, bound, supplier, (good, unit))?;
            let made = match planned {
                Some(planned) => {
                    let others = taken_by_others(tables, service, supplier, site, (good, unit))?;
                    planned.saturating_sub(others)
                }
                // Where every supplier is read, one that does not make the input counts for its stock alone.
                None if every => 0,
                None => return Ok(false),
            };
            let stock = if every && !service {
                let product = (supplier, good, unit);
                tables.ledger.held.get(&product).copied().unwrap_or(0)
            } else {
                0
            };
            available.push(made.saturating_add(stock).min(limit));
        }
        let for_me = if service {
            let policies: Vec<&ServiceInputPolicy> =
                rows_at(&tables.plant.provider, &(site, good, unit))
                    .iter()
                    .collect();
            crate::services::shared_availability(&policies, &available)?
        } else if every {
            available
                .iter()
                .fold(0_u64, |sum, units| sum.saturating_add(*units))
        } else {
            available[0]
        };
        if for_me < per_batch.saturating_sub(have) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Who supplies `good` to `site`, and the most it may buy from them in a period: for a service one entry a row
/// of its policy, in provider order; for a good its first replenishment row's supplier, or the supplier of each
/// of its replenishment rows where the restart reads every supplier.
fn supplier_rows(
    catalog: &MaterialCatalog,
    tables: &CloseTables,
    site: SiteId,
    good: GoodId,
    unit: UnitId,
) -> Vec<(SiteId, u64)> {
    if crate::services::is_service(catalog, good, unit) {
        // Where inputs follow the labour employed (PER-379) a row caps nothing.
        let uncapped = crate::services::follows_labour(catalog);
        rows_at(&tables.plant.provider, &(site, good, unit))
            .iter()
            .map(|row| {
                let most = if uncapped {
                    u64::MAX
                } else {
                    row.quantity_per_period.min(row.maximum_purchase)
                };
                (row.provider_site_id, most)
            })
            .collect()
    } else if tables.plant.every_supplier {
        let mut seen = BTreeSet::new();
        rows_at(&tables.plant.suppliers, &(site, good, unit))
            .iter()
            .filter(|supplier| seen.insert(**supplier))
            .map(|supplier| (*supplier, u64::MAX))
            .collect()
    } else {
        tables
            .plant
            .supplier
            .get(&(site, good, unit))
            .map(|supplier| (*supplier, u64::MAX))
            .into_iter()
            .collect()
    }
}

/// The batches a supplier counts for: its plan, within its machines and within `own`, what the bound of this close
/// leaves of it. A plan follows what was sold, so it leaves nothing for a buyer that was shut. With `idle_machines` a
/// supplier whose plan the bound leaves whole lacks nothing but buyers and counts for all its machines run; one whose
/// plan is cut is short itself.
fn batches_it_could_run(idle_machines: bool, nameplate: u64, plan: u64, own: Option<u64>) -> u64 {
    let planned = plan.min(nameplate);
    let left = own.map_or(planned, |own| planned.min(own));
    if idle_machines && left == planned {
        nameplate
    } else {
        left
    }
}

/// What a supplier plans to make of a product for the next period, or could with the machines it has where the
/// policy counts them, when it works and made the product in the period that closed; `None` when it does not.
fn planned_by(
    catalog: &MaterialCatalog,
    transition: &MaterialCircuitTransition,
    tables: &CloseTables,
    bound: &HiringBound,
    supplier: SiteId,
    (good, unit): (GoodId, UnitId),
) -> Result<Option<u64>> {
    let state = &transition.state;
    let outputs = rows_at(&tables.plant.outputs, &(supplier, good, unit));
    let mut counted = BTreeSet::new();
    let mut made_last = 0_u64;
    for &(process, _) in outputs {
        if counted.insert(process) {
            made_last = rows_at(&tables.period.batches_of, &process)
                .iter()
                .try_fold(made_last, |sum, batches| sum.checked_add(*batches))
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
    }
    if !tables.ledger.hours.contains(&supplier) || made_last == 0 {
        return Ok(None);
    }
    let mut planned = 0_u64;
    for &(process, per_batch) in outputs {
        let nameplate = crate::capacity::process_available(
            catalog,
            state,
            process,
            supplier,
            bound.next_period,
        )?;
        let plan = tables.plant.planned.get(&process).copied().unwrap_or(0);
        let own = bound.process.get(&process).map(|&(own, _)| own);
        let batches = batches_it_could_run(tables.plant.idle_machines, nameplate, plan, own);
        planned = batches
            .checked_mul(per_batch)
            .and_then(|made| planned.checked_add(made))
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    Ok(Some(planned))
}

/// What a supplier's other buyers took of a product in the period that closed: a service it performed for
/// buyers other than `site`, or goods it sold to other buyers and to households.
fn taken_by_others(
    tables: &CloseTables,
    service: bool,
    supplier: SiteId,
    site: SiteId,
    (good, unit): (GoodId, UnitId),
) -> Result<u64> {
    let product = (supplier, good, unit);
    let period = &tables.period;
    let taken: Vec<u64> = if service {
        rows_at(&period.served, &product)
            .iter()
            .filter(|(buyer, _)| *buyer != AccountId::Site(site))
            .map(|(_, quantity)| *quantity)
            .collect()
    } else {
        rows_at(&period.sent, &product)
            .iter()
            .filter(|(buyer, _)| *buyer != site)
            .map(|(_, quantity)| *quantity)
            .chain(rows_at(&period.retailed, &product).iter().copied())
            .collect()
    };
    total(taken.iter())
}

/// What was turned away of a line: a maker's, every market receipt of the site; a merchant's, those of its own
/// good. The quantity each market wanted at the quote less what it sold. Of a maker, also what its buyers have on
/// order that its stock does not cover, where the restart counts orders.
pub(super) fn turned_of(tables: &CloseTables, site: SiteId, line: Option<&Line>) -> Result<u64> {
    let waiting = product_of(tables, site)
        .filter(|_| tables.plant.process_at.contains_key(&site))
        .and_then(|(good, unit)| tables.ledger.waiting.get(&(site, good, unit)))
        .copied()
        .unwrap_or(0);
    rows_at(&tables.period.clearings, &site)
        .iter()
        .filter(|&&(good, unit, _, _)| {
            line.is_none_or(|line| line.maker || (line.good, line.unit) == (good, unit))
        })
        .try_fold(waiting, |sum, &(_, _, demand, sold)| {
            let short = demand.checked_sub(sold)?;
            sum.checked_add(short)
        })
        .ok_or(MaterialCircuitError::Arithmetic)
}

/// The test of one line: what its buyers could pay for at its price and were not sold, up to one batch, must be
/// worth more than one batch costs, and the inputs of one batch must be had. An open line plans batches (what was
/// turned away over a batch's output, at least one, at most its nameplate) for the periods of outlay.
fn try_line(
    catalog: &MaterialCatalog,
    transition: &MaterialCircuitTransition,
    tables: &CloseTables,
    bound: &HiringBound,
    site: SiteId,
    line: &Line,
    outlay_periods: u64,
) -> Result<LineTest> {
    let arithmetic = MaterialCircuitError::Arithmetic;
    let turned = turned_of(tables, site, Some(line))?;
    let revenue = i128::from(turned.min(line.per_batch))
        .checked_mul(line.price)
        .ok_or(arithmetic)?;
    if revenue <= line.cost {
        return Ok(LineTest::Idle);
    }
    let needs = needs_of(tables, site, line);
    if !inputs_can_be_had(catalog, transition, tables, bound, site, needs)? {
        return Ok(LineTest::Short);
    }
    let batches = (turned / line.per_batch).min(line.nameplate).max(1);
    let made = i128::from(line.per_batch)
        .checked_mul(i128::from(batches))
        .ok_or(arithmetic)?;
    let earn = i128::from(turned)
        .min(made)
        .checked_mul(line.price)
        .and_then(|sales| {
            i128::from(batches)
                .checked_mul(line.cost)
                .and_then(|spent| sales.checked_sub(spent))
        })
        .ok_or(arithmetic)?;
    let batch = line
        .cost
        .checked_mul(i128::from(outlay_periods))
        .ok_or(arithmetic)?;
    let plan = i128::from(batches).checked_mul(batch).ok_or(arithmetic)?;
    Ok(LineTest::Open { plan, batch, earn })
}

/// The test of one stopped workplace, line by line. No line pays: it fails. Lines pay and none is open: it fails
/// with the inputs short. Else its plan and its earnings are the sums over its open lines.
fn try_site(
    catalog: &MaterialCatalog,
    transition: &MaterialCircuitTransition,
    tables: &CloseTables,
    bound: &HiringBound,
    site: SiteId,
    outlay_periods: u64,
) -> Result<Option<Tried>> {
    let arithmetic = MaterialCircuitError::Arithmetic;
    let (economy, _) = economy_of(&transition.state)?;
    let lines = lines_of(catalog, &transition.state, tables, site, bound.next_period)?;
    if lines.is_empty() {
        return Ok(None);
    }
    let mut cost = 0_i128;
    for line in &lines {
        cost = cost.checked_add(line.cost).ok_or(arithmetic)?;
    }
    let mut tried = Tried {
        site,
        cost,
        turned: turned_of(tables, site, None)?,
        inputs_short: false,
        candidate: None,
    };
    let (mut plan, mut earn) = (0_i128, 0_i128);
    let (mut pays, mut cheapest) = (false, None::<i128>);
    for line in &lines {
        match try_line(
            catalog,
            transition,
            tables,
            bound,
            site,
            line,
            outlay_periods,
        )? {
            LineTest::Idle => {}
            LineTest::Short => pays = true,
            LineTest::Open {
                plan: spent,
                batch,
                earn: gain,
            } => {
                pays = true;
                cheapest = Some(cheapest.map_or(batch, |least| least.min(batch)));
                plan = plan.checked_add(spent).ok_or(arithmetic)?;
                earn = earn.checked_add(gain).ok_or(arithmetic)?;
            }
        }
    }
    let Some(batch) = cheapest else {
        tried.inputs_short = pays;
        return Ok(Some(tried));
    };
    let in_part = in_part(catalog);
    let cash = economy.book.cash(AccountId::Site(site))?.micro_units();
    // The next open pays the workplace's bills before its wages, so the owner's money must carry both (ADR398).
    let cash = tables.owing.after_bills(site, cash);
    tried.candidate = money_to_put_in(plan, cash).map(|money| Candidate {
        site,
        plan,
        earn,
        money,
        least: if in_part {
            least_to_put_in(money, batch, cash)
        } else {
            money
        },
    });
    Ok(Some(tried))
}

/// The restart at the very end of the close, before staffing; the module's note says the order. The caller has
/// the catalog's own word that it asks for the restart; `standing` is the closed period's own and `bound` the
/// bound reckoned at this close. `custom` is the period's shared custom as it opened, before attendance was
/// funded: its weights are the ones the households' parts were dealt by.
///
/// # Errors
/// `MarketClearingInvariant` when the catalog does not ask for the restart; a circuit refusal for arithmetic,
/// a missing price or a transfer the book refuses.
pub(crate) fn restart_stopped(
    catalog: &MaterialCatalog,
    transition: &mut MaterialCircuitTransition,
    standing: &mut WorkplaceStanding,
    bound: &mut HiringBound,
    (next_period, custom): (u64, &SharedCustom),
) -> Result<()> {
    let outlay_periods = catalog
        .market_clearing
        .as_ref()
        .and_then(|order| policy::restart_outlay_periods(&order.adjustments))
        .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
    if bound.next_period != next_period {
        return Err(MaterialCircuitError::MonetaryInvariant);
    }
    let mut tables = CloseTables::build(catalog, transition)?;
    let mut moved = raise_resting_prices(catalog, transition, &tables)?;
    if moved {
        // The raise wrote the offers' prices: every other table stands as the close left it.
        let (_, recurring) = economy_of(&transition.state)?;
        tables.offers = OfferTables::of(recurring);
        tables.paid = crate::equipment::need::input_prices(catalog, &transition.state)?;
    }
    let sites = workplaces(&transition.state)?;
    // A workplace whose people withheld hours this period is not counted quiet or busy (PF2): its count stays.
    let struck = crate::orders::withheld_by_site(&transition.orders)?;
    for site in &sites {
        if struck.get(site).is_some_and(|hours| *hours > 0) {
            continue;
        }
        let did = made_or_sold(&tables, *site)?;
        count(standing.row_mut(*site), did)?;
    }
    let period = transition.state.period;
    // A shared key's need is priced at each of its sellers by the weights the period opened with (`custom`).
    let mut spares = owner_spares(transition, &tables, custom)?;
    transition
        .adjustments
        .extend(spares.iter().map(|(owner, spare)| {
            AdjustmentReceipt::OwnerSpare(OwnerSpareReceipt {
                period,
                owner: *owner,
                spare: Currency::from_micro_units(*spare),
            })
        }));
    let tried = test_sites(
        (catalog, &tables),
        transition,
        (&sites, standing, bound),
        outlay_periods,
    )?;
    let least_bps = hold_back::least_return(catalog);
    let mut candidates = Vec::new();
    for candidate in tried.iter().filter_map(|row| row.candidate) {
        if !passed_over(&candidate, tables.holder_of(candidate.site), least_bps)? {
            candidates.push(candidate);
        }
    }
    rank(&mut candidates);
    let seated = seat(&candidates, |site| tables.holder_of(site), &mut spares);
    let seat_of: Seats = first_by(&seated, |(site, _)| *site, |(_, seat)| *seat);
    if least_bps.is_some() {
        let asks = asks_of((&candidates, &seat_of), |site| tables.holder_of(site))?;
        *standing = std::mem::take(standing).with_restart_asks(asks);
        settle_holds(&mut transition.adjustments, &seated, &mut spares)?;
    }
    let receipts = settle_tests(
        transition,
        standing,
        (&tried, &tables),
        &seat_of,
        &mut moved,
    )?;
    transition.adjustments.extend(receipts);
    if restart_wages::asked(catalog) {
        let tested: BTreeSet<SiteId> = tried.iter().map(|row| row.site).collect();
        moved |= restart_wages::put_in_wages(
            catalog,
            transition,
            (&tables, bound),
            (&sites, &tested),
            &mut spares,
        )?;
    }
    if moved {
        bound_again(catalog, transition, bound)?;
    }
    Ok(())
}

/// The restart's test of every workplace that is stopped and tested; a provider of a service that the market
/// shares is not tested: it lives on its public body's money.
fn test_sites(
    (catalog, tables): (&MaterialCatalog, &CloseTables),
    transition: &mut MaterialCircuitTransition,
    (sites, standing, bound): (&BTreeSet<SiteId>, &WorkplaceStanding, &mut HiringBound),
    outlay_periods: u64,
) -> Result<Vec<Tried>> {
    let mut tried = Vec::new();
    for site in sites {
        // The test of standing comes first, so the product is read only for a tested workplace.
        let skipped = !is_tested(&standing.row_of(*site), tables.ledger.hours.contains(site))
            || product_of(tables, *site)
                .is_some_and(|(good, unit)| policy::is_shared_service(catalog, good, unit));
        if !skipped {
            tried.extend(try_site(
                catalog,
                transition,
                tables,
                bound,
                *site,
                outlay_periods,
            )?);
        }
    }
    Ok(tried)
}

/// What each tested workplace's restart came to: the owner's money put in for a seated candidate, the standing
/// freed, and one receipt a workplace tried. `moved` is set when any money went in.
fn settle_tests(
    transition: &mut MaterialCircuitTransition,
    standing: &mut WorkplaceStanding,
    (tried, tables): (&[Tried], &CloseTables),
    seat_of: &Seats,
    moved: &mut bool,
) -> Result<Vec<AdjustmentReceipt>> {
    let period = transition.state.period;
    let mut receipts = Vec::new();
    for row in tried {
        let (test, owner, money) = match seat_of.get(&row.site) {
            _ if row.candidate.is_none() => (RestartTest::Failed, None, 0),
            Some(Some((owner, money))) => (RestartTest::Restarted, Some(*owner), *money),
            _ => (RestartTest::NoBuyer, tables.holder_of(row.site), 0),
        };
        if test == RestartTest::Restarted {
            *moved = true;
            let Some(owner) = owner else { continue };
            let CircuitAccounting::Monetary(economy) = &mut transition.state.accounting else {
                return Err(MaterialCircuitError::MonetaryInvariant);
            };
            let transfer = put_in(
                &mut economy.book,
                &mut economy.costs,
                &mut transition.income,
                (owner, row.site, money),
            )?;
            transition.money_transfers.push(transfer);
            let kept = standing.row_mut(row.site);
            kept.hold = StopHold::Free;
            kept.quiet_periods = 0;
        }
        receipts.push(AdjustmentReceipt::Restart(RestartReceipt {
            period,
            site_id: row.site,
            test,
            inputs_short: row.inputs_short,
            owner,
            money: Currency::from_micro_units(money),
            batch_cost: Currency::from_micro_units(row.cost),
            turned: row.turned,
        }));
    }
    Ok(receipts)
}

/// Reckon the bound of the next period again from the state as it now stands, and put its receipts where the
/// earlier ones stood.
fn bound_again(
    catalog: &MaterialCatalog,
    transition: &mut MaterialCircuitTransition,
    bound: &mut HiringBound,
) -> Result<()> {
    let again = bound::rebound(
        catalog,
        &mut transition.state,
        bound,
        &transition.orders,
        &transition.service_performance,
        transition.maintenance.as_ref(),
    )?;
    let at = transition
        .adjustments
        .iter()
        .position(|row| matches!(row, AdjustmentReceipt::HiringBound(_)))
        .unwrap_or(transition.adjustments.len());
    transition
        .adjustments
        .retain(|row| !matches!(row, AdjustmentReceipt::HiringBound(_)));
    let at = at.min(transition.adjustments.len());
    let rows = again
        .rows
        .iter()
        .cloned()
        .map(AdjustmentReceipt::HiringBound);
    transition.adjustments.splice(at..at, rows);
    *bound = again;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        CashAccount, FinalDemandPrincipalId, HeldForRestartReceipt, IncomeStatement,
        MoneyTransferPurpose,
    };

    fn site(byte: u8) -> SiteId {
        SiteId::from_bytes([byte; 32])
    }

    fn dollars(whole: i128) -> i128 {
        whole * 1_000_000
    }

    fn candidate(byte: u8, plan: i128, earn: i128, money: i128) -> Candidate {
        Candidate {
            site: site(byte),
            plan: dollars(plan),
            earn: dollars(earn),
            money: dollars(money),
            least: dollars(money),
        }
    }

    #[test]
    fn an_owner_s_need_is_priced_at_each_seller_by_its_part() -> Result<()> {
        let principal = FinalDemandPrincipalId::from_bytes([7; 32]);
        let (care, unit) = (GoodId::from_bytes([2; 32]), UnitId::from_bytes([1; 32]));
        let posted = |seller: SiteId, _: GoodId, _: UnitId| match seller {
            s if s == site(1) => Some(dollars(10)),
            s if s == site(2) => Some(dollars(12)),
            _ => None,
        };
        let wanted = [(care, unit, 10)];
        // Two rows, parts 6 and 4 at $10 and $12: $60 + $48, where the first row alone priced $100.
        let shared = SharedCustom::with_rows(BTreeMap::from([(
            (principal, care, unit),
            vec![(site(1), 6), (site(2), 4)],
        )]));
        let need = household_need(&shared, principal, &wanted, |_| Some(site(1)), posted)?;
        assert_eq!(need, dollars(108));
        // A seller whose weight is 0 is asked nothing and needs no posted price.
        let shut = SharedCustom::with_rows(BTreeMap::from([(
            (principal, care, unit),
            vec![(site(1), 5), (site(3), 0)],
        )]));
        assert_eq!(
            household_need(&shut, principal, &wanted, |_| Some(site(1)), posted)?,
            dollars(100)
        );
        // One row a product: the first retailer, as today.
        let none = SharedCustom::default();
        assert_eq!(
            household_need(&none, principal, &wanted, |_| Some(site(1)), posted)?,
            dollars(100)
        );
        Ok(())
    }

    #[test]
    fn a_restart_that_puts_in_nothing_is_refused() {
        assert_eq!(money_to_put_in(dollars(40), dollars(40)), None);
        assert_eq!(money_to_put_in(dollars(40), dollars(41)), None);
        assert_eq!(money_to_put_in(dollars(40), dollars(39)), Some(dollars(1)));
    }

    #[test]
    fn candidates_rank_by_earn_over_plan() {
        // Earn $10 on a plan of $100 against earn $3 on a plan of $20: the second first.
        let mut candidates = [candidate(1, 100, 10, 50), candidate(2, 20, 3, 10)];
        rank(&mut candidates);
        assert_eq!(candidates[0].site, site(2));
        // Equal ratios: the lower site first.
        let mut candidates = [candidate(9, 100, 10, 50), candidate(4, 50, 5, 25)];
        rank(&mut candidates);
        assert_eq!(candidates[0].site, site(4));
    }

    #[test]
    fn a_resting_price_under_cost_is_raised_to_it() {
        assert_eq!(raised_price(dollars(23), 1, dollars(12)), Some(dollars(23)));
        assert_eq!(raised_price(dollars(23), 1, dollars(30)), None);
        // $230 over 9 units is $25.555555..., rounded up to the micro-unit.
        assert_eq!(raised_price(dollars(230), 9, dollars(12)), Some(25_555_556));
        assert_eq!(raised_price(dollars(23), 1, dollars(23)), None);
    }

    #[test]
    fn an_owner_puts_in_only_its_own_spare() {
        let owner = AccountId::Household(FinalDemandPrincipalId::from_bytes([7; 32]));
        let candidates = [candidate(1, 80, 20, 40), candidate(2, 80, 10, 40)];
        let mut spare = BTreeMap::from([(owner, dollars(50))]);
        let seated = seat(&candidates, |_| Some(owner), &mut spare);
        assert_eq!(
            seated,
            vec![(site(1), Some((owner, dollars(40)))), (site(2), None)]
        );
        assert_eq!(spare[&owner], dollars(10));
        // A workplace with no owner has no buyer.
        let mut spare = BTreeMap::from([(owner, dollars(500))]);
        assert_eq!(seat(&candidates, |_| None, &mut spare)[0], (site(1), None));
    }

    #[test]
    fn an_owner_restarts_the_part_its_spare_covers() {
        let owner = AccountId::Household(FinalDemandPrincipalId::from_bytes([7; 32]));
        // $40 would run every batch turned away, and $5 one batch: the first gets its whole plan, the second the
        // $10 that is left, and nothing is left for the third.
        let candidates = [1, 2, 3].map(|byte| Candidate {
            least: dollars(5),
            ..candidate(byte, 80, 20, 40)
        });
        let mut spare = BTreeMap::from([(owner, dollars(50))]);
        assert_eq!(
            seat(&candidates, |_| Some(owner), &mut spare),
            vec![
                (site(1), Some((owner, dollars(40)))),
                (site(2), Some((owner, dollars(10)))),
                (site(3), None),
            ]
        );
        assert_eq!(spare[&owner], 0);
        // A spare under one batch's outlay restarts nothing, and stays with its owner.
        let mut spare = BTreeMap::from([(owner, dollars(4))]);
        assert_eq!(
            seat(&candidates[..1], |_| Some(owner), &mut spare),
            vec![(site(1), None)]
        );
        assert_eq!(spare[&owner], dollars(4));
    }

    #[test]
    fn an_owner_pays_the_money_or_what_is_left_or_nothing() {
        let mut left = 50;
        assert_eq!(paid_out_of(&mut left, 40, 5), 40);
        assert_eq!(paid_out_of(&mut left, 40, 5), 10);
        assert_eq!((paid_out_of(&mut left, 40, 5), left), (0, 0));
        // All or nothing where the least is the money.
        let mut left = 39;
        assert_eq!((paid_out_of(&mut left, 40, 40), left), (0, 39));
    }

    #[test]
    fn the_least_an_owner_puts_in_is_one_batch_s_outlay_less_the_cash_held() {
        assert_eq!(
            least_to_put_in(dollars(40), dollars(8), dollars(3)),
            dollars(5)
        );
        // Cash that covers a batch already still leaves something to put in, or the restart moves no money.
        assert_eq!(least_to_put_in(dollars(40), dollars(8), dollars(9)), 1);
        // One batch is the whole plan: the least is the money.
        assert_eq!(
            least_to_put_in(dollars(5), dollars(8), dollars(3)),
            dollars(5)
        );
    }

    #[test]
    fn the_restart_moves_money_with_a_receipt() -> Result<()> {
        let owner = AccountId::Household(FinalDemandPrincipalId::from_bytes([7; 32]));
        let workplace = site(3);
        let mut book = MonetaryBook::open(vec![
            CashAccount {
                id: owner,
                cash: Currency::from_micro_units(dollars(100)),
            },
            CashAccount {
                id: AccountId::Site(workplace),
                cash: Currency::from_micro_units(dollars(15)),
            },
        ])?;
        let mut costs = HistoricalCostBook::open(&book, vec![], vec![], vec![], vec![])?;
        let before = book.total_cash_and_reserves()?;
        let zero = Currency::from_micro_units(0);
        let mut income = vec![IncomeReceipt {
            account: AccountId::Site(workplace),
            period: 1,
            opening_capital: Currency::from_micro_units(dollars(15)),
            opening_retained_earnings: zero,
            opening_contributed_capital: zero,
            contributions_received: zero,
            closing_contributed_capital: zero,
            distributions_paid: zero,
            statement: IncomeStatement::empty(),
            net_income: zero,
            closing_retained_earnings: zero,
        }];
        assert_eq!(
            put_in(
                &mut book,
                &mut costs,
                &mut [],
                (owner, workplace, dollars(25))
            ),
            Err(MaterialCircuitError::ValuationInvariant),
            "a workplace without an income receipt is no place for capital"
        );
        let receipt = put_in(
            &mut book,
            &mut costs,
            &mut income,
            (owner, workplace, dollars(25)),
        )?;
        income[0].validate()?;
        assert_eq!(income[0].contributions_received.micro_units(), dollars(25));
        assert_eq!(receipt.credit.delta.micro_units(), dollars(25));
        assert_eq!(receipt.debit.delta.micro_units(), -dollars(25));
        assert_eq!(book.cash(owner)?.micro_units(), dollars(75));
        assert_eq!(
            book.cash(AccountId::Site(workplace))?.micro_units(),
            dollars(40)
        );
        assert_eq!(book.total_cash_and_reserves()?, before);
        let snapshot = costs.snapshot();
        assert_eq!(snapshot.equity.len(), 1);
        assert_eq!(snapshot.equity[0].amount.micro_units(), dollars(25));
        let capital = snapshot
            .accounts
            .iter()
            .find(|row| row.account == AccountId::Site(workplace))
            .map(|row| row.contributed_capital.micro_units());
        assert_eq!(capital, Some(dollars(25)));
        Ok(())
    }

    #[test]
    fn a_workplace_is_tested_at_its_third_quiet_close() -> Result<()> {
        let mut row = WorkplaceStandingRow::new(site(1));
        for close in 1..=4_u64 {
            count(&mut row, false)?;
            assert_eq!(
                is_tested(&row, false),
                close >= RESTART_QUIET_PERIODS,
                "close {close}"
            );
        }
        // One that offers hours is never tested; one that made or sold starts counting again.
        assert!(!is_tested(&row, true));
        count(&mut row, true)?;
        assert_eq!((row.periods_since_work, row.quiet_periods), (0, 0));
        Ok(())
    }

    /// The size test of the restart. A world of thousands of stopped workplaces, each tested at one close.
    mod size {
        use super::*;
        use babylon_kernel::economic_location::EconomicLocation;

        use crate::{
            AdjustmentRule, AidBook, CapacityReservations, CapacitySupply, CommodityDefinition,
            CommodityKind, CorridorId, EmploymentTerms, FinancialInstitutions,
            GoodsPriceCostEvidence, HouseholdTimeAccounting, LaborCompensation, LogisticsNodeId,
            MarketClearingPolicy, MarketClearingReceipt, MarketMoment, MaterialCatalogDefinition,
            MemberLaborCapacityRow, MerchantHandling, MerchantHandlingCoefficient, MerchantRole,
            MonetaryBook, OrderAccessMode, OrderId, OwnershipClaim, PriceDecision, PriceReceipt,
            ReplenishmentPolicy, RouteId, SellerOffer, ServiceStage, SiteLogisticsNode,
            StaffingMemberId, SupplierRoute, SupplierTransport,
        };

        const STOPPED: u32 = 2_500;

        /// A workplace of the fixture, its id made from a `u32`.
        fn workplace(number: u32) -> SiteId {
            let mut bytes = [7_u8; 32];
            bytes[..4].copy_from_slice(&number.to_le_bytes());
            SiteId::from_bytes(bytes)
        }

        fn good() -> GoodId {
            GoodId::from_bytes([2; 32])
        }

        fn unit() -> UnitId {
            UnitId::from_bytes([1; 32])
        }

        fn hours() -> UnitId {
            UnitId::from_bytes([3; 32])
        }

        fn location() -> EconomicLocation {
            "county:26163"
                .parse()
                .expect("the authored literal parses as the declared type")
        }

        /// The catalog: `count` merchants, each handling one good at one hour a unit.
        #[allow(clippy::too_many_lines, reason = "a fixture builds its whole catalog")]
        fn catalog(count: u32) -> MaterialCatalog {
            let sites: Vec<SiteId> = (1..=count).map(workplace).collect();
            MaterialCatalog::try_new(MaterialCatalogDefinition {
                company_portfolios: None,
                company_payouts: vec![],
                capacity_policy: CapacitySupply::FiniteSchedule,
                site_logistics_nodes: sites
                    .iter()
                    .map(|site| SiteLogisticsNode {
                        site_id: *site,
                        node_id: LogisticsNodeId::from_bytes(site.as_bytes()),
                    })
                    .collect(),
                process_outputs: vec![],
                input_coefficients: vec![],
                labor_coefficients: vec![],
                commodities: vec![CommodityDefinition {
                    good_id: good(),
                    unit_id: unit(),
                    kind: CommodityKind::Storable { grams_per_unit: 1 },
                }],
                supplier_routes: vec![],
                route_stages: vec![],
                merchants: sites
                    .iter()
                    .map(|site| MerchantHandling {
                        site_id: *site,
                        location: location(),
                        role: MerchantRole::Retail,
                        capacity_id: CorridorId::from_bytes(site.as_bytes()),
                        labor_unit_id: hours(),
                    })
                    .collect(),
                handling_coefficients: sites
                    .iter()
                    .map(|site| MerchantHandlingCoefficient {
                        site_id: *site,
                        good_id: good(),
                        unit_id: unit(),
                        hours_per_unit: 1,
                        units: 1,
                    })
                    .collect(),
                maintenance_binding: None,
                aid_mandates: vec![],
                household_time_policy: vec![],
                service_inputs: vec![],
                household_needs: vec![],
                market_clearing: Some(MarketClearingPolicy {
                    paying_order: vec![(good(), unit())],
                    household_wants: vec![],
                    plans_from_spare_money: false,
                    service_inputs_from_the_market: false,
                    equipment_from_free_cash: false,
                    equipment_from_any_maker: false,
                    inputs_follow_labour: false,
                    equipment_paid_at_delivery: false,
                    equipment_without_opening_ceiling: false,
                    equipment_from_realized_surplus: false,
                    public_budgets_follow_receipts: false,
                    equipment_advance_at_order: false,
                    households_budget_each_need: false,
                    equipment_fund_before_payout: false,
                    restock_moves_to_other_makers: false,
                    restock_soonest_maker_first: false,
                    public_budgets_spend_idle_cash: false,
                    restart_reads_every_supplier: false,
                    restart_counts_orders_and_idle_machines: false,
                    company_restart_return_bps: None,
                    restart_prices_unoffered_input_free: false,
                    owners_put_in_wages: false,
                    equipment_on_order_at_opening: false,
                    merchants_plan_room: false,
                    merchants_plan_held_back: false,
                    equipment_ordered_ahead: false,
                    mechanize_on_reinvest: false,
                    mechanization: Vec::new(),
                    mechanization_industries: Vec::new(),
                    services_follow_hours_worked: false,
                    hiring_reads_refused_services: false,
                    services_serve_workplaces_first: false,
                    bills_between_businesses: false,
                    limits_share_the_margin: false,
                    restock_by_shares: false,
                    employers_move_pay: false,
                    makers_close_the_gap_in_parts: false,
                    owners_restart_in_part: false,
                    public_grants_cover_shortfalls: false,
                    payouts_without_period_cap: false,
                    equipment_fund_counts_savings: false,
                    households_budget_each_want: false,
                    households_limit_each_unit: false,
                    hands_go_where_they_pay: false,
                    equipment_soonest_maker_first: false,
                    growth_out_of_surplus: None,
                    public_debt: None,
                    household_shares: Vec::new(),
                    seller_reaches: Vec::new(),
                    adjustments: vec![
                        AdjustmentRule::HiringWithinMeans,
                        AdjustmentRule::SeekingInPlace,
                        AdjustmentRule::StopWithoutPay,
                        AdjustmentRule::RestingPrice,
                        AdjustmentRule::OwnerRestart { outlay_periods: 1 },
                    ],
                }),
            })
            .expect("the fixture catalog is valid")
        }

        /// The closing state: each workplace employs one member who offers no hours, sells nothing, buys its
        /// good from the next workplace, and is owned by one household.
        fn state(count: u32) -> MaterialCircuitState {
            let owner = FinalDemandPrincipalId::from_bytes([9; 32]);
            let sites: Vec<SiteId> = (1..=count).map(workplace).collect();
            let mut accounts = vec![CashAccount {
                id: AccountId::Household(owner),
                cash: Currency::from_micro_units(dollars(1_000_000)),
            }];
            accounts.extend(sites.iter().map(|site| CashAccount {
                id: AccountId::Site(*site),
                cash: Currency::from_micro_units(dollars(5)),
            }));
            let book = MonetaryBook::open(accounts).expect("the fixture opens");
            let costs = HistoricalCostBook::open(&book, vec![], vec![], vec![], vec![])
                .expect("the fixture opens");
            let mut financial = FinancialInstitutions::empty();
            financial
                .ownership
                .extend(sites.iter().map(|site| OwnershipClaim {
                    issuer_site_id: *site,
                    beneficiary: AccountId::Household(owner),
                    shares: 1,
                }));
            let member = |site: &SiteId| StaffingMemberId::from_bytes(site.as_bytes());
            let recurring = RecurringEconomy {
                households: vec![],
                household_stocks: vec![],
                household_purchases: vec![],
                offers: sites
                    .iter()
                    .map(|site| SellerOffer {
                        site_id: *site,
                        good_id: good(),
                        unit_id: unit(),
                        unit_price: Currency::from_micro_units(dollars(3)),
                        pricing: PricePolicy::Fixed,
                    })
                    .collect(),
                replenishment: sites
                    .iter()
                    .enumerate()
                    .map(|(at, site)| ReplenishmentPolicy {
                        buyer_site_id: *site,
                        supplier_site_id: sites[(at + 1) % sites.len()],
                        good_id: good(),
                        unit_id: unit(),
                        target_stock: 0,
                        maximum_purchase: 0,
                        cash_floor: Currency::from_micro_units(0),
                    })
                    .collect(),
                production: vec![],
                attendance: vec![],
                last_household_admission_period: 0,
                last_household_consumption_period: 0,
            };
            MaterialCircuitState {
                period: 1,
                accounting: CircuitAccounting::Monetary(Box::new(MonetaryCircuit {
                    aid: AidBook::default(),
                    household_time: HouseholdTimeAccounting::NotModeled,
                    financial,
                    member_labor: sites
                        .iter()
                        .map(|site| MemberLaborCapacityRow {
                            member_id: member(site),
                            period: 1,
                            available_hours: 0,
                        })
                        .collect(),
                    costs,
                    book,
                    recurring: Some(Box::new(recurring)),
                    employment: sites
                        .iter()
                        .map(|site| EmploymentTerms {
                            member_id: member(site),
                            site_id: *site,
                            unit_id: hours(),
                            payee: owner,
                            compensation: LaborCompensation::Wage(Currency::from_micro_units(
                                dollars(1),
                            )),
                        })
                        .collect(),
                })),
                service_connections: vec![],
                service_orders: vec![],
                route_stage_capacities: vec![],
                inventory: vec![],
                orders: vec![],
                freight: vec![],
                corridor_capacities: vec![],
                capacities: vec![],
                labor: vec![],
                production_commitments: vec![],
                final_demand_principals: vec![],
                final_demand_orders: vec![],
                maintenance_service: None,
                capacity_reservations: CapacityReservations::default(),
            }
        }

        /// The income receipt of a period in which each workplace earned and spent nothing, as a close writes one
        /// for every account before its restart.
        fn quiet_income(state: &MaterialCircuitState) -> Vec<IncomeReceipt> {
            let zero = Currency::from_micro_units(0);
            let CircuitAccounting::Monetary(economy) = &state.accounting else {
                return vec![];
            };
            economy
                .costs
                .snapshot()
                .accounts
                .iter()
                .map(|row| IncomeReceipt {
                    account: row.account,
                    period: state.period,
                    opening_capital: row.opening_capital,
                    opening_retained_earnings: row.retained_earnings,
                    opening_contributed_capital: row.contributed_capital,
                    contributions_received: zero,
                    closing_contributed_capital: row.contributed_capital,
                    distributions_paid: zero,
                    statement: IncomeStatement::empty(),
                    net_income: zero,
                    closing_retained_earnings: row.retained_earnings,
                })
                .collect()
        }

        /// The books close on what the income receipts say: each account's contributed capital is the receipt's.
        fn assert_books_match_income(transition: &MaterialCircuitTransition) -> Result<()> {
            let costs = economy_of(&transition.state)?.0.costs.snapshot();
            for row in &transition.income {
                row.validate()?;
                let kept = costs
                    .accounts
                    .iter()
                    .find(|account| account.account == row.account)
                    .map(|account| account.contributed_capital);
                assert_eq!(kept, Some(row.closing_contributed_capital));
            }
            Ok(())
        }

        /// A period's transition with no receipt but its state and its quiet income.
        fn transition(state: MaterialCircuitState) -> MaterialCircuitTransition {
            MaterialCircuitTransition {
                household_lifecycle: vec![],
                resident_workforce_attrition: vec![],
                agency_attendance: vec![],
                aid: vec![],
                collections: vec![],
                aid_contributions: vec![],
                household_time: vec![],
                installation: vec![],
                installation_decisions: vec![],
                equipment_wear: vec![],
                investment: vec![],
                public_budgets: vec![],
                public_programs: vec![],
                taxes: vec![],
                distributions: vec![],
                company_basis: vec![],
                company_distributions: vec![],
                contributions: vec![],
                staffing_members: vec![],
                member_labor_use: vec![],
                service_performance: vec![],
                household_services: vec![],
                service_markets: vec![],
                service_outputs: vec![],
                income: quiet_income(&state),
                state,
                household_demand: vec![],
                household_consumption: vec![],
                procurement: vec![],
                production_plans: vec![],
                prices: vec![],
                money_transfers: vec![],
                wage_accruals: vec![],
                labor_use: vec![],
                production: vec![],
                dispatches: vec![],
                losses: vec![],
                arrivals: vec![],
                deliveries: vec![],
                realizations: vec![],
                handling: vec![],
                local_fulfillments: vec![],
                local_transfers: vec![],
                maintenance: None,
                market_clearings: vec![],
                household_wants: vec![],
                household_tiers: vec![],
                adjustments: vec![],
                orders: vec![],
            }
        }

        fn process() -> ProcessId {
            ProcessId::from_bytes([50; 32])
        }

        /// The fixture with a service among the commodities, which the order of paying leaves out, and the
        /// workplace `shared` making it in a process of one hour a batch.
        fn catalog_with_a_shared_service(count: u32, shared: SiteId) -> MaterialCatalog {
            let mut definition = catalog(count).into_definition();
            definition.commodities.push(CommodityDefinition {
                good_id: service(),
                unit_id: unit(),
                kind: CommodityKind::PeriodService {
                    stage: ServiceStage::LocalServiceProvision,
                },
            });
            definition
                .commodities
                .sort_by_key(|row| (row.good_id, row.unit_id));
            definition.merchants.retain(|row| row.site_id != shared);
            definition
                .handling_coefficients
                .retain(|row| row.site_id != shared);
            definition.process_outputs.push(crate::ProcessOutput {
                process_id: process(),
                site_id: shared,
                good_id: service(),
                unit_id: unit(),
                quantity_per_batch: 1,
            });
            definition.labor_coefficients.push(LaborCoefficient {
                process_id: process(),
                unit_id: hours(),
                quantity_per_batch: 1,
            });
            MaterialCatalog::try_new(definition).expect("the fixture catalog is valid")
        }

        fn service() -> GoodId {
            GoodId::from_bytes([4; 32])
        }

        /// The workplaces' members offered no hours: the restart reckons each at its largest wage, $1 an hour.
        #[test]
        fn the_restart_still_reckons_a_stopped_workplace_at_its_largest_wage() -> Result<()> {
            let state = state(2);
            let CircuitAccounting::Monetary(economy) = &state.accounting else {
                panic!("the fixture is monetary");
            };
            let tables = LedgerTables::of(&catalog(2), &state, economy)?;
            assert_eq!(
                tables.rate,
                BTreeMap::from([(workplace(1), 1_000_000), (workplace(2), 1_000_000)])
            );
            Ok(())
        }

        /// Two stopped workplaces that have been quiet long enough, one of them the maker of a shared
        /// service: only the other is tested.
        #[test]
        fn a_workplace_of_a_shared_service_is_not_tested() -> Result<()> {
            let (plain, shared) = (workplace(1), workplace(2));
            let catalog = catalog_with_a_shared_service(2, shared);
            let mut state = state(2);
            let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
                panic!("the fixture is monetary");
            };
            let recurring = economy
                .recurring
                .as_mut()
                .expect("the fixture is recurring");
            let mut offer = recurring.offers[1].clone();
            assert_eq!(offer.site_id, shared);
            offer.good_id = service();
            recurring.offers.push(offer);
            recurring.production.push(crate::ProductionDemandPolicy {
                process_id: process(),
                site_id: shared,
                output_buffer: 0,
                planned_batches: 1,
            });
            let mut transition = transition(state);
            let mut standing = WorkplaceStanding::opening();
            for site in [plain, shared] {
                standing.row_mut(site).quiet_periods = RESTART_QUIET_PERIODS - 1;
            }
            let mut bound = HiringBound {
                next_period: 2,
                process: BTreeMap::new(),
                rows: vec![],
                cuts: BTreeMap::new(),
            };
            let custom = SharedCustom::open(&catalog, &transition.state)?;
            restart_stopped(
                &catalog,
                &mut transition,
                &mut standing,
                &mut bound,
                (2, &custom),
            )?;
            let tested: Vec<SiteId> = transition
                .adjustments
                .iter()
                .filter_map(|row| match row {
                    AdjustmentReceipt::Restart(receipt) => Some(receipt.site_id),
                    _ => None,
                })
                .collect();
            assert_eq!(
                tested,
                vec![plain],
                "no restart receipt for the shared service"
            );
            Ok(())
        }

        /// A maker at the first workplace that takes one unit of the shared service a batch, from the second
        /// and third workplace at caps 70 and 30.
        fn buyer_of_two_providers() -> Result<(MaterialCatalog, MaterialCircuitTransition)> {
            let (buyer, first, second) = (workplace(1), workplace(2), workplace(3));
            let mut definition = catalog_with_a_shared_service(3, first).into_definition();
            definition.process_outputs.push(crate::ProcessOutput {
                process_id: ProcessId::from_bytes([51; 32]),
                site_id: buyer,
                good_id: good(),
                unit_id: unit(),
                quantity_per_batch: 1,
            });
            definition.labor_coefficients.push(LaborCoefficient {
                process_id: ProcessId::from_bytes([51; 32]),
                unit_id: hours(),
                quantity_per_batch: 1,
            });
            definition
                .input_coefficients
                .push(crate::InputOutputCoefficient {
                    process_id: ProcessId::from_bytes([51; 32]),
                    good_id: service(),
                    unit_id: unit(),
                    quantity_per_batch: 1,
                });
            definition.service_inputs = [(second, 30), (first, 70)]
                .into_iter()
                .map(|(provider, cap)| ServiceInputPolicy {
                    buyer_site_id: buyer,
                    provider_site_id: provider,
                    good_id: service(),
                    unit_id: unit(),
                    quantity_per_period: cap,
                    maximum_purchase: cap,
                    cash_floor: Currency::from_micro_units(0),
                })
                .collect();
            let catalog = MaterialCatalog::try_new(definition)?;
            let mut state = state(3);
            let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
                panic!("the fixture is monetary");
            };
            let recurring = economy
                .recurring
                .as_mut()
                .expect("the fixture is recurring");
            for (site, price) in [(first, dollars(10)), (second, dollars(4))] {
                recurring.offers.push(SellerOffer {
                    site_id: site,
                    good_id: service(),
                    unit_id: unit(),
                    unit_price: Currency::from_micro_units(price),
                    pricing: PricePolicy::Fixed,
                });
            }
            Ok((catalog, transition(state)))
        }

        /// A batch of a maker with two providers costs the caps' weighted price, rounded up, and the test of
        /// its inputs reads both rows.
        #[test]
        fn a_maker_with_two_providers_is_priced_and_tested_over_both() -> Result<()> {
            let (catalog, transition) = buyer_of_two_providers()?;
            let tables = CloseTables::build(&catalog, &transition)?;
            let buyer = workplace(1);
            assert_eq!(
                maker_cost(&tables, buyer, ProcessId::from_bytes([51; 32]), 0)?,
                Some(dollars(10) * 70 / 100 + dollars(4) * 30 / 100)
            );
            assert_eq!(
                supplier_rows(&catalog, &tables, buyer, service(), unit()),
                vec![(workplace(2), 70), (workplace(3), 30)]
            );
            // Neither provider works or made the service, so the inputs of a batch cannot be had.
            let bound = HiringBound {
                next_period: 2,
                process: BTreeMap::new(),
                rows: vec![],
                cuts: BTreeMap::new(),
            };
            assert!(!inputs_can_be_had(
                &catalog,
                &transition,
                &tables,
                &bound,
                buyer,
                vec![(service(), unit(), 1)]
            )?);
            Ok(())
        }

        /// An input that nobody offers and the maker does not restock leaves it untested, and costs nothing
        /// where the policy asks.
        #[test]
        fn an_input_nobody_offers_is_free_where_asked() -> Result<()> {
            let (catalog, transition) = buyer_of_two_providers()?;
            let mut tables = CloseTables::build(&catalog, &transition)?;
            let process = ProcessId::from_bytes([51; 32]);
            let with_service = maker_cost(&tables, workplace(1), process, 0)?;
            tables
                .plant
                .inputs
                .entry(process)
                .or_default()
                .push((second_good(), unit(), 2));
            assert_eq!(maker_cost(&tables, workplace(1), process, 0)?, None);
            tables.plant.unoffered_free = true;
            assert_eq!(maker_cost(&tables, workplace(1), process, 0)?, with_service);
            // An input the maker restocks from a supplier is not free, though nobody offers it.
            tables
                .plant
                .supplier
                .insert((workplace(1), second_good(), unit()), workplace(2));
            assert_eq!(maker_cost(&tables, workplace(1), process, 0)?, None);
            Ok(())
        }

        /// A maker's stocked input costs what its own supplier asks, whatever a seller elsewhere asks for it; one
        /// it has no supplier of costs the highest price posted.
        #[test]
        fn a_stocked_input_is_priced_at_the_makers_own_supplier() -> Result<()> {
            let (catalog, mut transition) = buyer_of_two_providers()?;
            let process = ProcessId::from_bytes([51; 32]);
            let buyer = workplace(1);
            let before = maker_cost(
                &CloseTables::build(&catalog, &transition)?,
                buyer,
                process,
                0,
            )?
            .expect("the maker has a cost");
            let CircuitAccounting::Monetary(economy) = &mut transition.state.accounting else {
                panic!("the fixture is monetary");
            };
            let recurring = economy
                .recurring
                .as_mut()
                .expect("the fixture is recurring");
            for (site, price) in [(workplace(2), dollars(3)), (workplace(3), dollars(90))] {
                recurring.offers.push(SellerOffer {
                    site_id: site,
                    good_id: second_good(),
                    unit_id: unit(),
                    unit_price: Currency::from_micro_units(price),
                    pricing: PricePolicy::Fixed,
                });
            }
            let cost = |transition: &MaterialCircuitTransition| -> Result<Option<i128>> {
                let mut tables = CloseTables::build(&catalog, transition)?;
                let inputs = tables.plant.inputs.entry(process).or_default();
                inputs.push((second_good(), unit(), 2));
                maker_cost(&tables, buyer, process, 0)
            };
            assert_eq!(cost(&transition)?, Some(before + 2 * dollars(90)));
            let CircuitAccounting::Monetary(economy) = &mut transition.state.accounting else {
                panic!("the fixture is monetary");
            };
            economy
                .recurring
                .as_mut()
                .expect("the fixture is recurring")
                .replenishment
                .push(ReplenishmentPolicy {
                    buyer_site_id: buyer,
                    supplier_site_id: workplace(2),
                    good_id: second_good(),
                    unit_id: unit(),
                    target_stock: 10,
                    maximum_purchase: 10,
                    cash_floor: Currency::from_micro_units(0),
                });
            assert_eq!(cost(&transition)?, Some(before + 2 * dollars(3)));
            Ok(())
        }

        fn second_good() -> GoodId {
            GoodId::from_bytes([5; 32])
        }

        fn responsive(minimum: i128, maximum: i128) -> PricePolicy {
            PricePolicy::Responsive {
                minimum: Currency::from_micro_units(minimum),
                maximum: Currency::from_micro_units(maximum),
                step: Currency::from_micro_units(dollars(1)),
                target_stock: 0,
            }
        }

        /// Two merchants. The first handles two goods, A (the fixture's good) first and B second, each with a
        /// `Responsive` offer; the second sells A at $3, so that A costs the first one $1 of hours plus $3.
        /// `b` is B's price, minimum and maximum; `a_maximum` is A's maximum.
        fn two_goods(
            a_maximum: i128,
            b: (i128, i128, i128),
        ) -> Result<(MaterialCatalog, MaterialCircuitTransition)> {
            let mut definition = catalog(2).into_definition();
            definition.commodities.push(CommodityDefinition {
                good_id: second_good(),
                unit_id: unit(),
                kind: CommodityKind::Storable { grams_per_unit: 1 },
            });
            definition
                .commodities
                .sort_by_key(|row| (row.good_id, row.unit_id));
            definition
                .handling_coefficients
                .push(MerchantHandlingCoefficient {
                    site_id: workplace(1),
                    good_id: second_good(),
                    unit_id: unit(),
                    hours_per_unit: 1,
                    units: 1,
                });
            let catalog = MaterialCatalog::try_new(definition)?;
            let mut state = state(2);
            let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
                panic!("the fixture is monetary");
            };
            let recurring = economy
                .recurring
                .as_mut()
                .expect("the fixture is recurring");
            let (price, minimum, maximum) = b;
            recurring.offers[0].unit_price = Currency::from_micro_units(dollars(2));
            recurring.offers[0].pricing = responsive(dollars(1), a_maximum);
            recurring.offers.push(SellerOffer {
                site_id: workplace(1),
                good_id: second_good(),
                unit_id: unit(),
                unit_price: Currency::from_micro_units(price),
                pricing: responsive(minimum, maximum),
            });
            // The second merchant sells B at $9, so that B costs the first one $1 of hours plus $9.
            recurring.offers.push(SellerOffer {
                site_id: workplace(2),
                good_id: second_good(),
                unit_id: unit(),
                unit_price: Currency::from_micro_units(dollars(9)),
                pricing: PricePolicy::Fixed,
            });
            recurring.replenishment.push(ReplenishmentPolicy {
                buyer_site_id: workplace(1),
                supplier_site_id: workplace(2),
                good_id: second_good(),
                unit_id: unit(),
                target_stock: 0,
                maximum_purchase: 0,
                cash_floor: Currency::from_micro_units(0),
            });
            Ok((catalog, transition(state)))
        }

        fn rested(good: GoodId, price: i128) -> AdjustmentReceipt {
            AdjustmentReceipt::RestingPrice(RestingPriceReceipt {
                period: 1,
                site_id: workplace(1),
                good_id: good,
                unit_id: unit(),
                price: Currency::from_micro_units(price),
            })
        }

        /// The price receipts of both goods of the first merchant, as the close wrote them.
        fn price_rows(transition: &mut MaterialCircuitTransition, b_price: i128) {
            for (good, price) in [(good(), dollars(2)), (second_good(), b_price)] {
                transition.prices.push(PriceReceipt {
                    period: 1,
                    site_id: workplace(1),
                    good_id: good,
                    unit_id: unit(),
                    old_price: Currency::from_micro_units(price),
                    next_price: Currency::from_micro_units(price),
                    unserved_quantity: 0,
                    closing_stock: 0,
                    reason: PriceDecision::Hold,
                    cost: GoodsPriceCostEvidence::unavailable(),
                });
            }
        }

        fn offer_price(transition: &MaterialCircuitTransition, good: GoodId) -> Result<i128> {
            let (_, recurring) = economy_of(&transition.state)?;
            Ok(recurring
                .offers
                .iter()
                .find(|row| row.site_id == workplace(1) && row.good_id == good)
                .map(|row| row.unit_price.micro_units())
                .expect("the offer stands"))
        }

        fn price_row(transition: &MaterialCircuitTransition, good: GoodId) -> i128 {
            transition
                .prices
                .iter()
                .find(|row| row.good_id == good)
                .map(|row| row.next_price.micro_units())
                .expect("the receipt stands")
        }

        fn raises(transition: &MaterialCircuitTransition) -> Vec<(i128, i128)> {
            transition
                .adjustments
                .iter()
                .filter_map(|row| match row {
                    AdjustmentReceipt::RestingPriceToCost(receipt) => {
                        Some((receipt.old.micro_units(), receipt.raised.micro_units()))
                    }
                    _ => None,
                })
                .collect()
        }

        fn raise(
            catalog: &MaterialCatalog,
            transition: &mut MaterialCircuitTransition,
        ) -> Result<bool> {
            let tables = CloseTables::build(catalog, transition)?;
            raise_resting_prices(catalog, transition, &tables)
        }

        #[test]
        fn a_raise_leaves_the_other_goods_of_a_shop() -> Result<()> {
            let (catalog, mut transition) =
                two_goods(dollars(100), (dollars(20), dollars(10), dollars(500)))?;
            price_rows(&mut transition, dollars(20));
            transition.adjustments.push(rested(good(), dollars(2)));
            assert!(raise(&catalog, &mut transition)?);
            // A costs $1 of hours and $3 of its supplier's price.
            assert_eq!(offer_price(&transition, good())?, dollars(4));
            assert_eq!(price_row(&transition, good()), dollars(4));
            assert_eq!(offer_price(&transition, second_good())?, dollars(20));
            assert_eq!(price_row(&transition, second_good()), dollars(20));
            assert_eq!(raises(&transition), vec![(dollars(2), dollars(4))]);
            // Every offer of the shop stays inside its own range.
            let (_, recurring) = economy_of(&transition.state)?;
            for offer in &recurring.offers {
                if let PricePolicy::Responsive {
                    minimum, maximum, ..
                } = offer.pricing
                {
                    assert!(minimum <= offer.unit_price && offer.unit_price <= maximum);
                }
            }
            Ok(())
        }

        #[test]
        fn a_resting_second_good_raises_nothing() -> Result<()> {
            let (catalog, mut transition) =
                two_goods(dollars(100), (dollars(20), dollars(10), dollars(500)))?;
            price_rows(&mut transition, dollars(20));
            transition
                .adjustments
                .push(rested(second_good(), dollars(20)));
            assert!(!raise(&catalog, &mut transition)?);
            assert_eq!(offer_price(&transition, good())?, dollars(2));
            assert_eq!(offer_price(&transition, second_good())?, dollars(20));
            assert_eq!(raises(&transition).len(), 0);
            Ok(())
        }

        #[test]
        fn a_raise_is_capped_by_its_own_offer() -> Result<()> {
            // B's maximum is below A's cost of $4; A's own maximum is above it.
            let (catalog, mut transition) =
                two_goods(dollars(5), (dollars(3), dollars(1), dollars(3) + 500_000))?;
            price_rows(&mut transition, dollars(20));
            transition.adjustments.push(rested(good(), dollars(2)));
            assert!(raise(&catalog, &mut transition)?);
            assert_eq!(offer_price(&transition, good())?, dollars(4));
            assert_eq!(raises(&transition), vec![(dollars(2), dollars(4))]);
            Ok(())
        }

        /// A market that turned buyers away from the first merchant at its price of `good`.
        fn turn_away(
            transition: &mut MaterialCircuitTransition,
            good: GoodId,
            units: u64,
            price: i128,
        ) {
            transition.market_clearings.push(MarketClearingReceipt {
                period: 1,
                moment: MarketMoment::HouseholdGoods,
                site_id: workplace(1),
                good_id: good,
                unit_id: unit(),
                quote_price: Currency::from_micro_units(price),
                clearing_price: Currency::from_micro_units(price),
                supply: 0,
                demand_at_quote: units,
                sold_quantity: 0,
                bidders: 1,
                served_bidders: 0,
            });
        }

        /// The first merchant holds a hundred units of `good`.
        fn hold(transition: &mut MaterialCircuitTransition, good: GoodId) {
            transition.state.inventory.push(crate::InventoryRow {
                site_id: workplace(1),
                good_id: good,
                unit_id: unit(),
                quantity: 100,
            });
        }

        /// The restart's test of the first merchant, one period of outlay.
        fn tried(
            catalog: &MaterialCatalog,
            transition: &MaterialCircuitTransition,
        ) -> Result<Tried> {
            let tables = CloseTables::build(catalog, transition)?;
            let bound = HiringBound {
                next_period: 2,
                process: BTreeMap::new(),
                rows: vec![],
                cuts: BTreeMap::new(),
            };
            Ok(
                try_site(catalog, transition, &tables, &bound, workplace(1), 1)?
                    .expect("the shop has lines"),
            )
        }

        fn set_price(transition: &mut MaterialCircuitTransition, good: GoodId, price: i128) {
            let CircuitAccounting::Monetary(economy) = &mut transition.state.accounting else {
                panic!("the fixture is monetary");
            };
            let recurring = economy
                .recurring
                .as_mut()
                .expect("the fixture is recurring");
            for offer in &mut recurring.offers {
                if offer.site_id == workplace(1) && offer.good_id == good {
                    offer.unit_price = Currency::from_micro_units(price);
                }
            }
        }

        #[test]
        fn a_shop_is_tested_good_by_good() -> Result<()> {
            let (catalog, mut transition) =
                two_goods(dollars(100), (dollars(20), dollars(10), dollars(500)))?;
            turn_away(&mut transition, second_good(), 10, dollars(20));
            hold(&mut transition, second_good());
            let row = tried(&catalog, &transition)?;
            // A costs $4 and B costs $10; one period of outlay.
            let candidate = row.candidate.expect("the shop is a candidate");
            assert_eq!(candidate.plan, 10 * dollars(10));
            assert_eq!(candidate.earn, 10 * (dollars(20) - dollars(10)));
            assert_eq!(row.turned, 10);
            assert_eq!(row.cost, dollars(4) + dollars(10));
            assert!(!row.inputs_short);
            Ok(())
        }

        #[test]
        fn a_good_that_does_not_pay_adds_nothing() -> Result<()> {
            let (catalog, mut transition) =
                two_goods(dollars(100), (dollars(20), dollars(10), dollars(500)))?;
            // A stands at $2 under its cost of $4; B at $20 over its cost of $10.
            turn_away(&mut transition, good(), 5, dollars(2));
            turn_away(&mut transition, second_good(), 3, dollars(20));
            hold(&mut transition, good());
            hold(&mut transition, second_good());
            let row = tried(&catalog, &transition)?;
            let candidate = row.candidate.expect("B pays");
            assert_eq!(candidate.plan, 3 * dollars(10));
            assert_eq!(candidate.earn, 3 * dollars(10));
            assert_eq!(row.turned, 8);
            Ok(())
        }

        #[test]
        fn a_shop_none_of_whose_goods_pays_fails() -> Result<()> {
            let (catalog, mut transition) =
                two_goods(dollars(100), (dollars(20), dollars(10), dollars(500)))?;
            turn_away(&mut transition, good(), 5, dollars(2));
            hold(&mut transition, good());
            hold(&mut transition, second_good());
            let row = tried(&catalog, &transition)?;
            assert!(row.candidate.is_none());
            assert!(!row.inputs_short);
            Ok(())
        }

        #[test]
        fn a_good_that_cannot_be_had_is_left_out() -> Result<()> {
            let (catalog, mut transition) =
                two_goods(dollars(100), (dollars(20), dollars(10), dollars(500)))?;
            set_price(&mut transition, good(), dollars(10));
            turn_away(&mut transition, good(), 10, dollars(10));
            turn_away(&mut transition, second_good(), 10, dollars(20));
            // The shop holds A and not B, and B's supplier employs nobody who makes it.
            hold(&mut transition, good());
            let row = tried(&catalog, &transition)?;
            let candidate = row.candidate.expect("A can be had");
            assert_eq!(candidate.plan, 10 * dollars(4));
            assert_eq!(candidate.earn, 10 * (dollars(10) - dollars(4)));
            // Holding neither, and with both suppliers idle, nothing is open.
            let (catalog, mut transition) =
                two_goods(dollars(100), (dollars(20), dollars(10), dollars(500)))?;
            set_price(&mut transition, good(), dollars(10));
            turn_away(&mut transition, good(), 10, dollars(10));
            turn_away(&mut transition, second_good(), 10, dollars(20));
            let row = tried(&catalog, &transition)?;
            assert!(row.candidate.is_none());
            assert!(row.inputs_short);
            Ok(())
        }

        /// Whether one unit of B can be had by the first merchant, reading every supplier or the first alone.
        fn b_can_be_had(
            catalog: &MaterialCatalog,
            transition: &MaterialCircuitTransition,
            every: bool,
        ) -> Result<bool> {
            let mut tables = CloseTables::build(catalog, transition)?;
            tables.plant.every_supplier = every;
            let bound = HiringBound {
                next_period: 2,
                process: BTreeMap::new(),
                rows: vec![],
                cuts: BTreeMap::new(),
            };
            let needs = vec![(second_good(), unit(), 1)];
            inputs_can_be_had(catalog, transition, &tables, &bound, workplace(1), needs)
        }

        fn stock_of_b(transition: &mut MaterialCircuitTransition, site: SiteId, quantity: u64) {
            transition.state.inventory.push(crate::InventoryRow {
                site_id: site,
                good_id: second_good(),
                unit_id: unit(),
                quantity,
            });
        }

        #[test]
        fn an_idle_supplier_that_holds_the_input_counts_where_every_supplier_is_read() -> Result<()>
        {
            let (catalog, mut transition) =
                two_goods(dollars(100), (dollars(20), dollars(10), dollars(500)))?;
            // B's supplier employs nobody: with nothing in stock it supplies nothing under either reading.
            assert!(!b_can_be_had(&catalog, &transition, false)?);
            assert!(!b_can_be_had(&catalog, &transition, true)?);
            stock_of_b(&mut transition, workplace(2), 1);
            assert!(!b_can_be_had(&catalog, &transition, false)?);
            assert!(b_can_be_had(&catalog, &transition, true)?);
            Ok(())
        }

        #[test]
        fn a_later_restocking_row_counts_where_every_supplier_is_read() -> Result<()> {
            let (catalog, mut transition) =
                two_goods(dollars(100), (dollars(20), dollars(10), dollars(500)))?;
            let third = workplace(3);
            let CircuitAccounting::Monetary(economy) = &mut transition.state.accounting else {
                panic!("the fixture is monetary");
            };
            let recurring = economy.recurring.as_mut().expect("recurring");
            let mut row = recurring
                .replenishment
                .iter()
                .find(|row| row.good_id == second_good())
                .expect("B's row")
                .clone();
            row.supplier_site_id = third;
            recurring.replenishment.push(row);
            stock_of_b(&mut transition, third, 1);
            assert!(!b_can_be_had(&catalog, &transition, false)?);
            assert!(b_can_be_had(&catalog, &transition, true)?);
            let tables = CloseTables::build(&catalog, &transition)?;
            assert_eq!(
                rows_at(
                    &tables.plant.suppliers,
                    &(workplace(1), second_good(), unit())
                ),
                [workplace(2), third]
            );
            Ok(())
        }

        #[test]
        fn a_maker_of_a_way_beside_the_rows_counts_where_the_soonest_is_asked_first() -> Result<()>
        {
            let (catalog, mut transition) =
                two_goods(dollars(100), (dollars(20), dollars(10), dollars(500)))?;
            let third = workplace(3);
            stock_of_b(&mut transition, third, 1);
            let mut definition = catalog.into_definition();
            definition.site_logistics_nodes.push(SiteLogisticsNode {
                site_id: third,
                node_id: LogisticsNodeId::from_bytes(third.as_bytes()),
            });
            definition.supplier_routes.push(SupplierRoute {
                buyer_site_id: workplace(1),
                supplier_site_id: third,
                good_id: second_good(),
                unit_id: unit(),
                route_id: RouteId::from_bytes([9; 32]),
                transport_kind: SupplierTransport::Local,
            });
            let makers = |soonest: bool| -> Result<Vec<SiteId>> {
                let mut definition = definition.clone();
                definition
                    .market_clearing
                    .as_mut()
                    .expect("the fixture clears its markets")
                    .restock_soonest_maker_first = soonest;
                let catalog = MaterialCatalog::try_new(definition)?;
                let tables = CloseTables::build(&catalog, &transition)?;
                let product = (workplace(1), second_good(), unit());
                Ok(rows_at(&tables.plant.suppliers, &product).to_vec())
            };
            assert_eq!(makers(false)?, [workplace(2)]);
            assert_eq!(makers(true)?, [workplace(2), third]);
            Ok(())
        }

        #[test]
        fn every_resting_good_is_raised_to_its_own_cost() -> Result<()> {
            // A stands at $2 under its cost of $4; B at $8 under its cost of $10 and may not pass $9.50.
            let (catalog, mut transition) =
                two_goods(dollars(100), (dollars(8), dollars(1), dollars(9) + 500_000))?;
            price_rows(&mut transition, dollars(8));
            transition.adjustments.push(rested(good(), dollars(2)));
            transition
                .adjustments
                .push(rested(second_good(), dollars(8)));
            assert!(raise(&catalog, &mut transition)?);
            assert_eq!(offer_price(&transition, good())?, dollars(4));
            assert_eq!(price_row(&transition, good()), dollars(4));
            assert_eq!(
                offer_price(&transition, second_good())?,
                dollars(9) + 500_000
            );
            assert_eq!(price_row(&transition, second_good()), dollars(9) + 500_000);
            let named: Vec<(GoodId, UnitId)> = transition
                .adjustments
                .iter()
                .filter_map(|row| match row {
                    AdjustmentReceipt::RestingPriceToCost(r) => Some((r.good_id, r.unit_id)),
                    _ => None,
                })
                .collect();
            assert_eq!(named, vec![(good(), unit()), (second_good(), unit())]);
            assert_eq!(
                raises(&transition),
                vec![(dollars(2), dollars(4)), (dollars(8), dollars(9) + 500_000)]
            );
            Ok(())
        }

        /// A guard against a square coming back: thousands of stopped workplaces are tested at one close,
        /// each by reading the close's tables. It times nothing; it sees that the close returns, that each
        /// tested workplace has one restart receipt, and that the money is the same.
        #[test]
        fn many_stopped_workplaces_are_tested_for_a_restart() -> Result<()> {
            let catalog = catalog(STOPPED);
            let mut transition = transition(state(STOPPED));
            let money_before = economy_of(&transition.state)?
                .0
                .book
                .total_cash_and_reserves()?;
            // Each workplace has been quiet for two closes: this close is its third.
            let mut standing = WorkplaceStanding::opening();
            for number in 1..=STOPPED {
                standing.row_mut(workplace(number)).quiet_periods = RESTART_QUIET_PERIODS - 1;
            }
            let mut bound = HiringBound {
                next_period: 2,
                process: BTreeMap::new(),
                rows: vec![],
                cuts: BTreeMap::new(),
            };
            let custom = SharedCustom::open(&catalog, &transition.state)?;
            restart_stopped(
                &catalog,
                &mut transition,
                &mut standing,
                &mut bound,
                (2, &custom),
            )?;
            let tested: BTreeSet<SiteId> = transition
                .adjustments
                .iter()
                .filter_map(|row| match row {
                    AdjustmentReceipt::Restart(receipt) => Some(receipt.site_id),
                    _ => None,
                })
                .collect();
            let restarts = transition
                .adjustments
                .iter()
                .filter(|row| matches!(row, AdjustmentReceipt::Restart(_)))
                .count();
            assert_eq!(restarts, usize::try_from(STOPPED).expect("a small count"));
            assert_eq!(tested.len(), restarts, "one receipt for each workplace");
            let money_after = economy_of(&transition.state)?
                .0
                .book
                .total_cash_and_reserves()?;
            assert_eq!(money_after, money_before, "the money is conserved");
            Ok(())
        }

        fn maker_process() -> ProcessId {
            ProcessId::from_bytes([60; 32])
        }

        fn owner() -> AccountId {
            AccountId::Household(FinalDemandPrincipalId::from_bytes([9; 32]))
        }

        /// The first workplace is a maker without cash: a batch of A takes one unit of B and two hours, it holds
        /// three units of B, ten units of A were turned away at $3, and its plan asks ten hours of the next
        /// period. Its owner holds `owner_cash`; the catalog puts in wages when `asking`.
        fn maker_without_cash(
            asking: bool,
            owner_cash: i128,
        ) -> Result<(MaterialCatalog, MaterialCircuitTransition, HiringBound)> {
            let (maker, process) = (workplace(1), maker_process());
            let mut definition = catalog(2).into_definition();
            definition.commodities.push(CommodityDefinition {
                good_id: second_good(),
                unit_id: unit(),
                kind: CommodityKind::Storable { grams_per_unit: 1 },
            });
            definition
                .commodities
                .sort_by_key(|row| (row.good_id, row.unit_id));
            definition.merchants.retain(|row| row.site_id != maker);
            definition
                .handling_coefficients
                .retain(|row| row.site_id != maker);
            definition.process_outputs.push(crate::ProcessOutput {
                process_id: process,
                site_id: maker,
                good_id: good(),
                unit_id: unit(),
                quantity_per_batch: 1,
            });
            definition.labor_coefficients.push(LaborCoefficient {
                process_id: process,
                unit_id: hours(),
                quantity_per_batch: 2,
            });
            definition
                .input_coefficients
                .push(crate::InputOutputCoefficient {
                    process_id: process,
                    good_id: second_good(),
                    unit_id: unit(),
                    quantity_per_batch: 1,
                });
            if let Some(policy) = definition.market_clearing.as_mut() {
                policy.owners_put_in_wages = asking;
            }
            let catalog = MaterialCatalog::try_new(definition)?;
            let mut state = state(2);
            let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
                panic!("the fixture is monetary");
            };
            economy.book = MonetaryBook::open(vec![
                CashAccount {
                    id: owner(),
                    cash: Currency::from_micro_units(owner_cash),
                },
                CashAccount {
                    id: AccountId::Site(maker),
                    cash: Currency::from_micro_units(0),
                },
                CashAccount {
                    id: AccountId::Site(workplace(2)),
                    cash: Currency::from_micro_units(dollars(5)),
                },
            ])?;
            economy.costs =
                HistoricalCostBook::open(&economy.book, vec![], vec![], vec![], vec![])?;
            economy
                .recurring
                .as_mut()
                .expect("the fixture is recurring")
                .production
                .push(crate::ProductionDemandPolicy {
                    process_id: process,
                    site_id: maker,
                    output_buffer: 0,
                    planned_batches: 5,
                });
            let mut transition = transition(state);
            stock_of_b(&mut transition, maker, 3);
            turn_away(&mut transition, good(), 10, dollars(3));
            let bound = HiringBound {
                next_period: 2,
                process: BTreeMap::new(),
                rows: vec![crate::adjustment::HiringBoundReceipt {
                    period: 2,
                    site_id: maker,
                    unit_id: hours(),
                    asked_hours: 10,
                    bound_hours: 0,
                    limit: crate::adjustment::HiringLimit::Money,
                }],
                cuts: BTreeMap::from([((maker, hours()), 10)]),
            };
            Ok((catalog, transition, bound))
        }

        /// The close's restart, and the receipts of workplaces without cash it wrote.
        fn close_without_cash(
            catalog: &MaterialCatalog,
            transition: &mut MaterialCircuitTransition,
            bound: &mut HiringBound,
        ) -> Result<Vec<RestartReceipt>> {
            let mut standing = WorkplaceStanding::opening();
            let custom = SharedCustom::open(catalog, &transition.state)?;
            restart_stopped(catalog, transition, &mut standing, bound, (2, &custom))?;
            Ok(transition
                .adjustments
                .iter()
                .filter_map(|row| match row {
                    AdjustmentReceipt::Restart(r) if r.test == RestartTest::WithoutCash => Some(*r),
                    _ => None,
                })
                .collect())
        }

        fn cash_of(transition: &MaterialCircuitTransition, account: AccountId) -> Result<i128> {
            Ok(economy_of(&transition.state)?
                .0
                .book
                .cash(account)?
                .micro_units())
        }

        /// Three batches of B are held, so six of the ten hours asked are paid at $1: the owner puts in $6 as
        /// capital, and the money is conserved.
        #[test]
        fn a_workplace_without_cash_gets_its_wages_from_its_owner() -> Result<()> {
            let (catalog, mut transition, mut bound) = maker_without_cash(true, dollars(1_000))?;
            let before = economy_of(&transition.state)?
                .0
                .book
                .total_cash_and_reserves()?;
            let receipts = close_without_cash(&catalog, &mut transition, &mut bound)?;
            assert_eq!(
                receipts,
                vec![RestartReceipt {
                    period: 1,
                    site_id: workplace(1),
                    test: RestartTest::WithoutCash,
                    inputs_short: false,
                    owner: Some(owner()),
                    money: Currency::from_micro_units(dollars(6)),
                    batch_cost: Currency::from_micro_units(dollars(2)),
                    turned: 10,
                }]
            );
            assert_eq!(
                cash_of(&transition, AccountId::Site(workplace(1)))?,
                dollars(6)
            );
            assert_eq!(cash_of(&transition, owner())?, dollars(994));
            let contributions: Vec<&MoneyTransferReceipt> = transition
                .money_transfers
                .iter()
                .filter(|row| {
                    row.purpose
                        == MoneyTransferPurpose::Cash(CashTransferPurpose::CapitalContribution)
                })
                .collect();
            assert_eq!(contributions.len(), 1, "one contribution and no debt");
            assert_books_match_income(&transition)?;
            assert_eq!(
                transition
                    .income
                    .iter()
                    .find(|row| row.account == AccountId::Site(workplace(1)))
                    .map(|row| row.contributions_received.micro_units()),
                Some(dollars(6))
            );
            let after = economy_of(&transition.state)?
                .0
                .book
                .total_cash_and_reserves()?;
            assert_eq!(after, before, "the money is conserved");
            Ok(())
        }

        /// An owner whose spare does not cover the wages puts in nothing, and the receipt says so.
        #[test]
        fn an_owner_without_the_cash_puts_in_no_wages() -> Result<()> {
            let (catalog, mut transition, mut bound) = maker_without_cash(true, dollars(5))?;
            let receipts = close_without_cash(&catalog, &mut transition, &mut bound)?;
            assert_eq!(receipts.len(), 1);
            assert_eq!(receipts[0].money.micro_units(), 0);
            assert_eq!(receipts[0].owner, Some(owner()));
            assert_eq!(cash_of(&transition, AccountId::Site(workplace(1)))?, 0);
            assert_eq!(cash_of(&transition, owner())?, dollars(5));
            assert_eq!(transition.money_transfers.len(), 0, "no money moved");
            Ok(())
        }

        /// Without the flag, or with a dollar of cash, no stock of B or nobody turned away, nothing is asked.
        #[test]
        fn only_a_workplace_without_cash_holding_inputs_and_turning_buyers_away_asks() -> Result<()>
        {
            let (catalog, mut transition, mut bound) = maker_without_cash(false, dollars(1_000))?;
            assert_eq!(
                close_without_cash(&catalog, &mut transition, &mut bound)?,
                []
            );
            assert_eq!(cash_of(&transition, AccountId::Site(workplace(1)))?, 0);
            let (catalog, mut transition, mut bound) = maker_without_cash(true, dollars(1_000))?;
            let CircuitAccounting::Monetary(economy) = &mut transition.state.accounting else {
                panic!("the fixture is monetary");
            };
            economy.book.transfer_cash(
                owner(),
                AccountId::Site(workplace(1)),
                Currency::from_micro_units(dollars(1)),
                CashTransferPurpose::CapitalContribution,
            )?;
            assert_eq!(
                close_without_cash(&catalog, &mut transition, &mut bound)?,
                []
            );
            let (catalog, mut transition, mut bound) = maker_without_cash(true, dollars(1_000))?;
            transition.state.inventory.clear();
            assert_eq!(
                close_without_cash(&catalog, &mut transition, &mut bound)?,
                []
            );
            let (catalog, mut transition, mut bound) = maker_without_cash(true, dollars(1_000))?;
            transition.market_clearings.clear();
            assert_eq!(
                close_without_cash(&catalog, &mut transition, &mut bound)?,
                []
            );
            Ok(())
        }

        /// A supplier with ten batches of machines and a plan of six.
        #[test]
        fn a_supplier_counts_for_machines_it_has_no_buyers_for() {
            assert_eq!(batches_it_could_run(false, 10, 6, Some(6)), 6);
            assert_eq!(batches_it_could_run(true, 10, 6, Some(6)), 10);
            assert_eq!(batches_it_could_run(true, 10, 6, None), 10);
            // Its inputs or its money leave it four of the six: it has nothing over for another buyer.
            assert_eq!(batches_it_could_run(true, 10, 6, Some(4)), 4);
            // A full supplier counts for what it runs and no more.
            assert_eq!(batches_it_could_run(true, 10, 14, Some(10)), 10);
        }

        /// The maker without cash sells by order, as a maker of machines does: no market of it cleared in the period.
        /// Its buyers ordered twelve units, it sent two and holds three, so seven wait. The catalog counts orders when
        /// `counting`.
        fn maker_with_orders(
            counting: bool,
        ) -> Result<(MaterialCatalog, MaterialCircuitTransition, HiringBound)> {
            let (catalog, mut transition, bound) = maker_without_cash(true, dollars(1_000))?;
            let mut definition = catalog.into_definition();
            if let Some(policy) = definition.market_clearing.as_mut() {
                policy.restart_counts_orders_and_idle_machines = counting;
            }
            transition.market_clearings.clear();
            for (buyer, ordered, shipped) in [(2, 8, 2), (3, 4, 0)] {
                transition.state.orders.push(crate::OrderRow {
                    order_id: OrderId::from_bytes([buyer; 32]),
                    access_mode: OrderAccessMode::CommoditySale,
                    buyer_site_id: workplace(u32::from(buyer)),
                    supplier_site_id: workplace(1),
                    good_id: good(),
                    unit_id: unit(),
                    ordered,
                    shipped,
                    lost: 0,
                    delivered: 0,
                    realized: 0,
                });
            }
            transition.state.inventory.push(crate::InventoryRow {
                site_id: workplace(1),
                good_id: good(),
                unit_id: unit(),
                quantity: 3,
            });
            transition
                .state
                .inventory
                .sort_by_key(|row| (row.site_id, row.good_id, row.unit_id));
            Ok((MaterialCatalog::try_new(definition)?, transition, bound))
        }

        /// The units its buyers wait for are units it was asked for and did not sell: they pass the test of its line,
        /// and without the switch the same maker is found to have no buyer.
        #[test]
        fn the_orders_a_maker_cannot_fill_count_as_buyers_turned_away() -> Result<()> {
            for (counting, waiting) in [(true, 7), (false, 0)] {
                let (catalog, transition, bound) = maker_with_orders(counting)?;
                let tables = CloseTables::build(&catalog, &transition)?;
                assert_eq!(turned_of(&tables, workplace(1), None)?, waiting);
                // A batch of one unit costs $2 and sells at $3, and the input of three batches is on hand.
                let line = Line {
                    good: good(),
                    unit: unit(),
                    maker: true,
                    per_batch: 1,
                    nameplate: 10,
                    cost: dollars(2),
                    price: dollars(3),
                };
                let found = try_line(
                    &catalog,
                    &transition,
                    &tables,
                    &bound,
                    workplace(1),
                    &line,
                    1,
                )?;
                assert_eq!(matches!(found, LineTest::Idle), !counting);
            }
            Ok(())
        }

        /// A maker without cash whose buyers wait on its orders asks its owner for wages, as one that a market turned
        /// buyers away from does.
        #[test]
        fn a_maker_without_cash_and_with_orders_gets_its_wages_from_its_owner() -> Result<()> {
            let (catalog, mut transition, mut bound) = maker_with_orders(true)?;
            let receipts = close_without_cash(&catalog, &mut transition, &mut bound)?;
            assert_eq!(receipts.len(), 1);
            assert_eq!(receipts[0].turned, 7);
            assert_eq!(receipts[0].money, Currency::from_micro_units(dollars(6)));
            let (catalog, mut transition, mut bound) = maker_with_orders(false)?;
            assert_eq!(
                close_without_cash(&catalog, &mut transition, &mut bound)?,
                []
            );
            Ok(())
        }

        fn company() -> CompanyId {
            CompanyId::from_bytes([90; 32])
        }

        /// The maker without cash has been stopped for three periods, and it and the other workplace belong to one
        /// company that holds `cash`, of which it held back `held`. A batch costs $2 and sells at `price`. A company
        /// puts nothing into a plant that would earn it less than `least_bps` a year.
        fn a_company_s_stopped_maker(
            (cash, held): (i128, i128),
            price: i128,
            least_bps: Option<u16>,
        ) -> Result<(
            MaterialCatalog,
            MaterialCircuitTransition,
            HiringBound,
            WorkplaceStanding,
        )> {
            let (catalog, mut transition, bound) = maker_without_cash(true, 0)?;
            let mut definition = catalog.into_definition();
            if let Some(policy) = definition.market_clearing.as_mut() {
                policy.company_restart_return_bps = least_bps;
                policy.restart_prices_unoffered_input_free = true;
            }
            let CircuitAccounting::Monetary(economy) = &mut transition.state.accounting else {
                panic!("the fixture is monetary");
            };
            for claim in &mut economy.financial.ownership {
                claim.beneficiary = AccountId::Company(company());
            }
            economy.book = MonetaryBook::open(vec![
                CashAccount {
                    id: AccountId::Company(company()),
                    cash: Currency::from_micro_units(cash),
                },
                CashAccount {
                    id: AccountId::Site(workplace(1)),
                    cash: Currency::from_micro_units(0),
                },
                CashAccount {
                    id: AccountId::Site(workplace(2)),
                    cash: Currency::from_micro_units(dollars(5)),
                },
            ])?;
            economy.costs =
                HistoricalCostBook::open(&economy.book, vec![], vec![], vec![], vec![])?;
            transition.income = quiet_income(&transition.state);
            set_price(&mut transition, good(), price);
            transition
                .adjustments
                .push(AdjustmentReceipt::HeldForRestart(HeldForRestartReceipt {
                    period: 1,
                    company: company(),
                    plants: 1,
                    asked: Currency::from_micro_units(dollars(1_000)),
                    held: Currency::from_micro_units(held),
                    put_in: Currency::from_micro_units(0),
                }));
            let standing = WorkplaceStanding::from_rows(vec![WorkplaceStandingRow {
                quiet_periods: RESTART_QUIET_PERIODS,
                ..WorkplaceStandingRow::new(workplace(1))
            }])?
            .with_restart_asks(BTreeMap::from([(
                company(),
                RestartAsk {
                    plants: 1,
                    dollars: 7,
                },
            )]));
            Ok((
                MaterialCatalog::try_new(definition)?,
                transition,
                bound,
                standing,
            ))
        }

        /// What the restart of the company's maker came to, what the maker asks of the company for the next close, and
        /// what its company's receipt says was put in.
        fn restarted(
            (cash, held): (i128, i128),
            price: i128,
            least_bps: Option<u16>,
        ) -> Result<(RestartTest, i128, u64, i128)> {
            let (catalog, mut transition, mut bound, mut standing) =
                a_company_s_stopped_maker((cash, held), price, least_bps)?;
            let custom = SharedCustom::open(&catalog, &transition.state)?;
            restart_stopped(
                &catalog,
                &mut transition,
                &mut standing,
                &mut bound,
                (2, &custom),
            )?;
            let (mut restart, mut put_in) = (None, None);
            for row in &transition.adjustments {
                match row {
                    AdjustmentReceipt::Restart(r) if r.site_id == workplace(1) => {
                        restart = Some((r.test, r.money.micro_units()));
                    }
                    AdjustmentReceipt::HeldForRestart(r) => put_in = Some(r.put_in.micro_units()),
                    _ => {}
                }
            }
            let (test, money) = restart.expect("the maker is tested");
            assert_eq!(
                cash_of(&transition, AccountId::Company(company()))?,
                cash - money,
                "what is not put in stays the company's"
            );
            Ok((
                test,
                money,
                standing
                    .restart_asks()
                    .get(&company())
                    .map_or(0, |ask| ask.dollars),
                put_in.expect("the company's receipt"),
            ))
        }

        /// A plant that would pay asks its company for the money, and the company that has it restarts the plant. A
        /// company that has none leaves the ask on the plant's row for its next payout.
        #[test]
        fn a_plant_that_would_pay_asks_its_company_until_it_is_paid() -> Result<()> {
            let (test, _, asks, put_in) = restarted((0, 0), dollars(3), Some(1_000))?;
            assert_eq!((test, put_in), (RestartTest::NoBuyer, 0));
            assert!(asks > 0);
            let asked = i128::from(asks) * 1_000_000;
            let paid = restarted((dollars(1_000), asked), dollars(3), Some(1_000))?;
            assert_eq!(paid, (RestartTest::Restarted, asked, 0, asked));
            // Without the rule nothing is written down and the restart is as it was.
            assert_eq!(restarted((0, 0), dollars(3), None)?.0, RestartTest::NoBuyer);
            Ok(())
        }

        /// A plant that would earn less than the least return gets nothing, however much its company holds, and asks
        /// for nothing: the ask of the close before is cleared, so the company pays the money out.
        #[test]
        fn a_plant_that_would_earn_too_little_gets_nothing_and_asks_nothing() -> Result<()> {
            // Two dollars a batch, sold a tenth of a cent above it: far under a hundred per cent a year.
            let price = dollars(2) + 1_000;
            let got = restarted((dollars(1_000), dollars(50)), price, Some(10_000))?;
            assert_eq!(got, (RestartTest::NoBuyer, 0, 0, 0));
            // The same plant restarts under a rule that asks nothing of it.
            let got = restarted((dollars(1_000), dollars(50)), price, Some(0))?;
            assert_eq!(got.0, RestartTest::Restarted);
            Ok(())
        }

        /// What stopped plants did not take of the money held for them pays no other workplace's wages.
        #[test]
        fn money_held_for_a_stopped_plant_pays_no_wages() -> Result<()> {
            for (held, wages) in [(0, dollars(6)), (dollars(997), 0)] {
                let (catalog, mut transition, mut bound, _) =
                    a_company_s_stopped_maker((dollars(1_000), held), dollars(3), Some(1_000))?;
                // The maker is not stopped long enough to be tested, so it asks for its wages alone.
                let receipts = close_without_cash(&catalog, &mut transition, &mut bound)?;
                assert_eq!(receipts.len(), 1);
                assert_eq!(receipts[0].money.micro_units(), wages);
            }
            Ok(())
        }
    }
}
