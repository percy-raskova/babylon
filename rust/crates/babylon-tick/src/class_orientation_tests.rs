//! The class orientation's own rules: what a household group shows, and what its leaning deals the Contact decks.

use super::{
    ClassPeople, GroupPeople, HomeStanding, Movement, OfferMade, OrientationReceipts, PoolCount,
    Standing,
};
use crate::class_orientation;
use crate::class_reading::{Crew, HouseholdStake, Relation};
use crate::leaning::{GroupLeaning, Leaning, Part, Showing};
use crate::material_world::{ClassHoursRegister, GroupMemory, WorkplaceMemory, YEAR_PERIODS};
use crate::nation_sides::NationPart;
use babylon_graph::substrate::HyperedgeId;
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    CommonHarvestReceipt, FinalDemandPrincipal, FinalDemandPrincipalId, GoodId,
    HouseholdConsumptionReceipt, HouseholdDemandReceipt, HouseholdServiceReceipt,
    MarketClearingReceipt, MarketMoment, OrderId, PublicAccountId, PublicProgramKey,
    PublicProgramReceipt, SiteId, UnitId,
};
use babylon_practice_contract::{
    EngagementInformant, EngagementSanctuary, FactionPlace, OrganizationMemberId,
    OrganizerMemberContactHours, OrganizerMemberContacts, OrganizerPrisonHours,
    OrganizerPrisonWork, OrganizerStrikeTerms,
};
use std::collections::{BTreeMap, BTreeSet};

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
fn an_owner_stands_to_lose_the_home_s_worth_over_a_year_less_the_interest_that_would_end() {
    let owner = |equity, interest| HomeStanding {
        households: 1,
        equity,
        interest,
        ..HomeStanding::default()
    };
    assert_eq!(owner(1_300, 40).pays(), 60);
    assert_eq!(owner(1_300, 0).pays(), 100, "paid off, it has most to lose");
    assert_eq!(
        owner(0, 40).pays(),
        0,
        "owing all it is worth, it has nothing in it to lose"
    );
    let mut standing = Standing {
        rent_share: 5,
        social_wage: 7,
        ..Standing::default()
    };
    class_orientation::stand_at_home(&mut standing, &owner(1_300, 40));
    assert_eq!(
        standing.going_along_pays(),
        Ok(72),
        "counted once, beside pay"
    );
}

#[test]
fn where_nobody_is_paid_a_paid_off_home_is_what_the_jobless_have_to_lose() {
    let home = HomeStanding {
        households: 10,
        paid_off: 6,
        ..HomeStanding::default()
    };
    let part = |part, whole| Part { part, whole };
    let held = |stake: &HouseholdStake, home: &HomeStanding| {
        class_orientation::held_out_of_work(stake, home)
    };
    let nobody = HouseholdStake::default();
    assert_eq!(held(&nobody, &home).of(50), 30);
    assert_eq!(held(&nobody, &HomeStanding::default()).of(50), 0);
    let paid = at_work(&[(1, 5)]);
    assert_eq!(
        held(&paid, &home),
        held(&paid, &HomeStanding::default()),
        "pay decides it for a group that is paid"
    );
    assert_ne!(held(&paid, &home), part(6, 10));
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
        demand: &[],
        markets: &[],
        harvests: &[],
        public_offices: &BTreeSet::new(),
        tiers: &[],
        programs: &programs,
        labor_use: &[],
        movement: None,
        residents: &[],
        homes: &BTreeMap::new(),
        offer: None,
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
    let without = |without| HomeStanding {
        households: 10,
        without,
        ..HomeStanding::default()
    };
    class_orientation::stand_at_home(&mut housed, &without(1));
    assert_eq!(housed.without, shown.without, "the hungry hold more");
    class_orientation::stand_at_home(&mut housed, &without(9));
    assert_eq!(housed.without, Part { part: 9, whole: 10 });
    assert_eq!(housed.home_share, 0, "nobody of the group owns");
}

