//! Finite supplier preferences, recurring household purchases and funded offers.
use super::custom::{self, SharedDealt};
use super::dealing::{self, Dealt, Exports, Need};
use super::pace::Demand;
use super::routes::Network;
use super::{
    actors, pace, technique, templates, ActorContext, Builder, NationalOpeningError, Result,
};
use crate::national_economy::grain::FinancialDomainId;

use crate::economic_catalog::{
    CommodityAmount, EconomicHouseholdSeed, MerchantSeed, OpeningCommodityStock,
    ResidentStaffingPoolSeed,
};
use crate::national_transport::CargoClass;

use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::{EconomicFunction, TradeSet};
use babylon_kernel::economic_location::EconomicLocation;

use crate::national_economy::{
    GameCommodity, GameHandling, GamePrice, GameProcurement, GameRecipe, NationalGamePolicy,
    DEMAND_PRODUCTS,
};
use babylon_kernel::content_digest;
use babylon_material_circuit::HouseholdKind;
use babylon_material_circuit::{
    AccountId, CommodityKind, CorridorId, FinalDemandPrincipalId, GoodId, HouseholdNeedBasis,
    HouseholdPurchasePolicy, MerchantRole, PricePolicy, ReplenishmentPolicy, SellerOffer,
    ServiceConnection, ServiceInputPolicy, SiteId, StaffingPoolBinding, StaffingWorkSource, UnitId,
    MAX_HOUSEHOLD_NEEDS, MAX_MATERIAL_CIRCUIT_ROWS, MAX_REPLENISHMENT_POLICIES,
    MAX_SERVICE_CONNECTIONS,
};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Preferences {
    services: BTreeMap<(EconomicLocation, GoodId, UnitId), Option<SiteId>>,
    domestic: BTreeMap<(EconomicLocation, GoodId, UnitId, Option<SiteId>), Option<SiteId>>,
    /// The needs of stored goods waiting to be dealt their makers (schema 8).
    pub(super) needs: Vec<Need>,
}

pub(super) type Providers = BTreeMap<(GoodId, UnitId), ProviderLocations>;

pub(super) struct ProviderLocations {
    sites: BTreeMap<EconomicLocation, Vec<SiteId>>,
    foreign: Vec<EconomicLocation>,
    counties_by_employment: Vec<EconomicLocation>,
}

impl ProviderLocations {
    pub(super) fn new(
        mut sites: BTreeMap<EconomicLocation, Vec<SiteId>>,
        actors: &BTreeMap<SiteId, ActorContext>,
    ) -> Self {
        let mut foreign = Vec::new();
        let mut counties_by_employment = Vec::new();
        for (&location, ids) in &mut sites {
            ids.sort_unstable_by_key(|id| (std::cmp::Reverse(actors[id].employed), *id));
            match location {
                EconomicLocation::Foreign(_) => foreign.push(location),
                EconomicLocation::County(_) => counties_by_employment.push(location),
                EconomicLocation::Dependency(_) => {}
            }
        }
        counties_by_employment
            .sort_unstable_by_key(|loc| (std::cmp::Reverse(actors[&sites[loc][0]].employed), *loc));
        Self {
            sites,
            foreign,
            counties_by_employment,
        }
    }

    /// The sites at one location, the largest workplace first.
    pub(super) fn at(&self, location: EconomicLocation) -> &[SiteId] {
        self.sites.get(&location).map_or(&[], Vec::as_slice)
    }

    /// The foreign regions that have a provider, in location order.
    pub(super) fn regions(&self) -> &[EconomicLocation] {
        &self.foreign
    }

    /// Every location that has a provider, with its sites.
    pub(super) fn locations(&self) -> impl Iterator<Item = (EconomicLocation, &[SiteId])> {
        self.sites
            .iter()
            .map(|(location, sites)| (*location, sites.as_slice()))
    }

    // Workplaces rotate the same finite counterpart roster independently.
    pub(super) fn secondary_candidates(
        &self,
        location: EconomicLocation,
        buyer: SiteId,
    ) -> Result<impl Iterator<Item = EconomicLocation> + '_> {
        let county_buyer = matches!(location, EconomicLocation::County(_));
        let order = if county_buyer {
            &self.foreign
        } else {
            &self.counties_by_employment
        };
        let rotation = if county_buyer && !order.is_empty() {
            let bytes = buyer.as_bytes();
            usize::try_from(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
                .map_err(|_| NationalOpeningError::Bounds)?
                % order.len()
        } else {
            0
        };
        let (before, after) = order.split_at(rotation);
        Ok(after.iter().chain(before).copied())
    }
}

pub(super) fn wire(builder: &mut Builder<'_>) -> Result<()> {
    builder.luxury_scales = templates::luxury_scales(builder)?;
    open_prices(builder)?;
    let (retailers, retail_hours) = local_retailers(builder)?;
    let providers: Providers = provider_sites(builder)?
        .into_iter()
        .map(|(good, sites)| (good, ProviderLocations::new(sites, &builder.actors)))
        .collect();
    let mut network = Network::of(builder)?;
    let mut preferences = Preferences::default();
    let dealt = dealing::deal_services(builder, &providers, &mut network)?;
    let shops = dealing::deal_shops(builder)?;
    // The workplaces' service rows are settled before the households' (`producers` writes them later): a seller's
    // room for households is its reach less what its workplaces ask of it.
    let exported = dealing::exports(builder, &providers, &mut network, &mut preferences)?;
    let sellers = custom::Sellers {
        providers: &providers,
        dealt: &dealt,
        exported: &exported,
        retail_hours: &retail_hours,
    };
    // The workplaces' asks and the sellers' reach at the country's recipes come before any price or offer: the pace
    // reads them, and the offers are posted at the pace.
    let mut counted = custom::count(builder, &sellers, &mut network, &mut preferences)?;
    pace::wire(builder, counted.as_mut())?;
    // Asked again now that each crew has its pace: a trade priced at the country's recipe earns only what it serves.
    refuse_under_cost(builder)?;
    post_offers(builder)?;
    let shared = custom::deal(builder, &sellers, &mut network, counted)?;
    let retail = households(
        builder,
        &retailers,
        &providers,
        &mut network,
        &mut preferences,
        &Dealings {
            services: &dealt,
            shops: &shops,
            shared: shared.rows(),
        },
    )?;
    producers(
        builder,
        &providers,
        &mut network,
        &mut preferences,
        (&dealt, &exported),
    )?;
    super::equipment::wire(builder, &providers, &mut network, &mut preferences)?;
    dealing::deal_goods(builder, &providers, &mut network, &mut preferences)?;
    shop_offers(builder, &retail)?;
    open_at_restocking_target(builder)?;
    shared.write_tables(builder)?;
    let policies = &mut builder.opening.policies;
    policies
        .offers
        .sort_unstable_by_key(|r| (r.site_id, r.good_id, r.unit_id));
    policies
        .replenishment
        .sort_unstable_by_key(|r| (r.buyer_site_id, r.supplier_site_id, r.good_id, r.unit_id));
    policies
        .household_purchases
        .sort_unstable_by_key(|r| (r.principal_id, r.good_id, r.unit_id, r.retailer_site_id));
    policies
        .service_inputs
        .sort_unstable_by_key(|r| (r.buyer_site_id, r.good_id, r.unit_id, r.provider_site_id));
    policies.service_connections.sort_unstable();
    check_service_bounds(
        policies.service_inputs.len(),
        policies.service_connections.len(),
    )?;
    check_shop_bounds(policies.offers.len(), policies.replenishment.len())
}

/// The sites with people at work that make each product, by location.
#[allow(
    clippy::type_complexity,
    reason = "the map is the shape `ProviderLocations::new` takes"
)]
fn provider_sites(
    builder: &Builder<'_>,
) -> Result<BTreeMap<(GoodId, UnitId), BTreeMap<EconomicLocation, Vec<SiteId>>>> {
    let mut sites_by_good = BTreeMap::<_, BTreeMap<_, Vec<_>>>::new();
    for actor in builder.actors.values() {
        if actor.process_id.is_none() || actor.employed == 0 {
            continue;
        }
        let recipe = builder
            .policy
            .recipes
            .get(&actor.function)
            .ok_or(NationalOpeningError::Policy)?;
        let good = builder.commodity(&recipe.output)?;
        sites_by_good
            .entry((good.good_id, good.unit_id))
            .or_default()
            .entry(actor.location)
            .or_default()
            .push(actor.site_id);
    }
    Ok(sites_by_good)
}

/// Every workplace with a process posts its offer, at its own price, and values its stock of its own product.
fn post_offers(builder: &mut Builder<'_>) -> Result<()> {
    let actors: Vec<_> = builder.actors.values().cloned().collect();
    for actor in actors {
        if actor.process_id.is_none() {
            continue;
        }
        let recipe = builder
            .policy
            .recipes
            .get(&actor.function)
            .ok_or(NationalOpeningError::Policy)?;
        let good = builder.commodity(&recipe.output)?.clone();
        let price = site_price(builder, &actor)?;
        value_output_stock(builder, &actor, &good, price.opening)?;
        builder.set_offer(SellerOffer {
            site_id: actor.site_id,
            good_id: good.good_id,
            unit_id: good.unit_id,
            unit_price: price.opening,
            pricing: match good.kind {
                CommodityKind::Storable { .. } => PricePolicy::Responsive {
                    minimum: price.minimum,
                    maximum: price.maximum,
                    step: price.step,
                    target_stock: super::stock_for(
                        super::quantity(actor.planned_batches, pace::site_units(builder, &actor)?)?,
                        builder.policy.finished_stock_bps(actor.function),
                    )?,
                },
                CommodityKind::PeriodService { .. } => PricePolicy::ServiceResponsive {
                    minimum: price.minimum,
                    maximum: price.maximum,
                    step: price.step,
                },
            },
        });
    }
    Ok(())
}

