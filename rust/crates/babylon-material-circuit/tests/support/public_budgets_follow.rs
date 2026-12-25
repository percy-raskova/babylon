//! Public budgets follow receipts (PER-380) in a small world: one workplace that pays its retained earnings to
//! the public account that owns it, and that account's two standing rows.
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, CommodityDefinition, CommodityKind, DistributionPolicy, EquityCarryingValue, GoodId,
    HistoricalCostBook, MarketClearingPolicy, MaterialCatalog, MaterialCircuitState,
    MaterialCircuitTransition, OwnershipClaim, PublicAllocation, PublicBudget, PublicSpendingRule,
    PublicTransferTreatment, UnitId,
};

/// What the world is opened with.
struct World {
    /// Whether the market policy sets `public_budgets_follow_receipts`.
    follows: bool,
    /// Whether it sets `public_budgets_spend_idle_cash`.
    spends: bool,
    /// The workplace's cash, which is its retained earnings.
    earnings: i128,
    /// The most the workplace pays its owner in a period.
    payout_cap: i128,
    /// The public account's cash and the floor it keeps.
    cash: i128,
    floor: i128,
}

/// A world whose first row is an operating grant to the workplace instead of the agency's appropriation, with
/// the workplace's payout floor, and whether grants cover a shortfall (ADR381).
struct Granted {
    world: World,
    site_floor: i128,
    covers: bool,
}

/// The market's policy: one good is cleared by price, and the budgets follow what `given` says.
fn policy(given: &World, key: (GoodId, UnitId)) -> MarketClearingPolicy {
    MarketClearingPolicy {
        paying_order: vec![key],
        household_wants: Vec::new(),
        plans_from_spare_money: false,
        service_inputs_from_the_market: false,
        equipment_from_free_cash: false,
        equipment_from_any_maker: false,
        inputs_follow_labour: false,
        equipment_paid_at_delivery: false,
        equipment_without_opening_ceiling: false,
        equipment_from_realized_surplus: false,
        public_budgets_follow_receipts: given.follows,
        equipment_advance_at_order: false,
        households_budget_each_need: false,
        equipment_fund_before_payout: false,
        restock_moves_to_other_makers: false,
        restock_soonest_maker_first: false,
        public_budgets_spend_idle_cash: given.spends,
        restart_reads_every_supplier: false,
        restart_counts_orders_and_idle_machines: false,
        company_restart_return_bps: None,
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
        household_shares: Vec::new(),
        seller_reaches: Vec::new(),
        adjustments: Vec::new(),
    }
}

/// The public account owns the workplace whole; its rows ask 30 for an agency and then 10 for a household, and
/// its opening cap is their sum.
fn world(given: &World) -> (MaterialCatalog, MaterialCircuitState) {
    let (base, mut state) = super::opening([given.earnings, 0, 0, 0, given.cash]);
    let good = GoodId::from_bytes([5; 32]);
    let unit = UnitId::from_bytes([6; 32]);
    let catalog = super::resealed(base, |d| {
        d.commodities = vec![CommodityDefinition {
            good_id: good,
            unit_id: unit,
            kind: CommodityKind::Storable { grams_per_unit: 1 },
        }];
        d.market_clearing = Some(policy(given, (good, unit)));
    });
    let public = AccountId::Public(super::treasury());
    let e = super::economy_mut(&mut state);
    let mut costs = e.costs.snapshot();
    for c in &mut costs.accounts {
        if c.account == AccountId::Site(super::site()) {
            c.opening_capital = super::money(0);
            c.retained_earnings = super::money(given.earnings);
        }
    }
    costs.equity = vec![EquityCarryingValue {
        owner: public,
        issuer_site_id: super::site(),
        amount: super::money(0),
    }];
    e.costs = HistoricalCostBook::from_snapshot(costs).expect("the public owner's opening basis");
    let f = &mut e.financial;
    f.ownership = vec![OwnershipClaim {
        issuer_site_id: super::site(),
        beneficiary: public,
        shares: 1,
    }];
    f.distributions = vec![DistributionPolicy {
        issuer_site_id: super::site(),
        earnings_fraction_bps: 10_000,
        period_cap: super::money(given.payout_cap),
        cash_floor: super::money(0),
    }];
    f.public_budgets = vec![PublicBudget {
        public_account: super::treasury(),
        period_cap: super::money(40),
        cash_floor: super::money(given.floor),
        rule: PublicSpendingRule::CappedInOrder,
    }];
    f.public_allocations = vec![
        PublicAllocation {
            public_account: super::treasury(),
            recipient: super::owner(2),
            treatment: PublicTransferTreatment::AgencyAppropriation,
            priority: 0,
            amount_per_period: super::money(30),
        },
        PublicAllocation {
            public_account: super::treasury(),
            recipient: AccountId::Household(super::household()),
            treatment: PublicTransferTreatment::HouseholdIncomeSupport,
            priority: 1,
            amount_per_period: super::money(10),
        },
    ];
    (catalog, state)
}

