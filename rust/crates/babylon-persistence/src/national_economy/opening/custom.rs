//! Shared custom on the rebuilt country (C1 to C4 of the design of 27 November 2026): every account of a place
//! holds every seller of the place, each row with a weight in parts of `WHOLE`, and each seller's opening reach.
//!
//! Whole numbers only: quantities `u64`, products `u128`, every division named; no hash-map order decides a
//! weight, a tie or the order of a row.
use super::dealing::{self, Dealt, Exports};
use super::markets::{self, Preferences, Providers};
use super::pace::{self, AreaKey, Demand, Scope};
use super::routes::Network;
use super::targets::{self, PlaceInput};
use super::{equipment, fund, technique, Builder, NationalOpeningError, Result};
use crate::economic_catalog::EconomicHouseholdSeed;
use crate::national_economy::DEMAND_PRODUCTS;
use crate::national_transport::CargoClass;
use babylon_kernel::economic_identity::{EconomicFunction, TradeSet};
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    AccountId, CommodityKind, FinalDemandPrincipalId, GoodId, HouseholdKind, HouseholdNeedBasis,
    HouseholdPurchaseShare, SellerOpeningReach, SiteId, UnitId, MAX_HOUSEHOLD_NEEDS,
};
use std::collections::{BTreeMap, BTreeSet};

/// A key's weights sum to this many parts.
pub(super) const WHOLE: u64 = 1_000_000_000_000;
/// The weight of the second row of a service (C3), taken from the first: a millionth of the ask.
pub(super) const SECOND_ROW: u64 = 1_000_000;

/// One seller of a product in a place: what it could make and what is left of that after the workplaces' asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Candidate {
    pub site: SiteId,
    pub reach: u64,
    pub net: u64,
    /// What the workplaces ask of the seller (a shop is asked nothing).
    pub ask: u64,
}

/// A service seller's reach: `min(machine_batches, floor(labor_hours / hours_per_batch)) x units_per_batch`.
///
/// # Errors
/// `Policy` for a batch of 0 hours; `Arithmetic` on overflow.
pub(super) fn service_reach(
    machine_batches: u64,
    labor_hours: u64,
    hours_per_batch: u64,
    units_per_batch: u64,
) -> Result<u64> {
    let people = labor_hours
        .checked_div(hours_per_batch)
        .ok_or(NationalOpeningError::Policy)?;
    machine_batches
        .min(people)
        .checked_mul(units_per_batch)
        .ok_or(NationalOpeningError::Arithmetic)
}

/// A seller's reach less the workplaces' asks at it, never below 0.
pub(super) fn net_reach(reach: u64, asks: u64) -> u64 {
    reach.saturating_sub(asks)
}

/// A shop's hours less the hours its offer can lose, never below 0.
pub(super) fn shop_net_reach(hours: u64, held_back: u64) -> u64 {
    hours.saturating_sub(held_back)
}

/// The weights of a place's sellers, in seller order, summing to `WHOLE`: in proportion to net reach, or where
/// every net reach is 0 in proportion to reach; a seller of reach 0 holds no row and neither does one whose weight
/// comes to 0. The `WHOLE` is dealt by floors and largest remainder, ties to the lower seller id.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn weigh(place: &[Candidate]) -> Result<Vec<(SiteId, u64)>> {
    let mut sellers: Vec<Candidate> = place.iter().copied().filter(|c| c.reach > 0).collect();
    sellers.sort_unstable_by_key(|c| c.site);
    let by_net = sellers.iter().any(|c| c.net > 0);
    let weights: Vec<u64> = sellers
        .iter()
        .map(|c| if by_net { c.net } else { c.reach })
        .collect();
    if weights.iter().all(|&w| w == 0) {
        return Ok(Vec::new());
    }
    let parts = fund::deal_units(WHOLE, &weights)?;
    Ok(sellers
        .iter()
        .zip(parts)
        .filter(|(_, part)| *part > 0)
        .map(|(seller, part)| (seller.site, part))
        .collect())
}

/// The two rows of an account with one seller of a service (C3): the second takes a millionth from the first,
/// the rows in seller order.
pub(super) fn with_second(first: SiteId, second: SiteId) -> Vec<(SiteId, u64)> {
    let mut rows = vec![(first, WHOLE - SECOND_ROW), (second, SECOND_ROW)];
    rows.sort_unstable_by_key(|row| row.0);
    rows
}

/// The seller of the largest weight, the lower site id on a tie.
pub(super) fn largest(rows: &[(SiteId, u64)]) -> Option<SiteId> {
    rows.iter()
        .max_by_key(|&&(site, weight)| (weight, std::cmp::Reverse(site)))
        .map(|row| row.0)
}

/// The seller of the largest net reach, the lower site id on a tie; none for no seller with a reach.
pub(super) fn second_choice(candidates: &[Candidate]) -> Option<SiteId> {
    candidates
        .iter()
        .filter(|c| c.reach > 0)
        .max_by_key(|c| (c.net, std::cmp::Reverse(c.site)))
        .map(|c| c.site)
}

