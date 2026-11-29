//! A public provider keeps the staff the data gives it and pays them from its budget (ADR327, S4; ADR325, N3):
//! under the bound on hiring its plan is what its people can make, and the bound does not cut it for its
//! service inputs, only for its capacity and its money.

use super::service_support::{self, ServiceFixture, BUSINESS, LOCAL, PUBLIC, UTILITY};
use super::support;
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AdjustmentReceipt, AdjustmentRule, HiringLimit, MaterialCircuitTransition,
};

fn close(fixture: &ServiceFixture) -> MaterialCircuitTransition {
    let (catalog, state) = fixture.build();
    babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the fixture period closes")
}

/// What a service's provider asked and what it plans for the next period.
fn plan(closed: &MaterialCircuitTransition, service: u8) -> (u64, u64) {
    let row = closed
        .service_markets
        .iter()
        .find(|row| row.good_id == service_support::service_good(service))
        .expect("the service has a market receipt");
    (row.requested_quantity, row.planned_quantity)
}

/// The bound on a workplace's hours: asked, bound and limit; the site of a producer is its id's.
fn bound_of(closed: &MaterialCircuitTransition, producer: u8) -> (u64, u64, HiringLimit) {
    closed
        .adjustments
        .iter()
        .find_map(|row| match row {
            AdjustmentReceipt::HiringBound(receipt)
                if receipt.site_id == support::site(producer) =>
            {
                Some((receipt.asked_hours, receipt.bound_hours, receipt.limit))
            }
            _ => None,
        })
        .expect("the producer has a row of the bound")
}

/// The public provider's site: its service's number is the product's, its site is the sixth.
const PUBLIC_SITE: u8 = 6;

/// One account that asks for 60 units of each of the public and the local service, both providers with people
/// for 100 units; the market policy asks for the bound.
fn asked_for_60() -> ServiceFixture {
    let mut fixture = ServiceFixture::new(
        &[support::dollars(1_000)],
        &[vec![(PUBLIC, 60), (LOCAL, 60)]],
    );
    fixture.public_capacity = 100;
    fixture.local_capacity = 100;
    fixture.adjustments = vec![AdjustmentRule::HiringWithinMeans];
    fixture
}

#[test]
fn a_public_provider_plans_for_all_its_people() {
    let closed = close(&asked_for_60());
    assert_eq!(plan(&closed, PUBLIC), (60, 100));
    assert_eq!(plan(&closed, LOCAL), (60, 60));
    // It asks for all its people's hours; the private seller for what it plans.
    assert_eq!(
        bound_of(&closed, PUBLIC_SITE),
        (100, 100, HiringLimit::None)
    );
    assert_eq!(bound_of(&closed, LOCAL), (60, 60, HiringLimit::None));
}

/// The public provider and a business each take one unit of utility a batch and are performed 60 by the utility;
/// the utility plans 120 for the next period but its nameplate then is 60, so it can offer each buyer 30.
fn two_buyers_of_the_utility() -> ServiceFixture {
    let mut fixture = ServiceFixture::new(&[support::dollars(1_000)], &[vec![(PUBLIC, 60)]]);
    fixture.public_capacity = 60;
    fixture.public_utility_a_batch = 1;
    fixture.business = Some(support::dollars(1_000));
    fixture.business_batches = 60;
    fixture.utility_later_capacity = Some(60);
    fixture.adjustments = vec![AdjustmentRule::HiringWithinMeans];
    fixture.paying_order = Some(vec![UTILITY]);
    fixture
}

#[test]
fn a_public_provider_is_not_cut_for_its_inputs() {
    let closed = close(&two_buyers_of_the_utility());
    let (_, planned) = plan(&closed, UTILITY);
    assert_eq!(planned, 120);
    // The utility's nameplate for the next period is 60: it offers each buyer half of it, the business is cut to 30 for its inputs.
    assert_eq!(bound_of(&closed, BUSINESS), (60, 30, HiringLimit::Inputs));
    // The public provider's hours stay whole.
    assert_eq!(bound_of(&closed, PUBLIC_SITE), (60, 60, HiringLimit::None));
}

#[test]
fn a_public_provider_is_cut_when_its_money_runs_short() {
    let mut fixture = ServiceFixture::new(&[], &[]);
    fixture.public_capacity = 60;
    // After its payroll of 60 micro-units it holds 30: the wage of 30 of its 60 hours.
    fixture.public_cash = Some(Currency::from_micro_units(30));
    fixture.adjustments = vec![AdjustmentRule::HiringWithinMeans];
    let closed = close(&fixture);
    assert_eq!(bound_of(&closed, PUBLIC_SITE), (60, 30, HiringLimit::Money));
}

#[test]
fn a_world_without_the_bound_plans_a_public_provider_as_before() {
    let mut fixture = asked_for_60();
    fixture.adjustments = vec![];
    let closed = close(&fixture);
    assert_eq!(plan(&closed, PUBLIC), (60, 60));
}
