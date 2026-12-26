//! The class orientation's own rules: where a household lands from what it shows.

use super::{Corner, Movement, OrientationReceipts, PoolCount, Share, Standing};
use crate::class_orientation;
use crate::class_reading::HouseholdStake;
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    CommonHarvestReceipt, FinalDemandPrincipal, FinalDemandPrincipalId, GoodId,
    HouseholdConsumptionReceipt, HouseholdDemandReceipt, MarketClearingReceipt, MarketMoment,
    OrderId, PublicAccountId, PublicProgramKey, PublicProgramReceipt, SiteId, UnitId,
};
use babylon_practice_contract::{EngagementInformant, EngagementSanctuary};
use std::collections::{BTreeMap, BTreeSet};

fn principal(byte: u8) -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([byte; 32])
}

/// A proven movement with one member household whose members gave `organization` hours against
/// four paid hours of repression, paying `provision` to that household.
fn movement(organization: u64, provision: u128) -> Movement {
    Movement {
        members: BTreeSet::from([principal(1)]),
        proven: true,
        organization_hours: organization,
        repression_hours: 4,
        workplaces: BTreeMap::new(),
        provision: BTreeMap::from([(principal(1), provision)]),
        concessions: vec![],
    }
}

fn goes_along(rent_share: u128) -> Standing {
    Standing {
        clears: true,
        shortfall: Some(0),
        rent_share,
        ..Standing::default()
    }
}

fn went_without(shortfall: u128) -> Standing {
    Standing {
        clears: false,
        shortfall: Some(shortfall),
        ..Standing::default()
    }
}

#[test]
fn a_household_that_clears_with_no_movement_goes_along_as_a_liberal() {
    let corner = class_orientation::orient(&goes_along(0), principal(1), None, Corner::Unread, 0)
        .expect("the arithmetic stays in range");
    assert_eq!(corner, Corner::Liberal);
}

#[test]
fn a_household_that_went_without_and_has_no_proven_way_out_is_stranded() {
    for movement in [
        None,
        Some(Movement {
            proven: false,
            ..movement(4, 1_000)
        }),
    ] {
        let corner = class_orientation::orient(
            &went_without(10),
            principal(1),
            movement.as_ref(),
            Corner::Liberal,
            0,
        )
        .expect("the arithmetic stays in range");
        assert_eq!(corner, Corner::Stranded);
    }
}

#[test]
fn a_household_without_an_edge_to_the_movement_cannot_reach_revolution() {
    let corner = class_orientation::orient(
        &went_without(10),
        principal(2),
        Some(&movement(4, 1_000)),
        Corner::Unread,
        0,
    )
    .expect("the arithmetic stays in range");
    assert_eq!(corner, Corner::Stranded);
}

#[test]
fn proven_provision_that_covers_the_shortfall_after_repression_makes_a_revolutionary() {
    // Three of four members stand: a provision of 40 is worth 30, which covers a shortfall of 30
    // and not one of 31.
    let reached = class_orientation::orient(
        &went_without(30),
        principal(1),
        Some(&movement(3, 40)),
        Corner::Unread,
        0,
    );
    assert_eq!(
        reached.expect("the arithmetic stays in range"),
        Corner::Revolutionary
    );
    let short = class_orientation::orient(
        &went_without(31),
        principal(1),
        Some(&movement(3, 40)),
        Corner::Unread,
        0,
    );
    assert_eq!(
        short.expect("the arithmetic stays in range"),
        Corner::Stranded
    );
}

#[test]
fn a_service_shortfall_or_an_unpriced_good_cannot_be_covered_by_money_yet() {
    let service = Standing {
        short_of_service: true,
        ..went_without(0)
    };
    let unpriced = Standing {
        shortfall: None,
        ..went_without(0)
    };
    for standing in [service, unpriced] {
        let corner = class_orientation::orient(
            &standing,
            principal(1),
            Some(&movement(4, 1_000)),
            Corner::Unread,
            0,
        )
        .expect("the arithmetic stays in range");
        assert_eq!(corner, Corner::Stranded);
    }
}

