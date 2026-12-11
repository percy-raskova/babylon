//! What a service row no policy asks for must hold: a want row's order, or a request sold on by another provider.
use super::services::{self, Rematches, Request};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, FinalDemandPrincipalId, GoodId, HouseholdWantReceipt, OrderId,
    ServicePerformanceReceipt, SiteId, UnitId, WantTier,
};
use std::collections::BTreeMap;

fn site(n: u8) -> SiteId {
    SiteId::from_bytes([n; 32])
}
fn good() -> GoodId {
    GoodId::from_bytes([7; 32])
}
fn unit() -> UnitId {
    UnitId::from_bytes([8; 32])
}
fn price(micros: i128) -> Currency {
    Currency::from_micro_units(micros)
}

fn row(
    order_id: OrderId,
    buyer: AccountId,
    provider: SiteId,
    asked: u64,
    admitted: u64,
    unit_price: Currency,
) -> ServicePerformanceReceipt {
    ServicePerformanceReceipt {
        period: 1,
        order_id,
        provider_site_id: provider,
        buyer,
        good_id: good(),
        unit_id: unit(),
        requested_quantity: asked,
        admitted_quantity: admitted,
        performed_quantity: admitted,
        used_quantity: admitted,
        unused_quantity: 0,
        expired_quantity: 0,
        unit_price,
    }
}

/// The business at site 1 asked ten units of its own provider, site 2, and was admitted four; site 3 posts 9.
fn short_request() -> (OrderId, Rematches) {
    let base = OrderId::from_bytes([5; 32]);
    let buyer = AccountId::Site(site(1));
    let expected = BTreeMap::from([(
        base,
        Request {
            key: (buyer, site(2), good(), unit()),
            maximum: 10,
            price: price(7),
        },
    )]);
    let rows = [row(base, buyer, site(2), 10, 4, price(7))];
    let posted = BTreeMap::from([((site(3), good(), unit()), price(9))]);
    (base, Rematches::over(&expected, &rows, posted))
}

fn sold_on(base: OrderId, provider: SiteId, units: u64, at: i128) -> ServicePerformanceReceipt {
    row(
        babylon_material_circuit::recurring_service_rematch_order_id(base, provider),
        AccountId::Site(site(1)),
        provider,
        units,
        units,
        price(at),
    )
}

#[test]
fn another_provider_sells_on_what_the_request_left_unmet() {
    let (base, mut rematches) = short_request();
    assert!(rematches.takes(&sold_on(base, site(3), 4, 9)));
    // Two units are left of the six unmet: three more are refused, two are taken.
    assert!(!rematches.takes(&sold_on(base, site(3), 3, 9)));
    assert!(rematches.takes(&sold_on(base, site(3), 2, 9)));
    assert!(!rematches.takes(&sold_on(base, site(3), 1, 9)));
}

#[test]
fn a_row_that_is_no_rematch_of_the_writer_is_not_taken() {
    let (base, mut rematches) = short_request();
    // Not at the provider's posted price; of the request's own provider; of a provider that posts no price.
    assert!(!rematches.takes(&sold_on(base, site(3), 4, 7)));
    assert!(!rematches.takes(&sold_on(base, site(2), 4, 7)));
    assert!(!rematches.takes(&sold_on(base, site(4), 4, 9)));
    // Asked more than admitted, admitted nothing, another order's name, another buyer.
    let mut asked_more = sold_on(base, site(3), 4, 9);
    asked_more.requested_quantity = 5;
    assert!(!rematches.takes(&asked_more));
    assert!(!rematches.takes(&sold_on(base, site(3), 0, 9)));
    assert!(!rematches.takes(&sold_on(OrderId::from_bytes([6; 32]), site(3), 4, 9)));
    let mut other_buyer = sold_on(base, site(3), 4, 9);
    other_buyer.buyer = AccountId::Site(site(5));
    assert!(!rematches.takes(&other_buyer));
    // None of the refused rows took a unit: the six unmet are still there.
    assert!(rematches.takes(&sold_on(base, site(3), 6, 9)));
}

