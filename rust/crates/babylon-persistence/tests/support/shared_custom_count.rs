//! Count and try shared custom on the rebuilt country (Task 1 of the shared custom plan).
//!
//! Arithmetic on the compiled opening, with no engine change: it deals each household account's ask of a
//! product over several sellers (C2, C3), counts the rows, markets and orders that follow, and tries the
//! services of period 1 in two ways of moving what a short seller could not serve. Prices stay posted, a
//! seller serves at most its supply, and nothing is played. Whole numbers only: quantities are `u64`,
//! products `u128`, money `i128` millionths; every division names its rounding; overflow is refused.
//! No hash-map order decides anything: ordered maps and sorted runs only.
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    AccountId, CircuitAccounting, CommodityKind, FinalDemandPrincipalId, GoodId, HouseholdCohort,
    HouseholdNeed, MarketClearingPolicy, MaterialCatalog, MaterialCircuitState, MerchantRole,
    ProcessId, RecurringEconomy, SiteId, UnitId, MAX_HOUSEHOLD_NEEDS, MAX_MATERIAL_CIRCUIT_ROWS,
    MAX_MATERIAL_ORDER_PRINCIPALS, MAX_MONEY_TRANSFERS_PER_PERIOD, MAX_SERVICE_CONNECTIONS,
    MAX_SERVICE_ORDERS, MAX_SERVICE_RECEIPTS_PER_PERIOD,
};
use babylon_persistence::economic_catalog::{CompiledEconomicOpening, EconomicOpening};
use babylon_persistence::national_economy::NationalGamePolicy;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Formatter, Write as _};
use std::time::Instant;

/// The first period: the rows of capacity, labor and plan that the count reads are those of it.
const FIRST_PERIOD: u64 = 1;
/// The most lines the print may hold.
const MAX_LINES: usize = 400;
/// "fits" or "DOES NOT FIT" for a count against a bound.
fn fit(value: u64, bound: u64) -> &'static str {
    if value <= bound {
        "fits"
    } else {
        "DOES NOT FIT"
    }
}
/// Family 7 and family 13 of the register (these limits do not bind today: the register refuses market
/// clearings, `register.rs:1900-1907`): `receipt_row_limit` (`babylon-tick` `register.rs:1648-1663`).
const REGISTER_FAMILY_7: u64 = 65_536;
/// Family 6, handling.
const REGISTER_FAMILY_6: u64 = 131_072;
/// Family 13, household demand.
const REGISTER_FAMILY_13: u64 = 65_536;
/// A ratio's whole, in millionths.
const MILLION: u128 = 1_000_000;

/// What stops the count.
#[derive(Debug)]
pub enum CountError {
    /// A sum or product that does not fit.
    Arithmetic(&'static str),
    /// A row the count needs and the opening does not hold.
    Unread(&'static str),
    /// A refusal of the engine's own arithmetic.
    Engine(String),
    /// The print is longer than the bound.
    TooLong(usize),
}

impl std::fmt::Display for CountError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Arithmetic(what) => write!(f, "{what} does not fit"),
            Self::Unread(what) => write!(f, "could not read: {what}"),
            Self::Engine(what) => write!(f, "the engine refuses: {what}"),
            Self::TooLong(lines) => write!(f, "the print is {lines} lines, over {MAX_LINES}"),
        }
    }
}

type Result<T> = std::result::Result<T, CountError>;
type Product = (GoodId, UnitId);
type Account = FinalDemandPrincipalId;

fn engine<E: std::fmt::Debug>(error: E) -> CountError {
    CountError::Engine(format!("{error:?}"))
}

fn count(len: usize) -> u64 {
    u64::try_from(len).unwrap_or(u64::MAX)
}

fn narrow(value: u128, what: &'static str) -> Result<u64> {
    u64::try_from(value).map_err(|_| CountError::Arithmetic(what))
}

fn total(mut values: impl Iterator<Item = u64>, what: &'static str) -> Result<u64> {
    values.try_fold(0_u64, |sum, value| {
        sum.checked_add(value).ok_or(CountError::Arithmetic(what))
    })
}

/// `part x 1,000,000 / whole`, rounded down; `None` for a whole of 0.
fn millionths(part: u128, whole: u128) -> Option<u128> {
    part.checked_mul(MILLION)?.checked_div(whole)
}

fn show(ratio: Option<u128>) -> String {
    ratio.map_or_else(|| "n/a".to_string(), |value| value.to_string())
}

fn short(site: SiteId) -> String {
    let bytes = site.as_bytes();
    format!(
        "{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3]
    )
}

fn state_of(location: EconomicLocation) -> Option<[u8; 2]> {
    match location {
        EconomicLocation::County(county) => Some(county.geoid().state_fips()),
        _ => None,
    }
}

fn state_text(state: [u8; 2]) -> String {
    String::from_utf8_lossy(&state).into_owned()
}

// ---------------------------------------------------------------------------------------------------------
// The split: floors plus largest remainder, ties to the lower index.
// ---------------------------------------------------------------------------------------------------------

struct Split {
    parts: Vec<u128>,
    leftover: u128,
}

/// `total` over `weights`: each part `floor(total x w / sum)`, then the leftover units one each to the
/// largest remainders, ties to the lower index. Weights that are all 0 take nothing (the caller says what
/// is equal).
fn split(total: u128, weights: &[u128]) -> Result<Split> {
    let sum = weights
        .iter()
        .try_fold(0_u128, |sum, &w| sum.checked_add(w))
        .ok_or(CountError::Arithmetic("the sum of a split's weights"))?;
    if sum == 0 {
        if total == 0 {
            return Ok(Split {
                parts: vec![0; weights.len()],
                leftover: 0,
            });
        }
        return Err(CountError::Unread(
            "a split of units over weights that are all 0",
        ));
    }
    let mut parts = Vec::with_capacity(weights.len());
    let mut remainders = Vec::with_capacity(weights.len());
    let mut given = 0_u128;
    for (index, &weight) in weights.iter().enumerate() {
        let product = total
            .checked_mul(weight)
            .ok_or(CountError::Arithmetic("a split's product"))?;
        parts.push(product / sum);
        remainders.push((Reverse(product % sum), index));
        given += product / sum;
    }
    let leftover = total - given;
    remainders.sort_unstable();
    let extra =
        usize::try_from(leftover).map_err(|_| CountError::Arithmetic("a split's leftover"))?;
    for &(_, index) in remainders.iter().take(extra) {
        parts[index] += 1;
    }
    Ok(Split { parts, leftover })
}

/// `split` of whole units: the parts and the leftover units the remainders handed out.
fn split_units(total: u64, weights: &[u64]) -> Result<(Vec<u64>, u64)> {
    let wide: Vec<u128> = weights.iter().map(|&w| u128::from(w)).collect();
    let done = split(u128::from(total), &wide)?;
    let parts = done
        .parts
        .into_iter()
        .map(|part| narrow(part, "a split's part"))
        .collect::<Result<Vec<u64>>>()?;
    Ok((parts, narrow(done.leftover, "a split's leftover")?))
}

/// `split_units`, except that weights that are all 0 are taken as equal.
fn split_or_equal(total: u64, weights: &[u64]) -> Result<(Vec<u64>, u64)> {
    if weights.iter().all(|&w| w == 0) {
        return split_units(total, &vec![1; weights.len()]);
    }
    split_units(total, weights)
}

// ---------------------------------------------------------------------------------------------------------
// The country as the opening holds it.
// ---------------------------------------------------------------------------------------------------------

/// One household account: where it is and what it holds.
#[derive(Clone, Copy)]
struct AccountSeed {
    place: EconomicLocation,
    cash: i128,
}

/// What kind of product a seller sells, and where the buyers of it are dealt.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Class {
    /// A good, bought at the shops of the account's own place.
    Goods,
    /// A service of the country: every domestic seller, its own state first.
    CountryService,
    /// Any other private service: the account's state.
    StateService,
    /// Not in the paying order, or an account outside the counties: unchanged.
    Unchanged,
}

impl Class {
    const fn is_service(self) -> bool {
        matches!(self, Self::CountryService | Self::StateService)
    }
}

struct Country<'a> {
    catalog: &'a MaterialCatalog,
    state: &'a MaterialCircuitState,
    recurring: &'a RecurringEconomy,
    keys: BTreeMap<Product, String>,
    paying: BTreeMap<Product, usize>,
    services: BTreeSet<Product>,
    wide_services: BTreeSet<Product>,
    accounts: BTreeMap<Account, AccountSeed>,
    site_place: BTreeMap<SiteId, EconomicLocation>,
    prices: BTreeMap<(SiteId, Product), i128>,
    labor: BTreeMap<(SiteId, UnitId), u64>,
    notes: Vec<String>,
}

impl<'a> Country<'a> {
    fn read(
        opening: &'a EconomicOpening,
        compiled: &'a CompiledEconomicOpening,
        policy: &NationalGamePolicy,
    ) -> Result<Self> {
        let catalog = &compiled.catalog;
        let state = &compiled.state;
        let CircuitAccounting::Monetary(book) = &state.accounting else {
            return Err(CountError::Unread("a monetary opening"));
        };
        let recurring = book
            .recurring
            .as_deref()
            .ok_or(CountError::Unread("a recurring economy"))?;
        let clearing = catalog
            .market_clearing
            .as_ref()
            .ok_or(CountError::Unread("a market policy"))?;
        let keys: BTreeMap<Product, String> = opening
            .commodity_labels
            .iter()
            .map(|row| ((row.good_id, row.unit_id), row.key.clone()))
            .collect();
        let paying = clearing
            .paying_order
            .iter()
            .enumerate()
            .map(|(place, &product)| (product, place))
            .collect();
        let services = catalog
            .commodities
            .iter()
            .filter(|row| matches!(row.kind, CommodityKind::PeriodService { .. }))
            .map(|row| (row.good_id, row.unit_id))
            .collect();
        let wide_services = keys
            .iter()
            .filter(|(_, key)| policy.country_services.iter().any(|k| k == *key))
            .map(|(&product, _)| product)
            .collect();
        let accounts = opening
            .households
            .iter()
            .map(|seed| {
                (
                    seed.principal_id,
                    AccountSeed {
                        place: seed.location,
                        cash: seed.opening_cash.micro_units(),
                    },
                )
            })
            .collect();
        let site_place = opening
            .sites
            .iter()
            .map(|site| (site.site_id, site.location))
            .collect();
        let prices = recurring
            .offers
            .iter()
            .map(|offer| {
                (
                    (offer.site_id, (offer.good_id, offer.unit_id)),
                    offer.unit_price.micro_units(),
                )
            })
            .collect();
        let mut labor = BTreeMap::<(SiteId, UnitId), u64>::new();
        for row in state.labor.iter().filter(|row| row.period == FIRST_PERIOD) {
            let held = labor.entry((row.site_id, row.unit_id)).or_default();
            *held = held
                .checked_add(row.available)
                .ok_or(CountError::Arithmetic("a site's labor hours"))?;
        }
        Ok(Self {
            catalog,
            state,
            recurring,
            keys,
            paying,
            services,
            wide_services,
            accounts,
            site_place,
            prices,
            labor,
            notes: Vec::new(),
        })
    }

    fn clearing(&self) -> Result<&MarketClearingPolicy> {
        self.catalog
            .market_clearing
            .as_ref()
            .ok_or(CountError::Unread("a market policy"))
    }

