//! Who a workplace's owners' money goes to where a rule keeps it in its place (ADR392 B13).
//!
//! A region abroad that breaks away pays nobody outside it. Its workplaces go on declaring what they did, and
//! what fell to owners elsewhere now falls to the households that work in them. Nobody's claim is struck out: once
//! the place is open again the owners are paid as before.
use super::model::InstitutionLocation;
use crate::{AccountId, EmploymentTerms, FinalDemandPrincipal, OwnershipClaim, SiteId};
use babylon_kernel::economic_location::EconomicLocation;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

/// The workplaces that pay no owner elsewhere this period, each with its place and the households that work at it,
/// and who is in those places. The circuit holds no workplace's own place: a workplace is where the households
/// that work at it live, which is so of every workplace abroad.
pub(super) struct Kept {
    workplaces: BTreeMap<SiteId, (EconomicLocation, BTreeSet<AccountId>)>,
    there: BTreeMap<AccountId, EconomicLocation>,
}

impl Kept {
    /// Read the workplaces of `places`. Without places it reads nothing.
    pub(super) fn read(
        places: &[EconomicLocation],
        households: &[FinalDemandPrincipal],
        (institutions, employment): (&[InstitutionLocation], &[EmploymentTerms]),
    ) -> Self {
        let mut kept = Self {
            workplaces: BTreeMap::new(),
            there: BTreeMap::new(),
        };
        if places.is_empty() {
            return kept;
        }
        kept.there = households
            .iter()
            .map(|row| (AccountId::Household(row.id), row.location))
            .chain(institutions.iter().map(|row| (row.account, row.location)))
            .filter(|(_, at)| places.contains(at))
            .collect();
        for terms in employment {
            let worker = AccountId::Household(terms.payee);
            if let Some(&place) = kept.there.get(&worker) {
                let (_, workers) = kept
                    .workplaces
                    .entry(terms.site_id)
                    .or_insert_with(|| (place, BTreeSet::new()));
                workers.insert(worker);
            }
        }
        kept
    }

    /// One issuer's claims as they are paid this period, by beneficiary. They are the claims as they stand unless
    /// the workplace is kept; then each claim held elsewhere passes to the households that work at it, share for
    /// share. A workplace that nobody works at keeps its claims as they stand.
    pub(super) fn entitled<'a>(
        &self,
        issuer: SiteId,
        claims: &'a [OwnershipClaim],
    ) -> Cow<'a, [OwnershipClaim]> {
        let Some((place, workers)) = self.workplaces.get(&issuer) else {
            return Cow::Borrowed(claims);
        };
        let mut paid = BTreeMap::new();
        let mut elsewhere = 0_u64;
        for claim in claims {
            if self.there.get(&claim.beneficiary) == Some(place) {
                *paid.entry(claim.beneficiary).or_insert(0_u64) += claim.shares;
            } else {
                // The shares of an issuer were admitted as one sum that fits.
                elsewhere += claim.shares;
            }
        }
        let count = workers.len() as u64;
        for (&worker, index) in workers.iter().zip(0_u64..) {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FinalDemandPrincipalId, LaborCompensation, StaffingMemberId, UnitId};
    use babylon_kernel::currency::Currency;
    use babylon_kernel::economic_location::ForeignCounterpart;

    const SITE: SiteId = SiteId::from_bytes([1; 32]);
    const MEXICO: EconomicLocation = EconomicLocation::Foreign(ForeignCounterpart::Mexico);
    const JAPAN: EconomicLocation = EconomicLocation::Foreign(ForeignCounterpart::Japan);

    const fn household(tag: u8) -> AccountId {
        AccountId::Household(FinalDemandPrincipalId::from_bytes([tag; 32]))
    }

    /// A workplace in Mexico. Household 2 owns part of it there, 3 and 4 work in it, 5 owns part of it from Japan.
    /// As in the game, only the households have a place here: no table says where a workplace is.
    fn world(workers: &[u8]) -> (Vec<FinalDemandPrincipal>, Vec<EmploymentTerms>) {
        let households = [(2, MEXICO), (3, MEXICO), (4, MEXICO), (5, JAPAN)]
            .map(|(tag, location)| FinalDemandPrincipal {
                id: FinalDemandPrincipalId::from_bytes([tag; 32]),
                location,
            })
            .to_vec();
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
        (households, employment)
    }

    fn paid(workers: &[u8], kept_at: &[EconomicLocation]) -> Vec<(AccountId, u64)> {
        let (households, employment) = world(workers);
        let claims = [(2, 7_000), (5, 3_001)].map(|(tag, shares)| OwnershipClaim {
            issuer_site_id: SITE,
            beneficiary: household(tag),
            shares,
        });
        Kept::read(kept_at, &households, (&[], &employment))
            .entitled(SITE, &claims)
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
