//! A shop plans its next period's handling hours (PER-370): with the room the national opening paces its shops
//! with, and with the hours its offer holds back for the orders its household-goods market takes.

use super::support::{self, Fixture};
use babylon_material_circuit::CircuitAccounting;

/// What the shop's plan asks for beside the units' hours.
#[derive(Clone, Copy)]
enum Plan {
    Units,
    Room,
    HeldBack,
    Both,
}

/// Three households each buy 10,000 units of a shop with hours to spare, handled in blocks of `block`.
fn shop(block: (u64, u64), plan: Plan) -> Fixture {
    let purses = vec![support::dollars(1_000_000); 3];
    let mut fixture = Fixture::new(1_000_000, &purses);
    fixture.hours = 100_000;
    fixture.block = block;
    fixture.wanted = 10_000;
    fixture.plan_room = matches!(plan, Plan::Room | Plan::Both);
    fixture.plan_held_back = matches!(plan, Plan::HeldBack | Plan::Both);
    fixture
}

/// The shop's attendance plan of the next period, after one close.
fn planned(fixture: &Fixture) -> u64 {
    let (catalog, state) = fixture.build();
    let closed = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the period closes");
    let CircuitAccounting::Monetary(economy) = &closed.state.accounting else {
        panic!("the fixture keeps money");
    };
    economy
        .recurring
        .as_ref()
        .expect("the fixture is a recurring economy")
        .attendance
        .iter()
        .find(|row| row.site_id == support::site(support::RETAILER) && row.period == 2)
        .expect("the shop plans the next period")
        .planned_hours
}

#[test]
fn a_shop_plans_the_block_hours_of_what_it_handled() {
    // 30,000 units at 5 hours per 52 units: ceil(150,000 / 52).
    assert_eq!(planned(&shop((5, 52), Plan::Units)), 2_885);
}

#[test]
fn a_shop_plans_with_the_opening_s_room() {
    // ceil(30,000 x 1.003) = 30,090 units, then ceil(150,450 / 52) hours.
    assert_eq!(babylon_material_circuit::MERCHANTS_PLAN_ROOM_PPM, 3_000);
    assert_eq!(planned(&shop((5, 52), Plan::Room)), 2_894);
}

#[test]
fn a_shop_plans_the_hours_its_offer_holds_back() {
    // Three orders: the offer holds back one hour for each after the first.
    assert_eq!(planned(&shop((5, 52), Plan::HeldBack)), 2_887);
    assert_eq!(planned(&shop((5, 52), Plan::Both)), 2_896);
}

#[test]
fn a_unit_block_holds_nothing_back_to_plan() {
    assert_eq!(planned(&shop((1, 1), Plan::HeldBack)), 30_000);
    assert_eq!(planned(&shop((1, 1), Plan::Units)), 30_000);
}
