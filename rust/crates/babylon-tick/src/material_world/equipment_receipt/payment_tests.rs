//! The money of an equipment order under each payment rule.
use super::super::basis_receipt;
use super::join::{self, EquipmentPayment};
use super::{Currency, InvestmentReceipt, MaterialWorldError};
use std::collections::BTreeSet;

use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, AdvanceReturnReceipt, DeliveryPaymentReceipt, MoneyLocation,
    MoneyPosting, MoneyTransferPurpose, MoneyTransferReceipt, OrderId, OutboundOrderId, ProcessId,
    SiteId,
};

const BUYER: [u8; 32] = [1; 32];
const MAKER: [u8; 32] = [2; 32];
const ORDER: [u8; 32] = [3; 32];
/// Four machines at 100 each.
const PRICE: i128 = 100;
const UNITS: u64 = 4;

fn order() -> InvestmentReceipt {
    let zero = Currency::from_micro_units(0);
    InvestmentReceipt {
        period: 1,
        order_id: OrderId::from_bytes(ORDER),
        process_id: ProcessId::from_bytes([4; 32]),
        site_id: SiteId::from_bytes(BUYER),
        supplier_site_id: SiteId::from_bytes(MAKER),
        installed_units: 0,
        pending_units: 0,
        on_hand_units: 0,
        outstanding_inbound_units: 0,
        captured_plan_batches: 0,
        accepted_output_orders: 0,
        output_stock: 0,
        output_buffer: 0,
        replacement_requested_units: UNITS,
        expansion_requested_units: 0,
        admitted_units: UNITS,
        unit_price: Currency::from_micro_units(PRICE),
        free_cash: zero,
        earnings_budget: zero,
    }
}

fn cash(site: [u8; 32]) -> MoneyLocation {
    MoneyLocation::Cash(AccountId::Site(SiteId::from_bytes(site)))
}

fn transfer(
    purpose: MoneyTransferPurpose,
    from: MoneyLocation,
    to: MoneyLocation,
    amount: i128,
) -> MoneyTransferReceipt {
    MoneyTransferReceipt {
        purpose,
        debit: MoneyPosting {
            location: from,
            delta: Currency::from_micro_units(-amount),
        },
        credit: MoneyPosting {
            location: to,
            delta: Currency::from_micro_units(amount),
        },
    }
}

fn reserved(id: OutboundOrderId, amount: i128) -> MoneyTransferReceipt {
    transfer(
        MoneyTransferPurpose::PurchaseReservation(id),
        cash(BUYER),
        MoneyLocation::PurchaseReserve(id),
        amount,
    )
}

fn settled(id: OutboundOrderId, to: [u8; 32], amount: i128) -> MoneyTransferReceipt {
    transfer(
        MoneyTransferPurpose::DeliverySettlement(id),
        MoneyLocation::PurchaseReserve(id),
        cash(to),
        amount,
    )
}

fn principal() -> OutboundOrderId {
    OutboundOrderId::Delivery(OrderId::from_bytes(ORDER))
}

/// The identity of the advance on the order, as the period's investment rows give it.
fn record() -> OutboundOrderId {
    join::advances(&[order()])
        .into_iter()
        .next()
        .expect("an order has an advance identity")
        .0
}

const EVERY: [EquipmentPayment; 3] = [
    EquipmentPayment::AtOrder,
    EquipmentPayment::AtDelivery,
    EquipmentPayment::Either,
];

fn verdicts(money: &[MoneyTransferReceipt]) -> [bool; 3] {
    verdicts_with(&[], money)
}

fn verdicts_with(rows: &[AdjustmentReceipt], money: &[MoneyTransferReceipt]) -> [bool; 3] {
    EVERY.map(|payment| join::validate_investment(&[order()], rows, money, payment).is_ok())
}

/// The buyer funded `funded` units of the order at `price` each, of which `sent` were sent, with `advance`
/// paid on each at the order.
fn funded(funded: u64, sent: u64, price: i128, advance: i128) -> AdjustmentReceipt {
    AdjustmentReceipt::DeliveryPayment(DeliveryPaymentReceipt {
        period: 1,
        order_id: OrderId::from_bytes(ORDER),
        maker_site_id: SiteId::from_bytes(MAKER),
        buyer_site_id: SiteId::from_bytes(BUYER),
        funded_units: funded,
        sent_units: sent,
        unit_price: Currency::from_micro_units(price),
        advance_per_unit: Currency::from_micro_units(advance),
    })
}

