//! What a seller could not serve moves on (C6).
//!
//! A product's markets clear one after another and a market cannot clear twice, so what one seller of a
//! household could not serve is carried to the household's next seller of the same product, in the same
//! period. A product's short markets clear first (the largest shortage first, ties to the lower seller id),
//! so that what the last seller could not serve is not stranded. Carried units are admitted only into the room
//! a market has left after its own asks, so a carry never makes a market short.
//!
//! The ledger lives in `SharedCustom` and is open only while one product's run of markets is walked: it holds,
//! by account's product, what waits for the next row (units of the need and of each want tier, the money the
//! earlier rows did not spend and the reserves of their want rungs), where the waiting units came from (so that
//! each unit is counted once in the household's own list), and the units moved into a service need request.

use babylon_kernel::currency::Currency;

use crate::custom::shared::{CustomKey, SharedCustom};
use crate::custom::split;
use crate::{MaterialCircuitError, OrderId, SiteId};

/// What the earlier rows of a household's product could not serve, on its way to the next row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Carry {
    /// Units of the need.
    pub(crate) need: u64,
    /// Units of the comfort and of the luxury.
    pub(crate) wants: [u64; 2],
    /// The money of the purse that the earlier rows did not spend.
    pub(crate) money: Currency,
    /// The reserve parts of the comfort rung and of the luxury rung, which the next row's rungs add to their own.
    pub(crate) reserves: [Currency; 2],
}

impl Default for Carry {
    fn default() -> Self {
        let none = Currency::from_micro_units(0);
        Self {
            need: 0,
            wants: [0; 2],
            money: none,
            reserves: [none; 2],
        }
    }
}

impl Carry {
    /// Units by tier: the need, the comfort, the luxury.
    pub(crate) fn units(&self) -> [u64; 3] {
        [self.need, self.wants[0], self.wants[1]]
    }

    /// Whether any unit waits.
    pub(crate) fn has_units(&self) -> bool {
        self.units().iter().any(|&units| units > 0)
    }
}

/// What a row saw of the account's money and of its want rungs' reserves while it cleared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RowFigures {
    pub(super) purse: Currency,
    pub(super) reserves: [Currency; 2],
}

/// The order in which a run of markets clears: the largest shortage first, ties to the lower seller id. The
/// result holds indices into `shortages`, each a seller's site and its shortage (asks less supply, signed).
#[must_use]
pub(crate) fn clearing_order(shortages: &[(SiteId, i128)]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..shortages.len()).collect();
    order.sort_by_key(|&at| (std::cmp::Reverse(shortages[at].1), shortages[at].0));
    order
}

/// The room a market has for carried units: what it can supply less its own asks, at least 0.
#[must_use]
pub(crate) fn room_left(supply: u64, own_asks: u64) -> u64 {
    supply.saturating_sub(own_asks)
}

/// `room` dealt over the accounts' carried units (need, comfort, luxury), tier by tier: the need of every
/// account first, then the comfort, then the luxury. Inside a tier a market short of room deals it by the
/// carried units, floors plus largest remainder, ties to the lower account (`carried` is in account order);
/// a tier that fits is taken whole. Nobody takes more than it carries.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(crate) fn deal_room(
    room: u64,
    carried: &[[u64; 3]],
) -> Result<Vec<[u64; 3]>, MaterialCircuitError> {
    let mut took = vec![[0_u64; 3]; carried.len()];
    let mut left = room;
    for tier in 0..3 {
        let total = carried.iter().try_fold(0_u64, |sum, units| {
            sum.checked_add(units[tier])
                .ok_or(MaterialCircuitError::Arithmetic)
        })?;
        let take = left.min(total);
        if take == total {
            for (row, units) in took.iter_mut().zip(carried) {
                row[tier] = units[tier];
            }
        } else {
            let weights: Vec<u128> = carried
                .iter()
                .map(|units| u128::from(units[tier]))
                .collect();
            for (row, part) in took
                .iter_mut()
                .zip(split::largest_remainder(u128::from(take), &weights)?)
            {
                row[tier] = u64::try_from(part).map_err(|_| MaterialCircuitError::Arithmetic)?;
            }
        }
        left -= take;
    }
    Ok(took)
}