#[test]
fn when_both_clear_the_tie_goes_to_the_order() {
    // Going along keeps a margin of 10 and a rent share of 20; the movement pays exactly 20.
    let standing = Standing {
        margin: 10,
        ..goes_along(20)
    };
    let tie = class_orientation::orient(
        &standing,
        principal(1),
        Some(&movement(4, 20)),
        Corner::Unread,
        20,
    )
    .expect("the arithmetic stays in range");
    assert_eq!(tie, Corner::Liberal);
    let more = class_orientation::orient(
        &standing,
        principal(1),
        Some(&movement(4, 21)),
        Corner::Unread,
        20,
    )
    .expect("the arithmetic stays in range");
    assert_eq!(more, Corner::Revolutionary);
}

#[test]
fn a_falling_rent_share_turns_a_household_that_goes_along_fascist_and_it_stays_while_it_has_one() {
    let fell = class_orientation::orient(&goes_along(90), principal(1), None, Corner::Liberal, 100)
        .expect("the arithmetic stays in range");
    assert_eq!(fell, Corner::Fascist);
    let stays = class_orientation::orient(&goes_along(95), principal(1), None, Corner::Fascist, 90)
        .expect("the arithmetic stays in range");
    assert_eq!(stays, Corner::Fascist);
    let gone = class_orientation::orient(&goes_along(0), principal(1), None, Corner::Fascist, 95)
        .expect("the arithmetic stays in range");
    assert_eq!(
        gone,
        Corner::Fascist,
        "a rent share that fell to nothing still fell"
    );
    let after = class_orientation::orient(&goes_along(0), principal(1), None, Corner::Fascist, 0)
        .expect("the arithmetic stays in range");
    assert_eq!(after, Corner::Liberal);
}

#[test]
fn a_fascist_household_crosses_only_once_its_rent_share_no_longer_covers_it() {
    // It spends 10 beyond its needs on a rent share of 50: it goes along only with its rent.
    let held = Standing {
        margin: 10,
        ..goes_along(50)
    };
    let movement = movement(4, 1_000);
    let corner =
        class_orientation::orient(&held, principal(1), Some(&movement), Corner::Fascist, 50)
            .expect("the arithmetic stays in range");
    assert_eq!(corner, Corner::Fascist);
    // Once it goes without, the gate opens.
    let fell = class_orientation::orient(
        &went_without(10),
        principal(1),
        Some(&movement),
        Corner::Fascist,
        50,
    )
    .expect("the arithmetic stays in range");
    assert_eq!(fell, Corner::Revolutionary);
    // So it does once it would keep its needs without its rent.
    let free = Standing {
        margin: 1_000,
        ..goes_along(50)
    };
    let crossed =
        class_orientation::orient(&free, principal(1), Some(&movement), Corner::Fascist, 50)
            .expect("the arithmetic stays in range");
    assert_eq!(crossed, Corner::Revolutionary);
}

#[test]
fn a_fascist_household_that_no_longer_needs_its_rent_returns_to_the_order_once_the_rent_holds() {
    let free = Standing {
        margin: 100,
        ..goes_along(50)
    };
    assert_eq!(
        class_orientation::orient(&free, principal(1), None, Corner::Fascist, 50)
            .expect("the arithmetic stays in range"),
        Corner::Liberal
    );
}

#[test]
fn the_social_wage_counts_on_the_side_of_going_along() {
    let standing = Standing {
        social_wage: 30,
        ..goes_along(0)
    };
    let corner = class_orientation::orient(
        &standing,
        principal(1),
        Some(&movement(4, 30)),
        Corner::Unread,
        0,
    )
    .expect("the arithmetic stays in range");
    assert_eq!(corner, Corner::Liberal);
}