/// `total` dealt over the rows' weights, whole units, floors plus largest remainder, ties to the lower seller (the
/// rows come in seller order). One row takes the whole.
///
/// # Errors
/// `Policy` for weights that sum to 0; `Arithmetic` on overflow.
pub(super) fn parts(total: u64, rows: &[(SiteId, u64)]) -> Result<Vec<u64>> {
    if let [_] = rows {
        return Ok(vec![total]);
    }
    let weights: Vec<u64> = rows.iter().map(|row| row.1).collect();
    fund::deal_units(total, &weights)
}

/// The rows of every account that holds a seller of a product: its sellers with their weights, in seller order.
/// An account with no entry holds the one seller today's chain gives it.
pub(super) type SharedDealt =
    BTreeMap<(GoodId, UnitId, FinalDemandPrincipalId), Vec<(SiteId, u64)>>;

/// What the workplaces ask of a service seller in period 1, by seller and product.
type Asks = BTreeMap<(SiteId, GoodId, UnitId), u64>;

/// What the dealing reads of the sellers: who sells, who was dealt whom, and the fallback retailers' hours.
pub(super) struct Sellers<'a> {
    pub providers: &'a Providers,
    pub dealt: &'a Dealt,
    pub exported: &'a Exports,
    pub retail_hours: &'a BTreeMap<SiteId, u64>,
}

/// Whether the opening deals shared custom: the twelve trades and the side file's switch.
pub(super) fn applies(builder: &Builder<'_>) -> bool {
    builder.policy.trades == TradeSet::Twelve
        && builder
            .policy
            .opening_custom
            .as_ref()
            .is_some_and(|table| table.shared)
}

/// A requirement shared over a workplace's rows of one service by their caps (floors, largest remainder, ties
/// to the lower provider), each part at most its row's cap: what the engine asks of each provider.
fn input_parts(requirement: u64, rows: &[(SiteId, u64)]) -> Result<Vec<u64>> {
    let caps: Vec<u64> = rows.iter().map(|row| row.1).collect();
    if caps.iter().all(|&cap| cap == 0) {
        return Ok(vec![0; rows.len()]);
    }
    Ok(fund::deal_units(requirement, &caps)?
        .into_iter()
        .zip(caps)
        .map(|(part, cap)| part.min(cap))
        .collect())
}

/// The units the workplaces of the country ask of each service seller in period 1: a buying workplace's
/// requirement, its planned batches times the recipe's input, over the rows `producers` writes it.
fn workplace_asks(
    builder: &Builder<'_>,
    sellers: &Sellers<'_>,
    network: &mut Network<'_>,
    preferences: &mut Preferences,
) -> Result<Asks> {
    let mut asks = Asks::new();
    for actor in builder.actors.values().filter(|a| a.process_id.is_some()) {
        let recipe = builder
            .policy
            .recipes
            .get(&actor.function)
            .ok_or(NationalOpeningError::Policy)?;
        for (key, coefficient) in &recipe.inputs {
            let good = builder.commodity(key)?;
            if good.price.is_none() || !matches!(good.kind, CommodityKind::PeriodService { .. }) {
                continue;
            }
            let required = markets::required_input(builder, actor, key)?;
            if required == 0 {
                continue;
            }
            let home = markets::service_home(
                builder,
                (sellers.providers, network, preferences),
                sellers.dealt,
                actor,
                good,
            )?;
            let mut rows = dealing::service_rows(
                builder,
                sellers.providers,
                sellers.exported,
                actor,
                key,
                home,
                required,
            )?;
            rows.sort_unstable_by_key(|row| row.0);
            let need = super::quantity(actor.planned_batches, *coefficient)?;
            for (&(provider, _), part) in rows.iter().zip(input_parts(need, &rows)?) {
                let ask = asks
                    .entry((provider, good.good_id, good.unit_id))
                    .or_default();
                *ask = ask
                    .checked_add(part)
                    .ok_or(NationalOpeningError::Arithmetic)?;
            }
        }
    }
    Ok(asks)
}

/// The reach of every seller households may be dealt, found once before any household row is written.
#[derive(Default)]
pub(super) struct Reaches {
    /// The service sellers of each product by place: those of a reach above 0, in seller order.
    services: BTreeMap<(GoodId, UnitId), BTreeMap<EconomicLocation, Vec<Candidate>>>,
    /// What the engine reads of a service seller (`seller_reach`): the opening reach the table holds.
    engine: BTreeMap<(SiteId, GoodId, UnitId), u64>,
    /// The batches a service seller makes in period 1 (its machines or its people, whichever binds), for each
    /// seller whose engine reach is its batches times its units a batch (a fallback retailer's is its hours).
    batches: BTreeMap<(SiteId, GoodId, UnitId), u64>,
    /// The shops of each place, in seller order, each with its hours and those less what its offer can lose.
    shops: BTreeMap<EconomicLocation, Vec<Candidate>>,
    /// Each shop's hours.
    hours: BTreeMap<SiteId, u64>,
}

/// One service seller's figures: what it could make, what is left after the workplaces' asks, and what the
/// engine reads.
struct Figures {
    reach: u64,
    net: u64,
    engine: u64,
    /// The batches behind `reach`; none for a fallback retailer, whose engine figure is its hours.
    batches: Option<u64>,
}

