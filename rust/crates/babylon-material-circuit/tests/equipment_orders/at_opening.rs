//! Machines on order at the opening (PER-370): each buying process opens with the order the purchase decision
//! would place before the first period for the machines that age out in it, run or idle (ADR371).

use super::support::{self, Rules, World};
use babylon_material_circuit::{CircuitAccounting, MaterialCircuitState, OutboundOrderId};

/// A buyer whose `installed` machines all end in the first period: their service left is what they age in it,
/// two a machine, which is also the plan's batches.
fn ending(cash: i128, installed: u64, rules: Rules) -> World {
    let mut world = World::new(cash);
    world.installed = installed;
    world.replacement_target = installed;
    world.plan = 2 * installed;
    world.rules = Rules {
        on_order_at_opening: true,
        ..rules
    };
    world
}

/// The opening state of a world, with the service its cohort has left.
fn opening(world: &World, left: u64) -> MaterialCircuitState {
    let mut state = world.state();
    state.capacity_reservations.equipment.cohorts[0].remaining_service_batches = left;
    state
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

/// The units and the unit price of a principal, where it stands.
fn principal(state: &MaterialCircuitState, id: OutboundOrderId) -> Option<(u64, i128)> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the world has money");
    };
    economy
        .book
        .purchase(id)
        .ok()
        .map(|row| (row.quantity, row.unit_price.micro_units()))
}

#[test]
fn the_opening_orders_the_machines_its_plan_ends_in_the_first_period_with_their_advance() {
    let world = ending(
        40,
        1,
        Rules {
            any_maker: true,
            paid_at_delivery: true,
            advance: true,
            ..Rules::default()
        },
    );
    let mut state = opening(&world, 2);
    let before = total(&state);
    let transfers =
        babylon_material_circuit::order_equipment_at_opening(&world.catalog(), &mut state)
            .expect("the opening orders");
    assert_eq!(state.orders.len(), 1);
    let order = &state.orders[0];
    assert_eq!(
        order.order_id,
        babylon_material_circuit::equipment_purchase_order_id(0, support::process())
    );
    assert_eq!(
        (order.buyer_site_id, order.supplier_site_id, order.ordered),
        (support::buyer(), support::maker(0), 1)
    );
    // Paid at delivery: no escrow. The advance, half of 20, went to the maker, on its own record.
    assert_eq!(
        principal(&state, OutboundOrderId::Delivery(order.order_id)),
        None
    );
    assert_eq!(
        principal(
            &state,
            OutboundOrderId::Delivery(babylon_material_circuit::equipment_advance_order_id(
                order.order_id
            ))
        ),
        Some((1, 10))
    );
    assert_eq!(transfers.len(), 2, "the advance reserved and settled");
    assert_eq!(support::cash(&state, support::buyer()), 30);
    assert_eq!(support::cash(&state, support::maker(0)), 10);
    assert_eq!(total(&state), before, "money is conserved");
    // The first close takes the opened state: the maker sends the machine and is paid the rest.
    let closed = babylon_material_circuit::advance_material_circuit(&world.catalog(), &state)
        .expect("the first close")
        .state;
    let sent = closed
        .orders
        .iter()
        .find(|row| {
            row.order_id
                == babylon_material_circuit::equipment_purchase_order_id(0, support::process())
        })
        .expect("the opening's order stands while its machine travels");
    assert_eq!(sent.shipped, 1);
    assert_eq!(total(&closed), before, "money is conserved over the close");
}

#[test]
fn without_the_flag_the_opening_is_untouched() {
    let mut world = ending(40, 1, Rules::default());
    world.rules.on_order_at_opening = false;
    let mut state = opening(&world, 2);
    let before = state.clone();
    let transfers =
        babylon_material_circuit::order_equipment_at_opening(&world.catalog(), &mut state)
            .expect("nothing to order");
    assert_eq!(transfers.len(), 0);
    assert_eq!(state, before);
}

#[test]
fn machines_that_outlast_the_first_period_are_not_ordered() {
    let world = ending(40, 1, Rules::default());
    let mut state = opening(&world, 3);
    let before = state.clone();
    babylon_material_circuit::order_equipment_at_opening(&world.catalog(), &mut state)
        .expect("nothing to order");
    assert_eq!(state, before);
}

#[test]
fn an_order_not_paid_at_delivery_reserves_its_price_from_free_cash() {
    let world = ending(30, 1, Rules::default());
    let mut state = opening(&world, 2);
    babylon_material_circuit::order_equipment_at_opening(&world.catalog(), &mut state)
        .expect("the opening orders");
    let id = babylon_material_circuit::equipment_purchase_order_id(0, support::process());
    assert_eq!(state.orders.len(), 1);
    assert_eq!(
        principal(&state, OutboundOrderId::Delivery(id)),
        Some((1, 20))
    );
    assert_eq!(support::cash(&state, support::buyer()), 10);
    // Cash short of one machine orders nothing.
    let mut poor = opening(&ending(15, 1, Rules::default()), 2);
    let before = poor.clone();
    babylon_material_circuit::order_equipment_at_opening(
        &ending(15, 1, Rules::default()).catalog(),
        &mut poor,
    )
    .expect("nothing to order");
    assert_eq!(poor, before);
}

#[test]
fn the_ceiling_holds_one_periods_order_unless_it_is_set_aside() {
    // Three machines end; the policy buys one a period.
    let held = ending(100, 3, Rules::default());
    let mut state = opening(&held, 6);
    babylon_material_circuit::order_equipment_at_opening(&held.catalog(), &mut state)
        .expect("the opening orders");
    assert_eq!(state.orders[0].ordered, 1);
    let freed = ending(
        100,
        3,
        Rules {
            without_ceiling: true,
            ..Rules::default()
        },
    );
    let mut state = opening(&freed, 6);
    babylon_material_circuit::order_equipment_at_opening(&freed.catalog(), &mut state)
        .expect("the opening orders");
    assert_eq!(state.orders[0].ordered, 3);
}
