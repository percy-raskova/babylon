//! Which plants stand behind each line, and what a line's shares cost over its plants.

use super::model::{ShareLineId, ShareMarketTerms};
use crate::financial::{self, Result};
use crate::{AccountId, MaterialCircuitError, OwnershipClaim, SiteId};
use babylon_kernel::currency::Currency;
use std::collections::BTreeMap;

/// The part of a plant that belongs to a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinePlant {
    pub site: SiteId,
    /// The line's shares.
    pub shares: u64,
    /// The plant's shares in all.
    pub of: u64,
}

impl LinePlant {
    /// The line's part of an amount of the plant's, of either sign, the fraction dropped.
    ///
    /// # Errors
    /// `Arithmetic` for a figure that does not fit.
    pub fn of_amount(self, amount: Currency) -> Result<Currency> {
        amount
            .micro_units()
            .checked_mul(i128::from(self.shares))
            .and_then(|product| product.checked_div(i128::from(self.of)))
            .map(Currency::from_micro_units)
            .ok_or(MaterialCircuitError::Arithmetic)
    }
}

/// The plants of every line in line order: each company's by its claims on them and each region's by the terms.
///
/// # Errors
/// `Arithmetic` for shares that do not fit.
pub fn line_plants(
    terms: &ShareMarketTerms,
    ownership: &[OwnershipClaim],
) -> Result<BTreeMap<ShareLineId, Vec<LinePlant>>> {
    let mut of = BTreeMap::<SiteId, u64>::new();
    for claim in ownership {
        let total = of.entry(claim.issuer_site_id).or_default();
        *total = total
            .checked_add(claim.shares)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    let mut plants = BTreeMap::<ShareLineId, Vec<LinePlant>>::new();
    for claim in ownership {
        if let AccountId::Company(company) = claim.beneficiary {
            plants
                .entry(ShareLineId::Company(company))
                .or_default()
                .push(LinePlant {
                    site: claim.issuer_site_id,
                    shares: claim.shares,
                    of: of[&claim.issuer_site_id],
                });
        }
    }
    for region in &terms.plants_abroad {
        plants.insert(
            ShareLineId::PlantsAbroad(region.lane),
            region
                .plants
                .iter()
                .map(|plant| LinePlant {
                    site: plant.site,
                    shares: plant.shares,
                    of: plant.of,
                })
                .collect(),
        );
    }
    Ok(plants)
}

/// A line's price over its plants, each by what the line has on the plant's books; a plant that owes more than it
/// owns counts for nothing, and where every plant does, all count alike. The parts sum to the price.
///
/// # Errors
/// `Arithmetic` for a figure that does not fit.
pub fn price_over_plants(price: Currency, books: &[Currency]) -> Result<Vec<Currency>> {
    let mut weights: Vec<i128> = books
        .iter()
        .map(|book| (*book).max(financial::zero()).micro_units())
        .collect();
    if weights.iter().all(|weight| *weight == 0) {
        weights.fill(1);
    }
    let whole = weights
        .iter()
        .try_fold(0_i128, |sum, weight| sum.checked_add(*weight))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let (mut upto, mut given) = (0_i128, 0_i128);
    weights
        .into_iter()
        .map(|weight| {
            upto += weight;
            let reached = price
                .micro_units()
                .checked_mul(upto)
                .and_then(|product| product.checked_div(whole))
                .ok_or(MaterialCircuitError::Arithmetic)?;
            let part = reached - given;
            given = reached;
            Ok(Currency::from_micro_units(part))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::price_over_plants;
    use babylon_kernel::currency::Currency;

    fn over(price: i128, books: &[i128]) -> Vec<i128> {
        let books: Vec<_> = books
            .iter()
            .copied()
            .map(Currency::from_micro_units)
            .collect();
        price_over_plants(Currency::from_micro_units(price), &books)
            .expect("small figures")
            .into_iter()
            .map(Currency::micro_units)
            .collect()
    }

    #[test]
    fn a_price_lies_over_the_plants_as_their_books_do_and_none_of_it_is_lost() {
        assert_eq!(over(100, &[1, 1, 1]), [33, 33, 34]);
        assert_eq!(over(90, &[20, -5, 10]), [60, 0, 30]);
    }

    #[test]
    fn plants_that_all_owe_more_than_they_own_share_the_price_alike() {
        assert_eq!(over(10, &[-4, 0]), [5, 5]);
    }
}
