use super::JailedHousehold;
use crate::{
    FinalDemandPrincipalId, HouseholdLifecycleBook, HouseholdLifecycleRates,
    HouseholdLifecycleReceipt, MarketClearingPolicy, ResidentAges,
};
use babylon_kernel::economic_location::EconomicLocation;

#[test]
fn whole_people_and_carried_fraction_have_distinct_openings() {
    let h = FinalDemandPrincipalId::from_bytes([1; 32]);
    let rates = HouseholdLifecycleRates {
        births_per_million_working_age_per_period: 500_000,
        deaths_per_million_per_period: [0; 4],
    };
    let opening = ResidentAges {
        age_18_64: 1,
        ..ResidentAges::default()
    };
    let mut book =
        HouseholdLifecycleBook::new(rates, vec![(h, opening)]).expect("captured resident exposure");
    let first = book.positions[0]
        .next(rates, 1, 1)
        .expect("valid four-week population close");
    assert_eq!(
        (first.opening, first.births, first.closing),
        (opening, 0, opening)
    );
    let second = book.positions[0]
        .next(rates, 2, 1)
        .expect("valid four-week population close");
    assert_eq!(
        (second.births, second.reached_16, second.closing.under_16),
        (1, 0, 1)
    );
    second.validate().expect("age flows reconcile");
}
#[test]
fn known_birth_crosses_sixteen_eighteen_and_sixty_five_after_exact_elapsed_periods() {
    let principal = FinalDemandPrincipalId::from_bytes([2; 32]);
    let birth = HouseholdLifecycleRates {
        births_per_million_working_age_per_period: 1_000_000,
        deaths_per_million_per_period: [0; 4],
    };
    let mut book = HouseholdLifecycleBook::new(
        birth,
        vec![(
            principal,
            ResidentAges {
                age_18_64: 1,
                ..ResidentAges::default()
            },
        )],
    )
    .expect("valid captured age exposure");
    let p = &mut book.positions[0];
    p.next(birth, 1, 1)
        .expect("valid four-week population close");
    let no_birth = HouseholdLifecycleRates {
        births_per_million_working_age_per_period: 0,
        ..birth
    };
    let parent_exit = HouseholdLifecycleRates {
        deaths_per_million_per_period: [0, 0, 1_000_000, 0],
        ..no_birth
    };
    let sole_child = p
        .next(parent_exit, 2, 1)
        .expect("valid four-week population close");
    assert_eq!(
        sole_child.closing.persons().expect("resident count fits"),
        1
    );
    for n in 3..=208 {
        let r = p
            .next(no_birth, n, 1)
            .expect("valid four-week population close");
        assert_eq!(r.closing.under_16, 1);
        assert_eq!(r.reached_16, 0);
    }
    let r = p
        .next(no_birth, 209, 1)
        .expect("valid four-week population close");
    assert_eq!(r.reached_16, 1);
    assert_eq!(r.closing.age_16_17, 1);
    for n in 210..235 {
        assert_eq!(
            p.next(no_birth, n, 1)
                .expect("valid four-week population close")
                .reached_18,
            0
        );
    }
    assert_eq!(
        p.next(no_birth, 235, 1)
            .expect("valid four-week population close")
            .reached_18,
        1
    );
    for n in 236..846 {
        let r = p
            .next(no_birth, n, 1)
            .expect("valid four-week population close");
        assert_eq!(
            (r.reached_65, r.closing.age_18_64, r.closing.age_65_plus),
            (0, 1, 0),
            "P{n}"
        );
    }
    let senior = p
        .next(no_birth, 846, 1)
        .expect("valid four-week population close");
    assert_eq!((senior.reached_65, senior.closing.age_65_plus), (1, 1));
    assert_eq!(p.birthdays, []);
}
#[test]
fn ending_a_household_exhausts_actual_members_and_an_elder_can_still_work() {
    use crate::{StaffingMemberBinding, StaffingMemberId, StaffingMemberState, StaffingPoolId};
    let principal = FinalDemandPrincipalId::from_bytes([2; 32]);
    let mut book = HouseholdLifecycleBook::new(
        HouseholdLifecycleRates {
            births_per_million_working_age_per_period: 0,
            deaths_per_million_per_period: [0, 0, 0, 1_000_000],
        },
        vec![(
            principal,
            ResidentAges {
                age_65_plus: 1,
                ..ResidentAges::default()
            },
        )],
    )
    .expect("valid captured age exposure");
    let binding = StaffingMemberBinding::try_new(
        StaffingMemberId::from_bytes([3; 32]),
        principal,
        "county:26163".parse().expect("valid Wayne county key"),
        1,
    )
    .expect("valid captured age exposure");
    let pool = StaffingPoolId::from_bytes([4; 32]);
    let live = StaffingMemberState::try_new(binding.clone(), 1, 0).expect("one employed resident");
    let no_death = HouseholdLifecycleRates {
        deaths_per_million_per_period: [0; 4],
        ..book.rates
    };
    let r = book.positions[0]
        .next(no_death, 1, 1)
        .expect("valid four-week population close");
    assert_eq!(
        crate::reconcile_resident_workforce(&[r], &[], &[(pool, live.clone())])
            .expect("receipted force fits its opening residents"),
        []
    );
    let r = book.positions[0]
        .next(book.rates, 2, 1)
        .expect("valid four-week population close");
    assert_eq!(r.closing_households, 0);
    assert_eq!(r.closing.eligible().expect("living eligible count fits"), 0);
    let loss = crate::reconcile_resident_workforce(&[r], &[], &[(pool, live)])
        .expect("receipted force fits its opening residents");
    assert_eq!((loss[0].employed_removed, loss[0].reserve_removed), (1, 0));
    assert!(StaffingMemberState::try_new(
        binding
            .with_living_force(0)
            .expect("remaining force may reach zero"),
        0,
        0
    )
    .is_ok());
}

