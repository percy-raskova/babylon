//! Public debt (ADR362) in a small world: one workplace that lends to the public account that owns it, and that
//! account's four standing rows: City PD's visit, City PD's force, a grant and relief.
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    self as engine, AccountClaim, AccountClaimKind, AccountId, AdjustmentReceipt,
    CommodityDefinition, CommodityKind, DebtBook, DebtClaim, DebtOrder, DistributionPolicy,
    EquityCarryingValue, GoodId, HistoricalCostBook, MarketClearingPolicy, MaterialCatalog,
    MaterialCircuitError, MaterialCircuitState, MaterialCircuitTransition, OwnershipClaim,
    PeriodCloseInputs, PublicAllocation, PublicBudget, PublicDebtBorrower, PublicDebtEvent,
    PublicDebtTerms, PublicProgram, PublicProgramKey, PublicProgramTerms, PublicSpendingRule,
    PublicTransferTreatment, SetAsideClaim, UnitId,
};

/// Dollars as micro-units.
const fn dollars(n: i128) -> i128 {
    n * 1_000_000
}

fn money(n: i128) -> Currency {
    Currency::from_micro_units(n)
}

/// What the world is opened with, in dollars.
struct World {
    /// The workplace's cash, all of it idle (it restocks nothing, so its payroll floor is nothing).
    lender_cash: i128,
    /// The public account's cash.
    public_cash: i128,
    /// What the account received in the period that closed.
    receipts: i128,
    /// The workplace's claim on the account: principal, arrears, due.
    claim: Option<(i128, i128, i128)>,
    protects: DebtOrder,
}

fn terms() -> PublicDebtTerms {
    PublicDebtTerms {
        base_rate_bps: 400,
        step_bps: 200,
        highest_rate_bps: 1_800,
        bound_periods: 2,
        opening_debt: Currency::from_micro_units(0),
        borrowers: vec![PublicDebtBorrower {
            passes_on: true,
            account: super::treasury(),
            lenders: vec![super::site()],
        }],
    }
}

fn policy(good: GoodId, unit: UnitId, debt: bool) -> MarketClearingPolicy {
    MarketClearingPolicy {
        paying_order: vec![(good, unit)],
        household_wants: Vec::new(),
        plans_from_spare_money: false,
        service_inputs_from_the_market: false,
        equipment_from_free_cash: false,
        equipment_from_any_maker: false,
        inputs_follow_labour: false,
        equipment_paid_at_delivery: false,
        equipment_without_opening_ceiling: false,
        equipment_from_realized_surplus: false,
        public_budgets_follow_receipts: true,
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
        public_debt: debt.then(terms),
        household_shares: Vec::new(),
        seller_reaches: Vec::new(),
        adjustments: Vec::new(),
        share_market: None,
    }
}

/// The rows, 40 dollars a period: City PD's visit (5), its force (20) and a grant (10) first-class, relief (5).
fn rows() -> Vec<PublicAllocation> {
    let row = |recipient, treatment, priority, amount| PublicAllocation {
        public_account: super::treasury(),
        recipient,
        treatment,
        priority,
        amount_per_period: money(dollars(amount)),
    };
    vec![
        row(
            super::owner(2),
            PublicTransferTreatment::AgencyAppropriation,
            0,
            5,
        ),
        row(
            AccountId::Site(super::site()),
            PublicTransferTreatment::ProviderOperatingGrant,
            0,
            10,
        ),
        row(
            AccountId::Site(super::site()),
            PublicTransferTreatment::AgencyPayroll,
            0,
            20,
        ),
        row(
            AccountId::Household(super::household()),
            PublicTransferTreatment::HouseholdIncomeSupport,
            1,
            5,
        ),
    ]
}

