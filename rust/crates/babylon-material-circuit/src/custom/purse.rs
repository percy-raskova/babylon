//! The purse of a shared product (C5): what each seller of a household's product sees of its money.
//!
//! An account's money is taken once, at the first market of the product in a moment, and dealt over the
//! product's rows by the posted cost of what each row asks (its need part and its want parts). Each part
//! can so pay the same fraction of its posted cost, and the parts of a product never sum above the purse.

use babylon_kernel::currency::Currency;

use crate::custom::carry::RowFigures;
use crate::custom::shared::{CustomKey, SharedCustom};
use crate::custom::split;
use crate::{MaterialCircuitError, SiteId};

/// What `quantity` units cost at `price`, exactly, as a weight.
///
/// # Errors
/// `Arithmetic` for a price below 0 or a product that does not fit.
pub(crate) fn posted_cost(quantity: u64, price: Currency) -> Result<u128, MaterialCircuitError> {
    let cost = i128::from(quantity)
        .checked_mul(price.micro_units())
        .ok_or(MaterialCircuitError::Arithmetic)?;
    u128::try_from(cost).map_err(|_| MaterialCircuitError::Arithmetic)
}

impl SharedCustom {
    /// Records the posted cost of what each row asks, by key and seller, replacing any earlier figure of the
    /// same row. A row that is not given weighs nothing. Call it once a moment's asks are known, before the
    /// first purse of the moment is taken.
    pub(crate) fn set_asked(
        &mut self,
        asked: impl IntoIterator<Item = ((CustomKey, SiteId), u128)>,
    ) {
        for (row, cost) in asked {
            self.asked.insert(row, cost);
        }
    }

    /// `total` dealt over the key's rows by their posted costs, in seller id order: floors plus largest
    /// remainder, the lower seller id on a tie; all 0 when nothing is asked.
    fn deal(
        &self,
        key: &CustomKey,
        total: u128,
    ) -> Result<Vec<(SiteId, u128)>, MaterialCircuitError> {
        let rows = self
            .rows
            .get(key)
            .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
        let weights: Vec<u128> = rows
            .iter()
            .map(|&(site, _)| self.asked.get(&(*key, site)).copied().unwrap_or(0))
            .collect();
        Ok(rows
            .iter()
            .map(|&(site, _)| site)
            .zip(split::largest_remainder(total, &weights)?)
            .collect())
    }

    fn part_of(parts: &[(SiteId, u128)], seller: SiteId) -> Result<u128, MaterialCircuitError> {
        parts
            .binary_search_by_key(&seller, |&(site, _)| site)
            .map(|at| parts[at].1)
            .map_err(|_| MaterialCircuitError::FinalDemandInvariant)
    }

    /// What the row at `seller` sees of the account's money: its share of the purse and the money the key's
    /// earlier rows did not spend (C6). The first call for a key takes `live`, the account's cash, once as the
    /// purse and deals it; later calls return the row's share. The figure is kept for `pass_on`.
    ///
    /// # Errors
    /// `MarketClearingInvariant` for a key with no share rows, or for a share (with what is carried) above the
    /// live cash (money spent between a product's first and last market); `FinalDemandInvariant` for a seller
    /// that holds no row of the key; `Arithmetic`.
    pub(crate) fn purse(
        &mut self,
        key: &CustomKey,
        seller: SiteId,
        live: Currency,
    ) -> Result<Currency, MaterialCircuitError> {
        if !self.purses.contains_key(key) {
            let taken = u128::try_from(live.micro_units().max(0))
                .map_err(|_| MaterialCircuitError::Arithmetic)?;
            let shares = self.deal(key, taken)?;
            self.purses.insert(*key, shares);
        }
        let parts = self
            .purses
            .get(key)
            .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
        let share = i128::try_from(Self::part_of(parts, seller)?)
            .map_err(|_| MaterialCircuitError::Arithmetic)?;
        let total = self.with_carried_money(key, share)?;
        if total > live.micro_units().max(0) {
            return Err(MaterialCircuitError::MarketClearingInvariant);
        }
        self.row
            .entry(*key)
            .and_modify(|figures| figures.purse = Currency::from_micro_units(total))
            .or_insert(RowFigures {
                purse: Currency::from_micro_units(total),
                reserves: [Currency::from_micro_units(0); 2],
            });
        Ok(Currency::from_micro_units(total))
    }

    /// The purse of `purse` without keeping anything: what the row would see now, for ordering the markets.
    ///
    /// # Errors
    /// As `purse`, except that nothing is refused for being above the live cash.
    pub(crate) fn purse_peek(
        &self,
        key: &CustomKey,
        seller: SiteId,
        live: Currency,
    ) -> Result<Currency, MaterialCircuitError> {
        let share = if let Some(parts) = self.purses.get(key) {
            Self::part_of(parts, seller)?
        } else {
            let taken = u128::try_from(live.micro_units().max(0))
                .map_err(|_| MaterialCircuitError::Arithmetic)?;
            Self::part_of(&self.deal(key, taken)?, seller)?
        };
        let share = i128::try_from(share).map_err(|_| MaterialCircuitError::Arithmetic)?;
        Ok(Currency::from_micro_units(
            self.with_carried_money(key, share)?,
        ))
    }