#[test]
fn incoming_residents_do_not_age_twice_and_collective_residences_gain_no_households() {
    let id = FinalDemandPrincipalId::from_bytes([5; 32]);
    let rates = HouseholdLifecycleRates {
        births_per_million_working_age_per_period: 0,
        deaths_per_million_per_period: [0; 4],
    };
    let mut b = HouseholdLifecycleBook::new(
        rates,
        vec![(
            id,
            ResidentAges {
                under_16: 208,
                ..ResidentAges::default()
            },
        )],
    )
    .expect("valid captured age exposure");
    let r = b.positions[0]
        .next(rates, 1, 0)
        .expect("valid four-week population close");
    assert_eq!(
        (
            r.reached_16,
            r.reached_18,
            r.closing.age_16_17,
            r.closing.age_18_64,
            r.closing_households
        ),
        (1, 0, 1, 0, 0)
    );
}

#[test]
fn deaths_remove_only_living_birth_cohorts_and_leave_no_phantom_birthday() {
    let id = FinalDemandPrincipalId::from_bytes([6; 32]);
    let rates = HouseholdLifecycleRates {
        births_per_million_working_age_per_period: 1_000_000,
        deaths_per_million_per_period: [0; 4],
    };
    let mut b = HouseholdLifecycleBook::new(
        rates,
        vec![(
            id,
            ResidentAges {
                age_18_64: 1,
                ..ResidentAges::default()
            },
        )],
    )
    .expect("valid captured age exposure");
    let p = &mut b.positions[0];
    p.next(rates, 1, 1)
        .expect("valid four-week population close");
    let mortality = HouseholdLifecycleRates {
        births_per_million_working_age_per_period: 0,
        deaths_per_million_per_period: [1_000_000, 0, 1_000_000, 0],
    };
    let loss = p
        .next(mortality, 2, 1)
        .expect("valid four-week population close");
    assert_eq!(loss.deaths.under_16, 1);
    assert_eq!(loss.deaths.age_18_64, 1);
    assert_eq!(loss.closing.persons().expect("resident count fits"), 0);
    assert_eq!(p.birthdays, []);
    for n in 3..=235 {
        let row = p
            .next(rates, n, 0)
            .expect("valid four-week population close");
        assert_eq!(row.births, 0);
        assert_eq!(row.reached_16, 0);
        assert_eq!(row.closing.persons().expect("resident count fits"), 0);
    }
}

