//! Each place's own pace (P1 to P5 of the design of 27 November 2026): the areas a seller is paced over, the pace
//! a seller keeps to what its people were asked for on day one, and the units a batch and the blocks it sets.
//!
//! Whole numbers only: every division names its rounding (up for a pace, so that a paced seller can make what it is
//! asked and the room on top).
use super::custom::Counted;
use super::{markets, technique, templates, ActorContext, Builder, NationalOpeningError, Result};
use crate::economic_catalog::RecipeTemplateId;
use crate::national_economy::grain::FinancialDomainId;
use crate::national_economy::{GameHandling, DEMAND_PRODUCTS};
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::CommodityKind;
use std::collections::{BTreeMap, BTreeSet};

/// One whole, in parts of a million.
const MILLION: u64 = 1_000_000;

/// An area a seller is paced over: the country, one state, or a place that is its own state and country (a
/// dependency or a region abroad).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum AreaKey {
    Country,
    State([u8; 2]),
    Place(EconomicLocation),
}

/// The state and the country a place belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Areas {
    pub state: AreaKey,
    pub country: AreaKey,
}

/// A place's state and country: a county's own state and the country; a dependency or a region abroad is its own
/// state and its own country.
pub(super) fn area(location: EconomicLocation) -> Areas {
    match super::dealing::state(location) {
        Some(state) => Areas {
            state: AreaKey::State(state),
            country: AreaKey::Country,
        },
        None => Areas {
            state: AreaKey::Place(location),
            country: AreaKey::Place(location),
        },
    }
}

/// `ceil(whole x (1,000,000 + room_ppm) / over)`, in parts of a million.
fn ceil_ppm(whole: u128, room_ppm: u32, over: u128) -> Result<u64> {
    let raised = whole
        .checked_mul(u128::from(MILLION) + u128::from(room_ppm))
        .ok_or(NationalOpeningError::Arithmetic)?;
    u64::try_from(raised.div_ceil(over)).map_err(|_| NationalOpeningError::Arithmetic)
}

/// `ceil((demand + asks) x (1,000,000 + room_ppm) / reach)`, in parts of a million; none where the area has no
/// reach.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn pace_ppm(demand: u64, asks: u64, reach: u64, room_ppm: u32) -> Result<Option<u64>> {
    if reach == 0 {
        return Ok(None);
    }
    ceil_ppm(
        u128::from(demand) + u128::from(asks),
        room_ppm,
        u128::from(reach),
    )
    .map(Some)
}

fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// A place's shops' pace: the hours its demand takes at the scenario's blocks, `sum(units x hours / block units)`
/// worked as one fraction, over the shops' net reach, `ceil(H x (1,000,000 + room_ppm) / A)`; none where the shops
/// have no net reach.
///
/// # Errors
/// `Policy` for a block of 0 units; `Arithmetic` on overflow.
pub(super) fn shop_pace_ppm(
    demand: &[(u64, GameHandling)],
    net_reach: u64,
    room_ppm: u32,
) -> Result<Option<u64>> {
    let overflow = || NationalOpeningError::Arithmetic;
    let mut common = 1_u128;
    for (_, block) in demand {
        if block.units == 0 {
            return Err(NationalOpeningError::Policy);
        }
        let units = u128::from(block.units);
        common = (common / gcd(common, units))
            .checked_mul(units)
            .ok_or_else(overflow)?;
    }
    if net_reach == 0 {
        return Ok(None);
    }
    let mut hours = 0_u128;
    for (units, block) in demand {
        let part = u128::from(*units)
            .checked_mul(u128::from(block.hours))
            .and_then(|taken| taken.checked_mul(common / u128::from(block.units)))
            .ok_or_else(overflow)?;
        hours = hours.checked_add(part).ok_or_else(overflow)?;
    }
    let over = common
        .checked_mul(u128::from(net_reach))
        .ok_or_else(overflow)?;
    ceil_ppm(hours, room_ppm, over).map(Some)
}

