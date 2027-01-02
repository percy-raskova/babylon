//! Derived solely at national admission from the authenticated economic opening.
//! The replayed cohort rows own counts. The fund never owns a place's residents.
use super::Result;
use crate::{
    AccountId, FinalDemandPrincipalId, FinancialInstitutions, HouseholdCohort,
    MaterialCircuitError, PublicAccountId, PublicAllocation, PublicSpendingRule,
    PublicTransferTreatment, SiteId, TaxBasis,
};
use babylon_kernel::economic_identity::QcewOwnership as Owner;
use babylon_kernel::economic_location::EconomicLocation as Location;
use babylon_kernel::geography::CountyGeoid;
use std::collections::{BTreeMap, BTreeSet};
use MaterialCircuitError::{Arithmetic, FinancialInvariant as Invalid};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrantOrigin {
    pub payer: PublicAccountId,
    pub site: SiteId,
    pub owner: Owner,
    pub place: CountyGeoid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrantPopulation {
    pub account: PublicAccountId,
    pub place: CountyGeoid,
    pub persons: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantOpening {
    pub fund: PublicAccountId,
    parts: Vec<(PublicAccountId, CountyGeoid)>,
    // Canonical cohort order. Foreign accounts and dependencies occupy no domestic part.
    members: Vec<(FinalDemandPrincipalId, Option<usize>)>,
    // Returns follow the local body that paid the office operating grant.
    origins: BTreeMap<SiteId, GrantOrigin>,
}

impl GrantOpening {
    /// The national builder writes exactly one local tax row per payer, even at rate zero.
    /// A second, optional fund row is never another local affiliation.
    ///
    /// # Errors
    /// A missing fund, ambiguous affiliation, or grant whose source cannot be established.
    /// The catalog has already admitted unique site seeds and household identifiers.
    pub fn capture(
        fund: PublicAccountId,
        financial: &FinancialInstitutions,
        households: impl IntoIterator<Item = (FinalDemandPrincipalId, Location)>,
        sites: impl IntoIterator<Item = (SiteId, Location, Option<Owner>)>,
    ) -> Result<Self> {
        let places = places(fund, financial)?;
        // A municipal office shares its county's residents. It has no
        // separate claim on a state pool.
        let municipal: BTreeSet<_> = financial
            .public_allocations
            .iter()
            .filter_map(PublicAllocation::municipal_recipient)
            .collect();
        let parts: Vec<_> = places
            .iter()
            .filter_map(|(&a, &p)| match p {
                Location::County(c) if a != fund && !municipal.contains(&a) => Some((a, c.geoid())),
                _ => None,
            })
            .collect();
        let mut homes = BTreeMap::new();
        let mut offices = BTreeMap::new();
        for tax in financial
            .taxes
            .iter()
            .filter(|r| r.public_recipient != fund)
        {
            let target = tax.public_recipient;
            let duplicate = match (tax.payer, tax.basis) {
                (AccountId::Household(id), TaxBasis::WageIncome) => homes.insert(id, target),
                (AccountId::Site(id), TaxBasis::PositiveOperatingIncome) => {
                    offices.insert(id, target)
                }
                _ => None,
            };
            if duplicate.is_some() {
                return Err(Invalid);
            }
        }
        let mut members = Vec::with_capacity(homes.len());
        for (id, location) in households {
            let target = homes.remove(&id).ok_or(Invalid)?;
            if places.get(&target) != Some(&location) {
                return Err(Invalid);
            }
            let index = if matches!(location, Location::County(_)) {
                Some(
                    parts
                        .binary_search_by_key(&target, |p| p.0)
                        .map_err(|_| Invalid)?,
                )
            } else {
                None
            };
            members.push((id, index));
        }
        if !homes.is_empty() {
            return Err(Invalid);
        }
        members.sort_unstable_by_key(|p| p.0);
        let origins = origins(fund, financial, &places, &offices, sites)?;
        Ok(Self {
            fund,
            parts,
            members,
            origins,
        })
    }

    /// Whether `account` is a place in the country. The fund, a region abroad, a dependency and a municipal office
    /// are not.
    #[must_use]
    pub(super) fn is_domestic(&self, account: PublicAccountId) -> bool {
        self.parts
            .binary_search_by_key(&account, |&(part, _)| part)
            .is_ok()
    }

    /// Only the place-financed portion of a state or federal office is eligible.
    #[must_use]
    pub fn origin(
        &self,
        payer: PublicAccountId,
        recipient: AccountId,
        treatment: PublicTransferTreatment,
    ) -> Option<GrantOrigin> {
        let (AccountId::Site(site), PublicTransferTreatment::ProviderOperatingGrant) =
            (recipient, treatment)
        else {
            return None;
        };
        self.origins
            .get(&site)
            .copied()
            .filter(|o| o.payer == payer)
    }

    /// One linear pass over the canonical opening of this period, before lifecycle advances.
    /// Every stored cohort, including a zero-person cohort, must still be present exactly once.
    ///
    /// # Errors
    /// An unexpected cohort roster or a per-account sum too large for the person count.
    pub fn populations(&self, cohorts: &[HouseholdCohort]) -> Result<Vec<GrantPopulation>> {
        if cohorts.len() != self.members.len() {
            return Err(Invalid);
        }
        let mut rows: Vec<_> = self
            .parts
            .iter()
            .map(|&(account, place)| GrantPopulation {
                account,
                place,
                persons: 0,
            })
            .collect();
        for (cohort, &(id, part)) in cohorts.iter().zip(&self.members) {
            if cohort.principal_id != id {
                return Err(Invalid);
            }
            if let Some(index) = part {
                let count = &mut rows[index].persons;
                *count = count.checked_add(cohort.persons).ok_or(Arithmetic)?;
            }
        }
        Ok(rows)
    }
}

fn places(
    fund: PublicAccountId,
    financial: &FinancialInstitutions,
) -> Result<BTreeMap<PublicAccountId, Location>> {
    let mut places = BTreeMap::new();
    for row in &financial.locations {
        if let AccountId::Public(account) = row.account {
            if places.insert(account, row.location).is_some() {
                return Err(Invalid);
            }
        }
    }
    let mut budgets = BTreeMap::new();
    for b in &financial.public_budgets {
        if budgets.insert(b.public_account, b.rule).is_some() {
            return Err(Invalid);
        }
    }
    if !matches!(places.get(&fund), Some(Location::County(_)))
        || budgets.get(&fund) != Some(&PublicSpendingRule::CashInProportion)
    {
        return Err(Invalid);
    }
    for (&part, &location) in &places {
        if part != fund
            && matches!(location, Location::County(_))
            && budgets.get(&part) != Some(&PublicSpendingRule::CappedInOrder)
        {
            return Err(Invalid);
        }
    }
    Ok(places)
}

fn origins(
    fund: PublicAccountId,
    financial: &FinancialInstitutions,
    places: &BTreeMap<PublicAccountId, Location>,
    offices: &BTreeMap<SiteId, PublicAccountId>,
    sites: impl IntoIterator<Item = (SiteId, Location, Option<Owner>)>,
) -> Result<BTreeMap<SiteId, GrantOrigin>> {
    let mut grants = BTreeMap::new();
    for row in &financial.public_allocations {
        let payer = row.public_account;
        if payer == fund || row.treatment != PublicTransferTreatment::ProviderOperatingGrant {
            continue;
        }
        let AccountId::Site(site) = row.recipient else {
            return Err(Invalid);
        };
        if grants.insert(site, payer).is_some() {
            return Err(Invalid);
        }
    }
    let mut origins = BTreeMap::new();
    for (site, location, owner) in sites {
        let Some(payer) = grants.remove(&site) else {
            continue;
        };
        let tax_office = *offices.get(&site).ok_or(Invalid)?;
        if payer != tax_office
            && (owner != Some(Owner::LocalGovernment)
                || financial.city_office(tax_office) != Some(payer)
                || places.get(&tax_office) != Some(&location))
        {
            return Err(Invalid);
        }
        if places.get(&payer) != Some(&location) {
            return Err(Invalid);
        }
        let Location::County(county) = location else {
            continue;
        };
        match owner {
            Some(owner @ (Owner::StateGovernment | Owner::FederalGovernment)) => {
                origins.insert(
                    site,
                    GrantOrigin {
                        payer,
                        site,
                        owner,
                        place: county.geoid(),
                    },
                );
            }
            Some(Owner::LocalGovernment) => {}
            Some(Owner::Private) | None => return Err(Invalid),
        }
    }
    if !grants.is_empty() {
        return Err(Invalid);
    }
    Ok(origins)
}