#[test]
fn all_surviving_openers_cross_each_birthday_within_their_original_age_span() {
    let rate = HouseholdLifecycleRates {
        births_per_million_working_age_per_period: 0,
        deaths_per_million_per_period: [0; 4],
    };
    let principal = FinalDemandPrincipalId::from_bytes([7; 32]);
    for band in 0..3 {
        let mut ages = [0; 4];
        ages[band] = 1_000_000;
        let mut book =
            HouseholdLifecycleBook::new(rate, vec![(principal, ResidentAges::from_array(ages))])
                .expect("captured resident exposure");
        let mut crossings = vec![[0_u64; 3]; 846];
        for tick in 1..=845 {
            let row = book.positions[0]
                .next(rate, tick as u64, 1)
                .expect("valid four-week population close");
            row.validate().expect("age flows reconcile");
            crossings[tick] = [row.reached_16, row.reached_18, row.reached_65];
            assert_eq!(
                row.closing.persons().expect("resident count fits"),
                1_000_000
            );
            if tick >= [208, 26, 611][band] {
                assert_eq!(
                    row.closing.array()[band],
                    0,
                    "original band {band} at P{tick}"
                );
            }
            if band == 0 {
                assert_eq!(
                    row.reached_18,
                    tick.checked_sub(26).map_or(0, |p| crossings[p][0])
                );
            }
            if band <= 1 {
                assert_eq!(
                    row.reached_65,
                    tick.checked_sub(611).map_or(0, |p| crossings[p][1])
                );
            }
        }
        assert_eq!(book.positions[0].ages.age_65_plus, 1_000_000);
    }
}
/// A market policy of two goods whose household wants the second for comfort.
fn a_want_of_good_two(principal: FinalDemandPrincipalId) -> MarketClearingPolicy {
    use crate::{GoodId, HouseholdNeedBasis, HouseholdWant, UnitId, WantTier};
    MarketClearingPolicy {
        plans_from_spare_money: false,
        service_inputs_from_the_market: false,
        equipment_from_free_cash: false,
        equipment_from_any_maker: false,
        inputs_follow_labour: false,
        equipment_paid_at_delivery: false,
        equipment_without_opening_ceiling: false,
        equipment_from_realized_surplus: false,
        public_budgets_follow_receipts: false,
        equipment_advance_at_order: false,
        households_budget_each_need: false,
        equipment_fund_before_payout: false,
        restock_moves_to_other_makers: false,
        restock_soonest_maker_first: false,
        public_budgets_spend_idle_cash: false,
        restart_reads_every_supplier: false,
        restart_counts_orders_and_idle_machines: false,
        restart_prices_unoffered_input_free: false,
        owners_put_in_wages: false,
        equipment_on_order_at_opening: false,
        merchants_plan_room: false,
        merchants_plan_held_back: false,
        equipment_ordered_ahead: false,
        mechanize_on_reinvest: false,
        mechanization: Vec::new(),
        mechanization_industries: Vec::new(),
        services_follow_hours_worked: false,
        hiring_reads_refused_services: false,
        services_serve_workplaces_first: false,
        bills_between_businesses: false,
        limits_share_the_margin: false,
        restock_by_shares: false,
        employers_move_pay: false,
        makers_close_the_gap_in_parts: false,
        owners_restart_in_part: false,
        public_grants_cover_shortfalls: false,
        payouts_without_period_cap: false,
        equipment_fund_counts_savings: false,
        households_budget_each_want: false,
        households_limit_each_unit: false,
        hands_go_where_they_pay: false,
        equipment_soonest_maker_first: false,
        growth_out_of_surplus: None,
        public_debt: None,
        share_market: None,
        household_shares: Vec::new(),
        seller_reaches: Vec::new(),
        adjustments: Vec::new(),
        paying_order: (1..=2)
            .map(|n| (GoodId::from_bytes([n; 32]), UnitId::from_bytes([n; 32])))
            .collect(),
        household_wants: vec![HouseholdWant {
            principal_id: principal,
            tier: WantTier::Comfort,
            good_id: GoodId::from_bytes([2; 32]),
            unit_id: UnitId::from_bytes([2; 32]),
            basis: HouseholdNeedBasis::Persons,
            units_per_basis: 2,
            scale_bps: crate::WANT_SCALE_ONE_BPS,
        }],
    }
}

