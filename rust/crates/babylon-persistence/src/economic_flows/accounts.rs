//! Foundation-bound geography of operating and financial principals.
use super::model::FlowResult;
use super::{CountyInternalPoint, EconomicFlowError, FlowAccount};
use crate::economic_catalog::{CapturedEconomicCatalog, EconomicOpening, EconomicSourceView};
use crate::economic_content::EconomicContentAdmission;
use crate::michigan_economy;
use crate::national_economy::companies::CompanyKey;
use crate::national_economy::grain::{
    CatchmentId, ContributionDestination, FinancialDomainId, NationalGenerationWitness,
};
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::{AccountId, CircuitAccounting};
use babylon_tick::material_world::MaterialWorldRegister;
use std::collections::{BTreeMap, BTreeSet};

/// Where each principal of a campaign's founding stands, and what it is. The founding never changes, so one reading
/// of it serves every period.
#[derive(Clone, Debug)]
pub(crate) struct AccountGeography {
    locations: BTreeMap<AccountId, EconomicLocation>,
    functions: BTreeMap<AccountId, EconomicFunction>,
    companies: BTreeMap<AccountId, CompanyKey>,
    membership: BTreeMap<AccountId, (CatchmentId, EconomicLocation)>,
    points: BTreeMap<EconomicLocation, CountyInternalPoint>,
}

impl AccountGeography {
    /// # Errors
    /// Refuses a principal with two places and a place outside the captured counties.
    pub(crate) fn of(catalog: &CapturedEconomicCatalog) -> FlowResult<Self> {
        let view = catalog.view();
        let opening = view.opening;
        let locations = account_locations(opening)?;
        let functions = opening
            .sites
            .iter()
            .map(|row| (AccountId::Site(row.site_id), row.function))
            .chain(
                catalog
                    .national_companies()
                    .into_iter()
                    .flat_map(|c| &c.companies)
                    .map(|r| (AccountId::Company(r.key.id()), r.key.function)),
            )
            .collect();
        let companies = catalog
            .national_companies()
            .into_iter()
            .flat_map(|roster| {
                roster
                    .members
                    .iter()
                    .map(|r| (AccountId::Site(r.site), r.company))
                    .chain(
                        roster
                            .companies
                            .iter()
                            .map(|r| (AccountId::Company(r.key.id()), r.key)),
                    )
            })
            .collect();
        let membership = catalog
            .national_generation()
            .map(catchments)
            .transpose()?
            .unwrap_or_default();
        let mut points = BTreeMap::new();
        if let EconomicSourceView::National { counties, .. } = view.sources {
            for &location in locations.values() {
                let EconomicLocation::County(county) = location else {
                    continue;
                };
                if points.contains_key(&location) {
                    continue;
                }
                let anchor = counties
                    .county(county.geoid())
                    .map_err(|_| EconomicFlowError::AccountGeographyMismatch)?
                    .internal_point();
                points.insert(
                    location,
                    CountyInternalPoint {
                        longitude: anchor.longitude().to_owned(),
                        latitude: anchor.latitude().to_owned(),
                    },
                );
            }
        }
        Ok(Self {
            locations,
            functions,
            companies,
            membership,
            points,
        })
    }

    /// Captured geography can also describe physical work sites without a monetary book.
    /// # Errors
    /// Refuses a represented account whose place isn't its catchment's hub.
    pub(crate) fn account(&self, account: AccountId) -> FlowResult<FlowAccount> {
        let location = self.locations.get(&account).copied();
        let catchment = match self.membership.get(&account) {
            Some(&(_, hub)) if location != Some(hub) => {
                return Err(EconomicFlowError::AccountGeographyMismatch)
            }
            found => found.map(|&(id, _)| id),
        };
        Ok(FlowAccount {
            company: self.companies.get(&account).copied(),
            account: account.into(),
            location: location.map(|key| key.to_string()),
            industry: self
                .functions
                .get(&account)
                .map(|value| value.source_key().to_owned()),
            catchment: catchment
                .map(|id| format!("catchment:{}", michigan_economy::digest_hex(&id.0))),
            county_internal_point: location.and_then(|key| self.points.get(&key).cloned()),
        })
    }
}

/// What every period's payments read of the founding: who holds cash, and where. No cash books where the campaign
/// keeps only physical ones.
#[derive(Clone, Debug)]
pub(crate) struct FoundingAccounts {
    pub(crate) geography: AccountGeography,
    pub(super) cash: Option<BTreeSet<AccountId>>,
}