fn granted(given: &Granted) -> (MaterialCatalog, MaterialCircuitState) {
    let (catalog, mut state) = world(&given.world);
    let catalog = super::resealed(catalog, |d| {
        if let Some(policy) = d.market_clearing.as_mut() {
            policy.public_grants_cover_shortfalls = given.covers;
        }
    });
    let f = &mut super::economy_mut(&mut state).financial;
    f.distributions[0].cash_floor = super::money(given.site_floor);
    f.public_allocations[0].recipient = AccountId::Site(super::site());
    f.public_allocations[0].treatment = PublicTransferTreatment::ProviderOperatingGrant;
    f.public_allocations
        .sort_by_key(|r| (r.public_account, r.priority, r.recipient, r.treatment));
    (catalog, state)
}

fn advance(catalog: &MaterialCatalog, state: &MaterialCircuitState) -> MaterialCircuitTransition {
    babylon_material_circuit::advance_material_circuit(catalog, state).expect("the period closes")
}

/// The rows' receipts of a period as (requested, paid, unfunded).
fn rows(t: &MaterialCircuitTransition) -> Vec<(i128, i128, i128)> {
    t.public_budgets
        .iter()
        .map(|r| {
            r.validate().expect("a receipt the tick can write");
            (
                r.requested.micro_units(),
                r.paid.micro_units(),
                r.unfunded.micro_units(),
            )
        })
        .collect()
}

fn public_cash(state: &MaterialCircuitState) -> Currency {
    super::economy(state)
        .book
        .cash(AccountId::Public(super::treasury()))
        .expect("the public account")
}

fn cap(state: &MaterialCircuitState) -> Currency {
    super::economy(state).financial.public_budgets[0].period_cap
}

fn total(state: &MaterialCircuitState) -> Currency {
    super::economy(state)
        .book
        .total_cash_and_reserves()
        .expect("the book totals")
}

#[test]
fn a_budget_follows_what_the_account_received_and_its_balance_floats() {
    let (catalog, state) = world(&World {
        follows: true,
        spends: false,
        earnings: 30,
        payout_cap: 12,
        cash: 100,
        floor: 0,
    });
    // The first period has no period before it: the opening's cap, as without the flag.
    let first = advance(&catalog, &state);
    assert_eq!(rows(&first), [(30, 30, 0), (10, 10, 0)]);
    assert_eq!(
        cap(&first.state),
        super::money(12),
        "the close writes the receipts"
    );
    assert_eq!(public_cash(&first.state), super::money(72));
    // Twelve were received: the rows are offered nine and three, and the cash above them is kept.
    let second = advance(&catalog, &first.state);
    assert_eq!(rows(&second), [(30, 9, 21), (10, 3, 7)]);
    assert_eq!(cap(&second.state), super::money(12));
    assert_eq!(
        public_cash(&second.state),
        super::money(72),
        "the balance is not spent"
    );
    let third = advance(&catalog, &second.state);
    assert_eq!(rows(&third), [(30, 9, 21), (10, 3, 7)]);
    assert_eq!(
        cap(&third.state),
        super::money(6),
        "the workplace had six left to pay"
    );
    // Six: the floors are four and one, and the micro-unit left goes to the first row.
    let fourth = advance(&catalog, &third.state);
    assert_eq!(rows(&fourth), [(30, 5, 25), (10, 1, 9)]);
    assert_eq!(cap(&fourth.state), super::money(0));
    // Nothing was received: nothing is spent, whatever the account holds.
    let fifth = advance(&catalog, &fourth.state);
    assert_eq!(rows(&fifth), [(30, 0, 30), (10, 0, 10)]);
    assert_eq!(public_cash(&fifth.state), super::money(60));
    for t in [&first, &second, &third, &fourth, &fifth] {
        assert_eq!(total(&t.state), total(&state), "money is exact");
    }
}

