//! More ways to the makers of machines (PER-379, part 1).
//!
//! The engine sends an order only along a supply way of the catalog, and the opening writes a process one way,
//! to the maker it was dealt. A scenario that sets `[equipment_ways] makers = N` gives each home process that
//! buys its machines at home ways to its N nearest makers at home, the dealt one among them, so that a market
//! policy that lets any maker with stock fill an order (`equipment_from_any_maker`) has makers to choose among.
//! Nothing is read where the scenario does not set it.
//!
//! The adjusted economy gives the buyers of stored goods in the counties the same (ADR392 B13): a way to each of
//! their nearest makers at home, beside the makers they were dealt, whatever they buy the good for.
use super::markets::ProviderLocations;
use super::routes::Network;
use super::{dealing, ActorContext, Builder, Result};
use crate::national_transport::CargoClass;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::SiteId;
use std::collections::{BTreeMap, BTreeSet};

/// The makers near each location, kept while the processes of the location are wired.
pub(super) struct Ways {
    /// The makers a process has a way to, the dealt one counted.
    most: usize,
    /// By a buyer's location, the makers at home nearest to it, the nearest location first and a location's
    /// larger workplace first: `most + 1` of them, so that a buyer that is one of them, and its dealt maker,
    /// can be left out.
    near: BTreeMap<EconomicLocation, Vec<SiteId>>,
}

impl Ways {
    /// The scenario's setting; where it sets none, three makers under the adjusted economy (PER-371), else
    /// nothing.
    pub(super) fn of(builder: &Builder<'_>) -> Option<Self> {
        let adjusted = builder
            .policy
            .economy_adjustment
            .then_some(super::adjusted::ADJUSTED_EQUIPMENT_MAKERS);
        builder.policy.equipment_ways.or(adjusted).map(|most| Self {
            most: usize::from(most),
            near: BTreeMap::new(),
        })
    }

    /// The ways of the buyers of one stored good: the nearest makers under the adjusted economy, else nothing.
    pub(super) fn of_goods(builder: &Builder<'_>) -> Option<Self> {
        builder.policy.economy_adjustment.then(|| Self {
            most: usize::from(super::adjusted::ADJUSTED_GOODS_MAKERS),
            near: BTreeMap::new(),
        })
    }

    /// The makers a buyer gets a way to beside those it was dealt: the nearest at home from whose location a
    /// route can be built to the buyer's, the buyer itself never.
    ///
    /// # Errors
    /// The network's refusals.
    pub(super) fn beside(
        &mut self,
        builder: &Builder<'_>,
        network: &mut Network<'_>,
        (locations, cargo): (&ProviderLocations, CargoClass),
        buyer: &ActorContext,
        dealt: &[SiteId],
    ) -> Result<Vec<SiteId>> {
        if !self.near.contains_key(&buyer.location) {
            let found = self.nearest(builder, network, (locations, cargo), buyer.location)?;
            self.near.insert(buyer.location, found);
        }
        Ok(self.near[&buyer.location]
            .iter()
            .copied()
            .filter(|&maker| !dealt.contains(&maker) && maker != buyer.site_id)
            .take(self.most.saturating_sub(dealt.len()))
            .collect())
    }

    fn nearest(
        &self,
        builder: &Builder<'_>,
        network: &mut Network<'_>,
        (locations, cargo): (&ProviderLocations, CargoClass),
        at: EconomicLocation,
    ) -> Result<Vec<SiteId>> {
        let mut left: BTreeSet<EconomicLocation> = locations
            .locations()
            .map(|(location, _)| location)
            .filter(|&location| dealing::state(location).is_some())
            .collect();
        let mut found = Vec::new();
        while found.len() <= self.most {
            let Some(next) = network.nearest(at, cargo, left.iter().copied())? else {
                break;
            };
            left.remove(&next);
            if dealing::routable(builder, network, next, at, cargo)? {
                found.extend(locations.at(next).iter().copied());
            }
        }
        found.truncate(self.most + 1);
        Ok(found)
    }
}
