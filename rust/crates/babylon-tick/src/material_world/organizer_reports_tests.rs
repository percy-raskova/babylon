//! The order of a hand-over that is a want bought in the same close.
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    FinalDemandPrincipalId, GoodId, HouseholdWantReceipt, LocalRetailFulfillmentReceipt, OrderId,
    SiteId, UnitId, WantTier,
};

use super::organizer_reports;
use super::MaterialWorldError;

fn want() -> HouseholdWantReceipt {
    HouseholdWantReceipt {
        period: 3,
        principal_id: FinalDemandPrincipalId::from_bytes([1; 32]),
        tier: WantTier::Comfort,
        seller_site_id: SiteId::from_bytes([2; 32]),
        good_id: GoodId::from_bytes([3; 32]),
        unit_id: UnitId::from_bytes([4; 32]),
        order_id: OrderId::from_bytes([5; 32]),
        wanted_quantity: 20,
        bought_quantity: 17,
        posted_price: Currency::from_micro_units(4_000_000),
        unit_price: Currency::from_micro_units(4_414_226),
    }
}

fn handed_over() -> LocalRetailFulfillmentReceipt {
    LocalRetailFulfillmentReceipt {
        order_id: OrderId::from_bytes([5; 32]),
        retailer_site_id: SiteId::from_bytes([2; 32]),
        demand_principal_id: FinalDemandPrincipalId::from_bytes([1; 32]),
        good_id: GoodId::from_bytes([3; 32]),
        unit_id: UnitId::from_bytes([4; 32]),
        quantity: 17,
    }
}

#[test]
fn a_hand_over_of_a_want_is_paid_at_the_markets_price() {
    let order = organizer_reports::want_order(&[want()], 3, &handed_over())
        .expect("the want explains the hand-over")
        .expect("the want has the order");
    assert_eq!(order.expected_settled, 17 * 4_414_226);
    // A want of another period or order says nothing of the hand-over.
    assert_eq!(
        organizer_reports::want_order(&[want()], 4, &handed_over()),
        Ok(None)
    );
    let mut other = want();
    other.order_id = OrderId::from_bytes([6; 32]);
    assert_eq!(
        organizer_reports::want_order(&[other], 3, &handed_over()),
        Ok(None)
    );
}

#[test]
fn a_want_that_is_not_the_hand_over_refuses() {
    let changed: [fn(&mut HouseholdWantReceipt); 4] = [
        |w| w.bought_quantity = 16,
        |w| w.seller_site_id = SiteId::from_bytes([9; 32]),
        |w| w.principal_id = FinalDemandPrincipalId::from_bytes([9; 32]),
        |w| w.good_id = GoodId::from_bytes([9; 32]),
    ];
    for change in changed {
        let mut row = want();
        change(&mut row);
        assert_eq!(
            organizer_reports::want_order(&[row], 3, &handed_over()),
            Err(MaterialWorldError::ReportRetailHandoff)
        );
    }
    assert_eq!(
        organizer_reports::want_order(&[want(), want()], 3, &handed_over()),
        Err(MaterialWorldError::ReportRetailHandoff)
    );
}

#[test]
fn a_service_order_is_a_want_only_of_its_household_and_period() {
    let (household, order) = (want().principal_id, want().order_id);
    assert!(organizer_reports::is_want(&[want()], 3, household, order));
    assert!(!organizer_reports::is_want(&[want()], 4, household, order));
    assert!(!organizer_reports::is_want(
        &[want()],
        3,
        FinalDemandPrincipalId::from_bytes([9; 32]),
        order
    ));
    assert!(!organizer_reports::is_want(
        &[want()],
        3,
        household,
        OrderId::from_bytes([6; 32])
    ));
}
