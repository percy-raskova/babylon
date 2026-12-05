//! What a want row of a good must hold before the reader opens its order.
use super::wants;
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    FinalDemandPrincipalId, GoodId, HouseholdWantReceipt, OrderId, SiteId, UnitId, WantTier,
};

fn want(shared: bool) -> HouseholdWantReceipt {
    let key = (
        FinalDemandPrincipalId::from_bytes([1; 32]),
        GoodId::from_bytes([7; 32]),
        UnitId::from_bytes([8; 32]),
    );
    let seller = SiteId::from_bytes([2; 32]);
    HouseholdWantReceipt {
        period: 3,
        principal_id: key.0,
        tier: WantTier::Luxury,
        seller_site_id: seller,
        good_id: key.1,
        unit_id: key.2,
        order_id: babylon_material_circuit::household_want_order_id(
            3,
            key,
            seller,
            WantTier::Luxury,
            shared,
        ),
        wanted_quantity: 9,
        bought_quantity: 4,
        posted_price: Currency::from_micro_units(7),
        unit_price: Currency::from_micro_units(8),
    }
}

#[test]
fn the_writer_s_want_row_is_named_for_its_account_and_valued_at_the_posted_price() {
    let posted = Some(Currency::from_micro_units(7));
    for shared in [false, true] {
        assert!(wants::is_the_writer_s(3, &want(shared), posted, shared));
        // Named as the other kind of key names it; another period; another posted price; none posted.
        assert!(!wants::is_the_writer_s(3, &want(shared), posted, !shared));
        assert!(!wants::is_the_writer_s(4, &want(shared), posted, shared));
        let dearer = Some(Currency::from_micro_units(8));
        assert!(!wants::is_the_writer_s(3, &want(shared), dearer, shared));
        assert!(!wants::is_the_writer_s(3, &want(shared), None, shared));
    }
}

#[test]
fn a_want_row_that_does_not_hold_together_is_refused() {
    let posted = Some(Currency::from_micro_units(7));
    let mut over = want(false);
    over.bought_quantity = 10;
    assert!(!wants::is_the_writer_s(3, &over, posted, false));
    let mut renamed = want(false);
    renamed.order_id = OrderId::from_bytes([9; 32]);
    assert!(!wants::is_the_writer_s(3, &renamed, posted, false));
}