/// The world at the opening of period 2, so that the budget follows receipts.
fn world(given: &World, debt: bool) -> (MaterialCatalog, MaterialCircuitState) {
    let (base, mut state) = super::opening([
        dollars(given.lender_cash),
        0,
        0,
        0,
        dollars(given.public_cash),
    ]);
    let good = GoodId::from_bytes([5; 32]);
    let unit = UnitId::from_bytes([6; 32]);
    let catalog = super::resealed(base, |d| {
        d.commodities = vec![CommodityDefinition {
            good_id: good,
            unit_id: unit,
            kind: CommodityKind::Storable { grams_per_unit: 1 },
        }];
        d.market_clearing = Some(policy(good, unit, debt));
    });
    state.period = 2;
    let public = AccountId::Public(super::treasury());
    let owed = given
        .claim
        .filter(|_| debt)
        .map_or(0, |(principal, arrears, due)| {
            dollars(principal + arrears + due)
        });
    let e = super::economy_mut(&mut state);
    let mut costs = e.costs.snapshot();
    for c in &mut costs.accounts {
        if c.account == AccountId::Site(super::site()) {
            c.opening_capital = money(owed);
            c.retained_earnings = money(dollars(given.lender_cash));
        }
        if c.account == public {
            c.opening_capital = money(0);
            c.retained_earnings = money(dollars(given.public_cash) - owed);
        }
    }
    costs.equity = vec![EquityCarryingValue {
        owner: public,
        issuer_site_id: super::site(),
        amount: money(0),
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
        earnings_fraction_bps: 0,
        period_cap: money(0),
        cash_floor: money(0),
    }];
    f.public_budgets = vec![PublicBudget {
        public_account: super::treasury(),
        period_cap: money(dollars(40)),
        cash_floor: money(0),
        rule: PublicSpendingRule::CappedInOrder,
    }];
    f.public_allocations = rows();
    if debt {
        let mut book = DebtBook::opening(super::treasury(), &terms());
        book.protects = given.protects;
        book.year = vec![money(dollars(given.receipts))];
        book.claims = given
            .claim
            .map(|(principal, arrears, due)| DebtClaim {
                holder: super::site(),
                principal: money(dollars(principal)),
                arrears: money(dollars(arrears)),
                due: money(dollars(due)),
            })
            .into_iter()
            .collect();
        f.debt_books = vec![book];
    }
    (catalog, state)
}

fn advance(catalog: &MaterialCatalog, state: &MaterialCircuitState) -> MaterialCircuitTransition {
    babylon_material_circuit::advance_material_circuit(catalog, state).expect("the period closes")
}

/// What each row was paid, in the rows' order: visit, grant, force, relief.
fn paid(t: &MaterialCircuitTransition) -> Vec<i128> {
    rows()
        .iter()
        .map(|row| {
            t.public_budgets
                .iter()
                .find(|r| r.recipient == row.recipient && r.treatment == row.treatment)
                .map_or(-1, |r| r.paid.micro_units())
        })
        .collect()
}

/// The debt events of the close, as (event, amount).
fn events(t: &MaterialCircuitTransition) -> Vec<(PublicDebtEvent, i128)> {
    t.adjustments
        .iter()
        .filter_map(|r| match r {
            AdjustmentReceipt::PublicDebt(r) => Some((r.event, r.amount.micro_units())),
            _ => None,
        })
        .collect()
}

fn book(state: &MaterialCircuitState) -> &DebtBook {
    &super::economy(state).financial.debt_books[0]
}

fn total(state: &MaterialCircuitState) -> Currency {
    super::economy(state)
        .book
        .total_cash_and_reserves()
        .expect("the book totals")
}

fn short(protects: DebtOrder) -> World {
    World {
        lender_cash: 100,
        public_cash: 33,
        receipts: 0,
        claim: Some((1_300, 0, 3)),
        protects,
    }
}

#[test]
fn a_debt_claim_is_listed_as_its_holder_s_claim_on_the_public_account() {
    let (_, without) = world(&short(DebtOrder::Creditors), false);
    assert_eq!(without.account_claims().expect("the claims"), vec![]);
    // Principal 1,300, no arrears, interest due 3.
    let (_, state) = world(&short(DebtOrder::Creditors), true);
    assert_eq!(
        state.account_claims().expect("the claims"),
        vec![AccountClaim {
            kind: AccountClaimKind::PublicDebt,
            creditor: AccountId::Site(super::site()),
            debtor: AccountId::Public(super::treasury()),
            amount: money(dollars(1_303)),
        }]
    );
}

#[test]
fn a_short_county_that_protects_its_creditors_pays_them_before_city_pd_s_force() {
    let (catalog, state) = world(&short(DebtOrder::Creditors), true);
    let t = advance(&catalog, &state);
    // Of 33 the visit takes 5, service 3, leaving 25 shared 1 to 2. The grant gets the last micro-unit.
    assert_eq!(
        paid(&t),
        [dollars(5), 8_333_334, 16_666_666, 0],
        "the force and the office take the same proportionate cut"
    );
    assert_eq!(
        events(&t),
        [
            (PublicDebtEvent::Paid, dollars(3)),
            // 1,300 at 4 per cent a year for a thirteenth of it.
            (PublicDebtEvent::Charged, dollars(4)),
        ]
    );
    let after = book(&t.state);
    assert_eq!((after.rate_bps, after.skips), (400, 0));
    assert_eq!(after.force_share(), Some((16_666_666, dollars(20))));
    assert_eq!(after.last.service_paid, money(dollars(3)));
    assert_eq!(total(&t.state), total(&state), "money is exact");
}

