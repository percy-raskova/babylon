//! A business that needs several services keeps the posted cost of those it buys later
//! (D261230-money-for-every-service).

use super::service_support::{ServiceFixture, ServiceInputs, BUSINESS, LOCAL, UTILITY};
use super::support;
use babylon_material_circuit::{AccountId, MaterialCircuitTransition};

/// A business that needs a unit of the utility (four dollars) and one of the local service (three) for each of its
/// hundred batches, and buys the utility first.
fn needs_both(cash: i128, utility_capacity: u64) -> ServiceFixture {
    let mut fixture = ServiceFixture::new(&[], &[]);
    fixture.business = Some(support::dollars(cash));
    fixture.business_takes_local = true;
    fixture.utility_capacity = utility_capacity;
    fixture.service_inputs = ServiceInputs::FromTheMarket;
    fixture
}

fn close(fixture: &ServiceFixture) -> MaterialCircuitTransition {
    let (catalog, state) = fixture.build();
    babylon_material_circuit::advance_material_circuit(&catalog, &state).expect("the period closes")
}

/// Units the business was admitted of a service, and what it paid for them, in whole dollars.
fn bought(closed: &MaterialCircuitTransition, service: u8) -> (u64, i128) {
    let business = AccountId::Site(support::site(BUSINESS));
    closed
        .service_performance
        .iter()
        .filter(|row| row.buyer == business && row.good_id == support::good(service))
        .fold((0, 0), |(units, paid), row| {
            (
                units + row.admitted_quantity,
                paid + i128::from(row.admitted_quantity) * row.unit_price.micro_units()
                    / support::dollars(1).micro_units(),
            )
        })
}

fn made(closed: &MaterialCircuitTransition) -> u64 {
    closed
        .production
        .iter()
        .filter(|row| row.site_id == support::site(BUSINESS))
        .map(|row| row.produced_batches)
        .sum()
}

#[test]
fn a_short_first_service_does_not_take_the_money_of_the_next() {
    // 701 dollars, and only fifty units of the utility for the hundred it asks. Bidding everything it would pay
    // fourteen dollars a unit and have nothing left for the local service.
    let closed = close(&needs_both(701, 50));
    let (units, paid) = bought(&closed, UTILITY);
    assert_eq!(units, 50);
    assert!((200..=401).contains(&paid), "paid {paid} for the utility");
    assert_eq!(bought(&closed, LOCAL).0, 100);
    assert_eq!(made(&closed), 50);
}

#[test]
fn half_the_money_buys_half_of_each_service() {
    // 351 dollars is half of what both cost, and nothing is short.
    let closed = close(&needs_both(351, 1_000));
    assert_eq!(bought(&closed, UTILITY), (50, 200));
    assert_eq!(bought(&closed, LOCAL), (50, 150));
    assert_eq!(made(&closed), 50);
}

#[test]
fn with_money_for_both_it_buys_both_in_full() {
    let closed = close(&needs_both(5_000, 1_000));
    assert_eq!(bought(&closed, UTILITY).0, 100);
    assert_eq!(bought(&closed, LOCAL).0, 100);
    assert_eq!(made(&closed), 100);
}