#[test]
fn a_purchase_row_for_a_want_alone_survives_the_rebase() {
    use crate::{
        CapacitySupply, CommodityDefinition, CommodityKind, GoodId, HouseholdCohort, HouseholdKind,
        HouseholdNeed, HouseholdNeedBasis, HouseholdPurchasePolicy, MaterialCatalog,
        MaterialCatalogDefinition, RecurringEconomy, SiteId, UnitId,
    };
    let principal = FinalDemandPrincipalId::from_bytes([1; 32]);
    let storable = |n: u8| CommodityDefinition {
        good_id: GoodId::from_bytes([n; 32]),
        unit_id: UnitId::from_bytes([n; 32]),
        kind: CommodityKind::Storable { grams_per_unit: 1 },
    };
    let catalog = MaterialCatalog::try_new(MaterialCatalogDefinition {
        company_portfolios: None,
        company_payouts: vec![],
        capacity_policy: CapacitySupply::FiniteSchedule,
        site_logistics_nodes: vec![],
        process_outputs: vec![],
        input_coefficients: vec![],
        trades: vec![],
        labor_coefficients: vec![],
        commodities: vec![storable(1), storable(2)],
        supplier_routes: vec![],
        route_stages: vec![],
        merchants: vec![],
        handling_coefficients: vec![],
        maintenance_binding: None,
        aid_mandates: vec![],
        household_time_policy: vec![],
        service_inputs: vec![],
        household_needs: vec![HouseholdNeed {
            principal_id: principal,
            good_id: GoodId::from_bytes([1; 32]),
            unit_id: UnitId::from_bytes([1; 32]),
            basis: HouseholdNeedBasis::Persons,
            units_per_basis: 2,
        }],
        market_clearing: Some(a_want_of_good_two(principal)),
    })
    .expect("a catalog with one need and one want");
    let row = |n: u8, target: u64, maximum: u64| HouseholdPurchasePolicy {
        principal_id: principal,
        retailer_site_id: SiteId::from_bytes([7; 32]),
        good_id: GoodId::from_bytes([n; 32]),
        unit_id: UnitId::from_bytes([n; 32]),
        target_closing_stock: target,
        maximum_purchase: maximum,
        enabled: true,
    };
    let mut recurring = RecurringEconomy {
        households: vec![HouseholdCohort {
            kind: HouseholdKind::Ordinary,
            principal_id: principal,
            households: 1,
            persons: 4,
        }],
        household_stocks: vec![],
        household_purchases: vec![row(1, 0, 0), row(2, 0, 5)],
        offers: vec![],
        replenishment: vec![],
        production: vec![],
        attendance: vec![],
        last_household_admission_period: 0,
        last_household_consumption_period: 0,
    };
    let rates = HouseholdLifecycleRates {
        births_per_million_working_age_per_period: 0,
        deaths_per_million_per_period: [0; 4],
    };
    let opening = ResidentAges {
        age_18_64: 4,
        ..ResidentAges::default()
    };
    let mut book = HouseholdLifecycleBook::new(rates, vec![(principal, opening)])
        .expect("captured resident exposure");
    book.purchase_buffer_periods = Some(3);
    super::close::rebase_purchases(&catalog, &mut recurring, &book, 3)
        .expect("a want-only row is left as written");
    let need = &recurring.household_purchases[0];
    assert_eq!((need.target_closing_stock, need.maximum_purchase), (8, 24));
    let want = &recurring.household_purchases[1];
    assert_eq!((want.target_closing_stock, want.maximum_purchase), (0, 5));
}

