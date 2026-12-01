//! The rows of shared custom on the compiled rebuilt country (Task 12 of the shared custom plan): who holds which
//! seller of which product, read from the opening's own tables and the engine's own reach. Whole numbers only.
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    self as engine, FinalDemandPrincipalId, GoodId, MerchantRole, SiteId, UnitId,
};
use babylon_persistence::economic_catalog::{CompiledEconomicOpening, EconomicOpening};
use std::collections::{BTreeMap, BTreeSet};

/// The weights of one key sum to this many parts.
pub const WHOLE: u64 = 1_000_000_000_000;
/// The weight of the second row of a service.
pub const SECOND_ROW: u64 = 1_000_000;

type Product = (GoodId, UnitId);
type Key = (FinalDemandPrincipalId, GoodId, UnitId);

/// What each place's sellers of a product can make in period 1, as the engine reads it (`seller_reach`), summed:
/// the owners of a process that makes the product, each of a reach above 0.
pub fn reach_by_place(
    opening: &EconomicOpening,
    compiled: &CompiledEconomicOpening,
) -> BTreeMap<(Product, EconomicLocation), u64> {
    let place: BTreeMap<SiteId, EconomicLocation> = opening
        .sites
        .iter()
        .map(|site| (site.site_id, site.location))
        .collect();
    let mut found = BTreeMap::<(Product, EconomicLocation), u64>::new();
    for output in &compiled.catalog.process_outputs {
        let reach = engine::seller_reach(
            &compiled.catalog,
            &compiled.state,
            1,
            output.site_id,
            output.good_id,
            output.unit_id,
        );
        if let (Some(&at), Ok(reach)) = (place.get(&output.site_id), reach) {
            *found
                .entry(((output.good_id, output.unit_id), at))
                .or_default() += reach;
        }
    }
    found
}

/// What the compiled country holds, counted.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub purchase_rows: usize,
    pub connections: usize,
    pub share_rows: usize,
    pub reach_rows: usize,
    pub keys_of_several_rows: usize,
}

/// The counts the plan prints beside Task 1's (83,759 purchase rows, 85,848 connections).
pub fn counts(opening: &EconomicOpening) -> Counts {
    let clearing = opening.market_clearing.as_ref();
    let mut rows = BTreeMap::<Key, usize>::new();
    for row in &opening.policies.household_purchases {
        *rows
            .entry((row.principal_id, row.good_id, row.unit_id))
            .or_default() += 1;
    }
    Counts {
        purchase_rows: opening.policies.household_purchases.len(),
        connections: opening.policies.service_connections.len(),
        share_rows: clearing.map_or(0, |c| c.household_shares.len()),
        reach_rows: clearing.map_or(0, |c| c.seller_reaches.len()),
        keys_of_several_rows: rows.values().filter(|&&n| n > 1).count(),
    }
}

/// The sellers each product has at each place, as the engine reads them in period 1: the owners of a process
/// that makes it, and for a stored good the retail merchants, each of a reach above 0.
fn sellers(
    opening: &EconomicOpening,
    compiled: &CompiledEconomicOpening,
) -> BTreeMap<(Product, EconomicLocation), BTreeSet<SiteId>> {
    let place: BTreeMap<SiteId, EconomicLocation> = opening
        .sites
        .iter()
        .map(|site| (site.site_id, site.location))
        .collect();
    let catalog = &compiled.catalog;
    let mut found = BTreeMap::<(Product, EconomicLocation), BTreeSet<SiteId>>::new();
    for output in &catalog.process_outputs {
        let product = (output.good_id, output.unit_id);
        let reach = engine::seller_reach(
            catalog,
            &compiled.state,
            1,
            output.site_id,
            output.good_id,
            output.unit_id,
        );
        if let (Some(&at), Ok(reach)) = (place.get(&output.site_id), reach) {
            if reach > 0 {
                found
                    .entry((product, at))
                    .or_default()
                    .insert(output.site_id);
            }
        }
    }
    let shops: Vec<SiteId> = catalog
        .merchants
        .iter()
        .filter(|row| row.role == MerchantRole::Retail)
        .map(|row| row.site_id)
        .collect();
    let goods: BTreeSet<Product> = opening
        .policies
        .household_purchases
        .iter()
        .map(|row| (row.good_id, row.unit_id))
        .filter(|product| !found.keys().any(|(made, _)| made == product))
        .collect();
    for shop in shops {
        let Some(&at) = place.get(&shop) else {
            continue;
        };
        for &(good, unit) in &goods {
            if engine::seller_reach(catalog, &compiled.state, 1, shop, good, unit)
                .is_ok_and(|r| r > 0)
            {
                found.entry(((good, unit), at)).or_default().insert(shop);
            }
        }
    }
    found
}

