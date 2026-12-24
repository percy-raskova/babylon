//! Owners put in the wages of a workplace without cash (PER-370, `owners_put_in_wages`), at the end of the
//! restart. A maker that holds under one dollar, holds the stocked inputs of at least one batch and turned buyers
//! away at its quote, and that the restart did not test at this close, asks the holder of its ownership claim for
//! the wages of the hours its plan asks for the next period that its inputs on hand can use, less the cash it
//! holds. The owner pays it out of what is left of its spare after the restart, or puts in nothing when that does
//! not cover it. The money is capital, as the restart's is: it is never paid back, never earnings, and gives the
//! owner no claim beyond the ownership it holds. Where owners restart in part (ADR380), an owner whose spare does
//! not cover the wages but covers those of one batch puts in what is left of its spare.

use std::collections::{BTreeMap, BTreeSet};
use std::result::Result as StdResult;

use babylon_kernel::currency::Currency;

use super::restart::{self, CloseTables};
use crate::adjustment::bound::HiringBound;
use crate::adjustment::policy;
use crate::adjustment::receipts::{AdjustmentReceipt, RestartReceipt, RestartTest};
use crate::{
    AccountId, CircuitAccounting, MaterialCatalog, MaterialCircuitError, MaterialCircuitTransition,
    ProcessId, SiteId, UnitId,
};

type Result<T> = StdResult<T, MaterialCircuitError>;

/// A workplace holds no cash when it holds under one dollar, in millionths of a dollar.
const NO_CASH: i128 = 1_000_000;

/// What one workplace without cash asks of its owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Ask {
    site: SiteId,
    /// The wages of one batch.
    a_batch: i128,
    /// The wages less the cash it holds.
    money: i128,
    /// The least its owner may put in: the money, or the wages of one batch less the cash where owners restart in
    /// part.
    least: i128,
    /// The units its buyers could pay for at its quote and were not sold.
    turned: u64,
}

/// Whether the catalog asks owners to put in the wages of a workplace without cash.
pub(super) fn asked(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.owners_put_in_wages)
}

/// The batches the stocked inputs on hand feed: the least, over the inputs, of the units held over the units a
/// batch takes. Each input is (held, a batch); one that a batch does not take is left out. A process with no
/// stocked input is not limited by them: `u64::MAX`.
pub(crate) fn batches_held(inputs: &[(u64, u64)]) -> u64 {
    inputs
        .iter()
        .filter(|(_, per_batch)| *per_batch > 0)
        .map(|(held, per_batch)| held / per_batch)
        .min()
        .unwrap_or(u64::MAX)
}

/// The wages a plan asks that `batches` can use, and the wages of one batch. Each labour unit is (hours asked
/// for the next period, hours a batch, wage an hour): its hours are the lesser of those asked and the batches'.
///
/// # Errors
/// `Arithmetic`.
pub(crate) fn wage_reserve(units: &[(u64, u64, i128)], batches: u64) -> Result<(i128, i128)> {
    let arithmetic = MaterialCircuitError::Arithmetic;
    let (mut reserve, mut a_batch) = (0_i128, 0_i128);
    for &(asked, per_batch, wage) in units {
        let hours = asked.min(batches.saturating_mul(per_batch));
        reserve = i128::from(hours)
            .checked_mul(wage)
            .and_then(|wages| reserve.checked_add(wages))
            .ok_or(arithmetic)?;
        a_batch = i128::from(per_batch)
            .checked_mul(wage)
            .and_then(|wages| a_batch.checked_add(wages))
            .ok_or(arithmetic)?;
    }
    Ok((reserve, a_batch))
}

/// The stocked inputs of a maker's process at its site: what it holds of each good input and what a batch takes.
fn stocked_inputs(
    catalog: &MaterialCatalog,
    tables: &CloseTables,
    site: SiteId,
    process: ProcessId,
) -> Vec<(u64, u64)> {
    restart::rows_at(&tables.plant.inputs, &process)
        .iter()
        .filter(|(good, unit, _)| !crate::services::is_service(catalog, *good, *unit))
        .map(|&(good, unit, per_batch)| {
            let held = tables.ledger.held.get(&(site, good, unit)).copied();
            (held.unwrap_or(0), per_batch)
        })
        .collect()
}

