//! The rates read from a composition of hours.

use super::HoursComposition;

const HOUR: u128 = 1_000_000;

fn period() -> HoursComposition {
    HoursComposition {
        living: 100 * HOUR,
        handling: 7 * HOUR,
        constant_used: 150 * HOUR,
        constant_used_recorded: 90 * HOUR,
        variable: 50 * HOUR,
        capital_advanced: 950 * HOUR,
        capital_advanced_recorded: 475 * HOUR,
        produced_batches: 30,
        capacity_batches: 40,
        produced_within_capacity: 30,
    }
}

#[test]
fn the_rates_are_parts_per_million_of_hours() {
    let p = period();
    assert_eq!(p.surplus(), Some(50_000_000));
    assert_eq!(p.rate_of_surplus_value(), Some(1_000_000), "s/v = 1");
    assert_eq!(p.organic_composition(), Some(3_000_000), "c/v = 3");
    assert_eq!(p.capital_to_variable(), Some(19_000_000), "K/v = 19");
    assert_eq!(p.capital_to_living(), Some(9_500_000), "K/L = 9.5");
    assert_eq!(p.profit_rate_on_cost(), Some(250_000), "s/(c+v) = 50/200");
    assert_eq!(
        p.profit_rate_on_capital(),
        Some(50_000),
        "s/(K+v) = 50/1000"
    );
    assert_eq!(p.utilisation(), Some(750_000));
    assert_eq!(p.estimate_share_of_capital(), Some(500_000));
    assert_eq!(p.estimate_share_of_constant(), Some(400_000));
}

#[test]
fn merchants_hours_are_not_living_labour() {
    let mut p = period();
    p.handling = 1_000 * HOUR;
    assert_eq!(
        p.surplus(),
        Some(50_000_000),
        "handling adds no surplus value"
    );
}

#[test]
fn surplus_value_can_be_negative() {
    let p = HoursComposition {
        living: 10 * HOUR,
        variable: 30 * HOUR,
        ..period()
    };
    assert_eq!(p.surplus(), Some(-20_000_000));
    assert_eq!(p.rate_of_surplus_value(), Some(-666_666));
}

#[test]
fn with_no_wages_back_every_rate_over_v_refuses() {
    let p = HoursComposition {
        variable: 0,
        constant_used: 0,
        capital_advanced: 0,
        capital_advanced_recorded: 0,
        capacity_batches: 0,
        ..period()
    };
    assert_eq!(
        p.surplus(),
        Some(100_000_000),
        "all living labour is surplus"
    );
    assert_eq!(p.rate_of_surplus_value(), None);
    assert_eq!(p.organic_composition(), None);
    assert_eq!(p.capital_to_variable(), None);
    assert_eq!(p.profit_rate_on_cost(), None);
    assert_eq!(p.profit_rate_on_capital(), None);
    assert_eq!(p.utilisation(), None);
    assert_eq!(p.estimate_share_of_capital(), None);
    assert_eq!(p.capital_to_living(), Some(0));
}

#[test]
fn compositions_add_field_by_field() {
    let sum = period().checked_add(period()).expect("no overflow");
    assert_eq!(sum.living, 200 * HOUR);
    assert_eq!(sum.handling, 14 * HOUR);
    assert_eq!(sum.produced_within_capacity, 60);
    assert_eq!(
        sum.profit_rate_on_capital(),
        period().profit_rate_on_capital(),
        "a rate is unchanged by doubling"
    );
    let full = HoursComposition {
        living: u128::MAX,
        ..HoursComposition::default()
    };
    assert_eq!(full.checked_add(full), None);
    assert_eq!(full.surplus(), None, "L beyond i128 refuses");
}
