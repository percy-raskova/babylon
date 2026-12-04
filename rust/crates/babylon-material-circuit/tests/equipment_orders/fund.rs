//! A fund for equipment before the owners are paid (PER-370): a workplace whose plan asks for more machines
//! keeps the least of the period's net income, the machines' price and its cash above the floor; its owners are
//! paid on the rest; the expansion reads the fund.

use super::support::{cash, owner_cash, Payout, Rules, World};
use babylon_material_circuit::{AccountId, MaterialCircuitTransition};

/// One machine installed and replaced, a plan of four batches that asks for a second at 20, a grant of 100 as
/// the period's income, an owner paid all the earnings, and cash for many machines.
fn asking_for_a_machine(fund: bool) -> World {
    let mut world = World::new(1_000);
    world.replacement_target = 1;
    world.plan = 4;
    world.grant = 100;
    world.payout = Some(Payout {
        cap: 10_000,
        floor: 0,
    });
    world.rules = Rules {
        without_ceiling: true,
        fund,
        ..Rules::default()
    };
    world
}

fn closed(world: &World) -> MaterialCircuitTransition {
    babylon_material_circuit::advance_material_circuit(&world.catalog(), &world.state())
        .expect("the close")
}

/// What the buyer paid its owner, and what it retains after the close.
fn paid_and_retained(closed: &MaterialCircuitTransition) -> (i128, i128) {
    let row = closed
        .income
        .iter()
        .find(|row| row.account == AccountId::Site(super::support::buyer()))
        .expect("the buyer's income receipt");
    (
        row.distributions_paid.micro_units(),
        row.closing_retained_earnings.micro_units(),
    )
}

#[test]
fn without_the_flag_the_owner_is_paid_everything_and_nothing_expands() {
    let closed = closed(&asking_for_a_machine(false));
    assert_eq!(paid_and_retained(&closed), (100, 0));
    let row = &closed.investment[0];
    assert_eq!(row.earnings_budget.micro_units(), 0);
    assert_eq!(row.expansion_requested_units, 0);
    assert_eq!(row.admitted_units, 0);
}

#[test]
fn the_fund_is_the_price_of_the_machine_the_plan_asks_for_and_the_owner_is_paid_the_rest() {
    let world = asking_for_a_machine(true);
    let closed = closed(&world);
    assert_eq!(paid_and_retained(&closed), (80, 20));
    let row = &closed.investment[0];
    assert_eq!(row.earnings_budget.micro_units(), 20);
    assert_eq!(row.expansion_requested_units, 1);
    assert_eq!(row.admitted_units, 1);
    // The grant came in, the owner was paid 80 and the machine's 20 is reserved: 1000 + 100 - 80 - 20.
    assert_eq!(cash(&closed.state, super::support::buyer()), 1_000);
    assert_eq!(owner_cash(&closed.state), 80);
}

#[test]
fn an_order_its_maker_did_not_send_is_withdrawn_and_funded_again() {
    // Any maker may fill an order, and the one maker has no machine: the order of the first close is withdrawn
    // at the second, so the second close's fund reads the machine as not on order and pays for it again.
    let mut world = asking_for_a_machine(true);
    world.rules.any_maker = true;
    world.makers[0].stock = 0;
    let catalog = world.catalog();
    let first = babylon_material_circuit::advance_material_circuit(&catalog, &world.state())
        .expect("the close");
    assert_eq!(first.investment[0].admitted_units, 1);
    // The plan of four batches stands at the second close too.
    let mut state = first.state;
    let babylon_material_circuit::CircuitAccounting::Monetary(economy) = &mut state.accounting
    else {
        panic!("the world has money");
    };
    economy
        .recurring
        .as_mut()
        .expect("the world has a recurring economy")
        .production[0]
        .planned_batches = 4;
    let second = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the next close");
    let row = &second.investment[0];
    assert_eq!(row.outstanding_inbound_units, 0);
    assert_eq!(row.earnings_budget.micro_units(), 20);
    assert_eq!(row.expansion_requested_units, 1);
    assert_eq!(row.admitted_units, 1);
    // The second close keeps 20 of its income of 100. The 20 the first close kept are retained earnings the
    // rule of the owners' pay reads as it did: with the 80 left of the income they are paid out, 100 in all.
    assert_eq!(paid_and_retained(&second), (100, 20));
}

