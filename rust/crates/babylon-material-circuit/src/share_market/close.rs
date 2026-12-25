//! The market's own close: after owners are paid and before machines are ordered.

use super::book::takings;
use super::price::{after, index_after, Sale};
use super::{ShareLineId, ShareMarket, ShareMarketTerms};
use crate::financial::Result;
use crate::valuation::CostClose;
use crate::{CircuitAccounting, MaterialCatalog, MaterialCircuitState, SharedCapacitySupply};

/// Whether a line's shares can be sold at the close of `period`.
fn sale(
    terms: &ShareMarketTerms,
    line: ShareLineId,
    period: u64,
    limits: &[SharedCapacitySupply],
) -> Sale {
    let cut_off = |lane| {
        limits
            .iter()
            .any(|limit| limit.corridor_id == lane && limit.grams_per_period == 0)
    };
    if period < terms.opens_at {
        return Sale::NotOpen;
    }
    match line {
        ShareLineId::PlantsAbroad(lane) if cut_off(lane) => Sale::CutOff,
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
    let mut lines = Vec::new();
    for (id, takings) in takings(terms, economy, costs)? {
        let held = before.and_then(|market| market.line(id));
        let sale = sale(terms, id, period, limits);
        lines.push(after(terms, (id, held), &takings, (period, sale))?);
    }
    let index = if period < terms.opens_at {
        0
    } else {
        index_after(terms, before, &lines)?
    };
    economy.financial.share_market = Some(ShareMarket { index, lines });
    Ok(())
}