#[test]
fn without_the_flag_the_account_spends_its_opening_cap_every_period() {
    let (catalog, state) = world(&World {
        follows: false,
        spends: false,
        earnings: 30,
        payout_cap: 12,
        cash: 100,
        floor: 0,
    });
    let first = advance(&catalog, &state);
    let second = advance(&catalog, &first.state);
    for t in [&first, &second] {
        assert_eq!(rows(t), [(30, 30, 0), (10, 10, 0)]);
        assert_eq!(cap(&t.state), super::money(40), "the cap is the opening's");
    }
    assert_eq!(public_cash(&second.state), super::money(44));
}

#[test]
fn a_budget_above_the_rows_offers_them_more_in_their_proportions() {
    let (catalog, state) = world(&World {
        follows: true,
        spends: false,
        earnings: 80,
        payout_cap: 80,
        cash: 0,
        floor: 0,
    });
    let first = advance(&catalog, &state);
    assert_eq!(
        rows(&first),
        [(30, 0, 30), (10, 0, 10)],
        "no cash at the open"
    );
    assert_eq!(cap(&first.state), super::money(80));
    let second = advance(&catalog, &first.state);
    assert_eq!(rows(&second), [(60, 60, 0), (20, 20, 0)]);
    assert_eq!(public_cash(&second.state), super::money(0));
    assert_eq!(total(&second.state), total(&state), "money is exact");
}

#[test]
fn the_account_s_cash_above_its_floor_bounds_what_the_budget_offers() {
    let (catalog, state) = world(&World {
        follows: true,
        spends: false,
        earnings: 80,
        payout_cap: 80,
        cash: 0,
        floor: 50,
    });
    let first = advance(&catalog, &state);
    let second = advance(&catalog, &first.state);
    assert_eq!(
        rows(&second),
        [(60, 30, 30), (20, 0, 20)],
        "thirty above the floor, the rows in their order"
    );
    assert_eq!(public_cash(&second.state), super::money(50));
}

#[test]
fn the_budget_the_close_wrote_survives_the_state_s_bytes() {
    let (catalog, state) = world(&World {
        follows: true,
        spends: false,
        earnings: 30,
        payout_cap: 12,
        cash: 100,
        floor: 0,
    });
    let first = advance(&catalog, &state);
    let restored = babylon_material_circuit::decode_material_circuit_state(
        &catalog,
        &babylon_material_circuit::encode_material_circuit_state(&catalog, &first.state)
            .expect("the state encodes"),
    )
    .expect("the bytes decode");
    assert_eq!(cap(&restored), super::money(12));
    assert_eq!(
        advance(&catalog, &first.state),
        advance(&catalog, &restored)
    );
}

#[test]
fn an_account_spends_its_idle_cash_down_beside_what_it_received() {
    let (catalog, state) = world(&World {
        follows: false,
        spends: true,
        earnings: 30,
        payout_cap: 12,
        cash: 1_000,
        floor: 0,
    });
    // The first period spends the opening's cap, as without the flag.
    let first = advance(&catalog, &state);
    assert_eq!(rows(&first), [(30, 30, 0), (10, 10, 0)]);
    assert_eq!(public_cash(&first.state), super::money(972));
    // 972 held, 40 a period of the rows: a thirteenth of 932 is 71, beside the twelve received.
    assert_eq!(cap(&first.state), super::money(83));
    let second = advance(&catalog, &first.state);
    assert_eq!(rows(&second), [(63, 63, 0), (20, 20, 0)]);
    assert_eq!(public_cash(&second.state), super::money(901));
    assert_eq!(cap(&second.state), super::money(12 + 861 / 13));
    let third = advance(&catalog, &second.state);
    assert_eq!(rows(&third), [(59, 59, 0), (19, 19, 0)]);
    for t in [&first, &second, &third] {
        assert_eq!(total(&t.state), total(&state), "money is exact");
    }
}

#[test]
fn an_account_with_no_idle_cash_pays_its_rows_as_without_the_flag() {
    let given = |spends| World {
        follows: false,
        spends,
        earnings: 30,
        payout_cap: 12,
        cash: 100,
        floor: 0,
    };
    let (asking, state) = world(&given(true));
    let (plain, _) = world(&given(false));
    let (mut on, mut off) = (state.clone(), state);
    for _ in 0..3 {
        let (next_on, next_off) = (advance(&asking, &on), advance(&plain, &off));
        // 100 held is never forty above one period of the rows by more than a thirteenth can lift over the rows.
        assert_eq!(rows(&next_on), [(30, 30, 0), (10, 10, 0)]);
        assert_eq!(rows(&next_on), rows(&next_off));
        assert_eq!(public_cash(&next_on.state), public_cash(&next_off.state));
        (on, off) = (next_on.state, next_off.state);
    }
}