/// The units a batch of a paced site: `ceil(n x pace_ppm / 1,000,000)`, at least 1.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn units_per_batch(n: u64, pace_ppm: u64) -> Result<u64> {
    let raised = u128::from(n)
        .checked_mul(u128::from(pace_ppm))
        .ok_or(NationalOpeningError::Arithmetic)?;
    u64::try_from(raised.div_ceil(u128::from(MILLION)).max(1))
        .map_err(|_| NationalOpeningError::Arithmetic)
}

/// A paced shop's block: `hours x 100` hours per `ceil(units x 100 x pace_ppm / 1,000,000)` units.
///
/// # Errors
/// `Policy` for a block of 0 units; `Arithmetic` on overflow.
pub(super) fn shop_block(handling: GameHandling, pace_ppm: u64) -> Result<GameHandling> {
    if handling.units == 0 {
        return Err(NationalOpeningError::Policy);
    }
    let units = units_per_batch(
        handling
            .units
            .checked_mul(100)
            .ok_or(NationalOpeningError::Arithmetic)?,
        pace_ppm,
    )?;
    Ok(GameHandling {
        hours: handling
            .hours
            .checked_mul(100)
            .ok_or(NationalOpeningError::Arithmetic)?,
        units,
    })
}

/// The scope a service is paced over (item 2 of the plan): housing and household services over a state; utility,
/// business services and leisure over the whole country.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Scope {
    State,
    Country,
}

/// The key of a paced service as the table names it, and the scope it is paced over; none for any other product.
pub(super) fn service_scope(key: &str) -> Option<(&'static str, Scope)> {
    let scope = match key {
        "housing" | "household_services" => Scope::State,
        "utility" | "business_services" | "leisure" => Scope::Country,
        _ => return None,
    };
    DEMAND_PRODUCTS
        .iter()
        .find(|product| **product == key)
        .map(|product| (*product, scope))
}

/// The area a place is paced over for a scope.
pub(super) fn area_of(location: EconomicLocation, scope: Scope) -> AreaKey {
    match scope {
        Scope::State => area(location).state,
        Scope::Country => area(location).country,
    }
}

/// The table of day-one demand, as the compiler reads it: every place the opening holds households in, with a
/// row for each of the eight products (0 is a row), and the two settings.
#[derive(Debug)]
pub(super) struct Demand {
    pub(super) room_ppm: u32,
    pub(super) country_pace: bool,
    places: BTreeSet<EconomicLocation>,
    units: BTreeMap<(EconomicLocation, &'static str), u64>,
}

impl Demand {
    /// Reads the policy's table against the opening's places; none where the policy holds no row.
    ///
    /// # Errors
    /// `Policy` for a place the opening does not hold, a pair twice, a product not among the eight, a missing
    /// pair, or a table without its settings.
    pub(super) fn read(builder: &Builder<'_>) -> Result<Option<Self>> {
        let Some(table) = builder
            .policy
            .opening_custom
            .as_ref()
            .filter(|table| !table.demand.is_empty())
        else {
            return Ok(None);
        };
        let (Some(room_ppm), Some(country_pace)) = (table.room_ppm, table.country_pace) else {
            return Err(NationalOpeningError::Policy);
        };
        let mut labels = BTreeMap::<String, EconomicLocation>::new();
        for household in &builder.opening.households {
            labels.insert(
                templates::part_label(FinancialDomainId::detailed(household.location)),
                household.location,
            );
        }
        let mut units = BTreeMap::new();
        for row in &table.demand {
            let place = *labels.get(&row.place).ok_or(NationalOpeningError::Policy)?;
            let product = DEMAND_PRODUCTS
                .iter()
                .find(|product| **product == row.product)
                .ok_or(NationalOpeningError::Policy)?;
            if units.insert((place, *product), row.units).is_some() {
                return Err(NationalOpeningError::Policy);
            }
        }
        let places: BTreeSet<EconomicLocation> = labels.into_values().collect();
        for &place in &places {
            for product in DEMAND_PRODUCTS {
                if !units.contains_key(&(place, product)) {
                    return Err(NationalOpeningError::Policy);
                }
            }
        }
        Ok(Some(Self {
            room_ppm,
            country_pace,
            places,
            units,
        }))
    }