    fn key(&self, product: Product) -> &str {
        self.keys.get(&product).map_or("?", String::as_str)
    }

    fn class(&self, account: Account, product: Product) -> Class {
        let domestic = self
            .accounts
            .get(&account)
            .is_some_and(|seed| state_of(seed.place).is_some());
        if !domestic || !self.paying.contains_key(&product) {
            return Class::Unchanged;
        }
        if !self.services.contains(&product) {
            Class::Goods
        } else if self.wide_services.contains(&product) {
            Class::CountryService
        } else {
            Class::StateService
        }
    }

    fn price(&self, site: SiteId, product: Product) -> i128 {
        self.prices.get(&(site, product)).copied().unwrap_or(0)
    }

    fn state_of_account(&self, account: Account) -> Option<[u8; 2]> {
        self.accounts
            .get(&account)
            .and_then(|seed| state_of(seed.place))
    }
}

// ---------------------------------------------------------------------------------------------------------
// What a seller can make: its reach, and its plan's ceiling.
// ---------------------------------------------------------------------------------------------------------

/// A seller of one product in one place. For a service `reach` is in the product's units and `plan` the
/// plan's ceiling `min(reach, planned batches of period 1 x units a batch)`; for a shop both are its
/// people's hours.
#[derive(Clone, Copy, Debug)]
struct Seller {
    site: SiteId,
    place: EconomicLocation,
    reach: u64,
    plan: u64,
}

/// `process_outputs` is the row `potential_output` (`services/close.rs`) reads: the process's output site,
/// product and units a batch; the planned batches are `production_commitments` of period 1.
fn capacities(country: &mut Country<'_>) -> Result<BTreeMap<(SiteId, Product), (u64, u64)>> {
    let state = country.state;
    let machines: BTreeMap<(ProcessId, SiteId), u64> = state
        .capacities
        .iter()
        .filter(|row| row.period == FIRST_PERIOD)
        .map(|row| ((row.process_id, row.site_id), row.available_batches))
        .collect();
    let planned: BTreeMap<(ProcessId, SiteId), u64> = state
        .production_commitments
        .iter()
        .filter(|row| row.period == FIRST_PERIOD)
        .map(|row| ((row.process_id, row.site_id), row.planned_batches))
        .collect();
    let mut coefficients = BTreeMap::<ProcessId, Vec<(UnitId, u64)>>::new();
    for row in &country.catalog.labor_coefficients {
        coefficients
            .entry(row.process_id)
            .or_default()
            .push((row.unit_id, row.quantity_per_batch));
    }
    let mut reach = BTreeMap::<(SiteId, Product), (u64, u64)>::new();
    let (mut without_machines, mut several) = (0_u64, 0_u64);
    for output in &country.catalog.process_outputs {
        let key = (output.process_id, output.site_id);
        let Some(&available) = machines.get(&key) else {
            without_machines += 1;
            continue;
        };
        let mut batches = available;
        for &(unit, per_batch) in coefficients.get(&output.process_id).into_iter().flatten() {
            let have = country
                .labor
                .get(&(output.site_id, unit))
                .copied()
                .unwrap_or(0);
            if let Some(by_labor) = have.checked_div(per_batch) {
                batches = batches.min(by_labor);
            }
        }
        let made = batches
            .checked_mul(output.quantity_per_batch)
            .ok_or(CountError::Arithmetic("a seller's reach"))?;
        let plan = planned
            .get(&key)
            .copied()
            .unwrap_or(0)
            .checked_mul(output.quantity_per_batch)
            .ok_or(CountError::Arithmetic("a seller's plan"))?
            .min(made);
        let entry = reach
            .entry((output.site_id, (output.good_id, output.unit_id)))
            .or_insert((0, 0));
        if entry.0 > 0 {
            several += 1;
        }
        entry.0 = entry
            .0
            .checked_add(made)
            .ok_or(CountError::Arithmetic("a seller's reach"))?;
        entry.1 = entry
            .1
            .checked_add(plan)
            .ok_or(CountError::Arithmetic("a seller's plan"))?;
    }
    if machines.is_empty() {
        country.notes.push(format!(
            "could not read: machines' batches of period {FIRST_PERIOD}, the state holds no capacity row of it"
        ));
    }
    if planned.is_empty() {
        country.notes.push(format!(
            "could not read: planned batches of period {FIRST_PERIOD}, the state holds no commitment of it"
        ));
    }
    if without_machines > 0 {
        country.notes.push(format!(
            "{without_machines} process outputs have no capacity row in period {FIRST_PERIOD}: left out of every reach"
        ));
    }
    if several > 0 {
        country.notes.push(format!(
            "{several} (site, product) pairs have several processes: each process took the site's whole labor"
        ));
    }
    Ok(reach)
}

/// Every seller of a product, sorted by site id: services from the offers at a domestic place, shops from
/// the retail merchants that offer the good.
fn sellers(country: &mut Country<'_>) -> Result<BTreeMap<Product, Vec<Seller>>> {
    let caps = capacities(country)?;
    let shops: BTreeMap<SiteId, UnitId> = country
        .catalog
        .merchants
        .iter()
        .filter(|row| row.role == MerchantRole::Retail)
        .map(|row| (row.site_id, row.labor_unit_id))
        .collect();
    let mut by_product = BTreeMap::<Product, Vec<Seller>>::new();
    for offer in &country.recurring.offers {
        let product = (offer.good_id, offer.unit_id);
        if !country.paying.contains_key(&product) {
            continue;
        }
        let Some(&place) = country.site_place.get(&offer.site_id) else {
            continue;
        };
        if state_of(place).is_none() {
            continue;
        }
        let (reach, plan) = if country.services.contains(&product) {
            caps.get(&(offer.site_id, product))
                .copied()
                .unwrap_or((0, 0))
        } else if let Some(&unit) = shops.get(&offer.site_id) {
            let hours = country
                .labor
                .get(&(offer.site_id, unit))
                .copied()
                .unwrap_or(0);
            (hours, hours)
        } else {
            continue;
        };
        by_product.entry(product).or_default().push(Seller {
            site: offer.site_id,
            place,
            reach,
            plan,
        });
    }
    for list in by_product.values_mut() {
        list.sort_unstable_by_key(|seller| seller.site);
    }
    Ok(by_product)
}

// ---------------------------------------------------------------------------------------------------------
// The asks: what each account uses a period.
// ---------------------------------------------------------------------------------------------------------

/// One account's purchase row today and what it asks of the product.
struct Ask {
    account: Account,
    product: Product,
    class: Class,
    today: SiteId,
    need: u64,
    wants: Vec<u64>,
    target: u64,
    total: u64,
}

fn asks(country: &Country<'_>) -> Result<Vec<Ask>> {
    let cohorts: BTreeMap<Account, &HouseholdCohort> = country
        .recurring
        .households
        .iter()
        .map(|cohort| (cohort.principal_id, cohort))
        .collect();
    let needs: BTreeMap<(Account, Product), &HouseholdNeed> = country
        .catalog
        .household_needs
        .iter()
        .map(|need| ((need.principal_id, (need.good_id, need.unit_id)), need))
        .collect();
    let clearing = country.clearing()?;
    let mut out = Vec::with_capacity(country.recurring.household_purchases.len());
    for row in &country.recurring.household_purchases {
        let product = (row.good_id, row.unit_id);
        let cohort = cohorts
            .get(&row.principal_id)
            .ok_or(CountError::Unread("a cohort for a purchase row"))?;
        let mut need = 0;
        let mut wants = Vec::new();
        if row.enabled {
            if let Some(found) = needs.get(&(row.principal_id, product)) {
                need = found
                    .required_quantity(cohort)
                    .map_err(engine)?
                    .min(row.maximum_purchase);
            }
            for want in clearing
                .wants_of(row.principal_id)
                .iter()
                .filter(|want| (want.good_id, want.unit_id) == product)
            {
                wants.push(want.quantity(cohort).map_err(engine)?);
            }
        }
        let sum = total(wants.iter().copied(), "a row's wants")?
            .checked_add(need)
            .ok_or(CountError::Arithmetic("a row's ask"))?;
        out.push(Ask {
            account: row.principal_id,
            product,
            class: country.class(row.principal_id, product),
            today: row.retailer_site_id,
            need,
            wants,
            target: row.target_closing_stock,
            total: sum,
        });
    }
    out.sort_by_key(|ask| (ask.account, ask.product));
    Ok(out)
}

// ---------------------------------------------------------------------------------------------------------
// The dealing (C2 and C3).
// ---------------------------------------------------------------------------------------------------------

/// One row of an account: a seller and the units a period it takes from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Row {
    site: SiteId,
    units: u64,
}

type Rows = BTreeMap<(Account, Product), Vec<Row>>;

/// What the dealing counted.
#[derive(Default)]
struct DealStats {
    c3_added: BTreeMap<Product, u64>,
    dropped: BTreeMap<Product, u64>,
    no_room: BTreeMap<(Product, [u8; 2]), u64>,
    ask_zero: BTreeMap<Product, u64>,
    no_seller: BTreeMap<Product, u64>,
}

fn bump(map: &mut BTreeMap<Product, u64>, product: Product, by: u64) {
    *map.entry(product).or_default() += by;
}

/// Gives one unit of the only row to the first candidate that is not the row's seller. Returns whether it
/// did.
fn add_second(rows: &mut Vec<Row>, candidates: impl Iterator<Item = SiteId>) -> bool {
    let held = rows[0].site;
    let Some(other) = candidates.into_iter().find(|&site| site != held) else {
        return false;
    };
    rows[0].units -= 1;
    rows.push(Row {
        site: other,
        units: 1,
    });
    rows.sort_unstable_by_key(|row| row.site);
    true
}

/// Goods: each ask split over the shops of the account's place in proportion to their hours.
fn deal_goods(ask: &Ask, shops: &[Seller], stats: &mut DealStats) -> Result<Vec<Row>> {
    if shops.is_empty() {
        bump(&mut stats.no_seller, ask.product, 1);
        return Ok(vec![Row {
            site: ask.today,
            units: ask.total,
        }]);
    }
    if ask.total == 0 {
        bump(&mut stats.ask_zero, ask.product, 1);
        return Ok(vec![Row {
            site: ask.today,
            units: 0,
        }]);
    }
    let weights: Vec<u64> = shops.iter().map(|shop| shop.reach).collect();
    let (parts, _) = split_or_equal(ask.total, &weights)?;
    let wanted = if weights.iter().all(|&w| w == 0) {
        shops.len()
    } else {
        weights.iter().filter(|&&w| w > 0).count()
    };
    let mut rows: Vec<Row> = shops
        .iter()
        .zip(&parts)
        .filter(|(_, &part)| part > 0)
        .map(|(shop, &part)| Row {
            site: shop.site,
            units: part,
        })
        .collect();
    bump(&mut stats.dropped, ask.product, count(wanted - rows.len()));
    if rows.len() == 1
        && shops.len() >= 2
        && ask.total >= 2
        && add_second(&mut rows, shops.iter().map(|shop| shop.site))
    {
        bump(&mut stats.c3_added, ask.product, 1);
    }
    Ok(rows)
}