/// ADR484: contracts come out of the force's payroll and out of nothing else. The county spends what it did, the force
/// has that much less, and its paid share says so. A county with no payroll for a force cannot set any of it aside.
#[test]
fn a_set_aside_pays_a_household_what_the_force_goes_without() {
    let given = World {
        public_cash: 100,
        receipts: 100,
        ..short(DebtOrder::Force)
    };
    let (catalog, mut state) = world(&given, true);
    let plain = advance(&catalog, &state);
    assert_eq!(
        paid(&plain),
        [dollars(5), dollars(10), dollars(20), dollars(5)]
    );
    super::economy_mut(&mut state).financial.programs = vec![PublicProgram {
        key: PublicProgramKey::new("contracts").expect("a key"),
        payer: super::treasury(),
        rank: 0,
        terms: PublicProgramTerms::SetAside,
        recipients: vec![],
        own_amounts: vec![],
    }];
    let claim = SetAsideClaim {
        site: super::site(),
        asked: money(dollars(2)),
        to: vec![(super::household(), 7)],
    };
    let bought = engine::close_material_period_with_inputs(
        &catalog,
        &state,
        &PeriodCloseInputs {
            set_aside: Some(&claim),
            ..PeriodCloseInputs::none()
        },
    )
    .and_then(|closed| closed.finish_with_labor(&catalog, plain.state.labor.clone()))
    .expect("the period closes");
    assert_eq!(
        paid(&bought),
        [dollars(5), dollars(10), dollars(18), dollars(5)]
    );
    let contracts: Vec<_> = bought
        .public_programs
        .iter()
        .map(|row| (row.recipient, row.paid.micro_units()))
        .collect();
    assert_eq!(contracts, [(super::household(), dollars(2))]);
    assert_eq!(
        book(&bought.state).force_share(),
        Some((dollars(18), dollars(20)))
    );
    let cash = |t: &MaterialCircuitTransition| {
        super::economy(&t.state)
            .book
            .cash(AccountId::Public(super::treasury()))
    };
    assert_eq!(cash(&bought), cash(&plain), "the county spends no more");
    assert_eq!(total(&bought.state), total(&state), "money is exact");
    super::economy_mut(&mut state)
        .financial
        .public_allocations
        .retain(|row| row.treatment != PublicTransferTreatment::AgencyPayroll);
    assert_eq!(
        engine::close_material_period_with_inputs(&catalog, &state, &PeriodCloseInputs::none())
            .err(),
        Some(MaterialCircuitError::PublicProgramInvariant)
    );
}

#[test]
fn a_short_county_that_protects_city_pd_skips_its_creditors_and_its_rate_rises() {
    let (catalog, state) = world(&short(DebtOrder::Force), true);
    let t = advance(&catalog, &state);
    // 33: the visit 5, the force 20, the grant the 8 left, the service and relief nothing.
    assert_eq!(paid(&t), [dollars(5), dollars(8), dollars(20), 0]);
    assert_eq!(
        events(&t),
        [
            (PublicDebtEvent::Overdue, dollars(3)),
            // 1,303 at 6 per cent a year (4 and one step) for a thirteenth of it, rounded down.
            (PublicDebtEvent::Charged, 6_013_846),
        ]
    );
    let after = book(&t.state);
    assert_eq!((after.rate_bps, after.skips), (600, 1));
    assert_eq!(
        (after.last.service_due, after.last.service_paid),
        (money(dollars(3)), money(0))
    );
    assert_eq!(after.claims[0].arrears, money(dollars(3)));
    assert_eq!(total(&t.state), total(&state), "money is exact");
}

