//! Read-only context regenerated from one checked campaign capture. Current
//! quantities and flows remain authoritative in material state and receipts.

use super::EconomicOpening;
use crate::michigan_economy::MichiganEconomy;
use crate::michigan_material::MichiganMaterialCatalog;
use crate::michigan_sectors::MichiganCountySectors;
use crate::national_ages::NationalAgeReference;
use crate::national_cohorts::NationalCohortReference;
use crate::national_counties::NationalCountyReference;
use crate::national_households::NationalHouseholdReference;
use crate::national_resident_workforce::NationalResidentWorkforceReference;
use crate::national_trade_pay::NationalTradePayReference;
use crate::national_transport::NationalTransportReference;
use crate::world_reference::WorldReference;

use babylon_kernel::clock::CampaignDuration;
use babylon_material_circuit::SiteId;
use babylon_tick::value_accounts::ValueTerms;
use std::collections::BTreeMap;

/// Source observations retain their native missingness and scope. A control
/// importer never lends its Michigan identities to a national or foreign actor.
#[derive(Clone, Copy)]
pub enum EconomicSourceView<'a> {
    MichiganControl {
        catalog: &'a MichiganMaterialCatalog,
        counties: &'a MichiganEconomy,
        sectors: &'a MichiganCountySectors,
    },
    National {
        counties: &'a NationalCountyReference,
        cohorts: &'a NationalCohortReference,
        /// The pay table: `Some` exactly under the twelve trades.
        pay: Option<&'a NationalTradePayReference>,
        residents: &'a NationalResidentWorkforceReference,
        households: &'a NationalHouseholdReference,
        ages: Option<&'a NationalAgeReference>,
        world: &'a WorldReference,
        transport: &'a NationalTransportReference,
        /// How much of each workplace's hours makes value (ADR461); none where the scenario keeps no accounts of it.
        value_terms: Option<&'a BTreeMap<SiteId, ValueTerms>>,
    },
}

/// Immutable presentation context. The digest covers the complete source table,
/// importer/compiler version and captured policy, rather than one source file.
/// Opening orders are identity evidence; their finite roster does not constrain
/// later recurring orders or restore retired orders to the current material state.
#[derive(Clone, Copy)]
pub struct EconomicProjectionView<'a> {
    pub scenario_id: &'a str,
    pub preset_id: &'a str,
    pub duration: CampaignDuration,
    /// The player chose to keep playing past the finite duration's final period (ADR370). The
    /// captured catalog does not know it; a reader sets it from the campaign's stored choice.
    pub continued: bool,
    pub source_digest: [u8; 32],
    pub opening: &'a EconomicOpening,
    pub sources: EconomicSourceView<'a>,
}
