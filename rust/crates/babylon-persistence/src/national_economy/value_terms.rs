//! What the accounts of value against price (ADR461) need to know of an opening: each workplace, and where each
//! country stands.

use super::{GameAbroadPolitics, GameValueAccounts};
use crate::economic_catalog::EconomicOpening;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_material_circuit::{AccountId, SiteId, StoringShare};
use babylon_tick::value_accounts::ValueTerms;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Where a country stands in the imperial rent of a period (ADR334 V1, V8). The scenario's data file says it, on the
/// split the Director approved on 28 November 2026; no figure of the game moves a country but its breaking away.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum World {
    /// Its owners bring profit home from other countries.
    First,
    /// Its own owners hold it and keep the profit made there. It stands on its own line, on neither side.
    Rival,
    /// Rulers on a cut of what leaves hold it.
    Third,
    /// Its working people hold it. It sends the country nothing, so it stands on neither side.
    BrokenAway,
}

/// What the accounts know of an opening.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValueOpening {
    /// Every workplace that sells.
    pub terms: BTreeMap<SiteId, ValueTerms>,
    /// The country of every workplace, household and institution; none inside for the United States.
    pub countries: BTreeMap<AccountId, Option<EconomicLocation>>,
    /// Every country abroad.
    pub worlds: BTreeMap<ForeignCounterpart, World>,
}

impl GameValueAccounts {
    /// What the accounts know of this opening.
    #[must_use]
    pub fn open(
        &self,
        opening: &EconomicOpening,
        politics: Option<&GameAbroadPolitics>,
    ) -> ValueOpening {
        ValueOpening {
            terms: self.terms(opening),
            countries: countries(opening),
            worlds: self.worlds(politics),
        }
    }

    /// Every workplace of the opening that sells, with the part of its trade's hours that makes value. A workplace of a
    /// trade the accounts do not name, public provision, is left out.
    fn terms(&self, opening: &EconomicOpening) -> BTreeMap<SiteId, ValueTerms> {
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

    /// The workplaces whose hours do not all go into what they make, for the catalog: the hours in a good count
    /// the same part of each trade's work as the accounts do (ADR322 H2). A whole trade needs no row.
    #[must_use]
    pub fn storing_shares(&self, opening: &EconomicOpening) -> Vec<StoringShare> {
        self.terms(opening)
            .into_iter()
            .filter(|(_, terms)| terms.making_bps < StoringShare::WHOLE_BPS)
            .map(|(site_id, terms)| StoringShare {
                site_id,
                bps: terms.making_bps,
            })
            .collect()
    }

    /// Where every country abroad stands as the game opens. The United States is of the first world.
    fn worlds(&self, politics: Option<&GameAbroadPolitics>) -> BTreeMap<ForeignCounterpart, World> {
        ForeignCounterpart::ALL
            .into_iter()
            .map(|country| {
                let on_a_cut = politics.is_some_and(|p| p.rulers_on_a_cut.contains_key(&country));
                let world = if self.rivals.contains(&country) {
                    World::Rival
                } else if on_a_cut {
                    World::Third
                } else {
                    World::First
                };
                (country, world)
            })
            .collect()
    }
}

/// The country each workplace, household and institution of the opening is accounted in.
fn countries(opening: &EconomicOpening) -> BTreeMap<AccountId, Option<EconomicLocation>> {
    let country = |location| match location {
        EconomicLocation::County(_) => None,
        abroad => Some(abroad),
    };
    let sites = opening
        .sites
        .iter()
        .map(|site| (AccountId::Site(site.site_id), country(site.location)));
    let homes = opening.households.iter().map(|home| {
        let account = AccountId::Household(home.principal_id);
        (account, country(home.location))
    });
    let institutions = opening
        .institutions
        .locations
        .iter()
        .map(|row| (row.account, country(row.location)));
    sites.chain(homes).chain(institutions).collect()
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