#[test]
fn the_rent_share_is_the_wages_that_command_hours_beyond_those_given_plus_distributions() {
    let stake = HouseholdStake {
        wages: 1_000,
        commanded: 4_000,
        given: 3_000,
        distributions: 7,
        transfers: 0,
    };
    assert_eq!(
        class_orientation::rent_share(&stake).expect("the arithmetic stays in range"),
        257
    );
    let exploited = HouseholdStake {
        commanded: 3_000,
        given: 4_000,
        ..stake
    };
    assert_eq!(
        class_orientation::rent_share(&exploited).expect("the arithmetic stays in range"),
        7
    );
}

#[test]
fn every_corner_keeps_its_stored_code() {
    for corner in [
        Corner::Unread,
        Corner::Liberal,
        Corner::Revolutionary,
        Corner::Fascist,
        Corner::Stranded,
    ] {
        assert_eq!(Corner::from_code(corner.code()), Some(corner));
    }
    assert_eq!(Corner::from_code(5), None);
}

#[test]
fn a_share_of_persons_rounds_down_and_the_larger_share_wins_exactly() {
    let third = Share { part: 1, whole: 3 };
    let half = Share { part: 2, whole: 4 };
    assert_eq!(
        third.max(half).expect("the arithmetic stays in range"),
        half
    );
    assert_eq!(
        half.max(third).expect("the arithmetic stays in range"),
        half
    );
    assert_eq!(third.of(10).expect("the arithmetic stays in range"), 3);
    assert_eq!(
        Share::default()
            .of(10)
            .expect("the arithmetic stays in range"),
        0
    );
    assert_eq!(
        class_orientation::unmet_share(5, 0),
        Share { part: 5, whole: 5 }
    );
    assert_eq!(
        class_orientation::unmet_share(0, 0),
        Share { part: 0, whole: 1 }
    );
}

#[test]
fn the_movement_survives_by_its_hours_over_the_hours_spent_against_it() {
    let against = |organization, repression| Movement {
        organization_hours: organization,
        repression_hours: repression,
        ..Movement::default()
    };
    assert_eq!(against(3, 4).survival(), (3, 4));
    assert_eq!(against(9, 4).survival(), (4, 4));
    assert_eq!(against(0, 4).survival(), (0, 4));
    assert_eq!(against(0, 0).survival(), (1, 1));
    assert_eq!(against(7, 0).survival(), (1, 1));
}

#[test]
fn the_persons_standing_with_the_movement_are_those_whose_corner_is_revolutionary() {
    let count = |along, without| {
        class_orientation::standing_with_the_movement(90, 30, (along, without))
            .expect("thirty of ninety went without")
    };
    assert_eq!(count(Corner::Revolutionary, Corner::Revolutionary), 90);
    assert_eq!(count(Corner::Liberal, Corner::Revolutionary), 30);
    assert_eq!(count(Corner::Revolutionary, Corner::Stranded), 60);
    assert_eq!(count(Corner::Liberal, Corner::Stranded), 0);
    assert!(
        class_orientation::standing_with_the_movement(10, 11, (Corner::Liberal, Corner::Liberal))
            .is_err(),
        "more persons went without than the membership holds"
    );
}

#[test]
fn the_persons_who_would_inform_are_the_fascist_corner_and_half_the_liberal_one() {
    assert_eq!(class_orientation::informing(40, 0).expect("counts"), 40);
    assert_eq!(
        class_orientation::informing(0, 31).expect("counts"),
        15,
        "half of the liberal persons, rounded down: some won't"
    );
    assert_eq!(class_orientation::informing(10, 20).expect("counts"), 20);
    assert!(class_orientation::informing(u64::MAX, 2).is_err());
    let mut pool = PoolCount::default();
    pool.add(90, 30, (Corner::Liberal, Corner::Revolutionary))
        .expect("thirty of ninety went without");
    pool.add(50, 10, (Corner::Fascist, Corner::Stranded))
        .expect("ten of fifty went without");
    assert_eq!(
        pool,
        PoolCount {
            all: 140,
            revolutionary: 30,
            fascist: 40,
            liberal: 60,
        }
    );
    assert_eq!(
        class_orientation::informing(pool.fascist, pool.liberal).expect("counts"),
        70
    );
}

