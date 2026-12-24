//! The places of an opening: the pools whose people look for work at one another (PER-371).
use super::{EconomicCatalogError, EconomicOpening};
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{AdjustmentRule, SiteId, StaffingPlace, StaffingPoolId};
use std::collections::BTreeMap;

impl EconomicOpening {
    /// Whether the opening's people look for work in their place: its market policy asks for
    /// `SeekingInPlace`.
    #[must_use]
    pub fn seeks_in_place(&self) -> bool {
        self.market_clearing
            .as_ref()
            .is_some_and(|policy| policy.adjustments.contains(&AdjustmentRule::SeekingInPlace))
    }

    /// Whether the opening's companies hold money back for their stopped plants (ADR464), so that each workplace's node
    /// keeps what its restart asked.
    #[must_use]
    pub fn companies_hold_back(&self) -> bool {
        self.market_clearing
            .as_ref()
            .is_some_and(|policy| policy.company_restart_return_bps.is_some())
    }

    /// One place for each location that has a pool: places in location order, a place's pools in site order.
    /// The places are derived from the sites and never stored, so an opening and a run of it cannot differ.
    ///
    /// # Errors
    /// `Opening` when a pool's site is not a site of the opening.
    pub fn staffing_places(&self) -> Result<Vec<StaffingPlace>, EconomicCatalogError> {
        let locations: BTreeMap<SiteId, EconomicLocation> = self
            .sites
            .iter()
            .map(|site| (site.site_id, site.location))
            .collect();
        let mut by_place = BTreeMap::<EconomicLocation, Vec<(SiteId, StaffingPoolId)>>::new();
        for seed in &self.staffing {
            let site = seed.pool.site_id();
            let place = locations.get(&site).ok_or(EconomicCatalogError::Opening(
                "a pool's site is not a site of the opening",
            ))?;
            by_place
                .entry(*place)
                .or_default()
                .push((site, seed.pool.pool_id()));
        }
        Ok(by_place
            .into_values()
            .map(|mut pools| {
                pools.sort_unstable();
                StaffingPlace {
                    pools: pools.into_iter().map(|(_, pool)| pool).collect(),
                }
            })
            .collect())
    }
}