/// The sellers of one service, indexed by place and by state, with the units dealt to each so far.
struct Dealer<'a> {
    sellers: &'a [Seller],
    country_wide: bool,
    by_place: BTreeMap<EconomicLocation, Vec<usize>>,
    state_places: BTreeMap<[u8; 2], Vec<EconomicLocation>>,
    all_places: Vec<EconomicLocation>,
    taken: Vec<u64>,
    rows: BTreeMap<usize, BTreeMap<SiteId, u64>>,
}

impl<'a> Dealer<'a> {
    fn new(sellers: &'a [Seller], class: Class) -> Self {
        let country_wide = class == Class::CountryService;
        let mut by_place = BTreeMap::<EconomicLocation, Vec<usize>>::new();
        for (index, seller) in sellers.iter().enumerate() {
            by_place.entry(seller.place).or_default().push(index);
        }
        let mut state_places = BTreeMap::<[u8; 2], Vec<EconomicLocation>>::new();
        for &place in by_place.keys() {
            if let Some(state) = state_of(place) {
                state_places.entry(state).or_default().push(place);
            }
        }
        let all_places = by_place.keys().copied().collect();
        Self {
            sellers,
            country_wide,
            by_place,
            state_places,
            all_places,
            taken: vec![0; sellers.len()],
            rows: BTreeMap::new(),
        }
    }

    fn give(&mut self, ask: usize, seller: usize, units: u64) {
        if units == 0 {
            return;
        }
        self.taken[seller] += units;
        *self
            .rows
            .entry(ask)
            .or_default()
            .entry(self.sellers[seller].site)
            .or_default() += units;
    }

    /// The places an account visits after its own, in order: where it is dealt today when that is another
    /// place of the area; a country service's own state; the rest of the area, by location id.
    fn visiting(
        &self,
        own: EconomicLocation,
        state: [u8; 2],
        today: Option<EconomicLocation>,
    ) -> Vec<EconomicLocation> {
        let mut seen = BTreeSet::from([own]);
        let mut order = Vec::new();
        let in_area = |place: EconomicLocation| self.country_wide || state_of(place) == Some(state);
        let mut sources: Vec<EconomicLocation> = Vec::new();
        sources.extend(today.filter(|&place| in_area(place)));
        sources.extend(self.state_places.get(&state).into_iter().flatten().copied());
        if self.country_wide {
            sources.extend(self.all_places.iter().copied());
        }
        for place in sources {
            if self.by_place.contains_key(&place) && seen.insert(place) {
                order.push(place);
            }
        }
        order
    }

    /// Takes up to `rest` units from the sellers of a place that have room, in proportion to their room.
    fn take(&mut self, place: EconomicLocation, rest: u64, ask: usize) -> Result<u64> {
        let Some(indexes) = self.by_place.get(&place).cloned() else {
            return Ok(0);
        };
        let rooms: Vec<u64> = indexes
            .iter()
            .map(|&i| self.sellers[i].reach.saturating_sub(self.taken[i]))
            .collect();
        let room = total(rooms.iter().copied(), "a place's room")?;
        let take = rest.min(room);
        if take == 0 {
            return Ok(0);
        }
        let (parts, _) = split_units(take, &rooms)?;
        for (&seller, &part) in indexes.iter().zip(&parts) {
            self.give(ask, seller, part);
        }
        Ok(take)
    }

    /// The units no seller of the area had room for: over its own place's sellers by reach, else over the
    /// rows it holds, else at the seller it has today.
    fn no_room(
        &mut self,
        ask: usize,
        own: EconomicLocation,
        today: SiteId,
        rest: u64,
    ) -> Result<()> {
        if let Some(indexes) = self.by_place.get(&own).cloned() {
            let weights: Vec<u64> = indexes.iter().map(|&i| self.sellers[i].reach).collect();
            let (parts, _) = split_or_equal(rest, &weights)?;
            for (&seller, &part) in indexes.iter().zip(&parts) {
                self.give(ask, seller, part);
            }
            return Ok(());
        }
        let held: Vec<(SiteId, u64)> = self
            .rows
            .get(&ask)
            .map(|rows| rows.iter().map(|(&site, &units)| (site, units)).collect())
            .unwrap_or_default();
        if held.is_empty() {
            *self.rows.entry(ask).or_default().entry(today).or_default() += rest;
            return Ok(());
        }
        let weights: Vec<u64> = held.iter().map(|&(_, units)| units).collect();
        let (parts, _) = split_or_equal(rest, &weights)?;
        for (&(site, _), &part) in held.iter().zip(&parts) {
            if part > 0 {
                *self.rows.entry(ask).or_default().entry(site).or_default() += part;
            }
        }
        Ok(())
    }

    /// The sellers an account would try for a second row: its own place's, then the places it visits.
    fn candidates(&self, own: EconomicLocation, visiting: &[EconomicLocation]) -> Vec<SiteId> {
        std::iter::once(&own)
            .chain(visiting)
            .filter_map(|place| self.by_place.get(place))
            .flatten()
            .map(|&i| self.sellers[i].site)
            .collect()
    }

    fn area_size(&self, state: [u8; 2]) -> usize {
        if self.country_wide {
            self.sellers.len()
        } else {
            self.state_places
                .get(&state)
                .into_iter()
                .flatten()
                .filter_map(|place| self.by_place.get(place))
                .map(Vec::len)
                .sum()
        }
    }
}

/// The geography of an ask: the account's place and state, and the place of the seller it has today.
struct Geo {
    own: EconomicLocation,
    state: [u8; 2],
    today: Option<EconomicLocation>,
}

fn geo_of(country: &Country<'_>, ask: &Ask) -> Result<Geo> {
    let seed = country
        .accounts
        .get(&ask.account)
        .ok_or(CountError::Unread("an account of a purchase row"))?;
    Ok(Geo {
        own: seed.place,
        state: state_of(seed.place).ok_or(CountError::Unread("a domestic account"))?,
        today: country.site_place.get(&ask.today).copied(),
    })
}

/// One service: the place dealing (`K >= A` splits by reach; `K < A` deals `ask x K / A`), then the rest,
/// then what no seller had room for, then C3.
fn deal_service(
    country: &Country<'_>,
    product: Product,
    asked: &[&Ask],
    list: &[Seller],
    stats: &mut DealStats,
) -> Result<Vec<Vec<Row>>> {
    let class = asked.first().map(|ask| ask.class);
    let mut dealer = Dealer::new(list, class.unwrap_or(Class::StateService));
    let geos: Vec<Geo> = asked
        .iter()
        .map(|ask| geo_of(country, ask))
        .collect::<Result<_>>()?;
    let mut in_place = BTreeMap::<EconomicLocation, Vec<usize>>::new();
    for (index, geo) in geos.iter().enumerate() {
        in_place.entry(geo.own).or_default().push(index);
    }
    let mut rests = Vec::<(u64, usize)>::new();
    for (place, members) in &in_place {
        let Some(indexes) = dealer.by_place.get(place).cloned() else {
            rests.extend(members.iter().map(|&i| (asked[i].total, i)));
            continue;
        };
        let reaches: Vec<u64> = indexes.iter().map(|&i| list[i].reach).collect();
        let k = total(reaches.iter().copied(), "a place's reach")?;
        let demands: Vec<u64> = members.iter().map(|&i| asked[i].total).collect();
        let a = total(demands.iter().copied(), "a place's asks")?;
        let dealt = if k >= a {
            demands.clone()
        } else {
            split_units(k, &demands)?.0
        };
        for (&member, (&units, &demand)) in members.iter().zip(dealt.iter().zip(&demands)) {
            if units > 0 {
                let (parts, _) = split_or_equal(units, &reaches)?;
                let positive = reaches.iter().filter(|&&r| r > 0).count();
                let made = parts.iter().filter(|&&p| p > 0).count();
                bump(
                    &mut stats.dropped,
                    product,
                    count(positive.saturating_sub(made)),
                );
                for (&seller, &part) in indexes.iter().zip(&parts) {
                    dealer.give(member, seller, part);
                }
            }
            if demand > units {
                rests.push((demand - units, member));
            }
        }
    }
    rests.sort_unstable_by_key(|&(rest, index)| (Reverse(rest), asked[index].account));
    for (rest, index) in rests {
        let geo = &geos[index];
        let mut left = rest;
        for place in dealer.visiting(geo.own, geo.state, geo.today) {
            if left == 0 {
                break;
            }
            left -= dealer.take(place, left, index)?;
        }
        if left > 0 {
            *stats.no_room.entry((product, geo.state)).or_default() += left;
            dealer.no_room(index, geo.own, asked[index].today, left)?;
        }
    }
    let mut out = Vec::with_capacity(asked.len());
    for (index, ask) in asked.iter().enumerate() {
        let geo = &geos[index];
        let mut rows: Vec<Row> = dealer
            .rows
            .get(&index)
            .map(|map| {
                map.iter()
                    .map(|(&site, &units)| Row { site, units })
                    .collect()
            })
            .unwrap_or_default();
        if rows.is_empty() {
            bump(&mut stats.ask_zero, product, 1);
            rows.push(Row {
                site: ask.today,
                units: 0,
            });
        }
        if rows.len() == 1 && ask.total >= 2 && dealer.area_size(geo.state) >= 2 {
            let visiting = dealer.visiting(geo.own, geo.state, geo.today);
            let candidates = dealer.candidates(geo.own, &visiting);
            if add_second(&mut rows, candidates.into_iter()) {
                bump(&mut stats.c3_added, product, 1);
            }
        }
        out.push(rows);
    }
    Ok(out)
}

/// The dealt rows of every account and product the dealing touches, and the rows left as they are.
struct Dealing {
    rows: Rows,
    today: Rows,
    stats: DealStats,
}

fn deal(
    country: &Country<'_>,
    asks: &[Ask],
    by_product: &BTreeMap<Product, Vec<Seller>>,
) -> Result<Dealing> {
    let mut stats = DealStats::default();
    let mut rows = Rows::new();
    let mut today = Rows::new();
    let mut shops = BTreeMap::<(Product, EconomicLocation), Vec<Seller>>::new();
    for (&product, list) in by_product {
        if !country.services.contains(&product) {
            for seller in list {
                shops
                    .entry((product, seller.place))
                    .or_default()
                    .push(*seller);
            }
        }
    }
    let mut service_asks = BTreeMap::<Product, Vec<&Ask>>::new();
    for ask in asks {
        let single = vec![Row {
            site: ask.today,
            units: ask.total,
        }];
        let key = (ask.account, ask.product);
        match ask.class {
            Class::Unchanged => {
                rows.insert(key, single);
            }
            Class::Goods => {
                today.insert(key, single);
                let own = geo_of(country, ask)?.own;
                let list = shops
                    .get(&(ask.product, own))
                    .map_or(&[][..], Vec::as_slice);
                rows.insert(key, deal_goods(ask, list, &mut stats)?);
            }
            Class::CountryService | Class::StateService => {
                today.insert(key, single);
                service_asks.entry(ask.product).or_default().push(ask);
            }
        }
    }
    for (product, asked) in &service_asks {
        let list = by_product.get(product).map_or(&[][..], Vec::as_slice);
        if list.is_empty() {
            for ask in asked {
                bump(&mut stats.no_seller, *product, 1);
                rows.insert(
                    (ask.account, *product),
                    vec![Row {
                        site: ask.today,
                        units: ask.total,
                    }],
                );
            }
            continue;
        }
        let dealt = deal_service(country, *product, asked, list, &mut stats)?;
        for (ask, dealt_rows) in asked.iter().zip(dealt) {
            rows.insert((ask.account, *product), dealt_rows);
        }
    }
    for ask in asks {
        let dealt = rows
            .get(&(ask.account, ask.product))
            .map_or(0, |list| list.iter().map(|row| u128::from(row.units)).sum());
        if dealt != u128::from(ask.total) {
            return Err(CountError::Unread("an account's rows that sum to its ask"));
        }
    }
    Ok(Dealing { rows, today, stats })
}