fn refunded(id: OutboundOrderId, amount: i128) -> MoneyTransferReceipt {
    transfer(
        MoneyTransferPurpose::PurchaseRefund(id),
        MoneyLocation::PurchaseReserve(id),
        cash(BUYER),
        amount,
    )
}

#[test]
fn an_order_reserved_whole_is_paid_at_the_order_unless_its_funding_has_a_receipt() {
    // With no receipt of a funding, the whole price in the order's principal is the order's own reservation.
    assert_eq!(verdicts(&[reserved(principal(), 400)]), [true, false, true]);
    // Paid at delivery, it is every unit funded and sent in the same close, and has its receipt.
    assert_eq!(
        verdicts_with(&[funded(4, 4, 100, 0)], &[reserved(principal(), 400)]),
        [false, true, true]
    );
    assert_eq!(
        join::validate_investment(&[order()], &[], &[], EquipmentPayment::AtOrder),
        Err(MaterialWorldError::Wire)
    );
}

#[test]
fn an_order_with_nothing_reserved_is_paid_at_delivery_only() {
    assert_eq!(verdicts(&[]), [false, true, true]);
}

#[test]
fn an_order_partly_funded_is_exactly_the_units_of_its_receipt() {
    let two = [reserved(principal(), 200)];
    // Money in the order's principal that no receipt explains was accepted while it was under the price.
    assert_eq!(verdicts(&two), [false, false, false]);
    assert_eq!(
        verdicts_with(&[funded(2, 2, 100, 0)], &two),
        [false, true, true]
    );
    // Three funded, two sent: the third unit's money went back.
    let back = [reserved(principal(), 300), refunded(principal(), 100)];
    assert_eq!(
        verdicts_with(&[funded(3, 2, 100, 0)], &back),
        [false, true, true]
    );
    for (rows, money) in [
        // Another number of units, or another price.
        (vec![funded(3, 3, 100, 0)], two.to_vec()),
        (vec![funded(2, 2, 90, 0)], two.to_vec()),
        // The unit not sent was not refunded, or more went back than was not sent in whole units.
        (vec![funded(3, 2, 100, 0)], vec![reserved(principal(), 300)]),
        (
            vec![funded(3, 2, 100, 0)],
            vec![reserved(principal(), 300), refunded(principal(), 150)],
        ),
        // A receipt with no money, or two receipts of one order.
        (vec![funded(2, 2, 100, 0)], vec![]),
        (
            vec![funded(1, 1, 100, 0), funded(1, 1, 100, 0)],
            two.to_vec(),
        ),
    ] {
        assert_eq!(verdicts_with(&rows, &money), [false, false, false]);
    }
}

#[test]
fn the_advance_at_delivery_is_the_one_paid_at_the_order() {
    // Half the price advanced at the order; the two units sent cost the other half each.
    let advance = [reserved(record(), 200), settled(record(), MAKER, 200)];
    let money = [advance.as_slice(), &[reserved(principal(), 100)]].concat();
    assert_eq!(
        verdicts_with(&[funded(2, 2, 50, 50)], &money),
        [false, true, true]
    );
    // The receipt names another advance than was paid, or a price that with the advance is not the order's.
    for wrong in [funded(2, 2, 50, 40), funded(2, 2, 50, 0)] {
        assert_eq!(verdicts_with(&[wrong], &money), [false, false, false]);
    }
    let dear = [advance.as_slice(), &[reserved(principal(), 120)]].concat();
    assert_eq!(
        verdicts_with(&[funded(2, 2, 60, 50)], &dear),
        [false, false, false]
    );
}

#[test]
fn a_funding_where_equipment_is_paid_at_the_order_is_refused() {
    // An order of an earlier period, funded in this one: no investment row, only the receipt and its money.
    let money = [reserved(principal(), 200)];
    let verdict =
        |payment| join::validate_investment(&[], &[funded(2, 2, 100, 0)], &money, payment);
    assert_eq!(
        verdict(EquipmentPayment::AtOrder),
        Err(MaterialWorldError::Wire)
    );
    assert_eq!(verdict(EquipmentPayment::AtDelivery), Ok(()));
    assert_eq!(verdict(EquipmentPayment::Either), Ok(()));
}

