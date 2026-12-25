//! Source-compatible directed paths, finite shared pools and coarse game journeys.
use super::{Builder, NationalOpeningError, Result};
use crate::economic_catalog::CatalogCapacity;
use crate::national_economy::{GameCargoWays, GameCommodity, GameGoodsWay, NationalGamePolicy};
use crate::national_transport::{CargoClass, NationalTransportReference};
use babylon_kernel::economic_identity::TradeSet;
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_tick::labour_access;

use babylon_kernel::content_digest;
use babylon_material_circuit::{
    AidTransport, CommodityKind, CorridorId, GoodId, InstalledEquipmentCohort, ProcessId,
    ReplenishmentPolicy, RollingProcessSupply, RouteId, RouteStage, RouteStageCapacity,
    SharedCapacitySupply, SiteId, SupplierRoute, SupplierTransport, UnitId,
};
use std::collections::{BTreeMap, BTreeSet};

/// How far a node is from the buyer: what a tonne costs to carry by the reference's own service figures, then
/// the number of links. The cost is 0 on every link where goods are not sent by cost, so that links alone count.
type Distance = (u64, u16);

struct PathTree {
    distance: Vec<Option<Distance>>,
    next_link: Vec<Option<usize>>,
}

/// Initialization-only nearest compatible paths. No route or source is invented.
pub(super) struct Network<'a> {
    source: &'a NationalTransportReference,
    endpoints: Vec<(usize, usize)>,
    node_count: usize,
    locations: BTreeMap<EconomicLocation, usize>,
    incoming: Vec<Vec<usize>>,
    /// What a tonne costs over each link (`cost_micros_per_tonne` of its service).
    costs: Vec<u64>,
    /// The other ways each class of cargo may go (`[freight.cargo]`).
    ways: BTreeMap<CargoClass, GameCargoWays>,
    trees: BTreeMap<(EconomicLocation, CargoClass), PathTree>,
}
impl<'a> Network<'a> {
    /// The network of a scenario. Where goods go by cost (`[freight] way`) they take the way that costs least a
    /// tonne, so that a ship is taken before a plane; else the way of the fewest links, of any kind.
    pub(super) fn of(builder: &Builder<'a>) -> Result<Self> {
        Self::new(
            builder.transport,
            builder.policy.freight.way == GameGoodsWay::LeastCost,
            builder.policy.freight.cargo.clone(),
        )
    }
    fn new(
        source: &'a NationalTransportReference,
        by_cost: bool,
        ways: BTreeMap<CargoClass, GameCargoWays>,
    ) -> Result<Self> {
        let nodes: BTreeMap<_, _> = source
            .nodes()
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id(), i))
            .collect();
        let mut incoming = vec![vec![]; nodes.len()];
        let mut endpoints = Vec::with_capacity(source.links().len());
        let mut costs = Vec::with_capacity(source.links().len());
        for (i, link) in source.links().iter().enumerate() {
            let (from, to) = link.endpoints();
            let from = *nodes.get(from).ok_or(NationalOpeningError::Route)?;
            let to = *nodes.get(to).ok_or(NationalOpeningError::Route)?;
            endpoints.push((from, to));
            incoming[to].push(i);
            let service = source
                .services()
                .get(link.profile())
                .ok_or(NationalOpeningError::Route)?;
            costs.push(if by_cost {
                service.cost_micros_per_tonne
            } else {
                0
            });
        }
        let mut locations = BTreeMap::new();
        for node in source.nodes() {
            if matches!(
                node.kind(),
                crate::national_transport::TransportNodeKind::County
                    | crate::national_transport::TransportNodeKind::Foreign
                    | crate::national_transport::TransportNodeKind::Dependency
            ) {
                locations.insert(node.location(), nodes[node.id()]);
            }
        }
        Ok(Self {
            source,
            endpoints,
            node_count: nodes.len(),
            locations,
            incoming,
            costs,
            ways,
            trees: BTreeMap::new(),
        })
    }
    /// The ways into a buyer's place for a class of cargo: over the links that carry the class or one of its other
    /// ways and, where no place reaches the buyer by those, over the links of its last leg as well.
    fn ensure_tree(&mut self, buyer: EconomicLocation, cargo: CargoClass) -> Result<()> {
        if self.trees.contains_key(&(buyer, cargo)) {
            return Ok(());
        }
        let destination = *self
            .locations
            .get(&buyer)
            .ok_or(NationalOpeningError::Route)?;
        let mut classes = BTreeSet::from([cargo]);
        let mut last_leg = None;
        if let Some(ways) = self.ways.get(&cargo) {
            classes.extend(&ways.also_by);
            last_leg = ways.last_leg;
        }
        let mut tree = self.tree(destination, &classes)?;
        if let Some(last) = last_leg {
            let reached = |&place: &usize| place != destination && tree.distance[place].is_some();
            if !self.locations.values().any(reached) {
                classes.insert(last);
                tree = self.tree(destination, &classes)?;
            }
        }
        self.trees.insert((buyer, cargo), tree);
        Ok(())
    }
    /// The nearest way from every node to `destination` over the links that carry one of `classes`.
    fn tree(&self, destination: usize, classes: &BTreeSet<CargoClass>) -> Result<PathTree> {
        let mut tree = PathTree {
            distance: vec![None; self.node_count],
            next_link: vec![None; self.node_count],
        };
        tree.distance[destination] = Some((0, 0));
        // The nearest open node first, and of equals the one reached first: with no cost this is the order of
        // a queue, so a scenario that counts links alone keeps its paths.
        let mut open = BTreeSet::from([((0_u64, 0_u16), 0_usize, destination)]);
        let mut reached = 0;
        while let Some((distance, _, to)) = open.pop_first() {
            if tree.distance[to] != Some(distance) {
                continue;
            }
            for &edge in &self.incoming[to] {
                let carried = self.source.links()[edge].cargo();
                if !carried.iter().any(|class| classes.contains(class)) {
                    continue;
                }
                let from = self.endpoints[edge].0;
                let through = (
                    distance
                        .0
                        .checked_add(self.costs[edge])
                        .ok_or(NationalOpeningError::Bounds)?,
                    distance
                        .1
                        .checked_add(1)
                        .ok_or(NationalOpeningError::Bounds)?,
                );
                if tree.distance[from].is_some_and(|known| known <= through) {
                    continue;
                }
                tree.distance[from] = Some(through);
                tree.next_link[from] = Some(edge);
                reached += 1;
                open.insert((through, reached, from));
            }
        }
        Ok(tree)
    }
    pub(super) fn nearest(
        &mut self,
        buyer: EconomicLocation,
        cargo: CargoClass,
        candidates: impl Iterator<Item = EconomicLocation>,
    ) -> Result<Option<EconomicLocation>> {
        self.ensure_tree(buyer, cargo)?;
        let tree = self
            .trees
            .get(&(buyer, cargo))
            .ok_or(NationalOpeningError::Route)?;
        let mut best = None;
        for candidate in candidates {
            let index = *self
                .locations
                .get(&candidate)
                .ok_or(NationalOpeningError::Route)?;
            let Some(distance) = tree.distance[index] else {
                continue;
            };
            if best.is_none_or(|old| (distance, candidate) < old) {
                best = Some((distance, candidate));
            }
        }
        Ok(best.map(|(_, location)| location))
    }
    pub(super) fn path(
        &mut self,
        supplier: EconomicLocation,
        buyer: EconomicLocation,
        cargo: CargoClass,
    ) -> Result<Option<Vec<usize>>> {
        let mut from = *self
            .locations
            .get(&supplier)
            .ok_or(NationalOpeningError::Route)?;
        let destination = *self
            .locations
            .get(&buyer)
            .ok_or(NationalOpeningError::Route)?;
        self.ensure_tree(buyer, cargo)?;
        let tree = self
            .trees
            .get(&(buyer, cargo))
            .ok_or(NationalOpeningError::Route)?;
        if tree.distance[from].is_none() {
            return Ok(None);
        }
        let next_link = &tree.next_link;
        let mut path = vec![];
        while from != destination {
            let edge = next_link[from].ok_or(NationalOpeningError::Route)?;
            path.push(edge);
            from = self.endpoints[edge].1;
            if path.len() > self.node_count {
                return Err(NationalOpeningError::Route);
            }
        }
        Ok(Some(path))
    }
}

