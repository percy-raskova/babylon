//! Rule A6 (ADR314): the arithmetic of a workplace that plans from spare money.
//!
//! Pure functions. What was asked of a seller and not paid for, one period of what a site pays out,
//! how many batches or units its spare money carries, and how much a stocked input leaves room for.

use std::collections::{BTreeMap, BTreeSet};
use std::result::Result as StdResult;

use super::firms::{ProcurementReceipt, StockKey, Wanted};
use crate::financial::credit::Owing;
use crate::inventory::InventoryLedger;
use crate::{
    AccountId, CircuitAccounting, EmploymentTerms, GoodId, HouseholdDemandReceipt,
    InputOutputCoefficient, LaborCoefficient, LaborCompensation, MaterialCatalog,
    MaterialCircuitError, MaterialCircuitState, MonetaryCircuit, ProcessId, ProcessOutput,
    RecurringEconomy, ServiceMarketReceipt, SiteId, StaffingMemberId, UnitId,
};

type Result<T> = StdResult<T, MaterialCircuitError>;

fn add(rows: &mut BTreeMap<StockKey, u64>, key: StockKey, quantity: u64) -> Result<()> {
    if quantity == 0 {
        return Ok(());
    }
    let row = rows.entry(key).or_insert(0);
    *row = row
        .checked_add(quantity)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(())
}

/// What was asked of each seller and not paid for at its posted price, by seller and product, rows
/// above 0 only: a service's requested quantity above its paid-for plan; a goods seller's restock
/// orders and household requests not admitted, less what its buyers were priced out of.
pub(crate) fn unpaid_asking(
    services: &[ServiceMarketReceipt],
    procurement: &[ProcurementReceipt],
    demand: &[HouseholdDemandReceipt],
    priced_out: impl Fn(StockKey) -> u64,
) -> Result<BTreeMap<StockKey, u64>> {
    let mut services_unpaid = BTreeMap::new();
    for row in services {
        let key = (row.site_id, row.good_id, row.unit_id);
        add(
            &mut services_unpaid,
            key,
            row.requested_quantity.saturating_sub(row.planned_quantity),
        )?;
    }
    let mut goods = BTreeMap::new();
    for row in procurement {
        let key = (row.supplier_site_id, row.good_id, row.unit_id);
        add(
            &mut goods,
            key,
            row.desired_quantity.saturating_sub(row.admitted_quantity),
        )?;
    }
    for row in demand {
        let key = (row.retailer_site_id, row.good_id, row.unit_id);
        add(
            &mut goods,
            key,
            row.requested_quantity.saturating_sub(row.admitted_quantity),
        )?;
    }
    let mut rows = services_unpaid;
    for (key, asked) in goods {
        add(&mut rows, key, asked.saturating_sub(priced_out(key)))?;
    }
    Ok(rows)
}

fn priced(quantity: u64, price: Option<i128>) -> Result<Option<i128>> {
    if quantity == 0 {
        return Ok(Some(0));
    }
    match price {
        None => Ok(None),
        Some(price) => i128::from(quantity)
            .checked_mul(price)
            .map(Some)
            .ok_or(MaterialCircuitError::Arithmetic),
    }
}

