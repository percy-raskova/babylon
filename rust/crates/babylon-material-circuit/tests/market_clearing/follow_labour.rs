//! Inputs follow the labour employed (PER-379, part 4): under the flag of the market policy a business's rows of
//! a service input cap nothing, in the request of the period and in the bound on hiring. A world that does not
//! ask is capped as before.

use super::service_support::{ServiceFixture, BUSINESS, SECOND, UTILITY};
use super::support;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, AdjustmentRule, HiringLimit, MaterialCircuitTransition,
};

/// A business that plans fifty batches of one unit of utility each, with rows at two utilities that can each
/// make a hundred. Its rows were written for forty batches: thirty at the first and ten at the second.
fn written_for_forty() -> ServiceFixture {
    let mut fixture = ServiceFixture::new(&[], &[]);
    fixture.business = Some(support::dollars(40_000));
    fixture.business_batches = 50;
    fixture.paying_order = Some(vec![UTILITY]);
    fixture.adjustments = vec![AdjustmentRule::HiringWithinMeans];
    fixture.second_utility = Some(100);
    fixture.business_caps = (30, 10);
    fixture
}

fn following(mut fixture: ServiceFixture) -> ServiceFixture {
    fixture.inputs_follow_labour = true;
    fixture
}

fn close(fixture: &ServiceFixture) -> MaterialCircuitTransition {
    let (catalog, state) = fixture.build();
    babylon_material_circuit::advance_material_circuit(&catalog, &state).expect("the period closes")
}

/// What the business asked of a provider and was given.
fn asked_of(closed: &MaterialCircuitTransition, provider: u8) -> (u64, u64) {
    let business = AccountId::Site(support::site(BUSINESS));
    closed
        .service_performance
        .iter()
        .filter(|row| row.buyer == business && row.provider_site_id == support::site(provider))
        .fold((0, 0), |sum, row| {
            (
                sum.0 + row.requested_quantity,
                sum.1 + row.performed_quantity,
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

fn bound_of(closed: &MaterialCircuitTransition) -> Vec<(u64, u64, HiringLimit)> {
    closed
        .adjustments
        .iter()
        .filter_map(|row| match row {
            AdjustmentReceipt::HiringBound(receipt)
                if receipt.site_id == support::site(BUSINESS) =>
            {
                Some((receipt.asked_hours, receipt.bound_hours, receipt.limit))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn without_the_flag_the_rows_cap_the_request_and_the_bound() {
    let closed = close(&written_for_forty());
    assert_eq!(asked_of(&closed, UTILITY), (30, 30));
    assert_eq!(asked_of(&closed, SECOND), (10, 10));
    assert_eq!(made(&closed), 40);
    // The rows cut the ask itself: the plan of fifty batches asks people for forty.
    assert_eq!(bound_of(&closed), vec![(40, 40, HiringLimit::None)]);
}

#[test]
fn the_request_is_the_need_of_the_batches_committed_shared_by_the_rows_weights() {
    let closed = close(&following(written_for_forty()));
    // Fifty over weights of thirty and ten: 37 and 12, and the unit left to the lower provider.
    assert_eq!(asked_of(&closed, UTILITY), (38, 38));
    assert_eq!(asked_of(&closed, SECOND), (12, 12));
    assert_eq!(made(&closed), 50);
}

#[test]
fn the_ask_and_the_bound_on_hiring_are_not_cut_by_the_rows() {
    let closed = close(&following(written_for_forty()));
    // The plan asks people for its fifty batches. The providers plan the 38 and 12 they sold, and the bound
    // reads the requirement up to which every share fits (`shared_availability`, a safe bound): the second
    // row's 12 of a weight of ten in forty gives 48, above the rows' forty.
    assert_eq!(bound_of(&closed), vec![(50, 48, HiringLimit::Inputs)]);
}

#[test]
fn what_the_providers_can_make_still_bounds_the_hiring() {
    let mut short = following(written_for_forty());
    short.utility_capacity = 15;
    short.second_utility = Some(5);
    let closed = close(&short);
    let (_, hours, limit) = bound_of(&closed)[0];
    assert!(hours < 50, "the providers' twenty units bound the hours");
    assert_eq!(limit, HiringLimit::Inputs);
}