/// A service seller's reach from its people and its machines of period 1, never from its plan. A fallback
/// retailer keeps the hours its retailing takes (`retail_hours`) from its own product, while the engine reads
/// every hour of a merchant.
fn service_figures(
    builder: &Builder<'_>,
    sellers: &Sellers<'_>,
    machines: &BTreeMap<SiteId, u64>,
    asked: u64,
    site: SiteId,
) -> Result<Figures> {
    let actor = builder
        .actors
        .get(&site)
        .ok_or(NationalOpeningError::Identity)?;
    let recipe = builder
        .policy
        .recipes
        .get(&actor.function)
        .ok_or(NationalOpeningError::Policy)?;
    let all = super::quantity(actor.employed, builder.policy.work_hours_per_person)?;
    let retailing = sellers.retail_hours.get(&site).copied();
    let batches = machines
        .get(&site)
        .copied()
        .ok_or(NationalOpeningError::Identity)?;
    let people = all.saturating_sub(retailing.unwrap_or(0));
    let hours = technique::hours(builder, actor.function, actor.location)?;
    let reach = service_reach(batches, people, hours, recipe.output_units_per_batch)?;
    Ok(Figures {
        reach,
        net: net_reach(reach, asked),
        engine: if retailing.is_some() { all } else { reach },
        batches: retailing
            .is_none()
            .then(|| batches.min(people.checked_div(hours).unwrap_or(0))),
    })
}

/// Per place, the hours the offers of its shops can lose: the engine holds back `orders - 1` hours in the market
/// of a good whose block holds more than one unit, and the figure is counted from above, one hour for every rung
/// an account of the place can bid there (its need, and each want of the good in its list).
fn held_back(builder: &Builder<'_>) -> Result<BTreeMap<EconomicLocation, u64>> {
    let mut held = BTreeMap::<EconomicLocation, u64>::new();
    for household in &builder.opening.households {
        let collective = household.kind == HouseholdKind::CollectiveResidence;
        for row in markets::purchases(builder, household)? {
            let good = builder.commodity(&row.key)?;
            if !matches!(good.kind, CommodityKind::Storable { .. })
                || markets::handling(builder.policy, &row.key)?.units <= 1
            {
                continue;
            }
            let wants = builder
                .policy
                .household_wants
                .iter()
                .filter(|want| {
                    want.key == row.key
                        && !(collective && want.basis == HouseholdNeedBasis::Households)
                })
                .count();
            let rungs = u64::try_from(wants)
                .ok()
                .and_then(|wants| wants.checked_add(1))
                .ok_or(NationalOpeningError::Arithmetic)?;
            let total = held.entry(household.location).or_default();
            *total = total
                .checked_add(rungs)
                .ok_or(NationalOpeningError::Arithmetic)?;
        }
    }
    Ok(held)
}

impl Reaches {
    /// Reads the reach of every service seller, at every location, and every shop.
    fn read(
        builder: &Builder<'_>,
        sellers: &Sellers<'_>,
        asks: &Asks,
        (network, preferences): (&mut Network<'_>, &mut Preferences),
    ) -> Result<Self> {
        let machines =
            equipment::opening_batches(builder, sellers.providers, network, preferences)?;
        let mut found = Self::default();
        let services: BTreeSet<(GoodId, UnitId)> = builder
            .policy
            .commodities
            .values()
            .filter(|good| matches!(good.kind, CommodityKind::PeriodService { .. }))
            .map(|good| (good.good_id, good.unit_id))
            .collect();
        for (&(good_id, unit_id), locations) in sellers.providers {
            if !services.contains(&(good_id, unit_id)) {
                continue;
            }
            for (location, sites) in locations.locations() {
                for &site in sites {
                    let asked = asks.get(&(site, good_id, unit_id)).copied().unwrap_or(0);
                    let figures = service_figures(builder, sellers, &machines, asked, site)?;
                    found
                        .engine
                        .insert((site, good_id, unit_id), figures.engine);
                    if let Some(batches) = figures.batches {
                        found.batches.insert((site, good_id, unit_id), batches);
                    }
                    if figures.reach > 0 {
                        found
                            .services
                            .entry((good_id, unit_id))
                            .or_default()
                            .entry(location)
                            .or_default()
                            .push(Candidate {
                                site,
                                reach: figures.reach,
                                net: figures.net,
                                ask: asked,
                            });
                    }
                }
            }
        }
        for places in found.services.values_mut() {
            for list in places.values_mut() {
                list.sort_unstable_by_key(|c| c.site);
            }
        }
        found.read_shops(builder)?;
        Ok(found)
    }

    /// Rewrites what the engine reads of each paced seller: its batches times its own units a batch.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub(super) fn set_own_units(&mut self, units: &BTreeMap<SiteId, u64>) -> Result<()> {
        for (&(site, good, unit), &batches) in &self.batches {
            if let Some(&own) = units.get(&site) {
                let reach = batches
                    .checked_mul(own)
                    .ok_or(NationalOpeningError::Arithmetic)?;
                self.engine.insert((site, good, unit), reach);
            }
        }
        Ok(())
    }

    /// The service sellers of a product by place, each of a reach above 0, in seller order.
    pub(super) fn sellers_of(
        &self,
        product: (GoodId, UnitId),
    ) -> impl Iterator<Item = (EconomicLocation, &[Candidate])> {
        self.services
            .get(&product)
            .into_iter()
            .flat_map(|places| places.iter().map(|(place, list)| (*place, list.as_slice())))
    }