#[test]
fn a_household_short_of_a_service_goes_without_as_one_short_of_a_good_does() {
    let consumption = [HouseholdConsumptionReceipt {
        period: 6,
        principal_id: principal(1),
        good_id: GoodId::from_bytes([1; 32]),
        unit_id: UnitId::from_bytes([5; 32]),
        required_quantity: 28,
        available_quantity: 24,
        consumed_quantity: 24,
        unmet_quantity: 4,
        closing_quantity: 0,
    }];
    let visit = |household: u8, unmet: u64| HouseholdServiceReceipt {
        period: 6,
        principal_id: principal(household),
        good_id: GoodId::from_bytes([2; 32]),
        unit_id: UnitId::from_bytes([5; 32]),
        required_quantity: 28,
        performed_quantity: 28 - unmet,
        satisfied_quantity: 28 - unmet,
        unmet_quantity: unmet,
        unused_quantity: 0,
    };
    let standings = class_orientation::standings(&OrientationReceipts {
        stakes: &BTreeMap::new(),
        consumption: &consumption,
        services: &[visit(1, 21), visit(2, 7)],
        demand: &[],
        markets: &[],
        harvests: &[],
        public_offices: &BTreeSet::new(),
        tiers: &[],
        programs: &[],
        labor_use: &[],
        movement: None,
        residents: &[],
        homes: &BTreeMap::new(),
        offer: None,
    })
    .expect("the arithmetic stays in range");
    let without = |household| standings[&principal(household)].without;
    assert_eq!(
        without(1),
        Part {
            part: 21,
            whole: 28
        }
    );
    assert_eq!(without(2), Part { part: 7, whole: 28 });
}

#[test]
fn the_observer_reads_each_leaning_in_the_order_of_the_counts() {
    let leaning = Leaning {
        liberal: 7,
        revolutionary: 5,
        fascist: 3,
        stranded: 1,
    };
    let paired: Vec<_> = class_orientation::LEANINGS
        .into_iter()
        .zip(leaning.counts())
        .collect();
    assert_eq!(
        paired,
        [
            ("class/liberal", 7),
            ("class/revolutionary", 5),
            ("class/fascist", 3),
            ("class/stranded", 1),
        ]
    );
}

/// A household that received food from common land while its shop sold at a shortage price.
fn fed_in_a_shortage(paid: i128, grown: u64) -> Standing {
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

    let standings = class_orientation::standings(&OrientationReceipts {
        stakes: &stakes,
        consumption: &consumption,
        services: &[],
        demand: &demand,
        markets: &markets,
        tiers: &[],
        programs: &[],
        harvests: &[harvest],
        public_offices: &BTreeSet::new(),
        labor_use: &[],
        movement: None,
        residents: &[],
        homes: &BTreeMap::new(),
        offer: None,
    })
    .expect("the arithmetic stays in range");
    standings[&principal(1)]
}

#[test]
fn food_from_common_land_reaches_nonmembers_at_the_shops_posted_price() {
    let group = super::GroupPeople {
        memberships: vec![],
        people: 5,
        holding: 5,
    };
    let mut movement = Movement {
        came_through: true,
        organization_hours: 4,
        repression_hours: 4,
        provision: BTreeMap::from([(principal(1), 8)]),
        ..Movement::default()
    };
    let covered = |standing: &Standing, movement: &Movement| {
        super::provided_for(Some(movement), principal(1), standing, &group).expect("in range")
    };
    for paid in [4, 14] {
        let mut shown = fed_in_a_shortage(paid, 8);
        shown.rent_share = 50;
        assert_eq!(shown.grown, 32);
        assert_eq!(
            shown.without,
            Part {
                part: 20,
                whole: 28
            }
        );
        let amounts = super::weighed(&shown, 0, Some(&movement), principal(1)).expect("in range");
        assert_eq!(amounts.strike_pay, 40);
        assert_eq!(amounts.rent_share, 50);
        assert_eq!(
            covered(&shown, &movement),
            4,
            "forty covers four shares of ten"
        );
        movement.organization_hours = 2;
        assert_eq!(covered(&shown, &movement), 2);
        movement.organization_hours = 4;
        movement.came_through = false;
        assert_eq!(covered(&shown, &movement), 0);
        movement.came_through = true;
        shown.grown = 0;
        shown.rent_share = 5;
        assert_eq!(covered(&shown, &movement), 0, "no food and no members");
    }
}