#[test]
fn rebase_gives_every_row_of_a_shared_need_the_same_cap() {
    use crate::{
        CapacitySupply, CommodityDefinition, CommodityKind, GoodId, HouseholdCohort, HouseholdKind,
        HouseholdNeed, HouseholdNeedBasis, HouseholdPurchasePolicy, MaterialCatalog,
        MaterialCatalogDefinition, RecurringEconomy, SiteId, UnitId,
    };
    let principal = FinalDemandPrincipalId::from_bytes([1; 32]);
    let (good, unit) = (GoodId::from_bytes([1; 32]), UnitId::from_bytes([1; 32]));
    let catalog = MaterialCatalog::try_new(MaterialCatalogDefinition {
        company_portfolios: None,
        company_payouts: vec![],
        capacity_policy: CapacitySupply::FiniteSchedule,
        site_logistics_nodes: vec![],
        process_outputs: vec![],
        input_coefficients: vec![],
        trades: vec![],
        labor_coefficients: vec![],
        commodities: vec![CommodityDefinition {
            good_id: good,
            unit_id: unit,
            kind: CommodityKind::Storable { grams_per_unit: 1 },
        }],
        supplier_routes: vec![],
        route_stages: vec![],
        merchants: vec![],
        handling_coefficients: vec![],
        maintenance_binding: None,
        aid_mandates: vec![],
        household_time_policy: vec![],
        service_inputs: vec![],
        household_needs: vec![HouseholdNeed {
            principal_id: principal,
            good_id: good,
            unit_id: unit,
            basis: HouseholdNeedBasis::Persons,
            units_per_basis: 2,
        }],
        market_clearing: None,
    })
    .expect("a catalog with one need");
    let row = |seller: u8, target: u64, maximum: u64| HouseholdPurchasePolicy {
        principal_id: principal,
        retailer_site_id: SiteId::from_bytes([seller; 32]),
        good_id: good,
        unit_id: unit,
        target_closing_stock: target,
        maximum_purchase: maximum,
        enabled: true,
    };
    let mut recurring = RecurringEconomy {
        households: vec![HouseholdCohort {
            kind: HouseholdKind::Ordinary,
            principal_id: principal,
            households: 1,
            persons: 4,
        }],
        household_stocks: vec![],
        household_purchases: vec![row(7, 0, 0), row(8, 1, 3)],
        offers: vec![],
        replenishment: vec![],
        production: vec![],
        attendance: vec![],
        last_household_admission_period: 0,
        last_household_consumption_period: 0,
    };
    let rates = HouseholdLifecycleRates {
        births_per_million_working_age_per_period: 0,
        deaths_per_million_per_period: [0; 4],
    };
    let opening = ResidentAges {
        age_18_64: 4,
        ..ResidentAges::default()
    };
    let mut book = HouseholdLifecycleBook::new(rates, vec![(principal, opening)])
        .expect("captured resident exposure");
    book.purchase_buffer_periods = Some(3);
    super::close::rebase_purchases(&catalog, &mut recurring, &book, 3).expect("rows rebase");
    let caps: Vec<(u64, u64)> = recurring
        .household_purchases
        .iter()
        .map(|row| (row.target_closing_stock, row.maximum_purchase))
        .collect();
    assert_eq!(caps, vec![(8, 24), (8, 24)]);
}

const HOME: FinalDemandPrincipalId = FinalDemandPrincipalId::from_bytes([7; 32]);

fn jailed(taken: u64, looking: u64, home: u64) -> JailedHousehold {
    JailedHousehold {
        principal_id: HOME,
        taken,
        looking,
        idle: 0,
        home,
    }
}

