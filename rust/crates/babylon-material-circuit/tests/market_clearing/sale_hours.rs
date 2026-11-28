//! A shop's offer leaves hours for every sale it hands over: each sale is charged its own block hours.

use super::support::{self, Fixture};
use babylon_material_circuit::MaterialCircuitTransition;

fn shop(hours: u64, block: (u64, u64), households: usize, asked: u64) -> Fixture {
    let purses = vec![support::dollars(1_000_000); households];
    let mut fixture = Fixture::new(1_000_000, &purses);
    fixture.hours = hours;
    fixture.block = block;
    fixture.wanted = asked;
    fixture
}

fn close(fixture: &Fixture) -> MaterialCircuitTransition {
    let (catalog, state) = fixture.build();
    babylon_material_circuit::advance_material_circuit(&catalog, &state).expect("the period closes")
}

fn used_hours(closed: &MaterialCircuitTransition) -> u64 {
    closed.handling.iter().map(|row| row.used_hours).sum()
}

fn sold(closed: &MaterialCircuitTransition) -> u64 {
    closed
        .household_demand
        .iter()
        .map(|row| row.fulfilled_quantity)
        .sum()
}

#[test]
fn three_sales_of_a_block_rule_fit_the_shops_hours() {
    // 20 hours at 5 hours per 52 units is 208 units; three sales of up to 70 each round up apart.
    let closed = close(&shop(20, (5, 52), 3, 70));
    assert!(sold(&closed) <= 208);
    assert!(sold(&closed) > 0);
    assert!(used_hours(&closed) <= 20);
    let own: u64 = closed
        .household_demand
        .iter()
        .map(|row| (row.fulfilled_quantity * 5).div_ceil(52))
        .sum();
    assert_eq!(used_hours(&closed), own);
}

#[test]
fn no_block_rule_hands_over_more_hours_than_the_shop_holds() {
    for (per, units) in [(5_u64, 52_u64), (3, 7), (7, 2), (1, 10), (2, 3)] {
        for hours in [1_u64, 4, 9, 20, 31] {
            for households in 1..=4_usize {
                for asked in [1_u64, 5, 13, 70] {
                    let closed = close(&shop(hours, (per, units), households, asked));
                    assert!(
                        used_hours(&closed) <= hours,
                        "block {per}/{units}, {hours} hours, {households} households, {asked} asked"
                    );
                    let orders = u64::try_from(households).expect("few");
                    let floor =
                        (hours.saturating_sub(orders - 1) * units / per).min(asked * orders);
                    assert!(
                        sold(&closed) >= floor,
                        "block {per}/{units}, {hours} hours, {households} households, {asked} asked: sold {} under {floor}",
                        sold(&closed)
                    );
                }
            }
        }
    }
}

#[test]
fn a_unit_block_holds_nothing_back() {
    let closed = close(&shop(7, (1, 1), 3, 30));
    assert_eq!(sold(&closed), 7);
    assert_eq!(used_hours(&closed), 7);
}