#[test]
fn a_pools_cards_carry_the_county_it_lives_in_and_a_pool_in_no_county_deals_none() {
    let residents = [
        FinalDemandPrincipal {
            id: principal(1),
            location: "county:26163".parse().expect("Wayne county"),
        },
        FinalDemandPrincipal {
            id: principal(2),
            location: "foreign:canada".parse().expect("Canada"),
        },
        FinalDemandPrincipal {
            id: principal(3),
            location: "county:26125".parse().expect("Oakland county"),
        },
    ];
    let counties = super::counties(&residents);
    assert_eq!(
        counties,
        BTreeMap::from([(principal(1), *b"26163"), (principal(3), *b"26125")]),
        "a principal abroad lives in no county"
    );
    let mut pool = PoolCount::default();
    pool.add(90, 30, (Corner::Fascist, Corner::Revolutionary))
        .expect("thirty of ninety went without");
    let (mut sanctuary, mut informants) = (Vec::new(), Vec::new());
    for byte in [1, 2, 3] {
        pool.deal(principal(byte), &counties, &mut sanctuary, &mut informants)
            .expect("counts");
    }
    assert_eq!(
        sanctuary,
        vec![
            EngagementSanctuary {
                household: [1; 32],
                persons: 30,
                of: 90,
                county: *b"26163",
            },
            EngagementSanctuary {
                household: [3; 32],
                persons: 30,
                of: 90,
                county: *b"26125",
            },
        ]
    );
    assert_eq!(
        informants,
        vec![
            EngagementInformant {
                household: [1; 32],
                persons: 60,
                of: 90,
                county: *b"26163",
            },
            EngagementInformant {
                household: [3; 32],
                persons: 60,
                of: 90,
                county: *b"26125",
            },
        ],
        "the pool abroad is at no fight's table"
    );
}

/// A household that needs 28 units of food and got 8 at a shop that asks 4 a unit, where the shortage bid the
/// price up to `paid`: where it lands with a movement that brought it `provision` and that it is a member of, while
/// the State's program paid it `aid`.
fn after_a_shortage(paid: i128, aid: i128, provision: u128) -> Corner {
    fed_in_a_shortage(paid, aid, &movement(4, provision), 0)
}

