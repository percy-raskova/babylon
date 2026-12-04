//! Part 2: the buyer's money leaves its cash when a maker sends the machines, not when the buyer orders them.

use super::support::{self, Rules, World};
use babylon_material_circuit::{
    AdjustmentReceipt, CircuitAccounting, DeliveryPaymentReceipt, MaterialCircuitState,
};

/// A buyer with cash for two machines that wants one, at a maker that has two.
fn paying_at_delivery(local: bool) -> World {
    let mut world = World::new(40);
    world.makers[0].local = local;
    world.rules = Rules {
        paid_at_delivery: true,
        ..Rules::default()
    };
    world
}

/// The money reserved on the orders of a state, and the number of principals.
fn reserved(state: &MaterialCircuitState) -> (i128, usize) {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the world has money");
    };
    let principals = economy.book.purchases();
    let count = principals.len();
    let sum = principals
        .map(|row| row.reserved_amount().expect("a reserve").micro_units())
        .sum();
    (sum, count)
}

fn close(world: &World, state: &MaterialCircuitState) -> MaterialCircuitState {
    babylon_material_circuit::advance_material_circuit(&world.catalog(), state)
        .expect("the close")
        .state
}

/// The state with the first maker's stock of machines set.
fn stocked(state: &MaterialCircuitState, quantity: u64) -> MaterialCircuitState {
    let mut state = state.clone();
    let row = state
        .inventory
        .iter_mut()
        .find(|row| row.site_id == support::maker(0) && row.good_id == support::machine())
        .expect("the maker has a stock row");
    row.quantity = quantity;
    state
}

#[test]
fn an_order_reserves_no_money() {
    let world = paying_at_delivery(false);
    let ordered = close(&world, &world.state());
    assert_eq!(ordered.orders.len(), 1);
    assert_eq!(ordered.orders[0].ordered, 1);
    assert_eq!(support::cash(&ordered, support::buyer()), 40);
    assert_eq!(reserved(&ordered), (0, 0));
}

#[test]
fn without_the_flag_the_order_reserves_its_price() {
    let mut world = paying_at_delivery(false);
    world.rules = Rules::default();
    let ordered = close(&world, &world.state());
    assert_eq!(support::cash(&ordered, support::buyer()), 20);
    assert_eq!(reserved(&ordered), (20, 1));
}

#[test]
fn a_machine_handed_over_is_paid_in_the_same_close() {
    let world = paying_at_delivery(true);
    let ordered = close(&world, &world.state());
    let sent = close(&world, &ordered);
    assert_eq!(support::cash(&sent, support::buyer()), 20);
    assert_eq!(support::cash(&sent, support::maker(0)), 20);
    assert_eq!(reserved(&sent).0, 0);
}

#[test]
fn a_machine_on_the_road_is_reserved_until_it_arrives() {
    let world = paying_at_delivery(false);
    let ordered = close(&world, &world.state());
    let sent = close(&world, &ordered);
    assert_eq!(sent.freight.len(), 1);
    assert_eq!(support::cash(&sent, support::buyer()), 20);
    assert_eq!(support::cash(&sent, support::maker(0)), 0);
    assert_eq!(reserved(&sent), (20, 1));
    let arrived = close(&world, &sent);
    assert_eq!(support::cash(&arrived, support::maker(0)), 20);
    assert_eq!(reserved(&arrived).0, 0);
}