    /// The shops by place, each with its hours and net reach, in seller order.
    pub(super) fn shops_by_place(&self) -> impl Iterator<Item = (EconomicLocation, &[Candidate])> {
        self.shops
            .iter()
            .map(|(place, list)| (*place, list.as_slice()))
    }

    fn read_shops(&mut self, builder: &Builder<'_>) -> Result<()> {
        let held = held_back(builder)?;
        for actor in builder.actors.values().filter(|actor| {
            actor.employed > 0 && actor.function == EconomicFunction::DistributionTransport
        }) {
            let hours = super::quantity(actor.employed, builder.policy.work_hours_per_person)?;
            let lost = held.get(&actor.location).copied().unwrap_or(0);
            self.shops
                .entry(actor.location)
                .or_default()
                .push(Candidate {
                    site: actor.site_id,
                    reach: hours,
                    net: shop_net_reach(hours, lost),
                    ask: 0,
                });
            self.hours.insert(actor.site_id, hours);
        }
        for list in self.shops.values_mut() {
            list.sort_unstable_by_key(|c| c.site);
        }
        Ok(())
    }

    /// What the engine reads as one seller's reach of a product: a service seller's figure, a shop's hours.
    fn engine_reach(&self, site: SiteId, good: GoodId, unit: UnitId) -> Option<u64> {
        self.engine
            .get(&(site, good, unit))
            .or_else(|| self.hours.get(&site))
            .copied()
    }
}

/// The products of public provision: those a recipe with no margin makes. With a table of day-one demand their
/// households are dealt offices by the persons of each place (`target_public`); without one they keep the one row
/// the dealing of services gives them.
fn public_products(builder: &Builder<'_>) -> Result<BTreeSet<(GoodId, UnitId)>> {
    let mut found = BTreeSet::new();
    for recipe in builder.policy.recipes.values() {
        if recipe.margin_bps.is_none() {
            let good = builder.commodity(&recipe.output)?;
            found.insert((good.good_id, good.unit_id));
        }
    }
    Ok(found)
}

/// What the dealing has worked out already: a place's rows of a product, and the second seller of a place's
/// account of a service.
#[derive(Default)]
struct Worked {
    places: BTreeMap<(GoodId, UnitId, EconomicLocation), Vec<(SiteId, u64)>>,
    seconds: BTreeMap<(GoodId, UnitId, EconomicLocation, SiteId), Option<SiteId>>,
    /// The dealing of each paced product's areas by the table of day-one demand; none without a table.
    targeted: Option<Targets>,
}

impl Worked {
    /// Every seller of a product in a place with a reach, each with its weight; none for a place with none.
    fn place(
        &mut self,
        reaches: &Reaches,
        product: (GoodId, UnitId),
        shop: bool,
        location: EconomicLocation,
    ) -> Result<Vec<(SiteId, u64)>> {
        let key = (product.0, product.1, location);
        if let Some(held) = self.places.get(&key) {
            return Ok(held.clone());
        }
        let sellers = if shop {
            reaches.shops.get(&location)
        } else {
            reaches
                .services
                .get(&product)
                .and_then(|places| places.get(&location))
        };
        let rows = sellers
            .map(|list| weigh(list))
            .transpose()?
            .unwrap_or_default();
        self.places.insert(key, rows.clone());
        Ok(rows)
    }
}

/// The dealing by demand of every paced service of the country: for each product and area, the weights of each
/// place with a row, and what is left of each seller's capacity.
#[derive(Default)]
struct Targets {
    scope: BTreeMap<(GoodId, UnitId), Scope>,
    areas: BTreeMap<((GoodId, UnitId), AreaKey), targets::Dealt>,
}

impl Targets {
    fn area(&self, product: (GoodId, UnitId), place: EconomicLocation) -> Option<&targets::Dealt> {
        let scope = *self.scope.get(&product)?;
        self.areas.get(&(product, pace::area_of(place, scope)))
    }

    /// The weights of a place's accounts; none for a place whose row is 0 or an area with no reach.
    fn row(
        &self,
        product: (GoodId, UnitId),
        place: EconomicLocation,
    ) -> Option<&Vec<(SiteId, u64)>> {
        self.area(product, place)?.weights.get(&place)
    }

    /// C3's second seller: of the largest capacity left among the area's other sellers, the lower site id on a
    /// tie; none where no other has any left.
    fn second(
        &self,
        product: (GoodId, UnitId),
        place: EconomicLocation,
        first: SiteId,
    ) -> Option<SiteId> {
        self.area(product, place)?
            .left
            .iter()
            .filter(|&(&site, &left)| site != first && left > 0)
            .max_by_key(|&(&site, &left)| (left, std::cmp::Reverse(site)))
            .map(|(&site, _)| site)
    }
}