/// The same household where `movement` stands and `grown` units of the 8 it got came from common land.
fn fed_in_a_shortage(paid: i128, aid: i128, movement: &Movement, grown: u64) -> Corner {
    let (shop, food, unit) = (
        SiteId::from_bytes([3; 32]),
        GoodId::from_bytes([4; 32]),
        UnitId::from_bytes([5; 32]),
    );
    let harvest = CommonHarvestReceipt {
        period: 6,
        household: principal(1),
        good_id: food,
        unit_id: unit,
        quantity: grown,
        hours: 90,
    };
    let stakes = BTreeMap::new();
    let consumption = [HouseholdConsumptionReceipt {
        period: 6,
        principal_id: principal(1),
        good_id: food,
        unit_id: unit,
        required_quantity: 28,
        available_quantity: 8,
        consumed_quantity: 8,
        unmet_quantity: 20,
        closing_quantity: 0,
    }];
    let demand = [HouseholdDemandReceipt {
        period: 6,
        principal_id: principal(1),
        retailer_site_id: shop,
        good_id: food,
        unit_id: unit,
        order_id: OrderId::from_bytes([6; 32]),
        opening_stock: 0,
        required_quantity: 28,
        desired_quantity: 28,
        requested_quantity: 28,
        admitted_quantity: 8,
        fulfilled_quantity: 8,
        expired_quantity: 0,
        unit_price: Currency::from_micro_units(paid),
    }];
    let short = MarketClearingReceipt {
        period: 6,
        moment: MarketMoment::HouseholdGoods,
        site_id: shop,
        good_id: food,
        unit_id: unit,
        quote_price: Currency::from_micro_units(4),
        clearing_price: Currency::from_micro_units(paid),
        supply: 8,
        demand_at_quote: 28,
        sold_quantity: 8,
        bidders: 1,
        served_bidders: 1,
    };
    let markets = if paid > 4 { vec![short] } else { vec![] };
    let programs = [PublicProgramReceipt {
        period: 6,
        public_account: PublicAccountId::from_bytes([7; 32]),
        program: PublicProgramKey::new("dependency_food_aid").expect("a program's name"),
        recipient: principal(1),
        rank: 0,
        covered_persons: 10,
        due: Currency::from_micro_units(aid),
        paid: Currency::from_micro_units(aid),
        unfunded: Currency::from_micro_units(0),
    }];
    let standings = class_orientation::standings(&OrientationReceipts {
        stakes: &stakes,
        consumption: &consumption,
        services: &[],
        demand: &demand,
        markets: &markets,
        tiers: &[],
        programs: &programs,
        harvests: &[harvest],
        labor_use: &[],
        movement: Some(movement),
        residents: &[],
        unhoused: &BTreeMap::new(),
    })
    .expect("the arithmetic stays in range");
    class_orientation::orient(
        &standings[&principal(1)],
        principal(1),
        Some(movement),
        Corner::Stranded,
        0,
    )
    .expect("the arithmetic stays in range")
}

#[test]
fn aid_that_covers_the_need_wins_a_household_over_in_a_shortage() {
    // It went without 20 units, which cost 80 to bring it. The aid covers them, whatever the few that the shop
    // had left were bid up to.
    for paid in [4, 14, 5_000_000] {
        assert_eq!(
            after_a_shortage(paid, 0, 80),
            Corner::Revolutionary,
            "{paid}"
        );
        assert_eq!(after_a_shortage(paid, 0, 79), Corner::Stranded, "{paid}");
    }
}

/// The food aid and the pensions the country pays the people of its dependencies (ADR403) are on the other side of
/// the scales: they would be lost. They count as the money they are, beside a need that counts at the shop's posted
/// price, so a shortage makes neither look larger.
#[test]
fn a_dependencys_federal_aid_counts_as_the_money_it_is_in_a_shortage_too() {
    for paid in [4, 14, 5_000_000] {
        assert_eq!(
            after_a_shortage(paid, 30, 110),
            Corner::Revolutionary,
            "{paid}"
        );
        assert_eq!(after_a_shortage(paid, 30, 109), Corner::Stranded, "{paid}");
    }
}

#[test]
fn food_from_common_land_wins_over_whoever_it_feeds_at_the_shops_own_price() {
    // It took 8 units grown on common land, worth 32 at the shop's asking price, and went without 20 worth 80. Nobody
    // in the household is a member, and nothing else reached it: 48 more would have covered it.
    let strangers = |proven, provision| Movement {
        members: BTreeSet::new(),
        proven,
        ..movement(4, provision)
    };
    assert_eq!(
        fed_in_a_shortage(14, 0, &strangers(true, 48), 8),
        Corner::Revolutionary
    );
    assert_eq!(
        fed_in_a_shortage(14, 0, &strangers(true, 47), 8),
        Corner::Stranded
    );
    // Without the food the movement does not reach it, and an unproven movement reaches nobody.
    assert_eq!(
        fed_in_a_shortage(14, 0, &strangers(true, 80), 0),
        Corner::Stranded
    );
    assert_eq!(
        fed_in_a_shortage(14, 0, &strangers(false, 48), 8),
        Corner::Stranded
    );
}