/// People taken to jail leave their account, and those who come home are its people again; the account still holds as
/// the years pass and each group turns 65.
#[test]
fn people_go_to_jail_and_come_home_as_the_years_pass() {
    let rates = HouseholdLifecycleRates {
        births_per_million_working_age_per_period: 1_000,
        deaths_per_million_per_period: [10, 20, 300, 4_000],
    };
    let ages = ResidentAges {
        under_16: 900,
        age_16_17: 100,
        age_18_64: 3_000,
        age_65_plus: 800,
    };
    let mut book = HouseholdLifecycleBook::new(rates, vec![(HOME, ages)]).expect("an account");
    let position = &mut book.positions[0];
    for period in 1..=800 {
        let mut row = position.next(rates, period, 1_000).expect("a close");
        let before = row.closing;
        // More are taken than come home at first, then more come home.
        let (taken, home) = if period % 200 < 100 { (6, 2) } else { (2, 6) };
        let moved = super::close::move_jailed(position, &mut row, &jailed(taken, 1, home))
            .unwrap_or_else(|error| panic!("period {period}: {error:?}"));
        assert_eq!((moved.taken, moved.home), (taken, home));
        assert_eq!(row.closing.age_18_64 + taken, before.age_18_64 + home);
        assert_eq!(row.before_jail().expect("people before jail"), before);
        assert_eq!(row.closing_households, 1_000, "their homes stay");
    }
}

/// Of ten taken, the three who looked for work leave the people looking and seven leave their jobs; the four who come
/// home look for work.
#[test]
fn jail_takes_people_out_of_their_jobs_and_brings_them_home_without() {
    use crate::{StaffingMemberBinding, StaffingMemberId, StaffingMemberState, StaffingPoolId};
    let binding = |id| {
        StaffingMemberBinding::from_living_force(
            StaffingMemberId::from_bytes([id; 32]),
            HOME,
            "county:26163".parse().expect("a county"),
            60,
        )
    };
    let pool = StaffingPoolId::from_bytes([4; 32]);
    let members = [
        (
            pool,
            StaffingMemberState::try_new(binding(1), 50, 10).expect("a member"),
        ),
        (
            pool,
            StaffingMemberState::try_new(binding(2), 40, 20).expect("a member"),
        ),
    ];
    let rates = HouseholdLifecycleRates {
        births_per_million_working_age_per_period: 0,
        deaths_per_million_per_period: [0; 4],
    };
    let ages = ResidentAges {
        age_18_64: 120,
        ..ResidentAges::default()
    };
    let close = |moved| {
        let mut book = HouseholdLifecycleBook::new(rates, vec![(HOME, ages)]).expect("an account");
        let mut row = book.positions[0].next(rates, 1, 50).expect("a close");
        let jail = super::close::move_jailed(&mut book.positions[0], &mut row, &moved)
            .expect("they are moved");
        let rows = crate::reconcile_resident_workforce(&[row], &[jail], &members)
            .expect("the workforce follows");
        rows.iter().fold((0, 0), |sum, row| {
            row.validate().expect("a sound row");
            let count = |people| i64::try_from(people).expect("a few people");
            (
                sum.0 + row.employed_removed,
                sum.1 + count(row.reserve_removed) - count(row.reserve_returned),
            )
        })
    };
    assert_eq!(close(jailed(10, 3, 4)), (7, 3 - 4));
    // Where fewer look for work than were taken without work, the others are taken from their jobs.
    assert_eq!(close(jailed(60, 40, 0)), (30, 30));
    // Those who were held already had no place in the workforce to leave.
    let held = super::JailedHousehold {
        idle: 8,
        ..jailed(10, 1, 0)
    };
    assert_eq!(close(held), (1, 1));
}

/// A home of the same place where few have work, and many children grow up.
const WITHOUT_WAGES: FinalDemandPrincipalId = FinalDemandPrincipalId::from_bytes([8; 32]);

fn wayne() -> EconomicLocation {
    "county:26163".parse().expect("a county")
}

