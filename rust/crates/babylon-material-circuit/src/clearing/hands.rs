//! Where a shop short of hands or room uses them (ADR409).
//!
//! A shop that cannot pass over everything its buyers could pay for at the posted prices puts one price on what it
//! is short of: so much more for each hour, or for each gram of room, that a unit takes. The price is the least at
//! which what the buyers of all its products can still pay for fits. So the last hour brings in as much over the
//! posted price in one product as in another, and what each product gets is what its buyers pay for at that price.

use super::ladder::{self, LadderBid, Reading};
use crate::MaterialCircuitError;
use babylon_kernel::currency::Currency;

/// The parts of a micro-unit that the price of an hour and of a gram are counted in.
const SCALE: i128 = 1_000_000;

/// One product of a shop as its buyers bid for it.
pub(crate) struct Product {
    pub(crate) quote: Currency,
    /// The hours a block of units takes, and the units of a block.
    pub(crate) block: (u64, u64),
    /// The grams of room a unit takes.
    pub(crate) grams: u64,
    /// The units on the shelf.
    pub(crate) stock: u64,
    pub(crate) bids: Vec<LadderBid>,
}

/// What the shop is short of.
#[derive(Clone, Copy)]
enum Scarce {
    Hours,
    Grams,
}

/// The price of an hour and of a gram, in parts of a micro-unit.
#[derive(Clone, Copy, Default)]
struct Over {
    hour: i128,
    gram: i128,
}

impl Over {
    const fn with(self, scarce: Scarce, price: i128) -> Self {
        match scarce {
            Scarce::Hours => Self {
                hour: price,
                ..self
            },
            Scarce::Grams => Self {
                gram: price,
                ..self
            },
        }
    }
}

struct Counter<'a> {
    product: &'a Product,
    readings: Vec<Reading>,
}

impl Counter<'_> {
    /// The units of the product that sell where hours and room cost `over`.
    fn units(&self, over: Over) -> Result<u64, MaterialCircuitError> {
        let overflow = MaterialCircuitError::Arithmetic;
        let (hours, units) = self.product.block;
        let for_hours =
            over.hour.checked_mul(i128::from(hours)).ok_or(overflow)? / i128::from(units);
        let for_room = over
            .gram
            .checked_mul(i128::from(self.product.grams))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let price = for_hours
            .checked_add(for_room)
            .and_then(|more| self.product.quote.micro_units().checked_add(more / SCALE))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let asked = ladder::demand(&self.readings, price)?;
        Ok(u64::try_from(asked)
            .unwrap_or(u64::MAX)
            .min(self.product.stock))
    }

    /// What passing over `units` takes of what is scarce.
    fn takes(&self, scarce: Scarce, units: u64) -> u128 {
        match scarce {
            Scarce::Hours => {
                let (hours, block) = self.product.block;
                (u128::from(units) * u128::from(hours)).div_ceil(u128::from(block))
            }
            Scarce::Grams => u128::from(units) * u128::from(self.product.grams),
        }
    }
}