impl SharedCustom {
    /// What waits for the key's next row, if anything has been carried.
    #[must_use]
    pub(crate) fn carried(&self, key: &CustomKey) -> Option<&Carry> {
        self.carries.get(key)
    }

    /// The units moved into a service need request by the carry.
    #[must_use]
    pub(crate) fn moved_in(&self, order: OrderId) -> u64 {
        self.moved.get(&order).copied().unwrap_or(0)
    }

    /// Records `quantity` units moved into the service need request `order`.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub(crate) fn move_into(
        &mut self,
        order: OrderId,
        quantity: u64,
    ) -> Result<(), MaterialCircuitError> {
        if quantity == 0 {
            return Ok(());
        }
        let total = self.moved.entry(order).or_default();
        *total = total
            .checked_add(quantity)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        Ok(())
    }

    /// The next row takes `took` units (need, comfort, luxury) of what waits for it. Returns where they came
    /// from, the oldest first: the seller and the units of each tier, which the household's list takes back
    /// from.
    ///
    /// # Errors
    /// `MarketClearingInvariant` for more units than wait.
    pub(crate) fn take_carried(
        &mut self,
        key: &CustomKey,
        took: [u64; 3],
    ) -> Result<Vec<(SiteId, [u64; 3])>, MaterialCircuitError> {
        let carry = self
            .carries
            .get_mut(key)
            .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
        let mut waiting = [carry.need, carry.wants[0], carry.wants[1]];
        for (units, take) in waiting.iter_mut().zip(took) {
            *units = units
                .checked_sub(take)
                .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
        }
        carry.need = waiting[0];
        carry.wants = [waiting[1], waiting[2]];
        let mut sources = vec![];
        let mut owed = took;
        for (seller, units) in self.origins.entry(*key).or_default().iter_mut() {
            let mut from = [0_u64; 3];
            for tier in 0..3 {
                let part = owed[tier].min(units[tier]);
                from[tier] = part;
                units[tier] -= part;
                owed[tier] -= part;
            }
            if from.iter().any(|&part| part > 0) {
                sources.push((*seller, from));
            }
        }
        if owed.iter().any(|&part| part > 0) {
            return Err(MaterialCircuitError::MarketClearingInvariant);
        }
        if let Some(origins) = self.origins.get_mut(key) {
            origins.retain(|(_, units)| units.iter().any(|&part| part > 0));
        }
        Ok(sources)
    }

    /// The row at `seller` has cleared: what it did not serve of its need and its wants (`unmet`, own part and
    /// what it took in alike), the money of its purse it did not spend (`spent` is what it paid), and its reserve
    /// parts move on to the key's next row.
    ///
    /// # Errors
    /// `MarketClearingInvariant` for a key whose row saw no purse, or for more spent than the purse;
    /// `Arithmetic` on overflow.
    pub(crate) fn pass_on(
        &mut self,
        key: &CustomKey,
        seller: SiteId,
        spent: Currency,
        unmet: [u64; 3],
    ) -> Result<(), MaterialCircuitError> {
        let figures = self
            .row
            .remove(key)
            .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
        let money = figures
            .purse
            .micro_units()
            .checked_sub(spent.micro_units())
            .filter(|&money| money >= 0)
            .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
        let carry = self.carries.entry(*key).or_default();
        carry.need = carry
            .need
            .checked_add(unmet[0])
            .ok_or(MaterialCircuitError::Arithmetic)?;
        for (units, more) in carry.wants.iter_mut().zip(&unmet[1..]) {
            *units = units
                .checked_add(*more)
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
        carry.money = Currency::from_micro_units(money);
        carry.reserves = figures.reserves;
        if unmet.iter().any(|&units| units > 0) {
            self.origins.entry(*key).or_default().push((seller, unmet));
        }
        Ok(())
    }

    /// The product's run of markets is over: what is still carried is offered nowhere, and the money of it
    /// simply stays in the account's cash.
    pub(crate) fn end_run(&mut self) {
        self.carries.clear();
        self.origins.clear();
        self.row.clear();
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use babylon_kernel::currency::Currency;

    use super::{clearing_order, deal_room, room_left};
    use crate::custom::carry::RowFigures;
    use crate::custom::shared::{CustomKey, SharedCustom};
    use crate::{FinalDemandPrincipalId, GoodId, MaterialCircuitError, OrderId, SiteId, UnitId};

    fn site(n: u8) -> SiteId {
        SiteId::from_bytes([n; 32])
    }

    fn key() -> CustomKey {
        (
            FinalDemandPrincipalId::from_bytes([9; 32]),
            GoodId::from_bytes([1; 32]),
            UnitId::from_bytes([1; 32]),
        )
    }

    fn micros(n: i128) -> Currency {
        Currency::from_micro_units(n)
    }

    #[test]
    fn the_largest_shortage_clears_first_and_a_tie_goes_to_the_lower_seller() {
        // Signed shortages: 3 units short, 5 short, 5 short, 40 to spare.
        let shortages = [(site(4), 3), (site(3), 5), (site(2), 5), (site(1), -40)];
        assert_eq!(clearing_order(&shortages), vec![2, 1, 0, 3]);
    }

    #[test]
    fn a_product_without_a_short_market_keeps_the_sellers_order() {
        // Nothing short anywhere (every shortage equal): the order is the sellers' ids, as the walk had it.
        let even = [(site(1), -2), (site(2), -2), (site(3), -2)];
        assert_eq!(clearing_order(&even), vec![0, 1, 2]);
    }

    #[test]
    fn a_market_has_the_room_its_own_asks_leave() {
        assert_eq!(room_left(20, 4), 16);
        assert_eq!(room_left(3, 6), 0);
    }

    #[test]
    fn the_room_is_dealt_by_carried_units_the_first_account_taking_the_odd_one() {
        // Room 5, two accounts carry a need of 4 and of 3: 20 / 7 = 2 r 6 and 15 / 7 = 2 r 1, floors 4, the one
        // left to the first: 3 and 2.
        assert_eq!(
            deal_room(5, &[[4, 0, 0], [3, 0, 0]]),
            Ok(vec![[3, 0, 0], [2, 0, 0]])
        );
    }

    #[test]
    fn a_need_goes_before_a_want() {
        // Room 3: one account carries a need of 2, another a comfort of 5: the need takes 2, the comfort 1.
        assert_eq!(
            deal_room(3, &[[2, 0, 0], [0, 5, 0]]),
            Ok(vec![[2, 0, 0], [0, 1, 0]])
        );
        // A comfort goes before a luxury.
        assert_eq!(
            deal_room(4, &[[0, 3, 0], [0, 0, 9]]),
            Ok(vec![[0, 3, 0], [0, 0, 1]])
        );
    }

    #[test]
    fn nobody_takes_more_than_it_carries_and_no_room_takes_nothing() {
        assert_eq!(
            deal_room(100, &[[4, 1, 0], [3, 0, 2]]),
            Ok(vec![[4, 1, 0], [3, 0, 2]])
        );
        assert_eq!(deal_room(0, &[[4, 1, 0]]), Ok(vec![[0, 0, 0]]));
    }

    #[test]
    fn what_a_row_does_not_serve_waits_for_the_next_with_its_money_and_reserves() {
        let mut custom = SharedCustom::default();
        custom.row.insert(
            key(),
            RowFigures {
                purse: micros(600),
                reserves: [micros(7), micros(0)],
            },
        );
        // Spent 450 of a purse of 600; 3 of the need and 1 comfort unmet.
        custom
            .pass_on(&key(), site(1), micros(450), [3, 1, 0])
            .expect("the row passes on");
        let carry = custom.carried(&key()).expect("something waits");
        assert_eq!(
            (carry.need, carry.wants, carry.money, carry.reserves),
            (3, [1, 0], micros(150), [micros(7), micros(0)])
        );
        // The next row takes 2 of the need and the comfort unit: the list takes them back from the first row.
        let sources = custom
            .take_carried(&key(), [2, 1, 0])
            .expect("the units wait");
        assert_eq!(sources, vec![(site(1), [2, 1, 0])]);
        assert_eq!(custom.carried(&key()).map(|c| c.need), Some(1));
        // More than waits is refused.
        assert_eq!(
            custom.take_carried(&key(), [2, 0, 0]),
            Err(MaterialCircuitError::MarketClearingInvariant)
        );
        custom.end_run();
        assert!(custom.carried(&key()).is_none());
    }

    #[test]
    fn units_taken_come_from_the_oldest_row_first() {
        let mut custom = SharedCustom::default();
        for (seller, unmet) in [(site(1), [2, 0, 0]), (site(2), [4, 0, 0])] {
            custom.row.insert(
                key(),
                RowFigures {
                    purse: micros(10),
                    reserves: [micros(0); 2],
                },
            );
            custom
                .pass_on(&key(), seller, micros(0), unmet)
                .expect("the row passes on");
        }
        assert_eq!(
            custom.take_carried(&key(), [3, 0, 0]),
            Ok(vec![(site(1), [2, 0, 0]), (site(2), [1, 0, 0])])
        );
    }

    #[test]
    fn a_row_cannot_spend_more_than_its_purse() {
        let mut custom = SharedCustom::default();
        custom.row.insert(
            key(),
            RowFigures {
                purse: micros(10),
                reserves: [micros(0); 2],
            },
        );
        assert_eq!(
            custom.pass_on(&key(), site(1), micros(11), [0; 3]),
            Err(MaterialCircuitError::MarketClearingInvariant)
        );
        assert_eq!(
            custom.pass_on(&key(), site(1), micros(0), [0; 3]),
            Err(MaterialCircuitError::MarketClearingInvariant),
            "its figures were taken by the refused call"
        );
    }

    #[test]
    fn units_moved_into_a_request_are_counted_by_its_order() {
        let mut custom = SharedCustom::default();
        let order = OrderId::from_bytes([5; 32]);
        assert_eq!(custom.moved_in(order), 0);
        custom.move_into(order, 3).expect("moved");
        custom.move_into(order, 2).expect("moved");
        assert_eq!(custom.moved_in(order), 5);
    }

    /// Two sellers whose asks cost 60 and 40.
    fn two_sellers() -> SharedCustom {
        let mut custom = SharedCustom {
            rows: BTreeMap::from([(key(), vec![(site(1), 1), (site(2), 1)])]),
            ..SharedCustom::default()
        };
        custom.set_asked([((key(), site(1)), 60), ((key(), site(2)), 40)]);
        custom
    }

    #[test]
    fn a_reserve_moves_with_its_money() {
        let mut custom = two_sellers();
        // The first seller sees $60 of 100 and holds 60 of a reserve of 100 on the comfort rung, 0 on the luxury.
        assert_eq!(custom.purse(&key(), site(1), micros(100)), Ok(micros(60)));
        assert_eq!(
            custom.rung_reserve(&key(), site(1), 2, micros(100)),
            Ok(micros(60))
        );
        assert_eq!(
            custom.rung_reserve(&key(), site(1), 3, micros(0)),
            Ok(micros(0))
        );
        // It spent 10 and could not serve 4 units of the comfort.
        custom
            .pass_on(&key(), site(1), micros(10), [0, 4, 0])
            .expect("the row passes on");
        // The second seller sees its own 40 and the 50 left, and its comfort rung holds its own 40 of the
        // reserve and the first seller's 60: never below its own part.
        assert_eq!(
            custom.purse_peek(&key(), site(2), micros(90)),
            Ok(micros(90))
        );
        assert_eq!(custom.purse(&key(), site(2), micros(90)), Ok(micros(90)));
        assert_eq!(
            custom.rung_reserve(&key(), site(2), 2, micros(100)),
            Ok(micros(100))
        );
        assert_eq!(
            custom.rung_reserve(&key(), site(2), 3, micros(100)),
            Ok(micros(40))
        );
        // The need's rung has no reserve to move.
        assert_eq!(
            custom.rung_reserve(&key(), site(2), 1, micros(0)),
            Ok(micros(0))
        );
    }

    #[test]
    fn the_money_carried_is_never_above_the_live_cash() {
        let mut custom = two_sellers();
        assert_eq!(custom.purse(&key(), site(1), micros(100)), Ok(micros(60)));
        custom
            .pass_on(&key(), site(1), micros(0), [2, 0, 0])
            .expect("the row passes on");
        // 40 of its own and 60 carried make 100, which the live cash of 100 covers; a live cash of 99 refuses it.
        assert_eq!(
            custom.purse_peek(&key(), site(2), micros(100)),
            Ok(micros(100))
        );
        assert_eq!(
            custom.purse(&key(), site(2), micros(99)),
            Err(MaterialCircuitError::MarketClearingInvariant)
        );
    }
}