/// 1,000 people aged 18 to 64 and 26 aged 16 or 17 with 900 at work or looking for work, and in the same place 1,000
/// aged 18 to 64 and 520 aged 16 or 17 with 100, as the first close leaves them.
fn grown(follows: bool, deaths: [u32; 4]) -> [HouseholdLifecycleReceipt; 2] {
    let rates = HouseholdLifecycleRates {
        births_per_million_working_age_per_period: 0,
        deaths_per_million_per_period: deaths,
    };
    let ages = |age_16_17| ResidentAges {
        under_16: 300,
        age_16_17,
        age_18_64: 1_000,
        age_65_plus: 0,
    };
    let people = vec![(HOME, ages(26)), (WITHOUT_WAGES, ages(520))];
    let mut book = HouseholdLifecycleBook::new(rates, people).expect("two accounts");
    if follows {
        let workforce = [(HOME, wayne(), 900), (WITHOUT_WAGES, wayne(), 100)];
        book = book.with_workforce(workforce).expect("their workforce");
    }
    let mut rows = [0, 1].map(|at| book.positions[at].next(rates, 1, 400).expect("a close"));
    book.workforce.follow(&mut rows).expect("a count of people");
    for row in &rows {
        if let Some(account) = book.workforce.account(row.principal_id) {
            assert!(account.follows(row));
        }
    }
    rows
}

fn pair(
    id: u8,
    home: FinalDemandPrincipalId,
    employed: u64,
    reserve: u64,
) -> (crate::StaffingPoolId, crate::StaffingMemberState) {
    let binding = crate::StaffingMemberBinding::from_living_force(
        crate::StaffingMemberId::from_bytes([id; 32]),
        home,
        wayne(),
        employed + reserve,
    );
    (
        crate::StaffingPoolId::from_bytes([id; 32]),
        crate::StaffingMemberState::try_new(binding, employed, reserve).expect("a member"),
    )
}

/// Each member's people who left work, who left the search for it and who joined it.
fn changes(
    rows: &[crate::HouseholdLifecycleReceipt],
    members: &[(crate::StaffingPoolId, crate::StaffingMemberState)],
) -> Vec<(u64, u64, u64)> {
    crate::reconcile_resident_workforce(rows, &[], members)
        .expect("the workforce follows")
        .iter()
        .map(|row| {
            row.validate().expect("a sound row");
            (
                row.employed_removed,
                row.reserve_removed,
                row.reserve_returned,
            )
        })
        .collect()
}

/// ADR476: half of the place's adults work or look for work. So half of all who turn 18 there do, whichever home they
/// grew up in, and nobody starts hired.
#[test]
fn people_who_come_of_age_look_for_work_as_often_as_anyone_in_their_place() {
    let rows = grown(true, [0; 4]);
    let reached = rows.each_ref().map(|row| row.reached_18);
    assert_eq!(reached, [1, 20]);
    let left = rows.each_ref().map(|row| row.workforce_left);
    // Two in a thousand turn 65 in each home, nine in ten of them with work in one and one in ten in the other.
    assert_eq!(
        (rows.each_ref().map(|row| row.reached_65), left),
        ([2, 2], [2, 0])
    );
    let adults: u64 = rows.iter().map(|row| row.closing.age_18_64).sum();
    let joined = rows.each_ref().map(|row| row.workforce_joined);
    assert_eq!(1_000 - 2 + joined[0] + joined[1], adults.div_ceil(2));
    assert_eq!(joined, [1, 10]);

    let members = [pair(1, HOME, 900, 0), pair(2, WITHOUT_WAGES, 20, 80)];
    assert_eq!(changes(&rows, &members), [(2, 0, 1), (0, 0, 10)]);
}

/// Everyone who dies counts, and they leave work and the search for it in proportion.
#[test]
fn the_dead_leave_work_and_the_search_for_it() {
    let rows = grown(true, [0, 0, 500_000, 0]);
    let died = rows[0].deaths.age_18_64 + rows[0].reached_65;
    assert!(died >= 500);
    assert_eq!(rows[0].workforce_left, (900 * died + 500) / 1_000);
    let members = [pair(1, HOME, 600, 300)];
    let [(at_work, looking, 0)] = changes(&rows[..1], &members)[..] else {
        panic!("one member loses people");
    };
    let joined = rows[0].workforce_joined;
    assert_eq!(at_work + looking + joined, rows[0].workforce_left);
    assert!(
        at_work.abs_diff(2 * (looking + joined)) <= 2,
        "two in three had work"
    );
}

