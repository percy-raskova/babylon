//! Equipment paid at delivery (PER-379) as the period reader reads it: what the writer's rules of
//! `equipment/delivery.rs`, `equipment/advance.rs` and `equipment/makers.rs` move, read from the stored delivery
//! payment and advance return receipts (adjustment kinds 10 and 9) and the period's money transfers.
//!
//! An equipment order paid at delivery reserves nothing when it is placed. Before the pass that sends orders,
//! each is funded for the units its buyer's cash pays at the maker's price less the advance; after the pass the
//! money of the funded units not sent returns, so the order's principal holds exactly the units sent. Where the
//! advance is asked, a new order's buyer pays its maker the advance at the order through a record principal that
//! holds no money and lives as long as the order. Where any maker fills an order, last close's units not sent are
//! withdrawn at this close and the maker pays their advance back, as far as its cash pays, through a principal
//! that never outlives the step; a lost unit's advance is paid back whole.

use super::period::OfferKey;
use super::{PeriodOrders, ProductionProjectionError, Result};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, AdvanceReturnReceipt, DeliveryPaymentReceipt, InvestmentReceipt,
    MaterialCatalog, MaterialCircuitState, MonetaryBook, MoneyLocation, MoneyTransferPurpose,
    OrderId, OrderRow, OutboundOrderId, PurchaseEscrow, EQUIPMENT_ADVANCE_PARTS,
};
use babylon_tick::material_world::MaterialTickReceipts;
use std::collections::{BTreeMap, BTreeSet};

const fn refused() -> ProductionProjectionError {
    ProductionProjectionError::State
}

/// What the catalog's market policy asks of equipment orders.
#[derive(Clone, Copy)]
pub(super) struct Terms {
    pub(super) at_delivery: bool,
    advanced: bool,
    any_maker: bool,
}

impl Terms {
    pub(super) fn of(catalog: &MaterialCatalog) -> Self {
        let policy = catalog.market_clearing.as_ref();
        let at_delivery = policy.is_some_and(|policy| policy.equipment_paid_at_delivery);
        Self {
            at_delivery,
            advanced: at_delivery && policy.is_some_and(|policy| policy.equipment_advance_at_order),
            any_maker: policy.is_some_and(|policy| policy.equipment_from_any_maker),
        }
    }
}

/// The identities of the equipment purchases of the catalog's processes, of every period up to `period`.
fn purchase_ids(catalog: &MaterialCatalog, period: u64) -> BTreeSet<OrderId> {
    let Some(equipment) = super::super::equipment::get(catalog) else {
        return BTreeSet::new();
    };
    equipment
        .investment_policies
        .iter()
        .flat_map(|policy| {
            (0..=period).map(|placed| {
                babylon_material_circuit::equipment_purchase_order_id(placed, policy.process_id)
            })
        })
        .collect()
}

/// The equipment orders of the period, by the identities of their purchases.
pub(super) fn equipment_orders(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    orders: &PeriodOrders,
) -> BTreeSet<OrderId> {
    let ids = purchase_ids(catalog, prior.period);
    orders
        .deliveries
        .keys()
        .filter(|id| ids.contains(id))
        .copied()
        .collect()
}

/// The advance of one unit recorded on an order; nothing where it has none.
fn advance_of(book: &MonetaryBook, order: OrderId) -> i128 {
    book.purchase(OutboundOrderId::Delivery(
        babylon_material_circuit::equipment_advance_order_id(order),
    ))
    .map_or(0, |row| row.unit_price.micro_units())
}

/// The period's stored receipts of one kind, by order: one an order at most, of the period.
fn by_order<'a, T>(
    receipts: &'a MaterialTickReceipts,
    period: u64,
    pick: impl Fn(&'a AdjustmentReceipt) -> Option<(&'a T, u64, OrderId)>,
) -> Result<BTreeMap<OrderId, &'a T>> {
    let mut rows = BTreeMap::new();
    for row in &receipts.adjustments {
        let Some((row, at, order)) = pick(row) else {
            continue;
        };
        if at != period || rows.insert(order, row).is_some() {
            return Err(refused());
        }
    }
    Ok(rows)
}