#[test]
fn the_floor_of_the_account_is_not_idle() {
    let (catalog, state) = world(&World {
        follows: false,
        spends: true,
        earnings: 30,
        payout_cap: 12,
        cash: 1_000,
        floor: 900,
    });
    let first = advance(&catalog, &state);
    // 972 held, 900 kept, 40 a period of the rows: 32 idle, two of it beside the twelve; the rows' forty stand.
    assert_eq!(cap(&first.state), super::money(40));
    let second = advance(&catalog, &first.state);
    assert_eq!(rows(&second), [(30, 30, 0), (10, 10, 0)]);
}

#[test]
fn beside_budgets_that_follow_receipts_the_idle_share_is_added_to_them() {
    let (catalog, state) = world(&World {
        follows: true,
        spends: true,
        earnings: 30,
        payout_cap: 12,
        cash: 100,
        floor: 0,
    });
    let first = advance(&catalog, &state);
    // 72 held, 40 a period of the rows: two of the idle 32 beside the twelve received.
    assert_eq!(cap(&first.state), super::money(14));
    let second = advance(&catalog, &first.state);
    assert_eq!(rows(&second), [(30, 11, 19), (10, 3, 7)]);
    assert_eq!(total(&second.state), total(&state), "money is exact");
}

#[test]
fn a_grant_to_a_workplace_above_its_floor_asks_nothing_and_household_support_takes_the_budget() {
    let (catalog, state) = granted(&Granted {
        world: World {
            follows: false,
            spends: true,
            earnings: 30,
            payout_cap: 12,
            cash: 1_000,
            floor: 0,
        },
        site_floor: 0,
        covers: true,
    });
    // The first period spends the opening's cap, as without the flag.
    let first = advance(&catalog, &state);
    assert_eq!(rows(&first), [(30, 30, 0), (10, 10, 0)]);
    let budget = cap(&first.state).micro_units();
    assert!(
        budget > 40,
        "the account spends its idle cash beside its receipts"
    );
    // The workplace holds its cash above its floor of nothing: its grant asks nothing and writes no receipt, and
    // household support is offered the whole budget.
    let second = advance(&catalog, &first.state);
    assert_eq!(rows(&second), [(budget, budget, 0)]);
    for t in [&first, &second] {
        assert_eq!(total(&t.state), total(&state), "money is exact");
    }
}

#[test]
fn a_grant_to_a_workplace_short_of_its_floor_is_offered_up_to_what_it_lacks() {
    let given = |covers| Granted {
        world: World {
            follows: false,
            spends: true,
            earnings: 30,
            payout_cap: 12,
            cash: 1_000,
            floor: 0,
        },
        site_floor: 1_000,
        covers,
    };
    let (asking, state) = granted(&given(true));
    let (plain, _) = granted(&given(false));
    let first = advance(&asking, &state);
    assert_eq!(rows(&first), rows(&advance(&plain, &state)));
    // The workplace lacks far more of its floor than its share of the budget: its offer stands, as without the
    // flag, and household support is offered its own share.
    let second = advance(&asking, &first.state);
    assert_eq!(rows(&second), rows(&advance(&plain, &first.state)));
    assert_eq!(total(&second.state), total(&state), "money is exact");
}

#[test]
fn a_grant_is_cut_to_what_the_workplace_lacks_and_the_rest_goes_to_household_support() {
    let (catalog, state) = granted(&Granted {
        world: World {
            follows: false,
            spends: true,
            earnings: 30,
            payout_cap: 12,
            cash: 1_000,
            floor: 0,
        },
        site_floor: 0,
        covers: true,
    });
    let first = advance(&catalog, &state);
    let budget = cap(&first.state).micro_units();
    let site_cash = super::economy(&first.state)
        .book
        .cash(AccountId::Site(super::site()))
        .expect("the workplace")
        .micro_units();
    // Lift the workplace's floor five above its cash: its grant is offered five, the support row the rest.
    let mut short = first.state.clone();
    super::economy_mut(&mut short).financial.distributions[0].cash_floor =
        super::money(site_cash + 5);
    let second = advance(&catalog, &short);
    assert_eq!(rows(&second), [(5, 5, 0), (budget - 5, budget - 5, 0)]);
    assert_eq!(total(&second.state), total(&state), "money is exact");
}