#[test]
fn a_maker_sends_no_more_than_the_buyers_cash_pays() {
    // The buyer wants many machines and has cash for two. It orders two; the maker has one and hands it over,
    // and the buyer, with cash for one more, orders one more: two units stand unsent with cash for one.
    let mut world = paying_at_delivery(true);
    world.makers[0].stock = 1;
    world.replacement_target = 6;
    world.maximum_purchase = 2;
    let ordered = close(&world, &world.state());
    assert_eq!(ordered.orders[0].ordered, 2);
    let first = close(&world, &ordered);
    assert_eq!(support::cash(&first, support::buyer()), 20);
    let unsent = |state: &MaterialCircuitState| -> u64 {
        state
            .orders
            .iter()
            .map(|row| row.ordered - row.shipped)
            .sum()
    };
    assert_eq!(unsent(&first), 2);
    // The maker now has five machines: it hands over the one the buyer's cash pays and no more.
    let second = close(&world, &stocked(&first, 5));
    assert_eq!(support::cash(&second, support::maker(0)), 40);
    assert_eq!(support::cash(&second, support::buyer()), 0);
    assert_eq!(reserved(&second).0, 0);
    let sent: u64 = second.orders.iter().map(|row| row.shipped).sum();
    assert!(sent <= 2, "two machines were paid in all");
    assert_eq!(unsent(&second), 1);
}

#[test]
fn a_maker_without_stock_keeps_none_of_the_buyers_money() {
    let mut world = paying_at_delivery(false);
    world.makers[0].stock = 0;
    let ordered = close(&world, &world.state());
    let waited = close(&world, &ordered);
    assert_eq!(waited.orders.len(), 1);
    assert_eq!(support::cash(&waited, support::buyer()), 40);
    assert_eq!(reserved(&waited), (0, 0));
}

#[test]
fn with_any_maker_the_unsent_order_is_withdrawn_with_no_money_to_return() {
    let mut world = paying_at_delivery(false);
    world.makers[0].stock = 0;
    world.rules.any_maker = true;
    let ordered = close(&world, &world.state());
    let renewed = close(&world, &ordered);
    assert_eq!(renewed.orders.len(), 1);
    assert_ne!(renewed.orders[0].order_id, ordered.orders[0].order_id);
    assert_eq!(support::cash(&renewed, support::buyer()), 40);
    assert_eq!(reserved(&renewed), (0, 0));
}

/// The fundings of a close: its receipts of equipment paid at delivery.
fn fundings(world: &World, state: &MaterialCircuitState) -> Vec<DeliveryPaymentReceipt> {
    babylon_material_circuit::advance_material_circuit(&world.catalog(), state)
        .expect("the close")
        .adjustments
        .into_iter()
        .filter_map(|row| match row {
            AdjustmentReceipt::DeliveryPayment(paid) => Some(paid),
            _ => None,
        })
        .collect()
}

#[test]
fn a_machine_handed_over_has_the_receipt_of_its_funding() {
    let world = paying_at_delivery(true);
    // The close that places the order funds nothing: no maker was asked yet.
    assert_eq!(fundings(&world, &world.state()), vec![]);
    let ordered = close(&world, &world.state());
    let paid = fundings(&world, &ordered);
    assert_eq!(paid.len(), 1);
    let row = paid[0];
    assert_eq!(row.period, ordered.period);
    assert_eq!(row.order_id, ordered.orders[0].order_id);
    assert_eq!(
        (row.buyer_site_id, row.maker_site_id),
        (support::buyer(), support::maker(0))
    );
    assert_eq!((row.funded_units, row.sent_units), (1, 1));
    assert_eq!(row.unit_price.micro_units(), 20);
    assert_eq!(row.advance_per_unit.micro_units(), 0);
}

#[test]
fn a_funding_the_maker_did_not_send_is_on_the_receipt_as_not_sent() {
    let mut world = paying_at_delivery(false);
    world.makers[0].stock = 0;
    let ordered = close(&world, &world.state());
    let paid = fundings(&world, &ordered);
    assert_eq!(paid.len(), 1);
    assert_eq!((paid[0].funded_units, paid[0].sent_units), (1, 0));
    assert_eq!(paid[0].unit_price.micro_units(), 20);
}

#[test]
fn without_the_flag_no_close_has_a_funding() {
    let mut world = paying_at_delivery(true);
    world.rules = Rules::default();
    assert_eq!(fundings(&world, &world.state()), vec![]);
    let ordered = close(&world, &world.state());
    assert_eq!(fundings(&world, &ordered), vec![]);
}
