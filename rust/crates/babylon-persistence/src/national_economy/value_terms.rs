//! What the accounts of value against price (ADR461) need to know of an opening: each workplace, and who holds
//! each country and how many live there.

use super::{GameAbroadPolitics, GameValueAccounts};
use crate::economic_catalog::EconomicOpening;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_material_circuit::{AccountId, SiteId, TradeTerms};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Who holds a country (`region/holder`, ADR392).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Holder {
    /// Its own owners.
    OwnOwners,
    /// Rulers on a cut of what leaves.
    RulersOnACut,
    /// Its working people.
    WorkingPeople,
}

/// The profit that a country's owners drew from other countries in a period, and its people; or the sums of several
/// countries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProfitFromAbroad {
    /// In micro-units of money.
    pub micros: u64,
    /// Everyone who lives there.
    pub people: u64,
}

impl ProfitFromAbroad {
    /// Both together. None past the integers' range.
    #[must_use]
    pub fn with(self, other: Self) -> Option<Self> {
        Some(Self {
            micros: self.micros.checked_add(other.micros)?,
            people: self.people.checked_add(other.people)?,
        })
    }

    /// Whether the owners draw more a person here than there. Both sides are multiplied out, so nothing is rounded.
    #[must_use]
    pub fn above(self, line: Self) -> bool {
        u128::from(self.micros) * u128::from(line.people)
            > u128::from(line.micros) * u128::from(self.people)
    }
}

/// Where a country stands in the imperial rent of a period, read from the books (ADR334 V8, ADR461 R9).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum World {
    /// Its own owners hold it and draw more from abroad a person than the third world's average.
    First,
    /// Its own owners hold it and draw no more than that. It stands on its own line, on neither side.
    Rival,
    /// Rulers on a cut hold it.
    Third,
    /// Its working people hold it. It sends the country nothing, so it stands on neither side.
    BrokenAway,
}

impl World {
    /// Where a country stands in a period, by who holds it and what its owners drew. `line` is what was drawn in the
    /// countries that rulers on a cut held as the game opened, those that have left since included, so that it does
    /// not move because one left.
    #[must_use]
    pub fn read(holder: Holder, drawn: ProfitFromAbroad, line: ProfitFromAbroad) -> Self {
        match holder {
            Holder::WorkingPeople => Self::BrokenAway,
            Holder::RulersOnACut => Self::Third,
            Holder::OwnOwners if drawn.above(line) => Self::First,
            Holder::OwnOwners => Self::Rival,
        }
    }
}

/// What the accounts know of an opening.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValueOpening {
    /// Every trade's terms, with its workplaces.
    pub trades: Vec<TradeTerms>,
    /// The country of every workplace, household, institution and company; none inside for the United States.
    pub countries: BTreeMap<AccountId, Option<EconomicLocation>>,
    /// Who holds every country abroad. The United States is held by its own owners.
    pub holders: BTreeMap<ForeignCounterpart, Holder>,
    /// The people of every country.
    pub people: BTreeMap<Option<EconomicLocation>, u64>,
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
            trades: opening.policies.trades.clone(),
            countries: countries(opening),
            holders: holders(politics),
            people: people(opening),
        }
    }

    /// Every trade's terms and the workplaces they hold for, for the catalog: how much of its hours makes value
    /// (ADR322 H2), and how its workplaces' people are paid beside one another (ADR425). A trade the accounts do not
    /// name, public provision, makes none that a price pays for.
    #[must_use]
    pub fn trades(
        &self,
        opening: &EconomicOpening,
        pay_by_trade: &BTreeMap<EconomicFunction, Vec<u32>>,
    ) -> Vec<TradeTerms> {
        let mut sites: BTreeMap<EconomicFunction, Vec<SiteId>> = BTreeMap::new();
        for site in &opening.sites {
            sites.entry(site.function).or_default().push(site.site_id);
        }
        sites
            .into_iter()
            .map(|(function, sites)| TradeTerms {
                making_bps: self.making_bps.get(&function).copied(),
                sells_a_service: sells_a_service(function),
                pay: pay_by_trade.get(&function).cloned().unwrap_or_default(),
                sites,
            })
            .collect()
    }
}

/// Who holds every country abroad as the game opens.
fn holders(politics: Option<&GameAbroadPolitics>) -> BTreeMap<ForeignCounterpart, Holder> {
    ForeignCounterpart::ALL
        .into_iter()
        .map(|country| {
            let on_a_cut = politics.is_some_and(|p| p.rulers_on_a_cut.contains_key(&country));
            let holder = if on_a_cut {
                Holder::RulersOnACut
            } else {
                Holder::OwnOwners
            };
            (country, holder)
        })
        .collect()
}

/// The country a place is accounted in; none for the United States.
const fn country(location: EconomicLocation) -> Option<EconomicLocation> {
    match location {
        EconomicLocation::County(_) => None,
        abroad => Some(abroad),
    }
}

/// How many people live in each country as the game opens.
fn people(opening: &EconomicOpening) -> BTreeMap<Option<EconomicLocation>, u64> {
    let mut people = BTreeMap::new();
    for home in &opening.households {
        let count: &mut u64 = people.entry(country(home.location)).or_default();
        *count = count.saturating_add(home.persons);
    }
    people
}

/// The country each workplace, household, institution and company of the opening is accounted in. A company stands
/// where its workplaces do: in the United States when any of them is there.
fn countries(opening: &EconomicOpening) -> BTreeMap<AccountId, Option<EconomicLocation>> {
    let sites: BTreeMap<_, _> = opening
        .sites
        .iter()
        .map(|site| (AccountId::Site(site.site_id), country(site.location)))
        .collect();
    let mut companies = BTreeMap::new();
    for claim in &opening.institutions.ownership {
        if let (AccountId::Company(_), Some(&place)) = (
            claim.beneficiary,
            sites.get(&AccountId::Site(claim.issuer_site_id)),
        ) {
            // None, the United States, sorts first.
            let stands: &mut Option<EconomicLocation> =
                companies.entry(claim.beneficiary).or_insert(place);
            *stands = place.min(*stands);
        }
    }
    let homes = opening.households.iter().map(|home| {
        let account = AccountId::Household(home.principal_id);
        (account, country(home.location))
    });
    let institutions = opening
        .institutions
        .locations
        .iter()
        .map(|row| (row.account, country(row.location)));
    companies
        .into_iter()
        .chain(sites)
        .chain(homes)
        .chain(institutions)
        .collect()
}

/// Whether what the trade sells is used as it is made, so that no buyer takes its cost on in a good.
const fn sells_a_service(function: EconomicFunction) -> bool {
    match function {
        EconomicFunction::Food
        | EconomicFunction::Extraction
        | EconomicFunction::Manufacturing
        | EconomicFunction::ConsumerGoods
        | EconomicFunction::Cars
        | EconomicFunction::Chips
        | EconomicFunction::Copper
        | EconomicFunction::IronOre
        | EconomicFunction::Steel
        | EconomicFunction::Lithium
        | EconomicFunction::Cobalt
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
