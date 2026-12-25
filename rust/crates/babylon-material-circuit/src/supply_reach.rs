//! Whom a buyer can ask past its supply ways (ADR392 B18, `restock_reaches_between`).
//!
//! The catalog holds a supply way for each pair of a buyer and a maker that may deal, and a way for every pair in a
//! country would not fit it. Its routes, though, join places, not firms: a route that carries one buyer's order from
//! one place to another carries any order of the same cargo between the two. So between the places the market policy
//! names, a buyer reaches every maker of a good from whose place a route of the good's cargo already runs to its own.
//! Such a way is read from the catalog where it is needed and stored nowhere.
//!
//! Two goods are of one cargo where some route of the catalog carries both.

use std::collections::btree_map::Entry;
use std::collections::BTreeMap;

use crate::transition::SupplierKey;
use crate::{
    GoodId, LogisticsNodeId, MaterialCatalogDefinition, RouteId, SiteId, SupplierRoute,
    SupplierTransport, UnitId,
};

type Good = (GoodId, UnitId);

/// The ways the catalog's routes give between the places its market policy names; none where it names none.
#[derive(Debug, Clone, Default)]
pub struct SupplyReach {
    /// The place of each site in a named place.
    places: BTreeMap<SiteId, LogisticsNodeId>,
    /// By good, one of the goods of its cargo, the same for all of them.
    cargoes: BTreeMap<Good, Good>,
    /// By the place a route runs to and the cargo, the places it runs from, each with the route.
    routes:
        BTreeMap<(LogisticsNodeId, Good), BTreeMap<LogisticsNodeId, (RouteId, SupplierTransport)>>,
    /// By good and place, the makers there that some supply way starts from, in order.
    makers: BTreeMap<(Good, LogisticsNodeId), Vec<SiteId>>,
}

impl SupplyReach {
    /// Read the catalog's routes and makers.
    #[must_use]
    pub fn of(catalog: &MaterialCatalogDefinition) -> Self {
        let mut reach = Self::default();
        let Some(policy) = catalog
            .market_clearing
            .as_ref()
            .filter(|policy| !policy.restock_reaches_between.is_empty())
        else {
            return reach;
        };
        reach.places = catalog
            .site_logistics_nodes
            .iter()
            .filter(|row| {
                policy
                    .restock_reaches_between
                    .binary_search(&row.node_id)
                    .is_ok()
            })
            .map(|row| (row.site_id, row.node_id))
            .collect();
        let mut carried = BTreeMap::<RouteId, Good>::new();
        let mut between = Vec::new();
        for way in &catalog.supplier_routes {
            let (Some(&from), Some(&to)) = (
                reach.places.get(&way.supplier_site_id),
                reach.places.get(&way.buyer_site_id),
            ) else {
                continue;
            };
            let good = (way.good_id, way.unit_id);
            let makers = reach.makers.entry((good, from)).or_default();
            if let Err(at) = makers.binary_search(&way.supplier_site_id) {
                makers.insert(at, way.supplier_site_id);
            }
            reach.cargoes.entry(good).or_insert(good);
            match carried.entry(way.route_id) {
                Entry::Vacant(entry) => {
                    entry.insert(good);
                    between.push((to, from, way.route_id, way.transport_kind));
                }
                Entry::Occupied(entry) => reach.one_cargo(good, *entry.get()),
            }
        }
        for (to, from, route, transport) in between {
            let cargo = reach.cargoes[&carried[&route]];
            let known = reach
                .routes
                .entry((to, cargo))
                .or_default()
                .entry(from)
                .or_insert((route, transport));
            *known = (*known).min((route, transport));
        }
        reach
    }

    /// Two goods, and all the goods of their cargoes, are of one cargo.
    fn one_cargo(&mut self, one: Good, other: Good) {
        let (one, other) = (self.cargoes[&one], self.cargoes[&other]);
        if one != other {
            let (kept, gone) = (one.min(other), one.max(other));
            for cargo in self.cargoes.values_mut().filter(|cargo| **cargo == gone) {
                *cargo = kept;
            }
        }
    }

    /// Every way a route gives a buyer to a maker of the good, in the order of the makers' places and the makers,
    /// those the catalog holds as supply ways among them. The buyer is never its own maker.
    pub fn ways_to(
        &self,
        buyer: SiteId,
        (good, unit): (GoodId, UnitId),
    ) -> impl Iterator<Item = SupplierRoute> + '_ {
        self.places
            .get(&buyer)
            .zip(self.cargoes.get(&(good, unit)))
            .and_then(|(&to, &cargo)| self.routes.get(&(to, cargo)))
            .into_iter()
            .flatten()
            .flat_map(move |(&from, &(route_id, transport_kind))| {
                self.makers
                    .get(&((good, unit), from))
                    .into_iter()
                    .flatten()
                    .filter(move |&&maker| maker != buyer)
                    .map(move |&maker| SupplierRoute {
                        buyer_site_id: buyer,
                        supplier_site_id: maker,
                        good_id: good,
                        unit_id: unit,
                        route_id,
                        transport_kind,
                    })
            })
    }

    /// The makers in the named places, by good, each with it.
    pub(crate) fn makers(&self) -> impl Iterator<Item = (SiteId, GoodId, UnitId)> + '_ {
        self.makers.iter().flat_map(|(&((good, unit), _), makers)| {
            makers.iter().map(move |&maker| (maker, good, unit))
        })
    }

    /// The way a route gives this buyer to this maker of the good.
    #[must_use]
    pub fn way(&self, (buyer, maker, good, unit): SupplierKey) -> Option<SupplierRoute> {
        let (to, from) = (self.places.get(&buyer)?, self.places.get(&maker)?);
        let cargo = self.cargoes.get(&(good, unit))?;
        let &(route_id, transport_kind) = self.routes.get(&(*to, *cargo))?.get(from)?;
        let makers = self.makers.get(&((good, unit), *from))?;
        (buyer != maker && makers.binary_search(&maker).is_ok()).then_some(SupplierRoute {
            buyer_site_id: buyer,
            supplier_site_id: maker,
            good_id: good,
            unit_id: unit,
            route_id,
            transport_kind,
        })
    }
}

/// The ways an order may go over: the catalog's supply ways, and those its routes give past them.
#[derive(Debug)]
pub struct SupplyWays<'a> {
    listed: &'a [SupplierRoute],
    reach: SupplyReach,
}

impl<'a> SupplyWays<'a> {
    #[must_use]
    pub fn of(catalog: &'a MaterialCatalogDefinition) -> Self {
        Self {
            listed: &catalog.supplier_routes,
            reach: SupplyReach::of(catalog),
        }
    }

    /// The supply way the catalog holds for these, else the one a route gives.
    #[must_use]
    pub fn way(&self, key: SupplierKey) -> Option<SupplierRoute> {
        self.listed
            .binary_search_by_key(&key, |way| {
                (
                    way.buyer_site_id,
                    way.supplier_site_id,
                    way.good_id,
                    way.unit_id,
                )
            })
            .ok()
            .map(|at| self.listed[at].clone())
            .or_else(|| self.reach.way(key))
    }

    /// The route and the transport of the way.
    pub(crate) fn get(&self, key: &SupplierKey) -> Option<(RouteId, SupplierTransport)> {
        self.way(*key).map(|way| (way.route_id, way.transport_kind))
    }
}
