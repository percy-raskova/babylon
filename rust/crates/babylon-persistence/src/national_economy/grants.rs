//! The payer and jurisdiction of each public office, from the campaign's
//! authenticated opening. The financial close reads living populations afresh.
use super::tiers;
use crate::economic_catalog::{
    CapturedEconomicCatalog, EconomicCatalogError, EconomicSiteSeed, EconomicSiteSource,
};
use babylon_kernel::economic_identity::{EconomicFunction, QcewOwnership};
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::GrantOpening;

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

/// In the adjusted national economy offices return unused grants from
/// the second period. Rebuild the same index on founding and on reopen.
///
/// # Errors
/// Refuses a missing fund or an ambiguous office or household affiliation.
pub(crate) fn capture(
    source: &CapturedEconomicCatalog,
) -> Result<Option<GrantOpening>, EconomicCatalogError> {
    let opening = source.opening();
    if source.national_generation().is_none()
        || !opening
            .market_clearing
            .as_ref()
            .is_some_and(|policy| policy.public_grants_cover_shortfalls)
    {
        return Ok(None);
    }
    let roster = GrantOpening::capture(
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
    )?;
    Ok(Some(roster))
}