// Only missing retailer locations need these indices. Actor locations/employment
// and staffing row positions do not change while retail roles are installed.
struct RetailFallbackIndices {
    sites: BTreeMap<EconomicLocation, SiteId>,
    staffing: BTreeMap<SiteId, usize>,
}
impl RetailFallbackIndices {
    fn new(actors: &BTreeMap<SiteId, ActorContext>, rows: &[ResidentStaffingPoolSeed]) -> Self {
        let mut sites = BTreeMap::new();
        for actor in actors.values().filter(|actor| actor.employed > 0) {
            let chosen = sites.entry(actor.location).or_insert(actor.site_id);
            if (actor.employed, std::cmp::Reverse(actor.site_id))
                > (actors[chosen].employed, std::cmp::Reverse(*chosen))
            {
                *chosen = actor.site_id;
            }
        }
        let mut staffing = BTreeMap::new();
        for (index, row) in rows.iter().enumerate() {
            // Preserve iter_mut().find's first matching row, including malformed duplicates.
            staffing.entry(row.pool.site_id()).or_insert(index);
        }
        Self { sites, staffing }
    }
}

/// The retailer of each place with no shop, and the hours each fallback retailer reserves for its retailing.
type Retailers = (BTreeMap<EconomicLocation, SiteId>, BTreeMap<SiteId, u64>);

fn local_retailers(builder: &mut Builder<'_>) -> Result<Retailers> {
    let mut selected = BTreeMap::new();
    for actor in builder
        .actors
        .values()
        .filter(|a| a.employed > 0 && a.function == EconomicFunction::DistributionTransport)
    {
        let entry = selected.entry(actor.location).or_insert(actor.site_id);
        if (actor.employed, std::cmp::Reverse(actor.site_id))
            > (builder.actors[entry].employed, std::cmp::Reverse(*entry))
        {
            *entry = actor.site_id;
        }
    }
    // Missing commercial distribution becomes a role at an existing accounted
    // workplace, with its existing people, shared attendance and actual cash.
    let mut residents = BTreeMap::<EconomicLocation, Vec<usize>>::new();
    for (index, row) in builder.opening.households.iter().enumerate() {
        residents.entry(row.location).or_default().push(index);
    }
    let missing: Vec<_> = residents
        .into_iter()
        .filter(|(location, _)| !selected.contains_key(location))
        .collect();
    if missing.is_empty() {
        return Ok((selected, BTreeMap::new()));
    }
    let mut reserved = BTreeMap::new();
    let fallback = RetailFallbackIndices::new(&builder.actors, &builder.opening.staffing);
    for (location, accounts) in missing {
        let site = fallback
            .sites
            .get(&location)
            .copied()
            .ok_or(NationalOpeningError::MissingObservation)?;
        let mut identity = b"NationalMerchantHandlingV1\0".to_vec();
        identity.extend_from_slice(&site.as_bytes());
        let merchant = MerchantSeed {
            role: MerchantRole::Retail,
            capacity_id: CorridorId::from_bytes(content_digest::sha256_of(&identity)),
            labor_unit_id: builder.labor_unit,
            handling: actors::handling_requirements(builder)?,
        };
        let retail_hours = retail_hours(builder, &accounts)?;
        reserve_retail_labor(builder, site, retail_hours)?;
        reserved.insert(site, retail_hours);
        builder.site_mut(site)?.merchant = Some(merchant);
        let index = *fallback
            .staffing
            .get(&site)
            .ok_or(NationalOpeningError::Identity)?;
        let staffing = builder
            .opening
            .staffing
            .get_mut(index)
            .ok_or(NationalOpeningError::Identity)?;
        let pool = &staffing.pool;
        let mut sources = pool.work_sources().to_vec();
        sources.push(StaffingWorkSource::MerchantHandling(site));
        staffing.pool = StaffingPoolBinding::try_new(
            pool.pool_id(),
            pool.site_id(),
            pool.unit_id(),
            pool.labor_force(),
            pool.policy(),
            sources,
        )
        .map_err(|_| NationalOpeningError::Policy)?;
        selected.insert(location, site);
    }
    Ok((selected, reserved))
}

fn reserve_retail_labor(builder: &mut Builder<'_>, site: SiteId, retail_hours: u64) -> Result<()> {
    let (function, location) = builder
        .actors
        .get(&site)
        .map(|actor| (actor.function, actor.location))
        .ok_or(NationalOpeningError::Identity)?;
    let hours = technique::hours(builder, function, location)?;
    let actor = builder
        .actors
        .get_mut(&site)
        .ok_or(NationalOpeningError::Identity)?;
    if let Some(process) = actor.process_id {
        let recipe = builder
            .policy
            .recipes
            .get(&actor.function)
            .ok_or(NationalOpeningError::Policy)?;
        let available = super::quantity(actor.employed, builder.policy.work_hours_per_person)?;
        actor.planned_batches = available.saturating_sub(retail_hours) / hours;
        let output_buffer = if matches!(
            builder
                .policy
                .commodities
                .get(&recipe.output)
                .ok_or(NationalOpeningError::Policy)?
                .kind,
            CommodityKind::Storable { .. }
        ) {
            super::stock_for(
                super::quantity(actor.planned_batches, recipe.output_units_per_batch)?,
                builder.policy.finished_stock_bps(actor.function),
            )?
        } else {
            0
        };
        let row = builder.opening.sites[*builder
            .sites
            .get(&site)
            .ok_or(NationalOpeningError::Identity)?]
        .processes
        .iter_mut()
        .find(|p| p.process_id == process)
        .ok_or(NationalOpeningError::Identity)?;
        row.planned_batches = actor.planned_batches;
        row.output_buffer = output_buffer;
    }
    Ok(())
}

/// The hours a fallback retailer reserves: for each shop good its units of needs and of wants, handled
/// in hours rounded up to a whole block. `accounts` are the customers' rows of the opening's
/// households; a want is counted as the engine counts it for each account (its scale, a collective
/// residence's household-based rows left out), a need on the customers' persons and households.
fn retail_hours(builder: &Builder<'_>, accounts: &[usize]) -> Result<u64> {
    let policy = builder.policy;
    let mut units = BTreeMap::<String, u64>::new();
    let mut add = |key: &String, quantity: u64| -> Result<()> {
        if !matches!(builder.commodity(key)?.kind, CommodityKind::Storable { .. }) {
            return Ok(());
        }
        let total = units.entry(key.clone()).or_default();
        *total = total
            .checked_add(quantity)
            .ok_or(NationalOpeningError::Arithmetic)?;
        Ok(())
    };
    for need in &policy.household_needs {
        for &index in accounts {
            let row = &builder.opening.households[index];
            let (basis, per) = super::technique::need_row(builder, row.location, row.kind, need)?;
            let count = match basis {
                HouseholdNeedBasis::Persons => row.persons,
                HouseholdNeedBasis::Households => row.households,
            };
            add(&need.key, super::quantity(count, per)?)?;
        }
    }
    for want in &policy.household_wants {
        for &index in accounts {
            let row = &builder.opening.households[index];
            if row.kind == HouseholdKind::CollectiveResidence
                && want.basis == HouseholdNeedBasis::Households
            {
                continue;
            }
            let count = match want.basis {
                HouseholdNeedBasis::Persons => row.persons,
                HouseholdNeedBasis::Households => row.households,
            };
            let scale = builder.luxury_scales.get(&row.principal_id).copied();
            let per = super::technique::basket_units(
                builder,
                row.location,
                row.kind,
                &want.key,
                want.units_per_basis,
            )?;
            add(
                &want.key,
                templates::want_quantity(want, per, count, scale)?,
            )?;
        }
    }
    units.into_iter().try_fold(0_u64, |hours, (key, total)| {
        let block = handling(policy, &key)?;
        let needed = u128::from(total) * u128::from(block.hours);
        let rounded = u64::try_from(needed.div_ceil(u128::from(block.units)))
            .map_err(|_| NationalOpeningError::Arithmetic)?;
        hours
            .checked_add(rounded)
            .ok_or(NationalOpeningError::Arithmetic)
    })
}

/// What an account buys of one good in a period: its need and its wants.
pub(super) struct Purchase {
    pub(super) key: String,
    pub(super) need: u64,
    pub(super) want: u64,
}

/// An account's purchases, needs first in their order and then the goods only wanted; a want of
/// the households of a collective residence is left out, as a need of theirs is.
pub(super) fn purchases(
    builder: &Builder<'_>,
    household: &EconomicHouseholdSeed,
) -> Result<Vec<Purchase>> {
    let scale = builder.luxury_scales.get(&household.principal_id).copied();
    let collective = household.kind == HouseholdKind::CollectiveResidence;
    let count = |basis| match basis {
        HouseholdNeedBasis::Persons => household.persons,
        HouseholdNeedBasis::Households => household.households,
    };
    let mut rows: Vec<Purchase> = Vec::new();
    let mut add = |key: &str, need: u64, want: u64| -> Result<()> {
        if let Some(row) = rows.iter_mut().find(|row| row.key == key) {
            row.need = row
                .need
                .checked_add(need)
                .ok_or(NationalOpeningError::Arithmetic)?;
            row.want = row
                .want
                .checked_add(want)
                .ok_or(NationalOpeningError::Arithmetic)?;
        } else {
            rows.push(Purchase {
                key: key.to_owned(),
                need,
                want,
            });
        }
        Ok(())
    };
    for need in &builder.policy.household_needs {
        let (basis, per) =
            super::technique::need_row(builder, household.location, household.kind, need)?;
        if collective && basis == HouseholdNeedBasis::Households {
            continue;
        }
        add(&need.key, super::quantity(count(basis), per)?, 0)?;
    }
    for want in &builder.policy.household_wants {
        if collective && want.basis == HouseholdNeedBasis::Households {
            continue;
        }
        let per = super::technique::basket_units(
            builder,
            household.location,
            household.kind,
            &want.key,
            want.units_per_basis,
        )?;
        add(
            &want.key,
            0,
            templates::want_quantity(want, per, count(want.basis), scale)?,
        )?;
    }
    Ok(rows)
}

/// The purchase rows of the opening, needs and wants together, stay within the engine's bound. The
/// want rows are bounded where they are written (`templates::household_wants`).
fn check_bounds(purchase_rows: usize) -> Result<()> {
    if purchase_rows > MAX_HOUSEHOLD_NEEDS {
        return Err(NationalOpeningError::Bounds);
    }
    Ok(())
}

/// The service tables of the opening, the dealing abroad included, stay within the engine's bounds: past
/// them the compiler refuses, typed, before the engine would.
fn check_service_bounds(service_inputs: usize, service_connections: usize) -> Result<()> {
    if service_inputs > MAX_MATERIAL_CIRCUIT_ROWS || service_connections > MAX_SERVICE_CONNECTIONS {
        return Err(NationalOpeningError::Bounds);
    }
    Ok(())
}