    fn with_carried_money(
        &self,
        key: &CustomKey,
        share: i128,
    ) -> Result<i128, MaterialCircuitError> {
        let carried = self
            .carries
            .get(key)
            .map_or(0, |carry| carry.money.micro_units());
        share
            .checked_add(carried)
            .ok_or(MaterialCircuitError::Arithmetic)
    }

    /// A want rung's reserve at `seller` for the want of `tier` (2 comfort, 3 luxury; the need's rung has none):
    /// its part of `reserve` and the reserve the key's earlier rows held on that tier (C6). Kept for `pass_on`.
    ///
    /// # Errors
    /// As `reserve_part`; `MarketClearingInvariant` for a tier that is no want's.
    pub(crate) fn rung_reserve(
        &mut self,
        key: &CustomKey,
        seller: SiteId,
        tier: u8,
        reserve: Currency,
    ) -> Result<Currency, MaterialCircuitError> {
        let part = self.reserve_part(key, seller, reserve)?;
        let Some(at) = usize::from(tier).checked_sub(2).filter(|&at| at < 2) else {
            return Ok(part);
        };
        let carried = self
            .carries
            .get(key)
            .map_or(0, |carry| carry.reserves[at].micro_units());
        let total = Currency::from_micro_units(
            part.micro_units()
                .checked_add(carried)
                .ok_or(MaterialCircuitError::Arithmetic)?,
        );
        self.row
            .entry(*key)
            .or_insert(RowFigures {
                purse: Currency::from_micro_units(0),
                reserves: [Currency::from_micro_units(0); 2],
            })
            .reserves[at] = total;
        Ok(total)
    }