// ---------------------------------------------------------------------------------------------------------
// The workplaces' asks of the services.
// ---------------------------------------------------------------------------------------------------------

/// A workplace's parts at providers: product, then provider, then (buyer, units), sorted by buyer.
type Workplaces = BTreeMap<Product, BTreeMap<SiteId, Vec<(SiteId, u64)>>>;

/// The workplaces' asks, as `input_shares` (`services/requirements.rs`) works them: the requirement is the
/// buyer's planned batches of period 1 times the quantity a batch, shared over its provider rows by
/// `quantity_per_period` (floors, largest remainder, ties to the lower provider), each at most its row's
/// `maximum_purchase`. Returns the asks, the rows and the rows with a part above 0.
fn workplace_asks(country: &Country<'_>) -> Result<(Workplaces, u64, u64)> {
    let mut planned = BTreeMap::<SiteId, Vec<(ProcessId, u64)>>::new();
    for row in country
        .state
        .production_commitments
        .iter()
        .filter(|row| row.period == FIRST_PERIOD)
    {
        planned
            .entry(row.site_id)
            .or_default()
            .push((row.process_id, row.planned_batches));
    }
    let coefficients: BTreeMap<(ProcessId, Product), u64> = country
        .catalog
        .input_coefficients
        .iter()
        .map(|row| {
            (
                (row.process_id, (row.good_id, row.unit_id)),
                row.quantity_per_batch,
            )
        })
        .collect();
    let mut rows = BTreeMap::<(SiteId, Product), Vec<(SiteId, u64, u64)>>::new();
    for row in &country.catalog.service_inputs {
        let product = (row.good_id, row.unit_id);
        if country.paying.contains_key(&product) && country.services.contains(&product) {
            rows.entry((row.buyer_site_id, product)).or_default().push((
                row.provider_site_id,
                row.quantity_per_period,
                row.maximum_purchase,
            ));
        }
    }
    let mut out = Workplaces::new();
    let (mut all, mut positive) = (0_u64, 0_u64);
    for ((buyer, product), mut list) in rows {
        list.sort_unstable_by_key(|&(provider, _, _)| provider);
        let mut required = 0_u64;
        for &(process, batches) in planned.get(&buyer).into_iter().flatten() {
            let per = coefficients.get(&(process, product)).copied().unwrap_or(0);
            required = batches
                .checked_mul(per)
                .and_then(|made| required.checked_add(made))
                .ok_or(CountError::Arithmetic("a workplace's requirement"))?;
        }
        let weights: Vec<u64> = list.iter().map(|&(_, quantity, _)| quantity).collect();
        let (shares, _) = split_or_equal(required, &weights)?;
        for (&(provider, _, maximum), &share) in list.iter().zip(&shares) {
            let part = share.min(maximum);
            all += 1;
            if part > 0 {
                positive += 1;
                out.entry(product)
                    .or_default()
                    .entry(provider)
                    .or_default()
                    .push((buyer, part));
            }
        }
    }
    for providers in out.values_mut() {
        for list in providers.values_mut() {
            list.sort_unstable();
        }
    }
    Ok((out, all, positive))
}

// ---------------------------------------------------------------------------------------------------------
// The try: period 1's services by arithmetic.
// ---------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SupplyKind {
    Reach,
    Plan,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Stay,
    Forward,
    OrderFree,
}

/// One of the five cases of the try.
#[derive(Clone, Copy, Debug)]
struct Case {
    name: &'static str,
    supply: SupplyKind,
    way: Way,
}

const CASES: [Case; 5] = [
    Case {
        name: "T (today: R, nothing moved)",
        supply: SupplyKind::Reach,
        way: Way::Stay,
    },
    Case {
        name: "R+F",
        supply: SupplyKind::Reach,
        way: Way::Forward,
    },
    Case {
        name: "R+O",
        supply: SupplyKind::Reach,
        way: Way::OrderFree,
    },
    Case {
        name: "P+F",
        supply: SupplyKind::Plan,
        way: Way::Forward,
    },
    Case {
        name: "P+O",
        supply: SupplyKind::Plan,
        way: Way::OrderFree,
    },
];

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Holder {
    Household(Account),
    Site(SiteId),
}

/// One service in one case.
#[derive(Default)]
struct Outcome {
    asks: u64,
    over_before: u64,
    moved: u64,
    over_after: u64,
    households_units: u64,
    unmet_units: u64,
    accounts: u64,
    accounts_unmet: u64,
    figures: Vec<(SiteId, EconomicLocation, u64, u64)>,
}

/// One service market of period 1: who asks what of each seller.
struct Market<'a> {
    sellers: &'a [Seller],
    supply: Vec<u64>,
    parts: Vec<BTreeMap<Account, u64>>,
    workplace: Vec<Vec<(SiteId, u64)>>,
    asked: Vec<u64>,
    held: BTreeMap<Account, Vec<(usize, u64)>>,
    /// Way F: what each short seller served each holder at its one clearing, by seller.
    cleared: Vec<Option<Vec<(Holder, u64)>>>,
}

impl<'a> Market<'a> {
    fn new(
        sellers: &'a [Seller],
        kind: SupplyKind,
        households: &BTreeMap<Account, Vec<Row>>,
        workplace_at: Option<&BTreeMap<SiteId, Vec<(SiteId, u64)>>>,
    ) -> Result<Self> {
        let index: BTreeMap<SiteId, usize> = sellers
            .iter()
            .enumerate()
            .map(|(i, seller)| (seller.site, i))
            .collect();
        let supply = sellers
            .iter()
            .map(|seller| match kind {
                SupplyKind::Reach => seller.reach,
                SupplyKind::Plan => seller.plan,
            })
            .collect();
        let mut parts = vec![BTreeMap::new(); sellers.len()];
        let mut held = BTreeMap::<Account, Vec<(usize, u64)>>::new();
        for (&account, rows) in households {
            for row in rows {
                let at = *index.get(&row.site).ok_or_else(|| {
                    CountError::Engine(format!(
                        "a row at a seller that is not a seller: {}",
                        short(row.site)
                    ))
                })?;
                held.entry(account).or_default().push((at, row.units));
                if row.units > 0 {
                    parts[at].insert(account, row.units);
                }
            }
        }
        for rows in held.values_mut() {
            rows.sort_unstable();
        }
        let mut workplace = vec![Vec::new(); sellers.len()];
        for (&provider, list) in workplace_at.into_iter().flatten() {
            if let Some(&at) = index.get(&provider) {
                workplace[at].clone_from(list);
            }
        }
        let mut market = Self {
            sellers,
            supply,
            parts,
            workplace,
            asked: Vec::new(),
            held,
            cleared: vec![None; sellers.len()],
        };
        market.asked = (0..sellers.len())
            .map(|s| market.sum_at(s))
            .collect::<Result<_>>()?;
        Ok(market)
    }

    fn sum_at(&self, s: usize) -> Result<u64> {
        total(
            self.parts[s]
                .values()
                .copied()
                .chain(self.workplace[s].iter().map(|&(_, units)| units)),
            "a seller's asks",
        )
    }

    /// Every holder at a seller, in order, with its ask.
    fn holders(&self, s: usize) -> Vec<(Holder, u64)> {
        let mut list: Vec<(Holder, u64)> = self.parts[s]
            .iter()
            .map(|(&account, &units)| (Holder::Household(account), units))
            .collect();
        list.extend(
            self.workplace[s]
                .iter()
                .map(|&(buyer, units)| (Holder::Site(buyer), units)),
        );
        list
    }

    /// What each holder is served at a seller: all of its ask, or, where the market is short, a cut in
    /// proportion (floors, largest remainder, ties to the lower holder).
    fn served(&self, s: usize) -> Result<Vec<(Holder, u64, u64)>> {
        let list = self.holders(s);
        let asks: Vec<u64> = list.iter().map(|&(_, units)| units).collect();
        let sum = total(asks.iter().copied(), "a market's asks")?;
        let served = if sum <= self.supply[s] {
            asks.clone()
        } else {
            split_units(self.supply[s], &asks)?.0
        };
        Ok(list
            .into_iter()
            .zip(served)
            .map(|((holder, ask), served)| (holder, ask, served))
            .collect())
    }

    fn move_part(&mut self, account: Account, from: usize, to: usize, units: u64) {
        if let Some(part) = self.parts[from].get_mut(&account) {
            *part -= units;
            if *part == 0 {
                self.parts[from].remove(&account);
            }
        }
        *self.parts[to].entry(account).or_default() += units;
        self.asked[from] -= units;
        self.asked[to] += units;
    }

    /// Way F: the markets clear in the order of the seller ids; what an account's part lost goes to its next
    /// rows in seller order, into the room left after their own asks, never above it.
    fn forward(&mut self) -> Result<u64> {
        let mut moved = 0;
        for s in 0..self.sellers.len() {
            if self.asked[s] <= self.supply[s] {
                continue;
            }
            let first = self.served(s)?;
            self.cleared[s] = Some(
                first
                    .iter()
                    .map(|&(holder, _, served)| (holder, served))
                    .collect(),
            );
            for (holder, ask, served) in first {
                let Holder::Household(account) = holder else {
                    continue;
                };
                let mut lost = ask - served;
                let next: Vec<usize> = self
                    .held
                    .get(&account)
                    .into_iter()
                    .flatten()
                    .map(|&(at, _)| at)
                    .filter(|&at| at > s)
                    .collect();
                for t in next {
                    if lost == 0 {
                        break;
                    }
                    let take = lost.min(self.supply[t].saturating_sub(self.asked[t]));
                    if take > 0 {
                        self.move_part(account, s, t, take);
                        moved += take;
                        lost -= take;
                    }
                }
            }
        }
        Ok(moved)
    }

    /// What leaves the short sellers in way O: the excess, at most the households' parts, in proportion.
    fn leave_short(&mut self) -> Result<BTreeMap<Account, BTreeMap<usize, u64>>> {
        let mut leaves = BTreeMap::<Account, BTreeMap<usize, u64>>::new();
        for s in 0..self.sellers.len() {
            if self.asked[s] <= self.supply[s] {
                continue;
            }
            let accounts: Vec<(Account, u64)> =
                self.parts[s].iter().map(|(&a, &u)| (a, u)).collect();
            let household_total = total(accounts.iter().map(|&(_, u)| u), "households' parts")?;
            let excess = (self.asked[s] - self.supply[s]).min(household_total);
            let weights: Vec<u64> = accounts.iter().map(|&(_, u)| u).collect();
            let (gone, _) = split_or_equal(excess, &weights)?;
            for (&(account, _), &units) in accounts.iter().zip(&gone) {
                if units > 0 {
                    self.take_part(account, s, units);
                    leaves.entry(account).or_default().insert(s, units);
                }
            }
        }
        Ok(leaves)
    }

