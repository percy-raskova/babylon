//! The advance: the buyer of an equipment order pays its maker half the price when it orders and the rest when
//! the maker sends; a maker pays back the advance of the units withdrawn from it unsent, as far as its cash
//! pays, and the units whose advance it cannot pay back stay on order with it.

use super::support::{self, Rules, World};
use babylon_material_circuit::{
    AccountClaim, AccountClaimKind, AccountId, CashTransferPurpose, CircuitAccounting,
    HistoricalCostBook, MaterialCircuitState, MoneyLocation, MoneyTransferPurpose, OutboundOrderId,
};

/// A buyer with cash for two machines that wants one, at a maker that has two at 20, paying at delivery with
/// an advance.
fn advancing(local: bool) -> World {
    let mut world = World::new(40);
    world.makers[0].local = local;
    world.rules = Rules {
        paid_at_delivery: true,
        advance: true,
        ..Rules::default()
    };
    world
}

fn close(world: &World, state: &MaterialCircuitState) -> MaterialCircuitState {
    babylon_material_circuit::advance_material_circuit(&world.catalog(), state)
        .expect("the close")
        .state
}

/// The money reserved on the principals of a state, and their number.
fn principals(state: &MaterialCircuitState) -> (i128, usize) {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the world has money");
    };
    let rows = economy.book.purchases();
    let count = rows.len();
    let sum = rows
        .map(|row| row.reserved_amount().expect("a reserve").micro_units())
        .sum();
    (sum, count)
}

fn total(state: &MaterialCircuitState) -> i128 {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the world has money");
    };
    economy
        .book
        .total_cash_and_reserves()
        .expect("the book totals")
        .micro_units()
}

fn set_stock(state: &mut MaterialCircuitState, quantity: u64) {
    let row = state
        .inventory
        .iter_mut()
        .find(|row| row.site_id == support::maker(0) && row.good_id == support::machine())
        .expect("the maker has a stock row");
    row.quantity = quantity;
}

#[test]
fn the_buyer_pays_half_the_price_when_it_orders() {
    let world = advancing(false);
    let opening = world.state();
    let ordered = close(&world, &opening);
    assert_eq!(ordered.orders.len(), 1);
    assert_eq!(support::cash(&ordered, support::buyer()), 30);
    assert_eq!(support::cash(&ordered, support::maker(0)), 10);
    // The record of the advance is one principal, and it holds no money.
    assert_eq!(principals(&ordered), (0, 1));
    let CircuitAccounting::Monetary(economy) = &ordered.accounting else {
        panic!("the world has money");
    };
    let record = economy
        .book
        .purchase(OutboundOrderId::Delivery(
            babylon_material_circuit::equipment_advance_order_id(ordered.orders[0].order_id),
        ))
        .expect("the advance is recorded under the derived identity");
    assert_eq!(
        (record.quantity, record.delivered, record.unit_price),
        (1, 1, support::money(10))
    );
    assert_eq!(total(&opening), total(&ordered));
}

#[test]
fn an_advance_is_listed_as_its_buyer_s_claim_on_its_maker_until_the_machine_is_handed_over() {
    let world = advancing(true);
    let opening = world.state();
    assert_eq!(opening.account_claims().expect("the claims"), vec![]);
    let ordered = close(&world, &opening);
    assert_eq!(
        ordered.account_claims().expect("the claims"),
        vec![AccountClaim {
            kind: AccountClaimKind::EquipmentAdvance,
            creditor: AccountId::Site(support::buyer()),
            debtor: AccountId::Site(support::maker(0)),
            amount: support::money(10),
        }]
    );
    let sent = close(&world, &ordered);
    assert_eq!(sent.account_claims().expect("the claims"), vec![]);
}

#[test]
fn the_rest_is_paid_when_the_maker_hands_the_machine_over() {
    let world = advancing(true);
    let ordered = close(&world, &world.state());
    let sent = close(&world, &ordered);
    assert_eq!(support::cash(&sent, support::buyer()), 20);
    assert_eq!(support::cash(&sent, support::maker(0)), 20);
    // The order is done: it and the record of its advance have left.
    assert_eq!(principals(&sent), (0, 0));
    assert_eq!(total(&ordered), total(&sent));
}

#[test]
fn a_machine_on_the_road_has_the_rest_reserved_until_it_arrives() {
    let world = advancing(false);
    let ordered = close(&world, &world.state());
    let sent = close(&world, &ordered);
    assert_eq!(sent.freight.len(), 1);
    assert_eq!(support::cash(&sent, support::buyer()), 20);
    assert_eq!(support::cash(&sent, support::maker(0)), 10);
    assert_eq!(principals(&sent), (10, 2));
    let arrived = close(&world, &sent);
    assert_eq!(support::cash(&arrived, support::maker(0)), 20);
    assert_eq!(principals(&arrived).0, 0);
}

