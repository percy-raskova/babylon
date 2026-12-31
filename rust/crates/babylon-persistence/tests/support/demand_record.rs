//! The recorder of day-one demand (Task 14 of the shared custom and own pace plan): what a played first period
//! says each place's households asked for, and could pay for, of each of the eight products; the table's text;
//! and the check that two tables agree. Whole numbers only: quantities are `u64`, products `u128`; every division
//! names its rounding; no hash-map order decides anything (ordered maps only).
use super::country_bench::BenchPeriod;
use super::economy_health;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    AccountId, FinalDemandPrincipalId, GoodId, HouseholdKind, HouseholdNeedBasis, MarketMoment,
    PublicTransferTreatment, SiteId, UnitId,
};
use babylon_persistence::economic_catalog::EconomicOpening;
use babylon_persistence::national_economy::DEMAND_PRODUCTS;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use toml::Value;

/// A pair moves no more than this many parts in a million between two rounds, and the units counted twice are no
/// more than this share of a figure, for the recorder to rest.
pub const BAND_PPM: u128 = 2_000;
/// Pairs of this many units or fewer are not held to the band.
pub const SMALL: u64 = 1_000;
/// The most rounds the recorder plays after the first.
pub const MAX_ROUNDS: usize = 120;
/// A round is still when a total or the counties' money moves less than this many parts in a million of the first
/// (R30: the rest is on totals).
pub const STILL_PPM: u128 = 5_000;
/// The room the table asks for, in parts of a million.
pub const ROOM_PPM: u32 = 3_000;

/// The products whose row is never under what the people of the place need of them. A service's crews turn out as
/// much in an hour as the row says, for the whole game: a row recorded where few could pay made few units an hour,
/// so each one dear, so fewer could pay, and the record settled there. Food is bought and never under its need on
/// day one; what a hungry place opens with is a question of its own, so the record leaves it as it reads it.
pub const NEVER_UNDER_THE_NEED: [&str; 4] =
    ["materials", "utility", "housing", "household_services"];

