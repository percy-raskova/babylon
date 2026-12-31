//! An advance on equipment at the order (PER-379): the buyer pays its maker half the order's price when it
//! orders, and the rest when the maker sends.
//!
//! A market policy that sets `equipment_advance_at_order` beside `equipment_paid_at_delivery` gives each
//! equipment order a second principal in the book, under an identity derived from the order's: the units
//! ordered at the advance of one unit, paid to the maker in the close that places the order. That row is the
//! record of the advance and holds no money. The rest of a unit is the maker's posted price when it sends less
//! that advance (`equipment/delivery.rs`). When the units a maker did not send are withdrawn
//! (`equipment/makers.rs`), the maker pays the advance of those units back as far as its cash pays, through a
//! principal reserved, settled and retired in the same step; the units whose advance it cannot pay back stay
//! on order with it. Every number is whole.

use super::Result;
use crate::{
    AccountId, AdvanceReturnReceipt, CircuitAccounting, MaterialCatalog, MaterialCircuitError,
    MaterialCircuitState, MonetaryBook, MoneyLocation, MoneyTransferPurpose, MoneyTransferReceipt,
    OrderId, OrderRow, OutboundOrderId, PurchaseEscrow,
};
use babylon_kernel::content_digest;
use babylon_kernel::currency::Currency;
use std::collections::{BTreeMap, BTreeSet};

/// The share of an order's price its buyer advances: one part in two.
pub const EQUIPMENT_ADVANCE_PARTS: i128 = 2;

/// Whether the catalog's market policy asks for the advance; it is paid only where equipment is paid at
/// delivery.
pub(crate) fn asked_for(catalog: &MaterialCatalog) -> bool {
    catalog.market_clearing.as_ref().is_some_and(|policy| {
        policy.equipment_advance_at_order && policy.equipment_paid_at_delivery
    })
}

/// Exact identity of the principal that records the advance paid on an equipment order. Its own domain keeps
/// it apart from every other derived order identity: two could meet only as a collision of SHA-256.
#[must_use]
pub fn equipment_advance_order_id(order: OrderId) -> OrderId {
    let mut bytes = b"babylon.equipment-advance.v1\0".to_vec();
    bytes.extend_from_slice(&order.as_bytes());
    OrderId::from_bytes(content_digest::sha256_of(&bytes))
}

/// Exact identity of the principal through which a maker pays back, in the close of `period`, the advance of
/// the units withdrawn from an equipment order. It never outlives the step that writes it.
#[must_use]
pub fn equipment_advance_return_order_id(order: OrderId, period: u64) -> OrderId {
    let mut bytes = b"babylon.equipment-advance-return.v1\0".to_vec();
    bytes.extend_from_slice(&order.as_bytes());
    bytes.extend_from_slice(&period.to_be_bytes());
    OrderId::from_bytes(content_digest::sha256_of(&bytes))
}

fn record(order: OrderId) -> OutboundOrderId {
    OutboundOrderId::Delivery(equipment_advance_order_id(order))
}

/// The advance paid on one unit of an order; nothing where the order has none.
pub(crate) fn of_a_unit(book: &MonetaryBook, order: OrderId) -> i128 {
    book.purchase(record(order))
        .map_or(0, |row| row.unit_price.micro_units())
}

/// Whether an order has an advance recorded.
pub(crate) fn recorded(book: &MonetaryBook, order: OrderId) -> bool {
    book.purchase(record(order)).is_ok()
}

