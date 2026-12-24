//! Restocking rows sized to the labour employed (PER-379, part 4).
//!
//! The opening writes each restocking row for the opening workforce: a row's maximum purchase is its part of one
//! period's need and its target is that need times the buffer in periods. A market policy that sets
//! `inputs_follow_labour` keeps those figures only as the buffer and as the makers' shares. At each restocking
//! the rows of a goods input of a process at the buyer are multiplied by `need / opening need`, rounded up:
//! `need` is what the site's processes use of the good in a period at the labour their standing plan asks, and
//! `opening need` is the sum of the rows' maximum purchases. The batches a process asks labour for are those of
//! its standing plan that its equipment can run in the next period, as many of them as the site's cash pays for
//! in wages and in stored inputs at their prices (its processes in order of id, each after the ones before it),
//! and at least one. The restocking runs before the next plan is made, so the plan read is the standing one.
//! Rows for a good that no process at the buyer uses are left as they are, and so are those of a good the buyer
//! sells and does not make: a workplace that is also its place's shop restocks for its customers, whose wants its
//! own labour does not measure. Every number is whole.
//!
//! The money a row keeps back is the opening workforce's pay, so that a workplace that shrinks can hire again. One
//! where nobody on a wage is at work has no pay to keep back for: it buys its inputs with what it has. Held to the
//! opening's payroll it would stand with money in the till, bare shelves and nobody hired, and never open again.

use std::collections::{BTreeMap, BTreeSet};

use super::{ReplenishmentPolicy, Result};
use crate::financial::credit::Owing;
use crate::{
    AccountId, CircuitAccounting, GoodId, InputOutputCoefficient, LaborCoefficient,
    LaborCompensation, MaterialCatalog, MaterialCircuitError, MaterialCircuitState,
    MonetaryCircuit, ProcessId, ProcessOutput, SiteId, UnitId,
};
use babylon_kernel::currency::Currency;

/// One buyer's stock of a good: the site, the good and the unit.
type StockKey = (SiteId, GoodId, UnitId);

/// Whether the catalog's market policy lets inputs follow the labour employed.
pub(crate) fn asked_for(catalog: &MaterialCatalog) -> bool {
    crate::services::follows_labour(catalog)
}

