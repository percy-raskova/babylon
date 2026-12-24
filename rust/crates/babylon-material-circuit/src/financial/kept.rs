//! Who a workplace's owners' money goes to where a rule keeps it in its place (ADR392 B13).
//!
//! A region abroad that breaks away pays nobody outside it. Its workplaces go on declaring what they did, and
//! what fell to owners elsewhere now falls to the households that work in them. Nobody's claim is struck out: once
//! the place is open again the owners are paid as before.
use crate::{AccountId, EmploymentTerms, InstitutionLocation, OwnershipClaim};
use babylon_kernel::economic_location::EconomicLocation;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

/// One issuer's claims as they are paid this period, by beneficiary. They are the claims as they stand unless the
/// workplace is in a place of `kept_at`; there each claim held elsewhere passes to the households that work at it,
/// share for share. A workplace that nobody works at keeps its claims as they stand.
pub(super) fn entitled<'a>(
    (locations, employment): (&[InstitutionLocation], &[EmploymentTerms]),
    kept_at: &[EconomicLocation],
    claims: &'a [OwnershipClaim],
) -> Cow<'a, [OwnershipClaim]> {
    let Some(first) = claims.first().filter(|_| !kept_at.is_empty()) else {
        return Cow::Borrowed(claims);
    };
    let issuer = first.issuer_site_id;
    let Some(place) =
        place_of(locations, AccountId::Site(issuer)).filter(|at| kept_at.contains(at))
    else {
        return Cow::Borrowed(claims);
    };
    let workers: BTreeSet<_> = employment
        .iter()
        .filter(|terms| terms.site_id == issuer)
        .map(|terms| AccountId::Household(terms.payee))
        .collect();
    let count = workers.len() as u64;
    if count == 0 {
        return Cow::Borrowed(claims);
    }
    let mut paid = BTreeMap::new();
    let mut elsewhere = 0_u64;
    for claim in claims {
        if place_of(locations, claim.beneficiary) == Some(place) {
            *paid.entry(claim.beneficiary).or_insert(0_u64) += claim.shares;
        } else {
            // The shares of an issuer were admitted as one sum that fits.
            elsewhere += claim.shares;
        }
    }
    for (worker, index) in workers.into_iter().zip(0_u64..) {
        let shares = elsewhere / count + u64::from(index < elsewhere % count);
        if shares > 0 {
            *paid.entry(worker).or_insert(0) += shares;
        }
    }
    paid.into_iter()
        .map(|(beneficiary, shares)| OwnershipClaim {
            issuer_site_id: issuer,
            beneficiary,
            shares,
        })
        .collect()
}

/// Where an account is. A company has no place of its own.
fn place_of(rows: &[InstitutionLocation], account: AccountId) -> Option<EconomicLocation> {
    rows.binary_search_by_key(&account, |row| row.account)
        .ok()
        .map(|index| rows[index].location)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FinalDemandPrincipalId, LaborCompensation, SiteId, StaffingMemberId, UnitId};
    use babylon_kernel::currency::Currency;
    use babylon_kernel::economic_location::ForeignCounterpart;

    const SITE: SiteId = SiteId::from_bytes([1; 32]);
    const MEXICO: EconomicLocation = EconomicLocation::Foreign(ForeignCounterpart::Mexico);
    const JAPAN: EconomicLocation = EconomicLocation::Foreign(ForeignCounterpart::Japan);

    const fn household(tag: u8) -> AccountId {
        AccountId::Household(FinalDemandPrincipalId::from_bytes([tag; 32]))
    }

    /// A workplace in Mexico. Household 2 owns part of it there, 3 and 4 work in it, 5 owns part of it from Japan.
    fn world(workers: &[u8]) -> (Vec<InstitutionLocation>, Vec<EmploymentTerms>) {
        let mut locations: Vec<_> = [2, 3, 4]
            .map(household)
            .into_iter()
            .chain([AccountId::Site(SITE)])
            .map(|account| (account, MEXICO))
            .chain([(household(5), JAPAN)])
            .map(|(account, location)| InstitutionLocation { account, location })
            .collect();
        locations.sort_unstable_by_key(|row| row.account);
        let employment = workers
            .iter()
            .map(|&tag| EmploymentTerms {
                member_id: StaffingMemberId::from_bytes([tag; 32]),
                site_id: SITE,
                unit_id: UnitId::from_bytes([9; 32]),
                payee: FinalDemandPrincipalId::from_bytes([tag; 32]),
                compensation: LaborCompensation::Wage(Currency::from_micro_units(1)),
            })
            .collect();
        (locations, employment)
    }

    fn paid(workers: &[u8], kept_at: &[EconomicLocation]) -> Vec<(AccountId, u64)> {
        let (locations, employment) = world(workers);
        let claims = [(2, 7_000), (5, 3_001)].map(|(tag, shares)| OwnershipClaim {
            issuer_site_id: SITE,
            beneficiary: household(tag),
            shares,
        });
        entitled((&locations, &employment), kept_at, &claims)
            .iter()
            .map(|claim| (claim.beneficiary, claim.shares))
            .collect()
    }

    #[test]
    fn what_fell_to_owners_elsewhere_falls_to_those_who_work_there() {
        let open = vec![(household(2), 7_000), (household(5), 3_001)];
        assert_eq!(paid(&[3, 4], &[]), open);
        assert_eq!(paid(&[3, 4], &[JAPAN]), open, "another place is kept");
        assert_eq!(
            paid(&[3, 4], &[MEXICO]),
            [
                (household(2), 7_000),
                (household(3), 1_501),
                (household(4), 1_500)
            ],
            "every share is still paid"
        );
        assert_eq!(
            paid(&[2], &[MEXICO]),
            [(household(2), 10_001)],
            "an owner who works there has both"
        );
        assert_eq!(paid(&[], &[MEXICO]), open, "nobody works there");
    }
}
