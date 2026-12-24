//! A shop short of hands uses them where they bring in the most (ADR409): its prices rise over the posted ones by as
//! much an hour in every product. What an account buys of a product goes to its need before any want of it, and
//! between two accounts money decides.

use super::support::{self, Fixture, Shelf};
use babylon_material_circuit::{MaterialCircuitTransition, WantTier};

/// Two accounts with money to spare that each need 100 units of two goods and want 100 more of the first, at a shop
/// with stock enough of both. An hour hands over a unit, and the first good is sold first.
fn two_goods(hours: u64, hands_pay: bool) -> Fixture {
    let mut fixture = Fixture::new(1_000, &[support::dollars(10_000); 2]);
    fixture.shelves.push(Shelf {
        good: 3,
        price: support::dollars(4),
        stock: 1_000,
        needed: true,
    });
    fixture.paying_order = Some(vec![2, 3]);
    fixture.household_wants = vec![
        (0, WantTier::Comfort, 2, 100),
        (1, WantTier::Comfort, 2, 100),
    ];
    fixture.hours = hours;
    fixture.need_budget = true;
    fixture.want_budget = true;
    fixture.unit_limit = true;
    fixture.hands_pay = hands_pay;
    fixture
}

fn close(fixture: &Fixture) -> MaterialCircuitTransition {
    let (catalog, state) = fixture.build();
    babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the fixture period closes")
}

/// What each of the two accounts got of a good for its need, and what they got of it as wants together.
fn got(closed: &MaterialCircuitTransition, good: u8) -> ([u64; 2], u64) {
    let need = |account: u8| {
        closed
            .household_demand
            .iter()
            .find(|row| {
                row.principal_id == support::account(account) && row.good_id == support::good(good)
            })
            .expect("the account asks for the good")
            .fulfilled_quantity
    };
    let wants = closed
        .household_wants
        .iter()
        .filter(|row| row.good_id == support::good(good))
        .map(|row| row.bought_quantity)
        .sum();
    ([need(0), need(1)], wants)
}

fn price(closed: &MaterialCircuitTransition, good: u8) -> i128 {
    closed
        .market_clearings
        .iter()
        .find(|row| row.good_id == support::good(good))
        .map_or(support::dollars(4), |row| row.clearing_price)
        .micro_units()
}

#[test]
fn a_shop_short_of_hands_earns_as_much_an_hour_in_every_good() {
    let closed = close(&two_goods(400, true));
    let ([first, second], wants) = got(&closed, 2);
    let (needs, _) = got(&closed, 3);
    // Both goods sell, every hour is used, and both cost the same more than the shop posted.
    assert_eq!(first, second);
    assert!(
        needs.iter().all(|&units| (55..65).contains(&units)),
        "{needs:?}"
    );
    let sold = first + second + wants + needs[0] + needs[1];
    assert!((396..=400).contains(&sold), "{sold}");
    let (dear, other) = (price(&closed, 2), price(&closed, 3));
    assert!(dear > support::dollars(6).micro_units());
    assert!(
        (dear - other).abs() < support::dollars(1).micro_units() / 5,
        "{dear} {other}"
    );
}

#[test]
fn without_the_rule_the_first_good_takes_the_shops_hands() {
    let closed = close(&two_goods(400, false));
    assert_eq!(got(&closed, 2), ([100, 100], 200));
    assert_eq!(got(&closed, 3), ([0, 0], 0));
}

#[test]
fn a_shop_with_hands_for_all_sells_at_its_posted_prices() {
    let closed = close(&two_goods(600, true));
    assert_eq!(got(&closed, 2), ([100, 100], 200));
    assert_eq!(got(&closed, 3), ([100, 100], 0));
    assert_eq!(closed.market_clearings, []);
}

/// Money decides between two accounts: one's comfort takes units that another needed.
#[test]
fn a_comfort_still_outbids_another_accounts_need() {
    let mut fixture = two_goods(1_000, true);
    fixture.shelves.truncate(1);
    fixture.shelves[0].stock = 200;
    fixture.paying_order = Some(vec![2]);
    fixture.household_wants = vec![(1, WantTier::Comfort, 2, 100)];
    let ([poor, rich], wants) = got(&close(&fixture), 2);
    assert_eq!(rich, 100);
    assert!(
        wants > 0 && poor < 100,
        "{poor} for the need, {wants} as comforts"
    );
}