    /// The places the table holds, in key order.
    pub(super) fn places(&self) -> impl Iterator<Item = EconomicLocation> + '_ {
        self.places.iter().copied()
    }

    /// The units a place's households were asked for of a product: 0 for a product or place the table lacks.
    pub(super) fn at(&self, place: EconomicLocation, product: &str) -> u64 {
        DEMAND_PRODUCTS
            .iter()
            .find(|name| **name == product)
            .and_then(|name| self.units.get(&(place, *name)))
            .copied()
            .unwrap_or(0)
    }

    /// The units of a product over the places of an area for a scope.
    pub(super) fn over(&self, product: &str, scope: Scope, key: AreaKey) -> Result<u64> {
        self.places()
            .filter(|&place| area_of(place, scope) == key)
            .try_fold(0_u64, |sum, place| {
                sum.checked_add(self.at(place, product))
                    .ok_or(NationalOpeningError::Arithmetic)
            })
    }
}

/// Whether a service is paced over an area: a state's always; the country's only where `country_pace` is true; a
/// place that is its own country (a dependency or a region abroad), always.
fn is_paced(scope: Scope, country_pace: bool, area: AreaKey) -> bool {
    scope == Scope::State || country_pace || matches!(area, AreaKey::Place(_))
}

/// The paces of the services: for each paced product and area, `D` the table's units over the area, `W` the
/// workplaces' asks at its sellers and `R` their reach at the country's recipe. Utility, business services and
/// leisure are paced in the country only where `country_pace` is true; a dependency and a region abroad hold one
/// area of their own each and are always paced.
fn service_paces(
    builder: &Builder<'_>,
    counted: &Counted,
    demand: &Demand,
) -> Result<BTreeMap<(&'static str, AreaKey), u64>> {
    let mut found = BTreeMap::new();
    for key in DEMAND_PRODUCTS {
        let Some((_, scope)) = service_scope(key) else {
            continue;
        };
        let good = builder.commodity(key)?;
        let mut sellers = BTreeMap::<AreaKey, (u64, u64)>::new();
        for (place, list) in counted.reaches.sellers_of((good.good_id, good.unit_id)) {
            let total = sellers.entry(area_of(place, scope)).or_default();
            for seller in list {
                total.0 = total
                    .0
                    .checked_add(seller.ask)
                    .ok_or(NationalOpeningError::Arithmetic)?;
                total.1 = total
                    .1
                    .checked_add(seller.reach)
                    .ok_or(NationalOpeningError::Arithmetic)?;
            }
        }
        for (area, (asks, reach)) in sellers {
            if !is_paced(scope, demand.country_pace, area) {
                continue;
            }
            let units = demand.over(key, scope, area)?;
            if let Some(ppm) = pace_ppm(units, asks, reach, demand.room_ppm)? {
                found.insert((key, area), ppm);
            }
        }
    }
    Ok(found)
}

/// The pace of each place's shops: the hours the place's demand of the shop goods takes at the scenario's blocks,
/// over the shops' net reach.
fn shop_paces(
    builder: &Builder<'_>,
    counted: &Counted,
    demand: &Demand,
) -> Result<BTreeMap<EconomicLocation, u64>> {
    let mut goods = Vec::new();
    for key in DEMAND_PRODUCTS {
        if matches!(builder.commodity(key)?.kind, CommodityKind::Storable { .. }) {
            goods.push((key, markets::handling(builder.policy, key)?));
        }
    }
    let mut found = BTreeMap::new();
    for (place, shops) in counted.reaches.shops_by_place() {
        let net = shops.iter().try_fold(0_u64, |sum, shop| {
            sum.checked_add(shop.net)
                .ok_or(NationalOpeningError::Arithmetic)
        })?;
        let rows: Vec<(u64, GameHandling)> = goods
            .iter()
            .map(|(key, block)| (demand.at(place, key), *block))
            .collect();
        if let Some(ppm) = shop_pace_ppm(&rows, net, demand.room_ppm)? {
            found.insert(place, ppm);
        }
    }
    Ok(found)
}

