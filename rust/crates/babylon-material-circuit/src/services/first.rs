//! Workplaces' standing orders first (PER-395): in a service market badly short of what its buyers ask, each
//! workplace's request for a service it uses is served at the posted price before anyone bids, so no workplace is
//! outbid for its inputs when little is made. The households and their wants bid for what is left.

use super::admission::{self, Request};
use super::MaterialCircuitError;
use super::MaterialCircuitState;
use super::Result;
use crate::clearing::{FirstRow, MarketMoment, MarketOutcome, MarketTable};
use crate::custom::SharedCustom;
use crate::tiers::HouseholdLists;
use crate::{AccountId, CircuitAccounting, MaterialCatalog};
use babylon_kernel::currency::Currency;

/// What a market's workplaces were served before its bidders.
pub(super) struct Served<'a> {
    /// The posted price they paid.
    pub(super) posted: Currency,
    /// Each workplace's request and the units it was served.
    pub(super) orders: Vec<(&'a Request, u64)>,
    /// The members left to bid.
    pub(super) rest: Vec<&'a Request>,
    /// The supply left to them.
    pub(super) left: u64,
    /// What the workplaces asked and were served, for the market's row.
    pub(super) row: FirstRow,
}

/// A market serves its workplaces first only where it is badly short: where its supply covers less than this share,
/// in parts per million, of what its buyers ask. A market short by less clears as one, as it always did.
pub(crate) const FIRST_BELOW_PPM: u64 = 500_000;

/// Whether the market policy serves workplaces' standing orders first.
pub(super) fn asked_for(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.services_serve_workplaces_first)
}

/// Serve a market's workplaces first, where the policy asks and the market has a supply that covers less than
/// `FIRST_BELOW_PPM` of what its buyers ask: each workplace's request gets, at the posted price, what it asks (no
/// more than its kept hours use) as far as its cash above its floor pays, or where they ask for more than the
/// supply, its share of the supply by what it can pay for. `None` leaves the market to bid as one.
///
/// # Errors
/// `MonetaryInvariant` without a monetary economy; `PurchaseInvariant` for a provider that posts no price; the
/// book's refusals; `Arithmetic` on overflow.
pub(super) fn serve<'a>(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    members: &[&'a Request],
    supply: Option<u64>,
    tables: (&HouseholdLists, &SharedCustom),
) -> Result<Option<Served<'a>>> {
    let custom = tables.1;
    let Some(supply) = supply.filter(|_| asked_for(catalog)) else {
        return Ok(None);
    };
    let (workplaces, rest): (Vec<&Request>, Vec<&Request>) = members
        .iter()
        .copied()
        .partition(|request| matches!(request.buyer, AccountId::Site(_)) && request.tier.is_none());
    let Some(first) = workplaces.first() else {
        return Ok(None);
    };
    let asks = super::tiers::market_asks(state, members, tables)?.asks;
    if u128::from(supply) * 1_000_000 >= u128::from(asks) * u128::from(FIRST_BELOW_PPM) {
        return Ok(None);
    }
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Err(MaterialCircuitError::MonetaryInvariant);
    };
    let posted = admission::quote(state, first.provider, first.good, first.unit)?;
    let mut can = Vec::with_capacity(workplaces.len());
    for request in &workplaces {
        let wanted = request.capped(admission::asked(custom, request)?);
        let usable = economy
            .book
            .cash(request.buyer)?
            .micro_units()
            .saturating_sub(request.floor.micro_units())
            .max(0);
        let affordable = u64::try_from(usable / posted.micro_units()).unwrap_or(u64::MAX);
        can.push(wanted.min(affordable));
    }
    let got = share(supply, &can)?;
    let count = |n: usize| u32::try_from(n).map_err(|_| MaterialCircuitError::Arithmetic);
    let sum = |units: &[u64]| {
        units
            .iter()
            .try_fold(0_u64, |sum, &n| sum.checked_add(n))
            .ok_or(MaterialCircuitError::Arithmetic)
    };
    let served = sum(&got)?;
    let row = FirstRow {
        asked: sum(&can)?,
        served,
        bidders: count(can.iter().filter(|&&n| n > 0).count())?,
        served_bidders: count(got.iter().filter(|&&n| n > 0).count())?,
    };
    Ok(Some(Served {
        posted,
        orders: workplaces.into_iter().zip(got).collect(),
        rest,
        left: supply - served,
        row,
    }))
}

/// Record a market whose members are all workplaces served first: one row of the whole, at the posted price.
///
/// # Errors
/// The table's refusals.
pub(super) fn record_alone(
    period: u64,
    markets: &mut MarketTable,
    moment: MarketMoment,
    supply: u64,
    served: &Served<'_>,
) -> Result<()> {
    let first = served
        .orders
        .first()
        .ok_or(MaterialCircuitError::MarketClearingInvariant)?
        .0;
    let quantities: Vec<u64> = served
        .orders
        .iter()
        .map(|&(_, quantity)| quantity)
        .collect();
    markets.record(
        period,
        moment,
        (first.provider, first.good, first.unit),
        served.posted,
        supply,
        usize::try_from(served.row.bidders).map_err(|_| MaterialCircuitError::Arithmetic)?,
        &MarketOutcome {
            price: served.posted,
            quantities,
            demand_at_quote: served.row.asked,
        },
        Vec::new(),
    )
}

/// Each asker's share of `supply` by what it asks: all of it where the supply covers them, else its share rounded
/// down, the units left over handed one each to the askers in order.
fn share(supply: u64, asks: &[u64]) -> Result<Vec<u64>> {
    let total = asks.iter().map(|&n| u128::from(n)).sum::<u128>();
    if total <= u128::from(supply) {
        return Ok(asks.to_vec());
    }
    let mut got = asks
        .iter()
        .map(|&n| {
            u64::try_from(u128::from(supply) * u128::from(n) / total)
                .map_err(|_| MaterialCircuitError::Arithmetic)
        })
        .collect::<Result<Vec<_>>>()?;
    let mut left = supply - got.iter().sum::<u64>();
    // Every asker of more than nothing was rounded below its ask, and fewer units are left than such askers.
    for (units, &ask) in got.iter_mut().zip(asks) {
        if left == 0 {
            break;
        }
        if *units < ask {
            *units += 1;
            left -= 1;
        }
    }
    Ok(got)
}

#[cfg(test)]
mod tests {
    use super::share;

    #[test]
    fn a_covered_ask_gets_all_and_a_short_supply_is_shared_by_the_asks() {
        assert_eq!(share(10, &[3, 4]).expect("it fits"), [3, 4]);
        assert_eq!(share(10, &[10, 0, 10]).expect("it fits"), [5, 0, 5]);
        // 7 of 3, 3 and 3: 2 each rounded down, the one left goes to the first.
        assert_eq!(share(7, &[3, 3, 3]).expect("it fits"), [3, 2, 2]);
        assert_eq!(share(0, &[3, 3]).expect("it fits"), [0, 0]);
    }
}