#[test]
fn hours_sent_away_from_the_workplace_do_not_count_as_meeting_its_workers() {
    let mut movement = Movement::default();
    let mut contacts = OrganizerMemberContacts {
        workplace: OrganizerStrikeTerms {
            site_id: [1; 32],
            unit_id: [2; 32],
        },
        receipt_id: [3; 32],
        hours: vec![OrganizerMemberContactHours {
            member: OrganizationMemberId::from_bytes([4; 32]),
            household: [5; 32],
            hours: 6,
        }],
        households_reached: 3,
        at_doors: true,
        at_prison: None,
        on_common_land: false,
        standing: false,
        giving_care: false,
    };
    let site = SiteId::from_bytes([1; 32]);
    movement.record_contacts(&contacts, &[]);
    contacts.at_doors = false;
    contacts.on_common_land = true;
    movement.record_contacts(&contacts, &[]);
    contacts.on_common_land = false;
    contacts.at_prison = Some(OrganizerPrisonWork {
        prison: 1,
        to: OrganizerPrisonHours::Study,
    });
    movement.record_contacts(&contacts, &[]);
    assert_eq!(movement.reached_at(site), 0);
    contacts.at_prison = None;
    movement.record_contacts(&contacts, &[]);
    assert_eq!(movement.reached_at(site), 3);
    assert_eq!(movement.organization_hours, 24);
    assert_eq!(movement.workplaces[&site].given, 24);
}

/// A group's people at work, `settlers` of them of the Settler nation and `others` of an oppressed one.
fn nations(settlers: u64, others: u64) -> Vec<NationPart> {
    [(true, settlers), (false, others)]
        .map(|(settler, at_work)| NationPart {
            settler,
            own: at_work,
            at_work,
            ..NationPart::default()
        })
        .to_vec()
}

/// An offer of 10 a period to six in ten of the first group, whose hundred waged people were paid 40,000.
fn offer(dues_bps: u16) -> OfferMade {
    OfferMade {
        to: BTreeMap::from([(principal(1), nations(60, 40))]),
        police: Some(SiteId::from_bytes([9; 32])),
        each: 10,
        wages: BTreeMap::from([(principal(1), 40_000)]),
        dues_bps,
        pays: true,
    }
}

/// The people of `principal(1)` at work, by workplace; the police work at the ninth.
fn at_work(crews: &[(u8, u64)]) -> HouseholdStake {
    let crew = |&(site, people): &(u8, u64)| {
        let crew = Crew {
            people,
            over: people,
            own: 0,
        };
        (SiteId::from_bytes([site; 32]), crew)
    };
    HouseholdStake {
        at_work: crews.iter().map(crew).collect(),
        ..HouseholdStake::default()
    }
}

/// The leanings of `of`'s hundred people, whom going along paid `before` each for a year and pays `standing` now. All of
/// them have something to lose. Only the nations of `principal(1)` are ever counted, in `offer`.
fn leaning_of(
    of: FinalDemandPrincipalId,
    offer: Option<&OfferMade>,
    stake: &HouseholdStake,
    standing: &Standing,
    (before, proven): (u64, bool),
) -> Leaning {
    let group = GroupPeople {
        memberships: vec![ClassPeople {
            class: HyperedgeId(1),
            relation: Relation::LabourAristocracy,
            persons: 100,
            holding: 100,
        }],
        people: 100,
        holding: 100,
    };
    let each = standing.going_along_pays().expect("in range") / 100;
    let whole = Showing {
        people: 100,
        holding: 100,
        paid_each: u64::try_from(each).expect("small"),
        met: if proven { Part::ALL } else { Part::NONE },
        without: 0,
        won: 0,
        joined_at_home: 0,
        provided_for: 0,
        kept: 0,
        kept_each: 0,
        proven,
        offered: Part::ALL,
        bid: false,
        outbid: 0,
    };
    let receipts = OrientationReceipts {
        stakes: &BTreeMap::new(),
        consumption: &[],
        services: &[],
        demand: &[],
        markets: &[],
        harvests: &[],
        public_offices: &BTreeSet::new(),
        tiers: &[],
        programs: &[],
        labor_use: &[],
        movement: None,
        residents: &[],
        homes: &BTreeMap::new(),
        offer,
    };
    // A year at `before` a person, and then a year of what they are paid now.
    let paid = [[before; YEAR_PERIODS], [whole.paid_each; YEAR_PERIODS]].concat();
    let remembered = GroupMemory {
        paid,
        ..GroupMemory::default()
    };
    let mut memory = ClassHoursRegister {
        groups: BTreeMap::from([(of, remembered.clone())]),
        nations: BTreeMap::from([(principal(1), vec![remembered; 2])]),
        ..ClassHoursRegister::default()
    };
    let around = (of, &receipts);
    let sides = class_orientation::lean_group(&group, standing, stake, &whole, around, &mut memory)
        .expect("the nations lean");
    crate::nation_sides::sum(sides.into_iter().map(|side| side.holding))
}