/// The units a batch of a site: its own where the pace set one, the country's otherwise.
///
/// # Errors
/// `Policy` for a trade with no recipe.
pub(super) fn site_units(builder: &Builder<'_>, actor: &ActorContext) -> Result<u64> {
    if let Some(&units) = builder.paced_units.get(&actor.site_id) {
        return Ok(units);
    }
    country_units(builder, actor)
}

/// The units a batch of a site's trade at the country's recipe.
///
/// # Errors
/// `Policy` for a trade with no recipe.
pub(super) fn country_units(builder: &Builder<'_>, actor: &ActorContext) -> Result<u64> {
    Ok(builder
        .policy
        .recipes
        .get(&actor.function)
        .ok_or(NationalOpeningError::Policy)?
        .output_units_per_batch)
}

/// The units a batch a site's PRICE is worked at (item 5): its own for housing and household services; the
/// country's for utility, business services and leisure, wherever they are paced.
///
/// # Errors
/// `Policy` for a trade with no recipe.
pub(super) fn price_units(builder: &Builder<'_>, actor: &ActorContext) -> Result<u64> {
    let recipe = builder
        .policy
        .recipes
        .get(&actor.function)
        .ok_or(NationalOpeningError::Policy)?;
    match service_scope(&recipe.output) {
        Some((_, Scope::State)) => site_units(builder, actor),
        _ => country_units(builder, actor),
    }
}

/// A shop's block of a good at a place: the scenario's, at its place's pace where it has one.
///
/// # Errors
/// `Policy` for a good with no block; `Arithmetic` on overflow.
pub(super) fn shop_handling(
    builder: &Builder<'_>,
    location: EconomicLocation,
    key: &str,
) -> Result<GameHandling> {
    let block = markets::handling(builder.policy, key)?;
    match builder.shop_paces.get(&location) {
        Some(&ppm) => shop_block(block, ppm),
        None => Ok(block),
    }
}

