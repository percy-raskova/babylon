//! Rule A5 (ADR314): plans through the chain. At the close each business orders what its new plan
//! needs of the services it buys, as far as its cash pays at the price posted in the period that
//! closed, and each service in the order of paying plans from those orders. The plans are made again
//! from the plans before until a pass changes nothing, a bounded number of times.

use super::market;
use super::requirements;
use super::Result;
use super::{ServiceInputPolicy, ServiceMarketReceipt};
use crate::clearing::{MarketClearingPolicy, MarketTable};
use crate::recurring::firms::StockKey;
use crate::recurring::spare_money;
use crate::{
    AccountId, CircuitAccounting, MaterialCatalog, MaterialCircuitError, MaterialCircuitState,
    ProcessId, SiteId,
};
use babylon_kernel::currency::Currency;
use std::collections::btree_map::Entry;
use std::collections::BTreeMap;

/// One more pass than there are service stages: the plans of the last stage are final after one
/// pass, those of each stage before it one pass later, and one more pass confirms the rest.
pub(crate) const CHAIN_PASSES: usize = 3;

/// What households could pay for at the posted price: what every buyer could, less the business
/// buyers' part.
///
/// # Errors
/// `ServiceInvariant` when the business part is larger.
pub(crate) fn households_part(payable: Option<u64>, business: u64) -> Result<u64> {
    payable
        .unwrap_or(0)
        .checked_sub(business)
        .ok_or(MaterialCircuitError::ServiceInvariant)
}

/// A placed service's plan for the next period: owed, households' part and business orders, or
/// what is funded for the next period if that is more.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(crate) fn chained_plan(owed: u64, households: u64, orders: u64, future: u64) -> Result<u64> {
    owed.checked_add(households)
        .and_then(|sum| sum.checked_add(orders))
        .map(|wanted| wanted.max(future))
        .ok_or(MaterialCircuitError::Arithmetic)
}

/// One order a business places at the close for the next period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ChainOrder {
    pub(crate) buyer: SiteId,
    /// The product's place in the order of paying.
    pub(crate) place: usize,
    pub(crate) provider: StockKey,
    /// What the buyer's new plan needs, capped by its policy.
    pub(crate) need: u64,
    /// The provider's price posted in the period that closed.
    pub(crate) price: Currency,
    pub(crate) floor: Currency,
}

/// What each provider is ordered, summed over its buyers, providers ordered above 0 only. A buyer's
/// cash pays its orders once, in the order (buyer, place, provider); each takes what the cash left
/// above its floor pays for at its price.
///
/// # Errors
/// `MonetaryInvariant` for a buyer missing from `cash` or a negative price; `Arithmetic` on overflow.
pub(crate) fn orders_from_purses(
    orders: &[ChainOrder],
    cash: &BTreeMap<SiteId, i128>,
) -> Result<BTreeMap<StockKey, u64>> {
    let mut sorted = orders.to_vec();
    sorted.sort_by_key(|order| (order.buyer, order.place, order.provider));
    let mut left = BTreeMap::<SiteId, i128>::new();
    let mut ordered = BTreeMap::<StockKey, u64>::new();
    for order in sorted {
        let purse = match left.get(&order.buyer) {
            Some(&purse) => purse,
            None => *cash
                .get(&order.buyer)
                .ok_or(MaterialCircuitError::MonetaryInvariant)?,
        };
        let price = order.price.micro_units();
        let spare = purse
            .checked_sub(order.floor.micro_units())
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let quantity = spare_money::affordable(order.need, price, spare)?;
        let spent = price
            .checked_mul(i128::from(quantity))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        left.insert(
            order.buyer,
            purse
                .checked_sub(spent)
                .ok_or(MaterialCircuitError::Arithmetic)?,
        );
        if quantity > 0 {
            let total = ordered.entry(order.provider).or_insert(0);
            *total = total
                .checked_add(quantity)
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
    }
    Ok(ordered)
}

/// Repeat `pass` from `first` until a pass returns what it was given, at most `bound` passes.
/// Returns the rested plans and the number of passes.
///
/// # Errors
/// `ServiceInvariant` when the plans have not rested at the bound; the first error of `pass`.
pub(crate) fn rest<P: PartialEq>(
    bound: usize,
    first: P,
    mut pass: impl FnMut(&P) -> Result<P>,
) -> Result<(P, usize)> {
    let mut plans = first;
    for made in 1..=bound {
        let next = pass(&plans)?;
        if next == plans {
            return Ok((next, made));
        }
        plans = next;
    }
    Err(MaterialCircuitError::ServiceInvariant)
}

/// Whether the catalog's market policy asks for rule A5.
pub(crate) fn asks(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.plans_through_the_chain)
}