    /// A want rung's reserve at `seller`: `reserve` (what is ahead of the want, and the tax) dealt over the
    /// key's rows by the same posted costs, largest remainder in micros.
    ///
    /// # Errors
    /// As `purse`, except that the live cash is not read.
    pub(crate) fn reserve_part(
        &self,
        key: &CustomKey,
        seller: SiteId,
        reserve: Currency,
    ) -> Result<Currency, MaterialCircuitError> {
        let total = u128::try_from(reserve.micro_units().max(0))
            .map_err(|_| MaterialCircuitError::Arithmetic)?;
        let parts = self.deal(key, total)?;
        let part = i128::try_from(Self::part_of(&parts, seller)?)
            .map_err(|_| MaterialCircuitError::Arithmetic)?;
        Ok(Currency::from_micro_units(part))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use babylon_kernel::currency::Currency;

    use super::posted_cost;
    use crate::custom::shared::{CustomKey, SharedCustom};
    use crate::{FinalDemandPrincipalId, GoodId, MaterialCircuitError, SiteId, UnitId};

    const DOLLAR: i128 = 1_000_000;

    fn key() -> CustomKey {
        (
            FinalDemandPrincipalId::from_bytes([9; 32]),
            GoodId::from_bytes([1; 32]),
            UnitId::from_bytes([1; 32]),
        )
    }

    fn site(n: u8) -> SiteId {
        SiteId::from_bytes([n; 32])
    }

    fn micros(n: i128) -> Currency {
        Currency::from_micro_units(n)
    }

    /// A custom of the key with the sellers 1.. and the posted cost of each one's ask.
    fn custom(asks: &[(u64, i128)]) -> SharedCustom {
        let mut custom = SharedCustom {
            rows: BTreeMap::from([(
                key(),
                (1_u8..)
                    .zip(asks)
                    .map(|(n, _)| (site(n), 1))
                    .collect::<Vec<_>>(),
            )]),
            ..SharedCustom::default()
        };
        let costs: Vec<_> = (1_u8..)
            .zip(asks)
            .map(|(n, &(units, price))| {
                (
                    (key(), site(n)),
                    posted_cost(units, micros(price)).expect("the cost fits"),
                )
            })
            .collect();
        custom.set_asked(costs);
        custom
    }

    fn purses(custom: &mut SharedCustom, rows: usize, live: i128) -> Vec<i128> {
        (1_u8..)
            .take(rows)
            .map(|n| {
                custom
                    .purse(&key(), site(n), micros(live))
                    .expect("the purse is dealt")
                    .micro_units()
            })
            .collect()
    }

    #[test]
    fn the_purse_is_dealt_by_posted_cost_not_by_units() {
        // Parts of 6 and 4 units at $10 and $15 cost $60 each: $50 and $50 of $100 (by units, $60 and $40).
        let mut two_prices = custom(&[(6, 10 * DOLLAR), (4, 15 * DOLLAR)]);
        assert_eq!(
            purses(&mut two_prices, 2, 100 * DOLLAR),
            vec![50 * DOLLAR, 50 * DOLLAR]
        );
        // One price: parts of 7 and 3 units share $100 as $70 and $30.
        let mut one_price = custom(&[(7, 10 * DOLLAR), (3, 10 * DOLLAR)]);
        assert_eq!(
            purses(&mut one_price, 2, 100 * DOLLAR),
            vec![70 * DOLLAR, 30 * DOLLAR]
        );
    }

    #[test]
    fn a_micro_left_over_goes_to_the_largest_remainder() {
        // 100 micros over parts of 1 and 2 units: 100 / 3 = 33 r 1 and 200 / 3 = 66 r 2, the micro to the second.
        let mut custom = custom(&[(1, 1), (2, 1)]);
        assert_eq!(purses(&mut custom, 2, 100), vec![33, 67]);
    }

    #[test]
    fn a_remainder_tie_goes_to_the_lower_seller_id() {
        // 100 micros over three equal parts: 33 r 1 each, the spare micro to the first row, site 1.
        let mut custom = custom(&[(1, 1), (1, 1), (1, 1)]);
        assert_eq!(purses(&mut custom, 3, 100), vec![34, 33, 33]);
    }

    #[test]
    fn the_first_call_fixes_the_purse_for_the_later_markets() {
        let mut custom = custom(&[(7, DOLLAR), (3, DOLLAR)]);
        assert_eq!(custom.purse(&key(), site(1), micros(100)), Ok(micros(70)));
        // The first market spent 40 of its 70: the live cash is 60, the second seller still sees 30.
        assert_eq!(custom.purse(&key(), site(2), micros(60)), Ok(micros(30)));
        // Money spent outside the product's markets leaves the share above the live cash: refused.
        let mut spent = self::custom(&[(7, DOLLAR), (3, DOLLAR)]);
        assert_eq!(spent.purse(&key(), site(1), micros(100)), Ok(micros(70)));
        assert_eq!(
            spent.purse(&key(), site(2), micros(20)),
            Err(MaterialCircuitError::MarketClearingInvariant)
        );
    }

    #[test]
    fn a_reserve_is_dealt_by_the_same_costs() {
        let custom = custom(&[(7, DOLLAR), (3, DOLLAR)]);
        assert_eq!(
            custom.reserve_part(&key(), site(1), micros(10 * DOLLAR)),
            Ok(micros(7 * DOLLAR))
        );
        assert_eq!(
            custom.reserve_part(&key(), site(2), micros(10 * DOLLAR)),
            Ok(micros(3 * DOLLAR))
        );
    }

    #[test]
    fn an_account_that_asks_nothing_sees_no_purse() {
        let mut custom = custom(&[(0, DOLLAR), (0, DOLLAR)]);
        assert_eq!(purses(&mut custom, 2, 100 * DOLLAR), vec![0, 0]);
    }

    #[test]
    fn a_key_without_rows_or_a_stranger_seller_is_refused() {
        let mut custom = custom(&[(1, DOLLAR)]);
        let other = (key().0, GoodId::from_bytes([2; 32]), key().2);
        assert_eq!(
            custom.purse(&other, site(1), micros(5)),
            Err(MaterialCircuitError::MarketClearingInvariant)
        );
        assert_eq!(
            custom.purse(&key(), site(7), micros(5)),
            Err(MaterialCircuitError::FinalDemandInvariant)
        );
    }

    #[test]
    fn the_parts_never_spend_more_than_the_purse() {
        // Two to four rows, units 0, 1, 2 and 5 and posted prices 1, 3 and 7, purses over a small range: the shares of a
        // product sum to the purse exactly, and a market never spends above its share.
        let units = [0_u64, 1, 2, 5];
        let prices = [1_i128, 3, 7];
        let purses_of = [0_i128, 1, 99, 1_000, 123_457];
        for rows in 2..=4_usize {
            for seed in 0..64_usize {
                let asks: Vec<(u64, i128)> = (0..rows)
                    .map(|row| {
                        (
                            units[(seed >> (2 * row)) % units.len()],
                            prices[(seed + row) % prices.len()],
                        )
                    })
                    .collect();
                for &live in &purses_of {
                    let mut custom = custom(&asks);
                    let shares = purses(&mut custom, rows, live);
                    let asked_any = asks.iter().any(|&(units, _)| units > 0);
                    let sum: i128 = shares.iter().sum();
                    assert_eq!(sum, if asked_any { live } else { 0 }, "{asks:?} {live}");
                    // Each market spends no more than its share, whole units at its price.
                    let mut cash = live;
                    for (index, &(units, price)) in asks.iter().enumerate() {
                        let share = shares[index];
                        let afford = if price > 0 { share / price } else { 0 };
                        let bought = afford.min(i128::from(units));
                        cash -= bought * price;
                        assert!(cash >= 0, "{asks:?} {live}");
                    }
                }
            }
        }
    }
}
