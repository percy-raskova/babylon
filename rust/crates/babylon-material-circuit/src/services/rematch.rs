//! Service inputs from the market, the admission's part (PER-370): where the market policy asks, every provider
//! of a product in the order of paying offers what its plan can make in its stage, and what a business asked of
//! its own provider and was not admitted is offered to the other providers of the product that have units left.

use super::admission::{self, Request};
use super::{
    GoodId, MaterialCircuitError, MaterialCircuitState, Result, ServicePerformanceReceipt,
    ServiceStage, UnitId,
};
use crate::inventory::InventoryLedger;
use crate::{AccountId, CircuitAccounting, MaterialCatalog, MoneyTransferReceipt, OrderId, SiteId};
use babylon_kernel::content_digest;
use babylon_kernel::currency::Currency;
use std::collections::{BTreeMap, BTreeSet};

/// One provider's product: the site, the good and the unit.
type Product = (SiteId, GoodId, UnitId);

/// The providers of each product with units left: the posted price and the site, in the order they are offered.
type Sellers = BTreeMap<(GoodId, UnitId), Vec<(i128, SiteId)>>;

/// Whether the catalog's market policy takes service inputs from the market.
pub(super) fn asked_for(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.service_inputs_from_the_market)
}

/// Exact identity of the order that sells to a business, at another provider, what its request `base` asked of
/// its own provider and was not admitted.
#[must_use]
pub fn recurring_service_rematch_order_id(base: OrderId, provider: SiteId) -> OrderId {
    let mut bytes = b"babylon.recurring-service-rematch.v1\0".to_vec();
    bytes.extend_from_slice(&base.as_bytes());
    bytes.extend_from_slice(&provider.as_bytes());
    OrderId::from_bytes(content_digest::sha256_of(&bytes))
}

/// Every product of the phase in the order of paying joins `open`: its provider offers what its plan can make,
/// and its batches are cut to what was admitted once the stage's markets are admitted.
pub(super) fn offering(
    catalog: &MaterialCatalog,
    phase: ServiceStage,
    open: &mut BTreeSet<Product>,
) -> Result<()> {
    let policy = admission::market_policy(catalog)?;
    for output in &catalog.process_outputs {
        if super::stage(catalog, output)? == Some(phase)
            && policy.place(output.good_id, output.unit_id).is_some()
        {
            open.insert((output.site_id, output.good_id, output.unit_id));
        }
    }
    Ok(())
}

/// What each provider of a product in the order of paying has left of its potential output once the stage's
/// markets have cleared: the potential less everything admitted of it for the period.
fn left_after_markets(
    catalog: &MaterialCatalog,
    period: u64,
    potential: &InventoryLedger,
    performance: &[ServicePerformanceReceipt],
) -> Result<BTreeMap<Product, u64>> {
    let policy = admission::market_policy(catalog)?;
    let mut left: BTreeMap<Product, u64> = potential
        .iter()
        .filter(|((_, good, unit), _)| policy.place(*good, *unit).is_some())
        .map(|(&product, &quantity)| (product, quantity))
        .collect();
    for row in performance.iter().filter(|row| row.period == period) {
        if let Some(have) = left.get_mut(&(row.provider_site_id, row.good_id, row.unit_id)) {
            *have = have.saturating_sub(row.admitted_quantity);
        }
    }
    Ok(left)
}

/// The providers with units left, by product, the lowest posted price first and the lower site id on a tie.
fn sellers_by_price(
    state: &MaterialCircuitState,
    left: &BTreeMap<Product, u64>,
) -> Result<Sellers> {
    let mut sellers = Sellers::new();
    for (&(site, good, unit), _) in left.iter().filter(|(_, &have)| have > 0) {
        let price = admission::quote(state, site, good, unit)?.micro_units();
        if price > 0 {
            sellers.entry((good, unit)).or_default().push((price, site));
        }
    }
    for rows in sellers.values_mut() {
        rows.sort_unstable();
    }
    Ok(sellers)
}