/// Deals each paced service of the country by the table: its areas' places with their sellers and their rows.
fn target(
    builder: &Builder<'_>,
    reaches: &Reaches,
    demand: &Demand,
    network: &mut Network<'_>,
) -> Result<Targets> {
    let mut found = Targets::default();
    for key in DEMAND_PRODUCTS {
        let Some((_, scope)) = pace::service_scope(key) else {
            continue;
        };
        let good = builder.commodity(key)?;
        let product = (good.good_id, good.unit_id);
        found.scope.insert(product, scope);
        let mut areas = BTreeMap::<AreaKey, BTreeMap<EconomicLocation, PlaceInput>>::new();
        for (place, list) in reaches
            .sellers_of(product)
            .filter(|(place, _)| dealing::state(*place).is_some())
        {
            areas
                .entry(pace::area_of(place, scope))
                .or_default()
                .entry(place)
                .or_default()
                .sellers = list.to_vec();
        }
        for place in demand.places().filter(|&p| dealing::state(p).is_some()) {
            areas
                .entry(pace::area_of(place, scope))
                .or_default()
                .entry(place)
                .or_default()
                .demand = demand.at(place, key);
        }
        for (area, places) in areas {
            deal_area(&mut found, (product, area), &places, network)?;
        }
    }
    target_public(builder, reaches, network, &mut found)?;
    Ok(found)
}

fn deal_area(
    found: &mut Targets,
    key: ((GoodId, UnitId), AreaKey),
    places: &BTreeMap<EconomicLocation, PlaceInput>,
    network: &mut Network<'_>,
) -> Result<()> {
    let mut nearest = |own: EconomicLocation, offered: &BTreeSet<EconomicLocation>| {
        network.nearest(own, CargoClass::General, offered.iter().copied())
    };
    found
        .areas
        .insert(key, targets::deal_area(places, &mut nearest)?);
    Ok(())
}

/// Deals public provision over the country: every office is asked the same share of what it can do, by its own
/// place first and then by the nearest places whose offices are too few, those of its state before the others. The
/// payroll says where an office stands and not whom it serves: a state capital's serves the state and Washington's
/// the country. A place's demand is what its households need, so it has no row in the table of day-one demand.
fn target_public(
    builder: &Builder<'_>,
    reaches: &Reaches,
    network: &mut Network<'_>,
    found: &mut Targets,
) -> Result<()> {
    for recipe in builder.policy.recipes.values() {
        let key = &recipe.output;
        if recipe.margin_bps.is_some() {
            continue;
        }
        let good = builder.commodity(key)?;
        let product = (good.good_id, good.unit_id);
        found.scope.insert(product, Scope::Country);
        let mut places = BTreeMap::<EconomicLocation, PlaceInput>::new();
        for (place, list) in reaches
            .sellers_of(product)
            .filter(|(place, _)| dealing::state(*place).is_some())
        {
            places.entry(place).or_default().sellers = list.to_vec();
        }
        for household in &builder.opening.households {
            if dealing::state(household.location).is_none() {
                continue;
            }
            for row in markets::purchases(builder, household)? {
                if row.key == *key {
                    let demand = &mut places.entry(household.location).or_default().demand;
                    *demand = demand
                        .checked_add(row.need)
                        .and_then(|sum| sum.checked_add(row.want))
                        .ok_or(NationalOpeningError::Arithmetic)?;
                }
            }
        }
        let mut areas = BTreeMap::<AreaKey, BTreeMap<EconomicLocation, PlaceInput>>::new();
        for (place, input) in places {
            areas
                .entry(pace::area_of(place, Scope::Country))
                .or_default()
                .insert(place, input);
        }
        for (area, places) in areas {
            deal_area(found, (product, area), &places, network)?;
        }
    }
    Ok(())
}

/// C3: the seller an account of `own` takes a second row at, for a service: of the largest net reach in the
/// nearest other place of its area that holds a seller other than `first`. The area is the state; for a service
/// of the country the places of its own state come first, then the country's. `nearest` gives a place among
/// those it is handed; where it gives none, the place of the lowest key.
fn second_seller(
    places: &BTreeMap<EconomicLocation, Vec<Candidate>>,
    network: &mut Network<'_>,
    (own, first): (EconomicLocation, SiteId),
    country_wide: bool,
) -> Result<Option<SiteId>> {
    let other = |(place, list): &(&EconomicLocation, &Vec<Candidate>)| {
        **place != own && dealing::state(**place).is_some() && list.iter().any(|c| c.site != first)
    };
    let mut candidates: Vec<EconomicLocation> = places
        .iter()
        .filter(other)
        .filter(|(place, _)| dealing::state(**place) == dealing::state(own))
        .map(|(place, _)| *place)
        .collect();
    if candidates.is_empty() && country_wide {
        candidates = places
            .iter()
            .filter(other)
            .map(|(place, _)| *place)
            .collect();
    }
    let Some(&lowest) = candidates.first() else {
        return Ok(None);
    };
    let chosen = network
        .nearest(own, CargoClass::General, candidates.iter().copied())?
        .unwrap_or(lowest);
    let list: Vec<Candidate> = places
        .get(&chosen)
        .map(|list| list.iter().copied().filter(|c| c.site != first).collect())
        .unwrap_or_default();
    Ok(second_choice(&list))
}