/// What a read of the country finds wrong, and what it counts.
#[derive(Debug, Default)]
pub struct Reading {
    /// Accounts of a place with several sellers whose rows are not the place's rows and are not one row.
    pub unlike: Vec<String>,
    /// A key whose weights do not sum to `WHOLE`, or whose rows and share rows are not the same sellers.
    pub bad_weights: Vec<String>,
    /// Rows of a purchase key not in seller order.
    pub unsorted: usize,
    /// Accounts holding one row where their place's rows are several (carved accounts).
    pub one_row_in_a_place_of_several: usize,
    /// Account-keys of a place with no seller of the product (one row today's chain gives, or two).
    pub sellerless: usize,
    /// Share rows of the weight of a second row (C3): a millionth of the ask.
    pub second_rows: usize,
    /// Sellers of a reach, over every place and product the accounts hold rows in.
    pub expected: usize,
    /// (place, product, seller) of a seller with a reach that holds no row of its place's accounts.
    pub dropped: BTreeSet<(String, String, String)>,
}

/// The first four bytes of a site id, as hex.
pub fn short(site: SiteId) -> String {
    use std::fmt::Write as _;
    site.as_bytes()[..4]
        .iter()
        .fold(String::new(), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
}

fn rows_by_key(opening: &EconomicOpening) -> BTreeMap<Key, Vec<SiteId>> {
    let mut rows = BTreeMap::<Key, Vec<SiteId>>::new();
    for row in &opening.policies.household_purchases {
        rows.entry((row.principal_id, row.good_id, row.unit_id))
            .or_default()
            .push(row.retailer_site_id);
    }
    rows
}

/// Reads every account's rows against its place's sellers. `public` names the products of public provision, which
/// keep one row.
pub fn read(
    opening: &EconomicOpening,
    compiled: &CompiledEconomicOpening,
    public: &BTreeSet<Product>,
    labels: &BTreeMap<Product, String>,
) -> Reading {
    let mut reading = Reading::default();
    let clearing = opening.market_clearing.as_ref();
    let rows = rows_by_key(opening);
    reading.unsorted = rows
        .values()
        .filter(|sellers| sellers.windows(2).any(|pair| pair[0] >= pair[1]))
        .count();
    for ((principal, good, unit), held) in &rows {
        if held.len() < 2 {
            continue;
        }
        let shares = clearing.map_or(&[][..], |c| c.shares_of(*principal, *good, *unit));
        let total: u64 = shares.iter().map(|s| s.weight).sum();
        let same = shares
            .iter()
            .map(|s| s.seller_site_id)
            .eq(held.iter().copied());
        if total != WHOLE || !same {
            reading.bad_weights.push(format!(
                "{} sellers, weights {total}, share rows {}",
                held.len(),
                shares.len()
            ));
        }
    }
    reading.second_rows = clearing.map_or(0, |c| {
        c.household_shares
            .iter()
            .filter(|share| share.weight == SECOND_ROW)
            .count()
    });
    let at: BTreeMap<_, _> = opening
        .households
        .iter()
        .map(|h| (h.principal_id, h.location))
        .collect();
    // The rows of a place: the rows most accounts of it hold, by product.
    let mut by_place = BTreeMap::<(EconomicLocation, Product), BTreeMap<Vec<SiteId>, usize>>::new();
    for ((principal, good, unit), held) in &rows {
        if let Some(&location) = at.get(principal) {
            *by_place
                .entry((location, (*good, *unit)))
                .or_default()
                .entry(held.clone())
                .or_default() += 1;
        }
    }
    let has = sellers(opening, compiled);
    for ((location, product), kinds) in &by_place {
        let name = labels.get(product).cloned().unwrap_or_default();
        if public.contains(product) {
            continue;
        }
        // A place with no seller of a product holds today's chain, one seller or two: the accounts of it differ.
        let Some(expected) = has.get(&(*product, *location)) else {
            reading.sellerless += kinds.values().sum::<usize>();
            continue;
        };
        let majority = kinds
            .iter()
            .max_by_key(|(sellers, count)| (**count, sellers.len()))
            .map(|(sellers, _)| sellers.clone())
            .unwrap_or_default();
        for (held, count) in kinds {
            if *held != majority && held.len() != 1 {
                reading.unlike.push(format!(
                    "{location} {name}: {count} accounts hold {} rows, the place's {}",
                    held.len(),
                    majority.len()
                ));
            }
            if held.len() == 1 && majority.len() > 1 {
                reading.one_row_in_a_place_of_several += count;
            }
        }
        reading.expected += expected.len();
        for seller in expected.iter().filter(|s| !majority.contains(s)) {
            reading
                .dropped
                .insert((location.to_string(), name.clone(), short(*seller)));
        }
    }
    reading
}

/// Every reach row against `seller_reach` of period 1 on the compiled opening; returns the rows that differ.
pub fn reach_differences(
    opening: &EconomicOpening,
    compiled: &CompiledEconomicOpening,
) -> Vec<String> {
    let Some(clearing) = opening.market_clearing.as_ref() else {
        return Vec::new();
    };
    clearing
        .seller_reaches
        .iter()
        .filter_map(|row| {
            let engine = engine::seller_reach(
                &compiled.catalog,
                &compiled.state,
                1,
                row.site_id,
                row.good_id,
                row.unit_id,
            );
            (engine != Ok(row.opening_reach)).then(|| {
                format!(
                    "{:?} {:?} {:?}: table {} engine {engine:?}",
                    row.site_id, row.good_id, row.unit_id, row.opening_reach
                )
            })
        })
        .collect()
}
