//! Which maker and how many units an equipment order may hold under the catalog's market policy.
use super::investment::{self, OrderRules};
use babylon_material_circuit::{GoodId, RouteId, SiteId, SupplierRoute, SupplierTransport, UnitId};

fn site(n: u8) -> SiteId {
    SiteId::from_bytes([n; 32])
}
fn machine() -> (GoodId, UnitId) {
    (GoodId::from_bytes([7; 32]), UnitId::from_bytes([8; 32]))
}
fn way(buyer: u8, maker: u8) -> SupplierRoute {
    SupplierRoute {
        buyer_site_id: site(buyer),
        supplier_site_id: site(maker),
        good_id: machine().0,
        unit_id: machine().1,
        route_id: RouteId::from_bytes([maker; 32]),
        transport_kind: SupplierTransport::Local,
    }
}

#[test]
fn the_policy_s_own_maker_and_ceiling_hold_where_nothing_else_is_asked() {
    let rules = OrderRules {
        any_maker: None,
        without_ceiling: false,
    };
    assert!(rules.is_a_maker((site(1), site(2)), site(2), machine()));
    assert!(!rules.is_a_maker((site(1), site(3)), site(2), machine()));
    assert_eq!(rules.most(40), 40);
}

#[test]
fn any_maker_the_buyer_has_a_supply_way_to_may_fill_the_order() {
    let ways = [way(1, 2), way(1, 3), way(1, 1), way(4, 5)];
    let rules = OrderRules {
        any_maker: Some(investment::ways_of(&ways)),
        without_ceiling: true,
    };
    // The stored maker, another maker of the buyer's ways, and never the buyer itself or another's maker.
    assert!(rules.is_a_maker((site(1), site(2)), site(2), machine()));
    assert!(rules.is_a_maker((site(1), site(3)), site(2), machine()));
    assert!(!rules.is_a_maker((site(1), site(1)), site(2), machine()));
    assert!(!rules.is_a_maker((site(1), site(5)), site(2), machine()));
    // A way for another good is no way for the machine.
    let other = (GoodId::from_bytes([9; 32]), machine().1);
    assert!(!rules.is_a_maker((site(1), site(3)), site(2), other));
    assert_eq!(rules.most(40), u64::MAX);
}