fn payments(
    receipts: &MaterialTickReceipts,
    period: u64,
) -> Result<BTreeMap<OrderId, &DeliveryPaymentReceipt>> {
    by_order(receipts, period, |row| match row {
        AdjustmentReceipt::DeliveryPayment(row) => Some((row, row.period, row.order_id)),
        _ => None,
    })
}

fn returns(
    receipts: &MaterialTickReceipts,
    period: u64,
) -> Result<BTreeMap<OrderId, &AdvanceReturnReceipt>> {
    by_order(receipts, period, |row| match row {
        AdjustmentReceipt::AdvanceReturn(row) => Some((row, row.period, row.order_id)),
        _ => None,
    })
}

/// Last close's equipment orders lose their units not sent at this close, where any maker fills an order and
/// equipment is paid at delivery: each shrinks to what was sent and the units whose advance its maker could not
/// pay back. The units paid back are the stored return's, less the lost units, whose advance is paid back whole
/// in the same close before the withdrawal; an order with no advance has all its unsent units withdrawn.
///
/// # Errors
/// `State` for a return of more than was lost and not sent.
pub(super) fn withdraw(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    receipts: &MaterialTickReceipts,
    orders: &mut PeriodOrders,
) -> Result<()> {
    let terms = Terms::of(catalog);
    let (Some(last), Some(book), Some(equipment)) = (
        prior.period.checked_sub(1),
        super::monetary(prior).map(|economy| &economy.book),
        super::super::equipment::get(catalog),
    ) else {
        return Ok(());
    };
    if !(terms.any_maker && terms.at_delivery) {
        return Ok(());
    }
    let standing: BTreeSet<OrderId> = equipment
        .investment_policies
        .iter()
        .map(|policy| {
            babylon_material_circuit::equipment_purchase_order_id(last, policy.process_id)
        })
        .collect();
    let returns = returns(receipts, prior.period)?;
    for (id, (before, after)) in &mut orders.deliveries {
        if !standing.contains(id) {
            continue;
        }
        let unsent = after.ordered.checked_sub(after.shipped).ok_or(refused())?;
        if unsent == 0 {
            continue;
        }
        let returned = if advance_of(book, *id) <= 0 {
            unsent
        } else {
            let lost_now = after.lost.checked_sub(before.lost).ok_or(refused())?;
            returns
                .get(id)
                .map_or(0, |row| row.units)
                .checked_sub(lost_now)
                .ok_or(refused())?
        };
        let kept = unsent.checked_sub(returned).ok_or(refused())?;
        after.ordered = after.shipped.checked_add(kept).ok_or(refused())?;
        if returned > 0 {
            super::shrink(&mut orders.shrunk, *id, returned)?;
        }
    }
    Ok(())
}

/// The money the period moved under each principal of equipment paid at delivery: reserved, settled and
/// refunded, with, for each reservation in order, the cash its payer held before it.
#[derive(Default)]
struct Flow {
    amounts: [i128; 3],
    cash_before: Vec<i128>,
}