pub(super) fn route_id(from: EconomicLocation, to: EconomicLocation, cargo: CargoClass) -> RouteId {
    let mut bytes = b"NationalSupplierRouteV1\0".to_vec();
    bytes.extend_from_slice(&from.canonical_bytes());
    bytes.extend_from_slice(&to.canonical_bytes());
    bytes.push(match cargo {
        CargoClass::General => 1,
        CargoClass::DryBulk => 2,
        CargoClass::CrudeOil => 3,
        CargoClass::RefinedLiquid => 4,
    });
    RouteId::from_bytes(content_digest::sha256_of(&bytes))
}
fn corridor(key: &str) -> CorridorId {
    let mut bytes = b"NationalFreightPoolV1\0".to_vec();
    bytes.extend_from_slice(key.as_bytes());
    CorridorId::from_bytes(content_digest::sha256_of(&bytes))
}

pub(super) fn finish(builder: &mut Builder<'_>) -> Result<()> {
    let mut network = Network::of(builder)?;
    let mut routes = BTreeSet::new();
    let mut capacities = capacities(builder)?;
    add_replenishment_routes(builder)?;
    add_route_stages(builder, &mut network, &mut routes)?;
    let remote = builder
        .aid
        .mandates
        .iter()
        .find(|m| {
            matches!(
                m.transport,
                babylon_material_circuit::AidTransport::Routed { .. }
            )
        })
        .cloned()
        .ok_or(NationalOpeningError::Identity)?;
    if let babylon_material_circuit::AidTransport::Routed { route_id: id, .. } = remote.transport {
        if routes.insert(id) {
            let from = builder.aid.children[0].location;
            let to = builder.aid.children[2].location;
            add_stage(builder, &mut network, from, to, CargoClass::General, id)?;
        }
    }
    if builder.policy.trades == TradeSet::Twelve {
        fit_rooms(builder, &mut capacities)?;
    }
    // Current capacity is defined only for principals used by a route or merchant.
    let used: BTreeSet<_> = builder
        .opening
        .logistics
        .memberships
        .iter()
        .map(|r| r.corridor_id)
        .chain(
            builder
                .opening
                .sites
                .iter()
                .filter_map(|s| s.merchant.as_ref().map(|m| m.capacity_id)),
        )
        .collect();
    builder.opening.logistics.shared_capacity = used
        .into_iter()
        .map(|id| {
            Ok(SharedCapacitySupply {
                corridor_id: id,
                grams_per_period: *capacities.get(&id).ok_or(NationalOpeningError::Route)?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    builder.opening.logistics.supplier_routes.sort_unstable();
    builder.opening.logistics.route_stages.sort_unstable();
    builder.opening.logistics.memberships.sort_unstable();
    Ok(())
}

/// What a region's own lane to the country holds in one period: more than the ports and roads after it pass, so
/// that it binds only where a rule limits it (ADR392). A billion tonnes.
const REGION_LANE_GRAMS: u64 = 1_000_000_000_000_000;

/// Whether the goods of each region abroad pass a lane of their own on the way to the country (ADR392): where the
/// graph carries the regions' nodes, the game's twelve-trade country with the class hypergraph.
pub(crate) fn region_lanes(policy: &NationalGamePolicy) -> bool {
    policy.trades == TradeSet::Twelve && policy.class_hypergraph
}

fn capacities(builder: &Builder<'_>) -> Result<BTreeMap<CorridorId, u64>> {
    let mut capacities: BTreeMap<_, _> = builder
        .transport
        .pools()
        .iter()
        .map(|pool| (corridor(&pool.id), pool.capacity_grams))
        .collect();
    if region_lanes(builder.policy) {
        capacities.extend(
            ForeignCounterpart::ALL
                .map(|region| (labour_access::region_lane(region), REGION_LANE_GRAMS)),
        );
    }
    for site in &builder.opening.sites {
        if let Some(merchant) = &site.merchant {
            let actor = builder
                .actors
                .get(&site.site_id)
                .ok_or(NationalOpeningError::Identity)?;
            let hours = super::quantity(actor.force, builder.policy.work_hours_per_person)?;
            let grams = merchant.handling.iter().try_fold(0_u64, |largest, row| {
                let good = builder
                    .policy
                    .commodities
                    .values()
                    .find(|g| g.good_id == row.good_id && g.unit_id == row.unit_id)
                    .ok_or(NationalOpeningError::Policy)?;
                let babylon_material_circuit::CommodityKind::Storable { grams_per_unit } =
                    good.kind
                else {
                    return Err(NationalOpeningError::Policy);
                };
                let room = handled_room(hours, row.hours_per_unit, row.units, grams_per_unit)?;
                Ok(largest.max(room))
            })?;
            // A zero-workforce merchant remains unable to handle goods.
            capacities.insert(merchant.capacity_id, grams);
        }
    }

    Ok(capacities)
}

/// Under schema 8, the room of every pool a route passes is the larger of its designed figure and what the
/// opening's own rows may ask of it in one period (`traffic`). The designed figures are one for each kind of lane,
/// made for an earlier scenario (a county's local road 20 kt, an airport's handling 1 kt); the rebuilt opening's
/// restocking rows alone may ask half as much again as the pools pass. The transport reference and the map's
/// folding, which reads a hub road's designed room, are not changed. A merchant's own pool is `capacities`' and is
/// not touched.
///
/// The engine's row bound keeps a workplace's machines to a few ages (`MOST_AGES`, `ROW_BOUND` in
/// `opening/equipment.rs`), so a cohort is an eighth or more of its machines and the rooms are wide for goods; they
/// are fitted again when machine orders are made even.
///
/// # Errors
/// `Arithmetic` when a room does not fit `u64`; `Policy` or `Identity` for a row the policy or the sites do not name.
fn fit_rooms(builder: &Builder<'_>, capacities: &mut BTreeMap<CorridorId, u64>) -> Result<()> {
    for (pool, ask) in traffic(builder)? {
        let ask = u64::try_from(ask).map_err(|_| NationalOpeningError::Arithmetic)?;
        let room = capacities
            .get_mut(&pool)
            .ok_or(NationalOpeningError::Route)?;
        *room = (*room).max(ask);
    }
    Ok(())
}

/// The units of a process's largest opening cohort of machines; 0 where it holds none.
fn largest_cohort(cohorts: &[InstalledEquipmentCohort], process: ProcessId) -> u64 {
    cohorts
        .iter()
        .filter(|cohort| cohort.process_id == process)
        .map(|cohort| cohort.units)
        .max()
        .unwrap_or(0)
}

/// What each buyer purchases of each good in all, over its restocking rows.
fn purchased_in_all(rows: &[ReplenishmentPolicy]) -> BTreeMap<(SiteId, GoodId, UnitId), u128> {
    let mut wholes = BTreeMap::new();
    for row in rows {
        *wholes
            .entry((row.buyer_site_id, row.good_id, row.unit_id))
            .or_default() += u128::from(row.maximum_purchase);
    }
    wholes
}

/// What the opening's own rows may ask of each pool in one period, in grams, summed over the routes that pass it:
/// - each restocking row on the route: its `maximum_purchase` times `grams_per_unit`. Under the adjusted economy,
///   where a maker with nothing to sell sends its part of the ask to the buyer's other makers (`moved_ask`), it is
///   what the buyer purchases of the good in all, since any one of them may have to send the whole, and each way
///   that the buyer has beside its rows (`dealing::ways_at_home`) carries as much;
/// - each machine policy on the route (the buyer's process, its supplier, the equipment good): the units of the
///   LARGEST of the buyer's opening cohorts times the equipment's grams. A workplace's machines come due one cohort
///   at a time (`valuation/equipment.rs` `wear`); the order is sent in the next period's first pass, ahead of the
///   goods, and is never cancelled, so a route carries a whole cohort or the goods wait. The policy's
///   `maximum_purchase_per_period` (what the buyer's people could install) is NOT used. In the adjusted economy
///   the buyer chooses among every maker it has a way to (PER-388), so each of those ways carries the cohort;
/// - each routed aid mandate on the route: `maximum_quantity x grams_per_unit` of its good.
///
/// Worked in `u128`.
fn traffic(builder: &Builder<'_>) -> Result<BTreeMap<CorridorId, u128>> {
    let opening = &builder.opening;
    let grams: BTreeMap<(GoodId, UnitId), u128> = builder
        .policy
        .commodities
        .values()
        .filter_map(|good| match good.kind {
            CommodityKind::Storable { grams_per_unit } => {
                Some(((good.good_id, good.unit_id), u128::from(grams_per_unit)))
            }
            CommodityKind::PeriodService { .. } => None,
        })
        .collect();
    let grams_of =
        |key: &(GoodId, UnitId)| grams.get(key).copied().ok_or(NationalOpeningError::Policy);
    let routes: BTreeMap<_, RouteId> = opening
        .logistics
        .supplier_routes
        .iter()
        .map(|r| {
            (
                (r.buyer_site_id, r.supplier_site_id, r.good_id, r.unit_id),
                r.route_id,
            )
        })
        .collect();
    let mut pools_of = BTreeMap::<RouteId, Vec<CorridorId>>::new();
    for member in &opening.logistics.memberships {
        pools_of
            .entry(member.route_id)
            .or_default()
            .push(member.corridor_id);
    }
    let mut asks = BTreeMap::<CorridorId, u128>::new();
    let mut add = |route: &RouteId, amount: u128| {
        for pool in pools_of.get(route).map_or(&[][..], Vec::as_slice) {
            *asks.entry(*pool).or_default() += amount;
        }
    };
    let wholes = purchased_in_all(&opening.policies.replenishment);
    if builder.policy.economy_adjustment {
        // Over a row's way as over one beside the rows.
        for (&(buyer, _, good, unit), route) in &routes {
            if let Some(whole) = wholes.get(&(buyer, good, unit)) {
                add(route, whole * grams_of(&(good, unit))?);
            }
        }
    } else {
        for row in &opening.policies.replenishment {
            let key = (row.good_id, row.unit_id);
            let way = (row.buyer_site_id, row.supplier_site_id, key.0, key.1);
            if let Some(route) = routes.get(&way) {
                add(route, u128::from(row.maximum_purchase) * grams_of(&key)?);
            }
        }
    }
    if let CatalogCapacity::Rolling(RollingProcessSupply::Equipment(equipment)) = &opening.capacity
    {
        let definitions: BTreeMap<_, _> = equipment.definitions.iter().map(|d| (d.id, d)).collect();
        let bindings: BTreeMap<_, _> = equipment
            .bindings
            .iter()
            .map(|b| (b.process_id, b))
            .collect();
        let every_way = builder.policy.economy_adjustment;
        for policy in &equipment.investment_policies {
            let binding = bindings
                .get(&policy.process_id)
                .ok_or(NationalOpeningError::Identity)?;
            let definition = definitions
                .get(&binding.definition_id)
                .ok_or(NationalOpeningError::Policy)?;
            let key = (definition.equipment_good_id, definition.equipment_unit_id);
            let cohort = largest_cohort(&opening.equipment_position.cohorts, policy.process_id);
            let ask = u128::from(cohort) * grams_of(&key)?;
            if every_way {
                // The buyer may choose any of its makers, so each way carries the cohort.
                for (_, route) in routes
                    .range((binding.site_id, SiteId::from_bytes([0; 32]), key.0, key.1)..)
                    .take_while(|(way, _)| way.0 == binding.site_id)
                    .filter(|(way, _)| (way.2, way.3) == key)
                {
                    add(route, ask);
                }
            } else if let Some(route) =
                routes.get(&(binding.site_id, policy.supplier_site_id, key.0, key.1))
            {
                add(route, ask);
            }
        }
    }
    // The mandates reach `opening.policies` only after the routes are finished: read the builder's own.
    for mandate in &builder.aid.mandates {
        if let AidTransport::Routed { route_id, .. } = mandate.transport {
            let key = (mandate.good_id, mandate.unit_id);
            add(
                &route_id,
                u128::from(mandate.maximum_quantity) * grams_of(&key)?,
            );
        }
    }
    Ok(asks)
}

/// The grams a merchant's own pool holds for one handling row: the units its `hours` handle, `floor(hours x units /
/// hours_per_unit)` (a row of schema 7 has `units` 1), times the grams of a unit. Worked in `u128`.
///
/// # Errors
/// `Arithmetic` for a row of no hours or no units, or a figure that does not fit.
fn handled_room(hours: u64, hours_per_unit: u64, units: u64, grams_per_unit: u64) -> Result<u64> {
    let handled = (u128::from(hours) * u128::from(units))
        .checked_div(u128::from(hours_per_unit))
        .ok_or(NationalOpeningError::Arithmetic)?;
    let handled = u64::try_from(handled).map_err(|_| NationalOpeningError::Arithmetic)?;
    super::quantity(handled, grams_per_unit)
}

/// What a stage over a path is: its travel periods, loss and shared pools.
struct Profile {
    periods: u16,
    loss: u32,
    pools: BTreeSet<CorridorId>,
}

/// The profile of the path from `from` to `to` for this cargo: `None` where there is no path, or where the links
/// have a travel time of 0 or no pool, so that no stage can be built. The test `add_stage` makes.
fn profile(
    builder: &Builder<'_>,
    network: &mut Network<'_>,
    from: EconomicLocation,
    to: EconomicLocation,
    cargo: CargoClass,
) -> Result<Option<Profile>> {
    let Some(path) = network.path(from, to, cargo)? else {
        return Ok(None);
    };
    let mut periods = 0_u16;
    let mut loss = 0_u32;
    let mut pools = BTreeSet::new();
    for index in path {
        let link = &builder.transport.links()[index];
        let service = builder
            .transport
            .services()
            .get(link.profile())
            .ok_or(NationalOpeningError::Route)?;
        periods = periods.max(service.travel_periods);
        loss = loss.max(service.loss_ppm);
        pools.extend(link.pools().iter().map(|p| corridor(p)));
    }
    Ok((periods > 0 && !pools.is_empty()).then_some(Profile {
        periods,
        loss,
        pools,
    }))
}

/// Whether `add_stage` would build a route from `from` to `to` for this cargo: a location is its own route.
pub(super) fn buildable(
    builder: &Builder<'_>,
    network: &mut Network<'_>,
    from: EconomicLocation,
    to: EconomicLocation,
    cargo: CargoClass,
) -> Result<bool> {
    if from == to {
        return Ok(true);
    }
    if !builder.logistics_nodes.contains_key(&from) || !builder.logistics_nodes.contains_key(&to) {
        return Ok(false);
    }
    Ok(profile(builder, network, from, to, cargo)?.is_some())
}

fn add_stage(
    builder: &mut Builder<'_>,
    network: &mut Network<'_>,
    from: EconomicLocation,
    to: EconomicLocation,
    cargo: CargoClass,
    id: RouteId,
) -> Result<()> {
    let Profile {
        periods,
        loss,
        mut pools,
    } = profile(builder, network, from, to, cargo)?.ok_or(NationalOpeningError::Route)?;
    if let (EconomicLocation::Foreign(region), EconomicLocation::County(_), true) =
        (from, to, region_lanes(builder.policy))
    {
        pools.insert(labour_access::region_lane(region));
    }
    let from_node = *builder
        .logistics_nodes
        .get(&from)
        .ok_or(NationalOpeningError::Route)?;
    let to_node = *builder
        .logistics_nodes
        .get(&to)
        .ok_or(NationalOpeningError::Route)?;
    builder.opening.logistics.route_stages.push(RouteStage {
        route_id: id,
        stage_index: 0,
        from_node_id: from_node,
        to_node_id: to_node,
        travel_periods: periods,
        loss_ppm: loss,
    });
    for pool in pools {
        builder
            .opening
            .logistics
            .memberships
            .push(RouteStageCapacity {
                route_id: id,
                stage_index: 0,
                corridor_id: pool,
            });
    }
    Ok(())
}

/// The supply way of a good from a maker to a buyer, each with its place: local within one place, else over the
/// route between the two.
pub(super) fn supply_way(
    (maker, from): (SiteId, EconomicLocation),
    (buyer, to): (SiteId, EconomicLocation),
    good: &GameCommodity,
    cargo: CargoClass,
) -> SupplierRoute {
    SupplierRoute {
        buyer_site_id: buyer,
        supplier_site_id: maker,
        good_id: good.good_id,
        unit_id: good.unit_id,
        route_id: route_id(from, to, cargo),
        transport_kind: if from == to {
            SupplierTransport::Local
        } else {
            SupplierTransport::Staged
        },
    }
}

fn add_replenishment_routes(builder: &mut Builder<'_>) -> Result<()> {
    for row in &builder.opening.policies.replenishment {
        let from = builder
            .actors
            .get(&row.supplier_site_id)
            .ok_or(NationalOpeningError::Identity)?
            .location;
        let to = builder
            .actors
            .get(&row.buyer_site_id)
            .ok_or(NationalOpeningError::Identity)?
            .location;
        let good = builder
            .policy
            .commodities
            .values()
            .find(|g| g.good_id == row.good_id && g.unit_id == row.unit_id)
            .ok_or(NationalOpeningError::Policy)?;
        let cargo = good.cargo.ok_or(NationalOpeningError::Policy)?;
        let way = supply_way(
            (row.supplier_site_id, from),
            (row.buyer_site_id, to),
            good,
            cargo,
        );
        builder.opening.logistics.supplier_routes.push(way);
    }
    Ok(())
}

fn add_route_stages(
    builder: &mut Builder<'_>,
    network: &mut Network<'_>,
    routes: &mut BTreeSet<RouteId>,
) -> Result<()> {
    for index in 0..builder.opening.logistics.supplier_routes.len() {
        let row = &builder.opening.logistics.supplier_routes[index];
        let from = builder
            .actors
            .get(&row.supplier_site_id)
            .ok_or(NationalOpeningError::Identity)?
            .location;
        let to = builder
            .actors
            .get(&row.buyer_site_id)
            .ok_or(NationalOpeningError::Identity)?
            .location;
        let cargo = builder
            .policy
            .commodities
            .values()
            .find(|g| g.good_id == row.good_id && g.unit_id == row.unit_id)
            .and_then(|g| g.cargo)
            .ok_or(NationalOpeningError::Policy)?;
        let id = route_id(from, to, cargo);
        if id != row.route_id {
            return Err(NationalOpeningError::Identity);
        }
        if from == to || !routes.insert(id) {
            continue;
        }
        add_stage(builder, network, from, to, cargo, id)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{handled_room, Network};
    use crate::national_economy::GameCargoWays;
    use crate::national_transport::{self, CargoClass, TransportMode};
    use babylon_kernel::economic_location::EconomicLocation;
    use std::collections::{BTreeMap, BTreeSet};

    /// The kinds of link goods take from one place to another, in order.
    fn way(by_cost: bool, from: &str, to: &str) -> Vec<TransportMode> {
        let reference =
            national_transport::national_transport_reference().expect("the captured reference");
        let mut network = Network::new(reference, by_cost, BTreeMap::new()).expect("a network");
        let place = |text: &str| -> EconomicLocation { text.parse().expect("a place") };
        network
            .path(place(from), place(to), CargoClass::General)
            .expect("a readable network")
            .expect("a way")
            .into_iter()
            .map(|link| reference.links()[link].mode())
            .collect()
    }

    #[test]
    fn goods_go_to_hawaii_by_ship_where_the_way_that_costs_least_is_asked() {
        for maui_or_oahu in ["county:15009", "county:15003"] {
            let cheapest = way(true, "county:06037", maui_or_oahu);
            assert!(cheapest.contains(&TransportMode::Sea), "{cheapest:?}");
            assert!(!cheapest.contains(&TransportMode::Air), "{cheapest:?}");
            // Counting links alone, a plane and a ship tie, and the plane is listed first.
            let fewest = way(false, "county:06037", maui_or_oahu);
            assert!(fewest.contains(&TransportMode::Air), "{fewest:?}");
        }
    }

    #[test]
    fn goods_still_fly_where_no_ship_goes() {
        // Kalawao has an airport and no port in the reference: a ship as far as Honolulu, then a plane.
        let way = way(true, "county:06037", "county:15005");
        assert!(way.contains(&TransportMode::Sea), "{way:?}");
        assert!(way.contains(&TransportMode::Air), "{way:?}");
    }

    /// The kinds of link a minute of extraction takes, with or without the game's other ways: `None` for no way.
    fn fuel(other_ways: bool, from: &str, to: &str) -> Option<Vec<TransportMode>> {
        let reference =
            national_transport::national_transport_reference().expect("the captured reference");
        let ways = GameCargoWays {
            also_by: BTreeSet::from([CargoClass::CrudeOil, CargoClass::RefinedLiquid]),
            last_leg: Some(CargoClass::General),
        };
        let ways = other_ways.then_some((CargoClass::DryBulk, ways));
        let mut network =
            Network::new(reference, true, ways.into_iter().collect()).expect("a network");
        let place = |text: &str| -> EconomicLocation { text.parse().expect("a place") };
        Some(
            network
                .path(place(from), place(to), CargoClass::DryBulk)
                .expect("a readable network")?
                .into_iter()
                .map(|link| reference.links()[link].mode())
                .collect(),
        )
    }

    #[test]
    fn northern_alaskas_oil_leaves_by_the_pipeline_and_a_ship() {
        assert_eq!(fuel(false, "county:02185", "county:53073"), None);
        let way = fuel(true, "county:02185", "county:53073").expect("a way out");
        assert!(way.contains(&TransportMode::Pipeline), "{way:?}");
        assert!(way.contains(&TransportMode::Sea), "{way:?}");
        assert!(!way.contains(&TransportMode::Air), "{way:?}");
    }

    #[test]
    fn fuel_is_flown_only_into_a_place_nothing_else_reaches() {
        // Nantucket and Kalawao have an airport and nothing else in the reference.
        for cut_off in ["county:25019", "county:15005"] {
            assert_eq!(fuel(false, "county:42003", cut_off), None);
            let way = fuel(true, "county:42003", cut_off).expect("a way in");
            assert!(way.contains(&TransportMode::Air), "{way:?}");
        }
        // Boston has a railway: its fuel comes as it did.
        let boston = fuel(true, "county:42003", "county:25025").expect("a way in");
        assert!(!boston.contains(&TransportMode::Air), "{boston:?}");
    }

    #[test]
    fn a_shops_room_is_the_units_its_hours_handle() {
        // 160 hours, 5 hours per 52 units: 1,664 units of 96 grams. The old formula gave 32 x 96 = 3,072.
        assert_eq!(handled_room(160, 5, 52, 96).ok(), Some(159_744));
        // A row of schema 7 (one unit) is the whole number of units its hours handle, as before.
        assert_eq!(handled_room(160, 5, 1, 96).ok(), Some(3_072));
        assert!(handled_room(160, 0, 1, 96).is_err());
        assert!(handled_room(u64::MAX, 1, u64::MAX, 1).is_err());
    }
}