/// The table: (the place as the side file names it, the product) to units.
pub type Table = BTreeMap<(String, &'static str), u64>;
type Product = (GoodId, UnitId);
type Place = (EconomicLocation, &'static str);

/// The place of a location as the side file names it: the geoid of a county, the key of a region abroad, the code
/// of a dependency.
pub fn label(location: EconomicLocation) -> String {
    let text = location.to_string();
    text.split_once(':')
        .map_or(text.as_str(), |(_, name)| name)
        .to_owned()
}

/// What one played period says, by place and product.
#[derive(Debug, Default)]
pub struct Reading {
    /// What households bought: units admitted (a service) or handed (a good) at the place of the buying account.
    pub bought: BTreeMap<Place, u64>,
    /// What they were priced out of at short markets, placed.
    pub priced_out: BTreeMap<Place, u64>,
    /// An upper bound of the units counted twice.
    pub twice: BTreeMap<Place, u64>,
    /// Priced-out units no household place could be given (a market whose household buyers asked nothing).
    pub unplaced: BTreeMap<&'static str, u64>,
    /// Short markets with a household buyer from another place: (product, seller's place, places of buyers).
    pub from_elsewhere: Vec<String>,
    /// Short markets with a workplace among their buyers.
    pub with_workplace: Vec<String>,
}

impl Reading {
    /// The figure of a pair: what was bought and what was priced out.
    pub fn figure(&self, place: Place) -> u64 {
        self.bought.get(&place).copied().unwrap_or(0)
            + self.priced_out.get(&place).copied().unwrap_or(0)
    }
}

/// `total` split over weights by floors and the largest remainder, ties to the earlier weight; none where the
/// weights sum to 0.
fn split<K: Copy>(total: u64, weights: &[(K, u64)]) -> Option<Vec<(K, u64)>> {
    let sum: u128 = weights.iter().map(|(_, w)| u128::from(*w)).sum();
    if sum == 0 {
        return None;
    }
    let mut parts: Vec<(K, u64, u128)> = weights
        .iter()
        .map(|(key, w)| {
            let scaled = u128::from(total) * u128::from(*w);
            (
                *key,
                u64::try_from(scaled / sum).unwrap_or(u64::MAX),
                scaled % sum,
            )
        })
        .collect();
    let given: u64 = parts.iter().map(|p| p.1).sum();
    let mut order: Vec<usize> = (0..parts.len()).collect();
    order.sort_by(|a, b| parts[*b].2.cmp(&parts[*a].2).then(a.cmp(b)));
    for index in order
        .into_iter()
        .take(usize::try_from(total - given).unwrap_or(0))
    {
        parts[index].1 += 1;
    }
    Some(
        parts
            .into_iter()
            .map(|(key, units, _)| (key, units))
            .collect(),
    )
}

/// What the played period's receipts hold of the households' buying, by account and seller.
#[derive(Default)]
struct Bought {
    /// Units a household was admitted or handed at a seller of a product.
    served: BTreeMap<(FinalDemandPrincipalId, &'static str, SiteId), u64>,
    /// What each household asked of a service seller, and what workplaces asked and did not get there.
    asked: BTreeMap<(SiteId, &'static str), BTreeMap<FinalDemandPrincipalId, u64>>,
    unmet_workplace: BTreeMap<(SiteId, &'static str), u64>,
}

fn read_receipts(
    stepped: &BenchPeriod,
    keys: &BTreeMap<Product, &'static str>,
    home: &BTreeMap<FinalDemandPrincipalId, EconomicLocation>,
) -> Bought {
    let mut found = Bought::default();
    for row in &stepped.receipts.service_performance {
        let Some(&product) = keys.get(&(row.good_id, row.unit_id)) else {
            continue;
        };
        let at = (row.provider_site_id, product);
        match row.buyer {
            AccountId::Household(principal) if home.contains_key(&principal) => {
                *found.served.entry((principal, product, at.0)).or_default() +=
                    row.admitted_quantity;
                *found
                    .asked
                    .entry(at)
                    .or_default()
                    .entry(principal)
                    .or_default() += row.requested_quantity;
            }
            AccountId::Household(_) => {}
            _ => {
                *found.unmet_workplace.entry(at).or_default() +=
                    row.requested_quantity.saturating_sub(row.admitted_quantity);
            }
        }
    }
    for row in &stepped.receipts.local_fulfillments {
        let Some(&product) = keys.get(&(row.good_id, row.unit_id)) else {
            continue;
        };
        if home.contains_key(&row.demand_principal_id) {
            *found
                .served
                .entry((row.demand_principal_id, product, row.retailer_site_id))
                .or_default() += row.quantity;
        }
    }
    found
}

/// One short market read: the units its households were priced out of, and the weights that place them.
struct Short {
    site: SiteId,
    product: &'static str,
    priced_out: u64,
    /// Household accounts and the weight each carries at this market.
    weights: Vec<(FinalDemandPrincipalId, u64)>,
    /// Whether it is a service market (its buyers' places count; a good's units fall at the shop's place).
    service: bool,
}

fn short_markets(
    stepped: &BenchPeriod,
    keys: &BTreeMap<Product, &'static str>,
    bought: &Bought,
) -> Vec<Short> {
    let mut found = Vec::new();
    for clearing in &stepped.market_clearings {
        let Some(&product) = keys.get(&(clearing.good_id, clearing.unit_id)) else {
            continue;
        };
        let raw = clearing.demand_at_quote.saturating_sub(clearing.supply);
        let at = (clearing.site_id, product);
        match clearing.moment {
            MarketMoment::Utility | MarketMoment::LocalService => {
                let unmet = bought.unmet_workplace.get(&at).copied().unwrap_or(0);
                let weights = bought
                    .asked
                    .get(&at)
                    .map(|asked| asked.iter().map(|(p, w)| (*p, *w)).collect())
                    .unwrap_or_default();
                found.push(Short {
                    site: clearing.site_id,
                    product,
                    priced_out: raw.saturating_sub(unmet),
                    weights,
                    service: true,
                });
            }
            MarketMoment::HouseholdGoods => {
                let weights = bought
                    .served
                    .iter()
                    .filter(|((_, p, s), _)| *p == product && *s == clearing.site_id)
                    .map(|((principal, _, _), w)| (*principal, *w))
                    .collect();
                found.push(Short {
                    site: clearing.site_id,
                    product,
                    priced_out: raw,
                    weights,
                    service: false,
                });
            }
            MarketMoment::Restocking => {}
        }
    }
    found
}

/// `ceil(part x total / whole)`.
fn ceil_share(total: u64, part: u64, whole: u64) -> u64 {
    if whole == 0 {
        return 0;
    }
    u64::try_from((u128::from(total) * u128::from(part)).div_ceil(u128::from(whole)))
        .unwrap_or(u64::MAX)
}

/// Reads one played period of the opening.
pub fn read(opening: &EconomicOpening, stepped: &BenchPeriod) -> Reading {
    let keys = product_keys(opening);
    let home: BTreeMap<_, _> = opening
        .households
        .iter()
        .map(|h| (h.principal_id, h.location))
        .collect();
    let site_place: BTreeMap<_, _> = opening
        .sites
        .iter()
        .map(|s| (s.site_id, s.location))
        .collect();
    let bought = read_receipts(stepped, &keys, &home);
    let mut reading = Reading::default();
    for ((principal, product, _), units) in &bought.served {
        *reading
            .bought
            .entry((home[principal], *product))
            .or_default() += units;
    }
    let shorts = short_markets(stepped, &keys, &bought);
    // The accounts' own share of what they were priced out of, for the bound.
    let mut priced: BTreeMap<(FinalDemandPrincipalId, &'static str), u64> = BTreeMap::new();
    let mut short_at: BTreeSet<(SiteId, &'static str)> = BTreeSet::new();
    for short in &shorts {
        short_at.insert((short.site, short.product));
        place_priced_out(&mut reading, short, &home, &site_place);
        let whole: u64 = short.weights.iter().map(|w| w.1).sum();
        for (principal, weight) in &short.weights {
            *priced.entry((*principal, short.product)).or_default() +=
                ceil_share(short.priced_out, *weight, whole);
        }
    }
    let mut other: BTreeMap<(FinalDemandPrincipalId, &'static str), u64> = BTreeMap::new();
    for ((principal, product, site), units) in &bought.served {
        if !short_at.contains(&(*site, *product)) {
            *other.entry((*principal, *product)).or_default() += units;
        }
    }
    for ((principal, product), out) in &priced {
        let twice = (*out).min(other.get(&(*principal, *product)).copied().unwrap_or(0));
        *reading
            .twice
            .entry((home[principal], *product))
            .or_default() += twice;
    }
    reading
}

/// Places one short market's priced-out units: a service's over the places of its household buyers by what they
/// asked there, a good's at the shop's own place.
fn place_priced_out(
    reading: &mut Reading,
    short: &Short,
    home: &BTreeMap<FinalDemandPrincipalId, EconomicLocation>,
    site_place: &BTreeMap<SiteId, EconomicLocation>,
) {
    if short.priced_out == 0 {
        return;
    }
    let seller = site_place.get(&short.site).copied();
    if !short.service {
        match seller {
            Some(at) => {
                *reading.priced_out.entry((at, short.product)).or_default() += short.priced_out;
            }
            None => *reading.unplaced.entry(short.product).or_default() += short.priced_out,
        }
        return;
    }
    let mut by_place: BTreeMap<EconomicLocation, u64> = BTreeMap::new();
    for (principal, weight) in &short.weights {
        *by_place.entry(home[principal]).or_default() += weight;
    }
    let weights: Vec<(EconomicLocation, u64)> = by_place.iter().map(|(p, w)| (*p, *w)).collect();
    let Some(parts) = split(short.priced_out, &weights) else {
        *reading.unplaced.entry(short.product).or_default() += short.priced_out;
        return;
    };
    for (place, units) in parts {
        *reading
            .priced_out
            .entry((place, short.product))
            .or_default() += units;
    }
    let line = |places: &BTreeMap<EconomicLocation, u64>| {
        let names: Vec<String> = places.keys().map(|p| label(*p)).collect();
        format!(
            "{} at {} priced out {} for places {}",
            short.product,
            seller.map_or_else(|| "?".to_owned(), label),
            short.priced_out,
            names.join(",")
        )
    };
    if by_place.keys().any(|p| Some(*p) != seller) {
        reading.from_elsewhere.push(line(&by_place));
    }
}

/// Marks the short markets that have a workplace among their buyers (the figure is exact where each workplace could
/// pay for its share).
pub fn mark_workplaces(reading: &mut Reading, opening: &EconomicOpening, stepped: &BenchPeriod) {
    let place: BTreeMap<_, _> = opening
        .sites
        .iter()
        .map(|s| (s.site_id, s.location))
        .collect();
    let keys: BTreeMap<Product, &str> = opening
        .commodity_labels
        .iter()
        .map(|l| ((l.good_id, l.unit_id), l.key.as_str()))
        .collect();
    let short: BTreeSet<(SiteId, Product)> = stepped
        .market_clearings
        .iter()
        .map(|c| (c.site_id, (c.good_id, c.unit_id)))
        .collect();
    let mut seen = BTreeSet::new();
    for row in &stepped.receipts.service_performance {
        let at = (row.provider_site_id, (row.good_id, row.unit_id));
        if !matches!(row.buyer, AccountId::Household(_)) && short.contains(&at) && seen.insert(at) {
            reading.with_workplace.push(format!(
                "{} at {}",
                keys.get(&at.1).copied().unwrap_or("?"),
                place
                    .get(&at.0)
                    .map_or_else(|| "?".to_owned(), |p| label(*p))
            ));
        }
    }
}

/// The table a reading gives: every place the opening holds households in, each of the products (0 is a row), and
/// no row of [`NEVER_UNDER_THE_NEED`] under what the people of the place need.
pub fn table(opening: &EconomicOpening, reading: &Reading) -> Table {
    let places: BTreeSet<EconomicLocation> =
        opening.households.iter().map(|h| h.location).collect();
    let mut found = Table::new();
    for place in places {
        for product in DEMAND_PRODUCTS {
            found.insert((label(place), product), reading.figure((place, product)));
        }
    }
    raise_to_need(&mut found, &needs(opening));
    found
}

/// What the people of each place need of each product of the table in a period: their count, or their homes', times
/// the need of their place's own basket. A residence's homes need nothing, as in the purchases of the opening.
pub fn needs(opening: &EconomicOpening) -> Table {
    let keys = product_keys(opening);
    let baskets: BTreeMap<_, _> = opening
        .household_templates
        .iter()
        .map(|t| (t.id, t.needs.as_slice()))
        .collect();
    let mut found = Table::new();
    for household in &opening.households {
        let residence = household.kind == HouseholdKind::CollectiveResidence;
        for need in baskets[&household.template] {
            let count = match need.basis {
                HouseholdNeedBasis::Persons => household.persons,
                HouseholdNeedBasis::Households if residence => 0,
                HouseholdNeedBasis::Households => household.households,
            };
            if let Some(&product) = keys.get(&(need.good_id, need.unit_id)) {
                *found
                    .entry((label(household.location), product))
                    .or_default() += count * need.units_per_basis;
            }
        }
    }
    found
}

/// Raises each row of [`NEVER_UNDER_THE_NEED`] that stands under its need to the need.
pub fn raise_to_need(table: &mut Table, needs: &Table) {
    for (pair, row) in table.iter_mut() {
        if NEVER_UNDER_THE_NEED.contains(&pair.1) {
            *row = (*row).max(needs.get(pair).copied().unwrap_or(0));
        }
    }
}

/// The rows of a table that stand under their need: the pair, the row, the need. Food's are among them.
pub fn under_the_need(table: &Table, needs: &Table) -> Vec<((String, &'static str), u64, u64)> {
    needs
        .iter()
        .filter_map(|(pair, &need)| {
            let row = table.get(pair).copied().unwrap_or(0);
            (row < need).then(|| (pair.clone(), row, need))
        })
        .collect()
}

/// The key of each product of the table, by its good and unit.
fn product_keys(opening: &EconomicOpening) -> BTreeMap<Product, &'static str> {
    opening
        .commodity_labels
        .iter()
        .filter_map(|l| {
            DEMAND_PRODUCTS
                .iter()
                .find(|p| **p == l.key)
                .map(|p| ((l.good_id, l.unit_id), *p))
        })
        .collect()
}

/// The side file's text for a table and the households' money: `note` (its comment lines), the switch, the room, the country's pace, the cash rows
/// by household as one inline array with a row a line (a block a household is
/// a quarter larger).
pub fn side_text(
    note: &str,
    table: &Table,
    cash: &BTreeMap<String, u64>,
    support: &BTreeMap<String, u64>,
) -> String {
    let mut text = format!("{note}\n[opening_custom]\nshared = true\n");
    let _ = writeln!(text, "room_ppm = {ROOM_PPM}\ncountry_pace = false");
    // The cash array sits among the settings: after a demand table a key would belong to that table.
    if !cash.is_empty() {
        text.push_str("cash = [\n");
        for (household, micros) in cash {
            let paid_ahead = match support.get(household) {
                Some(support) if *support > 0 => format!(", support = {support}"),
                _ => String::new(),
            };
            let _ = writeln!(
                text,
                "{{ household = \"{household}\", micros = {micros}{paid_ahead} }},"
            );
        }
        text.push_str("]\n");
    }
    for ((place, product), units) in table {
        let _ = write!(
            text,
            "\n[[opening_custom.demand]]\nplace = \"{place}\"\nproduct = \"{product}\"\nunits = {units}\n"
        );
    }
    text
}

/// The table and the households' money that a side file's text holds: what [`side_text`] wrote.
pub fn read_side(text: &str) -> (Table, BTreeMap<String, u64>) {
    let side: toml::Table = text.parse().expect("the side file is TOML");
    let custom = side["opening_custom"].as_table().expect("the settings");
    let whole = |value: &Value| {
        u64::try_from(value.as_integer().expect("a whole number")).expect("not under nothing")
    };
    let word = |value: &Value| value.as_str().expect("a word").to_owned();
    let demand = custom["demand"].as_array().expect("the demand rows");
    let table = demand
        .iter()
        .map(|row| {
            let product = word(&row["product"]);
            let known = DEMAND_PRODUCTS.iter().find(|p| **p == product);
            (
                (word(&row["place"]), *known.expect("a product of the table")),
                whole(&row["units"]),
            )
        })
        .collect();
    let cash = custom["cash"].as_array().expect("the cash rows");
    let money = cash
        .iter()
        .map(|row| (word(&row["household"]), whole(&row["micros"])))
        .collect();
    (table, money)
}

/// The comment lines of the rebuilt country's side file.
///
/// `country_pace` is off: the numbers close (ADR330 T1), so the country's utility, leisure and business services
/// open with the units their recipe makes, which their price is worked at.
pub const REBUILT_NOTE: &str =
    "# Shared custom and own pace on the rebuilt country (Tasks 12, 13 and 21 of the shared custom plan).
#
# Read joined to the rebuilt scenario's defines (`defines + \"\\n\" + this file`). `shared = true` deals every
# account the sellers of its place; the demand rows are what each place's households were asked for, and could
# pay for, of each product in a played first period, and the cash rows what each household opens with: what
# the last close paid it as an owner and, where its place's budget pays support every period, that `support`,
# which the budget opens without. Written by the ignored test `record_national_opening_demand` of
# `national_household_units` and never by hand. The defines are not edited.
";

/// The comment lines of the side file of the country a new national game plays (ADR373).
pub const GAME_NOTE: &str =
    "# Shared custom and own pace on the country a new national game plays (ADR373).
#
# Read joined to the rebuilt scenario's defines, before `abroad.toml` and `game.toml`. Its rows are those of
# `opening-custom.toml`, recorded in the game's own world: with its economy abroad and its rules, so a shop or
# a service abroad opens with the room its own buyers need. Written by the ignored test
# `record_game_opening_demand` of `national_household_units` and never by hand.
";

/// The rounds whose record counts as much as every round before it, enough for an opening to settle. After them a
/// round weighs less each time.
const HALVING_ROUNDS: usize = 24;

/// The parts a round's mean is made of, the last of them the round's own record and the others the table it
/// compiled with: two through `HALVING_ROUNDS`, one more a round after. A demand that swings between rounds as
/// wide as it did at the start then still comes to rest, on the mean of its swing.
pub const fn parts(round: usize) -> u64 {
    if round <= HALVING_ROUNDS {
        2
    } else {
        (round - HALVING_ROUNDS) as u64 + 2
    }
}

/// The mean of two tables, pair by pair, rounded down, the second as one part of `parts`; a pair one of them
/// lacks counts 0 there.
pub fn mean(first: &Table, second: &Table, parts: u64) -> Table {
    first
        .keys()
        .chain(second.keys())
        .map(|pair| {
            let of = |table: &Table| table.get(pair).copied().unwrap_or(0);
            (pair.clone(), weighed(of(first), of(second), parts))
        })
        .collect()
}

/// `second` as one part of `parts` and `first` as the others, rounded down.
fn weighed(first: u64, second: u64, parts: u64) -> u64 {
    let sum = u128::from(first) * u128::from(parts - 1) + u128::from(second);
    u64::try_from(sum / u128::from(parts)).unwrap_or(u64::MAX)
}

/// The mean of the money a round opened with and the money its close paid, household by household, rounded down.
/// Owners who open with more spend more on leisure and are paid less at the close: money carried over whole
/// swings between two rounds for ever.
pub fn mean_cash(
    first: &BTreeMap<String, u64>,
    second: &BTreeMap<String, u64>,
    parts: u64,
) -> BTreeMap<String, u64> {
    first
        .keys()
        .chain(second.keys())
        .map(|name| {
            let of = |cash: &BTreeMap<String, u64>| cash.get(name).copied().unwrap_or(0);
            (name.clone(), weighed(of(first), of(second), parts))
        })
        .collect()
}

/// Whether a figure stays put: equal, or moved by less than `STILL_PPM` parts in a million of the first.
pub const fn is_still(was: u128, now: u128) -> bool {
    was == now || was.abs_diff(now) * 1_000_000 < STILL_PPM * was
}

/// What each household was paid as an owner at one close: the sum of `paid` over the period's distributions and
/// company distributions by beneficiary. A household paid nothing has no entry.
pub fn paid_as_owner(stepped: &BenchPeriod) -> BTreeMap<FinalDemandPrincipalId, i128> {
    let mut paid: BTreeMap<FinalDemandPrincipalId, i128> = BTreeMap::new();
    let rows = stepped
        .receipts
        .distributions
        .iter()
        .map(|r| (r.beneficiary, r.paid))
        .chain(
            stepped
                .receipts
                .company_distributions
                .iter()
                .map(|r| (r.beneficiary, r.paid)),
        );
    for (beneficiary, amount) in rows {
        if let AccountId::Household(principal) = beneficiary {
            *paid.entry(principal).or_default() += amount.micro_units();
        }
    }
    paid
}

/// What each household of the counties was paid in income support by the public budgets at the open of a period, by
/// the name its subject gives it. The programs of the national fund are not in it: the first period pays them too.
pub fn support_paid(opening: &EconomicOpening, stepped: &BenchPeriod) -> BTreeMap<String, u64> {
    let names: BTreeMap<FinalDemandPrincipalId, String> = opening
        .households
        .iter()
        .filter(|h| economy_health::scope(&h.location.to_string()) == "domestic")
        .map(|h| (h.principal_id, crate::household_name(&h.subject)))
        .collect();
    let mut paid = BTreeMap::new();
    for row in &stepped.receipts.public_budgets {
        let AccountId::Household(principal) = row.recipient else {
            continue;
        };
        if row.treatment != PublicTransferTreatment::HouseholdIncomeSupport {
            continue;
        }
        if let Some(name) = names.get(&principal) {
            *paid.entry(name.clone()).or_default() +=
                u64::try_from(row.paid.micro_units()).expect("support is no debt");
        }
    }
    paid
}

/// The cash rows of a round: for every household of the opening, by the name its subject gives it, what it was paid
/// (0 where it was paid nothing).
///
/// # Errors
/// A household whose figure is negative or does not fit a `u64` (named), or a name twice.
pub fn cash_rows(
    opening: &EconomicOpening,
    paid: &BTreeMap<FinalDemandPrincipalId, i128>,
) -> Result<BTreeMap<String, u64>, String> {
    let mut rows = BTreeMap::new();
    for household in &opening.households {
        let name = crate::household_name(&household.subject);
        let micros = paid.get(&household.principal_id).copied().unwrap_or(0);
        let micros = u64::try_from(micros)
            .map_err(|_| format!("household {name} was paid {micros} micros, which is no u64"))?;
        if rows.insert(name.clone(), micros).is_some() {
            return Err(format!("household {name} is named twice"));
        }
    }
    Ok(rows)
}

/// The counties' places (by label) and households (by name): the scope `domestic` of `economy_health`.
pub struct Counties {
    pub places: BTreeSet<String>,
    households: BTreeSet<String>,
}

impl Counties {
    /// The counties of an opening.
    pub fn domestic(opening: &EconomicOpening) -> Self {
        Self::of(opening, true)
    }

    /// The places of an opening that are not counties: the regions abroad and the dependencies.
    pub fn abroad(opening: &EconomicOpening) -> Self {
        Self::of(opening, false)
    }

    fn of(opening: &EconomicOpening, domestic: bool) -> Self {
        let within = |location: EconomicLocation| {
            (economy_health::scope(&location.to_string()) == "domestic") == domestic
        };
        Self {
            places: opening
                .households
                .iter()
                .filter(|h| within(h.location))
                .map(|h| label(h.location))
                .collect(),
            households: opening
                .households
                .iter()
                .filter(|h| within(h.location))
                .map(|h| crate::household_name(&h.subject))
                .collect(),
        }
    }

    /// The counties' total of each product in a table.
    pub fn totals(&self, table: &Table) -> BTreeMap<&'static str, u128> {
        let mut found: BTreeMap<&'static str, u128> =
            DEMAND_PRODUCTS.iter().map(|p| (*p, 0)).collect();
        for ((place, product), units) in table {
            if self.places.contains(place) {
                *found.entry(product).or_default() += u128::from(*units);
            }
        }
        found
    }

    /// The counties' households' money in a table of cash rows.
    pub fn money(&self, cash: &BTreeMap<String, u64>) -> u128 {
        cash.iter()
            .filter(|(name, _)| self.households.contains(*name))
            .map(|(_, micros)| u128::from(*micros))
            .sum()
    }

    /// How far each product's total and the households' money (`money`) are from a table and its cash rows, in parts
    /// of a million of the first. A product sold in traces stands at nothing, as in [`Self::still`].
    pub fn drift(
        &self,
        tables: (&Table, &Table),
        cash: (&BTreeMap<String, u64>, &BTreeMap<String, u64>),
    ) -> BTreeMap<&'static str, u128> {
        let (was, now) = (self.totals(tables.0), self.totals(tables.1));
        let trace = was.values().sum::<u128>() / 1_000;
        let mut found: BTreeMap<_, _> = was
            .iter()
            .map(|(product, w)| {
                let traces = (*w).max(now[product]) < trace;
                let moved = w.abs_diff(now[product]) * 1_000_000;
                (*product, if traces { 0 } else { moved / (*w).max(1) })
            })
            .collect();
        let (held, paid) = (self.money(cash.0), self.money(cash.1));
        found.insert("money", held.abs_diff(paid) * 1_000_000 / held.max(1));
        found
    }

    /// A round is still when each product's total and the households' money stay put between the table and the
    /// money it compiled and the next ones. A product sold in traces (under a thousandth of all the units) is
    /// weighed against that thousandth: the mean of a table with nothing halves for ever.
    pub fn still(
        &self,
        tables: (&Table, &Table),
        cash: (&BTreeMap<String, u64>, &BTreeMap<String, u64>),
    ) -> bool {
        let (was, now) = (self.totals(tables.0), self.totals(tables.1));
        let trace = was.values().sum::<u128>() / 1_000;
        was.iter()
            .all(|(product, w)| is_still(*w, now[product]) || (*w).max(now[product]) < trace)
            && is_still(self.money(cash.0), self.money(cash.1))
    }
}

/// A pair that still moves: its place and product, the table's figure, the new one.
#[derive(Debug)]
pub struct Moving {
    pub pair: (String, &'static str),
    pub was: u64,
    pub now: u64,
}

impl Moving {
    /// The move in parts of a million of the table's figure (of the new one where the table has 0).
    pub fn ppm(&self) -> u128 {
        let diff = u128::from(self.was.abs_diff(self.now));
        diff * 1_000_000 / u128::from(self.was.max(1))
    }
}

/// The pairs of more than `SMALL` units (in either table) that differ from the table compiled with by more than
/// `BAND_PPM` of its figure; all of them where there was no table.
pub fn moving(was: Option<&Table>, now: &Table) -> Vec<Moving> {
    now.iter()
        .filter_map(|(pair, &figure)| {
            let before = was.map(|t| t.get(pair).copied().unwrap_or(0));
            let old = before.unwrap_or(0);
            if old.max(figure) <= SMALL {
                return None;
            }
            let row = Moving {
                pair: pair.clone(),
                was: old,
                now: figure,
            };
            let held = before.is_some() && row.ppm() <= BAND_PPM;
            (!held).then_some(row)
        })
        .collect()
}

/// The pairs of more than `SMALL` units whose bound of the units counted twice is above `BAND_PPM` of the figure.
pub fn twice_too_large(
    opening: &EconomicOpening,
    reading: &Reading,
) -> Vec<(String, &'static str, u64, u64)> {
    let places: BTreeSet<EconomicLocation> =
        opening.households.iter().map(|h| h.location).collect();
    let mut found = Vec::new();
    for place in places {
        for product in DEMAND_PRODUCTS {
            let figure = reading.figure((place, product));
            let twice = reading.twice.get(&(place, product)).copied().unwrap_or(0);
            if figure > SMALL && u128::from(twice) * 1_000_000 > u128::from(figure) * BAND_PPM {
                found.push((label(place), product, figure, twice));
            }
        }
    }
    found
}

/// The bound of the units counted twice and the figures, by product and scope (`domestic`, `dependency`,
/// `foreign`): (figure, bound).
pub fn by_product_and_scope(
    reading: &Reading,
    scope: fn(&str) -> &'static str,
) -> BTreeMap<(&'static str, &'static str), (u128, u128)> {
    let mut found: BTreeMap<(&'static str, &'static str), (u128, u128)> = BTreeMap::new();
    let mut add = |place: Place, figure: u64, twice: u64| {
        let row = found
            .entry((place.1, scope(&place.0.to_string())))
            .or_default();
        row.0 += u128::from(figure);
        row.1 += u128::from(twice);
    };
    let pairs: BTreeSet<Place> = reading
        .bought
        .keys()
        .chain(reading.priced_out.keys())
        .chain(reading.twice.keys())
        .copied()
        .collect();
    for place in pairs {
        add(
            place,
            reading.figure(place),
            reading.twice.get(&place).copied().unwrap_or(0),
        );
    }
    found
}

/// The area a site is paced over, as a line names it: the state of a county, the place of the rest.
fn area_text(location: EconomicLocation) -> String {
    let text = label(location);
    if location.to_string().starts_with("county:") {
        format!("state {}", text.get(..2).unwrap_or(&text))
    } else {
        text
    }
}

/// The units a batch of each site's process, by site: the template the process is installed on.
fn batch_units(opening: &EconomicOpening) -> BTreeMap<SiteId, (Product, u64)> {
    let output: BTreeMap<_, _> = opening
        .recipes
        .iter()
        .map(|t| {
            (
                t.id,
                ((t.output.good_id, t.output.unit_id), t.output.quantity),
            )
        })
        .collect();
    let mut found = BTreeMap::new();
    for site in &opening.sites {
        if let Some(process) = site.processes.first() {
            if let Some(&row) = output.get(&process.recipe) {
                found.insert(site.site_id, row);
            }
        }
    }
    found
}

/// Each service pace as the compiler works it, from the units a batch the paced sites carry against the country's
/// (`base` is the same country compiled without the table), by product and area: the pace in parts of a million
/// (rounded down), and the share without the room. Services only; the shops follow.
pub fn service_pace_lines(base: &EconomicOpening, paced: &EconomicOpening) -> Vec<String> {
    let keys: BTreeMap<Product, &str> = paced
        .commodity_labels
        .iter()
        .map(|l| ((l.good_id, l.unit_id), l.key.as_str()))
        .collect();
    let (was, now) = (batch_units(base), batch_units(paced));
    let mut found: BTreeMap<(String, String), (u128, u128, usize)> = BTreeMap::new();
    for site in &paced.sites {
        let (Some((product, own)), Some((_, country))) =
            (now.get(&site.site_id), was.get(&site.site_id))
        else {
            continue;
        };
        let Some(&key) = keys.get(product) else {
            continue;
        };
        if !matches!(
            key,
            "housing" | "household_services" | "utility" | "business_services" | "leisure"
        ) {
            continue;
        }
        let country_wide = matches!(key, "utility" | "business_services" | "leisure");
        let area = if country_wide && site.location.to_string().starts_with("county:") {
            "the country".to_owned()
        } else {
            area_text(site.location)
        };
        let ppm = u128::from(*own) * 1_000_000 / u128::from((*country).max(1));
        let row = found
            .entry((key.to_owned(), area))
            .or_insert((u128::MAX, 0, 0));
        row.0 = row.0.min(ppm);
        row.1 = row.1.max(ppm);
        row.2 += 1;
    }
    let room = 1_000_000 + u128::from(ROOM_PPM);
    let mut lines = Vec::new();
    for ((key, area), (low, high, sites)) in found {
        lines.push(format!(
            "PACE {key} {area}: units a batch against the country's {low} to {high} ppm over {sites} sites"
        ));
        if area == "the country" {
            let (bare_low, bare_high) = (low * 1_000_000 / room, high * 1_000_000 / room);
            lines.push(format!(
                "PACE WITHOUT ROOM {key} the country: {bare_low} to {bare_high} ppm (each figure times 1,000,000 over 1,000,000 + room_ppm {ROOM_PPM}, rounded down; the compiler's rounding up of the units a batch is still in it)"
            ));
        }
    }
    lines
}

/// Each place's shops' pace, from the blocks of their handling rows against the country's: the lowest and highest
/// over its shops' rows, in parts of a million (rounded down) of the block's units, a hundredfold.
pub fn shop_pace_lines(base: &EconomicOpening, paced: &EconomicOpening) -> Vec<String> {
    let blocks: BTreeMap<SiteId, Vec<(u64, u64)>> = base
        .sites
        .iter()
        .filter_map(|s| {
            s.merchant.as_ref().map(|m| {
                (
                    s.site_id,
                    m.handling
                        .iter()
                        .map(|h| (h.hours_per_unit, h.units))
                        .collect(),
                )
            })
        })
        .collect();
    let mut found: BTreeMap<String, (u128, u128, usize)> = BTreeMap::new();
    for site in &paced.sites {
        let (Some(merchant), Some(was)) = (site.merchant.as_ref(), blocks.get(&site.site_id))
        else {
            continue;
        };
        for (row, (_, units)) in merchant.handling.iter().zip(was) {
            let ppm = u128::from(row.units) * 1_000_000 / (u128::from((*units).max(1)) * 100);
            let entry = found
                .entry(label(site.location))
                .or_insert((u128::MAX, 0, 0));
            entry.0 = entry.0.min(ppm);
            entry.1 = entry.1.max(ppm);
            entry.2 += 1;
        }
    }
    found
        .into_iter()
        .map(|(place, (low, high, rows))| {
            format!("PACE-SHOP {place}: {low} to {high} ppm over {rows} handling rows")
        })
        .collect()
}

/// The sha256 of bytes as lowercase hex.
pub fn sha_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut text = String::new();
    for byte in Sha256::digest(bytes) {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::{is_still, mean, parts, weighed, Table, HALVING_ROUNDS, MAX_ROUNDS};

    fn table(rows: &[(&str, &'static str, u64)]) -> Table {
        rows.iter()
            .map(|(place, product, units)| (((*place).to_owned(), *product), *units))
            .collect()
    }

    #[test]
    fn the_mean_of_two_tables_rounds_down() {
        let first = table(&[("a", "food", 5), ("b", "food", 0)]);
        let second = table(&[("a", "food", 8), ("b", "food", 1)]);
        assert_eq!(
            mean(&first, &second, 2),
            table(&[("a", "food", 6), ("b", "food", 0)])
        );
        let lone_a = table(&[("a", "food", 5)]);
        let lone_b = table(&[("b", "food", 9)]);
        assert_eq!(
            mean(&lone_a, &lone_b, 2),
            table(&[("a", "food", 2), ("b", "food", 4)])
        );
    }

    #[test]
    fn a_demand_that_swings_comes_to_rest_on_the_mean_of_its_swing() {
        let mut held = 1_000_000_u64;
        for round in 1..=MAX_ROUNDS {
            let recorded = if round % 2 == 0 { 1_030_000 } else { 970_000 };
            let next = weighed(held, recorded, parts(round));
            let still = is_still(u128::from(held), u128::from(next));
            assert!(
                round < HALVING_ROUNDS + 5 || still,
                "round {round}: {held} to {next}"
            );
            held = next;
        }
        assert!(held.abs_diff(1_000_000) < 5_000, "{held}");
        let first = table(&[("a", "food", 9)]);
        let second = table(&[("a", "food", 1)]);
        assert_eq!(mean(&first, &second, 4), table(&[("a", "food", 7)]));
    }

    #[test]
    fn a_round_is_still_under_five_thousand_parts() {
        assert!(is_still(1_000_000, 1_004_999));
        assert!(!is_still(1_000_000, 1_005_000));
        assert!(is_still(1_000_000, 995_001));
        assert!(is_still(0, 0));
        assert!(!is_still(0, 1));
    }
}
