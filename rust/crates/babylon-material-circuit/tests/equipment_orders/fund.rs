//! A fund for equipment before the owners are paid (PER-370): a workplace whose plan asks for more machines
//! keeps the least of the period's net income, the machines' price and its cash above the floor; its owners are
//! paid on the rest; the expansion reads the fund.

use super::support::{self, Payout, Rules, World};
use babylon_material_circuit::{
    AccountId, CircuitAccounting, MaterialCircuitState, MaterialCircuitTransition,
};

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
        .find(|row| row.account == AccountId::Site(support::buyer()))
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
    assert_eq!(support::cash(&closed.state, support::buyer()), 1_000);
    assert_eq!(support::owner_cash(&closed.state), 80);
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
    let second = babylon_material_circuit::advance_material_circuit(
        &catalog,
        &with_a_plan_standing(first.state, 4),
    )
    .expect("the next close");
    let row = &second.investment[0];
    assert_eq!(row.outstanding_inbound_units, 0);
    // The 20 the first close kept and the 20 of this one are both retained, and the plan asks for one machine.
    assert_eq!(row.earnings_budget.micro_units(), 40);
    assert_eq!(row.expansion_requested_units, 1);
    assert_eq!(row.admitted_units, 1);
    // Each close kept 20 and paid the owner 80 of its income of 100: what was kept is not paid out later.
    assert_eq!(paid_and_retained(&second), (80, 40));
}

#[test]
fn losses_carried_block_neither_the_fund_nor_the_owners_pay_of_the_period() {
    // Retained earnings of -500. Without the flag the owner is paid nothing and nothing expands. With it the
    // fund and the owner's pay read the period's income alone: 20 kept, 80 paid.
    let mut without = asking_for_a_machine(false);
    without.retained = -500;
    let closed_without = closed(&without);
    assert_eq!(paid_and_retained(&closed_without), (0, -400));
    assert_eq!(closed_without.investment[0].expansion_requested_units, 0);

    let mut with = asking_for_a_machine(true);
    with.retained = -500;
    let closed_with = closed(&with);
    assert_eq!(paid_and_retained(&closed_with), (80, -480));
    let row = &closed_with.investment[0];
    assert_eq!(row.earnings_budget.micro_units(), 20);
    assert_eq!(row.expansion_requested_units, 1);
    assert_eq!(row.admitted_units, 1);
}

#[test]
fn what_was_retained_before_is_not_paid_out() {
    // Retained earnings of 300 and a plan that asks for no machine: without the flag the owner is paid the
    // 300 and the income of 100; with it the income alone.
    let mut without = asking_for_a_machine(false);
    without.plan = 2;
    without.retained = 300;
    assert_eq!(paid_and_retained(&closed(&without)), (400, 0));
    let mut with = asking_for_a_machine(true);
    with.plan = 2;
    with.retained = 300;
    assert_eq!(paid_and_retained(&closed(&with)), (100, 300));
}

/// The state after a close with a plan of `batches` standing again.
fn with_a_plan_standing(mut state: MaterialCircuitState, batches: u64) -> MaterialCircuitState {
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("the world has money");
    };
    economy
        .recurring
        .as_mut()
        .expect("the world has a recurring economy")
        .production[0]
        .planned_batches = batches;
    state
}

#[test]
fn funds_under_a_machines_price_add_up_to_one() {
    // An income of 15 a period and a machine at 20: the first close keeps 15 and buys nothing; the second
    // keeps 15 more, and the 30 retained pay for the machine. The owner is paid nothing at either.
    let mut world = asking_for_a_machine(true);
    world.grant = 15;
    let catalog = world.catalog();
    let first = babylon_material_circuit::advance_material_circuit(&catalog, &world.state())
        .expect("the close");
    assert_eq!(paid_and_retained(&first), (0, 15));
    assert_eq!(first.investment[0].admitted_units, 0);
    let second = babylon_material_circuit::advance_material_circuit(
        &catalog,
        &with_a_plan_standing(first.state, 4),
    )
    .expect("the next close");
    assert_eq!(paid_and_retained(&second), (0, 30));
    let row = &second.investment[0];
    assert_eq!(row.earnings_budget.micro_units(), 30);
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
    let total = |state: &MaterialCircuitState| {
        let CircuitAccounting::Monetary(economy) = &state.accounting else {
            panic!("the world has money");
        };
        economy
            .book
            .total_cash_and_reserves()
            .expect("the book totals")
    };
    assert_eq!(total(&world.state()), total(&closed(&world).state));
}