/// Whoever goes to jail or comes home is moved one by one, and the share doesn't count them a second time.
#[test]
fn the_share_leaves_those_in_jail_out() {
    let [_, mut row] = grown(true, [0; 4]);
    let joined = row.workforce_joined;
    row.closing.age_18_64 -= 10;
    row.from_jail = -10;
    let jail = crate::JailReceipt {
        period: 1,
        principal_id: WITHOUT_WAGES,
        taken: 10,
        looking: 0,
        idle: 0,
        home: 0,
    };
    let members = [pair(1, WITHOUT_WAGES, 50, 50)];
    let rows = crate::reconcile_resident_workforce(&[row], &[jail], &members)
        .expect("the workforce follows");
    assert_eq!(
        (rows[0].employed_removed, rows[0].reserve_returned),
        (10, joined)
    );
}

/// Close by close the place keeps the opening's share of its adults to the person, however its homes change.
#[test]
fn the_share_of_a_place_never_drifts() {
    let rates = HouseholdLifecycleRates {
        births_per_million_working_age_per_period: 1_000,
        deaths_per_million_per_period: [100, 200, 2_000, 9_000],
    };
    let ages = |under_16, age_18_64| ResidentAges {
        under_16,
        age_16_17: under_16 / 8,
        age_18_64,
        age_65_plus: 90,
    };
    let people = vec![(HOME, ages(80, 700)), (WITHOUT_WAGES, ages(900, 400))];
    let workforce = [(HOME, wayne(), 640), (WITHOUT_WAGES, wayne(), 60)];
    let mut book = HouseholdLifecycleBook::new(rates, people)
        .and_then(|book| book.with_workforce(workforce))
        .expect("two accounts");
    for period in 1..=120 {
        let mut rows = [0, 1].map(|at| {
            book.positions[at]
                .next(rates, period, 400)
                .expect("a close")
        });
        book.workforce.follow(&mut rows).expect("a count of people");
        let adults: u64 = book.positions.iter().map(|home| home.ages.age_18_64).sum();
        let people: u64 = book
            .workforce
            .accounts
            .values()
            .map(|home| home.people)
            .sum();
        assert_eq!(people, (700 * adults + 550) / 1_100, "period {period}");
        for home in book.workforce.accounts.values() {
            assert!(home.people <= home.adults + 300, "{home:?}");
        }
    }
}

#[test]
fn an_account_the_book_does_not_name_only_loses_people() {
    let rows = grown(false, [0; 4]);
    assert!(rows
        .iter()
        .all(|row| (row.workforce_left, row.workforce_joined) == (0, 0)));
    assert_eq!(changes(&rows, &[pair(1, HOME, 500, 200)]), []);
}

#[test]
fn a_workforce_of_strangers_or_of_too_many_is_refused() {
    let book = || {
        let rates = HouseholdLifecycleRates {
            births_per_million_working_age_per_period: 0,
            deaths_per_million_per_period: [0; 4],
        };
        let ages = ResidentAges {
            under_16: 5,
            age_18_64: 10,
            ..ResidentAges::default()
        };
        HouseholdLifecycleBook::new(rates, vec![(HOME, ages)]).expect("an account")
    };
    let with = |rows: &[(FinalDemandPrincipalId, u64)]| {
        let rows = rows.iter().map(|(id, people)| (*id, wayne(), *people));
        book().with_workforce(rows.collect::<Vec<_>>())
    };
    let home = |location| crate::FinalDemandPrincipal { id: HOME, location };
    let sound = with(&[(HOME, 10)]).expect("ten of ten");
    assert_eq!(sound.validate_workforce(&[home(wayne())]), Ok(()));
    let elsewhere = "county:26099".parse().expect("a county");
    assert!(sound.validate_workforce(&[home(elsewhere)]).is_err());
    assert!(with(&[(HOME, 11)]).is_err());
    assert!(with(&[(HOME, 5), (HOME, 5)]).is_err());
    assert!(with(&[(FinalDemandPrincipalId::from_bytes([250; 32]), 1)]).is_err());
}