/// One period of what a site pays out: each (hours, wage) of its planned hours, each (batches,
/// inputs of one batch) of its planned processes, and each (units, price) of a merchant's
/// restocking. `Ok(None)` when a positive quantity has no price.
pub(crate) fn outlay(
    hours: &[(u64, Option<i128>)],
    batches: &[(u64, Option<i128>)],
    restock: &[(u64, Option<i128>)],
) -> Result<Option<i128>> {
    let mut total: i128 = 0;
    for &(quantity, price) in hours.iter().chain(batches).chain(restock) {
        let Some(cost) = priced(quantity, price)? else {
            return Ok(None);
        };
        total = total
            .checked_add(cost)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    Ok(Some(total))
}

/// How many of `asked` (batches or units) `spare` pays for at `per` each: 0 when `spare <= 0` or
/// nothing is asked; all of it when `per == 0`; else `min(asked, spare / per)`.
pub(crate) fn affordable(asked: u64, per: i128, spare: i128) -> Result<u64> {
    if per < 0 {
        return Err(MaterialCircuitError::MonetaryInvariant);
    }
    if spare <= 0 || asked == 0 {
        return Ok(0);
    }
    if per == 0 {
        return Ok(asked);
    }
    let carried = i128::from(asked).min(spare / per);
    u64::try_from(carried).map_err(|_| MaterialCircuitError::Arithmetic)
}

/// How many more batches a stocked input leaves room for, once the site's paid-for plans have
/// what they ask: `(available - paid_for) / per_batch`, 0 when they already ask for all of it.
pub(crate) fn input_room(available: u64, paid_for: u128, per_batch: u64) -> Result<u64> {
    if per_batch == 0 {
        return Err(MaterialCircuitError::Arithmetic);
    }
    let left = u128::from(available).saturating_sub(paid_for);
    u64::try_from(left / u128::from(per_batch)).map_err(|_| MaterialCircuitError::Arithmetic)
}

/// What the rule added at one close.
#[derive(Debug, Default)]
pub(crate) struct Extension {
    /// Some process's planned batches were raised, so its hours must be planned again.
    pub(crate) raised_batches: bool,
    /// Extra handling hours of merchants, by site and labor unit.
    pub(crate) handling: BTreeMap<(SiteId, UnitId), u64>,
}

/// The prices the rule reads: the largest wage of each site's labor unit and the posted offers.
struct Prices {
    wage: BTreeMap<(SiteId, UnitId), i128>,
    /// What each buyer pays its own suppliers for a unit of each input, at the prices they post.
    paid: BTreeMap<StockKey, i128>,
    /// The largest posted price of a product, whoever sells it: an input its buyer has no priced supplier of.
    input: BTreeMap<(GoodId, UnitId), i128>,
    /// The posted price of each seller's own offer.
    offer: BTreeMap<StockKey, i128>,
}

/// Everything `extend` reads that does not change while it works.
struct Reads<'a> {
    catalog: &'a MaterialCatalog,
    prices: Prices,
    /// What today's allocation reads as stock at the next period.
    inventory: InventoryLedger,
    /// The batches nameplate allows at the next period, of the processes of sites asked for more.
    nameplate: BTreeMap<ProcessId, u64>,
    tables: Tables<'a>,
}

/// The rows `extend` looks up by key, found once for the close in place of one scan of a long list for each
/// site or product. Each keeps the first row of a key, or every row of a key in row order, as the scan did.
#[derive(Default)]
struct Tables<'a> {
    /// The planned hours of each site, by labor unit.
    hours: BTreeMap<SiteId, Vec<(UnitId, u64)>>,
    /// The places in the recurring production of each site's rows, and of each process's first row.
    production_of_site: BTreeMap<SiteId, Vec<usize>>,
    production_of_process: BTreeMap<ProcessId, usize>,
    /// The restocking decisions of each buyer.
    procurement: BTreeMap<SiteId, Vec<&'a ProcurementReceipt>>,
    /// The products a merchant handles, with the hours a unit takes, and each merchant's labor unit.
    handling: BTreeMap<StockKey, (u64, u64)>,
    merchant_unit: BTreeMap<SiteId, UnitId>,
    /// The process that makes each product, the labor of each process and the inputs of each process.
    process_of: BTreeMap<StockKey, &'a ProcessOutput>,
    labor_of: BTreeMap<ProcessId, LaborCoefficient>,
    inputs_of: BTreeMap<ProcessId, Vec<&'a InputOutputCoefficient>>,
}

impl<'a> Tables<'a> {
    /// The tables of a close, with `labour` the catalog's labour rows at the steps their processes stand at
    /// (PER-388).
    fn of(
        catalog: &'a MaterialCatalog,
        (recurring, labour): (&RecurringEconomy, &[LaborCoefficient]),
        hours: &BTreeMap<(SiteId, UnitId), u64>,
        procurement: &'a [ProcurementReceipt],
    ) -> Self {
        let mut by_site: BTreeMap<SiteId, Vec<(UnitId, u64)>> = BTreeMap::new();
        for (&(site, unit), &planned) in hours {
            by_site.entry(site).or_default().push((unit, planned));
        }
        let mut production_of_site: BTreeMap<SiteId, Vec<usize>> = BTreeMap::new();
        let mut production_of_process = BTreeMap::new();
        for (at, row) in recurring.production.iter().enumerate() {
            production_of_site.entry(row.site_id).or_default().push(at);
            production_of_process.entry(row.process_id).or_insert(at);
        }
        let mut by_buyer: BTreeMap<SiteId, Vec<&ProcurementReceipt>> = BTreeMap::new();
        for row in procurement {
            by_buyer.entry(row.buyer_site_id).or_default().push(row);
        }
        let mut handling = BTreeMap::new();
        for row in &catalog.handling_coefficients {
            handling
                .entry((row.site_id, row.good_id, row.unit_id))
                .or_insert((row.hours_per_unit, row.units));
        }
        let mut merchant_unit = BTreeMap::new();
        for row in &catalog.merchants {
            merchant_unit
                .entry(row.site_id)
                .or_insert(row.labor_unit_id);
        }
        let mut process_of = BTreeMap::new();
        for row in &catalog.process_outputs {
            process_of
                .entry((row.site_id, row.good_id, row.unit_id))
                .or_insert(row);
        }
        let mut labor_of = BTreeMap::new();
        for row in labour {
            labor_of
                .entry(row.process_id)
                .or_insert_with(|| row.clone());
        }
        let mut inputs_of: BTreeMap<ProcessId, Vec<&InputOutputCoefficient>> = BTreeMap::new();
        for row in &catalog.input_coefficients {
            inputs_of.entry(row.process_id).or_default().push(row);
        }
        Self {
            hours: by_site,
            production_of_site,
            production_of_process,
            procurement: by_buyer,
            handling,
            merchant_unit,
            process_of,
            labor_of,
            inputs_of,
        }
    }
}

