//! The bound on hiring counts a wage only for the hours somebody is paid for: a working owner's hours cost the
//! workplace nothing.

use super::service_support::{self, ServiceFixture};
use super::support;
use babylon_material_circuit::{
    AdjustmentReceipt, AdjustmentRule, HiringLimit, LaborCompensation, MaterialCircuitTransition,
};

/// A maker of 10 hours a batch, planning 5 batches (a request of 50 hours), at a wage of 20,000,000 micros an hour
/// with money of 500,000,000, and no service input; its people offer 50 hours between them in equal shares.
fn maker(crew: Vec<LaborCompensation>, money: i128) -> ServiceFixture {
    let mut fixture = ServiceFixture::new(&[], &[]);
    fixture.business = Some(support::money(money));
    fixture.business_batches = 5;
    fixture.business_hours = 10;
    fixture.business_without_input = true;
    fixture.business_crew = crew;
    fixture.adjustments = vec![AdjustmentRule::HiringWithinMeans];
    fixture.paying_order = Some(vec![service_support::UTILITY]);
    fixture
}

fn wage() -> LaborCompensation {
    LaborCompensation::Wage(support::money(20_000_000))
}

fn bound_of(closed: &MaterialCircuitTransition) -> Vec<(u64, u64, HiringLimit)> {
    closed
        .adjustments
        .iter()
        .filter_map(|row| match row {
            AdjustmentReceipt::HiringBound(receipt)
                if receipt.site_id == support::site(service_support::BUSINESS) =>
            {
                Some((receipt.asked_hours, receipt.bound_hours, receipt.limit))
            }
            _ => None,
        })
        .collect()
}

fn close(fixture: &ServiceFixture) -> MaterialCircuitTransition {
    let (catalog, state) = fixture.build();
    babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the fixture period closes")
}

#[test]
fn a_working_owner_s_hours_cost_the_bound_no_wage() {
    let fixture = maker(vec![wage(), LaborCompensation::WorkingOwner], 500_000_000);
    // An hour costs 10,000,000 on average, a batch 100,000,000: all 5 batches are paid.
    assert_eq!(
        bound_of(&close(&fixture)),
        vec![(50, 50, HiringLimit::None)]
    );
}

#[test]
fn a_workplace_of_owners_alone_is_never_cut_for_wages() {
    let fixture = maker(
        vec![
            LaborCompensation::WorkingOwner,
            LaborCompensation::WorkingOwner,
        ],
        0,
    );
    assert_eq!(
        bound_of(&close(&fixture)),
        vec![(50, 50, HiringLimit::None)]
    );
}

#[test]
fn a_workplace_on_wages_alone_is_bound_as_before() {
    // One member on the wage: a batch costs 200,000,000 and 500,000,000 pays 2 batches, 20 hours.
    let fixture = maker(vec![wage()], 500_000_000);
    assert_eq!(
        bound_of(&close(&fixture)),
        vec![(50, 20, HiringLimit::Money)]
    );
}