    fn take_part(&mut self, account: Account, from: usize, units: u64) {
        if let Some(part) = self.parts[from].get_mut(&account) {
            *part -= units;
            if *part == 0 {
                self.parts[from].remove(&account);
            }
        }
        self.asked[from] -= units;
    }

    fn put_part(&mut self, account: Account, to: usize, units: u64) {
        *self.parts[to].entry(account).or_default() += units;
        self.asked[to] += units;
    }

    /// One round of way O's offers: every account offers what it has left to its rows at sellers with
    /// room, split by those rows' shares; a seller takes all offers that fit its room, else its room is
    /// dealt over the offering accounts by their offers. Returns the units taken.
    fn round(&mut self, left: &mut BTreeMap<Account, u64>, room: &mut [u64]) -> Result<u64> {
        let mut offers = BTreeMap::<usize, Vec<(Account, u64)>>::new();
        for (&account, &units) in left.iter().filter(|(_, units)| **units > 0) {
            let eligible: Vec<(usize, u64)> = self
                .held
                .get(&account)
                .into_iter()
                .flatten()
                .copied()
                .filter(|&(at, _)| room[at] > 0)
                .collect();
            if eligible.is_empty() {
                continue;
            }
            let weights: Vec<u64> = eligible.iter().map(|&(_, share)| share).collect();
            let (parts, _) = split_or_equal(units, &weights)?;
            for (&(at, _), &offer) in eligible.iter().zip(&parts) {
                if offer > 0 {
                    offers.entry(at).or_default().push((account, offer));
                }
            }
        }
        let mut taken = 0;
        for (at, list) in offers {
            let wanted = total(list.iter().map(|&(_, offer)| offer), "a seller's offers")?;
            let accepted = if wanted <= room[at] {
                list.iter().map(|&(_, offer)| offer).collect()
            } else {
                let weights: Vec<u64> = list.iter().map(|&(_, offer)| offer).collect();
                split_units(room[at], &weights)?.0
            };
            for (&(account, _), &units) in list.iter().zip(&accepted) {
                if units > 0 {
                    self.put_part(account, at, units);
                    room[at] -= units;
                    taken += units;
                    if let Some(rest) = left.get_mut(&account) {
                        *rest -= units;
                    }
                }
            }
        }
        Ok(taken)
    }

    /// Way O: before the markets open, the excess at the short sellers leaves the households' parts in
    /// proportion; each account offers it on to its rows with room; what is still left returns to the rows
    /// it left, in proportion to what left each.
    fn order_free(&mut self) -> Result<u64> {
        let leaves = self.leave_short()?;
        let mut room: Vec<u64> = (0..self.sellers.len())
            .map(|s| self.supply[s].saturating_sub(self.asked[s]))
            .collect();
        let mut left: BTreeMap<Account, u64> = leaves
            .iter()
            .map(|(&account, at)| (account, at.values().sum()))
            .collect();
        let rounds = self.held.values().map(Vec::len).max().unwrap_or(1);
        let mut moved = 0;
        for _ in 0..rounds {
            let taken = self.round(&mut left, &mut room)?;
            if taken == 0 {
                break;
            }
            moved += taken;
        }
        for (account, units) in left {
            if units == 0 {
                continue;
            }
            let rows = leaves.get(&account).cloned().unwrap_or_default();
            let weights: Vec<u64> = rows.values().copied().collect();
            let (back, _) = split_units(units, &weights)?;
            for (&at, &part) in rows.keys().zip(&back) {
                self.put_part(account, at, part);
            }
        }
        Ok(moved)
    }

    /// What is left after the moving, cut in proportion where a seller is still short.
    fn outcome(
        &self,
        over_before: u64,
        moved: u64,
        original: &BTreeMap<Account, u64>,
    ) -> Result<Outcome> {
        let mut served_by = BTreeMap::<Account, u64>::new();
        let mut out = Outcome {
            over_before,
            moved,
            ..Outcome::default()
        };
        for s in 0..self.sellers.len() {
            out.asks += self.asked[s];
            out.over_after += self.asked[s].saturating_sub(self.supply[s]);
            out.figures.push((
                self.sellers[s].site,
                self.sellers[s].place,
                self.asked[s],
                self.sellers[s].reach,
            ));
            // A seller way F cleared keeps its one clearing; units a household could not move stay unmet.
            let list: Vec<(Holder, u64)> = match &self.cleared[s] {
                Some(done) => done.clone(),
                None => self
                    .served(s)?
                    .into_iter()
                    .map(|(holder, _, served)| (holder, served))
                    .collect(),
            };
            for (holder, served) in list {
                if let Holder::Household(account) = holder {
                    *served_by.entry(account).or_default() += served;
                }
            }
        }
        for (&account, &units) in original {
            out.households_units += units;
            out.accounts += 1;
            let served = served_by.get(&account).copied().unwrap_or(0);
            let unmet = units.saturating_sub(served);
            out.unmet_units += unmet;
            out.accounts_unmet += u64::from(unmet > 0);
        }
        Ok(out)
    }
}

/// One service in one case.
fn try_service(
    list: &[Seller],
    case: Case,
    households: &BTreeMap<Account, Vec<Row>>,
    workplace_at: Option<&BTreeMap<SiteId, Vec<(SiteId, u64)>>>,
) -> Result<Outcome> {
    let mut market = Market::new(list, case.supply, households, workplace_at)?;
    let over_before = (0..list.len())
        .map(|s| market.asked[s].saturating_sub(market.supply[s]))
        .sum();
    let original: BTreeMap<Account, u64> = households
        .iter()
        .map(|(&account, rows)| (account, rows.iter().map(|row| row.units).sum()))
        .collect();
    let moved = match case.way {
        Way::Stay => 0,
        Way::Forward => market.forward()?,
        Way::OrderFree => market.order_free()?,
    };
    market.outcome(over_before, moved, &original)
}

// ---------------------------------------------------------------------------------------------------------
// Money: the posted cost of an ask against what the account holds for it.
// ---------------------------------------------------------------------------------------------------------

/// By product: the accounts whose ask costs more than the money held for it, and the sum it passes by.
#[derive(Default)]
struct Money {
    passing: BTreeMap<Product, (u64, i128)>,
    held: BTreeMap<(Account, Product), i128>,
}

