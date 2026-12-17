//! Equipment paid at delivery (PER-379, part 2): the buyer's money leaves its cash when a maker sends, not when
//! the buyer orders.
//!
//! A market policy that sets `equipment_paid_at_delivery` reserves no money for an equipment order. Before the
//! pass that sends orders, each such order is funded for the units its buyer's cash pays at the maker's posted
//! price, and a maker is asked only for funded units. After the pass the money of the funded units the maker
//! did not send returns to the buyer. So an order's principal holds exactly the units sent: a local hand-over
//! is paid in the same close, and a routed lot stays reserved while it travels. Every number is whole.

use std::collections::BTreeMap;

use super::Result;
use crate::{
    AccountId, CircuitAccounting, DeliveryPaymentReceipt, GoodId, MaterialCatalog,
    MaterialCircuitError, MaterialCircuitState, MoneyTransferReceipt, OrderId, OutboundOrderId,
    PurchaseEscrow, SiteId, UnitId,
};
use babylon_kernel::currency::Currency;

/// Whether the catalog's market policy pays equipment at delivery.
pub(crate) fn asked_for(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.equipment_paid_at_delivery)
}

/// Fund the units a maker may send in this close: for each order whose principal holds fewer units than were
/// ordered (an order paid at delivery), in order of id, as many of the missing units as the buyer's cash pays.
/// The price is the principal's where units were sent before, else the maker's posted price. What was
/// funded is returned for `release_unsent`: a receipt for each order, with nothing yet sent.
///
/// # Errors
/// The book's refusals; `Arithmetic` on overflow.
pub(crate) fn fund_sendable(
    state: &mut MaterialCircuitState,
    transfers: &mut Vec<MoneyTransferReceipt>,
) -> Result<Vec<DeliveryPaymentReceipt>> {
    let period = state.period;
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Ok(Vec::new());
    };
    let offers: BTreeMap<(SiteId, GoodId, UnitId), _> = economy
        .recurring
        .iter()
        .flat_map(|recurring| recurring.offers.iter())
        .map(|row| ((row.site_id, row.good_id, row.unit_id), row.unit_price))
        .collect();
    let mut funded = Vec::new();
    for order in &state.orders {
        let id = OutboundOrderId::Delivery(order.order_id);
        let standing = economy.book.purchase(id).ok().cloned();
        let held = standing.as_ref().map_or(0, |row| row.quantity);
        let missing = order.ordered.saturating_sub(held);
        if missing == 0 {
            continue;
        }
        // Where the buyer advanced a part of the price at the order, a unit sent costs the rest (PER-379).
        let advance = super::advance::of_a_unit(&economy.book, order.order_id);
        let Some(price) = standing.as_ref().map(|row| row.unit_price).or_else(|| {
            offers
                .get(&(order.supplier_site_id, order.good_id, order.unit_id))
                .map(|posted| {
                    Currency::from_micro_units(posted.micro_units().saturating_sub(advance))
                })
        }) else {
            continue;
        };
        if price.micro_units() <= 0 {
            continue;
        }
        let buyer = AccountId::Site(order.buyer_site_id);
        let cash = economy.book.cash(buyer)?.micro_units().max(0);
        let units = u64::try_from((cash / price.micro_units()).min(i128::from(missing)))
            .map_err(|_| MaterialCircuitError::Arithmetic)?;
        if units == 0 {
            continue;
        }
        transfers.push(if standing.is_some() {
            economy.book.add_purchase_units(id, units)?
        } else {
            economy.book.reserve_purchase(PurchaseEscrow::new(
                id,
                buyer,
                AccountId::Site(order.supplier_site_id),
                units,
                price,
            )?)?
        });
        funded.push(DeliveryPaymentReceipt {
            period,
            order_id: order.order_id,
            maker_site_id: order.supplier_site_id,
            buyer_site_id: order.buyer_site_id,
            funded_units: units,
            sent_units: 0,
            unit_price: price,
            advance_per_unit: Currency::from_micro_units(advance),
        });
    }
    Ok(funded)
}

/// The money of the funded units the pass did not send returns to the buyer: each funded order's principal
/// shrinks to the units sent, and one of which nothing was ever sent leaves the book. Each receipt takes
/// the units of its funding that were sent.
///
/// # Errors
/// The book's refusals; `EquipmentInvariant` where more of an order's funding returns than was funded.
pub(crate) fn release_unsent(
    state: &mut MaterialCircuitState,
    funded: &mut [DeliveryPaymentReceipt],
    transfers: &mut Vec<MoneyTransferReceipt>,
) -> Result<()> {
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Ok(());
    };
    let mut receipts: BTreeMap<OrderId, &mut DeliveryPaymentReceipt> =
        funded.iter_mut().map(|row| (row.order_id, row)).collect();
    for order in &state.orders {
        let Some(receipt) = receipts.remove(&order.order_id) else {
            continue;
        };
        let id = OutboundOrderId::Delivery(order.order_id);
        let unsent = economy
            .book
            .purchase(id)?
            .quantity
            .saturating_sub(order.shipped);
        receipt.sent_units = receipt
            .funded_units
            .checked_sub(unsent)
            .ok_or(MaterialCircuitError::EquipmentInvariant)?;
        if unsent > 0 {
            transfers.push(economy.book.cancel_purchase_units(id, unsent)?.transfer);
        }
    }
    // An order the pass completed and took out of the state had every funded unit sent.
    for receipt in receipts.into_values() {
        receipt.sent_units = receipt.funded_units;
    }
    Ok(())
}
