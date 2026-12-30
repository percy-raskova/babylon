//! The market's own close: after owners are paid and before machines are ordered.

use super::book;
use super::price::{self, Sale};
use super::{ShareLineId, ShareMarket, ShareMarketTerms};
use crate::financial::Result;
use crate::valuation::CostClose;
use crate::{CircuitAccounting, MaterialCatalog, MaterialCircuitState, SharedCapacitySupply};

/// The closes behind a first price. What a company did before them is no part of its record: a game's first turns are
/// still finding their level, and a loss made in them says nothing of what the company earns.
const CLOSES_BEHIND_A_FIRST_PRICE: u64 = 3;

/// How many closes the record holds at the close of `period`, with that one. A close before the record begins stands
/// for itself alone.
pub(super) fn recorded(terms: &ShareMarketTerms, period: u64) -> u64 {
    let begins = terms
        .opens_at
        .saturating_sub(CLOSES_BEHIND_A_FIRST_PRICE)
        .saturating_add(1);
    period.saturating_sub(begins).saturating_add(1).max(1)
}

/// Whether a line's shares can be sold at the close of `period`.
fn sale(
    terms: &ShareMarketTerms,
    line: ShareLineId,
    period: u64,
    limits: &[SharedCapacitySupply],
) -> Sale {
    let cut_off = |way| {
        limits
            .iter()
            .any(|limit| limit.corridor_id == way && limit.grams_per_period == 0)
    };
    if period < terms.opens_at {
        return Sale::NotOpen;
    }
    match line {
        ShareLineId::PlantsAbroad(way) if cut_off(way) => Sale::CutOff,
        _ => Sale::Open(period - terms.opens_at + 1),
    }
}

/// Write the period's results into the market's record and set every price anew. It reads the period and moves
/// nothing else.
pub(crate) fn close(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    costs: &CostClose,
    limits: &[SharedCapacitySupply],
) -> Result<()> {
    let Some(terms) = catalog
        .market_clearing
        .as_ref()
        .and_then(|policy| policy.share_market.as_ref())
    else {
        return Ok(());
    };
    let period = state.period;
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Ok(());
    };
    let before = economy.financial.share_market.as_ref();
    let counted = recorded(terms, period);
    let mut lines = Vec::new();
    for (id, takings) in book::takings(terms, economy, costs)? {
        let held = before.and_then(|market| market.line(id));
        let sale = sale(terms, id, period, limits);
        lines.push(price::after(terms, (id, held), &takings, (counted, sale))?);
    }
    let index = if period < terms.opens_at {
        0
    } else {
        price::index_after(terms, before, &lines)?
    };
    economy.financial.share_market = Some(ShareMarket { index, lines });
    Ok(())
}
