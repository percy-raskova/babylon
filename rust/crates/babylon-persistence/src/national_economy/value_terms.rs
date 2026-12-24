//! What the accounts of value against price (ADR461) need to know of each workplace of an opening.

use super::GameValueAccounts;
use crate::economic_catalog::EconomicOpening;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_material_circuit::SiteId;
use babylon_tick::value_accounts::ValueTerms;
use std::collections::BTreeMap;

impl GameValueAccounts {
    /// Every workplace of the opening that sells, with the part of its trade's hours that makes value. A workplace of a
    /// trade the accounts do not name, public provision, is left out.
    #[must_use]
    pub fn terms(&self, opening: &EconomicOpening) -> BTreeMap<SiteId, ValueTerms> {
        opening
            .sites
            .iter()
            .filter_map(|site| {
                let making_bps = *self.making_bps.get(&site.function)?;
                Some((
                    site.site_id,
                    ValueTerms {
                        making_bps,
                        sells_a_service: sells_a_service(site.function),
                    },
                ))
            })
            .collect()
    }
}

/// Whether what the trade sells is used as it is made, so that no buyer takes its cost on in a good.
const fn sells_a_service(function: EconomicFunction) -> bool {
    match function {
        EconomicFunction::Food
        | EconomicFunction::Extraction
        | EconomicFunction::Manufacturing
        | EconomicFunction::ConsumerGoods
        | EconomicFunction::CapitalGoods
        | EconomicFunction::DistributionTransport => false,
        EconomicFunction::EnergyUtilities
        | EconomicFunction::ConstructionHousing
        | EconomicFunction::HouseholdServices
        | EconomicFunction::BusinessServices
        | EconomicFunction::LeisureHospitality
        | EconomicFunction::PublicProvisioning => true,
    }
}