/// Replay the period's transfers from the opening's cash and gather the flows of `ids`, each from and to the
/// parties `parties` names: (payer, payee) of the principal.
fn flows(
    before: &MonetaryBook,
    receipts: &MaterialTickReceipts,
    parties: &BTreeMap<OutboundOrderId, (AccountId, AccountId)>,
) -> Result<BTreeMap<OutboundOrderId, Flow>> {
    let mut cash: BTreeMap<AccountId, i128> = before
        .cash_accounts()
        .map(|(&id, &cash)| (id, cash.micro_units()))
        .collect();
    let mut flows = BTreeMap::<OutboundOrderId, Flow>::new();
    for row in &receipts.money_transfers {
        let picked = match row.purpose {
            MoneyTransferPurpose::PurchaseReservation(id) => Some((id, 0)),
            MoneyTransferPurpose::DeliverySettlement(id) => Some((id, 1)),
            MoneyTransferPurpose::PurchaseRefund(id) => Some((id, 2)),
            _ => None,
        };
        if let Some((id, kind)) = picked {
            if let Some(&(payer, payee)) = parties.get(&id) {
                let (debit, credit) = match kind {
                    0 => (
                        MoneyLocation::Cash(payer),
                        MoneyLocation::PurchaseReserve(id),
                    ),
                    1 => (
                        MoneyLocation::PurchaseReserve(id),
                        MoneyLocation::Cash(payee),
                    ),
                    _ => (
                        MoneyLocation::PurchaseReserve(id),
                        MoneyLocation::Cash(payer),
                    ),
                };
                let value = row.credit.delta.micro_units();
                if value <= 0 || (row.debit.location, row.credit.location) != (debit, credit) {
                    return Err(refused());
                }
                let flow = flows.entry(id).or_default();
                if kind == 0 {
                    flow.cash_before
                        .push(cash.get(&payer).copied().ok_or(refused())?);
                }
                flow.amounts[kind] = flow.amounts[kind]
                    .checked_add(value)
                    .ok_or(ProductionProjectionError::Arithmetic)?;
            }
        }
        for posting in [&row.debit, &row.credit] {
            if let MoneyLocation::Cash(id) = posting.location {
                let value = cash.entry(id).or_insert(0);
                *value = value
                    .checked_add(posting.delta.micro_units())
                    .ok_or(ProductionProjectionError::Arithmetic)?;
            }
        }
    }
    Ok(flows)
}

fn amount(units: u64, price: i128) -> Result<i128> {
    price
        .checked_mul(i128::from(units))
        .ok_or(ProductionProjectionError::Arithmetic)
}

/// What one period did to one equipment order's money, read against its stored receipts.
struct Reading<'a> {
    before: &'a MonetaryBook,
    after: &'a MonetaryBook,
    flows: &'a BTreeMap<OutboundOrderId, Flow>,
    payments: BTreeMap<OrderId, &'a DeliveryPaymentReceipt>,
    returns: BTreeMap<OrderId, &'a AdvanceReturnReceipt>,
    invested: BTreeMap<OrderId, &'a InvestmentReceipt>,
    offers: BTreeMap<OfferKey, Currency>,
    surviving: BTreeSet<OrderId>,
    terms: Terms,
    period: u64,
}