/// One account's rows of a service: its own place's sellers by weight; where its place holds none, the seller
/// today's chain gives it. An account with one row takes a second at a seller of its area (C3).
fn service_rows(
    context: (&Builder<'_>, &Sellers<'_>, &Reaches),
    network: &mut Network<'_>,
    worked: &mut Worked,
    (household, key): (&EconomicHouseholdSeed, &str),
) -> Result<Vec<(SiteId, u64)>> {
    let (builder, sellers, reaches) = context;
    let good = builder.commodity(key)?;
    let product = (good.good_id, good.unit_id);
    let at = match worked
        .targeted
        .as_ref()
        .and_then(|targets| targets.row(product, household.location))
    {
        Some(row) => row.clone(),
        None => worked.place(reaches, product, false, household.location)?,
    };
    if at.len() > 1 {
        return Ok(at);
    }
    let first = if let Some(&(only, _)) = at.first() {
        only
    } else {
        let account = AccountId::Household(household.principal_id);
        let Some(today) = sellers
            .dealt
            .get(&(good.good_id, good.unit_id, account))
            .copied()
        else {
            return Ok(Vec::new());
        };
        today
    };
    if reaches
        .engine_reach(first, good.good_id, good.unit_id)
        .is_none_or(|reach| reach == 0)
    {
        return Ok(at);
    }
    let second_key = (good.good_id, good.unit_id, household.location, first);
    let second = if let Some(known) = worked.seconds.get(&second_key) {
        *known
    } else if let Some(left) = worked
        .targeted
        .as_ref()
        .and_then(|targets| targets.second(product, household.location, first))
    {
        worked.seconds.insert(second_key, Some(left));
        Some(left)
    } else {
        let found = match reaches.services.get(&product) {
            Some(places) => second_seller(
                places,
                network,
                (household.location, first),
                builder.policy.country_services.iter().any(|k| k == key),
            )?,
            None => None,
        };
        worked.seconds.insert(second_key, found);
        found
    };
    Ok(match second {
        Some(second) => with_second(first, second),
        None if at.is_empty() => Vec::new(),
        None => at,
    })
}

/// Deals every account of the country that is not carved the sellers of its place: one row for each seller of the
/// product in the account's own place with a reach above 0, by the same weights for every account of the place;
/// where its place holds none, the one seller today's chain gives it. Without a table of day-one demand public
/// provision is left out.
/// A service account with one row takes a second (C3). A carved account takes one row, its parent's seller of
/// the largest weight. Accounts of a dependency or of a region abroad are as today (no entry).
pub(super) fn deal_shared(
    builder: &Builder<'_>,
    sellers: &Sellers<'_>,
    network: &mut Network<'_>,
    (reaches, demand): (&Reaches, Option<&Demand>),
) -> Result<SharedDealt> {
    let parents = dealing::carved_parents(builder);
    let carved: BTreeSet<_> = parents.values().flatten().copied().collect();
    let public = public_products(builder)?;
    let mut shared = SharedDealt::new();
    let mut worked = Worked {
        targeted: demand
            .map(|demand| target(builder, reaches, demand, network))
            .transpose()?,
        ..Worked::default()
    };
    for household in &builder.opening.households {
        if carved.contains(&household.principal_id) || dealing::state(household.location).is_none()
        {
            continue;
        }
        for row in markets::purchases(builder, household)? {
            let good = builder.commodity(&row.key)?;
            let product = (good.good_id, good.unit_id);
            if worked.targeted.is_none() && public.contains(&product) {
                continue;
            }
            let rows = if matches!(good.kind, CommodityKind::Storable { .. }) {
                worked.place(reaches, product, true, household.location)?
            } else {
                service_rows(
                    (builder, sellers, reaches),
                    network,
                    &mut worked,
                    (household, &row.key),
                )?
            };
            if rows.is_empty() {
                continue;
            }
            if let Some(top) = largest(&rows) {
                for child in parents.get(&household.principal_id).into_iter().flatten() {
                    shared.insert((product.0, product.1, *child), vec![(top, WHOLE)]);
                }
            }
            shared.insert((product.0, product.1, household.principal_id), rows);
        }
    }
    Ok(shared)
}

/// The two tables of the market policy: each key of several rows with its weights, and each seller of such a row
/// with the reach the engine reads of it at the opening (not the net figure: C4 compares what a seller can make
/// with what it could at the opening).
///
/// # Errors
/// `Policy` for a seller of a row with no reach; `Bounds` past the engine's bound on either table.
fn tables(
    rows: &SharedDealt,
    reaches: &Reaches,
) -> Result<(Vec<HouseholdPurchaseShare>, Vec<SellerOpeningReach>)> {
    let mut shares = Vec::new();
    let mut opening = BTreeMap::<(SiteId, GoodId, UnitId), u64>::new();
    for (&(good_id, unit_id, principal_id), sellers) in rows {
        if sellers.len() < 2 {
            continue;
        }
        for &(seller_site_id, weight) in sellers {
            shares.push(HouseholdPurchaseShare {
                principal_id,
                seller_site_id,
                good_id,
                unit_id,
                weight,
            });
            let reach = reaches
                .engine_reach(seller_site_id, good_id, unit_id)
                .filter(|&reach| reach > 0)
                .ok_or(NationalOpeningError::Policy)?;
            opening.insert((seller_site_id, good_id, unit_id), reach);
        }
    }
    if shares.len() > MAX_HOUSEHOLD_NEEDS || opening.len() > MAX_HOUSEHOLD_NEEDS {
        return Err(NationalOpeningError::Bounds);
    }
    shares.sort_unstable_by_key(HouseholdPurchaseShare::key);
    let reaches = opening
        .into_iter()
        .map(
            |((site_id, good_id, unit_id), opening_reach)| SellerOpeningReach {
                site_id,
                good_id,
                unit_id,
                opening_reach,
            },
        )
        .collect();
    Ok((shares, reaches))
}

