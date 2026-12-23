//! A budget for each need (PER-378): a household's bid for a need spends at most the posted cost of what it
//! asks, so the price of a short market rises as the shortage does and the money of its other needs stays.

use super::support::{self, Fixture, Shelf};
use babylon_material_circuit::{
    AccountId, CircuitAccounting, MarketClearingReceipt, MaterialCircuitState,
    MaterialCircuitTransition, PricePolicy,
};

/// Three households with money to spare that each need 100,000 units of two goods at 4 dollars. The first
/// good is short by a little (294,000 of 300,000) and the second by half (150,000); the first is paid for
/// first.
fn two_short_needs(need_budget: bool) -> Fixture {
    let mut fixture = Fixture::new(294_000, &[support::dollars(40_000_000); 3]);
    fixture.wanted = 100_000;
    fixture.hours = 10_000_000;
    fixture.shelves.push(Shelf {
        good: 3,
        price: support::dollars(4),
        stock: 150_000,
        needed: true,
    });
    fixture.paying_order = Some(vec![2, 3]);
    fixture.need_budget = need_budget;
    fixture
}

fn close(fixture: &Fixture) -> (MaterialCircuitState, MaterialCircuitTransition) {
    let (catalog, state) = fixture.build();
    let closed = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the fixture period closes");
    (state, closed)
}

fn market(closed: &MaterialCircuitTransition, good: u8) -> &MarketClearingReceipt {
    closed
        .market_clearings
        .iter()
        .find(|row| row.good_id == support::good(good))
        .expect("the good's market was short")
}

fn spent(opening: &MaterialCircuitState, closed: &MaterialCircuitState, account: u8) -> i128 {
    let cash = |state: &MaterialCircuitState| {
        let CircuitAccounting::Monetary(economy) = &state.accounting else {
            panic!("the fixture is monetary")
        };
        economy
            .book
            .cash(AccountId::Household(support::account(account)))
            .expect("the account")
            .micro_units()
    };
    cash(opening) - cash(closed)
}

#[test]
fn the_price_of_a_short_need_rises_as_the_shortage_does() {
    let (opening, closed) = close(&two_short_needs(true));
    // The price is the least at which the households' budgets ask for no more than the shelf holds. Short by
    // 2 in 100: each budget of 400,000 dollars buys 98,000 units just above 400,000 / 98,001 dollars, which is
    // 300 / 294 of the posted price to five places.
    let little = market(&closed, 2);
    assert_eq!(
        (little.demand_at_quote, little.sold_quantity),
        (300_000, 294_000)
    );
    assert_eq!(little.clearing_price.micro_units(), 4_081_592);
    // Short by half: 50,000 units each just above 400,000 / 50,001 dollars, twice the posted price to four
    // places.
    let half = market(&closed, 3);
    assert_eq!(
        (half.demand_at_quote, half.sold_quantity),
        (300_000, 150_000)
    );
    assert_eq!(half.clearing_price.micro_units(), 7_999_841);
    // No household paid more for a need than its posted cost, and what it did not get is still counted as
    // asked at the posted price and not sold.
    for account in 0..3 {
        assert!(spent(&opening, &closed.state, account) <= support::dollars(800_000).micro_units());
    }
    let unmet: u64 = closed
        .household_demand
        .iter()
        .map(|row| row.requested_quantity - row.admitted_quantity)
        .sum();
    assert_eq!(unmet, 6_000 + 150_000);
}

#[test]
fn without_the_flag_a_short_need_takes_what_the_purses_hold() {
    let (_, closed) = close(&two_short_needs(false));
    // Each purse of 40 million dollars stops asking for 98,000 units only near 40,000,000 / 98,000 dollars.
    let little = market(&closed, 2);
    assert_eq!(little.sold_quantity, 294_000);
    assert!(little.clearing_price > support::dollars(400));
}

#[test]
fn a_household_short_of_cash_bids_its_cash() {
    // One household holds 300 dollars and needs 100 units at 4: its budget is its cash. The shelf has 60.
    let mut fixture = Fixture::new(60, &[support::dollars(300)]);
    fixture.need_budget = true;
    let (opening, closed) = close(&fixture);
    let short = market(&closed, 2);
    assert_eq!((short.demand_at_quote, short.sold_quantity), (75, 60));
    // The least price at which 300 dollars buy no more than 60 units: just above 300 / 61 dollars.
    assert_eq!(short.clearing_price.micro_units(), 4_918_033);
    assert_eq!(
        spent(&opening, &closed.state, 0),
        60 * short.clearing_price.micro_units()
    );
}

#[test]
fn a_short_need_raises_the_posted_price_of_the_next_period() {
    // What the households asked and did not get is waiting demand: a responsive seller steps its price up.
    let mut fixture = two_short_needs(true);
    fixture.pricing = PricePolicy::Responsive {
        minimum: support::dollars(1),
        maximum: support::dollars(100),
        step: support::dollars(1),
        target_stock: 0,
    };
    let (_, closed) = close(&fixture);
    let CircuitAccounting::Monetary(economy) = &closed.state.accounting else {
        panic!("the fixture is monetary")
    };
    let recurring = economy.recurring.as_ref().expect("a recurring economy");
    for offer in &recurring.offers {
        assert_eq!(offer.unit_price, support::dollars(5));
    }
}

/// Three accounts of a thousand households that each need a hundred units of a good at 4 dollars, of which the
/// shop has two left, and as many of a second good, of which it has enough.
fn two_units_left(unit_limit: bool) -> (MaterialCircuitState, MaterialCircuitTransition) {
    let mut fixture = two_short_needs(true);
    fixture.shelves[0].stock = 2;
    fixture.shelves[1].stock = 300_000;
    fixture.homes = 1_000;
    fixture.unit_limit = unit_limit;
    close(&fixture)
}

#[test]
fn a_shops_last_units_cost_what_one_household_has_for_the_good() {
    let (opening, closed) = two_units_left(true);
    let last = market(&closed, 2);
    assert_eq!((last.demand_at_quote, last.sold_quantity), (300_000, 2));
    // A household's hundred units cost 400 dollars at the posted price.
    assert_eq!(last.clearing_price, support::dollars(400));
    // The rest of the budgets stays with the accounts, and the second good is bought as if the first were there.
    let paid: i128 = (0..3)
        .map(|account| spent(&opening, &closed.state, account))
        .sum();
    assert_eq!(paid, support::dollars(2 * 400 + 1_200_000).micro_units());
}

#[test]
fn without_the_limit_a_shops_last_units_take_every_households_budget() {
    let (_, closed) = two_units_left(false);
    // Three budgets of 400,000 dollars on two units.
    assert!(market(&closed, 2).clearing_price > support::dollars(390_000));
}
