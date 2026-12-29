//! The class orientation's own rules: what a household group shows, and what its leaning deals the Contact decks.

use super::{Movement, OrientationReceipts, PoolCount};
use crate::class_orientation;
use crate::class_reading::HouseholdStake;
use crate::leaning::{GroupLeaning, Leaning, Part};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    FinalDemandPrincipal, FinalDemandPrincipalId, GoodId, HouseholdConsumptionReceipt,
    PublicAccountId, PublicProgramKey, PublicProgramReceipt, UnitId,
};
use babylon_practice_contract::{EngagementInformant, EngagementSanctuary};
use std::collections::BTreeMap;

fn principal(byte: u8) -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([byte; 32])
}

#[test]
fn the_rent_share_is_the_pay_beyond_their_own_hours_plus_distributions() {
    let stake = HouseholdStake {
        gain: 100,
        distributions: 7,
        transfers: 50,
        ..HouseholdStake::default()
    };
    assert_eq!(class_orientation::rent_share(&stake), Ok(107));
    let most = HouseholdStake {
        gain: u128::MAX,
        ..stake
    };
    assert!(class_orientation::rent_share(&most).is_err());
}

#[test]
fn a_need_with_nothing_required_counts_whole() {
    let part = |part, whole| Part { part, whole };
    assert_eq!(class_orientation::unmet_share(5, 0), part(5, 5));
    assert_eq!(class_orientation::unmet_share(0, 0), part(0, 1));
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
fn the_persons_who_would_inform_are_those_who_took_the_offer_and_half_of_those_who_go_along() {
    assert_eq!(class_orientation::informing(40, 0), Ok(40));
    assert_eq!(
        class_orientation::informing(0, 31),
        Ok(15),
        "half of those who go along, rounded down: some won't"
    );
    assert_eq!(class_orientation::informing(10, 20), Ok(20));
    assert!(class_orientation::informing(u64::MAX, 2).is_err());
    let pool = PoolCount::of(&GroupLeaning {
        holding: Leaning {
            liberal: 50,
            fascist: 40,
            stranded: 10,
            ..Leaning::default()
        },
        nothing_to_lose: Leaning {
            liberal: 10,
            revolutionary: 30,
            ..Leaning::default()
        },
    });
    assert_eq!(
        pool,
        PoolCount {
            all: 140,
            revolutionary: 30,
            fascist: 40,
            liberal: 60,
        }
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
    let pool = PoolCount {
        all: 90,
        revolutionary: 30,
        fascist: 60,
        liberal: 0,
    };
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

#[test]
fn those_who_went_without_are_the_largest_share_of_any_one_need_and_programs_are_the_social_wage() {
    let need = |good: u8, unmet: u64| HouseholdConsumptionReceipt {
        period: 6,
        principal_id: principal(1),
        good_id: GoodId::from_bytes([good; 32]),
        unit_id: UnitId::from_bytes([5; 32]),
        required_quantity: 28,
        available_quantity: 28 - unmet,
        consumed_quantity: 28 - unmet,
        unmet_quantity: unmet,
        closing_quantity: 0,
    };
    let programs = [PublicProgramReceipt {
        period: 6,
        public_account: PublicAccountId::from_bytes([7; 32]),
        program: PublicProgramKey::new("dependency_food_aid").expect("a program's name"),
        recipient: principal(1),
        rank: 0,
        covered_persons: 10,
        due: Currency::from_micro_units(30),
        paid: Currency::from_micro_units(30),
        unfunded: Currency::from_micro_units(0),
    }];
    let standings = class_orientation::standings(&OrientationReceipts {
        stakes: &BTreeMap::new(),
        consumption: &[need(1, 4), need(2, 20), need(3, 0)],
        services: &[],
        tiers: &[],
        programs: &programs,
        harvests: &[],
        demand: &[],
        markets: &[],
        labor_use: &[],
        movement: None,
        residents: &[],
        unhoused: &BTreeMap::new(),
    })
    .expect("the arithmetic stays in range");
    let shown = standings[&principal(1)];
    assert_eq!(
        shown.without,
        Part {
            part: 20,
            whole: 28
        }
    );
    assert_eq!(shown.social_wage, 30);
    let mut housed = shown;
    class_orientation::go_without_a_home(&mut housed, Some(&(1, 10)));
    assert_eq!(housed.without, shown.without, "the hungry hold more");
    class_orientation::go_without_a_home(&mut housed, Some(&(9, 10)));
    assert_eq!(housed.without, Part { part: 9, whole: 10 });
}

/// How many of a hundred people the movement keeps, where `members` of them are its own, its fund paid `fund`, and food
/// it grew worth `grown` reached them.
fn kept(members: u64, fund: u128, grown: u128, proven: bool) -> u64 {
    let movement = Movement {
        members: BTreeMap::from([(principal(1), members)]),
        provision: BTreeMap::from([(principal(1), fund)]),
        came_through: proven,
        ..Movement::default()
    };
    let standing = super::Standing {
        rent_share: 1_000,
        grown,
        ..super::Standing::default()
    };
    let group = super::GroupPeople {
        memberships: Vec::new(),
        people: 100,
        holding: 100,
    };
    super::provided_for(Some(&movement), principal(1), &standing, &group)
        .expect("the arithmetic stays in range")
}

#[test]
fn food_from_common_land_reaches_whoever_it_feeds_and_a_fund_only_the_members() {
    // Each of the hundred has 10 to give up.
    assert_eq!(kept(5, 200, 0, true), 5, "a fund pays the members");
    assert_eq!(kept(5, 0, 200, true), 20, "food feeds the neighbors too");
    assert_eq!(
        kept(0, 0, 200, true),
        20,
        "and wins them with no member there"
    );
    assert_eq!(kept(0, 0, 0, true), 0);
    assert_eq!(
        kept(5, 0, 200, false),
        0,
        "an unproven movement keeps nobody"
    );
}