/// One machine that ends within the two periods ahead and a plan of `plan` batches, which one machine runs from 1
/// to 2; no cash, a grant of 100, and an owner paid all that is left.
fn with_a_machine_wearing_out(plan: u64, saves: bool) -> World {
    let mut world = asking_for_a_machine(true);
    world.cash = 0;
    world.plan = plan;
    world.service_left = Some(6);
    world.rules.ahead = true;
    world.rules.saves = saves;
    world
}

#[test]
fn a_workplace_that_counts_its_savings_puts_by_the_price_of_a_machine_that_wears_out() {
    // ADR382: the plan runs the machine that ends, so its 20 is kept of the income and the machine is ordered.
    let kept = closed(&with_a_machine_wearing_out(2, true));
    assert_eq!(paid_and_retained(&kept), (80, 20));
    assert_eq!(kept.investment[0].replacement_requested_units, 1);
    assert_eq!(kept.investment[0].admitted_units, 1);
    // Without the flag the owner takes it all, and no cash is left to replace the machine.
    let paid_out = closed(&with_a_machine_wearing_out(2, false));
    assert_eq!(paid_and_retained(&paid_out), (100, 0));
    assert_eq!(paid_out.investment[0].replacement_requested_units, 1);
    assert_eq!(paid_out.investment[0].admitted_units, 0);
}

#[test]
fn nothing_is_put_by_for_a_machine_the_plan_leaves_idle() {
    let closed = closed(&with_a_machine_wearing_out(0, true));
    assert_eq!(paid_and_retained(&closed), (100, 0));
}

/// What a workplace holds after its owner was paid of the first period's grant, and what it is granted in the second.
fn held_and_granted_next(world: &World) -> (i128, i128) {
    let first = closed(world);
    let held = support::cash(&first.state, support::buyer());
    let state = with_a_plan_standing(first.state, world.plan);
    let granted = babylon_material_circuit::advance_material_circuit(&world.catalog(), &state)
        .expect("the second close")
        .public_budgets
        .iter()
        .map(|row| row.paid.micro_units())
        .sum();
    (held, granted)
}

#[test]
fn a_grant_covers_the_machine_that_wears_out_with_the_need_of_a_period() {
    // ADR381: the plan's two batches cost an hour's wage each; a machine that ends costs its 20 on top.
    let mut wearing = with_a_machine_wearing_out(2, false);
    wearing.rules.covers = true;
    wearing.wage = 3;
    let mut lasting = wearing.clone();
    lasting.service_left = None;
    assert_eq!(held_and_granted_next(&lasting), (6, 6));
    assert_eq!(held_and_granted_next(&wearing), (6, 26));
}

#[test]
fn a_granted_workplace_holds_the_money_of_its_whole_plan_as_it_plans() {
    // ADR384: the owner is paid after the wages of the standing plan's two batches, 3 each.
    let mut world = with_a_machine_wearing_out(2, false);
    world.service_left = None;
    world.wage = 3;
    world.rules.covers = true;
    assert_eq!(paid_and_retained(&closed(&world)), (94, 6));
    // Without grants that cover its need the owner takes it all, and the workplace plans its crew on nothing.
    world.rules.covers = false;
    assert_eq!(paid_and_retained(&closed(&world)), (100, 0));
}

#[test]
fn an_owner_is_paid_after_the_wages_of_the_standing_plan() {
    // ADR383: nobody worked in the period, and the plan's two batches will cost 3 each.
    let mut world = with_a_machine_wearing_out(2, false);
    world.service_left = None;
    world.wage = 3;
    world.rules.uncapped = true;
    assert_eq!(paid_and_retained(&closed(&world)), (94, 6));
    world.plan = 0;
    assert_eq!(paid_and_retained(&closed(&world)), (100, 0));
}