/// The offer of [`offer`] with `settlers` of a hundred of the first group's people of the Settler nation.
fn offer_to(settlers: u64) -> OfferMade {
    OfferMade {
        to: BTreeMap::from([(principal(1), nations(settlers, 100 - settlers))]),
        ..offer(200)
    }
}

#[test]
fn the_settler_program_is_offered_to_settlers_where_nations_are_counted_and_to_everyone_elsewhere()
{
    let offer = offer(200);
    // Everything is gone, so all of the hundred are threatened.
    let fascist = |group, offer| {
        let nothing = (&HouseholdStake::default(), &Standing::default());
        leaning_of(principal(group), offer, nothing.0, nothing.1, (100, false)).fascist
    };
    assert_eq!(fascist(1, Some(&offer)), 60);
    assert_eq!(fascist(2, Some(&offer)), 100, "a group outside the county");
    assert_eq!(fascist(1, None), 100, "a world that counts no nations");
}

/// R2 of ADR367: "never fascist" is what the program pays and not what someone is.
#[test]
fn someone_of_an_oppressed_nation_takes_the_offer_only_on_a_police_wage() {
    // Everything is gone: all of them are threatened.
    let lean = |settlers, stake| {
        let nothing = Standing::default();
        let offer = offer_to(settlers);
        leaning_of(principal(1), Some(&offer), stake, &nothing, (100, false))
    };
    let took = |fascist| Leaning {
        fascist,
        stranded: 100 - fascist,
        ..Leaning::default()
    };
    let elsewhere = at_work(&[(5, 100)]);
    let some_police = at_work(&[(5, 80), (9, 20)]);
    assert_eq!(lean(100, &elsewhere), took(100), "all of them settlers");
    assert_eq!(lean(0, &elsewhere), took(0), "none of them, and no police");
    assert_eq!(lean(0, &some_police), took(20), "the police among them");
    assert_eq!(
        lean(50, &some_police),
        took(60),
        "half settlers, and a fifth of the rest"
    );
}

/// R1.2 of ADR367: what an oppressed nation's owners win for themselves is part of what going along pays, so it holds
/// them to the order whatever their nation, and no nation stands with the movement for being one.
#[test]
fn what_owners_gain_holds_them_to_the_order_whatever_their_nation() {
    // Nobody pays them a wage: all of it is their share of profit.
    let owners = HouseholdStake {
        distributions: 2_000,
        ..HouseholdStake::default()
    };
    let standing = Standing {
        rent_share: super::rent_share(&owners).expect("in range"),
        ..Standing::default()
    };
    let along = Leaning {
        liberal: 100,
        ..Leaning::default()
    };
    for settlers in [0, 40, 100] {
        let offer = offer_to(settlers);
        let leaning = leaning_of(principal(1), Some(&offer), &owners, &standing, (20, true));
        assert_eq!(leaning, along, "{settlers} in a hundred settlers");
    }
}

