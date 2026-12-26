use super::model::{HouseholdLifecyclePosition, Result};
use crate::{
    FinalDemandPrincipalId, HouseholdLifecycleBook, HouseholdLifecycleRates,
    HouseholdLifecycleReceipt, MarketClearingPolicy, ResidentAges,
};

impl HouseholdLifecyclePosition {
    /// The close of an account that lost nobody to hunger.
    fn next(
        &mut self,
        rates: HouseholdLifecycleRates,
        period: u64,
        households: u64,
    ) -> Result<HouseholdLifecycleReceipt> {
        self.advance(rates, period, households, 0)
            .map(|(row, _)| row)
    }
}

#[test]
fn the_hungry_dead_are_shared_over_the_living_and_counted_in_the_deaths() {
    let id = FinalDemandPrincipalId::from_bytes([1; 32]);
    let rates = HouseholdLifecycleRates {
        births_per_million_working_age_per_period: 0,
        deaths_per_million_per_period: [0, 0, 0, 500_000],
    };
    let opening = ResidentAges {
        under_16: 200,
        age_16_17: 0,
        age_18_64: 600,
        age_65_plus: 400,
    };
    let book = HouseholdLifecycleBook::new(rates, vec![(id, opening)])
        .expect("captured resident exposure");
    let mut hungry = book.positions[0].clone();
    let (row, hunger) = hungry
        .advance(rates, 1, 500, 100)
        .expect("valid four-week population close");
    // Half of the 400 oldest die as the rates say. The 100 are then shared over 200, 600 and 200.
    assert_eq!(
        hunger,
        ResidentAges {
            under_16: 20,
            age_16_17: 0,
            age_18_64: 60,
            age_65_plus: 20,
        }
    );
    assert_eq!(row.deaths.age_65_plus, 220);
    assert_eq!(row.deaths.persons(), Ok(300));
    assert_eq!(row.closing.persons(), Ok(900));
    row.validate().expect("the flows conserve persons");
    hungry.validate(2).expect("the next opening is lawful");

    // More dead than living takes the living and no more.
    let mut emptied = book.positions[0].clone();
    let (row, hunger) = emptied
        .advance(rates, 1, 500, u64::MAX)
        .expect("valid four-week population close");
    assert_eq!(hunger.persons(), Ok(1_000));
    assert_eq!(row.closing.persons(), Ok(0));
    assert_eq!(row.closing_households, 0);
    emptied.validate(2).expect("the next opening is lawful");

    // Nobody named is the close as it always was.
    let mut fed = book.positions[0].clone();
    let (row, hunger) = fed
        .advance(rates, 1, 500, 0)
        .expect("valid four-week population close");
    assert_eq!(hunger, ResidentAges::default());
    assert_eq!(
        row,
        book.positions[0]
            .clone()
            .next(rates, 1, 500)
            .expect("the same close")
    );
}
/// Kalawao, Hawaii: its largest account opens with 16 people of working age and 5 older ones, 13 of them starve
/// in the 48th period and 8 in the 49th, and a child is born in the 49th. So 22 die there and never more,
/// whatever the rule asks for.
#[test]
fn hunger_never_buries_more_than_the_people_who_are_there() {
    let id = FinalDemandPrincipalId::from_bytes([1; 32]);
    let rates = HouseholdLifecycleRates {
        births_per_million_working_age_per_period: 1_350,
        deaths_per_million_per_period: [15, 20, 340, 3_250],
    };
    let opening = ResidentAges {
        under_16: 0,
        age_16_17: 0,
        age_18_64: 16,
        age_65_plus: 5,
    };
    let book = HouseholdLifecycleBook::new(rates, vec![(id, opening)])
        .expect("captured resident exposure");
    let mut account = book.positions[0].clone();
    let persons = |ages: ResidentAges| ages.persons().expect("a count of people");
    let (mut households, mut born, mut dead) = (1, 0, 0);
    for period in 1..=52 {
        let starved = match period {
            0..48 => 0,
            48 => 13,
            49 => 8,
            _ => 1_000,
        };
        let (row, hunger) = account
            .advance(rates, period, households, starved)
            .expect("valid four-week population close");
        assert!(persons(hunger) <= persons(row.deaths));
        assert!(
            persons(row.deaths) <= persons(row.opening),
            "more died in period {period} than were there"
        );
        households = row.closing_households;
        born += row.births;
        dead += persons(row.deaths);
        let expected = match period {
            0..48 => (0, 0, 21),
            48 => (0, 13, 8),
            49 => (1, 21, 1),
            _ => (1, 22, 0),
        };
        assert_eq!((born, dead, persons(account.ages)), expected);
    }
}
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
        crate::reconcile_resident_workforce(&[r], &[(pool, live.clone())])
            .expect("receipted force fits its opening residents"),
        []
    );
    let r = book.positions[0]
        .next(book.rates, 2, 1)
        .expect("valid four-week population close");
    assert_eq!(r.closing_households, 0);
    assert_eq!(r.closing.eligible().expect("living eligible count fits"), 0);
    let loss = crate::reconcile_resident_workforce(&[r], &[(pool, live)])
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
        public_debt: None,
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
