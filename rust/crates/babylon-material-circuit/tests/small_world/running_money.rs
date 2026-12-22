//! The small world where owners are paid after the money a workplace opens its next period on (ADR383): what its people
//! were paid in the period and the services its standing plan takes.

use super::support::{self, World};

/// The clinic's place among the small world's sites.
const CLINIC: usize = 2;

/// The world with a market, payouts with no period cap where `keeps`, and the clinic short of `short` dollars of the
/// money it opens a period on.
fn with_a_short_clinic(keeps: bool, short: i128) -> World {
    let mut world = World::plain().with_market();
    world.uncapped = keeps;
    let opening = world.cash[CLINIC].micro_units() / 1_000_000;
    world.cash[CLINIC] = support::dollars(opening - short);
    world
}

/// The clinic's cash at the end of the first periods, in dollars.
fn clinic_cash(keeps: bool, short: i128) -> Vec<i128> {
    support::run(&with_a_short_clinic(keeps, short))
        .iter()
        .take(4)
        .map(|close| close.cash["clinic"])
        .collect()
}

#[test]
fn a_balanced_world_stands_still_where_the_money_of_a_period_is_kept_first() {
    support::assert_still(&with_a_short_clinic(true, 0));
}

#[test]
fn a_workplace_short_of_the_money_it_opens_on_makes_it_good_before_its_owner_is_paid() {
    assert_eq!(clinic_cash(true, 100)[0], 880, "the whole opening again");
    assert_eq!(clinic_cash(false, 100), [780; 4], "the owner took it all");
}