impl Reading<'_> {
    fn flow(&self, id: OutboundOrderId) -> ([i128; 3], &[i128]) {
        self.flows
            .get(&id)
            .map_or(([0; 3], &[][..]), |flow| (flow.amounts, &flow.cash_before))
    }

    /// The order's own principal: the units funded before the pass at the maker's price less the advance (or
    /// the principal's price where units were sent before), what of them the pass did not send returned, then
    /// the units delivered settled and the units lost refunded.
    fn principal(&self, before: &OrderRow, after: &OrderRow) -> Result<()> {
        let id = OutboundOrderId::Delivery(before.order_id);
        let opening = self.before.purchase(id).ok();
        let held = opening.map_or(0, |row| row.quantity);
        if held != before.shipped {
            return Err(refused());
        }
        let shipped = after.shipped.checked_sub(before.shipped).ok_or(refused())?;
        let (amounts, cash) = self.flow(id);
        let (funded, price) = if let Some(paid) = self.payments.get(&before.order_id) {
            let advance = advance_of(self.before, before.order_id);
            let posted = self
                .offers
                .get(&(before.supplier_site_id, before.good_id, before.unit_id))
                .ok_or(refused())?
                .micro_units();
            let price = opening.map_or(posted.saturating_sub(advance), |row| {
                row.unit_price.micro_units()
            });
            let missing = before.ordered.checked_sub(held).ok_or(refused())?;
            // The buyer's cash before the funding pays for the units, up to those missing.
            let paid_for = cash
                .first()
                .and_then(|cash| cash.checked_div(price))
                .and_then(|units| u64::try_from(units).ok())
                .ok_or(refused())?;
            if (paid.maker_site_id, paid.buyer_site_id)
                != (before.supplier_site_id, before.buyer_site_id)
                || paid.sent_units > paid.funded_units
                || paid.unit_price.micro_units() != price
                || paid.advance_per_unit.micro_units() != advance
                || paid.funded_units == 0
                || paid.funded_units != paid_for.min(missing)
                || paid.sent_units != shipped
            {
                return Err(refused());
            }
            (paid.funded_units, price)
        } else {
            // A maker is asked only for funded units.
            if shipped != 0 {
                return Err(refused());
            }
            (0, opening.map_or(0, |row| row.unit_price.micro_units()))
        };
        let delivered = after
            .delivered
            .checked_sub(opening.map_or(0, |row| row.delivered))
            .ok_or(refused())?;
        let lost = after
            .lost
            .checked_sub(opening.map_or(0, |row| row.refunded))
            .ok_or(refused())?;
        let expected = [
            amount(funded, price)?,
            amount(delivered, price)?,
            amount(funded.checked_sub(shipped).ok_or(refused())?, price)?
                .checked_add(amount(lost, price)?)
                .ok_or(ProductionProjectionError::Arithmetic)?,
        ];
        let units = held.checked_add(shipped).ok_or(refused())?;
        let closing = self.after.purchase(id).ok();
        let resolved = after.delivered.checked_add(after.lost) == Some(units);
        let stands = match closing {
            None => units == 0 || (!self.surviving.contains(&before.order_id) && resolved),
            Some(row) => {
                let mut principal = PurchaseEscrow::new(
                    id,
                    AccountId::Site(before.buyer_site_id),
                    AccountId::Site(before.supplier_site_id),
                    units,
                    Currency::from_micro_units(price),
                )
                .map_err(|_| refused())?;
                principal.delivered = after.delivered;
                principal.refunded = after.lost;
                *row == principal && self.surviving.contains(&before.order_id)
            }
        };
        if amounts != expected || !stands {
            return Err(refused());
        }
        Ok(())
    }

    /// The record of the advance: paid by a new order's buyer to its maker at the order, one part in
    /// `EQUIPMENT_ADVANCE_PARTS` of the price a unit or what the buyer's cash pays a unit where that is less, and
    /// kept unchanged while the order stands.
    fn advance(&self, order: &OrderRow, new: bool) -> Result<()> {
        let id = OutboundOrderId::Delivery(babylon_material_circuit::equipment_advance_order_id(
            order.order_id,
        ));
        let opening = self.before.purchase(id).ok();
        let closing = self.after.purchase(id).ok();
        let (amounts, cash) = self.flow(id);
        if !new {
            let kept = if self.surviving.contains(&order.order_id) {
                opening
            } else {
                None
            };
            return if amounts == [0; 3] && closing == kept {
                Ok(())
            } else {
                Err(refused())
            };
        }
        let invested = self.invested.get(&order.order_id).ok_or(refused())?;
        let half = invested.unit_price.micro_units() / EQUIPMENT_ADVANCE_PARTS;
        let units = i128::from(order.ordered);
        let a_unit = match (self.terms.advanced, cash.first()) {
            (true, Some(cash)) => half.min(cash.checked_div(units).ok_or(refused())?),
            (true, None) => {
                // No record: the buyer's cash, at least its free cash at the decision, paid nothing a unit.
                if half.min(invested.free_cash.micro_units() / units) > 0 {
                    return Err(refused());
                }
                0
            }
            (false, _) => 0,
        };
        let expected = if a_unit > 0 {
            let mut record = PurchaseEscrow::new(
                id,
                AccountId::Site(order.buyer_site_id),
                AccountId::Site(order.supplier_site_id),
                order.ordered,
                Currency::from_micro_units(a_unit),
            )
            .map_err(|_| refused())?;
            record.delivered = order.ordered;
            Some(record)
        } else {
            None
        };
        let paid = amount(order.ordered, a_unit)?;
        if opening.is_some() || closing != expected.as_ref() || amounts != [paid, paid, 0] {
            return Err(refused());
        }
        Ok(())
    }

    /// The advance paid back: the lost units' whole, then, for a withdrawn order, the unsent units' as far as
    /// the maker's cash pays, through a principal that never outlives the step.
    fn returned(&self, before: &OrderRow, after: &OrderRow) -> Result<()> {
        let id =
            OutboundOrderId::Delivery(babylon_material_circuit::equipment_advance_return_order_id(
                before.order_id,
                self.period,
            ));
        let advance = advance_of(self.before, before.order_id);
        let (amounts, cash) = self.flow(id);
        let lost = after.lost.checked_sub(before.lost).ok_or(refused())?;
        let withdrawn = before.ordered.checked_sub(after.ordered).ok_or(refused())?;
        let unsent = before.ordered.checked_sub(after.shipped).ok_or(refused())?;
        if self.before.purchase(id).is_ok() || self.after.purchase(id).is_ok() {
            return Err(refused());
        }
        let Some(back) = self.returns.get(&before.order_id) else {
            // Nothing paid back: no advance, or none lost and none withdrawn of an advanced order.
            return if amounts == [0; 3] && (advance <= 0 || (lost == 0 && withdrawn == 0)) {
                Ok(())
            } else {
                Err(refused())
            };
        };
        let paid = amount(back.units, advance)?;
        let by_withdrawal = back.units.checked_sub(lost).ok_or(refused())?;
        // The withdrawal pays back what the maker's cash before it pays a unit, up to the units not sent.
        let within_cash = by_withdrawal == 0
            || cash
                .last()
                .and_then(|cash| cash.checked_div(advance))
                .and_then(|units| u64::try_from(units).ok())
                .is_some_and(|units| units.min(unsent) == by_withdrawal);
        if advance <= 0
            || back.advance_per_unit.micro_units() != advance
            || (back.maker_site_id, back.buyer_site_id)
                != (before.supplier_site_id, before.buyer_site_id)
            || by_withdrawal != withdrawn
            || !within_cash
            || amounts != [paid, paid, 0]
        {
            return Err(refused());
        }
        Ok(())
    }
}