/// The whole units a buyer's cash above its floor pays for at `price`.
fn affordable(state: &MaterialCircuitState, request: &Request, price: i128) -> Result<u64> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Err(MaterialCircuitError::MonetaryInvariant);
    };
    let purse = economy.book.cash(request.buyer)?.micro_units();
    let purse = request.beside.map_or_else(
        || request.purse(purse),
        |(_, _, next)| {
            purse
                .saturating_sub(request.floor.micro_units())
                .saturating_sub(next)
                .max(0)
        },
    );
    Ok(u64::try_from(purse / price).unwrap_or(u64::MAX))
}

/// Offer what the businesses of one phase asked of their own providers and were not admitted to the other
/// providers of each product.
///
/// A request is offered only where its own provider has nothing left after its market: the shortfall is then the
/// provider's, not the buyer's money. The requests go in their order (buyer, product, provider); each is offered
/// to the providers of the product with units left, the lowest posted price first and the lower site id on a
/// tie, at that provider's posted price, in whole units, as far as the buyer's cash above its floor pays. Each
/// sale is its own funded order and receipt, asked and admitted for what was sold. A household's request, a want
/// and a product left out of the order of paying are not offered.
///
/// # Errors
/// `MarketClearingInvariant` without a market policy; `PurchaseInvariant` for a provider that posts no price;
/// the book's refusals of a reserve; `DuplicateRow` for an order that exists already.
pub(super) fn rematch(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    requests: &[Request],
    output: (ServiceStage, &InventoryLedger),
    order_ids: &mut BTreeSet<OrderId>,
    out: (
        &mut Vec<ServicePerformanceReceipt>,
        &mut Vec<MoneyTransferReceipt>,
    ),
) -> Result<()> {
    let (phase, potential) = output;
    let (receipts, movements) = out;
    let mut left = left_after_markets(catalog, state.period, potential, receipts)?;
    // What each provider had left when its own market closed; it does not move while the requests are offered.
    let after_own = left.clone();
    let sellers = sellers_by_price(state, &left)?;
    let short: BTreeMap<OrderId, u64> = receipts
        .iter()
        .filter(|row| row.period == state.period)
        .map(|row| {
            (
                row.order_id,
                row.requested_quantity.saturating_sub(row.admitted_quantity),
            )
        })
        .collect();
    for request in requests {
        if !matches!(request.buyer, AccountId::Site(_))
            || request.tier.is_some()
            || admission::phase_of(catalog, request.good, request.unit)? != phase
        {
            continue;
        }
        let own = (request.provider, request.good, request.unit);
        if after_own.get(&own).is_some_and(|&have| have > 0) {
            continue;
        }
        let Some(rows) = sellers.get(&(request.good, request.unit)) else {
            continue;
        };
        // What a struck workplace held back is not offered elsewhere either (PER-395).
        let mut unmet = short
            .get(&request.order_id)
            .copied()
            .unwrap_or(0)
            .saturating_sub(request.held());
        for &(price, site) in rows {
            if unmet == 0 {
                break;
            }
            let key = (site, request.good, request.unit);
            let have = left.get(&key).copied().unwrap_or(0);
            if site == request.provider || have == 0 {
                continue;
            }
            let afford = affordable(state, request, price)?;
            if afford == 0 {
                // The rows rise in price: no later one is within the buyer's cash either.
                break;
            }
            let take = unmet.min(have).min(afford);
            let moved = Request {
                order_id: recurring_service_rematch_order_id(request.order_id, site),
                buyer: request.buyer,
                provider: site,
                good: request.good,
                unit: request.unit,
                requested: take,
                floor: request.floor,
                tier: None,
                most: None,
                one_household: None,
                beside: None,
            };
            receipts.push(admission::book_order(
                state,
                order_ids,
                &moved,
                (take, take, Currency::from_micro_units(price)),
                movements,
            )?);
            left.insert(key, have - take);
            unmet -= take;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rematch_order_is_named_by_its_request_and_its_provider() {
        let base = OrderId::from_bytes([3; 32]);
        let first = SiteId::from_bytes([5; 32]);
        let second = SiteId::from_bytes([6; 32]);
        let id = recurring_service_rematch_order_id(base, first);
        assert_eq!(id, recurring_service_rematch_order_id(base, first));
        assert_ne!(id, recurring_service_rematch_order_id(base, second));
        assert_ne!(
            id,
            recurring_service_rematch_order_id(OrderId::from_bytes([4; 32]), first)
        );
        assert_ne!(id, base);
    }
}