/// The shop offers and the restocking rows, which the dealing of shops makes grow, stay within the
/// engine's bounds: past them the compiler refuses, typed, before the engine would.
fn check_shop_bounds(offers: usize, replenishment: usize) -> Result<()> {
    if offers > MAX_MATERIAL_CIRCUIT_ROWS || replenishment > MAX_REPLENISHMENT_POLICIES {
        return Err(NationalOpeningError::Bounds);
    }
    Ok(())
}

/// What the dealing has settled before the households' rows are written.
struct Dealings<'a> {
    services: &'a Dealt,
    shops: &'a BTreeMap<FinalDemandPrincipalId, SiteId>,
    /// The rows of the accounts that hold several sellers of a product (empty without shared custom).
    shared: &'a SharedDealt,
}

/// The sellers an account holds of one product: the rows shared custom dealt it, else the one seller today's
/// chain gives it (a shop for a stored good, a provider for a service), with the whole weight.
fn account_sellers(
    builder: &Builder<'_>,
    (providers, network, preferences): (&Providers, &mut Network<'_>, &mut Preferences),
    dealings: &Dealings<'_>,
    (household, good, retailer): (&EconomicHouseholdSeed, &GameCommodity, SiteId),
) -> Result<Vec<(SiteId, u64)>> {
    if let Some(rows) = dealings
        .shared
        .get(&(good.good_id, good.unit_id, household.principal_id))
    {
        return Ok(rows.clone());
    }
    let seller = match good.kind {
        CommodityKind::Storable { .. } => retailer,
        CommodityKind::PeriodService { .. } => {
            let found = if dealing::applies(builder.policy, household.location) {
                let account = AccountId::Household(household.principal_id);
                dealings
                    .services
                    .get(&(good.good_id, good.unit_id, account))
                    .copied()
            } else {
                service_provider(
                    providers,
                    network,
                    preferences,
                    household.location,
                    good.good_id,
                    good.unit_id,
                )?
            };
            found.ok_or(NationalOpeningError::MissingObservation)?
        }
    };
    Ok(vec![(seller, custom::WHOLE)])
}

/// One purchase row for each seller an account holds of a product, each with the product's whole figures, and for
/// a service the connection of each. A want is used where it is bought: it has no pantry, so no stock to hold.
fn push_rows(
    builder: &mut Builder<'_>,
    household: &EconomicHouseholdSeed,
    good: &GameCommodity,
    row: &Purchase,
    sellers: &[(SiteId, u64)],
) -> Result<()> {
    let maximum_purchase = super::quantity(
        row.need
            .checked_add(row.want)
            .ok_or(NationalOpeningError::Arithmetic)?,
        builder.policy.retailer_buffer_periods,
    )?;
    for &(seller, _) in sellers {
        builder
            .opening
            .policies
            .household_purchases
            .push(HouseholdPurchasePolicy {
                principal_id: household.principal_id,
                retailer_site_id: seller,
                good_id: good.good_id,
                unit_id: good.unit_id,
                target_closing_stock: if good.cargo.is_some() { row.need } else { 0 },
                maximum_purchase,
                enabled: true,
            });
        if let CommodityKind::PeriodService { .. } = good.kind {
            builder
                .opening
                .policies
                .service_connections
                .push(ServiceConnection {
                    provider_site_id: seller,
                    buyer: AccountId::Household(household.principal_id),
                    good_id: good.good_id,
                    unit_id: good.unit_id,
                });
        }
    }
    Ok(())
}

fn households(
    builder: &mut Builder<'_>,
    retailers: &BTreeMap<EconomicLocation, SiteId>,
    providers: &Providers,
    network: &mut Network<'_>,
    preferences: &mut Preferences,
    dealings: &Dealings<'_>,
) -> Result<BTreeMap<(SiteId, String), u64>> {
    let households = builder.opening.households.clone();
    let domain_retailers = representative_retailers(builder)?;
    let mut retail_requirements = BTreeMap::<(SiteId, String), u64>::new();
    for household in households {
        let domain = builder.domain(
            AccountId::Household(household.principal_id),
            household.location,
        )?;
        let retailer = *dealings
            .shops
            .get(&household.principal_id)
            .or_else(|| domain_retailers.get(&domain))
            .or_else(|| retailers.get(&household.location))
            .ok_or(NationalOpeningError::Identity)?;
        for row in purchases(builder, &household)? {
            let good = builder.commodity(&row.key)?.clone();
            let required = row
                .need
                .checked_add(row.want)
                .ok_or(NationalOpeningError::Arithmetic)?;
            let sellers = account_sellers(
                builder,
                (providers, &mut *network, &mut *preferences),
                dealings,
                (&household, &good, retailer),
            )?;
            push_rows(builder, &household, &good, &row, &sellers)?;
            if matches!(good.kind, CommodityKind::PeriodService { .. }) {
                continue;
            }
            // A shop is sized on the units each account would buy of it: the account's units by its weights.
            for ((seller, _), part) in sellers.iter().zip(custom::parts(required, &sellers)?) {
                let total = retail_requirements
                    .entry((*seller, row.key.clone()))
                    .or_default();
                *total = total
                    .checked_add(part)
                    .ok_or(NationalOpeningError::Arithmetic)?;
            }
        }
    }
    check_bounds(builder.opening.policies.household_purchases.len())?;
    restock(
        builder,
        providers,
        network,
        preferences,
        retail_requirements,
    )
}

/// What each shop is asked for of each good in period 1: its place's row of the table of day-one demand, by its part of
/// what the place's shops may sell. Without a table, or for a good the table lacks, all it may sell.
fn shops_on_day_one(
    builder: &Builder<'_>,
    requirements: &BTreeMap<(SiteId, String), u64>,
) -> Result<BTreeMap<(SiteId, String), u64>> {
    let Some(demand) = Demand::read(builder)? else {
        return Ok(requirements.clone());
    };
    let place = |shop: &SiteId| {
        builder
            .actors
            .get(shop)
            .map(|actor| actor.location)
            .ok_or(NationalOpeningError::Identity)
    };
    let mut totals = BTreeMap::<(EconomicLocation, &str), u128>::new();
    for ((shop, key), required) in requirements {
        *totals.entry((place(shop)?, key.as_str())).or_default() += u128::from(*required);
    }
    let mut asked = BTreeMap::new();
    for ((shop, key), required) in requirements {
        let units = if DEMAND_PRODUCTS.contains(&key.as_str()) {
            let at = place(shop)?;
            let part = u128::from(demand.at(at, key)) * u128::from(*required);
            let total = totals[&(at, key.as_str())];
            u64::try_from(part.checked_div(total).unwrap_or(0))
                .map_err(|_| NationalOpeningError::Arithmetic)?
        } else {
            *required
        };
        asked.insert((*shop, key.clone()), units);
    }
    Ok(asked)
}

/// The shops' restocking, from the location totals: each (shop, good) is sourced once. Before schema 8 the
/// shop's offer is set here; under schema 8 it waits for its rows and is handed back (`shop_offers`).
fn restock(
    builder: &mut Builder<'_>,
    providers: &Providers,
    network: &mut Network<'_>,
    preferences: &mut Preferences,
    requirements: BTreeMap<(SiteId, String), u64>,
) -> Result<BTreeMap<(SiteId, String), u64>> {
    let schema_8 = builder.policy.trades == TradeSet::Twelve;
    let day_one = shops_on_day_one(builder, &requirements)?;
    for ((retailer, key), required) in &requirements {
        let on_day_one = *day_one
            .get(&(*retailer, key.clone()))
            .ok_or(NationalOpeningError::Identity)?;
        let (retailer, key, required) = (*retailer, key.as_str(), *required);
        if !schema_8 {
            retail_stock(builder, retailer, key, required, None)?;
        }
        procure(
            builder,
            providers,
            network,
            preferences,
            ProcurementNeed {
                buyer: retailer,
                key,
                required,
                on_day_one,
                target_bps: builder.policy.shop_target_bps(),
            },
        )?;
    }
    Ok(if schema_8 {
        requirements
    } else {
        BTreeMap::new()
    })
}

/// A shop's offer, stock and working cash of one good. `paid` is what the shop pays a unit under schema 8
/// (D6): the scenario's price moved to it, and its stock and cash valued at it; `None` before, the scenario's
/// price at the shop's scale.
fn retail_stock(
    builder: &mut Builder<'_>,
    retailer: SiteId,
    key: &str,
    required: u64,
    paid: Option<Currency>,
) -> Result<()> {
    let good = builder.commodity(key)?.clone();
    let actor = builder.actors[&retailer].clone();
    let national = good.price.as_ref().ok_or(NationalOpeningError::Policy)?;
    let price = match paid {
        Some(paid) => moved(national, paid)?,
        None => national
            .scaled(actor.price_scale_bps)
            .map_err(|_| NationalOpeningError::Arithmetic)?,
    };
    let handling_charge = handling_charge(
        pace::shop_handling(builder, actor.location, key)?,
        actor.wage,
    )?;
    let unit_price = super::sum_amount(price.opening, handling_charge)?;
    let minimum = super::sum_amount(price.minimum, handling_charge)?;
    let maximum = super::sum_amount(price.maximum, handling_charge)?;
    let stock = super::quantity(required, builder.policy.retailer_buffer_periods)?;
    let offer = SellerOffer {
        site_id: retailer,
        good_id: good.good_id,
        unit_id: good.unit_id,
        unit_price,
        pricing: PricePolicy::Responsive {
            minimum,
            maximum,
            step: price.step,
            target_stock: stock,
        },
    };
    builder.set_offer(offer);
    let opening_stock = OpeningCommodityStock {
        amount: CommodityAmount {
            good_id: good.good_id,
            unit_id: good.unit_id,
            quantity: stock,
        },
        total_cost: super::amount(stock, price.opening)?,
    };
    let working_cash = super::amount(
        builder.policy.working_capital_periods,
        super::amount(required, price.opening)?,
    )?;
    let site = builder.site_mut(retailer)?;
    if let Some(existing) = site
        .opening_stock
        .iter_mut()
        .find(|s| s.amount.good_id == good.good_id && s.amount.unit_id == good.unit_id)
    {
        existing.amount.quantity = existing
            .amount
            .quantity
            .checked_add(opening_stock.amount.quantity)
            .ok_or(NationalOpeningError::Arithmetic)?;
        existing.total_cost = super::sum_amount(existing.total_cost, opening_stock.total_cost)?;
    } else {
        site.opening_stock.push(opening_stock);
    }
    site.opening_cash = super::sum_amount(site.opening_cash, working_cash)?;

    Ok(())
}

/// The units a site needs of the input `key` for its planned batches, at its force.
pub(super) fn required_input(
    builder: &Builder<'_>,
    actor: &ActorContext,
    key: &str,
) -> Result<u64> {
    let recipe = builder
        .policy
        .recipes
        .get(&actor.function)
        .ok_or(NationalOpeningError::Policy)?;
    let coefficient = *recipe.inputs.get(key).ok_or(NationalOpeningError::Policy)?;
    let batches = super::quantity(actor.force, builder.policy.work_hours_per_person)?
        / technique::hours(builder, actor.function, actor.location)?;
    super::quantity(batches, coefficient)
}

fn producers(
    builder: &mut Builder<'_>,
    providers: &Providers,
    network: &mut Network<'_>,
    preferences: &mut Preferences,
    (dealt, exported): (&Dealt, &Exports),
) -> Result<()> {
    let actors: Vec<_> = builder.actors.values().cloned().collect();
    for actor in actors {
        if actor.process_id.is_none() {
            continue;
        }
        let recipe = builder
            .policy
            .recipes
            .get(&actor.function)
            .ok_or(NationalOpeningError::Policy)?
            .clone();
        for key in recipe.inputs.keys() {
            let good = builder.commodity(key)?.clone();
            if good.price.is_none() {
                continue;
            } // finite deposit is not bought or reproduced
            let required = required_input(builder, &actor, key)?;
            if required == 0 {
                continue;
            }
            match good.kind {
                CommodityKind::Storable { .. } => procure(
                    builder,
                    providers,
                    network,
                    preferences,
                    ProcurementNeed {
                        buyer: actor.site_id,
                        key,
                        required,
                        on_day_one: super::quantity(actor.planned_batches, recipe.inputs[key])?,
                        target_bps: builder.policy.supplies_target_bps(actor.function, key),
                    },
                )?,
                CommodityKind::PeriodService { .. } => {
                    let home = service_home(
                        builder,
                        (providers, network, preferences),
                        dealt,
                        &actor,
                        &good,
                    )?;
                    let rows = dealing::service_rows(
                        builder, providers, exported, &actor, key, home, required,
                    )?;
                    for &(provider, cap) in &rows {
                        if provider == actor.site_id {
                            return Err(NationalOpeningError::Policy);
                        }
                        push_service_input(builder, &actor, &good, provider, cap)?;
                    }
                    service_cash(builder, &actor, key, &rows)?;
                }
            }
        }
    }
    Ok(())
}

/// The provider a buying workplace is dealt of a service at its own side of the border.
pub(super) fn service_home(
    builder: &Builder<'_>,
    (providers, network, preferences): (&Providers, &mut Network<'_>, &mut Preferences),
    dealt: &Dealt,
    actor: &ActorContext,
    good: &GameCommodity,
) -> Result<Option<SiteId>> {
    if dealing::applies(builder.policy, actor.location) {
        Ok(dealt
            .get(&(good.good_id, good.unit_id, AccountId::Site(actor.site_id)))
            .copied())
    } else {
        service_provider(
            providers,
            network,
            preferences,
            actor.location,
            good.good_id,
            good.unit_id,
        )
    }
}

/// Schema 8: the part of a workplace's opening cash that is one of its service inputs counts the input at its
/// providers' own opening prices, by the shares of its rows, in place of the national one: the same units, at
/// planned batches, times the periods of working capital. It can go up or down. A goods input stays at the
/// national price. Run once the providers' offers are set and the service rows written.
fn service_cash(
    builder: &mut Builder<'_>,
    actor: &ActorContext,
    key: &str,
    rows: &[(SiteId, u64)],
) -> Result<()> {
    if builder.policy.trades != TradeSet::Twelve || rows.is_empty() {
        return Ok(());
    }
    let coefficient = *builder
        .policy
        .recipes
        .get(&actor.function)
        .and_then(|recipe| recipe.inputs.get(key))
        .ok_or(NationalOpeningError::Policy)?;
    let good = builder.commodity(key)?;
    let national = good
        .price
        .as_ref()
        .ok_or(NationalOpeningError::Policy)?
        .scaled(actor.price_scale_bps)
        .map_err(|_| NationalOpeningError::Arithmetic)?
        .opening;
    let mut priced = Vec::with_capacity(rows.len());
    for &(provider, cap) in rows {
        let price = builder
            .posted_price(provider, good.good_id, good.unit_id)
            .ok_or(NationalOpeningError::Policy)?;
        priced.push((cap, price));
    }
    let units = super::quantity(actor.planned_batches, coefficient)?;
    let own = super::amount(units, average_price(&priced, national)?)?.micro_units();
    let nationally = super::amount(units, national)?.micro_units();
    let change = own
        .checked_sub(nationally)
        .and_then(|gap| gap.checked_mul(i128::from(builder.policy.working_capital_periods)))
        .ok_or(NationalOpeningError::Arithmetic)?;
    let site = builder.site_mut(actor.site_id)?;
    site.opening_cash = super::sum_amount(site.opening_cash, Currency::from_micro_units(change))?;
    Ok(())
}

/// One row of a service input and its connection: `cap` units of the service a period from `provider`.
fn push_service_input(
    builder: &mut Builder<'_>,
    actor: &ActorContext,
    good: &GameCommodity,
    provider: SiteId,
    cap: u64,
) -> Result<()> {
    let cash_floor = payroll(builder, actor.site_id)?;
    let policies = &mut builder.opening.policies;
    policies.service_inputs.push(ServiceInputPolicy {
        buyer_site_id: actor.site_id,
        provider_site_id: provider,
        good_id: good.good_id,
        unit_id: good.unit_id,
        quantity_per_period: cap,
        maximum_purchase: cap,
        cash_floor,
    });
    policies.service_connections.push(ServiceConnection {
        provider_site_id: provider,
        buyer: AccountId::Site(actor.site_id),
        good_id: good.good_id,
        unit_id: good.unit_id,
    });
    Ok(())
}

pub(super) fn service_provider(
    providers: &Providers,
    network: &mut Network<'_>,
    preferences: &mut Preferences,
    buyer: EconomicLocation,
    good: GoodId,
    unit: UnitId,
) -> Result<Option<SiteId>> {
    let cache_key = (buyer, good, unit);
    if let Some(cached) = preferences.services.get(&cache_key) {
        return Ok(*cached);
    }
    let Some(locations) = providers.get(&(good, unit)) else {
        return Ok(None);
    };
    let locations = &locations.sites;
    let candidates = locations
        .keys()
        .copied()
        .filter(|&location| match (buyer, location) {
            (EconomicLocation::County(a), EconomicLocation::County(b)) => {
                a.geoid().as_bytes()[..2] == b.geoid().as_bytes()[..2]
            }
            _ => buyer == location,
        });
    let selected = network
        .nearest(buyer, CargoClass::General, candidates)?
        .and_then(|location| {
            locations
                .get(&location)
                .and_then(|ids| ids.first())
                .copied()
        });
    preferences.services.insert(cache_key, selected);
    Ok(selected)
}

#[derive(Clone, Copy)]
pub(super) struct ProcurementNeed<'a> {
    pub(super) buyer: SiteId,
    pub(super) key: &'a str,
    pub(super) required: u64,
    /// What it asks for in period 1, of `required`.
    pub(super) on_day_one: u64,
    /// What the buyer holds and has on its way, in basis points of a period's use.
    pub(super) target_bps: u64,
}

pub(super) fn primary_supplier(
    locations: &ProviderLocations,
    network: &mut Network<'_>,
    preferences: &mut Preferences,
    location: EconomicLocation,
    buyer: SiteId,
    good: &GameCommodity,
) -> Result<Option<SiteId>> {
    let cargo = good.cargo.ok_or(NationalOpeningError::Policy)?;
    let locations = &locations.sites;
    let excluded = locations
        .get(&location)
        .filter(|ids| ids.contains(&buyer))
        .map(|_| buyer);
    let cache_key = (location, good.good_id, good.unit_id, excluded);
    let primary = if let Some(cached) = preferences.domestic.get(&cache_key) {
        *cached
    } else {
        let primary_location = network.nearest(
            location,
            cargo,
            locations
                .iter()
                .filter(|(candidate, ids)| {
                    ids.iter().any(|&site| Some(site) != excluded)
                        && if matches!(location, EconomicLocation::County(_)) {
                            matches!(candidate, EconomicLocation::County(_))
                        } else {
                            **candidate == location
                        }
                })
                .map(|(candidate, _)| *candidate),
        )?;
        let selected = primary_location.and_then(|loc| {
            locations[&loc]
                .iter()
                .copied()
                .find(|&site| Some(site) != excluded)
        });
        preferences.domestic.insert(cache_key, selected);
        selected
    };

    Ok(primary)
}

pub(super) fn secondary_supplier(
    builder: &Builder<'_>,
    locations: &ProviderLocations,
    network: &mut Network<'_>,
    buyer: SiteId,
    cargo: CargoClass,
) -> Result<Option<SiteId>> {
    let location = builder
        .actors
        .get(&buyer)
        .ok_or(NationalOpeningError::Identity)?
        .location;
    let mut secondary = None;
    for candidate in locations.secondary_candidates(location, buyer)? {
        if network.path(candidate, location, cargo)?.is_some() {
            secondary = locations.sites[&candidate]
                .iter()
                .copied()
                .find(|&site| site != buyer);
            if secondary.is_some() {
                break;
            }
        }
    }

    Ok(secondary)
}

/// The retail handling of a shop good: schema 7's one figure for every good, in blocks of one unit, or
/// schema 8's row of the good.
pub(super) fn handling(policy: &NationalGamePolicy, key: &str) -> Result<GameHandling> {
    if let Some(hours) = policy.handling_hours_per_unit {
        return Ok(GameHandling { hours, units: 1 });
    }
    policy
        .commodities
        .get(key)
        .and_then(|good| good.handling)
        .ok_or(NationalOpeningError::Policy)
}

/// The retail charge of a unit, in micros: `ceil(hours x wage / units)`, the engine's cost of a unit.
pub(super) fn handling_charge(handling: GameHandling, wage: Currency) -> Result<Currency> {
    let hours = i128::from(handling.hours)
        .checked_mul(wage.micro_units())
        .ok_or(NationalOpeningError::Arithmetic)?;
    let units = i128::from(handling.units);
    if units == 0 {
        return Err(NationalOpeningError::Policy);
    }
    let whole = hours.div_euclid(units);
    let charge = if hours.rem_euclid(units) == 0 {
        whole
    } else {
        whole + 1
    };
    Ok(Currency::from_micro_units(charge))
}

/// The share of `key` a buyer at `location` takes abroad: a domestic buyer's import share, a foreign or
/// dependency buyer's export share of its region (from the United States). `key` is a priced storable good or a
/// crossing service (K1, `policy.crossing_services`). Schema 7: the single cap, for a storable good only.
///
/// # Errors
/// `Policy` for a key in no table (a service that does not cross; under schema 7, any service).
pub(super) fn foreign_share_bps(
    policy: &NationalGamePolicy,
    location: EconomicLocation,
    key: &str,
) -> Result<u16> {
    match &policy.markets.procurement {
        GameProcurement::Single(bps) => policy
            .commodities
            .get(key)
            .and_then(|good| good.cargo)
            .map(|_| *bps)
            .ok_or(NationalOpeningError::Policy),
        GameProcurement::ByProduct { import_bps, .. } => {
            let export = match location {
                EconomicLocation::County(_) => None,
                EconomicLocation::Foreign(counterpart) => Some(
                    &policy
                        .counterparts
                        .get(&counterpart)
                        .ok_or(NationalOpeningError::Policy)?
                        .export_bps,
                ),
                EconomicLocation::Dependency(_) => Some(&policy.dependency.export_bps),
            };
            let table = match export {
                None => Some(import_bps),
                Some(rows) => rows.as_ref(),
            };
            table
                .and_then(|rows| rows.get(key))
                .copied()
                .ok_or(NationalOpeningError::Policy)
        }
    }
}

pub(super) fn procure(
    builder: &mut Builder<'_>,
    providers: &Providers,
    network: &mut Network<'_>,
    preferences: &mut Preferences,
    need: ProcurementNeed<'_>,
) -> Result<()> {
    let ProcurementNeed {
        buyer,
        key,
        required,
        on_day_one,
        target_bps,
    } = need;
    let actor = builder
        .actors
        .get(&buyer)
        .ok_or(NationalOpeningError::Identity)?;
    let location = actor.location;
    if builder.policy.trades == TradeSet::Twelve {
        preferences.needs.push(Need {
            buyer,
            key: key.to_owned(),
            required,
            on_day_one,
            target_bps,
        });
        return Ok(());
    }
    let good = builder.commodity(key)?.clone();
    let cargo = good.cargo.ok_or(NationalOpeningError::Policy)?;
    let Some(locations) = providers.get(&(good.good_id, good.unit_id)) else {
        return Ok(());
    };
    let primary = primary_supplier(locations, network, preferences, location, buyer, &good)?;
    let secondary = secondary_supplier(builder, locations, network, buyer, cargo)?;
    let foreign_cap = if secondary.is_some() {
        u64::try_from(
            u128::from(required) * u128::from(foreign_share_bps(builder.policy, location, key)?)
                / 10_000,
        )
        .map_err(|_| NationalOpeningError::Arithmetic)?
    } else {
        0
    };
    let domestic_cap = required
        .checked_sub(foreign_cap)
        .ok_or(NationalOpeningError::Arithmetic)?;
    let target = super::stock_for(required, target_bps)?;
    let floor = payroll(builder, buyer)?;
    for (supplier, cap) in [(primary, domestic_cap), (secondary, foreign_cap)] {
        if let Some(supplier) = supplier.filter(|_| cap > 0) {
            builder.add_procurement(ReplenishmentPolicy {
                buyer_site_id: buyer,
                supplier_site_id: supplier,
                good_id: good.good_id,
                unit_id: good.unit_id,
                target_stock: target,
                maximum_purchase: cap,
                cash_floor: floor,
            })?;
        }
    }
    Ok(())
}
/// A workplace's opening price (O5, schema 8, and P3 of the pace): the national price plus its labor part at its own
/// wage and its own hours, over the units its own batch makes, `floor((p x n x 10_000 + (w_site x L_s - w_nation x
/// L) x (10_000 + margin_bps)) / (10_000 x n_s))`, `L` and `n` the country's recipe and `(n_s, L_s)` the site's
/// units and hours a batch (the argument `site`; `L_s` is above `L` only under the periphery technique, PER-378);
/// with `n_s == n` and `L_s == L` that is `p + floor((w_site - w_nation) x L x (10_000 + margin_bps) / (10_000 x
/// n))`. The floor is toward negative infinity (`div_euclid`) where the site's labor costs less than the nation's.
///
/// # Errors
/// `Price(trade)` for a result not above 0; `Policy` for a recipe with no margin or no output;
/// `Arithmetic` on overflow.
pub(super) fn own_price(
    trade: EconomicFunction,
    national: Currency,
    site_wage: Currency,
    national_wage: Currency,
    recipe: &GameRecipe,
    (site_units, site_hours): (u64, u64),
) -> Result<Currency> {
    let margin = recipe.margin_bps.ok_or(NationalOpeningError::Policy)?;
    let (country, own) = (
        i128::from(recipe.output_units_per_batch),
        i128::from(site_units),
    );
    if country == 0 || own == 0 {
        return Err(NationalOpeningError::Policy);
    }
    let labor = site_wage
        .micro_units()
        .checked_mul(i128::from(site_hours))
        .zip(
            national_wage
                .micro_units()
                .checked_mul(i128::from(recipe.labor_hours_per_batch)),
        )
        .and_then(|(own, nation)| own.checked_sub(nation))
        .and_then(|part| part.checked_mul(10_000 + i128::from(margin)))
        .ok_or(NationalOpeningError::Arithmetic)?;
    let national_batch = national
        .micro_units()
        .checked_mul(country)
        .and_then(|batch| batch.checked_mul(10_000))
        .ok_or(NationalOpeningError::Arithmetic)?;
    let price = national_batch
        .checked_add(labor)
        .ok_or(NationalOpeningError::Arithmetic)?
        .div_euclid(10_000 * own);
    if price <= 0 {
        return Err(NationalOpeningError::Price(trade));
    }
    Ok(Currency::from_micro_units(price))
}

/// A price moved to a new opening by the ratio of the new opening to the old: the minimum, the maximum and the
/// step each rounded down, and at least one micro.
fn moved(price: &GamePrice, opening: Currency) -> Result<GamePrice> {
    let (from, to) = (price.opening.micro_units(), opening.micro_units());
    if from <= 0 || to <= 0 {
        return Err(NationalOpeningError::Arithmetic);
    }
    let by = |figure: Currency| -> Result<Currency> {
        let scaled = figure
            .micro_units()
            .checked_mul(to)
            .ok_or(NationalOpeningError::Arithmetic)?;
        Ok(Currency::from_micro_units((scaled / from).max(1)))
    };
    Ok(GamePrice {
        opening,
        minimum: by(price.minimum)?,
        maximum: by(price.maximum)?,
        step: by(price.step)?,
    })
}

/// The opening's national wage of a trade: `floor(sum of employed x hours x the site's wage / sum of employed x
/// hours)` over its domestic sites. Every hour at work counts at its site's wage, the hours of working owners
/// and unpaid family too (every domestic site has its wage, an owner-run one as well), because every hour at
/// work makes product. It is the figure the builder solves with: the census's payroll and unpaid work over its
/// persons at work (`payroll_micros_per_period` and `unpaid_work_micros_per_period`).
///
/// # Errors
/// `Policy` for a trade with no one at work at home; `Arithmetic` on overflow.
pub(super) fn opening_national_wage(
    builder: &Builder<'_>,
    trade: EconomicFunction,
) -> Result<Currency> {
    let mut payroll = 0_i128;
    let mut hours = 0_i128;
    for actor in builder
        .actors
        .values()
        .filter(|a| a.function == trade && matches!(a.location, EconomicLocation::County(_)))
    {
        let site_hours = super::quantity(actor.employed, builder.policy.work_hours_per_person)?;
        payroll = payroll
            .checked_add(super::amount(site_hours, actor.wage)?.micro_units())
            .ok_or(NationalOpeningError::Arithmetic)?;
        hours += i128::from(site_hours);
    }
    if hours == 0 {
        return Err(NationalOpeningError::Policy);
    }
    Ok(Currency::from_micro_units(payroll.div_euclid(hours)))
}

/// What a trade's batch costs at the nation's wage and the national prices: labor, inputs and the wear of its
/// machines (O5's refusal compares the price of a batch with it).
fn batch_cost(
    builder: &Builder<'_>,
    function: EconomicFunction,
    recipe: &GameRecipe,
) -> Result<i128> {
    let wage = builder
        .national_wages
        .get(&function)
        .ok_or(NationalOpeningError::Policy)?;
    let mut cost = super::amount(recipe.labor_hours_per_batch, *wage)?.micro_units();
    for (key, coefficient) in &recipe.inputs {
        if let Some(price) = &builder.commodity(key)?.price {
            cost = cost
                .checked_add(super::amount(*coefficient, price.opening)?.micro_units())
                .ok_or(NationalOpeningError::Arithmetic)?;
        }
    }
    cost.checked_add(super::equipment::wear_per_batch(builder, function)?.micro_units())
        .ok_or(NationalOpeningError::Arithmetic)
}

/// The units a trade's crews at home are sure to sell of every batch its price is worked over: the recipe's own `n`,
/// or where the opening paces a crew and its price does not follow (utility, business services and leisure), the
/// fewest any of them serves.
///
/// # Errors
/// `Policy` for a trade with no recipe.
fn units_served(
    builder: &Builder<'_>,
    function: EconomicFunction,
    recipe: &GameRecipe,
) -> Result<u64> {
    let mut fewest = recipe.output_units_per_batch;
    for actor in builder.actors.values().filter(|actor| {
        actor.function == function && matches!(actor.location, EconomicLocation::County(_))
    }) {
        let served = pace::site_units(builder, actor)?;
        if served < pace::price_units(builder, actor)? {
            fewest = fewest.min(served);
        }
    }
    Ok(fewest)
}

/// O5's refusal: every private trade with a recipe prices a batch at or above its cost at the nation's wage,
/// `national price x n >= L x national wage + sum(inputs x national prices) + wear per batch`, `n` the units its
/// crews serve at the opening (`units_served`). Public provision is left out (its fee is not its cost) and
/// distribution has no recipe. It is asked twice: at the recipes before any price is read, and at the paces.
///
/// # Errors
/// `UnderCost(trade)` for the first trade under its cost.
pub(super) fn refuse_under_cost(builder: &Builder<'_>) -> Result<()> {
    for (function, recipe) in &builder.policy.recipes {
        if recipe.margin_bps.is_none() {
            continue;
        }
        let price = builder
            .commodity(&recipe.output)?
            .price
            .as_ref()
            .ok_or(NationalOpeningError::Policy)?
            .opening;
        let units = units_served(builder, *function, recipe)?;
        let revenue = super::amount(units, price)?.micro_units();
        if revenue < batch_cost(builder, *function, recipe)? {
            return Err(NationalOpeningError::UnderCost(*function));
        }
    }
    Ok(())
}

/// Under schema 8, the national wage of each private trade and O5's refusal, before any price is read.
fn open_prices(builder: &mut Builder<'_>) -> Result<()> {
    if builder.policy.trades != TradeSet::Twelve {
        return Ok(());
    }
    let trades: Vec<_> = builder
        .policy
        .recipes
        .iter()
        .filter(|(_, recipe)| recipe.margin_bps.is_some())
        .map(|(function, _)| *function)
        .collect();
    for function in trades {
        let wage = opening_national_wage(builder, function)?;
        builder.national_wages.insert(function, wage);
    }
    refuse_under_cost(builder)
}

/// The price a workplace posts for what it makes: under schema 8 a private trade's own price (O5) with its
/// minimum, maximum and step moved by the same ratio; public provision's fee and every price before schema 8 are
/// the scenario's at the site's scale.
pub(super) fn site_price(builder: &Builder<'_>, actor: &ActorContext) -> Result<GamePrice> {
    let recipe = builder
        .policy
        .recipes
        .get(&actor.function)
        .ok_or(NationalOpeningError::Policy)?;
    let national = builder
        .commodity(&recipe.output)?
        .price
        .as_ref()
        .ok_or(NationalOpeningError::Policy)?;
    if recipe.margin_bps.is_none() {
        return national
            .scaled(actor.price_scale_bps)
            .map_err(|_| NationalOpeningError::Arithmetic);
    }
    let wage = builder
        .national_wages
        .get(&actor.function)
        .ok_or(NationalOpeningError::Policy)?;
    moved(
        national,
        own_price(
            actor.function,
            national.opening,
            actor.wage,
            *wage,
            recipe,
            (
                pace::price_units(builder, actor)?,
                technique::hours(builder, actor.function, actor.location)?,
            ),
        )?,
    )
}

/// A private trade's stock of its own product is worth its own price (schema 8); the compiler first valued it
/// at the national price, before the national wage was known.
fn value_output_stock(
    builder: &mut Builder<'_>,
    actor: &ActorContext,
    good: &GameCommodity,
    opening: Currency,
) -> Result<()> {
    let recipe = builder
        .policy
        .recipes
        .get(&actor.function)
        .ok_or(NationalOpeningError::Policy)?;
    if recipe.margin_bps.is_none() {
        return Ok(());
    }
    let site = builder.site_mut(actor.site_id)?;
    if let Some(stock) = site
        .opening_stock
        .iter_mut()
        .find(|s| s.amount.good_id == good.good_id && s.amount.unit_id == good.unit_id)
    {
        stock.total_cost = super::amount(stock.amount.quantity, opening)?;
    }
    Ok(())
}

/// The average of what a shop pays: `ceil(sum(cap x price) / sum(cap))` over its rows, `(cap, price)`; the
/// national price for no row.
pub(super) fn average_price(rows: &[(u64, Currency)], national: Currency) -> Result<Currency> {
    let mut caps = 0_i128;
    let mut paid = 0_i128;
    for (cap, price) in rows {
        caps += i128::from(*cap);
        paid = paid
            .checked_add(
                price
                    .micro_units()
                    .checked_mul(i128::from(*cap))
                    .ok_or(NationalOpeningError::Arithmetic)?,
            )
            .ok_or(NationalOpeningError::Arithmetic)?;
    }
    if caps == 0 {
        return Ok(national);
    }
    Ok(Currency::from_micro_units(
        paid.checked_add(caps - 1)
            .ok_or(NationalOpeningError::Arithmetic)?
            / caps,
    ))
}

/// What a shop pays a unit of a good (D6): over its restocking rows of the good, home and abroad, the sum of
/// each row's cap times its supplier's own opening price, over the sum of the caps, rounded up. Where the good
/// has no maker anywhere (`procure` finds no provider of it and writes no row), the good's national price. A
/// shop in a dependency pays its own place's makers: its rows to makers elsewhere are ways out for a shortage
/// (ADR395), and it opens without one. The rows and the offers are read as `Builder::settle_rows` leaves them.
///
/// # Errors
/// `Policy` for a shop that holds no restocking row of a good of which a maker exists, or whose supplier
/// posts no offer of it; `Arithmetic` on overflow.
pub(super) fn paid_price(builder: &Builder<'_>, shop: SiteId, key: &str) -> Result<Currency> {
    let good = builder.commodity(key)?;
    let national = good
        .price
        .as_ref()
        .ok_or(NationalOpeningError::Policy)?
        .opening;
    let place = |site| builder.actors.get(&site).map(|actor| actor.location);
    let home = place(shop).filter(|at| matches!(at, EconomicLocation::Dependency(_)));
    let rows = &builder.opening.policies.replenishment;
    let start = rows.partition_point(|row| row.buyer_site_id < shop);
    let mut paid = Vec::new();
    for row in rows[start..]
        .iter()
        .take_while(|row| row.buyer_site_id == shop)
        .filter(|row| {
            row.good_id == good.good_id
                && row.unit_id == good.unit_id
                && row.maximum_purchase > 0
                && (home.is_none() || place(row.supplier_site_id) == home)
        })
    {
        let offer = builder
            .offer(row.supplier_site_id, row.good_id, row.unit_id)
            .ok_or(NationalOpeningError::Policy)?;
        paid.push((row.maximum_purchase, offer.unit_price));
    }
    if paid.is_empty() && has_maker(builder, key) {
        return Err(NationalOpeningError::Policy);
    }
    average_price(&paid, national)
}

/// Whether a workplace with people at work makes the good.
fn has_maker(builder: &Builder<'_>, key: &str) -> bool {
    builder.actors.values().any(|actor| {
        actor.process_id.is_some()
            && actor.employed > 0
            && builder
                .policy
                .recipes
                .get(&actor.function)
                .is_some_and(|recipe| recipe.output == key)
    })
}

/// Schema 8: a workplace opens at its restocking target. A workplace's restocking need is sized on its whole
/// force while its plan and its opening stock are sized on the people at work, so each would open under its own
/// target and order its use and the gap in period 1. Each restocking row of a storable good that a site with a
/// process opens with a stock of, and does not itself make, takes the site's opening stock of the good as its
/// target; `maximum_purchase` and `cash_floor` stay. The buyer's first order is then what it used.
///
/// Left as they are: a row of a good the buyer itself makes (the engine keeps one stock of a good at a site and
/// restocks after the site has made and shipped, so such a target would have it buy to replace its own sales),
/// and a row whose buyer opens with none of the good (a site with nobody at work has rows sized on its force
/// and no stock). The part of a target that stood for the inputs of installing machines (`equipment.rs`, merged
/// into the same rows by `add_procurement`, with no opening stock of its own) goes with the old target: those
/// inputs are bought as they are used. Schema 7 keeps every byte. It runs after `shop_offers`, because the
/// rows and every site's stock are complete only there.
///
/// The adjusted economy keeps every row as it was written (ADR377). There the engine sizes a row to the labour
/// its plan asks (`inputs_follow_labour`), by the need over the sum of the rows' maximum purchases, so the
/// target already comes to the buffer in periods of the people at work, which is the opening stock. A target
/// cut here to the people at work would be cut to them twice.
fn open_at_restocking_target(builder: &mut Builder<'_>) -> Result<()> {
    if builder.policy.trades != TradeSet::Twelve || builder.policy.economy_adjustment {
        return Ok(());
    }
    let opening = &mut builder.opening;
    for row in &mut opening.policies.replenishment {
        let key = (row.good_id, row.unit_id);
        let Some(actor) = builder.actors.get(&row.buyer_site_id) else {
            continue;
        };
        if actor.process_id.is_none() {
            continue;
        }
        let recipe = builder
            .policy
            .recipes
            .get(&actor.function)
            .ok_or(NationalOpeningError::Policy)?;
        let output = builder
            .policy
            .commodities
            .get(&recipe.output)
            .ok_or(NationalOpeningError::Policy)?;
        if (output.good_id, output.unit_id) == key {
            continue;
        }
        let index = *builder
            .sites
            .get(&row.buyer_site_id)
            .ok_or(NationalOpeningError::Identity)?;
        let site = opening
            .sites
            .get(index)
            .ok_or(NationalOpeningError::Identity)?;
        let stock = site
            .opening_stock
            .iter()
            .filter(|s| (s.amount.good_id, s.amount.unit_id) == key)
            .try_fold(0_u64, |sum, s| sum.checked_add(s.amount.quantity))
            .ok_or(NationalOpeningError::Arithmetic)?;
        if stock > 0 {
            row.target_stock = stock;
        }
    }
    Ok(())
}

/// Schema 8: the shops' offers, stock and working cash, once every maker's offer is final and every restocking
/// row is written. Each shop posts a good at what it pays plus its charge (D6).
fn shop_offers(
    builder: &mut Builder<'_>,
    requirements: &BTreeMap<(SiteId, String), u64>,
) -> Result<()> {
    if requirements.is_empty() {
        return Ok(());
    }
    builder.settle_rows();
    let mut priced = Vec::with_capacity(requirements.len());
    for ((shop, key), required) in requirements {
        priced.push((
            *shop,
            key.as_str(),
            *required,
            paid_price(builder, *shop, key)?,
        ));
    }
    for (shop, key, required, paid) in priced {
        retail_stock(builder, shop, key, required, Some(paid))?;
    }
    Ok(())
}

pub(super) fn payroll(builder: &Builder<'_>, site: SiteId) -> Result<Currency> {
    let actor = builder
        .actors
        .get(&site)
        .ok_or(NationalOpeningError::Identity)?;
    super::amount(
        super::quantity(actor.employee_persons, builder.policy.work_hours_per_person)?,
        actor.wage,
    )
}

fn representative_retailers(builder: &Builder<'_>) -> Result<BTreeMap<FinancialDomainId, SiteId>> {
    let mut domain_retailers = BTreeMap::new();
    for actor in builder
        .actors
        .values()
        .filter(|a| a.employed > 0 && a.function == EconomicFunction::DistributionTransport)
    {
        let domain = builder.domain(AccountId::Site(actor.site_id), actor.location)?;
        let selected = domain_retailers.entry(domain).or_insert(actor.site_id);
        if (actor.employed, std::cmp::Reverse(actor.site_id))
            > (
                builder.actors[selected].employed,
                std::cmp::Reverse(*selected),
            )
        {
            *selected = actor.site_id;
        }
    }
    Ok(domain_retailers)
}

#[cfg(test)]
mod retailer_index_controls {
    use super::*;
    use babylon_graph::stable_element::StableElementKey;
    use babylon_kernel::geography::CountyGeoid;
    use babylon_material_circuit::{StaffingPolicy, StaffingPoolId};

    fn actor(id: u8, county: &str, employed: u64) -> ActorContext {
        ActorContext {
            site_id: SiteId::from_bytes([id; 32]),
            function: EconomicFunction::CapitalGoods,
            source_ownership: None,
            location: EconomicLocation::domestic_county(
                CountyGeoid::try_from(county).expect("the fixture value fits the target range"),
            )
            .expect("the fixture geoid names a domestic county"),
            employed,
            employee_persons: employed,
            force: employed,
            wage: Currency::from_micro_units(1),
            price_scale_bps: 10_000,
            planned_batches: 1,
            process_id: None,
        }
    }
    fn staffing(site: SiteId, id: u8) -> ResidentStaffingPoolSeed {
        ResidentStaffingPoolSeed {
            workplace: StableElementKey::Node {
                scenario: "index-control".into(),
                local_name: "workplace".into(),
            },
            pool: StaffingPoolBinding::try_new(
                StaffingPoolId::from_bytes([id; 32]),
                site,
                UnitId::from_bytes([3; 32]),
                2,
                StaffingPolicy::one_period(1).expect("the one-period fixture advances"),
                vec![StaffingWorkSource::MerchantHandling(site)],
            )
            .expect("the authored fixture satisfies the constructor invariants"),
            previous_unretained_hours: 0,
            members: vec![],
        }
    }
    #[test]
    fn secondary_candidates_preserve_buyer_rotation_and_county_ties() {
        use babylon_kernel::economic_location::{ForeignCounterpart, UsDependency};

        let first = actor(1, "26001", 30);
        let second = actor(2, "26003", 30);
        let third = actor(3, "26163", 40);
        let counties = [first.location, second.location, third.location];
        let canada = EconomicLocation::Foreign(ForeignCounterpart::Canada);
        let mexico = EconomicLocation::Foreign(ForeignCounterpart::Mexico);
        let japan = EconomicLocation::Foreign(ForeignCounterpart::Japan);
        let dependency = EconomicLocation::Dependency(UsDependency::Guam);
        let foreign_rows = [canada, mexico, japan, dependency]
            .into_iter()
            .zip([4, 5, 6, 7])
            .map(|(location, id)| ActorContext {
                location,
                ..actor(id, "26163", 10)
            });
        let actors: BTreeMap<_, _> = [first, second, third]
            .into_iter()
            .chain(foreign_rows)
            .map(|row| (row.site_id, row))
            .collect();
        let sites = actors
            .values()
            .map(|row| (row.location, vec![row.site_id]))
            .collect();
        let providers = ProviderLocations::new(sites, &actors);
        let order = |location, offset| {
            let mut bytes = [0; 32];
            bytes[3] = offset;
            providers
                .secondary_candidates(location, SiteId::from_bytes(bytes))
                .expect("the fixture rotation fits the host index")
                .collect::<Vec<_>>()
        };
        assert_eq!(order(counties[0], 1), [mexico, japan, canada]);
        assert_eq!(order(counties[0], 2), [japan, canada, mexico]);
        assert_eq!(order(counties[0], 4), [mexico, japan, canada]);
        assert_eq!(order(japan, 2), [counties[2], counties[0], counties[1]]);
        assert_eq!(
            order(dependency, 1),
            [counties[2], counties[0], counties[1]]
        );
    }

    #[test]
    fn fallback_indices_match_original_location_selection_and_first_pool() {
        let rows = [
            actor(9, "26163", 10),
            actor(2, "26163", 10),
            actor(1, "26163", 0),
            actor(4, "26001", 3),
            actor(5, "26001", 7),
            actor(6, "26003", 0),
        ];
        let actors: BTreeMap<_, _> = rows.into_iter().map(|row| (row.site_id, row)).collect();
        let site = SiteId::from_bytes([2; 32]);
        let pools = vec![
            staffing(site, 7),
            staffing(site, 8),
            staffing(SiteId::from_bytes([5; 32]), 9),
        ];
        let indices = RetailFallbackIndices::new(&actors, &pools);
        for county in ["26163", "26001", "26003"] {
            let location = actor(99, county, 0).location;
            let original = actors
                .values()
                .filter(|row| row.location == location && row.employed > 0)
                .max_by_key(|row| (row.employed, std::cmp::Reverse(row.site_id)))
                .map(|row| row.site_id);
            assert_eq!(indices.sites.get(&location).copied(), original);
        }
        assert_eq!(indices.sites[&actor(99, "26163", 0).location], site);
        for row in &pools {
            let original = pools
                .iter()
                .position(|pool| pool.pool.site_id() == row.pool.site_id())
                .expect("the fixture sequence holds the addressed position");
            assert_eq!(indices.staffing[&row.pool.site_id()], original);
        }
        let empty = RetailFallbackIndices::new(&BTreeMap::new(), &[]);
        assert!(empty.sites.is_empty() && empty.staffing.is_empty());
    }

    #[test]
    fn a_handling_block_sets_the_retail_charge() {
        let charge = |hours, units, wage: i128| {
            handling_charge(
                GameHandling { hours, units },
                Currency::from_micro_units(wage),
            )
            .map(Currency::micro_units)
        };
        // Three hours for forty units at $30: 90,000,000 / 40 = 2,250,000 micros.
        assert_eq!(charge(3, 40, 30_000_000), Ok(2_250_000));
        // Rounded up to a whole micro; a block of one unit is the hours times the wage.
        assert_eq!(charge(1, 3, 10), Ok(4));
        assert_eq!(charge(2, 1, 30_000_000), Ok(60_000_000));
        // A paced block: $20 an hour on (500, 5,425) is ceil(10,000,000,000 / 5,425); on (500, 5,200) it is
        // today's charge on (5, 52).
        assert_eq!(charge(500, 5425, 20_000_000), Ok(1_843_318));
        assert_eq!(charge(500, 5200, 20_000_000), Ok(1_923_077));
        assert_eq!(charge(5, 52, 20_000_000), Ok(1_923_077));
    }

    #[test]
    fn too_many_purchase_rows_are_refused() {
        assert_eq!(check_bounds(MAX_HOUSEHOLD_NEEDS), Ok(()));
        assert_eq!(
            check_bounds(MAX_HOUSEHOLD_NEEDS + 1),
            Err(NationalOpeningError::Bounds)
        );
        assert_eq!(
            check_service_bounds(MAX_MATERIAL_CIRCUIT_ROWS, MAX_SERVICE_CONNECTIONS),
            Ok(())
        );
        assert_eq!(
            check_service_bounds(MAX_MATERIAL_CIRCUIT_ROWS + 1, 0),
            Err(NationalOpeningError::Bounds)
        );
        assert_eq!(
            check_service_bounds(0, MAX_SERVICE_CONNECTIONS + 1),
            Err(NationalOpeningError::Bounds)
        );
        assert_eq!(
            check_shop_bounds(MAX_MATERIAL_CIRCUIT_ROWS, MAX_REPLENISHMENT_POLICIES),
            Ok(())
        );
        assert_eq!(
            check_shop_bounds(MAX_MATERIAL_CIRCUIT_ROWS + 1, 0),
            Err(NationalOpeningError::Bounds)
        );
        assert_eq!(
            check_shop_bounds(0, MAX_REPLENISHMENT_POLICIES + 1),
            Err(NationalOpeningError::Bounds)
        );
    }

    #[test]
    fn a_fallback_shop_reserves_hours_for_scaled_luxuries() {
        use crate::economic_catalog::HouseholdTemplateId;
        use crate::national_economy::GameWant;
        use babylon_material_circuit::{FinalDemandPrincipalId, WantTier};
        let mut policy = NationalGamePolicy::parse(include_str!(
            "../../../../../../content/scenarios/national-rebuilt/defines.toml"
        ))
        .expect("the fixture admits");
        policy.household_needs.clear();
        policy.handling_hours_per_unit = Some(1);
        policy.household_wants = vec![GameWant {
            key: "consumer_goods".to_owned(),
            tier: WantTier::Luxury,
            basis: HouseholdNeedBasis::Persons,
            units_per_basis: 2,
        }];
        let transport =
            crate::national_transport::national_transport_reference().expect("transport");
        let mut builder = Builder::new(&policy, None, transport, None).expect("builder");
        let location = EconomicLocation::domestic_county(
            babylon_kernel::geography::CountyGeoid::try_from("26163").expect("county"),
        )
        .expect("a domestic location");
        let mut seats = Vec::new();
        for (index, persons) in [(1_u8, 8_u64), (2, 10)] {
            let principal = FinalDemandPrincipalId::from_bytes([index; 32]);
            seats.push(principal);
            builder.opening.households.push(EconomicHouseholdSeed {
                kind: HouseholdKind::Ordinary,
                principal_id: principal,
                subject: actors::subject(location, &format!("test-{index}")),
                location,
                persons,
                households: persons,
                template: HouseholdTemplateId(1),
                opening_stock: Vec::new(),
                opening_cash: Currency::from_micro_units(0),
            });
        }
        assert_eq!(retail_hours(&builder, &[0, 1]), Ok(2 * 8 + 2 * 10));
        builder.luxury_scales.insert(seats[1], 12_500);
        // Ten persons at 2 a person, at 12,500: floor(20 x 5 / 4) = 25.
        assert_eq!(retail_hours(&builder, &[0, 1]), Ok(2 * 8 + 25));
    }
}

#[cfg(test)]
mod foreign_share_controls {
    use super::*;
    use babylon_kernel::economic_location::ForeignCounterpart;
    use babylon_kernel::geography::CountyGeoid;

    const FIXTURE: &str =
        include_str!("../../../../../../content/scenarios/national-rebuilt/defines.toml");
    const SHIPPED: &str = include_str!("../../../../../../content/scenarios/national/defines.toml");

    fn wayne() -> EconomicLocation {
        EconomicLocation::domestic_county(
            CountyGeoid::try_from("26163").expect("the fixture value fits the target range"),
        )
        .expect("a domestic county")
    }

    /// The rebuilt scenario with its crossing service taken out: the line, and its share in every
    /// table of shares.
    fn uncrossed_text() -> String {
        let crossing = "crossing_services = [\"business_services\"]\n";
        assert_eq!(FIXTURE.matches(crossing).count(), 1, "the crossing line");
        FIXTURE
            .replacen(crossing, "", 1)
            .lines()
            .map(|line| {
                if line.starts_with("import_bps = {") || line.starts_with("export_bps = {") {
                    let at = line.find("business_services = ").expect("its share");
                    let end = at + line[at..].find(", ").expect("a next share") + 2;
                    let mut changed = line.to_owned();
                    changed.replace_range(at..end, "");
                    changed
                } else {
                    line.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn a_crossing_service_has_a_share() {
        let canada = EconomicLocation::Foreign(ForeignCounterpart::Canada);
        let policy = NationalGamePolicy::parse(FIXTURE).expect("the text admits");
        assert_eq!(
            foreign_share_bps(&policy, wayne(), "business_services"),
            Ok(357)
        );
        assert_eq!(
            foreign_share_bps(&policy, canada, "business_services"),
            Ok(1_492)
        );
        assert_eq!(foreign_share_bps(&policy, wayne(), "food"), Ok(1_193));
        let fixture = NationalGamePolicy::parse(&uncrossed_text()).expect("the text admits");
        assert_eq!(
            foreign_share_bps(&fixture, wayne(), "business_services"),
            Err(NationalOpeningError::Policy)
        );
        let shipped = NationalGamePolicy::parse(SHIPPED).expect("the shipped text admits");
        assert_eq!(
            foreign_share_bps(&shipped, wayne(), "business_services"),
            Err(NationalOpeningError::Policy)
        );
        assert_eq!(foreign_share_bps(&shipped, wayne(), "food"), Ok(2_500));
        assert_eq!(foreign_share_bps(&shipped, canada, "food"), Ok(2_500));
    }
}

#[cfg(test)]
mod own_price_controls {
    use super::*;

    fn micros(value: i128) -> Currency {
        Currency::from_micro_units(value)
    }

    /// 16 hours for 100 units at a margin of 1,400 basis points.
    fn recipe() -> GameRecipe {
        GameRecipe {
            output: "food".to_owned(),
            output_units_per_batch: 100,
            labor_hours_per_batch: 16,
            inputs: BTreeMap::new(),
            margin_bps: Some(1_400),
        }
    }

    #[test]
    fn own_price_follows_the_wage() {
        // $5.00 + floor($10.00 x 16 x 11,400 / 1,000,000) = $6.824.
        assert_eq!(
            own_price(
                EconomicFunction::Food,
                micros(5_000_000),
                micros(40_000_000),
                micros(30_000_000),
                &recipe(),
                (100, 16)
            ),
            Ok(micros(6_824_000))
        );
        // The nation's own wage keeps the national price; a lower wage lowers it, rounded down.
        assert_eq!(
            own_price(
                EconomicFunction::Food,
                micros(5_000_000),
                micros(30_000_000),
                micros(30_000_000),
                &recipe(),
                (100, 16)
            ),
            Ok(micros(5_000_000))
        );
        assert_eq!(
            own_price(
                EconomicFunction::Food,
                micros(5_000_000),
                micros(29_990_000),
                micros(30_000_000),
                &recipe(),
                (100, 16)
            ),
            Ok(micros(5_000_000 - 1_824))
        );
        // A gap of one micro is a fraction of a micro, rounded toward negative infinity.
        assert_eq!(
            own_price(
                EconomicFunction::Food,
                micros(5_000_000),
                micros(29_999_999),
                micros(30_000_000),
                &recipe(),
                (100, 16)
            ),
            Ok(micros(4_999_999))
        );
    }

    #[test]
    fn a_periphery_site_prices_its_own_hours() {
        // Twice the hours at a third of the wage: $5.00 + floor(($10.00 x 32 - $30.00 x 16) x 11,400 /
        // 1,000,000) = $5.00 - $1.824.
        assert_eq!(
            own_price(
                EconomicFunction::Food,
                micros(5_000_000),
                micros(10_000_000),
                micros(30_000_000),
                &recipe(),
                (100, 32)
            ),
            Ok(micros(5_000_000 - 1_824_000))
        );
    }

    #[test]
    fn a_price_not_above_zero_is_refused() {
        // $5.00 - $7.296 is below zero.
        assert_eq!(
            own_price(
                EconomicFunction::Food,
                micros(5_000_000),
                micros(0),
                micros(40_000_000),
                &recipe(),
                (100, 16)
            ),
            Err(NationalOpeningError::Price(EconomicFunction::Food))
        );
        let public = GameRecipe {
            margin_bps: None,
            ..recipe()
        };
        assert_eq!(
            own_price(
                EconomicFunction::PublicProvisioning,
                micros(5_000_000),
                micros(40_000_000),
                micros(30_000_000),
                &public,
                (100, 16)
            ),
            Err(NationalOpeningError::Policy)
        );
    }

    #[test]
    fn a_paced_site_prices_a_unit_over_its_own_batch() {
        // $2.000000 for a batch of 1,000 units, 97 hours at a margin of 1,500; a wage $1.500000 above the trade's.
        let batch = GameRecipe {
            output: "housing".to_owned(),
            output_units_per_batch: 1000,
            labor_hours_per_batch: 97,
            inputs: BTreeMap::new(),
            margin_bps: Some(1_500),
        };
        let price = |site: i128, own: u64| {
            own_price(
                EconomicFunction::ConstructionHousing,
                micros(2_000_000),
                micros(site),
                micros(0),
                &batch,
                (own, 97),
            )
        };
        // floor(21,673,250,000,000 / 12,540,000) at 1,254 units a batch; today's figure at 1,000.
        assert_eq!(price(1_500_000, 1254), Ok(micros(1_728_329)));
        assert_eq!(price(1_500_000, 1000), Ok(micros(2_167_325)));
        // A wage $1.500000 below the trade's, at the country's units: today's figure.
        assert_eq!(price(-1_500_000, 1000), Ok(micros(1_832_675)));
        assert_eq!(price(1_500_000, 0), Err(NationalOpeningError::Policy));
    }

    #[test]
    fn a_shop_pays_the_average_of_its_rows() {
        let national = micros(9_999_999);
        // Caps 70 and 30 at $10.00 and $4.00.
        assert_eq!(
            average_price(
                &[(70, micros(10_000_000)), (30, micros(4_000_000))],
                national
            ),
            Ok(micros(8_200_000))
        );
        // Rounded up: ceil(31 / 3).
        assert_eq!(
            average_price(&[(2, micros(10)), (1, micros(11))], national),
            Ok(micros(11))
        );
        // No row, no cap: the national price.
        assert_eq!(average_price(&[], national), Ok(national));
    }

    #[test]
    fn a_price_moves_by_the_ratio_of_its_opening() {
        let price = GamePrice {
            opening: micros(1_000),
            minimum: micros(250),
            maximum: micros(4_000),
            step: micros(10),
        };
        assert_eq!(
            moved(&price, micros(1_500)),
            Ok(GamePrice {
                opening: micros(1_500),
                minimum: micros(375),
                maximum: micros(6_000),
                step: micros(15)
            })
        );
        // Each rounded down and at least one micro.
        assert_eq!(
            moved(&price, micros(3)),
            Ok(GamePrice {
                opening: micros(3),
                minimum: micros(1),
                maximum: micros(12),
                step: micros(1)
            })
        );
    }

    #[test]
    fn a_shop_with_no_row_of_a_good_that_is_made_is_refused() {
        use crate::national_transport;
        use babylon_kernel::geography::CountyGeoid;
        use babylon_material_circuit::ProcessId;
        let policy = NationalGamePolicy::parse(include_str!(
            "../../../../../../content/scenarios/national-rebuilt/defines.toml"
        ))
        .expect("the text admits");
        let transport = national_transport::national_transport_reference().expect("transport");
        let mut builder = Builder::new(&policy, None, transport, None).expect("builder");
        let location =
            EconomicLocation::domestic_county(CountyGeoid::try_from("26163").expect("county"))
                .expect("a domestic location");
        let actor = |id: u8, function, process_id| ActorContext {
            site_id: SiteId::from_bytes([id; 32]),
            function,
            source_ownership: None,
            location,
            employed: 10,
            employee_persons: 10,
            force: 10,
            wage: micros(30_000_000),
            price_scale_bps: 10_000,
            planned_batches: 1,
            process_id,
        };
        let shop = actor(1, EconomicFunction::DistributionTransport, None);
        let maker = actor(
            2,
            EconomicFunction::Food,
            Some(ProcessId::from_bytes([9; 32])),
        );
        let shop_id = shop.site_id;
        builder.actors.insert(shop.site_id, shop);
        builder.actors.insert(maker.site_id, maker);
        let requirements = BTreeMap::from([((shop_id, "food".to_owned()), 100_u64)]);
        assert_eq!(
            shop_offers(&mut builder, &requirements),
            Err(NationalOpeningError::Policy)
        );
        // With no maker of the good anywhere the shop pays the national price.
        builder.actors.retain(|id, _| *id == shop_id);
        let national = policy.commodities["food"]
            .price
            .as_ref()
            .expect("a price")
            .opening;
        assert_eq!(paid_price(&builder, shop_id, "food"), Ok(national));
    }
}