/// What one hour costs the workplace at each (site, labor unit) that has a member on a wage: the mean of its
/// members' rates, each weighted by the hours the member offered in `period` (the closing period, the weight
/// payroll splits by). A `Wage(rate)` member counts at its rate, a working owner and an unpaid family member at
/// nothing, so hours nobody is paid for cost the workplace nothing. The mean is rounded up to the micro-unit.
/// Where no member offered hours, the pair keeps the largest `Wage` rate of its terms. A pair of owners alone has
/// no key.
///
/// # Errors
/// `Arithmetic` for a sum that does not fit.
pub(crate) fn wages(
    economy: &MonetaryCircuit,
    period: u64,
) -> Result<BTreeMap<(SiteId, UnitId), i128>> {
    let offered: BTreeMap<_, u64> = economy
        .member_labor
        .iter()
        .filter(|row| row.period == period)
        .map(|row| (row.member_id, row.available_hours))
        .collect();
    mean_wages(&economy.employment, &offered)
}

/// `wages` over the employment terms and the hours each member offered.
fn mean_wages(
    employment: &[EmploymentTerms],
    offered: &BTreeMap<StaffingMemberId, u64>,
) -> Result<BTreeMap<(SiteId, UnitId), i128>> {
    // For each pair: the largest wage rate, the sum of rate x hours and the sum of hours of every member.
    let mut sums: BTreeMap<(SiteId, UnitId), (Option<i128>, i128, u128)> = BTreeMap::new();
    for terms in employment {
        let hours = offered.get(&terms.member_id).copied().unwrap_or(0);
        let rate = match terms.compensation {
            LaborCompensation::Wage(rate) => Some(rate.micro_units()),
            LaborCompensation::WorkingOwner | LaborCompensation::UnpaidFamily => None,
        };
        let entry = sums
            .entry((terms.site_id, terms.unit_id))
            .or_insert((None, 0, 0));
        if let Some(rate) = rate {
            entry.0 = Some(entry.0.map_or(rate, |largest| largest.max(rate)));
            entry.1 = i128::from(hours)
                .checked_mul(rate)
                .and_then(|paid| entry.1.checked_add(paid))
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
        entry.2 = entry
            .2
            .checked_add(u128::from(hours))
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    let mut wage = BTreeMap::new();
    for (key, (largest, paid, hours)) in sums {
        let Some(largest) = largest else {
            continue;
        };
        let rate = if hours == 0 {
            largest
        } else {
            let hours = i128::try_from(hours).map_err(|_| MaterialCircuitError::Arithmetic)?;
            let floor = paid.div_euclid(hours);
            if paid.rem_euclid(hours) == 0 {
                floor
            } else {
                floor
                    .checked_add(1)
                    .ok_or(MaterialCircuitError::Arithmetic)?
            }
        };
        wage.insert(key, rate);
    }
    Ok(wage)
}

/// What each buyer's suppliers ask (`paid`), the largest posted price of each product, and each seller's own, as
/// the offers stand now.
fn input_prices(
    recurring: &RecurringEconomy,
    wage: BTreeMap<(SiteId, UnitId), i128>,
    paid: BTreeMap<StockKey, i128>,
) -> Prices {
    let mut input = BTreeMap::new();
    let mut offer = BTreeMap::new();
    for row in &recurring.offers {
        let price = row.unit_price.micro_units();
        let entry = input.entry((row.good_id, row.unit_id)).or_insert(0);
        *entry = (*entry).max(price);
        offer.insert((row.site_id, row.good_id, row.unit_id), price);
    }
    Prices {
        wage,
        paid,
        input,
        offer,
    }
}

/// The inputs of one batch of a site's process at what the site's own suppliers ask, or at the largest posted
/// price for one it has no priced supplier of; `None` when one has no price.
fn batch_inputs(
    tables: &Tables<'_>,
    prices: &Prices,
    (site, process): (SiteId, ProcessId),
) -> Result<Option<i128>> {
    let mut total: i128 = 0;
    for row in tables.inputs_of.get(&process).into_iter().flatten() {
        let Some(&price) = prices
            .paid
            .get(&(site, row.good_id, row.unit_id))
            .or_else(|| prices.input.get(&(row.good_id, row.unit_id)))
        else {
            return Ok(None);
        };
        let cost = i128::from(row.quantity_per_batch)
            .checked_mul(price)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        total = total
            .checked_add(cost)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    Ok(Some(total))
}

/// One period of what the site pays out: its hours at their wage, its planned batches' inputs, and
/// a merchant's restocking at its suppliers' offers. `None` when something has no price.
fn site_outlay(
    reads: &Reads<'_>,
    recurring: &RecurringEconomy,
    site: SiteId,
) -> Result<Option<i128>> {
    let tables = &reads.tables;
    let hours: Vec<_> = tables
        .hours
        .get(&site)
        .into_iter()
        .flatten()
        .map(|&(unit, h)| (h, reads.prices.wage.get(&(site, unit)).copied()))
        .collect();
    let mut batches = Vec::new();
    for &at in tables.production_of_site.get(&site).into_iter().flatten() {
        let row = &recurring.production[at];
        let per = batch_inputs(tables, &reads.prices, (site, row.process_id))?;
        batches.push((row.planned_batches, per));
    }
    let restock: Vec<_> = tables
        .procurement
        .get(&site)
        .into_iter()
        .flatten()
        .filter(|row| {
            tables
                .handling
                .contains_key(&(site, row.good_id, row.unit_id))
        })
        .map(|row| {
            let key = (row.supplier_site_id, row.good_id, row.unit_id);
            (row.desired_quantity, reads.prices.offer.get(&key).copied())
        })
        .collect();
    outlay(&hours, &batches, &restock)
}

/// What the site's paid-for plans ask of each stocked input, at its plans before any raise: the
/// batches planned, within nameplate, times the input of a batch.
fn paid_for(
    reads: &Reads<'_>,
    recurring: &RecurringEconomy,
    site: SiteId,
) -> Result<BTreeMap<(GoodId, UnitId), u128>> {
    let mut asked = BTreeMap::new();
    for &at in reads
        .tables
        .production_of_site
        .get(&site)
        .into_iter()
        .flatten()
    {
        let row = &recurring.production[at];
        let nameplate = reads
            .nameplate
            .get(&row.process_id)
            .copied()
            .ok_or(MaterialCircuitError::ProcessInvariant)?;
        let batches = row.planned_batches.min(nameplate);
        for input in reads
            .tables
            .inputs_of
            .get(&row.process_id)
            .into_iter()
            .flatten()
            .filter(|c| !crate::services::is_service(reads.catalog, c.good_id, c.unit_id))
        {
            let entry = asked
                .entry((input.good_id, input.unit_id))
                .or_insert(0_u128);
            *entry = u128::from(batches)
                .checked_mul(u128::from(input.quantity_per_batch))
                .and_then(|q| entry.checked_add(q))
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
    }
    Ok(asked)
}

/// The site's money and what it may still plan: its spare money and the stocked input its paid-for
/// plans and the raises so far have taken.
struct Purse {
    spare: i128,
    taken: BTreeMap<(GoodId, UnitId), u128>,
}

/// The extra batches of a process the site may plan for `gap` more units: the least of what was
/// asked, what its spare money pays, what nameplate leaves, and what every stocked input leaves
/// beyond the paid-for plans and the raises so far.
fn raise_maker(
    reads: &Reads<'_>,
    recurring: &mut RecurringEconomy,
    output: &ProcessOutput,
    gap: u64,
    purse: &mut Purse,
) -> Result<bool> {
    let catalog = reads.catalog;
    let site = output.site_id;
    let Some(labor) = reads.tables.labor_of.get(&output.process_id) else {
        return Ok(false);
    };
    let Some(&wage) = reads.prices.wage.get(&(site, labor.unit_id)) else {
        return Ok(false);
    };
    let Some(inputs) = batch_inputs(&reads.tables, &reads.prices, (site, output.process_id))?
    else {
        return Ok(false);
    };
    let Some(&at) = reads.tables.production_of_process.get(&output.process_id) else {
        return Ok(false);
    };
    let policy = &mut recurring.production[at];
    let per = i128::from(labor.quantity_per_batch)
        .checked_mul(wage)
        .and_then(|hours| hours.checked_add(inputs))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let nameplate = reads
        .nameplate
        .get(&output.process_id)
        .copied()
        .ok_or(MaterialCircuitError::ProcessInvariant)?;
    let mut batches = affordable(gap.div_ceil(output.quantity_per_batch), per, purse.spare)?
        .min(nameplate.saturating_sub(policy.planned_batches));
    let needs: Vec<_> = reads
        .tables
        .inputs_of
        .get(&output.process_id)
        .into_iter()
        .flatten()
        .filter(|row| !crate::services::is_service(catalog, row.good_id, row.unit_id))
        .collect();
    for input in &needs {
        let key = (input.good_id, input.unit_id);
        let available = reads
            .inventory
            .get(&(site, input.good_id, input.unit_id))
            .copied()
            .unwrap_or(0);
        let room = input_room(
            available,
            purse.taken.get(&key).copied().unwrap_or(0),
            input.quantity_per_batch,
        )?;
        batches = batches.min(room);
    }
    if batches == 0 {
        return Ok(false);
    }
    for input in &needs {
        let used = u128::from(batches)
            .checked_mul(u128::from(input.quantity_per_batch))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let entry = purse
            .taken
            .entry((input.good_id, input.unit_id))
            .or_insert(0);
        *entry = entry
            .checked_add(used)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    let cost = i128::from(batches)
        .checked_mul(per)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    purse.spare = purse
        .spare
        .checked_sub(cost)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    policy.planned_batches = policy
        .planned_batches
        .checked_add(batches)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(true)
}

/// What spare money buys of a merchant's handling for `gap` more units: whole blocks. Returns the units, the
/// hours and the money. `per` is the cost of one block, `hours_per_unit x wage`; `blocks = affordable(ceil(gap /
/// units), per, spare)`; `units = min(gap, blocks x units)`; the hours are rounded up.
fn merchant_blocks(
    gap: u64,
    (hours_per_unit, block): (u64, u64),
    wage: i128,
    spare: i128,
) -> Result<(u64, u64, i128)> {
    let per = i128::from(hours_per_unit)
        .checked_mul(wage)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let blocks = affordable(gap.div_ceil(block), per, spare)?;
    let units = gap.min(
        blocks
            .checked_mul(block)
            .ok_or(MaterialCircuitError::Arithmetic)?,
    );
    let hours = crate::transition::merchant_admission::block_hours(hours_per_unit, block, units)?;
    let cost = i128::from(blocks)
        .checked_mul(per)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok((units, hours, cost))
}

/// A merchant's extra handling hours for `gap` more units, as far as its spare money pays.
fn raise_merchant(
    reads: &Reads<'_>,
    key: StockKey,
    gap: u64,
    purse: &mut Purse,
    extension: &mut Extension,
) -> Result<()> {
    let Some(&labor_unit) = reads.tables.merchant_unit.get(&key.0) else {
        return Ok(());
    };
    let Some(&(hours_per_unit, block)) = reads.tables.handling.get(&key) else {
        return Ok(());
    };
    let Some(&wage) = reads.prices.wage.get(&(key.0, labor_unit)) else {
        return Ok(());
    };
    let (_, hours, cost) = merchant_blocks(gap, (hours_per_unit, block), wage, purse.spare)?;
    purse.spare = purse
        .spare
        .checked_sub(cost)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    if hours > 0 {
        let slot = extension.handling.entry((key.0, labor_unit)).or_insert(0);
        *slot = slot
            .checked_add(hours)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    Ok(())
}

/// One site's unpaid products in key order, while it has spare money.
fn extend_site(
    reads: &Reads<'_>,
    recurring: &mut RecurringEconomy,
    cash: i128,
    products: &[(StockKey, u64)],
    extension: &mut Extension,
) -> Result<()> {
    let Some(&((site, ..), _)) = products.first() else {
        return Ok(());
    };
    let Some(outlay) = site_outlay(reads, recurring, site)? else {
        return Ok(());
    };
    let spare = cash
        .checked_sub(outlay)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    if spare <= 0 {
        return Ok(());
    }
    let mut purse = Purse {
        spare,
        taken: paid_for(reads, recurring, site)?,
    };
    for &(key, gap) in products {
        if purse.spare <= 0 {
            break;
        }
        if let Some(&output) = reads.tables.process_of.get(&key) {
            if raise_maker(reads, recurring, output, gap, &mut purse)? {
                extension.raised_batches = true;
            }
        } else {
            raise_merchant(reads, key, gap, &mut purse, extension)?;
        }
    }
    Ok(())
}

/// The batches nameplate allows at the next period for the processes of these sites.
fn nameplates(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    sites: &[SiteId],
    next_period: u64,
) -> Result<BTreeMap<ProcessId, u64>> {
    let mut rows = BTreeMap::new();
    let asked: BTreeSet<SiteId> = sites.iter().copied().collect();
    for output in catalog
        .process_outputs
        .iter()
        .filter(|row| asked.contains(&row.site_id))
    {
        let batches = crate::capacity::process_available(
            catalog,
            state,
            output.process_id,
            output.site_id,
            next_period,
        )?;
        rows.insert(output.process_id, batches);
    }
    Ok(rows)
}

/// Rule A6 at the close, after the paid-for plans of goods and services and before hours are
/// installed. Raises `planned_batches` in the state's recurring production; writes no receipt.
pub(crate) fn extend(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    hours: &BTreeMap<(SiteId, UnitId), u64>,
    wanted: Wanted<'_>,
    next_period: u64,
) -> Result<Extension> {
    let mut extension = Extension::default();
    let unpaid = unpaid_asking(
        wanted.services,
        wanted.procurement,
        wanted.demand,
        |(site, good, unit)| wanted.markets.priced_out(site, good, unit),
    )?;
    if unpaid.is_empty() {
        return Ok(extension);
    }
    let mut sites: Vec<SiteId> = unpaid.keys().map(|key| key.0).collect();
    sites.dedup();
    let inventory = crate::production::planning_inventory(catalog, state, next_period)?;
    let nameplate = nameplates(catalog, state, &sites, next_period)?;
    let labour = crate::technique::labour_rows(catalog, state)?;
    let paid = crate::equipment::need::input_prices(catalog, state)?;
    let period = state.period;
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Ok(extension);
    };
    let wage = wages(economy, period)?;
    let owing = Owing::of(&economy.financial.bills)?;
    let recurring = economy
        .recurring
        .as_deref_mut()
        .ok_or(MaterialCircuitError::MonetaryInvariant)?;
    let reads = Reads {
        catalog,
        prices: input_prices(recurring, wage, paid),
        inventory,
        nameplate,
        tables: Tables::of(catalog, (recurring, &labour), hours, wanted.procurement),
    };
    // The unpaid products of each site, in key order: `unpaid` is sorted by site first.
    let mut by_site: BTreeMap<SiteId, Vec<(StockKey, u64)>> = BTreeMap::new();
    for (&key, &gap) in &unpaid {
        by_site.entry(key.0).or_default().push((key, gap));
    }
    for site in sites {
        let products = by_site.get(&site).map_or(&[][..], Vec::as_slice);
        let cash = economy.book.cash(AccountId::Site(site))?.micro_units();
        let cash = owing.after_bills(site, cash);
        extend_site(&reads, recurring, cash, products, &mut extension)?;
    }
    Ok(extension)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        FinalDemandPrincipalId, GoodId, InputStop, OrderId, ProcessId, ServicePriceDecision,
        SiteId, UnitId,
    };
    use babylon_kernel::currency::Currency;

    #[test]
    fn no_spare_money_plans_nothing_more() {
        assert_eq!(affordable(10, 23_000_000, 0), Ok(0));
        assert_eq!(affordable(10, 23_000_000, -40_000_000), Ok(0));
    }

    #[test]
    fn spare_money_buys_whole_blocks() {
        // A row of 1 hour for 10 units, a gap of 25 units, a wage of $20 and spare money of $50:
        // 2 blocks, 20 units, 2 hours, $40 spent.
        assert_eq!(
            merchant_blocks(25, (1, 10), 20_000_000, 50_000_000),
            Ok((20, 2, 40_000_000))
        );
        // With every block at 1 unit it is the rule of a whole number of hours for each unit.
        assert_eq!(
            merchant_blocks(5, (2, 1), 10_000_000, 70_000_000),
            Ok((3, 6, 60_000_000))
        );
    }

    #[test]
    fn spare_money_carries_part_of_what_was_asked() {
        assert_eq!(affordable(4, 23_000_000, 52_000_000), Ok(2));
    }

    #[test]
    fn spare_money_carries_all_that_was_asked() {
        assert_eq!(affordable(3, 23_000_000, 1_000_000_000), Ok(3));
    }

    #[test]
    fn a_free_batch_is_planned_in_full() {
        assert_eq!(affordable(7, 0, 1), Ok(7));
    }

    #[test]
    fn the_largest_values_do_not_overflow() {
        assert_eq!(affordable(u64::MAX, 1, i128::MAX), Ok(u64::MAX));
        assert_eq!(affordable(u64::MAX, i128::MAX, i128::MAX), Ok(1));
        assert_eq!(
            affordable(5, -1, 10),
            Err(MaterialCircuitError::MonetaryInvariant)
        );
        assert_eq!(
            outlay(&[(u64::MAX, Some(i128::MAX))], &[], &[]),
            Err(MaterialCircuitError::Arithmetic)
        );
    }

    #[test]
    fn the_outlay_of_the_opening_clinic_is_its_cash() {
        assert_eq!(
            outlay(&[(40, Some(10_000_000))], &[(40, Some(12_000_000))], &[]),
            Ok(Some(880_000_000))
        );
        assert_eq!(
            outlay(&[(40, None)], &[(40, Some(12_000_000))], &[]),
            Ok(None)
        );
        assert_eq!(
            outlay(&[(0, None)], &[(40, Some(12_000_000))], &[]),
            Ok(Some(480_000_000))
        );
    }

    #[test]
    fn the_outlay_of_the_opening_shop_is_its_cash() {
        assert_eq!(
            outlay(&[(40, Some(10_000_000))], &[], &[(40, Some(25_000_000))]),
            Ok(Some(1_400_000_000))
        );
        assert_eq!(
            outlay(&[(40, Some(10_000_000))], &[], &[(40, None)]),
            Ok(None)
        );
    }

    #[test]
    fn an_input_costs_what_the_sites_own_supplier_asks() {
        // Two units a batch: the site's supplier asks 3, a seller elsewhere 90. Another site has no supplier.
        let (process, good, unit) = (
            ProcessId::from_bytes([1; 32]),
            GoodId::from_bytes([2; 32]),
            UnitId::from_bytes([3; 32]),
        );
        let input = InputOutputCoefficient {
            process_id: process,
            good_id: good,
            unit_id: unit,
            quantity_per_batch: 2,
            stops: InputStop::All,
        };
        let tables = Tables {
            inputs_of: BTreeMap::from([(process, vec![&input])]),
            ..Tables::default()
        };
        let mut prices = Prices {
            wage: BTreeMap::new(),
            paid: BTreeMap::from([((site(1), good, unit), 3)]),
            input: BTreeMap::from([((good, unit), 90)]),
            offer: BTreeMap::new(),
        };
        assert_eq!(
            batch_inputs(&tables, &prices, (site(1), process)),
            Ok(Some(6))
        );
        assert_eq!(
            batch_inputs(&tables, &prices, (site(2), process)),
            Ok(Some(180))
        );
        prices.input.clear();
        assert_eq!(batch_inputs(&tables, &prices, (site(2), process)), Ok(None));
    }

    #[test]
    fn a_stocked_input_leaves_room_only_beyond_the_paid_for_plans() {
        assert_eq!(input_room(100, 100, 5), Ok(0));
        assert_eq!(input_room(100, 120, 5), Ok(0));
        assert_eq!(input_room(100, 60, 5), Ok(8));
        assert_eq!(
            input_room(100, 60, 0),
            Err(MaterialCircuitError::Arithmetic)
        );
    }

    fn terms(member: u8, compensation: LaborCompensation) -> EmploymentTerms {
        EmploymentTerms {
            member_id: StaffingMemberId::from_bytes([member; 32]),
            site_id: site(1),
            unit_id: UnitId::from_bytes([1; 32]),
            payee: FinalDemandPrincipalId::from_bytes([9; 32]),
            compensation,
        }
    }

    fn wage(micro: i128) -> LaborCompensation {
        LaborCompensation::Wage(Currency::from_micro_units(micro))
    }

    fn offered(rows: &[(u8, u64)]) -> BTreeMap<StaffingMemberId, u64> {
        rows.iter()
            .map(|&(member, hours)| (StaffingMemberId::from_bytes([member; 32]), hours))
            .collect()
    }

    fn pair() -> (SiteId, UnitId) {
        (site(1), UnitId::from_bytes([1; 32]))
    }

    #[test]
    fn the_spare_money_reads_the_same_hour() {
        // A wage of 20,000,000 and a working owner who offered the same hours: an hour costs 10,000,000, so a
        // batch of 10 hours is 100,000,000 in the outlay.
        let rows = [
            terms(1, wage(20_000_000)),
            terms(2, LaborCompensation::WorkingOwner),
        ];
        let wages = mean_wages(&rows, &offered(&[(1, 25), (2, 25)])).expect("the sums fit");
        assert_eq!(wages, BTreeMap::from([(pair(), 10_000_000)]));
        assert_eq!(
            outlay(&[(10, wages.get(&pair()).copied())], &[], &[]),
            Ok(Some(100_000_000))
        );
    }

    #[test]
    fn a_pair_of_owners_alone_has_no_wage() {
        let rows = [
            terms(1, LaborCompensation::WorkingOwner),
            terms(2, LaborCompensation::UnpaidFamily),
        ];
        assert_eq!(
            mean_wages(&rows, &offered(&[(1, 25), (2, 25)])),
            Ok(BTreeMap::new())
        );
    }

    #[test]
    fn a_pair_whose_members_offered_nothing_keeps_its_largest_wage() {
        let rows = [
            terms(1, wage(20_000_000)),
            terms(2, wage(30_000_000)),
            terms(3, LaborCompensation::WorkingOwner),
        ];
        assert_eq!(
            mean_wages(&rows, &offered(&[])),
            Ok(BTreeMap::from([(pair(), 30_000_000)]))
        );
    }

    #[test]
    fn the_mean_of_two_wages_is_weighted_by_hours_and_rounded_up() {
        // Hours of 1 and 2 at rates of 10 and 1: 12 / 3 is exactly 4. A rate of 10 for 1 hour and an owner's 2
        // hours: 10 / 3 rounds up to 4.
        let rows = [terms(1, wage(10)), terms(2, wage(1))];
        assert_eq!(
            mean_wages(&rows, &offered(&[(1, 1), (2, 2)])),
            Ok(BTreeMap::from([(pair(), 4)]))
        );
        let rows = [
            terms(1, wage(10)),
            terms(2, LaborCompensation::UnpaidFamily),
        ];
        assert_eq!(
            mean_wages(&rows, &offered(&[(1, 1), (2, 2)])),
            Ok(BTreeMap::from([(pair(), 4)]))
        );
    }

    #[test]
    fn a_sum_that_does_not_fit_is_refused() {
        let rows = [terms(1, wage(i128::MAX))];
        assert_eq!(
            mean_wages(&rows, &offered(&[(1, 2)])),
            Err(MaterialCircuitError::Arithmetic)
        );
    }

    fn site(n: u8) -> SiteId {
        SiteId::from_bytes([n; 32])
    }

    fn service(requested: u64, planned: u64) -> ServiceMarketReceipt {
        ServiceMarketReceipt {
            period: 1,
            next_period: 2,
            process_id: ProcessId::from_bytes([1; 32]),
            site_id: site(1),
            good_id: GoodId::from_bytes([1; 32]),
            unit_id: UnitId::from_bytes([1; 32]),
            requested_quantity: requested,
            admitted_quantity: 0,
            performed_quantity: 0,
            available_capacity: 0,
            direct_cost: Currency::from_micro_units(0),
            old_price: Currency::from_micro_units(0),
            next_price: Currency::from_micro_units(0),
            reason: ServicePriceDecision::Hold,
            planned_quantity: planned,
        }
    }

    fn restock(supplier: SiteId, desired: u64, admitted: u64) -> ProcurementReceipt {
        ProcurementReceipt {
            period: 1,
            order_id: OrderId::from_bytes([1; 32]),
            buyer_site_id: site(9),
            supplier_site_id: supplier,
            good_id: GoodId::from_bytes([1; 32]),
            unit_id: UnitId::from_bytes([1; 32]),
            on_hand: 0,
            outstanding_inbound: 0,
            target_stock: 0,
            desired_quantity: desired,
            admitted_quantity: admitted,
            unit_price: Currency::from_micro_units(0),
        }
    }

    fn household(retailer: SiteId, requested: u64, admitted: u64) -> HouseholdDemandReceipt {
        HouseholdDemandReceipt {
            period: 1,
            principal_id: FinalDemandPrincipalId::from_bytes([1; 32]),
            retailer_site_id: retailer,
            good_id: GoodId::from_bytes([1; 32]),
            unit_id: UnitId::from_bytes([1; 32]),
            order_id: OrderId::from_bytes([2; 32]),
            opening_stock: 0,
            required_quantity: 0,
            desired_quantity: 0,
            requested_quantity: requested,
            admitted_quantity: admitted,
            fulfilled_quantity: 0,
            expired_quantity: 0,
            unit_price: Currency::from_micro_units(0),
        }
    }

    fn key(n: u8) -> StockKey {
        (
            site(n),
            GoodId::from_bytes([1; 32]),
            UnitId::from_bytes([1; 32]),
        )
    }

    #[test]
    fn a_workplace_asked_nothing_plans_nothing_more() {
        assert_eq!(affordable(0, 23_000_000, 1_000_000_000_000), Ok(0));
        let rows = unpaid_asking(
            &[service(36, 36), service(30, 40)],
            &[restock(site(2), 10, 10)],
            &[household(site(3), 5, 5)],
            |_| 0,
        );
        assert_eq!(rows, Ok(BTreeMap::new()));
    }

    #[test]
    fn a_service_asked_above_its_paid_plan_is_unpaid_for_the_difference() {
        let rows = unpaid_asking(&[service(40, 36)], &[], &[], |_| 0);
        assert_eq!(rows, Ok(BTreeMap::from([(key(1), 4)])));
    }

    #[test]
    fn a_service_planned_above_its_asking_has_nothing_unpaid() {
        let rows = unpaid_asking(&[service(36, 40)], &[], &[], |_| 0);
        assert_eq!(rows, Ok(BTreeMap::new()));
    }

    #[test]
    fn restock_and_household_asking_add_at_their_sellers() {
        let rows = unpaid_asking(
            &[],
            &[restock(site(2), 40, 30)],
            &[household(site(3), 40, 35)],
            |at| if at == key(3) { 3 } else { 0 },
        );
        assert_eq!(rows, Ok(BTreeMap::from([(key(2), 10), (key(3), 2)])));
    }

    #[test]
    fn priced_out_is_not_counted_twice() {
        let rows = unpaid_asking(&[], &[], &[household(site(3), 5, 0)], |_| 9);
        assert_eq!(rows, Ok(BTreeMap::new()));
    }
}