#[test]
fn a_maker_that_sent_nothing_pays_the_advance_back_when_the_order_is_withdrawn() {
    // The only maker has no stock. With any maker the unsent order is withdrawn at the next close and the
    // advance comes back; the buyer orders again and advances again.
    let mut world = advancing(false);
    world.makers[0].stock = 0;
    world.rules.any_maker = true;
    let ordered = close(&world, &world.state());
    assert_eq!(support::cash(&ordered, support::maker(0)), 10);
    let closed = babylon_material_circuit::advance_material_circuit(&world.catalog(), &ordered)
        .expect("the close");
    let paid_back = MoneyTransferPurpose::DeliverySettlement(OutboundOrderId::Delivery(
        babylon_material_circuit::equipment_advance_return_order_id(
            ordered.orders[0].order_id,
            ordered.period,
        ),
    ));
    let back: i128 = closed
        .money_transfers
        .iter()
        .filter(|row| {
            row.purpose == paid_back
                && row.credit.location == MoneyLocation::Cash(AccountId::Site(support::buyer()))
        })
        .map(|row| row.credit.delta.micro_units())
        .sum();
    assert_eq!(back, 10);
    let renewed = closed.state;
    assert_eq!(renewed.orders.len(), 1);
    assert_ne!(renewed.orders[0].order_id, ordered.orders[0].order_id);
    assert_eq!(support::cash(&renewed, support::buyer()), 30);
    assert_eq!(support::cash(&renewed, support::maker(0)), 10);
    assert_eq!(principals(&renewed), (0, 1));
    assert_eq!(total(&ordered), total(&renewed));
}

#[test]
fn a_maker_that_cannot_pay_the_advance_back_still_owes_the_machine() {
    let mut world = advancing(true);
    world.makers[0].stock = 0;
    world.rules.any_maker = true;
    let mut ordered = close(&world, &world.state());
    let first = ordered.orders[0].order_id;
    // The maker no longer has the advance: its cash is given to the buyer, and its capital with it, so that
    // the close finds its cash empty and its books whole.
    let CircuitAccounting::Monetary(economy) = &mut ordered.accounting else {
        panic!("the world has money");
    };
    economy
        .book
        .transfer_cash(
            AccountId::Site(support::maker(0)),
            AccountId::Site(support::buyer()),
            support::money(10),
            CashTransferPurpose::MutualAid,
        )
        .expect("the maker's cash is given away");
    let mut rows = economy.costs.snapshot();
    for row in &mut rows.accounts {
        if row.account == AccountId::Site(support::maker(0)) {
            row.retained_earnings = support::money(row.retained_earnings.micro_units() - 10);
        } else if row.account == AccountId::Site(support::buyer()) {
            row.retained_earnings = support::money(row.retained_earnings.micro_units() + 10);
        }
    }
    economy.costs = HistoricalCostBook::from_snapshot(rows).expect("the cost book");
    let owed = close(&world, &ordered);
    // Nothing came back, the order stands with its maker and the buyer orders no second machine.
    assert_eq!(owed.orders.len(), 1);
    assert_eq!(owed.orders[0].order_id, first);
    assert_eq!((owed.orders[0].ordered, owed.orders[0].shipped), (1, 0));
    assert_eq!(support::cash(&owed, support::maker(0)), 0);
    assert_eq!(support::cash(&owed, support::buyer()), 40);
    assert_eq!(principals(&owed), (0, 1));
    // The maker gets a machine: it hands it over for the rest of the price, which is 10.
    let mut stocked = owed;
    set_stock(&mut stocked, 1);
    let sent = close(&world, &stocked);
    assert_eq!(support::cash(&sent, support::maker(0)), 10);
    assert_eq!(support::cash(&sent, support::buyer()), 30);
    assert_eq!(principals(&sent), (0, 0));
    assert_eq!(total(&ordered), total(&sent));
}

#[test]
fn without_payment_at_delivery_the_flag_changes_nothing() {
    let mut world = World::new(40);
    let plain = close(&world, &world.state());
    world.rules.advance = true;
    let asked = close(&world, &world.state());
    assert_eq!(plain, asked);
    assert_eq!(support::cash(&asked, support::buyer()), 20);
}

#[test]
fn without_the_flag_an_order_paid_at_delivery_moves_no_money() {
    let mut world = advancing(false);
    world.rules.advance = false;
    let ordered = close(&world, &world.state());
    assert_eq!(support::cash(&ordered, support::buyer()), 40);
    assert_eq!(principals(&ordered), (0, 0));
}