/// Check every principal of the period's equipment orders paid at delivery, and return the identities of the
/// principals checked here, which `check_purchases` leaves alone: each order's own, its advance's record and the
/// principal of its advance paid back in this period. Nothing where equipment is not paid at delivery.
///
/// # Errors
/// `State` for any money the writer's rules do not move; `Arithmetic` on overflow.
pub(super) fn check(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    current: &MaterialCircuitState,
    receipts: &MaterialTickReceipts,
    orders: &PeriodOrders,
) -> Result<BTreeSet<OutboundOrderId>> {
    let terms = Terms::of(catalog);
    let (true, Some(before), Some(after)) = (
        terms.at_delivery,
        super::monetary(prior),
        super::monetary(current),
    ) else {
        return Ok(BTreeSet::new());
    };
    let equipment = equipment_orders(catalog, prior, orders);
    let mut parties = BTreeMap::new();
    for id in &equipment {
        let (row, _) = &orders.deliveries[id];
        let (buyer, maker) = (
            AccountId::Site(row.buyer_site_id),
            AccountId::Site(row.supplier_site_id),
        );
        parties.insert(OutboundOrderId::Delivery(*id), (buyer, maker));
        parties.insert(
            OutboundOrderId::Delivery(babylon_material_circuit::equipment_advance_order_id(*id)),
            (buyer, maker),
        );
        parties.insert(
            OutboundOrderId::Delivery(babylon_material_circuit::equipment_advance_return_order_id(
                *id,
                prior.period,
            )),
            (maker, buyer),
        );
    }
    let flows = flows(&before.book, receipts, &parties)?;
    let reading = Reading {
        before: &before.book,
        after: &after.book,
        flows: &flows,
        payments: payments(receipts, prior.period)?,
        returns: returns(receipts, prior.period)?,
        invested: receipts
            .investment
            .iter()
            .filter(|row| row.admitted_units > 0)
            .map(|row| (row.order_id, row))
            .collect(),
        offers: super::offer_index(prior)?,
        surviving: current.orders.iter().map(|row| row.order_id).collect(),
        terms,
        period: prior.period,
    };
    if reading.payments.keys().any(|id| !equipment.contains(id))
        || reading.returns.keys().any(|id| !equipment.contains(id))
    {
        return Err(refused());
    }
    for id in &equipment {
        let (before, after) = &orders.deliveries[id];
        let new = orders.after_outbound.contains(id);
        if new && reading.payments.contains_key(id) {
            return Err(refused());
        }
        reading.principal(before, after)?;
        reading.advance(before, new)?;
        reading.returned(before, after)?;
    }
    Ok(parties.into_keys().collect())
}