/// What each site's processes use of each stored input in a period at the batches `asked` gives for a process,
/// and at least one batch of each. A process that takes no labour has no labour to follow: it adds nothing, and
/// rows that only it uses are left as they are.
fn needs(
    outputs: &[ProcessOutput],
    labour: &[LaborCoefficient],
    inputs: &[InputOutputCoefficient],
    mut asked: impl FnMut(ProcessId) -> u64,
) -> Result<BTreeMap<StockKey, u128>> {
    let takes_labour: BTreeSet<ProcessId> = labour.iter().map(|row| row.process_id).collect();
    let mut batches = BTreeMap::new();
    for output in outputs {
        if takes_labour.contains(&output.process_id) {
            batches.insert(
                output.process_id,
                (output.site_id, asked(output.process_id).max(1)),
            );
        }
    }
    let mut needs = BTreeMap::<StockKey, u128>::new();
    for input in inputs {
        let Some(&(site, run)) = batches.get(&input.process_id) else {
            continue;
        };
        let need = needs
            .entry((site, input.good_id, input.unit_id))
            .or_default();
        *need = need
            .checked_add(u128::from(run) * u128::from(input.quantity_per_batch))
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    Ok(needs)
}

/// `quantity x price`, added to a process's cost of a batch.
fn add_cost(
    costs: &mut BTreeMap<ProcessId, i128>,
    process: ProcessId,
    quantity: u64,
    price: i128,
) -> Result<()> {
    let entry = costs.entry(process).or_insert(0);
    *entry = i128::from(quantity)
        .checked_mul(price)
        .and_then(|cost| entry.checked_add(cost))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(())
}

/// The batches each process asks labour for: those of its standing plan that its equipment can run in the next
/// period, as many as the site's cash pays for in wages and in stored inputs, its processes in order of id.
fn asked_batches(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    stored: &[InputOutputCoefficient],
) -> Result<BTreeMap<ProcessId, u64>> {
    let mut asked = BTreeMap::new();
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Ok(asked);
    };
    let Some(recurring) = economy.recurring.as_ref() else {
        return Ok(asked);
    };
    let next_period = state
        .period
        .checked_add(1)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let sites: BTreeMap<ProcessId, SiteId> = catalog
        .process_outputs
        .iter()
        .map(|row| (row.process_id, row.site_id))
        .collect();
    let wages = super::spare_money::wages(economy, state.period)?;
    let prices = crate::equipment::need::input_prices(catalog, state)?;
    let mut per_batch = BTreeMap::new();
    for row in crate::technique::labour_rows(catalog, state)?.iter() {
        if let Some(&site) = sites.get(&row.process_id) {
            let wage = wages.get(&(site, row.unit_id)).copied().unwrap_or(0);
            add_cost(&mut per_batch, row.process_id, row.quantity_per_batch, wage)?;
        }
    }
    for row in stored {
        if let Some(&site) = sites.get(&row.process_id) {
            let price = prices
                .get(&(site, row.good_id, row.unit_id))
                .copied()
                .unwrap_or(0);
            add_cost(
                &mut per_batch,
                row.process_id,
                row.quantity_per_batch,
                price,
            )?;
        }
    }
    let owing = Owing::of(&economy.financial.bills)?;
    let mut spent = BTreeMap::<SiteId, i128>::new();
    for plan in &recurring.production {
        let Some(&site) = sites.get(&plan.process_id) else {
            continue;
        };
        let capacity =
            crate::capacity::process_available(catalog, state, plan.process_id, site, next_period)?;
        let per = per_batch.get(&plan.process_id).copied().unwrap_or(0);
        let cash = economy.book.cash(AccountId::Site(site))?.micro_units();
        let cash = owing.after_bills(site, cash);
        let paid = spent.entry(site).or_insert(0);
        let batches = crate::adjustment::batches_within(
            plan.planned_batches.min(capacity),
            per,
            *paid,
            cash,
        )?;
        *paid = i128::from(batches)
            .checked_mul(per)
            .and_then(|cost| paid.checked_add(cost))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        asked.insert(plan.process_id, batches);
    }
    Ok(asked)
}

/// `ceil(value x need / opening)`.
fn scaled(value: u64, need: u128, opening: u128) -> Result<u64> {
    let product = u128::from(value)
        .checked_mul(need)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    u64::try_from(product.div_ceil(opening)).map_err(|_| MaterialCircuitError::Arithmetic)
}

/// Size the rows whose good a process at the buyer uses to `needs`; the others are left as they are.
fn size_to(policies: &mut [ReplenishmentPolicy], needs: &BTreeMap<StockKey, u128>) -> Result<()> {
    let mut opening = BTreeMap::<StockKey, u128>::new();
    for row in policies.iter() {
        *opening
            .entry((row.buyer_site_id, row.good_id, row.unit_id))
            .or_default() += u128::from(row.maximum_purchase);
    }
    for row in policies {
        let key = (row.buyer_site_id, row.good_id, row.unit_id);
        let (Some(&need), Some(&opening)) = (needs.get(&key), opening.get(&key)) else {
            continue;
        };
        if opening == 0 {
            continue;
        }
        row.target_stock = scaled(row.target_stock, need, opening)?;
        row.maximum_purchase = scaled(row.maximum_purchase, need, opening)?;
    }
    Ok(())
}