/// Appends one template for each trade and area whose units a batch differ from the country's (the trade's hours,
/// machines and inputs a batch, its own output), in the order of trade, area key and technique, and installs each
/// paced site's process on its area's template of its technique.
fn install_paces(
    builder: &mut Builder<'_>,
    services: &BTreeMap<(&'static str, AreaKey), u64>,
) -> Result<()> {
    let trades = builder.policy.trades.functions();
    let mut wanted =
        BTreeMap::<(usize, AreaKey, bool), (EconomicFunction, EconomicLocation, u64)>::new();
    let mut sites = Vec::new();
    for actor in builder.actors.values().filter(|a| a.process_id.is_some()) {
        let recipe = builder
            .policy
            .recipes
            .get(&actor.function)
            .ok_or(NationalOpeningError::Policy)?;
        let Some((key, scope)) = service_scope(&recipe.output) else {
            continue;
        };
        let area = area_of(actor.location, scope);
        let Some(&ppm) = services.get(&(key, area)) else {
            continue;
        };
        let units = units_per_batch(recipe.output_units_per_batch, ppm)?;
        if units == recipe.output_units_per_batch {
            continue;
        }
        let position = trades
            .iter()
            .position(|f| *f == actor.function)
            .ok_or(NationalOpeningError::Policy)?;
        let at = (
            position,
            area,
            technique::periphery(builder.policy, actor.location),
        );
        wanted.insert(at, (actor.function, actor.location, units));
        sites.push((actor.site_id, at, units));
    }
    let mut ids = BTreeMap::new();
    for (index, (&at, &(function, location, units))) in wanted.iter().enumerate() {
        // A periphery site's area takes the periphery recipe (PER-378); every other the country's.
        let base_id = technique::recipe_id(builder.policy, function, location)?;
        let mut template = builder
            .opening
            .recipes
            .iter()
            .find(|template| template.id == base_id)
            .ok_or(NationalOpeningError::Identity)?
            .clone();
        template.output.quantity = units;
        let id = RecipeTemplateId(
            u16::try_from(trades.len() + 1 + index)
                .map_err(|_| NationalOpeningError::Arithmetic)?,
        );
        template.id = id;
        builder.opening.recipes.push(template);
        ids.insert(at, id);
    }
    for (site, at, units) in sites {
        let id = *ids.get(&at).ok_or(NationalOpeningError::Identity)?;
        let index = *builder
            .sites
            .get(&site)
            .ok_or(NationalOpeningError::Identity)?;
        for process in &mut builder.opening.sites[index].processes {
            process.recipe = id;
        }
        builder.paced_units.insert(site, units);
    }
    Ok(())
}

/// Rewrites the handling rows of every shop of a paced place to the place's block.
fn pace_shops(builder: &mut Builder<'_>, shops: BTreeMap<EconomicLocation, u64>) -> Result<()> {
    for site in &mut builder.opening.sites {
        let (Some(merchant), Some(&ppm)) = (site.merchant.as_mut(), shops.get(&site.location))
        else {
            continue;
        };
        for row in &mut merchant.handling {
            let block = shop_block(
                GameHandling {
                    hours: row.hours_per_unit,
                    units: row.units,
                },
                ppm,
            )?;
            row.hours_per_unit = block.hours;
            row.units = block.units;
        }
    }
    builder.shop_paces = shops;
    Ok(())
}

/// Sets each place's pace from what was counted and the table of day-one demand: the paced templates, the paced
/// sites' installations, the shops' blocks, and the engine's reach at each site's own units, and hands the table on
/// for the dealing; with no table nothing moves.
///
/// # Errors
/// `Policy` for a table the opening does not match; `Arithmetic` on overflow.
pub(super) fn wire(builder: &mut Builder<'_>, counted: Option<&mut Counted>) -> Result<()> {
    let Some(counted) = counted else {
        return Ok(());
    };
    let Some(demand) = Demand::read(builder)? else {
        return Ok(());
    };
    let services = service_paces(builder, counted, &demand)?;
    let shops = shop_paces(builder, counted, &demand)?;
    install_paces(builder, &services)?;
    pace_shops(builder, shops)?;
    counted.reaches.set_own_units(&builder.paced_units)?;
    counted.demand = Some(demand);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use babylon_kernel::economic_location::ForeignCounterpart;
    use babylon_kernel::geography::CountyGeoid;

    fn county(geoid: &str) -> EconomicLocation {
        EconomicLocation::domestic_county(
            CountyGeoid::try_from(geoid).expect("a geoid of a domestic county"),
        )
        .expect("a domestic county")
    }

    fn block(hours: u64, units: u64) -> GameHandling {
        GameHandling { hours, units }
    }

    #[test]
    fn a_state_s_pace_is_its_demand_and_asks_over_its_reach_with_room() {
        // D 900, W 100, R 800, room 3,000: ceil(1,000 x 1,003,000 / 800).
        assert_eq!(pace_ppm(900, 100, 800, 3000), Ok(Some(1_253_750)));
        // Rounded up: 7 x 1,003,000 / 3 = 2,340,333.33.
        assert_eq!(pace_ppm(7, 0, 3, 3000), Ok(Some(2_340_334)));
        assert_eq!(pace_ppm(900, 100, 0, 3000), Ok(None));
        assert_eq!(
            pace_ppm(u64::MAX, u64::MAX, 1, 20_000),
            Err(NationalOpeningError::Arithmetic)
        );
    }

    #[test]
    fn a_place_s_shops_pace_is_the_hours_its_demand_takes_over_their_net_reach() {
        // 5,200 hours of demand where the shops can give 5,000: ceil(5,200 x 1,003,000 / 5,000).
        assert_eq!(
            shop_pace_ppm(&[(5200, block(1, 1))], 5000, 3000),
            Ok(Some(1_043_120))
        );
        // Blocks of 52 and 13 units, summed as one fraction: 10 x 5/52 + 26 x 3/13 = 6.9615 hours.
        let demand = [(10, block(5, 52)), (26, block(3, 13))];
        // ceil((50 + 312) x 1,003,000 / (52 x 4)) = ceil(1,745,... ) worked as one fraction.
        assert_eq!(
            shop_pace_ppm(&demand, 4, 3000),
            Ok(Some(
                u64::try_from((362_u128 * 1_003_000).div_ceil(52 * 4)).expect("fits")
            ))
        );
        assert_eq!(shop_pace_ppm(&demand, 0, 3000), Ok(None));
        assert_eq!(
            shop_pace_ppm(&[(1, block(1, 0))], 5, 3000),
            Err(NationalOpeningError::Policy)
        );
    }

    #[test]
    fn the_country_s_share_has_the_plan_s_pace() {
        // R 1,000, W 100, D 760, room 3,000: ceil(860 x 1,003,000 / 1,000).
        assert_eq!(pace_ppm(760, 100, 1000, 3000), Ok(Some(862_580)));
    }

    #[test]
    fn a_country_is_paced_only_where_the_switch_says_and_a_state_or_place_always() {
        let wayne = area(county("26163"));
        let canada = area(EconomicLocation::Foreign(ForeignCounterpart::Canada));
        for country_pace in [true, false] {
            assert!(is_paced(Scope::State, country_pace, wayne.state));
            assert!(is_paced(Scope::Country, country_pace, canada.country));
        }
        assert!(is_paced(Scope::Country, true, wayne.country));
        assert!(!is_paced(Scope::Country, false, wayne.country));
    }

    #[test]
    fn a_paced_site_makes_its_units_up_to_the_pace_and_at_least_one() {
        assert_eq!(units_per_batch(1000, 1_253_750), Ok(1254));
        assert_eq!(units_per_batch(800, 1_000_001), Ok(801));
        assert_eq!(units_per_batch(1000, 1_000_000), Ok(1000));
        assert_eq!(units_per_batch(3, 1), Ok(1));
        assert_eq!(
            units_per_batch(u64::MAX, u64::MAX),
            Err(NationalOpeningError::Arithmetic)
        );
    }

    #[test]
    fn a_paced_shop_moves_in_steps_of_a_hundredth_of_its_block() {
        assert_eq!(shop_block(block(5, 52), 1_043_120), Ok(block(500, 5425)));
        assert_eq!(shop_block(block(5, 52), 1_000_000), Ok(block(500, 5200)));
        assert_eq!(
            shop_block(block(5, 0), 1_000_000),
            Err(NationalOpeningError::Policy)
        );
    }

    #[test]
    fn a_county_is_in_its_state_and_the_country_and_a_region_abroad_is_its_own() {
        let wayne = area(county("26163"));
        assert_eq!(wayne.state, AreaKey::State(*b"26"));
        assert_eq!(wayne.country, AreaKey::Country);
        assert_eq!(area(county("26125")).state, wayne.state);
        assert_ne!(area(county("01073")).state, wayne.state);
        let canada = EconomicLocation::Foreign(ForeignCounterpart::Canada);
        assert_eq!(
            area(canada),
            Areas {
                state: AreaKey::Place(canada),
                country: AreaKey::Place(canada)
            }
        );
    }
}