#[test]
fn an_advance_is_reserved_and_settled_whole_and_never_more_than_half() {
    let lawful = [reserved(record(), 200), settled(record(), MAKER, 200)];
    assert_eq!(verdicts(&lawful), [false, true, true]);
    // A buyer short of cash advances less a unit, still the same amount each.
    let less = [reserved(record(), 120), settled(record(), MAKER, 120)];
    assert_eq!(verdicts(&less), [false, true, true]);
    for refused in [
        // More than half the price.
        vec![reserved(record(), 204), settled(record(), MAKER, 204)],
        // Not the same amount a unit.
        vec![reserved(record(), 198), settled(record(), MAKER, 198)],
        // Not settled, settled in part, or settled to another site.
        vec![reserved(record(), 200)],
        vec![reserved(record(), 200), settled(record(), MAKER, 100)],
        vec![reserved(record(), 200), settled(record(), BUYER, 200)],
    ] {
        assert_eq!(verdicts(&refused)[1..], [false, false]);
    }
}

#[test]
fn the_advance_of_an_order_is_the_maker_s_under_its_own_identity() {
    let paid = join::advances(&[order()]);
    assert_eq!(paid.len(), 1);
    assert!(paid.contains(&(record(), SiteId::from_bytes(MAKER))));
    assert_ne!(record(), principal());
    let mut nothing = order();
    nothing.admitted_units = 0;
    assert_eq!(join::advances(&[nothing]).len(), 0);
}

/// The maker pays back the advance of three units at 50 each.
fn paid_back() -> AdjustmentReceipt {
    AdjustmentReceipt::AdvanceReturn(AdvanceReturnReceipt {
        period: 2,
        order_id: OrderId::from_bytes(ORDER),
        maker_site_id: SiteId::from_bytes(MAKER),
        buyer_site_id: SiteId::from_bytes(BUYER),
        units: 3,
        advance_per_unit: Currency::from_micro_units(50),
    })
}

/// The principal the return of the order's advance is paid through in period 2.
fn back() -> OutboundOrderId {
    OutboundOrderId::Delivery(babylon_material_circuit::equipment_advance_return_order_id(
        OrderId::from_bytes(ORDER),
        2,
    ))
}

fn reserved_by(site: [u8; 32], id: OutboundOrderId, amount: i128) -> MoneyTransferReceipt {
    transfer(
        MoneyTransferPurpose::PurchaseReservation(id),
        cash(site),
        MoneyLocation::PurchaseReserve(id),
        amount,
    )
}

/// Whether the period's money is the returned advances' and the basis join accepts it with no sale.
fn returned(
    rows: &[AdjustmentReceipt],
    money: &[MoneyTransferReceipt],
) -> Result<(), MaterialWorldError> {
    let explained = join::with_returns(Some(BTreeSet::new()), rows, money)?;
    basis_receipt::validate(&[], &[], money, explained.as_ref())
}

#[test]
fn an_advance_a_maker_pays_back_is_named_by_its_row_and_paid_whole_to_the_buyer() {
    let lawful = [reserved_by(MAKER, back(), 150), settled(back(), BUYER, 150)];
    assert_eq!(returned(&[paid_back()], &lawful), Ok(()));
    // Paid back in two steps of one close, for units lost and units withdrawn.
    let twice = [
        reserved_by(MAKER, back(), 50),
        settled(back(), BUYER, 50),
        reserved_by(MAKER, back(), 100),
        settled(back(), BUYER, 100),
    ];
    assert_eq!(returned(&[paid_back()], &twice), Ok(()));
    // The same money with no row is a settlement nothing explains.
    assert_eq!(returned(&[], &lawful), Err(MaterialWorldError::Wire));
    // A row where no advance is paid.
    assert_eq!(
        join::with_returns(None, &[paid_back()], &lawful),
        Err(MaterialWorldError::Wire)
    );
    assert_eq!(join::with_returns(None, &[], &[]), Ok(None));
    for refused in [
        // No money, another amount, reserved from the buyer, settled to the maker, or under another
        // period's identity.
        vec![],
        vec![reserved_by(MAKER, back(), 100), settled(back(), BUYER, 100)],
        vec![reserved_by(BUYER, back(), 150), settled(back(), BUYER, 150)],
        vec![reserved_by(MAKER, back(), 150), settled(back(), MAKER, 150)],
        vec![reserved_by(MAKER, back(), 150)],
    ] {
        assert_eq!(
            returned(&[paid_back()], &refused),
            Err(MaterialWorldError::Wire)
        );
    }
    // Two rows of one order.
    assert_eq!(
        returned(&[paid_back(), paid_back()], &lawful),
        Err(MaterialWorldError::Wire)
    );
}