/// What no pass changes of one placed service market.
struct FixedRow {
    process: ProcessId,
    /// The units one batch of the process makes; above 0.
    per_batch: u64,
    owed: u64,
    households: u64,
    future: u64,
    /// The price posted in the period that closed.
    price: Currency,
}

/// What every pass reads: the placed markets, the batches the state plans, the business buyers of the placed
/// markets with each product's place, and each buyer's cash at the close.
struct Chain<'a> {
    catalog: &'a MaterialCatalog,
    rows: BTreeMap<StockKey, FixedRow>,
    batches: BTreeMap<ProcessId, u64>,
    buyers: Vec<(&'a ServiceInputPolicy, usize)>,
    cash: BTreeMap<SiteId, i128>,
}

/// The placed service markets of the close, each with what no pass changes.
fn fixed_rows(
    catalog: &MaterialCatalog,
    policy: &MarketClearingPolicy,
    books: (&MarketTable, &BTreeMap<StockKey, u64>),
    markets: &[ServiceMarketReceipt],
    future: &BTreeMap<StockKey, u64>,
) -> Result<BTreeMap<StockKey, FixedRow>> {
    let (priced, owed) = books;
    let mut rows = BTreeMap::new();
    for row in markets {
        let key = (row.site_id, row.good_id, row.unit_id);
        if policy.place(key.1, key.2).is_none() {
            continue;
        }
        let moment = market::moment_of(catalog, key)?;
        let per_batch = crate::production::process_output(catalog, row.process_id)
            .map(|output| output.quantity_per_batch)
            .filter(|&units| units > 0)
            .ok_or(MaterialCircuitError::ProcessInvariant)?;
        rows.insert(
            key,
            FixedRow {
                process: row.process_id,
                per_batch,
                owed: owed.get(&key).copied().unwrap_or(0),
                households: households_part(
                    priced.demand_at_quote(moment, key.0, key.1, key.2),
                    priced.business_at_quote(moment, key.0, key.1, key.2),
                )?,
                future: future.get(&key).copied().unwrap_or(0),
                price: row.old_price,
            },
        );
    }
    Ok(rows)
}

impl<'a> Chain<'a> {
    /// `None` when the accounting is not monetary or has no recurring economy.
    fn read(
        catalog: &'a MaterialCatalog,
        policy: &MarketClearingPolicy,
        state: &MaterialCircuitState,
        books: (&MarketTable, &BTreeMap<StockKey, u64>),
        markets: &[ServiceMarketReceipt],
        next_period: u64,
    ) -> Result<Option<Self>> {
        let CircuitAccounting::Monetary(economy) = &state.accounting else {
            return Ok(None);
        };
        let Some(recurring) = &economy.recurring else {
            return Ok(None);
        };
        let future = market::future_quantities(state, next_period)?;
        let rows = fixed_rows(catalog, policy, books, markets, &future)?;
        let mut buyers = Vec::new();
        let mut cash = BTreeMap::new();
        for input in &catalog.service_inputs {
            let provider = (input.provider_site_id, input.good_id, input.unit_id);
            let Some(place) = policy.place(input.good_id, input.unit_id) else {
                continue;
            };
            if !rows.contains_key(&provider) {
                continue;
            }
            buyers.push((input, place));
            if let Entry::Vacant(purse) = cash.entry(input.buyer_site_id) {
                let held = economy.book.cash(AccountId::Site(input.buyer_site_id))?;
                purse.insert(held.micro_units());
            }
        }
        Ok(Some(Self {
            catalog,
            rows,
            batches: recurring
                .production
                .iter()
                .map(|row| (row.process_id, row.planned_batches))
                .collect(),
            buyers,
            cash,
        }))
    }

    /// One pass: the plans of every placed market from the plans of the pass before.
    fn pass(&self, plans: &BTreeMap<StockKey, u64>) -> Result<BTreeMap<StockKey, u64>> {
        let mut batches = self.batches.clone();
        for (key, row) in &self.rows {
            let planned = plans.get(key).copied().unwrap_or(0);
            batches.insert(row.process, planned.div_ceil(row.per_batch));
        }
        let needs = requirements::required_inputs(
            self.catalog,
            &requirements::requirements_from(self.catalog, &batches)?,
        )?;
        let mut orders = Vec::with_capacity(self.buyers.len());
        for &(input, place) in &self.buyers {
            let provider = (input.provider_site_id, input.good_id, input.unit_id);
            let price = self
                .rows
                .get(&provider)
                .map(|row| row.price)
                .ok_or(MaterialCircuitError::ServiceInvariant)?;
            orders.push(ChainOrder {
                buyer: input.buyer_site_id,
                place,
                provider,
                need: needs
                    .get(&(input.buyer_site_id, provider.0, provider.1, provider.2))
                    .copied()
                    .unwrap_or(0),
                price,
                floor: input.cash_floor,
            });
        }
        let ordered = orders_from_purses(&orders, &self.cash)?;
        self.rows
            .iter()
            .map(|(key, row)| {
                let orders = ordered.get(key).copied().unwrap_or(0);
                Ok((
                    *key,
                    chained_plan(row.owed, row.households, orders, row.future)?,
                ))
            })
            .collect()
    }
}