fn money(country: &Country<'_>, rows: &Rows) -> Result<Money> {
    let mut by_account = BTreeMap::<Account, Vec<(usize, Product, i128)>>::new();
    for (&(account, product), list) in rows {
        let Some(&place) = country.paying.get(&product) else {
            continue;
        };
        if country.class(account, product) == Class::Unchanged {
            continue;
        }
        let mut cost = 0_i128;
        for row in list {
            cost = i128::from(row.units)
                .checked_mul(country.price(row.site, product))
                .and_then(|spent| cost.checked_add(spent))
                .ok_or(CountError::Arithmetic("a posted cost"))?;
        }
        by_account
            .entry(account)
            .or_default()
            .push((place, product, cost));
    }
    let mut out = Money::default();
    for (account, mut list) in by_account {
        list.sort_unstable();
        let cash = country.accounts.get(&account).map_or(0, |seed| seed.cash);
        let mut spent = 0_i128;
        for (_, product, cost) in list {
            let held = cash.saturating_sub(spent).max(0);
            out.held.insert((account, product), held);
            if cost > held {
                let entry = out.passing.entry(product).or_default();
                entry.0 += 1;
                entry.1 += cost - held;
            }
            spent = spent
                .checked_add(cost)
                .ok_or(CountError::Arithmetic("an account's posted cost"))?;
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------------------
// The print.
// ---------------------------------------------------------------------------------------------------------

#[derive(Default)]
struct Print {
    lines: Vec<String>,
}

impl Print {
    fn head(&mut self, number: u32, name: &str) {
        self.lines.push(format!("== {number} {name}"));
    }

    fn line(&mut self, text: impl Into<String>) {
        self.lines.push(text.into());
    }

    fn finish(self) -> Result<String> {
        if self.lines.len() > MAX_LINES {
            return Err(CountError::TooLong(self.lines.len()));
        }
        Ok(self.lines.join("\n"))
    }
}

/// The `n` largest of a list, largest first.
fn largest<T: Ord>(mut list: Vec<T>, n: usize) -> Vec<T> {
    list.sort_unstable_by(|a, b| b.cmp(a));
    list.truncate(n);
    list
}

fn bucket(rows: usize) -> usize {
    match rows {
        0 | 1 => 0,
        2 => 1,
        3..=5 => 2,
        6..=10 => 3,
        _ => 4,
    }
}

const BUCKETS: [&str; 5] = ["1", "2", "3-5", "6-10", ">10"];

/// Everything the items print from.
struct Study<'a> {
    country: Country<'a>,
    asks: Vec<Ask>,
    sellers: BTreeMap<Product, Vec<Seller>>,
    dealing: Dealing,
    workplaces: Workplaces,
    workplace_rows: (u64, u64),
}

impl Study<'_> {
    fn ask_of(&self, account: Account, product: Product) -> Option<&Ask> {
        self.asks
            .binary_search_by_key(&(account, product), |ask| (ask.account, ask.product))
            .ok()
            .map(|at| &self.asks[at])
    }

    /// Every product of the paying order that the dealing touches, in the order of paying.
    fn products(&self) -> Vec<Product> {
        let mut list: Vec<(usize, Product)> = self
            .country
            .paying
            .iter()
            .map(|(&product, &place)| (place, product))
            .collect();
        list.sort_unstable();
        list.into_iter().map(|(_, product)| product).collect()
    }

    fn private_services(&self) -> Vec<Product> {
        self.products()
            .into_iter()
            .filter(|product| self.country.services.contains(product))
            .collect()
    }
}

fn item_1(print: &mut Print, study: &Study<'_>) {
    print.head(1, "Rows");
    rows_by_product(print, study);
    no_room_lines(print, study);
    pantry_line(print, study);
    let dealing = &study.dealing;
    let unchanged: Vec<&Ask> = study
        .asks
        .iter()
        .filter(|ask| ask.class == Class::Unchanged)
        .collect();
    let foreign = unchanged
        .iter()
        .filter(|ask| study.country.state_of_account(ask.account).is_none())
        .count();
    print.line(format!(
        "rows left as they are: {} (foreign and dependency accounts {foreign}; public provision and other products of domestic accounts {})",
        unchanged.len(),
        unchanged.len() - foreign
    ));
    let dealt_total: usize = dealing.rows.values().map(Vec::len).sum();
    print.line(format!(
        "purchase rows: today {}; dealt {dealt_total} (with the unchanged rows) against {MAX_HOUSEHOLD_NEEDS} (MAX_HOUSEHOLD_NEEDS and state storage family 33): {}",
        study.asks.len(),
        if dealt_total <= MAX_HOUSEHOLD_NEEDS { "fits" } else { "does not fit" }
    ));
}

/// One line a product: its accounts, rows, the rows held by account and what the dealing counted.
fn rows_by_product(print: &mut Print, study: &Study<'_>) {
    let dealing = &study.dealing;
    let mut ask_below = 0_u64;
    for product in study.products() {
        let key = study.country.key(product);
        let mut accounts = 0_u64;
        let mut dealt_rows = 0_u64;
        let mut buckets = [0_u64; 5];
        for (&(account, p), rows) in &dealing.rows {
            if p != product || study.country.class(account, p) == Class::Unchanged {
                continue;
            }
            accounts += 1;
            dealt_rows += count(rows.len());
            buckets[bucket(rows.len())] += 1;
            let ask = study.ask_of(account, p).map_or(0, |ask| ask.total);
            ask_below += u64::from(ask < count(rows.len()));
        }
        let kind = if study.country.services.contains(&product) {
            "service"
        } else {
            "goods"
        };
        let mut text = format!(
            "{key} [{kind}] accounts {accounts} accounts today {accounts} dealt {dealt_rows} | accounts by rows held:"
        );
        for (label, n) in BUCKETS.iter().zip(buckets) {
            let _ = write!(text, " {label}:{n}");
        }
        let stats = &dealing.stats;
        let _ = write!(
            text,
            " | added by C3 {} dropped at 0 {} ask 0 kept {} no seller kept {}",
            stats.c3_added.get(&product).unwrap_or(&0),
            stats.dropped.get(&product).unwrap_or(&0),
            stats.ask_zero.get(&product).unwrap_or(&0),
            stats.no_seller.get(&product).unwrap_or(&0),
        );
        print.line(text);
    }
    print.line(format!(
        "accounts whose ask is below their row count: {ask_below}"
    ));
}

/// The units no seller of an area had room for, by product and state: the count and the 10 largest.
fn no_room_lines(print: &mut Print, study: &Study<'_>) {
    let no_room: Vec<(u64, String)> = study
        .dealing
        .stats
        .no_room
        .iter()
        .map(|(&(product, state), &units)| {
            (
                units,
                format!("{} state {}", study.country.key(product), state_text(state)),
            )
        })
        .collect();
    let all: u64 = no_room.iter().map(|(units, _)| *units).sum();
    print.line(format!(
        "units no seller of the area had room for: {all} in {} (product, state) pairs; the 10 largest",
        no_room.len()
    ));
    for (units, label) in largest(no_room, 10) {
        print.line(format!("  {label}: {units}"));
    }
}

/// The first period's top-up of the pantries, by good: the target closing stock less the opening stock.
fn pantry_line(print: &mut Print, study: &Study<'_>) {
    let mut topup = BTreeMap::<Product, u64>::new();
    let stock: BTreeMap<(Account, Product), u64> = study
        .country
        .recurring
        .household_stocks
        .iter()
        .map(|row| ((row.principal_id, (row.good_id, row.unit_id)), row.quantity))
        .collect();
    for ask in study
        .asks
        .iter()
        .filter(|ask| ask.class != Class::Unchanged)
    {
        let held = stock.get(&(ask.account, ask.product)).copied().unwrap_or(0);
        bump(&mut topup, ask.product, ask.target.saturating_sub(held));
    }
    let mut text =
        String::from("pantry top-up (target closing stock less the opening stock) by good:");
    for (&product, &units) in &topup {
        if units > 0 {
            let _ = write!(text, " {}:{units}", study.country.key(product));
        }
    }
    print.line(text);
}

fn item_2(print: &mut Print, study: &Study<'_>) {
    print.head(2, "Service connections");
    let households_new: usize = study
        .dealing
        .rows
        .iter()
        .filter(|(&(_, product), _)| study.country.services.contains(&product))
        .map(|(_, rows)| rows.len())
        .sum();
    let (mut workplaces, mut households_today, mut others) = (0_usize, 0_usize, 0_usize);
    for row in &study.country.state.service_connections {
        match row.buyer {
            AccountId::Site(_) => workplaces += 1,
            AccountId::Household(_) => households_today += 1,
            _ => others += 1,
        }
    }
    let new_total = households_new + workplaces + others;
    print.line(format!(
        "households' connections: today {households_today}, dealt {households_new}; workplaces' as compiled {workplaces}; other buyers {others}; total with the dealt {new_total} against {MAX_SERVICE_CONNECTIONS}: {}",
        if new_total <= MAX_SERVICE_CONNECTIONS { "fits" } else { "does not fit" }
    ));
}

fn item_3(print: &mut Print, study: &Study<'_>) {
    print.head(3, "Share rows and reach rows");
    for (name, wanted_services) in [("goods", false), ("services", true)] {
        let mut keys = 0_u64;
        let mut rows = 0_u64;
        let mut sellers = BTreeSet::<(SiteId, Product)>::new();
        for (&(account, product), list) in &study.dealing.rows {
            if list.len() < 2
                || study.country.class(account, product) == Class::Unchanged
                || study.country.services.contains(&product) != wanted_services
            {
                continue;
            }
            keys += 1;
            rows += count(list.len());
            sellers.extend(list.iter().map(|row| (row.site, product)));
        }
        print.line(format!(
            "{name}: keys with more than one row {keys}; share rows {rows}; reach rows (sellers with a share row) {}",
            sellers.len()
        ));
    }
}

/// Members of each household market, by seller and product: goods markets, then service markets.
type MarketMembers = BTreeMap<(SiteId, Product), u64>;

fn markets(rows: &Rows, country: &Country<'_>) -> (MarketMembers, MarketMembers) {
    let (mut goods, mut services) = (BTreeMap::new(), BTreeMap::new());
    for (&(account, product), list) in rows {
        if country.class(account, product) == Class::Unchanged {
            continue;
        }
        let into = if country.services.contains(&product) {
            &mut services
        } else {
            &mut goods
        };
        for row in list {
            *into.entry((row.site, product)).or_default() += 1_u64;
        }
    }
    (goods, services)
}

fn item_4(print: &mut Print, study: &Study<'_>) {
    print.head(4, "Markets");
    for product in study.products() {
        let list = study.sellers.get(&product).map_or(&[][..], Vec::as_slice);
        let mut per_place = BTreeMap::<EconomicLocation, u64>::new();
        for seller in list {
            *per_place.entry(seller.place).or_default() += 1;
        }
        let reach: u128 = list.iter().map(|s| u128::from(s.reach)).sum();
        let plan: u128 = list.iter().map(|s| u128::from(s.plan)).sum();
        let households: u128 = study
            .asks
            .iter()
            .filter(|ask| ask.product == product && ask.class != Class::Unchanged)
            .map(|ask| u128::from(ask.total))
            .sum();
        let listed: BTreeSet<SiteId> = list.iter().map(|seller| seller.site).collect();
        let (mut at_sellers, mut elsewhere) = (0_u128, 0_u128);
        let (mut outside, mut inside_county) = (0_u64, 0_u64);
        for (provider, asks) in study.workplaces.get(&product).into_iter().flatten() {
            let sum: u128 = asks.iter().map(|&(_, units)| u128::from(units)).sum();
            if listed.contains(provider) {
                at_sellers += sum;
            } else {
                elsewhere += sum;
                outside += 1;
                inside_county += u64::from(
                    study
                        .country
                        .site_place
                        .get(provider)
                        .is_some_and(|&place| state_of(place).is_some()),
                );
            }
        }
        print.line(format!(
            "{}: sellers {} in {} places (most in a place {}); sellers with reach 0 {}; reach {reach}; plan ceiling {plan}; households' asks {households}; workplaces' asks at these sellers {at_sellers}, at {outside} providers that are not domestic sellers ({inside_county} of them in a county) {elsewhere}",
            study.country.key(product),
            list.len(),
            per_place.len(),
            per_place.values().max().copied().unwrap_or(0),
            list.iter().filter(|s| s.reach == 0).count(),
        ));
    }
    let dealt = markets(&study.dealing.rows, &study.country);
    let today = markets(&study.dealing.today, &study.country);
    for (when, (goods, services)) in [("dealt", dealt), ("today", today)] {
        for (name, map) in [
            ("household goods markets", goods),
            ("household service markets", services),
        ] {
            let members: u64 = map.values().sum();
            print.line(format!(
                "{when} {name}: {} (seller and product pairs); members most {}, mean in millionths {}",
                map.len(),
                map.values().max().copied().unwrap_or(0),
                show(millionths(u128::from(members), map.len() as u128)),
            ));
        }
    }
}

/// The tier parts of one dealt ask over its rows: the need, then each want, each split over the rows by
/// their units (floors, largest remainder, ties to the lower seller).
fn tier_parts(ask: &Ask, rows: &[Row]) -> Result<Vec<Vec<u64>>> {
    let weights: Vec<u64> = rows.iter().map(|row| row.units).collect();
    let mut tiers = vec![ask.need];
    tiers.extend(&ask.wants);
    let mut out = vec![vec![0; tiers.len()]; rows.len()];
    if weights.iter().all(|&w| w == 0) {
        return Ok(out);
    }
    for (tier, &quantity) in tiers.iter().enumerate() {
        let (parts, _) = split_units(quantity, &weights)?;
        for (row, part) in out.iter_mut().zip(parts) {
            row[tier] = part;
        }
    }
    Ok(out)
}

/// Orders of goods and requests of services by row and tier, for the rows given.
#[derive(Default)]
struct Orders {
    handovers: u64,
    by_market: BTreeMap<(SiteId, Product), u64>,
    goods_rows: u64,
    requests: u64,
    requests_positive: u64,
}

fn orders(study: &Study<'_>, rows: &Rows) -> Result<Orders> {
    let mut out = Orders::default();
    for (&(account, product), list) in rows {
        let class = study.country.class(account, product);
        let Some(ask) = study.ask_of(account, product) else {
            continue;
        };
        if class == Class::Unchanged {
            continue;
        }
        let tiers = tier_parts(ask, list)?;
        for (row, parts) in list.iter().zip(&tiers) {
            let positive = count(parts.iter().filter(|&&p| p > 0).count());
            if class.is_service() {
                out.requests += count(parts.len());
                out.requests_positive += positive;
            } else {
                out.goods_rows += 1;
                out.handovers += positive;
                *out.by_market.entry((row.site, product)).or_default() += positive;
            }
        }
    }
    Ok(out)
}

fn item_5(print: &mut Print, study: &Study<'_>) -> Result<()> {
    print.head(5, "Orders a period at period 1's asks");
    let (wp_all, wp_positive) = study.workplace_rows;
    let cases = [
        ("dealt", &study.dealing.rows),
        ("today", &study.dealing.today),
    ];
    for (when, rows) in cases {
        let o = orders(study, rows)?;
        let most = o.by_market.values().max().copied().unwrap_or(0);
        print.line(format!(
            "{when}: goods hand-overs {} (rows {}) against family 7 {REGISTER_FAMILY_7} ({}) and family 6 {REGISTER_FAMILY_6} ({}); demand receipts by row {} against family 13 {REGISTER_FAMILY_13} ({})",
            o.handovers,
            o.goods_rows,
            if o.handovers <= REGISTER_FAMILY_7 { "fits" } else { "over" },
            if o.handovers <= REGISTER_FAMILY_6 { "fits" } else { "over" },
            o.goods_rows,
            if o.goods_rows <= REGISTER_FAMILY_13 { "fits" } else { "over" },
        ));
        print.line(format!(
            "{when}: most open orders in one goods market {most} against retail {MAX_MATERIAL_CIRCUIT_ROWS} and combined {MAX_MATERIAL_ORDER_PRINCIPALS} (check_order_principal_limits): {}",
            if most <= count(MAX_MATERIAL_CIRCUIT_ROWS) { "fits" } else { "over" },
        ));
        let requests = o.requests + wp_all;
        let positive = o.requests_positive + wp_positive;
        let transfers = 2 * (o.handovers + positive);
        print.line(format!(
            "{when}: service requests {requests} (households {} + workplaces {wp_all}) against MAX_SERVICE_RECEIPTS_PER_PERIOD {MAX_SERVICE_RECEIPTS_PER_PERIOD}: {}; with a quantity above 0: {positive} against MAX_SERVICE_ORDERS {MAX_SERVICE_ORDERS}: {}; money transfers at two a sale {transfers} against {MAX_MONEY_TRANSFERS_PER_PERIOD}: {}; want receipts: none (the register refuses wants)",
            o.requests,
            fit(requests, u64::try_from(MAX_SERVICE_RECEIPTS_PER_PERIOD).unwrap_or(u64::MAX)),
            fit(positive, u64::try_from(MAX_SERVICE_ORDERS).unwrap_or(u64::MAX)),
            fit(transfers, u64::try_from(MAX_MONEY_TRANSFERS_PER_PERIOD).unwrap_or(u64::MAX)),
        ));
    }
    Ok(())
}

/// The rows of one product grouped by account, from a `Rows`, for the accounts the dealing touches.
fn households_of(
    country: &Country<'_>,
    rows: &Rows,
    product: Product,
) -> BTreeMap<Account, Vec<Row>> {
    rows.iter()
        .filter(|(&(account, p), _)| p == product && country.class(account, p) != Class::Unchanged)
        .map(|(&(account, _), list)| (account, list.clone()))
        .collect()
}

/// The bands of a seller's asked over reach after the moving, in millionths; `None` is asked over a reach of
/// 0, which has no ratio.
fn ratio_of(asked: u64, reach: u64) -> Option<u128> {
    millionths(u128::from(asked), u128::from(reach))
}

struct CaseFigures {
    below: u64,
    within: u64,
    above: u64,
    no_reach_asked: u64,
}

fn bands(figures: &[(SiteId, EconomicLocation, u64, u64)]) -> CaseFigures {
    let mut out = CaseFigures {
        below: 0,
        within: 0,
        above: 0,
        no_reach_asked: 0,
    };
    for &(_, _, asked, reach) in figures {
        match ratio_of(asked, reach) {
            Some(r) if r < 990_000 => out.below += 1,
            Some(r) if r <= 1_010_000 => out.within += 1,
            Some(_) => out.above += 1,
            None if asked > 0 => {
                out.above += 1;
                out.no_reach_asked += 1;
            }
            None => out.below += 1,
        }
    }
    out
}

fn item_6(print: &mut Print, study: &Study<'_>) -> Result<()> {
    print.head(6, "The try");
    let services = study.private_services();
    let mut by_case: Vec<(Case, Vec<(Product, Outcome)>)> = Vec::new();
    for case in CASES {
        let mut list = Vec::new();
        for &product in &services {
            let Some(sellers) = study.sellers.get(&product) else {
                continue;
            };
            let rows = if case.way == Way::Stay {
                &study.dealing.today
            } else {
                &study.dealing.rows
            };
            let households = households_of(&study.country, rows, product);
            let workplace_at = study.workplaces.get(&product);
            list.push((
                product,
                try_service(sellers, case, &households, workplace_at)?,
            ));
        }
        by_case.push((case, list));
    }
    for (case, list) in &by_case {
        print.line(format!("case {}", case.name));
        for (product, o) in list {
            let share = show(millionths(
                u128::from(o.over_before),
                u128::from(o.asks.max(1)),
            ));
            let b = bands(&o.figures);
            print.line(format!(
                "  {}: asks {} beyond supply before {} ({share} millionths of asks) moved {} beyond after {} households' units {} accounts {} unmet units {} accounts unmet {} | sellers asked/reach <0.99: {} 0.99-1.01: {} >1.01: {} (of which reach 0 and asked: {})",
                study.country.key(*product),
                o.asks,
                o.over_before,
                o.moved,
                o.over_after,
                o.households_units,
                o.accounts,
                o.unmet_units,
                o.accounts_unmet,
                b.below,
                b.within,
                b.above,
                b.no_reach_asked,
            ));
        }
    }
    furthest(print, study, &by_case);
    by_state(print, study, &by_case);
    money_lines(print, study)
}

fn describe(key: &str, figure: &(SiteId, EconomicLocation, u64, u64)) -> String {
    let (site, place, asked, reach) = figure;
    let ratio = ratio_of(*asked, *reach).map_or_else(|| "inf".to_string(), |r| r.to_string());
    format!("{key}:{}@{place} {asked}/{reach}={ratio}", short(*site))
}

/// The 10 furthest each way, over every service, by case: one line each way.
fn furthest(print: &mut Print, study: &Study<'_>, by_case: &[(Case, Vec<(Product, Outcome)>)]) {
    for (case, list) in by_case {
        let mut keyed: Vec<(u128, SiteId, usize)> = Vec::new();
        let mut all = Vec::new();
        for (product, o) in list {
            let key = study.country.key(*product);
            all.extend(o.figures.iter().map(|&figure| (key, figure)));
        }
        for (at, &(_, (site, _, asked, reach))) in all.iter().enumerate() {
            let ratio = ratio_of(asked, reach).unwrap_or(if asked > 0 { u128::MAX } else { 0 });
            keyed.push((ratio, site, at));
        }
        let high = largest(keyed.clone(), 10);
        keyed.retain(|&(_, _, at)| all[at].1 .3 > 0);
        keyed.sort_unstable_by_key(|&(ratio, site, _)| (ratio, site));
        keyed.truncate(10);
        let join = |items: &[(u128, SiteId, usize)]| {
            items
                .iter()
                .map(|&(_, _, at)| describe(all[at].0, &all[at].1))
                .collect::<Vec<_>>()
                .join("; ")
        };
        print.line(format!(
            "case {} 10 furthest above: {}",
            case.name,
            join(&high)
        ));
        print.line(format!(
            "case {} 10 furthest below (reach above 0): {}",
            case.name,
            join(&keyed)
        ));
    }
}

/// By state, for housing and household services: asked over reach after the moving.
fn by_state(print: &mut Print, study: &Study<'_>, by_case: &[(Case, Vec<(Product, Outcome)>)]) {
    for (case, list) in by_case {
        for (product, o) in list {
            let key = study.country.key(*product);
            if key != "housing" && key != "household_services" {
                continue;
            }
            let mut states = BTreeMap::<[u8; 2], (u128, u128)>::new();
            for &(_, place, asked, reach) in &o.figures {
                if let Some(state) = state_of(place) {
                    let entry = states.entry(state).or_default();
                    entry.0 += u128::from(asked);
                    entry.1 += u128::from(reach);
                }
            }
            let mut ratios: Vec<(u128, [u8; 2])> = states
                .iter()
                .map(|(&state, &(asked, reach))| {
                    (
                        millionths(asked, reach).unwrap_or(if asked > 0 { u128::MAX } else { 0 }),
                        state,
                    )
                })
                .collect();
            ratios.sort_unstable();
            let render = |items: &[(u128, [u8; 2])]| {
                items
                    .iter()
                    .map(|&(ratio, state)| {
                        let shown = if ratio == u128::MAX {
                            "inf".to_string()
                        } else {
                            ratio.to_string()
                        };
                        format!("{}:{shown}", state_text(state))
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            let low: Vec<_> = ratios.iter().take(5).copied().collect();
            let high: Vec<_> = ratios.iter().rev().take(5).copied().collect();
            print.line(format!(
                "states {key} case {}: {} states; highest {}; lowest {}",
                case.name,
                ratios.len(),
                render(&high),
                render(&low)
            ));
        }
    }
}

fn money_lines(print: &mut Print, study: &Study<'_>) -> Result<()> {
    for (when, rows) in [
        ("dealt", &study.dealing.rows),
        ("today", &study.dealing.today),
    ] {
        let mut merged = rows.clone();
        for key in study.dealing.rows.keys() {
            if study.country.class(key.0, key.1) == Class::Unchanged {
                merged.remove(key);
            }
        }
        let money = money(&study.country, &merged)?;
        let mut text = format!("money, {when}: accounts whose posted cost passes the money held for it, by product (count, micros past):");
        for product in study.products() {
            let (n, over) = money.passing.get(&product).copied().unwrap_or((0, 0));
            let _ = write!(text, " {}:{n},{over}", study.country.key(product));
        }
        print.line(text);
    }
    Ok(())
}

/// One variant of the rounding figures.
#[derive(Default)]
struct Rounding {
    keys: u64,
    largest_leftover: u64,
    sum_leftover: u64,
    largest_part_over_share: u128,
}

fn item_7(print: &mut Print, study: &Study<'_>) -> Result<()> {
    print.head(7, "Rounding");
    let money = money(&study.country, &study.dealing.rows)?;
    let reach_of: BTreeMap<(SiteId, Product), u64> = study
        .sellers
        .iter()
        .flat_map(|(&product, list)| list.iter().map(move |s| ((s.site, product), s.reach)))
        .collect();
    let (mut purse, mut by_share, mut by_reach) = (
        Rounding::default(),
        Rounding::default(),
        Rounding::default(),
    );
    let (mut differing, mut largest_difference) = (0_u64, 0_i128);
    for (&(account, product), rows) in &study.dealing.rows {
        if rows.len() < 2 || study.country.class(account, product) == Class::Unchanged {
            continue;
        }
        let units: Vec<u64> = rows.iter().map(|row| row.units).collect();
        let ask: u64 = units.iter().sum();
        units_rounding(&mut by_share, ask, &units)?;
        let reach: Vec<u64> = rows
            .iter()
            .map(|row| reach_of.get(&(row.site, product)).copied().unwrap_or(0))
            .collect();
        if reach.iter().any(|&r| r > 0) {
            units_rounding(&mut by_reach, ask, &reach)?;
        }
        let held = money.held.get(&(account, product)).copied().unwrap_or(0);
        let held = u128::try_from(held).map_err(|_| CountError::Arithmetic("a purse"))?;
        let wide: Vec<u128> = units.iter().map(|&u| u128::from(u)).collect();
        let by_units = split(held, &wide)?;
        purse.keys += 1;
        let leftover = narrow(by_units.leftover, "a purse's leftover")?;
        purse.largest_leftover = purse.largest_leftover.max(leftover);
        purse.sum_leftover += leftover;
        let cost: Vec<u128> = rows
            .iter()
            .map(|row| {
                let price = u128::try_from(study.country.price(row.site, product)).unwrap_or(0);
                u128::from(row.units) * price
            })
            .collect();
        if cost.iter().any(|&c| c > 0) {
            let by_cost = split(held, &cost)?;
            let widest = by_units
                .parts
                .iter()
                .zip(&by_cost.parts)
                .map(|(a, b)| a.abs_diff(*b))
                .max()
                .unwrap_or(0);
            let widest =
                i128::try_from(widest).map_err(|_| CountError::Arithmetic("a purse difference"))?;
            largest_difference = largest_difference.max(widest);
            differing += u64::from(widest * 100 > i128::try_from(held).unwrap_or(i128::MAX));
        }
    }
    print.line(format!(
        "units split by the opening share: keys {} largest remainder units {} sum {} largest part over its share in millionths {}",
        by_share.keys, by_share.largest_leftover, by_share.sum_leftover, by_share.largest_part_over_share
    ));
    print.line(format!(
        "units split by the seller's reach (hours for a shop): keys {} largest remainder units {} sum {} largest part over its share in millionths {}",
        by_reach.keys, by_reach.largest_leftover, by_reach.sum_leftover, by_reach.largest_part_over_share
    ));
    print.line(format!(
        "purse split by units: keys {} largest remainder micros {} sum {}",
        purse.keys, purse.largest_leftover, purse.sum_leftover
    ));
    print.line(format!(
        "purse split by units against by posted cost: keys that differ by more than 1% of the purse {differing}; largest difference {largest_difference} micros"
    ));
    Ok(())
}

fn units_rounding(into: &mut Rounding, ask: u64, weights: &[u64]) -> Result<()> {
    let (parts, leftover) = split_units(ask, weights)?;
    into.keys += 1;
    into.largest_leftover = into.largest_leftover.max(leftover);
    into.sum_leftover += leftover;
    let whole: u128 = weights.iter().map(|&w| u128::from(w)).sum();
    for (&part, &weight) in parts.iter().zip(weights) {
        if weight > 0 && ask > 0 {
            // part / (ask x weight / whole), in millionths, rounded down.
            let ratio = u128::from(part)
                .checked_mul(whole)
                .and_then(|n| n.checked_mul(MILLION))
                .and_then(|n| n.checked_div(u128::from(ask) * u128::from(weight)))
                .unwrap_or(0);
            into.largest_part_over_share = into.largest_part_over_share.max(ratio);
        }
    }
    Ok(())
}

/// One shop's hours and what the orders cost it.
#[derive(Default)]
struct Shop {
    held: u64,
    charged: u64,
    orders: u64,
    hold_back: u64,
}

/// Each shop's hours, the hours its dealt orders are charged and the hours the offer holds back, and the
/// handling rows missing.
fn read_shops(study: &Study<'_>) -> Result<(BTreeMap<SiteId, Shop>, u64)> {
    let country = &study.country;
    let handling: BTreeMap<(SiteId, Product), (u64, u64)> = country
        .catalog
        .handling_coefficients
        .iter()
        .map(|row| {
            (
                (row.site_id, (row.good_id, row.unit_id)),
                (row.hours_per_unit, row.units),
            )
        })
        .collect();
    let mut shops = BTreeMap::<SiteId, Shop>::new();
    for (&product, list) in &study.sellers {
        if country.services.contains(&product) {
            continue;
        }
        for seller in list {
            shops.entry(seller.site).or_default().held = seller.reach;
        }
    }
    let no_wants = country.clearing()?.household_wants.is_empty();
    let mut missing = 0_u64;
    let mut markets = BTreeMap::<(SiteId, Product), u64>::new();
    for (&(account, product), rows) in &study.dealing.rows {
        let Some(ask) = study.ask_of(account, product) else {
            continue;
        };
        if ask.class != Class::Goods {
            continue;
        }
        let tiers = tier_parts(ask, rows)?;
        let cash = country.accounts.get(&account).map_or(0, |seed| seed.cash);
        let rungs = count(1 + ask.wants.len());
        for (row, parts) in rows.iter().zip(&tiers) {
            let Some(&(hours, units)) = handling.get(&(row.site, product)) else {
                missing += 1;
                continue;
            };
            let shop = shops.entry(row.site).or_default();
            for &part in parts.iter().filter(|&&p| p > 0) {
                let charge = u128::from(part)
                    .checked_mul(u128::from(hours))
                    .map(|n| n.div_ceil(u128::from(units.max(1))))
                    .ok_or(CountError::Arithmetic("an order's hours"))?;
                shop.charged += narrow(charge, "an order's hours")?;
                shop.orders += 1;
            }
            if parts.iter().sum::<u64>() > 0 && cash > 0 {
                let orders = if no_wants { 1 } else { rungs };
                *markets.entry((row.site, product)).or_default() += orders;
            }
        }
    }
    for (&(site, product), &orders) in &markets {
        let block = handling
            .get(&(site, product))
            .map_or(1, |&(_, units)| units);
        if block > 1 {
            shops.entry(site).or_default().hold_back += orders.saturating_sub(1);
        }
    }
    Ok((shops, missing))
}

fn item_8(print: &mut Print, study: &Study<'_>) -> Result<()> {
    print.head(8, "The shops' hours");
    let country = &study.country;
    let (shops, missing) = read_shops(study)?;
    let mut places = BTreeMap::<EconomicLocation, Shop>::new();
    for (site, shop) in &shops {
        let place = country.site_place.get(site).copied();
        let Some(place) = place else { continue };
        let entry = places.entry(place).or_default();
        entry.held += shop.held;
        entry.charged += shop.charged;
        entry.orders += shop.orders;
        entry.hold_back += shop.hold_back;
    }
    let total_held: u64 = shops.values().map(|s| s.held).sum();
    let total_charged: u64 = shops.values().map(|s| s.charged).sum();
    let total_orders: u64 = shops.values().map(|s| s.orders).sum();
    let total_back: u64 = shops.values().map(|s| s.hold_back).sum();
    print.line(format!(
        "shops {}; people's hours {total_held}; hours charged {total_charged}; orders {total_orders}; hours held back (sum over a shop's goods of orders less 1 where the handling row is a block of more than one unit; a market's orders count each bidding household's rungs, its need and each want it holds) {total_back}; handling rows missing {missing}",
        shops.len()
    ));
    let figures = |pick: fn(&Shop) -> u64| -> Vec<(u128, EconomicLocation)> {
        places
            .iter()
            .filter(|(_, shop)| shop.held > 0)
            .map(|(&place, shop)| {
                (
                    millionths(u128::from(pick(shop)), u128::from(shop.held)).unwrap_or(0),
                    place,
                )
            })
            .collect()
    };
    for (name, pick) in [
        (
            "charged over held",
            (|s: &Shop| s.charged) as fn(&Shop) -> u64,
        ),
        ("held back over held", |s: &Shop| s.hold_back),
    ] {
        let mut list = figures(pick);
        list.sort_unstable();
        let render = |items: Vec<(u128, EconomicLocation)>| {
            items
                .iter()
                .map(|(ratio, place)| format!("{place}:{ratio}"))
                .collect::<Vec<_>>()
                .join(" ")
        };
        let low = render(list.iter().take(5).copied().collect());
        let high = render(list.iter().rev().take(5).copied().collect());
        print.line(format!(
            "by place, {name} in millionths: {} places; highest {high}; lowest {low}",
            list.len()
        ));
    }
    let mut worst: Vec<(u128, SiteId)> = shops
        .iter()
        .filter(|(_, shop)| shop.held > 0)
        .map(|(&site, shop)| {
            (
                millionths(u128::from(shop.hold_back), u128::from(shop.held)).unwrap_or(0),
                site,
            )
        })
        .collect();
    worst = largest(worst, 10);
    print.line(format!(
        "10 shops where the hold-back is the largest share of the hours ({} shops hold hours):",
        shops.len()
    ));
    for (ratio, site) in worst {
        let shop = &shops[&site];
        let place = country
            .site_place
            .get(&site)
            .map_or_else(String::new, ToString::to_string);
        print.line(format!(
            "  {}@{place}: held {} charged {} orders {} hold-back {} share {ratio}",
            short(site),
            shop.held,
            shop.charged,
            shop.orders,
            shop.hold_back
        ));
    }
    Ok(())
}

/// The count and the try on the compiled rebuilt opening. The print is at most 400 lines.
///
/// # Errors
/// `CountError` for a row the count needs and the opening lacks, an overflow, or a print past the bound.
pub fn count_and_try(
    opening: &EconomicOpening,
    compiled: &CompiledEconomicOpening,
    policy: &NationalGamePolicy,
    started: Instant,
) -> Result<String> {
    let mut country = Country::read(opening, compiled, policy)?;
    let by_product = sellers(&mut country)?;
    let asks = asks(&country)?;
    let dealing = deal(&country, &asks, &by_product)?;
    let (workplaces, rows_all, rows_positive) = workplace_asks(&country)?;
    let study = Study {
        country,
        asks,
        sellers: by_product,
        dealing,
        workplaces,
        workplace_rows: (rows_all, rows_positive),
    };
    let mut print = Print::default();
    item_1(&mut print, &study);
    item_2(&mut print, &study);
    item_3(&mut print, &study);
    item_4(&mut print, &study);
    item_5(&mut print, &study)?;
    item_6(&mut print, &study)?;
    item_7(&mut print, &study)?;
    item_8(&mut print, &study)?;
    print.head(9, "Time and what could not be read");
    print.line(format!(
        "scenario twelve-trades (schema 8, the rebuilt country); the test took {:?} up to this line",
        started.elapsed()
    ));
    print.line(format!(
        "retail merchants in the catalog {}; shops with an offer in a county {}",
        study
            .country
            .catalog
            .merchants
            .iter()
            .filter(|row| row.role == MerchantRole::Retail)
            .count(),
        study
            .sellers
            .iter()
            .filter(|(product, _)| !study.country.services.contains(product))
            .flat_map(|(_, list)| list.iter().map(|s| s.site))
            .collect::<BTreeSet<_>>()
            .len(),
    ));
    print.line(format!(
        "workplaces' asks: {} provider rows of private services, {} with a part above 0",
        study.workplace_rows.0, study.workplace_rows.1
    ));
    print.line(
        "read: service reach = min(capacities' available_batches of period 1, floor(labor rows' available of period 1 / labor_coefficients' quantity_per_batch)) x process_outputs' quantity_per_batch, the row potential_output reads by process id; plan ceiling = min(reach, production_commitments' planned_batches of period 1 x the same row); a shop's reach = its labor rows' hours of period 1 in merchants' labor_unit_id",
    );
    for note in &study.country.notes {
        print.line(note.clone());
    }
    print.finish()
}

#[cfg(test)]
mod way_f_tests {
    use super::*;
    use babylon_kernel::economic_location::UsDependency;

    fn site(byte: u8) -> SiteId {
        SiteId::from_bytes([byte; 32])
    }

    fn seller(byte: u8, supply: u64) -> Seller {
        Seller {
            site: site(byte),
            place: EconomicLocation::Dependency(UsDependency::Guam),
            reach: supply,
            plan: supply,
        }
    }

    /// Way F cuts a short market once: a seller of 10 asked x 7, y 3 and a workplace 4 serves 5, 2 and 3;
    /// x and y move their 2 and 1 lost units to the seller with room, and the workplace's 1 stays lost.
    #[test]
    fn forward_clears_a_short_seller_once() {
        let sellers = [seller(1, 10), seller(2, 100)];
        let x = Account::from_bytes([11; 32]);
        let y = Account::from_bytes([12; 32]);
        let row = |at: u8, units: u64| Row {
            site: site(at),
            units,
        };
        let households = BTreeMap::from([
            (x, vec![row(1, 7), row(2, 0)]),
            (y, vec![row(1, 3), row(2, 0)]),
        ]);
        let workplaces = BTreeMap::from([(site(1), vec![(site(9), 4_u64)])]);
        let mut market = Market::new(&sellers, SupplyKind::Reach, &households, Some(&workplaces))
            .expect("the market builds");
        let moved = market.forward().expect("way F runs");
        assert_eq!(moved, 3);
        let original = BTreeMap::from([(x, 7_u64), (y, 3_u64)]);
        let out = market
            .outcome(4, moved, &original)
            .expect("the outcome reads");
        assert_eq!((out.unmet_units, out.accounts_unmet), (0, 0));
    }
}