#[test]
fn the_militia_finds_those_who_took_the_offer_where_it_is_worth_more_than_dues() {
    let site = SiteId::from_bytes([5; 32]);
    let crew = Crew {
        people: 100,
        over: 40,
        own: 0,
    };
    let stake = HouseholdStake {
        at_work: BTreeMap::from([(site, crew)]),
        ..HouseholdStake::default()
    };
    let leaning = |liberal, fascist| GroupLeaning {
        holding: Leaning {
            liberal,
            fascist,
            ..Leaning::default()
        },
        ..GroupLeaning::default()
    };
    // Ten of the settlers took the offer.
    let sides = [leaning(14, 10), leaning(16, 0)];
    // Half of the 200 people at work there were met within the year.
    let mut memory = ClassHoursRegister::default();
    memory.workplaces.insert(
        site,
        WorkplaceMemory {
            met: vec![60, 40],
            ..WorkplaceMemory::default()
        },
    );
    let workers = BTreeMap::from([(site, 200)]);
    let found = |group, dues_bps| {
        let mut found = BTreeMap::new();
        super::find_people(
            &mut found,
            principal(group),
            &offer(dues_bps),
            &stake,
            &sides,
            (&memory, &workers),
        );
        found.into_values().collect::<Vec<_>>()
    };
    let place = |open| FactionPlace {
        site: [5; 32],
        workers: 200,
        open,
        // Of the forty with something to lose, the six in ten it is offered to, half of them met.
        met: 12,
    };
    // Pay is 400 each: dues of two in a hundred cost 8, less than the offer's 10, and of three cost 12.
    assert_eq!(found(1, 200), [place(10)]);
    assert_eq!(found(1, 300), [place(0)]);
    assert_eq!(found(2, 200), [], "nobody outside the counted county");
}

#[test]
fn those_met_longest_ago_are_turned_back_first() {
    let mut memory = WorkplaceMemory {
        met: vec![3, 0, 5, 2],
        ..WorkplaceMemory::default()
    };
    crate::leaning::turn_back(&mut memory, 4);
    assert_eq!(memory.met, [4, 2]);
    crate::leaning::turn_back(&mut memory, 100);
    assert_eq!(memory.met, [0_u64; 0]);
}

/// A household of 100 that lacks a tenth of its care, a fifth of what an office does and, where `cold`, half its power.
fn carried(given: u64, cold: bool) -> Standing {
    let unit = UnitId::from_bytes([5; 32]);
    let service = |good: u8, unmet: u64| HouseholdServiceReceipt {
        period: 6,
        principal_id: principal(1),
        good_id: GoodId::from_bytes([good; 32]),
        unit_id: unit,
        required_quantity: 100,
        performed_quantity: 100 - unmet,
        satisfied_quantity: 100 - unmet,
        unmet_quantity: unmet,
        unused_quantity: 0,
    };
    let (care, office, power) = (2, 3, 4);
    let harvests = [CommonHarvestReceipt {
        period: 6,
        household: principal(1),
        good_id: GoodId::from_bytes([care; 32]),
        unit_id: unit,
        quantity: given,
        hours: given,
    }];
    let standings = class_orientation::standings(&OrientationReceipts {
        stakes: &BTreeMap::new(),
        consumption: &[],
        services: &[
            service(care, 10),
            service(office, 20),
            service(power, if cold { 50 } else { 0 }),
        ],
        demand: &[],
        markets: &[],
        harvests: &harvests,
        public_offices: &BTreeSet::from([(GoodId::from_bytes([office; 32]), unit)]),
        tiers: &[],
        programs: &[],
        labor_use: &[],
        movement: None,
        residents: &[],
        homes: &BTreeMap::new(),
        offer: None,
    })
    .expect("the arithmetic stays in range");
    standings[&principal(1)]
}

#[test]
fn a_program_keeps_those_whose_whole_shortfall_it_covers_whatever_the_offices_leave_undone() {
    let kept = |given, cold| carried(given, cold).kept(100);
    assert_eq!(kept(0, false), 0);
    assert_eq!(kept(4, false), 4);
    assert_eq!(kept(10, false), 10);
    assert_eq!(kept(10, true), 0, "care doesn't warm a cold home");
    assert_eq!(
        carried(10, false).without,
        Part {
            part: 20,
            whole: 100
        },
        "they still lack the office"
    );
}