/// The buyer of a new equipment order pays its maker the advance: for each unit one part in
/// `EQUIPMENT_ADVANCE_PARTS` of the price, rounded down, or what the buyer's cash pays for each unit where
/// that is less. An advance of nothing a unit writes no record. `named` holds the identity of every order there is.
///
/// # Errors
/// `DuplicateRow` where the identity of the record is already an order's or a principal's; the book's
/// refusals.
pub(crate) fn pay(
    named: &BTreeSet<OrderId>,
    book: &mut MonetaryBook,
    order: &OrderRow,
    price: Currency,
    transfers: &mut Vec<MoneyTransferReceipt>,
) -> Result<()> {
    let id = record(order.order_id);
    let OutboundOrderId::Delivery(derived) = id else {
        return Err(MaterialCircuitError::EquipmentInvariant);
    };
    if book.purchase(id).is_ok() || named.contains(&derived) {
        return Err(MaterialCircuitError::DuplicateRow);
    }
    let buyer = AccountId::Site(order.buyer_site_id);
    let cash = book.cash(buyer)?.micro_units().max(0);
    let a_unit =
        (price.micro_units() / EQUIPMENT_ADVANCE_PARTS).min(cash / i128::from(order.ordered));
    if a_unit <= 0 {
        return Ok(());
    }
    transfers.push(book.reserve_purchase(PurchaseEscrow::new(
        id,
        buyer,
        AccountId::Site(order.supplier_site_id),
        order.ordered,
        Currency::from_micro_units(a_unit),
    )?)?);
    transfers.push(book.settle_purchase(id, order.ordered)?.transfer);
    Ok(())
}

/// The maker pays back the advance of `unsent` units withdrawn from an order, as far as its cash pays. Returns
/// the units whose advance it paid back; all of them for an order with no advance.
///
/// # Errors
/// The book's refusals; `Arithmetic` on overflow.
pub(crate) fn pay_back(
    book: &mut MonetaryBook,
    order: &OrderRow,
    unsent: u64,
    period: u64,
    transfers: &mut Vec<MoneyTransferReceipt>,
) -> Result<u64> {
    let a_unit = of_a_unit(book, order.order_id);
    if a_unit <= 0 {
        return Ok(unsent);
    }
    let maker = AccountId::Site(order.supplier_site_id);
    let cash = book.cash(maker)?.micro_units().max(0);
    let units = u64::try_from((cash / a_unit).min(i128::from(unsent)))
        .map_err(|_| MaterialCircuitError::Arithmetic)?;
    if units == 0 {
        return Ok(0);
    }
    let id = OutboundOrderId::Delivery(equipment_advance_return_order_id(order.order_id, period));
    transfers.push(book.reserve_purchase(PurchaseEscrow::new(
        id,
        maker,
        AccountId::Site(order.buyer_site_id),
        units,
        Currency::from_micro_units(a_unit),
    )?)?);
    transfers.push(book.settle_purchase(id, units)?.transfer);
    book.retire_purchase(id)?;
    Ok(units)
}

/// The record of an order that leaves the state leaves the book with it.
///
/// # Errors
/// The book's refusals.
pub(crate) fn retire(book: &mut MonetaryBook, order: OrderId) -> Result<()> {
    if recorded(book, order) {
        book.retire_purchase(record(order))?;
    }
    Ok(())
}

/// The advances paid on units neither delivered nor lost: the order's buyer, its maker and the money. Until a
/// unit is delivered its advance is the buyer's asset and the maker's debt.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(crate) fn outstanding(
    state: &MaterialCircuitState,
) -> Result<Vec<(AccountId, AccountId, Currency)>> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Ok(Vec::new());
    };
    let mut rows = Vec::new();
    for order in &state.orders {
        let a_unit = of_a_unit(&economy.book, order.order_id);
        let units = order
            .ordered
            .saturating_sub(order.delivered)
            .saturating_sub(order.lost);
        if a_unit <= 0 || units == 0 {
            continue;
        }
        let money = a_unit
            .checked_mul(i128::from(units))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        rows.push((
            AccountId::Site(order.buyer_site_id),
            AccountId::Site(order.supplier_site_id),
            Currency::from_micro_units(money),
        ));
    }
    Ok(rows)
}