#[test]
fn a_household_s_request_is_never_sold_on() {
    let base = OrderId::from_bytes([5; 32]);
    let buyer = AccountId::Household(FinalDemandPrincipalId::from_bytes([1; 32]));
    let expected = BTreeMap::from([(
        base,
        Request {
            key: (buyer, site(2), good(), unit()),
            maximum: 10,
            price: price(7),
        },
    )]);
    let rows = [row(base, buyer, site(2), 10, 4, price(7))];
    let posted = BTreeMap::from([((site(3), good(), unit()), price(9))]);
    let mut rematches = Rematches::over(&expected, &rows, posted);
    let id = babylon_material_circuit::recurring_service_rematch_order_id(base, site(3));
    assert!(!rematches.takes(&row(id, buyer, site(3), 4, 4, price(9))));
}

fn want(wanted: u64, bought: u64) -> HouseholdWantReceipt {
    let principal = FinalDemandPrincipalId::from_bytes([1; 32]);
    HouseholdWantReceipt {
        period: 1,
        principal_id: principal,
        tier: WantTier::Comfort,
        seller_site_id: site(2),
        good_id: good(),
        unit_id: unit(),
        order_id: babylon_material_circuit::recurring_service_want_order_id(
            1,
            principal,
            site(2),
            good(),
            unit(),
            WantTier::Comfort,
        ),
        wanted_quantity: wanted,
        bought_quantity: bought,
        posted_price: price(7),
        unit_price: price(8),
    }
}

fn of_want(want: &HouseholdWantReceipt, asked: u64, admitted: u64) -> ServicePerformanceReceipt {
    row(
        want.order_id,
        AccountId::Household(want.principal_id),
        want.seller_site_id,
        asked,
        admitted,
        want.unit_price,
    )
}

#[test]
fn a_want_s_order_admits_what_the_want_bought_at_the_price_it_paid() {
    let want = want(5, 5);
    // The provider was asked six: one unit it could not serve was carried to another provider's row.
    assert!(services::is_the_want_s(
        &of_want(&want, 6, 5),
        &want,
        Some(9)
    ));
    assert!(!services::is_the_want_s(
        &of_want(&want, 6, 4),
        &want,
        Some(9)
    ));
    // Asked more than the account wanted of the product over all its providers, or no whole read.
    assert!(!services::is_the_want_s(
        &of_want(&want, 10, 5),
        &want,
        Some(9)
    ));
    assert!(!services::is_the_want_s(&of_want(&want, 6, 5), &want, None));
    let mut posted = of_want(&want, 6, 5);
    posted.unit_price = price(7);
    assert!(!services::is_the_want_s(&posted, &want, Some(9)));
    let mut elsewhere = of_want(&want, 6, 5);
    elsewhere.provider_site_id = site(3);
    assert!(!services::is_the_want_s(&elsewhere, &want, Some(9)));
}

/// A business's request served first in a badly short market pays the posted price, not the cleared one; a
/// household's does not, and without the policy neither does a business's.
#[test]
fn a_business_served_first_in_a_short_market_pays_the_posted_price() {
    let business = AccountId::Site(site(1));
    let household = AccountId::Household(FinalDemandPrincipalId::from_bytes([3; 32]));
    let request = |buyer| Request {
        key: (buyer, site(2), good(), unit()),
        maximum: 10,
        price: price(7),
    };
    let order = OrderId::from_bytes([5; 32]);
    let at = |buyer, micros| row(order, buyer, site(2), 10, 10, price(micros));
    let cleared = Some(price(9));
    assert!(services::is_the_request_s_price(
        &at(business, 7),
        &request(business),
        cleared,
        true
    ));
    assert!(services::is_the_request_s_price(
        &at(business, 9),
        &request(business),
        cleared,
        true
    ));
    assert!(!services::is_the_request_s_price(
        &at(business, 7),
        &request(business),
        cleared,
        false
    ));
    assert!(!services::is_the_request_s_price(
        &at(household, 7),
        &request(household),
        cleared,
        true
    ));
    assert!(services::is_the_request_s_price(
        &at(household, 9),
        &request(household),
        cleared,
        true
    ));
    assert!(!services::is_the_request_s_price(
        &at(business, 8),
        &request(business),
        cleared,
        true
    ));
    assert!(services::is_the_request_s_price(
        &at(household, 7),
        &request(household),
        None,
        false
    ));
}