fn fits(
    counters: &[Counter<'_>],
    over: Over,
    scarce: Scarce,
    room: u64,
) -> Result<bool, MaterialCircuitError> {
    let mut taken = 0_u128;
    for counter in counters {
        taken = taken
            .checked_add(counter.takes(scarce, counter.units(over)?))
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    Ok(taken <= u128::from(room))
}

/// The least price of what is scarce at which everything sold fits, with the price of the other as it stands.
fn least_price(
    counters: &[Counter<'_>],
    over: Over,
    scarce: Scarce,
    room: u64,
) -> Result<Over, MaterialCircuitError> {
    if fits(counters, over, scarce, room)? {
        return Ok(over);
    }
    let (mut lo, mut hi) = (1_i128, 1_i128);
    while !fits(counters, over.with(scarce, hi), scarce, room)? {
        lo = hi.checked_add(1).ok_or(MaterialCircuitError::Arithmetic)?;
        hi = hi.checked_mul(2).ok_or(MaterialCircuitError::Arithmetic)?;
    }
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if fits(counters, over.with(scarce, mid), scarce, room)? {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    Ok(over.with(scarce, hi))
}

/// What a shop with this many hours and grams of room sells of each of its products, in their order, or `None` for
/// one with enough of both for everything its buyers can pay for at the posted prices. A price of room can only
/// lower what is sold, so the price of hours that is found after it leaves the room it made.
///
/// # Errors
/// `MarketClearingInvariant` for a quote that is not positive, a block of no units, or bids that cannot be read;
/// `Arithmetic` on overflow.
pub(crate) fn where_they_pay(
    products: &[Product],
    hours: u64,
    grams: u64,
) -> Result<Option<Vec<u64>>, MaterialCircuitError> {
    let counters = products
        .iter()
        .map(|product| {
            let quote = product.quote.micro_units();
            if quote <= 0 || product.block.1 == 0 {
                return Err(MaterialCircuitError::MarketClearingInvariant);
            }
            Ok(Counter {
                product,
                readings: ladder::read_bids(quote, &product.bids)?,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let posted = Over::default();
    if fits(&counters, posted, Scarce::Grams, grams)?
        && fits(&counters, posted, Scarce::Hours, hours)?
    {
        return Ok(None);
    }
    let over = least_price(&counters, posted, Scarce::Grams, grams)?;
    let over = least_price(&counters, over, Scarce::Hours, hours)?;
    counters
        .iter()
        .map(|counter| counter.units(over))
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clearing::ladder::BidRung;

    const M: i128 = 1_000_000;

    /// A product posted at 4 whose buyers want 300 units and may spend what those cost at the posted price.
    fn product(hours: u64, grams: u64) -> Product {
        Product {
            quote: Currency::from_micro_units(4 * M),
            block: (hours, 1),
            grams,
            stock: 1_000,
            bids: vec![LadderBid {
                rungs: vec![BidRung {
                    wanted: 300,
                    reserve: Currency::from_micro_units(0),
                }],
                purse: Currency::from_micro_units(9_000 * M),
                limit: None,
                need_budget: Some(Currency::from_micro_units(1_200 * M)),
                wants_posted: None,
                dearest: Vec::new(),
                need_first: false,
            }],
        }
    }

    fn sold(products: &[Product], hours: u64, grams: u64) -> Option<Vec<u64>> {
        where_they_pay(products, hours, grams).expect("the shop reads its buyers")
    }

    #[test]
    fn a_shop_with_enough_of_both_keeps_nothing() {
        assert_eq!(sold(&[product(1, 1), product(2, 1)], 900, 600), None);
    }

    #[test]
    fn an_hour_brings_in_as_much_in_a_quick_product_as_in_a_slow_one() {
        // An hour costs 5.09 over the posted prices: 1,200 / 9.09 units of the quick one, and 1,200 / 14.18 of the
        // slow one at two hours each, which takes the 300 hours whole.
        assert_eq!(
            sold(&[product(1, 1), product(2, 1)], 300, 10_000),
            Some(vec![132, 84])
        );
    }

    #[test]
    fn room_is_shared_the_same_way() {
        assert_eq!(
            sold(&[product(1, 1), product(1, 2)], 10_000, 300),
            Some(vec![132, 84])
        );
    }

    #[test]
    fn a_shop_short_of_both_sells_no_more_than_either_passes_over() {
        let units = sold(&[product(1, 1), product(2, 1)], 300, 150).expect("the shop is short");
        assert!(units[0] + units[1] <= 150, "{units:?}");
        assert!(units[0] + 2 * units[1] <= 300, "{units:?}");
        assert!(units[0] + units[1] >= 148, "{units:?}");
    }

    #[test]
    fn a_shop_with_no_hands_sells_nothing() {
        assert_eq!(sold(&[product(1, 1)], 0, 10_000), Some(vec![0]));
    }

    #[test]
    fn a_shelf_that_runs_out_leaves_its_hands_to_the_others() {
        let mut short = product(1, 1);
        short.stock = 10;
        assert_eq!(
            sold(&[short, product(1, 1)], 300, 10_000),
            Some(vec![10, 290])
        );
    }

    #[test]
    fn a_product_with_no_posted_price_is_refused() {
        let mut free = product(1, 1);
        free.quote = Currency::from_micro_units(0);
        assert!(where_they_pay(&[free], 1, 1).is_err());
    }
}