/// Size a pass's copy of the restocking rows to the labour the standing plans ask. The stored rows are not
/// changed: they stay the opening's, read again at the next restocking.
///
/// # Errors
/// `Arithmetic` for a figure that does not fit; the circuit's own refusals of a capacity or a cash read.
pub(crate) fn size(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    policies: &mut [ReplenishmentPolicy],
) -> Result<()> {
    let stored: Vec<InputOutputCoefficient> = catalog
        .input_coefficients
        .iter()
        .filter(|row| !crate::services::is_service(catalog, row.good_id, row.unit_id))
        .cloned()
        .collect();
    let asked = asked_batches(catalog, state, &stored)?;
    let mut needs = needs(
        &catalog.process_outputs,
        &crate::technique::labour_rows(catalog, state)?,
        &stored,
        |process| asked.get(&process).copied().unwrap_or(0),
    )?;
    if let CircuitAccounting::Monetary(economy) = &state.accounting {
        let offers = economy.recurring.iter().flat_map(|r| &r.offers);
        leave_the_shops(
            &mut needs,
            &catalog.process_outputs,
            offers.map(|offer| (offer.site_id, offer.good_id, offer.unit_id)),
        );
        free_the_unstaffed(policies, &staffed(economy, state.period));
    }
    size_to(policies, &needs)
}

/// The workplaces where someone on a wage worked in `period`.
fn staffed(economy: &MonetaryCircuit, period: u64) -> BTreeSet<SiteId> {
    let at_work: BTreeSet<_> = economy
        .member_labor
        .iter()
        .filter(|row| row.period == period && row.available_hours > 0)
        .map(|row| row.member_id)
        .collect();
    economy
        .employment
        .iter()
        .filter(|terms| {
            matches!(terms.compensation, LaborCompensation::Wage(rate) if rate.micro_units() > 0)
                && at_work.contains(&terms.member_id)
        })
        .map(|terms| terms.site_id)
        .collect()
}

/// Lets a buyer with nobody on a wage at work spend what its rows keep back for the payroll.
fn free_the_unstaffed(policies: &mut [ReplenishmentPolicy], staffed: &BTreeSet<SiteId>) {
    for row in policies {
        if !staffed.contains(&row.buyer_site_id) {
            row.cash_floor = Currency::from_micro_units(0);
        }
    }
}

/// Takes out the needs of each good a site `offers` and does not make.
fn leave_the_shops(
    needs: &mut BTreeMap<StockKey, u128>,
    outputs: &[ProcessOutput],
    offers: impl Iterator<Item = StockKey>,
) {
    let made: BTreeSet<StockKey> = outputs
        .iter()
        .map(|row| (row.site_id, row.good_id, row.unit_id))
        .collect();
    for sold in offers.filter(|key| !made.contains(key)) {
        needs.remove(&sold);
    }
}

#[cfg(test)]
mod tests {
    use super::{free_the_unstaffed, leave_the_shops, needs, scaled, size_to};
    use crate::{
        GoodId, InputOutputCoefficient, LaborCoefficient, ProcessId, ProcessOutput,
        ReplenishmentPolicy, SiteId, UnitId,
    };
    use babylon_kernel::currency::Currency;
    use std::collections::{BTreeMap, BTreeSet};

    fn site(byte: u8) -> SiteId {
        SiteId::from_bytes([byte; 32])
    }

    fn good(byte: u8) -> GoodId {
        GoodId::from_bytes([byte; 32])
    }

    fn unit() -> UnitId {
        UnitId::from_bytes([9; 32])
    }

    fn process() -> ProcessId {
        ProcessId::from_bytes([1; 32])
    }

    /// A process at site 1 that takes four hours and three units of good 2 a batch, asked for `batches`.
    fn need_of(batches: u64) -> BTreeMap<(SiteId, GoodId, UnitId), u128> {
        needs(
            &[ProcessOutput {
                process_id: process(),
                site_id: site(1),
                good_id: good(5),
                unit_id: unit(),
                quantity_per_batch: 1,
            }],
            &[LaborCoefficient {
                process_id: process(),
                unit_id: unit(),
                quantity_per_batch: 4,
            }],
            &[InputOutputCoefficient {
                process_id: process(),
                good_id: good(2),
                unit_id: unit(),
                quantity_per_batch: 3,
            }],
            |_| batches,
        )
        .expect("the needs")
    }