impl FoundingAccounts {
    /// # Errors
    /// Refuses a founding without an economic catalog, and what [`AccountGeography::of`] refuses.
    pub(crate) fn of(foundation: &EconomicContentAdmission) -> FlowResult<Self> {
        Self::of_parts(
            foundation
                .foundation()
                .graph_foundation()
                .content_bundle()
                .economic_catalog()
                .ok_or(EconomicFlowError::MonetaryBookMismatch)?,
            foundation.initial_register(),
        )
    }

    pub(crate) fn of_parts(
        catalog: &CapturedEconomicCatalog,
        opening: &MaterialWorldRegister,
    ) -> FlowResult<Self> {
        let cash = match &opening.state().accounting {
            CircuitAccounting::Monetary(economy) => {
                Some(economy.book.cash_accounts().map(|(&id, _)| id).collect())
            }
            CircuitAccounting::PhysicalControl => None,
        };
        Ok(Self {
            geography: AccountGeography::of(catalog)?,
            cash,
        })
    }
}

fn account_locations(
    opening: &EconomicOpening,
) -> FlowResult<BTreeMap<AccountId, EconomicLocation>> {
    let mut locations = BTreeMap::new();
    let rows = opening
        .sites
        .iter()
        .map(|site| (AccountId::Site(site.site_id), site.location))
        .chain(opening.households.iter().map(|household| {
            (
                AccountId::Household(household.principal_id),
                household.location,
            )
        }))
        .chain(
            opening
                .orders
                .principals
                .iter()
                .map(|row| (AccountId::Household(row.id), row.location)),
        )
        .chain(
            opening
                .institutions
                .locations
                .iter()
                .map(|row| (row.account, row.location)),
        );
    for (account, location) in rows {
        if locations
            .insert(account, location)
            .is_some_and(|previous| previous != location)
        {
            return Err(EconomicFlowError::AccountGeographyMismatch);
        }
    }
    Ok(locations)
}

/// Resolve representative memberships through their captured destination identities.
/// Source counties identify the membership evidence; only the captured hub locates the account.
fn catchments(
    witness: &NationalGenerationWitness,
) -> FlowResult<BTreeMap<AccountId, (CatchmentId, EconomicLocation)>> {
    let hubs: BTreeMap<_, _> = witness
        .catchments
        .iter()
        .map(|row| (row.id, row.key.hub))
        .collect();
    let mut counties = BTreeMap::new();
    let mut accounts = BTreeMap::new();
    for row in &witness.counties {
        let group = match row.destination {
            ContributionDestination::Detailed(_) => None,
            ContributionDestination::Representative {
                catchment,
                position,
            } => {
                let hub = *hubs
                    .get(&catchment)
                    .ok_or(EconomicFlowError::AccountGeographyMismatch)?;
                let location = EconomicLocation::domestic_county(hub)
                    .map_err(|_| EconomicFlowError::AccountGeographyMismatch)?;
                let domain = FinancialDomainId {
                    location,
                    representative: Some((catchment, position)),
                };
                accounts.insert(
                    AccountId::Public(domain.public_account()),
                    (catchment, location),
                );
                Some((catchment, location))
            }
        };
        counties.insert(row.controls.county, group);
    }
    let destinations = witness
        .source_incidence
        .iter()
        .map(|r| (AccountId::Site(r.destination_site), r.source_county))
        .chain(
            witness
                .household_incidence
                .iter()
                .map(|r| (AccountId::Household(r.destination), r.county)),
        );
    for (account, source_county) in destinations {
        add_destination(&mut accounts, &counties, account, source_county)?;
    }
    Ok(accounts)
}

fn add_destination(
    accounts: &mut BTreeMap<AccountId, (CatchmentId, EconomicLocation)>,
    counties: &BTreeMap<CountyGeoid, Option<(CatchmentId, EconomicLocation)>>,
    account: AccountId,
    source_county: CountyGeoid,
) -> FlowResult<()> {
    if let Some(&group) = counties
        .get(&source_county)
        .ok_or(EconomicFlowError::AccountGeographyMismatch)?
        .as_ref()
    {
        if accounts
            .insert(account, group)
            .is_some_and(|old| old != group)
        {
            return Err(EconomicFlowError::AccountGeographyMismatch);
        }
    }
    Ok(())
}
