//! Part 1: any maker with stock may fill an equipment order, and the buyer chooses again at every close.

use super::support::{self, Maker, Rules, World};
use babylon_material_circuit::{
    AccountId, CircuitAccounting, MaterialCircuitError, MaterialCircuitState, OrderAccessMode,
    OrderId, OrderRow, OutboundOrderId, PeriodCloseInputs, PurchaseEscrow, SharedCapacitySupply,
    SiteId,
};

/// A buyer with cash for a machine and ways to the makers given as `(stock, price)`, the first the dealt one.
fn choosing(makers: &[(u64, i128)]) -> World {
    let mut world = World::new(40);
    world.makers = makers
        .iter()
        .map(|&(stock, price)| Maker {
            stock,
            price,
            local: false,
        })
        .collect();
    world.rules = Rules {
        any_maker: true,
        ..Rules::default()
    };
    world
}

fn set_stock(state: &mut MaterialCircuitState, maker: usize, quantity: u64) {
    let row = state
        .inventory
        .iter_mut()
        .find(|row| row.site_id == support::maker(maker) && row.good_id == support::machine())
        .expect("the maker has a stock row");
    row.quantity = quantity;
}

#[test]
fn the_order_goes_to_the_maker_with_stock() {
    let world = choosing(&[(0, 20), (2, 20)]);
    let closed =
        babylon_material_circuit::advance_material_circuit(&world.catalog(), &world.state())
            .expect("the close");
    assert_eq!(closed.investment[0].admitted_units, 1);
    assert_eq!(closed.investment[0].supplier_site_id, support::maker(1));
    assert_eq!(closed.state.orders[0].supplier_site_id, support::maker(1));
}

#[test]
fn without_the_flag_the_order_goes_to_the_dealt_maker() {
    let mut world = choosing(&[(0, 20), (2, 20)]);
    world.rules = Rules::default();
    let closed =
        babylon_material_circuit::advance_material_circuit(&world.catalog(), &world.state())
            .expect("the close");
    assert_eq!(closed.investment[0].supplier_site_id, support::maker(0));
    assert_eq!(closed.state.orders[0].supplier_site_id, support::maker(0));
}

#[test]
fn a_cheaper_maker_with_stock_is_preferred() {
    let world = choosing(&[(2, 20), (2, 15)]);
    let closed =
        babylon_material_circuit::advance_material_circuit(&world.catalog(), &world.state())
            .expect("the close");
    assert_eq!(closed.investment[0].supplier_site_id, support::maker(1));
    assert_eq!(closed.investment[0].unit_price, support::money(15));
    assert_eq!(support::cash(&closed.state, support::buyer()), 25);
}

#[test]
fn a_dearer_maker_with_stock_is_preferred_to_a_cheaper_one_without() {
    let world = choosing(&[(0, 15), (2, 20)]);
    let closed =
        babylon_material_circuit::advance_material_circuit(&world.catalog(), &world.state())
            .expect("the close");
    assert_eq!(closed.investment[0].supplier_site_id, support::maker(1));
    assert_eq!(closed.investment[0].unit_price, support::money(20));
}

#[test]
fn with_no_stock_anywhere_the_shortest_queue_gets_the_order() {
    // The buyer wants five machines and has one; three are on a standing order of another kind at the first
    // maker, which has none to send. Neither maker has stock: the second has the shorter queue.
    let mut world = choosing(&[(0, 20), (0, 20)]);
    world.cash = 100;
    world.replacement_target = 5;
    let mut state = world.state();
    let standing = OrderId::from_bytes([77; 32]);
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("the world has money");
    };
    economy
        .book
        .reserve_purchase(
            PurchaseEscrow::new(
                OutboundOrderId::Delivery(standing),
                AccountId::Site(support::buyer()),
                AccountId::Site(support::maker(0)),
                3,
                support::money(20),
            )
            .expect("a principal"),
        )
        .expect("the money is reserved");
    state.orders.push(OrderRow {
        order_id: standing,
        access_mode: OrderAccessMode::CommoditySale,
        buyer_site_id: support::buyer(),
        supplier_site_id: support::maker(0),
        good_id: support::machine(),
        unit_id: support::unit(),
        ordered: 3,
        shipped: 0,
        lost: 0,
        delivered: 0,
        realized: 0,
    });
    let closed = babylon_material_circuit::advance_material_circuit(&world.catalog(), &state)
        .expect("the close");
    assert_eq!(closed.investment[0].outstanding_inbound_units, 3);
    assert_eq!(closed.investment[0].admitted_units, 1);
    assert_eq!(closed.investment[0].supplier_site_id, support::maker(1));
    // An order that is not last close's equipment order is not withdrawn.
    assert!(closed
        .state
        .orders
        .iter()
        .any(|row| row.order_id == standing && row.ordered == 3));
}

#[test]
fn the_units_a_maker_did_not_send_are_withdrawn_and_asked_of_a_maker_with_stock() {
    let world = choosing(&[(0, 20), (0, 20)]);
    let catalog = world.catalog();
    let first = babylon_material_circuit::advance_material_circuit(&catalog, &world.state())
        .expect("the close");
    assert_eq!(first.investment[0].supplier_site_id, support::maker(0));
    assert_eq!(support::cash(&first.state, support::buyer()), 20);
    let mut state = first.state;
    set_stock(&mut state, 1, 1);
    let second = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the next close");
    assert_eq!(second.investment[0].outstanding_inbound_units, 0);
    assert_eq!(second.investment[0].supplier_site_id, support::maker(1));
    assert_eq!(second.state.orders.len(), 1);
    let order = &second.state.orders[0];
    assert_eq!(
        order.order_id,
        babylon_material_circuit::equipment_purchase_order_id(
            second.investment[0].period,
            support::process()
        )
    );
    assert_eq!(order.supplier_site_id, support::maker(1));
    // The money of the withdrawn unit came back and was reserved again: one machine's price is out.
    assert_eq!(support::cash(&second.state, support::buyer()), 20);
}