/// Write each rested plan to its receipt and its process's batches.
fn write(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    markets: &mut [ServiceMarketReceipt],
    rested: &BTreeMap<StockKey, u64>,
) -> Result<()> {
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Ok(());
    };
    let Some(recurring) = &mut economy.recurring else {
        return Ok(());
    };
    for row in markets {
        if let Some(&planned) = rested.get(&(row.site_id, row.good_id, row.unit_id)) {
            row.planned_quantity = planned;
            market::set_planned_batches(catalog, &mut recurring.production, row)?;
        }
    }
    Ok(())
}

/// Rule A5 at the close, after the makers of goods have planned. Writes each placed service's
/// receipt `planned_quantity` and state `planned_batches`; returns the passes made, 0 when the
/// catalog has no market policy, the accounting is not monetary or it has no recurring economy.
///
/// # Errors
/// `ServiceInvariant` when the plans have not rested at the bound or a market's business part
/// exceeds what was payable; `Arithmetic` on overflow.
pub(crate) fn plan(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    books: (&MarketTable, &BTreeMap<StockKey, u64>),
    markets: &mut [ServiceMarketReceipt],
    next_period: u64,
) -> Result<usize> {
    let Some(policy) = &catalog.market_clearing else {
        return Ok(0);
    };
    let Some(chain) = Chain::read(catalog, policy, state, books, markets, next_period)? else {
        return Ok(0);
    };
    // Pass zero is today's plan (P14), already written by the service close.
    let first: BTreeMap<StockKey, u64> = markets
        .iter()
        .map(|row| {
            (
                (row.site_id, row.good_id, row.unit_id),
                row.planned_quantity,
            )
        })
        .filter(|(key, _)| chain.rows.contains_key(key))
        .collect();
    let (rested, passes) = rest(CHAIN_PASSES, first, |plans| chain.pass(plans))?;
    write(catalog, state, markets, &rested)?;
    Ok(passes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GoodId, ServiceStage, UnitId};

    const DOLLAR: i128 = 1_000_000;

    fn site(byte: u8) -> SiteId {
        SiteId::from_bytes([byte; 32])
    }

    fn provider(byte: u8) -> StockKey {
        (
            site(byte),
            GoodId::from_bytes([7; 32]),
            UnitId::from_bytes([8; 32]),
        )
    }

    fn order(buyer: u8, place: usize, seller: u8, need: u64, price: i128) -> ChainOrder {
        ChainOrder {
            buyer: site(buyer),
            place,
            provider: provider(seller),
            need,
            price: Currency::from_micro_units(price * DOLLAR),
            floor: Currency::from_micro_units(0),
        }
    }

    fn cash(rows: &[(u8, i128)]) -> BTreeMap<SiteId, i128> {
        rows.iter()
            .map(|&(buyer, dollars)| (site(buyer), dollars * DOLLAR))
            .collect()
    }

    #[test]
    fn the_plan_is_owed_households_and_orders() {
        assert_eq!(chained_plan(2, 30, 50, 0), Ok(82));
        assert_eq!(chained_plan(2, 30, 50, 100), Ok(100));
        assert_eq!(
            chained_plan(u64::MAX, 1, 0, 0),
            Err(MaterialCircuitError::Arithmetic)
        );
    }

    #[test]
    fn households_part_is_payable_less_business() {
        assert_eq!(households_part(Some(80), 50), Ok(30));
        assert_eq!(households_part(Some(80), 0), Ok(80));
        assert_eq!(households_part(None, 0), Ok(0));
        assert_eq!(
            households_part(Some(10), 11),
            Err(MaterialCircuitError::ServiceInvariant)
        );
        assert_eq!(
            households_part(None, 1),
            Err(MaterialCircuitError::ServiceInvariant)
        );
    }

    #[test]
    fn a_buyer_orders_what_its_plan_needs_when_its_cash_pays() {
        let orders = orders_from_purses(&[order(1, 0, 9, 50, 12)], &cash(&[(1, 1_000)]));
        assert_eq!(orders, Ok(BTreeMap::from([(provider(9), 50)])));
    }

    #[test]
    fn a_buyer_orders_only_what_its_cash_pays() {
        let orders = orders_from_purses(&[order(1, 0, 9, 50, 12)], &cash(&[(1, 300)]));
        assert_eq!(orders, Ok(BTreeMap::from([(provider(9), 25)])));
        let mut floored = order(1, 0, 9, 50, 12);
        floored.floor = Currency::from_micro_units(60 * DOLLAR);
        let orders = orders_from_purses(&[floored], &cash(&[(1, 300)]));
        assert_eq!(orders, Ok(BTreeMap::from([(provider(9), 20)])));
    }

    #[test]
    fn one_purse_pays_a_buyers_orders_once() {
        let first = order(1, 0, 8, 10, 10);
        let second = order(1, 1, 9, 10, 10);
        let want = Ok(BTreeMap::from([(provider(8), 10), (provider(9), 5)]));
        let purse = cash(&[(1, 150)]);
        assert_eq!(orders_from_purses(&[first, second], &purse), want);
        assert_eq!(orders_from_purses(&[second, first], &purse), want);
    }

    #[test]
    fn two_buyers_of_one_provider_add() {
        let orders = orders_from_purses(
            &[order(1, 0, 9, 30, 12), order(2, 0, 9, 12, 12)],
            &cash(&[(1, 1_000), (2, 1_000)]),
        );
        assert_eq!(orders, Ok(BTreeMap::from([(provider(9), 42)])));
    }

    #[test]
    fn a_purse_at_or_below_its_floor_orders_nothing() {
        let asked = [order(1, 0, 9, 50, 12)];
        assert_eq!(
            orders_from_purses(&asked, &cash(&[(1, 0)])),
            Ok(BTreeMap::new())
        );
        assert_eq!(
            orders_from_purses(&asked, &cash(&[(1, -40)])),
            Ok(BTreeMap::new())
        );
        let mut floored = order(1, 0, 9, 50, 12);
        floored.floor = Currency::from_micro_units(60 * DOLLAR);
        assert_eq!(
            orders_from_purses(&[floored], &cash(&[(1, 60)])),
            Ok(BTreeMap::new())
        );
    }

    #[test]
    fn a_buyer_without_a_purse_is_refused() {
        assert_eq!(
            orders_from_purses(&[order(1, 0, 9, 50, 12)], &BTreeMap::new()),
            Err(MaterialCircuitError::MonetaryInvariant)
        );
    }

    #[test]
    fn a_free_service_is_ordered_in_full() {
        let free = [order(1, 0, 9, 7, 0)];
        assert_eq!(
            orders_from_purses(&free, &cash(&[(1, 1)])),
            Ok(BTreeMap::from([(provider(9), 7)]))
        );
        // The purse is read before the price.
        assert_eq!(
            orders_from_purses(&free, &cash(&[(1, 0)])),
            Ok(BTreeMap::new())
        );
    }

    #[test]
    fn rest_stops_when_a_pass_changes_nothing() {
        assert_eq!(rest(3, 5_u64, |plans| Ok(*plans)), Ok((5, 1)));
    }

    /// A chain of two stages: `first` plans 10 whatever it is given, and `second` plans one more
    /// than `first` planned in the pass before.
    fn two_stages(
        first: &'static str,
        second: &'static str,
    ) -> Result<(BTreeMap<&'static str, u64>, usize)> {
        rest(
            CHAIN_PASSES,
            BTreeMap::from([(first, 0_u64), (second, 0)]),
            |plans| Ok(BTreeMap::from([(first, 10), (second, plans[first] + 1)])),
        )
    }

    #[test]
    fn a_chain_of_two_stages_rests_in_three_passes() {
        assert_eq!(
            two_stages("a", "b"),
            Ok((BTreeMap::from([("a", 10), ("b", 11)]), 3))
        );
    }

    #[test]
    fn the_order_of_the_keys_does_not_change_the_rest() {
        // The dependent market sorts first.
        assert_eq!(
            two_stages("z", "b"),
            Ok((BTreeMap::from([("z", 10), ("b", 11)]), 3))
        );
    }

    #[test]
    fn plans_that_never_rest_are_refused_at_the_bound() {
        let mut calls = 0;
        let result = rest(CHAIN_PASSES, 0_u64, |plans| {
            calls += 1;
            Ok(1 - *plans)
        });
        assert_eq!(result, Err(MaterialCircuitError::ServiceInvariant));
        assert_eq!(calls, 3);
    }

    #[test]
    fn the_bound_counts_every_service_stage() {
        // No `_` arm: a new stage breaks the build until the bound is revisited.
        let counted = |stage: ServiceStage| match stage {
            ServiceStage::UtilityProvision | ServiceStage::LocalServiceProvision => 2_usize,
        };
        assert_eq!(counted(ServiceStage::UtilityProvision), 2);
        assert_eq!(CHAIN_PASSES, 2 + 1);
    }
}