    fn row(supplier: u8, good_byte: u8, target: u64, maximum: u64) -> ReplenishmentPolicy {
        ReplenishmentPolicy {
            buyer_site_id: site(1),
            supplier_site_id: site(supplier),
            good_id: good(good_byte),
            unit_id: unit(),
            target_stock: target,
            maximum_purchase: maximum,
            cash_floor: Currency::from_micro_units(0),
        }
    }

    #[test]
    fn the_need_is_the_use_of_the_batches_asked() {
        assert_eq!(need_of(10)[&(site(1), good(2), unit())], 30);
    }

    #[test]
    fn a_process_without_labour_has_no_need() {
        let needs = needs(
            &[ProcessOutput {
                process_id: process(),
                site_id: site(1),
                good_id: good(5),
                unit_id: unit(),
                quantity_per_batch: 1,
            }],
            &[],
            &[InputOutputCoefficient {
                process_id: process(),
                good_id: good(2),
                unit_id: unit(),
                quantity_per_batch: 3,
            }],
            |_| 10,
        )
        .expect("the needs");
        assert!(needs.is_empty());
    }

    #[test]
    fn the_need_is_one_batch_at_least() {
        assert_eq!(need_of(0)[&(site(1), good(2), unit())], 3);
    }

    #[test]
    fn a_workplace_that_sells_what_it_uses_restocks_for_its_customers() {
        let outputs = [ProcessOutput {
            process_id: process(),
            site_id: site(1),
            good_id: good(5),
            unit_id: unit(),
            quantity_per_batch: 1,
        }];
        let key = |byte| (site(1), good(byte), unit());
        let mut needs = need_of(10);
        leave_the_shops(&mut needs, &outputs, [key(5)].into_iter());
        assert_eq!(needs[&key(2)], 30, "its own product is no shop's good");
        leave_the_shops(&mut needs, &outputs, [key(2)].into_iter());
        let mut rows = [row(2, 2, 120, 40)];
        size_to(&mut rows, &needs).expect("sized");
        assert_eq!((rows[0].target_stock, rows[0].maximum_purchase), (120, 40));
    }

    #[test]
    fn only_a_workplace_with_nobody_at_work_spends_what_it_keeps_back() {
        let kept = |staffed: BTreeSet<SiteId>| {
            let mut rows = [row(2, 2, 120, 40)];
            rows[0].cash_floor = Currency::from_micro_units(90);
            free_the_unstaffed(&mut rows, &staffed);
            rows[0].cash_floor.micro_units()
        };
        assert_eq!(kept(BTreeSet::from([site(1)])), 90, "someone is at work");
        assert_eq!(kept(BTreeSet::new()), 0, "nobody is at work");
    }

    #[test]
    fn a_figure_is_scaled_and_rounded_up() {
        assert_eq!(scaled(60, 30, 60), Ok(30));
        assert_eq!(scaled(7, 1, 3), Ok(3));
        assert_eq!(scaled(0, 5, 3), Ok(0));
    }

    #[test]
    fn rows_follow_the_need_down_and_up_and_keep_buffer_and_shares() {
        // The opening needs 60 a period from two makers, 40 and 20, with a buffer of two periods.
        let opening = [row(2, 2, 120, 40), row(3, 2, 120, 20)];
        let mut fewer = opening.clone();
        size_to(&mut fewer, &need_of(10)).expect("sized");
        assert_eq!(
            fewer
                .iter()
                .map(|r| (r.target_stock, r.maximum_purchase))
                .collect::<Vec<_>>(),
            [(60, 20), (60, 10)]
        );
        let mut more = opening.clone();
        size_to(&mut more, &need_of(40)).expect("sized");
        assert_eq!(
            more.iter()
                .map(|r| (r.target_stock, r.maximum_purchase))
                .collect::<Vec<_>>(),
            [(240, 80), (240, 40)]
        );
    }

    #[test]
    fn rows_of_a_good_no_process_uses_are_left() {
        let mut rows = [row(2, 7, 120, 40)];
        size_to(&mut rows, &need_of(10)).expect("sized");
        assert_eq!((rows[0].target_stock, rows[0].maximum_purchase), (120, 40));
    }
}
