//! A grant payer's jurisdiction and the households of each public account, from
//! the admitted national opening. This experiment never changes a payment.
use super::tiers;
use crate::economic_catalog::{EconomicOpening, EconomicSiteSeed, EconomicSiteSource};
use babylon_kernel::economic_identity::{EconomicFunction, QcewOwnership};
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{GrantOpening, MaterialCircuitError};

/// A detailed fallback has a Designed placement and no QCEW observation.
/// Only its exact generated identity can attribute that grant to a government.
fn owner(site: &EconomicSiteSeed) -> Option<QcewOwnership> {
    if !matches!(
        site.source,
        EconomicSiteSource::Designed {
            source_ownership: None,
            ..
        }
    ) || !matches!(site.location, EconomicLocation::County(_))
    {
        return tiers::source_owner(&site.source);
    }
    [
        QcewOwnership::LocalGovernment,
        QcewOwnership::StateGovernment,
        QcewOwnership::FederalGovernment,
    ]
    .into_iter()
    .find(|&level| {
        super::resident_employer_target(site.location, level)
            .is_ok_and(|target| target.site_id == site.site_id)
    })
}

/// For a campaign opting into returns, derive the index before the runtime
/// hands its authenticated catalog to the views. No register fields are added.
pub(super) fn capture(opening: &EconomicOpening) -> Result<GrantOpening, MaterialCircuitError> {
    GrantOpening::capture(
        super::fund_account(),
        &opening.institutions,
        opening
            .households
            .iter()
            .map(|h| (h.principal_id, h.location)),
        opening
            .sites
            .iter()
            .filter(|site| site.function == EconomicFunction::PublicProvisioning)
            .map(|site| (site.site_id, site.location, owner(site))),
    )
}

#[cfg(test)]
#[path = "grants_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "grants_period.rs"]
mod period;