/// The maker pays back the advance of `lost` units of an order that were lost on the way, whole: the buyer
/// is refunded the rest by the order's own principal.
///
/// # Errors
/// `EquipmentInvariant` for a maker whose cash does not pay the advance of the lost units back; the book's
/// refusals.
pub(crate) fn pay_back_lost(
    book: &mut MonetaryBook,
    order: &OrderRow,
    lost: u64,
    period: u64,
    transfers: &mut Vec<MoneyTransferReceipt>,
) -> Result<()> {
    if lost == 0 || pay_back(book, order, lost, period, transfers)? == lost {
        return Ok(());
    }
    Err(MaterialCircuitError::EquipmentInvariant)
}

/// The advances paid back in the close of `opening`'s period, read from the principals they were paid
/// through: for each order that stood at the opening, the money settled under the identity of its return in
/// this period is whole units at its advance of one. An order the close did not pay back has no receipt.
///
/// # Errors
/// `EquipmentInvariant` for money under a return's identity that is not whole units of the order's advance
/// from its maker to its buyer; `Arithmetic` on overflow.
pub(crate) fn returned(
    opening: &MaterialCircuitState,
    transfers: &[MoneyTransferReceipt],
) -> Result<Vec<AdvanceReturnReceipt>> {
    let CircuitAccounting::Monetary(economy) = &opening.accounting else {
        return Ok(Vec::new());
    };
    returned_on(&opening.orders, &economy.book, opening.period, transfers)
}