#[test]
fn losses_carried_do_not_block_the_fund() {
    // Retained earnings of -500: the owner is paid nothing either way; the fund reads the period's income.
    let mut without = asking_for_a_machine(false);
    without.retained = -500;
    let closed_without = closed(&without);
    assert_eq!(paid_and_retained(&closed_without), (0, -400));
    assert_eq!(closed_without.investment[0].expansion_requested_units, 0);

    let mut with = asking_for_a_machine(true);
    with.retained = -500;
    let closed_with = closed(&with);
    assert_eq!(paid_and_retained(&closed_with), (0, -400));
    let row = &closed_with.investment[0];
    assert_eq!(row.earnings_budget.micro_units(), 20);
    assert_eq!(row.expansion_requested_units, 1);
    assert_eq!(row.admitted_units, 1);
}

#[test]
fn a_plan_that_asks_for_no_more_machines_pays_out_as_before() {
    let mut with = asking_for_a_machine(true);
    with.plan = 2;
    let mut without = asking_for_a_machine(false);
    without.plan = 2;
    let (with, without) = (closed(&with), closed(&without));
    assert_eq!(paid_and_retained(&with), (100, 0));
    assert_eq!(with.income, without.income);
    assert_eq!(with.distributions, without.distributions);
    assert_eq!(with.investment, without.investment);
    assert_eq!(with.money_transfers, without.money_transfers);
}

#[test]
fn the_fund_is_no_more_than_the_income_of_the_period() {
    // An income of 15 is under the machine's 20: all of it is kept, the owner is paid nothing, and the fund
    // buys no machine; it stays retained.
    let mut world = asking_for_a_machine(true);
    world.grant = 15;
    let closed = closed(&world);
    assert_eq!(paid_and_retained(&closed), (0, 15));
    let row = &closed.investment[0];
    assert_eq!(row.earnings_budget.micro_units(), 15);
    assert_eq!(row.expansion_requested_units, 0);
    assert_eq!(row.admitted_units, 0);
}

#[test]
fn the_fund_is_no_more_than_the_cash_above_the_equipment_floor() {
    // Cash of 12 with the grant's 100 is 112, and the equipment floor is 100: 12 is set aside.
    let mut world = asking_for_a_machine(true);
    world.cash = 12;
    world.equipment_floor = 100;
    let closed = closed(&world);
    assert_eq!(closed.investment[0].earnings_budget.micro_units(), 12);
    assert_eq!(paid_and_retained(&closed), (88, 12));
}

#[test]
fn the_owners_cap_and_floor_bind_as_before_on_what_is_left() {
    // The cap of 50 binds on the 80 left of the earnings.
    let mut capped = asking_for_a_machine(true);
    capped.payout = Some(Payout { cap: 50, floor: 0 });
    assert_eq!(paid_and_retained(&closed(&capped)), (50, 50));
    // Cash of 0 and a grant of 100 with the owners' floor at 60: 40 is above it, 20 of that is the fund, and
    // the owner is paid the 20 left.
    let mut floored = asking_for_a_machine(true);
    floored.cash = 0;
    floored.payout = Some(Payout {
        cap: 10_000,
        floor: 60,
    });
    assert_eq!(paid_and_retained(&closed(&floored)), (20, 80));
}

#[test]
fn money_is_conserved_under_the_fund() {
    let world = asking_for_a_machine(true);
    let total = |state: &babylon_material_circuit::MaterialCircuitState| {
        let babylon_material_circuit::CircuitAccounting::Monetary(economy) = &state.accounting
        else {
            panic!("the world has money");
        };
        economy
            .book
            .total_cash_and_reserves()
            .expect("the book totals")
    };
    assert_eq!(total(&world.state()), total(&closed(&world).state));
}