/// The dealing of shared custom: every account's rows and the reaches they stand on.
#[derive(Default)]
pub(super) struct Shared {
    rows: SharedDealt,
    reaches: Reaches,
}

impl Shared {
    pub(super) fn rows(&self) -> &SharedDealt {
        &self.rows
    }

    /// Writes the two tables into the market policy, at the end of the wiring so that the fund reads them.
    ///
    /// # Errors
    /// `Policy` for rows of several sellers and no market policy; `Bounds` past the engine's bound.
    pub(super) fn write_tables(&self, builder: &mut Builder<'_>) -> Result<()> {
        let (shares, reaches) = tables(&self.rows, &self.reaches)?;
        if shares.is_empty() {
            return Ok(());
        }
        let clearing = builder
            .opening
            .market_clearing
            .as_mut()
            .ok_or(NationalOpeningError::Policy)?;
        clearing.household_shares = shares;
        clearing.seller_reaches = reaches;
        Ok(())
    }
}

/// What the dealing and the pace read of the sellers: every seller's reach, with the workplaces' asks at it, at the
/// country's recipes.
pub(super) struct Counted {
    pub(super) reaches: Reaches,
    /// The table of day-one demand where the side file holds one, set by the pace.
    pub(super) demand: Option<Demand>,
}

/// Counts the workplaces' asks and every seller's reach where the side file switches shared custom on; nothing
/// otherwise.
pub(super) fn count(
    builder: &Builder<'_>,
    sellers: &Sellers<'_>,
    network: &mut Network<'_>,
    preferences: &mut Preferences,
) -> Result<Option<Counted>> {
    if !applies(builder) {
        return Ok(None);
    }
    let asks = workplace_asks(builder, sellers, network, preferences)?;
    let reaches = Reaches::read(builder, sellers, &asks, (network, preferences))?;
    Ok(Some(Counted {
        reaches,
        demand: None,
    }))
}