/// What each workplace without cash asks of its owner, in site order. A workplace the restart tested, one that is
/// not a maker, the maker of a shared service, and one with cash, no buyer turned away, no stocked inputs of a
/// batch or nothing to ask, asks nothing.
fn asks(
    catalog: &MaterialCatalog,
    transition: &MaterialCircuitTransition,
    (tables, bound): (&CloseTables, &HiringBound),
    (sites, tested): (&BTreeSet<SiteId>, &BTreeSet<SiteId>),
) -> Result<Vec<Ask>> {
    let (economy, _) = restart::economy_of(&transition.state)?;
    let wages = crate::recurring::spare_money::wages(economy, transition.state.period)?;
    let asked_hours: BTreeMap<(SiteId, UnitId), u64> = bound
        .rows
        .iter()
        .map(|row| ((row.site_id, row.unit_id), row.asked_hours))
        .collect();
    let labour = restart::all_by(
        &crate::technique::labour_rows(catalog, &transition.state)?,
        |row| row.process_id,
        |row| (row.unit_id, row.quantity_per_batch),
    );
    let in_part = restart::in_part(catalog);
    let mut asks = Vec::new();
    for &site in sites.difference(tested) {
        let Some(&process) = tables.plant.process_at.get(&site) else {
            continue;
        };
        let shared = restart::product_of(tables, site)
            .is_some_and(|(good, unit)| policy::is_shared_service(catalog, good, unit));
        let cash = economy.book.cash(AccountId::Site(site))?.micro_units();
        let cash = tables.owing.after_bills(site, cash);
        if shared || cash >= NO_CASH {
            continue;
        }
        let turned = restart::turned_of(tables, site, None)?;
        let batches = batches_held(&stocked_inputs(catalog, tables, site, process));
        if turned == 0 || batches == 0 {
            continue;
        }
        let mut per_unit: BTreeMap<UnitId, u64> = BTreeMap::new();
        for &(unit, hours) in restart::rows_at(&labour, &process) {
            let sum = per_unit.entry(unit).or_insert(0);
            *sum = sum
                .checked_add(hours)
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
        let units: Vec<(u64, u64, i128)> = per_unit
            .iter()
            .map(|(&unit, &per_batch)| {
                let asked = asked_hours.get(&(site, unit)).copied().unwrap_or(0);
                let wage = wages.get(&(site, unit)).copied().unwrap_or(0);
                (asked, per_batch, wage)
            })
            .collect();
        let (reserve, a_batch) = wage_reserve(&units, batches)?;
        if let Some(money) = restart::money_to_put_in(reserve, cash) {
            asks.push(Ask {
                site,
                a_batch,
                money,
                least: if in_part {
                    restart::least_to_put_in(money, a_batch, cash)
                } else {
                    money
                },
                turned,
            });
        }
    }
    Ok(asks)
}

/// Owners put in the wages of their workplaces without cash, in site order, each out of what is left of its
/// `spares`; one receipt a workplace that asked. Whether any money went in.
///
/// # Errors
/// A circuit refusal for arithmetic or a transfer the book refuses.
pub(super) fn put_in_wages(
    catalog: &MaterialCatalog,
    transition: &mut MaterialCircuitTransition,
    (tables, bound): (&CloseTables, &HiringBound),
    (sites, tested): (&BTreeSet<SiteId>, &BTreeSet<SiteId>),
    spares: &mut BTreeMap<AccountId, i128>,
) -> Result<bool> {
    let asks = asks(catalog, transition, (tables, bound), (sites, tested))?;
    let period = transition.state.period;
    let mut moved = false;
    for ask in asks {
        let owner = tables.holder_of(ask.site);
        let left = owner.and_then(|owner| spares.get_mut(&owner));
        let paid = left.map_or(0, |left| restart::paid_out_of(left, ask.money, ask.least));
        if let (true, Some(owner)) = (paid > 0, owner) {
            let CircuitAccounting::Monetary(economy) = &mut transition.state.accounting else {
                return Err(MaterialCircuitError::MonetaryInvariant);
            };
            let transfer = restart::put_in(
                &mut economy.book,
                &mut economy.costs,
                &mut transition.income,
                (owner, ask.site, paid),
            )?;
            transition.money_transfers.push(transfer);
            moved = true;
        }
        transition
            .adjustments
            .push(AdjustmentReceipt::Restart(RestartReceipt {
                period,
                site_id: ask.site,
                test: RestartTest::WithoutCash,
                inputs_short: false,
                owner,
                money: Currency::from_micro_units(paid),
                batch_cost: Currency::from_micro_units(ask.a_batch),
                turned: ask.turned,
            }));
    }
    Ok(moved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_inputs_on_hand_feed_the_least_of_their_batches() {
        // 7 held at 2 a batch and 10 held at 3 a batch: 3 batches.
        assert_eq!(batches_held(&[(7, 2), (10, 3)]), 3);
        // An input a batch does not take is left out; one held short of a batch feeds none.
        assert_eq!(batches_held(&[(0, 0), (10, 3)]), 3);
        assert_eq!(batches_held(&[(1, 2), (10, 3)]), 0);
        // No stocked input: the inputs do not limit the batches.
        assert_eq!(batches_held(&[]), u64::MAX);
    }

    #[test]
    fn the_wages_are_those_of_the_hours_the_inputs_can_use() -> Result<()> {
        // Two hours a batch at $5 and one at $3; 3 batches held. Asked 10 and 2 hours: 6 and 2 are paid.
        let units = [(10, 2, 5_000_000), (2, 1, 3_000_000)];
        assert_eq!(
            wage_reserve(&units, 3)?,
            (6 * 5_000_000 + 2 * 3_000_000, 13_000_000)
        );
        // Asked less than the inputs can use: the hours asked.
        assert_eq!(
            wage_reserve(&[(4, 2, 5_000_000)], 3)?,
            (20_000_000, 10_000_000)
        );
        // Not limited by inputs: the hours asked.
        assert_eq!(
            wage_reserve(&[(4, 2, 5_000_000)], u64::MAX)?,
            (20_000_000, 10_000_000)
        );
        Ok(())
    }
}