#[test]
fn without_the_flag_an_unsent_order_stays_with_its_maker() {
    let mut world = choosing(&[(0, 20), (0, 20)]);
    world.rules = Rules::default();
    let catalog = world.catalog();
    let first = babylon_material_circuit::advance_material_circuit(&catalog, &world.state())
        .expect("the close");
    let mut state = first.state;
    set_stock(&mut state, 1, 1);
    let second = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the next close");
    assert_eq!(second.investment[0].outstanding_inbound_units, 1);
    assert_eq!(second.investment[0].admitted_units, 0);
    assert_eq!(second.state.orders.len(), 1);
    assert_eq!(second.state.orders[0].supplier_site_id, support::maker(0));
}

#[test]
fn units_sent_stay_ordered_when_the_rest_is_withdrawn() {
    // Two machines wanted, one in the first maker's stock: one is sent at the next close, the other is
    // withdrawn and asked again.
    let mut world = choosing(&[(1, 20)]);
    world.replacement_target = 3;
    world.maximum_purchase = 2;
    let catalog = world.catalog();
    let first = babylon_material_circuit::advance_material_circuit(&catalog, &world.state())
        .expect("the close");
    assert_eq!(first.investment[0].admitted_units, 2);
    let second = babylon_material_circuit::advance_material_circuit(&catalog, &first.state)
        .expect("the next close");
    let sent = second
        .state
        .orders
        .iter()
        .find(|row| row.order_id == first.investment[0].order_id)
        .expect("the first order stands for the unit sent");
    assert_eq!((sent.ordered, sent.shipped), (1, 1));
    assert_eq!(second.investment[0].outstanding_inbound_units, 1);
    assert_eq!(second.investment[0].admitted_units, 1);
}

/// What refused period 11 of the probe of 3 December: it sent an order to the seller with the most stock
/// without leaving out the buyer, and a principal whose buyer is its seller is refused by the book, which the
/// circuit reports as `MonetaryInvariant`. The built rule never offers a buyer itself (`equipment/makers.rs`).
#[test]
fn a_principal_whose_buyer_is_its_seller_is_a_monetary_refusal() {
    let own = AccountId::Site(support::buyer());
    let refused = PurchaseEscrow::new(
        OutboundOrderId::Delivery(OrderId::from_bytes([5; 32])),
        own,
        own,
        1,
        support::money(20),
    )
    .expect_err("a buyer is not its own seller");
    assert_eq!(
        MaterialCircuitError::from(refused),
        MaterialCircuitError::MonetaryInvariant
    );
}

/// The maker the buyer's order goes to where a rule holds the corridors of the makers in `shut` at nothing.
fn ordered_from(soonest: bool, shut: &[usize]) -> SiteId {
    let mut world = choosing(&[(2, 15), (2, 20)]);
    world.rules.soonest = soonest;
    ordered_in(&world, shut)
}

fn ordered_in(world: &World, shut: &[usize]) -> SiteId {
    let limits: Vec<_> = shut
        .iter()
        .map(|&maker| SharedCapacitySupply {
            corridor_id: World::corridor(maker),
            grams_per_period: 0,
        })
        .collect();
    let (catalog, state) = (world.catalog(), world.state());
    let closed = babylon_material_circuit::close_material_period_with_inputs(
        &catalog,
        &state,
        &PeriodCloseInputs {
            limits: &limits,
            ..PeriodCloseInputs::none()
        },
    )
    .expect("the close");
    let mut labour = state.labor.clone();
    labour.retain(|row| row.period == closed.next_period());
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the world has money");
    };
    let mut members = economy.member_labor.clone();
    members.retain(|row| row.period == closed.next_period());
    closed
        .finish_with_workforce(&catalog, labour, members)
        .expect("the finish")
        .investment[0]
        .supplier_site_id
}

#[test]
fn an_order_turns_from_a_maker_behind_a_shut_corridor() {
    assert_eq!(ordered_from(true, &[]), support::maker(0));
    assert_eq!(ordered_from(true, &[0]), support::maker(1));
}

#[test]
fn a_buyer_whose_makers_are_all_behind_shut_corridors_asks_as_before() {
    assert_eq!(ordered_from(true, &[0, 1]), support::maker(0));
}

#[test]
fn without_the_flag_a_shut_corridor_moves_no_order() {
    assert_eq!(ordered_from(false, &[0]), support::maker(0));
}

/// ADR466 R4: a buyer that keeps to its own maker asks it though it is dearer and has nothing to send, turns to the
/// other while a rule holds the way to its own shut, and asks its own as before where both ways are shut.
#[test]
fn a_buyer_that_keeps_to_its_own_maker_asks_the_other_only_while_its_way_is_shut() {
    for soonest in [false, true] {
        let mut world = choosing(&[(0, 20), (2, 15)]);
        world.rules.soonest = soonest;
        world.rules.others_only_while_shut = true;
        assert_eq!(ordered_in(&world, &[]), support::maker(0));
    }
    let mut world = choosing(&[(0, 20), (2, 15)]);
    world.rules.soonest = true;
    world.rules.others_only_while_shut = true;
    assert_eq!(ordered_in(&world, &[0]), support::maker(1));
    assert_eq!(ordered_in(&world, &[1]), support::maker(0));
    assert_eq!(ordered_in(&world, &[0, 1]), support::maker(0));
}