#[test]
fn a_short_county_borrows_its_lenders_idle_cash_as_far_as_its_room() {
    let given = World {
        lender_cash: 100,
        public_cash: 10,
        receipts: 20,
        claim: None,
        protects: DebtOrder::Creditors,
    };
    let (catalog, state) = world(&given, true);
    let t = advance(&catalog, &state);
    // It needs 40 and holds 10: it sells 30, within its room of 40, and pays every row.
    assert_eq!(paid(&t), [dollars(5), dollars(10), dollars(20), dollars(5)]);
    assert_eq!(
        events(&t),
        [
            (PublicDebtEvent::Sold, dollars(30)),
            (PublicDebtEvent::Charged, 92_307),
        ]
    );
    assert_eq!(book(&t.state).claims[0].principal, money(dollars(30)));
    let last = book(&t.state).last;
    assert_eq!(
        (last.sold, last.lenders, last.service_due, last.repaid),
        (money(dollars(30)), 1, money(0), money(0)),
        "the ledger reads the opening's sale"
    );
    assert_eq!(total(&t.state), total(&state), "money is exact");
    // Received five: its room is ten, and it sells no more than that.
    let (catalog, state) = world(
        &World {
            receipts: 5,
            ..given
        },
        true,
    );
    let t = advance(&catalog, &state);
    assert_eq!(events(&t)[0], (PublicDebtEvent::Sold, dollars(10)));
    assert_eq!(paid(&t), [dollars(5), dollars(5), dollars(10), 0]);
    assert_eq!(total(&t.state), total(&state));
}

#[test]
fn cash_above_one_period_of_rows_repays_principal() {
    let given = World {
        lender_cash: 0,
        public_cash: 200,
        receipts: 40,
        claim: Some((50, 0, 0)),
        protects: DebtOrder::Creditors,
    };
    let (catalog, state) = world(&given, true);
    let t = advance(&catalog, &state);
    assert_eq!(events(&t), [(PublicDebtEvent::Repaid, dollars(50))]);
    assert!(
        book(&t.state).claims.is_empty(),
        "a claim repaid whole is gone"
    );
    assert_eq!(total(&t.state), total(&state), "money is exact");
}

/// ADR471 G5: once it has paid, an account that owes nothing holds no more than one period of its rows. All it holds
/// beyond that and the rows it pays goes to its households. An account that owes repays first and passes nothing on.
#[test]
fn an_account_that_owes_nothing_passes_on_what_it_holds_beyond_its_rows() {
    let relief = |claim, public_cash, passes_on| {
        let given = World {
            lender_cash: 100,
            public_cash,
            receipts: 40,
            claim,
            protects: DebtOrder::Creditors,
        };
        let (mut catalog, state) = world(&given, true);
        catalog = super::resealed(catalog, |d| {
            let market = d.market_clearing.as_mut().expect("the world has a market");
            market.public_grants_cover_shortfalls = true;
            let debt = market.public_debt.as_mut().expect("the world has debt");
            debt.borrowers[0].passes_on = passes_on;
        });
        let t = advance(&catalog, &state);
        assert_eq!(total(&t.state), total(&state), "money is exact");
        paid(&t)
    };
    // The workplace holds all it needs, so it asks for no grant. The other rows take 30, and 40 stay.
    let free = |public_cash| relief(None, public_cash, true);
    assert_eq!(free(200)[1], -1, "no grant is asked for");
    assert_eq!(free(200)[3], dollars(5 + 130), "all beyond 30 and 40");
    assert_eq!(free(74)[3], dollars(9), "4 beyond them");
    assert_eq!(free(60)[3], dollars(5), "nothing beyond them");
    let owes = Some((50, 0, 0));
    assert_eq!(relief(owes, 200, true)[3], dollars(5), "it repays first");
    let county = relief(None, 200, false);
    assert_eq!(county[3], dollars(5), "a county pays its lines and no more");
}

#[test]
fn a_book_survives_the_state_s_bytes() {
    let (catalog, state) = world(&short(DebtOrder::Force), true);
    let t = advance(&catalog, &state);
    let bytes = babylon_material_circuit::encode_material_circuit_state(&catalog, &t.state)
        .expect("the state encodes");
    let head = babylon_material_circuit::MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES.len() + 1;
    assert!(
        u16::from_be_bytes([bytes[head], bytes[head + 1]])
            >= babylon_material_circuit::MATERIAL_CIRCUIT_FIRST_DEBT_STATE_SCHEMA_VERSION
    );
    let restored = babylon_material_circuit::decode_material_circuit_state(&catalog, &bytes)
        .expect("the bytes decode");
    assert_eq!(restored, t.state);
}

#[test]
fn without_the_switch_the_rows_are_paid_in_their_order() {
    let (catalog, state) = world(&short(DebtOrder::Force), false);
    let t = advance(&catalog, &state);
    // A site sorts before an organization: the grant and the force, then the visit takes what is left.
    assert_eq!(paid(&t), [dollars(3), dollars(10), dollars(20), 0]);
    assert_eq!(events(&t), []);
}