/// `returned`, of the orders and the book of an opening and its period.
fn returned_on(
    orders: &[OrderRow],
    book: &MonetaryBook,
    period: u64,
    transfers: &[MoneyTransferReceipt],
) -> Result<Vec<AdvanceReturnReceipt>> {
    let mut settled = BTreeMap::<OutboundOrderId, (AccountId, i128)>::new();
    for transfer in transfers {
        let (MoneyTransferPurpose::DeliverySettlement(id), MoneyLocation::Cash(paid)) =
            (transfer.purpose, transfer.credit.location)
        else {
            continue;
        };
        let entry = settled.entry(id).or_insert((paid, 0));
        if entry.0 != paid {
            return Err(MaterialCircuitError::EquipmentInvariant);
        }
        entry.1 = entry
            .1
            .checked_add(transfer.credit.delta.micro_units())
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    let mut receipts = Vec::new();
    for order in orders {
        let a_unit = of_a_unit(book, order.order_id);
        if a_unit <= 0 {
            continue;
        }
        let id =
            OutboundOrderId::Delivery(equipment_advance_return_order_id(order.order_id, period));
        let Some(&(paid, money)) = settled.get(&id) else {
            continue;
        };
        if paid != AccountId::Site(order.buyer_site_id) || money <= 0 || money % a_unit != 0 {
            return Err(MaterialCircuitError::EquipmentInvariant);
        }
        receipts.push(AdvanceReturnReceipt {
            period,
            order_id: order.order_id,
            maker_site_id: order.supplier_site_id,
            buyer_site_id: order.buyer_site_id,
            units: u64::try_from(money / a_unit).map_err(|_| MaterialCircuitError::Arithmetic)?,
            advance_per_unit: Currency::from_micro_units(a_unit),
        });
    }
    Ok(receipts)
}

/// The records of the advances against the orders they belong to: each is the order's buyer's and maker's,
/// paid whole, and of no fewer units than the order still holds. Returns their number.
///
/// # Errors
/// `PurchaseInvariant` for a record that is not so.
pub(crate) fn validate(state: &MaterialCircuitState) -> Result<usize> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Ok(0);
    };
    let mut records = 0_usize;
    for order in &state.orders {
        let Ok(row) = economy.book.purchase(record(order.order_id)) else {
            continue;
        };
        if row.buyer != AccountId::Site(order.buyer_site_id)
            || row.seller != AccountId::Site(order.supplier_site_id)
            || row.delivered != row.quantity
            || row.refunded != 0
            || row.quantity < order.ordered
        {
            return Err(MaterialCircuitError::PurchaseInvariant);
        }
        records += 1;
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::{equipment_advance_order_id, equipment_advance_return_order_id};
    use crate::{
        AccountId, CashAccount, CashTransferPurpose, GoodId, MaterialCircuitError, MonetaryBook,
        OrderAccessMode, OrderId, OrderRow, ProcessId, SiteId, UnitId,
    };
    use babylon_kernel::currency::Currency;
    use std::collections::BTreeSet;

    fn order(id: OrderId, units: u64) -> OrderRow {
        OrderRow {
            order_id: id,
            access_mode: OrderAccessMode::CommoditySale,
            buyer_site_id: SiteId::from_bytes([1; 32]),
            supplier_site_id: SiteId::from_bytes([2; 32]),
            good_id: GoodId::from_bytes([3; 32]),
            unit_id: UnitId::from_bytes([4; 32]),
            ordered: units,
            shipped: 0,
            lost: 0,
            delivered: 0,
            realized: 0,
        }
    }

    fn book(buyer: i128, maker: i128) -> MonetaryBook {
        MonetaryBook::open(vec![
            CashAccount {
                id: AccountId::Site(SiteId::from_bytes([1; 32])),
                cash: Currency::from_micro_units(buyer),
            },
            CashAccount {
                id: AccountId::Site(SiteId::from_bytes([2; 32])),
                cash: Currency::from_micro_units(maker),
            },
        ])
        .expect("the book opens")
    }

    fn cash(book: &MonetaryBook, site: u8) -> i128 {
        book.cash(AccountId::Site(SiteId::from_bytes([site; 32])))
            .expect("the account")
            .micro_units()
    }

    #[test]
    fn an_order_whose_identity_is_a_record_s_is_refused() {
        // An order stands under the identity the record of the new order would take: the advance is refused
        // and no money moves.
        let new = order(OrderId::from_bytes([5; 32]), 1);
        let standing = order(equipment_advance_order_id(new.order_id), 1);
        let mut money = book(40, 0);
        let mut transfers = Vec::new();
        let refused = super::pay(
            &BTreeSet::from([standing.order_id]),
            &mut money,
            &new,
            Currency::from_micro_units(20),
            &mut transfers,
        );
        assert_eq!(refused, Err(MaterialCircuitError::DuplicateRow));
        assert_eq!((cash(&money, 1), transfers.len()), (40, 0));
    }

    #[test]
    fn a_second_advance_on_one_order_is_refused() {
        let new = order(OrderId::from_bytes([5; 32]), 1);
        let mut money = book(40, 0);
        let mut transfers = Vec::new();
        let price = Currency::from_micro_units(20);
        super::pay(&BTreeSet::new(), &mut money, &new, price, &mut transfers).expect("the advance");
        assert_eq!(
            super::pay(&BTreeSet::new(), &mut money, &new, price, &mut transfers),
            Err(MaterialCircuitError::DuplicateRow)
        );
        assert_eq!((cash(&money, 1), cash(&money, 2)), (30, 10));
    }

    #[test]
    fn the_advance_is_no_more_a_unit_than_the_buyer_s_cash_pays() {
        // Three units at 20: half is 10 a unit, and a buyer with 14 pays 4 a unit.
        let new = order(OrderId::from_bytes([5; 32]), 3);
        let mut money = book(14, 0);
        let mut transfers = Vec::new();
        super::pay(
            &BTreeSet::new(),
            &mut money,
            &new,
            Currency::from_micro_units(20),
            &mut transfers,
        )
        .expect("the advance");
        assert_eq!(super::of_a_unit(&money, new.order_id), 4);
        assert_eq!((cash(&money, 1), cash(&money, 2)), (2, 12));
    }

    #[test]
    fn a_maker_pays_back_the_units_its_cash_pays_and_no_part_of_a_unit() {
        // Three units advanced at 10; the maker holds 25 when all three are withdrawn: two come back.
        let new = order(OrderId::from_bytes([5; 32]), 3);
        let mut money = book(30, 0);
        let mut transfers = Vec::new();
        super::pay(
            &BTreeSet::new(),
            &mut money,
            &new,
            Currency::from_micro_units(20),
            &mut transfers,
        )
        .expect("the advance");
        money
            .transfer_cash(
                AccountId::Site(SiteId::from_bytes([2; 32])),
                AccountId::Site(SiteId::from_bytes([1; 32])),
                Currency::from_micro_units(5),
                CashTransferPurpose::MutualAid,
            )
            .expect("the maker spends five");
        let back = super::pay_back(&mut money, &new, 3, 2, &mut transfers).expect("the return");
        assert_eq!(back, 2);
        assert_eq!((cash(&money, 1), cash(&money, 2)), (25, 5));
        // The return left no principal behind: the record is the only one.
        assert_eq!(money.purchases().count(), 1);
    }

    #[test]
    fn the_derived_identities_meet_no_order_identity() {
        // The equipment orders of sixteen processes over sixteen periods, the record of each and the return of
        // each in each of those periods: every identity is its own.
        let mut seen = BTreeSet::new();
        let mut count = 0_usize;
        for period in 1..=16_u64 {
            for process in 0..16_u8 {
                let order = crate::equipment_purchase_order_id(
                    period,
                    ProcessId::from_bytes([process; 32]),
                );
                seen.insert(order);
                seen.insert(equipment_advance_order_id(order));
                count += 2;
                for later in period..=16 {
                    seen.insert(equipment_advance_return_order_id(order, later));
                    count += 1;
                }
            }
        }
        assert_eq!(seen.len(), count);
    }

    #[test]
    fn the_record_of_a_record_is_another_identity() {
        let order = OrderId::from_bytes([7; 32]);
        let record = equipment_advance_order_id(order);
        assert_ne!(record, order);
        assert_ne!(equipment_advance_order_id(record), record);
        assert_ne!(equipment_advance_order_id(record), order);
    }

    #[test]
    fn the_advance_paid_back_in_a_close_has_a_receipt_of_its_order_units_and_advance() {
        // Three units advanced at 10. In period 4 the maker pays one back for a unit lost and one for a unit
        // withdrawn; the book of the opening still holds the record of the advance.
        let new = order(OrderId::from_bytes([5; 32]), 3);
        let mut money = book(30, 0);
        let mut paid = Vec::new();
        super::pay(
            &BTreeSet::new(),
            &mut money,
            &new,
            Currency::from_micro_units(20),
            &mut paid,
        )
        .expect("the advance");
        let opening = money.clone();
        let mut transfers = Vec::new();
        for _ in 0..2 {
            assert_eq!(
                super::pay_back(&mut money, &new, 1, 4, &mut transfers),
                Ok(1)
            );
        }
        let receipts = super::returned_on(std::slice::from_ref(&new), &opening, 4, &transfers)
            .expect("the returns read");
        assert_eq!(
            receipts,
            vec![crate::AdvanceReturnReceipt {
                period: 4,
                order_id: new.order_id,
                maker_site_id: new.supplier_site_id,
                buyer_site_id: new.buyer_site_id,
                units: 2,
                advance_per_unit: Currency::from_micro_units(10),
            }]
        );
        // The same money read as another period's, or with no order, is nobody's return.
        assert_eq!(
            super::returned_on(std::slice::from_ref(&new), &opening, 5, &transfers),
            Ok(vec![])
        );
        assert_eq!(super::returned_on(&[], &opening, 4, &transfers), Ok(vec![]));
        // An order with no advance has none to pay back.
        let plain = order(OrderId::from_bytes([6; 32]), 3);
        assert_eq!(
            super::returned_on(std::slice::from_ref(&plain), &opening, 4, &transfers),
            Ok(vec![])
        );
    }
}