/// Deals shared custom on what was counted; nothing where the side file does not switch it on.
pub(super) fn deal(
    builder: &Builder<'_>,
    sellers: &Sellers<'_>,
    network: &mut Network<'_>,
    counted: Option<Counted>,
) -> Result<Shared> {
    let Some(Counted {
        reaches, demand, ..
    }) = counted
    else {
        return Ok(Shared::default());
    };
    let rows = deal_shared(builder, sellers, network, (&reaches, demand.as_ref()))?;
    Ok(Shared { rows, reaches })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(byte: u8) -> SiteId {
        SiteId::from_bytes([byte; 32])
    }

    fn seller(byte: u8, reach: u64, net: u64) -> Candidate {
        Candidate {
            site: site(byte),
            reach,
            net,
            ask: 0,
        }
    }

    #[test]
    fn a_place_deals_its_sellers_by_net_reach() {
        let rows = weigh(&[seller(1, 100, 60), seller(2, 80, 40)]).expect("weighs");
        assert_eq!(
            rows,
            [(site(1), 600_000_000_000), (site(2), 400_000_000_000)]
        );
    }

    #[test]
    fn the_workplaces_asks_come_off_a_seller_s_reach() {
        assert_eq!(net_reach(100, 40), 60);
        assert_eq!(net_reach(100, 100), 0);
        assert_eq!(net_reach(10, 40), 0);
    }

    #[test]
    fn a_place_with_no_net_reach_deals_by_reach() {
        let rows = weigh(&[seller(1, 30, 0), seller(2, 10, 0)]).expect("weighs");
        assert_eq!(
            rows,
            [(site(1), 750_000_000_000), (site(2), 250_000_000_000)]
        );
    }

    #[test]
    fn a_seller_of_no_reach_holds_no_row() {
        let rows = weigh(&[seller(1, 0, 0), seller(2, 10, 10)]).expect("weighs");
        assert_eq!(rows, [(site(2), WHOLE)]);
        let rows = weigh(&[seller(1, 0, 0), seller(2, 0, 0)]).expect("weighs");
        assert_eq!(rows, Vec::<(SiteId, u64)>::new());
    }

    #[test]
    fn a_place_with_one_shop_holds_that_shop_alone() {
        assert_eq!(weigh(&[seller(7, 500, 400)]), Ok(vec![(site(7), WHOLE)]));
    }

    #[test]
    fn the_rows_come_in_seller_order_and_sum_to_the_whole() {
        let rows = weigh(&[seller(3, 7, 7), seller(1, 7, 7), seller(2, 7, 7)]).expect("weighs");
        assert_eq!(
            rows.iter().map(|row| row.0).collect::<Vec<_>>(),
            [site(1), site(2), site(3)]
        );
        assert_eq!(rows.iter().map(|row| row.1).sum::<u64>(), WHOLE);
        // 10^12 / 3 leaves one part over: it goes to the lowest seller on equal remainders.
        assert_eq!(rows[0].1, 333_333_333_334);
    }

    #[test]
    fn a_net_reach_of_nothing_beside_a_net_reach_drops_the_empty_row() {
        let rows = weigh(&[seller(1, 100, 0), seller(2, 100, 50)]).expect("weighs");
        assert_eq!(rows, [(site(2), WHOLE)]);
    }

    #[test]
    fn a_second_row_takes_a_millionth_from_the_first() {
        assert_eq!(
            with_second(site(9), site(2)),
            [(site(2), 1_000_000), (site(9), 999_999_000_000)]
        );
        assert_eq!(
            with_second(site(1), site(2)),
            [(site(1), 999_999_000_000), (site(2), 1_000_000)]
        );
    }

    #[test]
    fn a_carved_account_takes_its_parent_s_largest_row() {
        let rows = [(site(1), 300_u64), (site(2), 400), (site(3), 400)];
        assert_eq!(largest(&rows), Some(site(2)));
        assert_eq!(largest(&[]), None);
    }

    #[test]
    fn the_second_seller_is_the_one_of_the_largest_net_reach() {
        let list = [seller(4, 90, 50), seller(2, 90, 50), seller(3, 90, 20)];
        assert_eq!(second_choice(&list), Some(site(2)));
        assert_eq!(second_choice(&[seller(1, 0, 0)]), None);
    }

    #[test]
    fn a_service_seller_s_reach_is_its_machines_or_its_people() {
        // Machines for 30 batches, people for floor(250 / 8) = 31 batches: 30 batches of 1,000 units.
        assert_eq!(service_reach(30, 250, 8, 1_000), Ok(30_000));
        // People bind: floor(100 / 8) = 12 batches.
        assert_eq!(service_reach(30, 100, 8, 1_000), Ok(12_000));
        assert_eq!(
            service_reach(30, 100, 0, 1_000),
            Err(NationalOpeningError::Policy)
        );
        assert_eq!(
            service_reach(u64::MAX, u64::MAX, 1, 2),
            Err(NationalOpeningError::Arithmetic)
        );
    }

    #[test]
    fn a_shop_s_offer_gives_up_the_hours_it_can_lose() {
        assert_eq!(shop_net_reach(100, 7), 93);
        assert_eq!(shop_net_reach(5, 7), 0);
    }

    #[test]
    fn a_workplace_asks_each_provider_its_part_never_above_its_row() {
        let rows = [(site(1), 30_u64), (site(2), 10)];
        // 10 over weights 30 and 10: 7.5 and 2.5, the odd unit to the lower provider on equal remainders.
        assert_eq!(input_parts(10, &rows), Ok(vec![8, 2]));
        // A requirement past the caps is cut to each row's cap.
        assert_eq!(input_parts(100, &rows), Ok(vec![30, 10]));
        assert_eq!(input_parts(5, &[]), Ok(Vec::new()));
    }

    #[test]
    fn an_account_s_units_are_dealt_by_its_weights() {
        let rows = [(site(1), 600_000_000_000_u64), (site(2), 400_000_000_000)];
        assert_eq!(parts(10, &rows), Ok(vec![6, 4]));
        assert_eq!(parts(3, &rows), Ok(vec![2, 1]));
        assert_eq!(parts(7, &[(site(9), WHOLE)]), Ok(vec![7]));
    }

    #[test]
    fn the_tables_hold_each_key_of_several_rows_and_each_seller_once() {
        let account = |byte: u8| FinalDemandPrincipalId::from_bytes([byte; 32]);
        let (good, unit) = (GoodId::from_bytes([1; 32]), UnitId::from_bytes([2; 32]));
        let mut rows = SharedDealt::new();
        rows.insert(
            (good, unit, account(2)),
            vec![(site(1), 600_000_000_000), (site(2), 400_000_000_000)],
        );
        rows.insert(
            (good, unit, account(1)),
            vec![(site(1), 999_999_000_000), (site(3), 1_000_000)],
        );
        rows.insert((good, unit, account(3)), vec![(site(1), WHOLE)]);
        let mut reaches = Reaches::default();
        reaches.engine.insert((site(1), good, unit), 50);
        reaches.hours.insert(site(2), 70);
        reaches.hours.insert(site(3), 9);
        let (shares, opening) = tables(&rows, &reaches).expect("the tables are written");
        // Account 1's rows come before account 2's, each key's in seller order; the key of one row has none.
        assert_eq!(
            shares
                .iter()
                .map(|row| (row.principal_id, row.seller_site_id, row.weight))
                .collect::<Vec<_>>(),
            [
                (account(1), site(1), 999_999_000_000),
                (account(1), site(3), 1_000_000),
                (account(2), site(1), 600_000_000_000),
                (account(2), site(2), 400_000_000_000),
            ]
        );
        // One reach row a seller and product, the engine's figure (a service seller's, a shop's hours).
        assert_eq!(
            opening
                .iter()
                .map(|row| (row.site_id, row.opening_reach))
                .collect::<Vec<_>>(),
            [(site(1), 50), (site(2), 70), (site(3), 9)]
        );
        // A seller with no reach is refused.
        reaches.hours.remove(&site(3));
        assert_eq!(tables(&rows, &reaches), Err(NationalOpeningError::Policy));
    }
}
