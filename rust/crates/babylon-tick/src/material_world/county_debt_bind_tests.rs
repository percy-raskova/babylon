//! The county's bind on the tick's own steps (ADR362 R4 to R7): a county at its bound and short each period, whose
//! order the tick chooses from City PD's documented file at the end of each period, pays at the next opening in
//! that order, and the State's tree is budgeted from the force's paid time. While the organization's public acts
//! grow City PD's threat, the county turns to protect City PD's force, skips its debt service, and its rate rises
//! one step of 200 basis points for each skip.

use std::collections::BTreeSet;

use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_material_circuit::{
    AccountId, AidBook, CapacityReservations, CapacitySupply, CashAccount, CashTransferPurpose,
    CircuitAccounting, CommodityDefinition, CommodityKind, DebtBook, DebtClaim, DebtOrder,
    FinalDemandPrincipal, FinalDemandPrincipalId, FinancialInstitutions, GoodId,
    HistoricalCostBook, HouseholdTimeAccounting, InstitutionLocation, LogisticsNodeId,
    MarketClearingPolicy, MaterialCatalog, MaterialCatalogDefinition, MaterialCircuitState,
    MonetaryBook, MonetaryCircuit, OrganizationAccountId, PublicAccountId, PublicAllocation,
    PublicBudget, PublicDebtBorrower, PublicDebtTerms, PublicSpendingRule, PublicTransferTreatment,
    SiteId, SiteLogisticsNode, UnitId,
};
use babylon_practice_contract::{PerceivedThreat, StateForces};

use super::county_review;
use super::state_tree_turn;
use super::state_tree_turn::tests as tree_fixture;

pub(super) const fn dollars(n: i128) -> i128 {
    n * 1_000_000
}

pub(super) fn money(n: i128) -> Currency {
    Currency::from_micro_units(n)
}

/// The business of the county that lends and that City PD's payroll and the grant pay.
pub(super) fn site() -> SiteId {
    SiteId::from_bytes([1; 32])
}

pub(super) fn household() -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([9; 32])
}

/// City PD's agency, which the visit pays.
fn agency() -> AccountId {
    AccountId::Organization(OrganizationAccountId::from_bytes([2; 32]))
}

pub(super) fn county() -> PublicAccountId {
    PublicAccountId::from_bytes([8; 32])
}

/// What the county receives each period: less than its rows and its debt service ask.
const RECEIPTS: i128 = 33;

fn terms() -> PublicDebtTerms {
    PublicDebtTerms {
        base_rate_bps: 400,
        step_bps: 200,
        highest_rate_bps: 1_800,
        bound_periods: 2,
        opening_debt: money(0),
        borrowers: vec![PublicDebtBorrower {
            passes_on: false,
            account: county(),
            lenders: vec![site()],
        }],
    }
}

fn policy(good: GoodId, unit: UnitId) -> MarketClearingPolicy {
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
        public_debt: Some(terms()),
        household_shares: Vec::new(),
        seller_reaches: Vec::new(),
        adjustments: Vec::new(),
    }
}

/// The county's rows, 40 dollars a period: City PD's visit (5), a grant (10), City PD's force (20), relief (5).
fn rows() -> Vec<PublicAllocation> {
    let row = |recipient, treatment, priority, amount| PublicAllocation {
        public_account: county(),
        recipient,
        treatment,
        priority,
        amount_per_period: money(dollars(amount)),
    };
    let mut rows = vec![
        row(agency(), PublicTransferTreatment::AgencyAppropriation, 0, 5),
        row(
            AccountId::Site(site()),
            PublicTransferTreatment::ProviderOperatingGrant,
            0,
            10,
        ),
        row(
            AccountId::Site(site()),
            PublicTransferTreatment::AgencyPayroll,
            0,
            20,
        ),
        row(
            AccountId::Household(household()),
            PublicTransferTreatment::HouseholdIncomeSupport,
            1,
            5,
        ),
    ];
    rows.sort_by_key(|row| {
        (
            row.public_account,
            row.priority,
            row.recipient,
            row.treatment,
        )
    });
    rows
}

/// The county at the opening of period 2: it owes 1,300 dollars and 3 of interest due to the business, it
/// received nothing in the period that closed, so it is at its bound and sells no bonds, and it protects its
/// creditors (the Director's first word).
pub(super) fn world() -> (MaterialCatalog, MaterialCircuitState) {
    let lender_cash = dollars(1_000);
    let owed = dollars(1_303);
    let book = MonetaryBook::open(vec![
        CashAccount {
            id: AccountId::Site(site()),
            cash: money(lender_cash),
        },
        CashAccount {
            id: AccountId::Household(household()),
            cash: money(0),
        },
        CashAccount {
            id: agency(),
            cash: money(0),
        },
        CashAccount {
            id: AccountId::Public(county()),
            cash: money(0),
        },
    ])
    .expect("the world's money opens");
    let mut costs = HistoricalCostBook::open(&book, vec![], vec![], vec![], vec![])
        .expect("the world's costs open")
        .snapshot();
    for c in &mut costs.accounts {
        if c.account == AccountId::Site(site()) {
            c.opening_capital = money(lender_cash + owed);
        }
        if c.account == AccountId::Public(county()) {
            c.retained_earnings = money(-owed);
        }
    }
    let costs = HistoricalCostBook::from_snapshot(costs).expect("the opening debt's basis");
    let mut debt = DebtBook::opening(county(), &terms());
    debt.claims = vec![DebtClaim {
        holder: site(),
        principal: money(dollars(1_300)),
        arrears: money(0),
        due: money(dollars(3)),
    }];
    let financial = FinancialInstitutions {
        locations: [agency(), AccountId::Public(county())]
            .into_iter()
            .map(|account| InstitutionLocation {
                account,
                location: EconomicLocation::Foreign(ForeignCounterpart::Canada),
            })
            .collect(),
        public_budgets: vec![PublicBudget {
            public_account: county(),
            period_cap: money(dollars(40)),
            cash_floor: money(0),
            rule: PublicSpendingRule::CappedInOrder,
        }],
        public_allocations: rows(),
        debt_books: vec![debt],
        ..FinancialInstitutions::empty()
    };
    let state = MaterialCircuitState {
        period: 2,
        accounting: CircuitAccounting::Monetary(Box::new(MonetaryCircuit {
            aid: AidBook::default(),
            household_time: HouseholdTimeAccounting::NotModeled,
            member_labor: vec![],
            book,
            costs,
            recurring: None,
            employment: vec![],
            financial,
        })),
        service_connections: vec![],
        service_orders: vec![],
        route_stage_capacities: vec![],
        inventory: vec![],
        orders: vec![],
        freight: vec![],
        corridor_capacities: vec![],
        capacities: vec![],
        labor: vec![],
        production_commitments: vec![],
        final_demand_principals: vec![FinalDemandPrincipal {
            id: household(),
            location: EconomicLocation::Foreign(ForeignCounterpart::Canada),
        }],
        final_demand_orders: vec![],
        maintenance_service: None,
        capacity_reservations: CapacityReservations::default(),
    };
    (catalog(), state)
}

/// The world's catalog: one good, the business's node, and the market policy with public debt on.
fn catalog() -> MaterialCatalog {
    let good = GoodId::from_bytes([5; 32]);
    let unit = UnitId::from_bytes([6; 32]);
    let catalog = MaterialCatalogDefinition {
        market_clearing: Some(policy(good, unit)),
        capacity_policy: CapacitySupply::FiniteSchedule,
        site_logistics_nodes: vec![SiteLogisticsNode {
            site_id: site(),
            node_id: LogisticsNodeId::from_bytes([1; 32]),
        }],
        process_outputs: vec![],
        input_coefficients: vec![],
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
        company_portfolios: None,
        company_payouts: vec![],
        maintenance_binding: None,
        aid_mandates: vec![],
        household_time_policy: vec![],
        service_inputs: vec![],
        household_needs: vec![],
    };
    MaterialCatalog::try_new(catalog).expect("the world's catalog is valid")
}

pub(super) fn economy(state: &MaterialCircuitState) -> &MonetaryCircuit {
    let CircuitAccounting::Monetary(e) = &state.accounting else {
        panic!("the world keeps money")
    };
    e
}

pub(super) fn economy_mut(state: &mut MaterialCircuitState) -> &mut MonetaryCircuit {
    let CircuitAccounting::Monetary(e) = &mut state.accounting else {
        panic!("the world keeps money")
    };
    e
}

pub(super) fn debt(state: &MaterialCircuitState) -> &DebtBook {
    &economy(state).financial.debt_books[0]
}

fn total(state: &MaterialCircuitState) -> i128 {
    economy(state)
        .book
        .total_cash_and_reserves()
        .expect("the book totals")
        .micro_units()
}

/// Between periods, as the tick's county session does: the county receives `RECEIPTS` from the business (its
/// taxes, moved as existing cash with the matching cost entries), and holds its cap to its rows
/// (`hold_cap_to_lines`), since nothing it received was followed by the budget.
fn between_periods(state: &mut MaterialCircuitState) {
    between_periods_receiving(state, RECEIPTS);
}

/// As [`between_periods`], the county receiving `receipts` dollars.
pub(super) fn between_periods_receiving(state: &mut MaterialCircuitState, receipts: i128) {
    let e = economy_mut(state);
    e.book
        .transfer_cash(
            AccountId::Site(site()),
            AccountId::Public(county()),
            money(dollars(receipts)),
            CashTransferPurpose::Tax,
        )
        .expect("the business pays its taxes");
    let mut costs = e.costs.snapshot();
    for c in &mut costs.accounts {
        let change = match c.account {
            AccountId::Site(s) if s == site() => -dollars(receipts),
            AccountId::Public(p) if p == county() => dollars(receipts),
            _ => 0,
        };
        c.retained_earnings = money(c.retained_earnings.micro_units() + change);
    }
    e.costs = HistoricalCostBook::from_snapshot(costs).expect("the taxes' basis");
    e.financial.public_budgets[0].period_cap = money(dollars(40));
}

/// What City PD's force was paid at the period's opening, of what it asked.
pub(super) fn force_paid(state: &MaterialCircuitState) -> (i128, i128) {
    debt(state).force_share().expect("the force was asked")
}

/// One row of the play: the order the county paid in, its rate and skips after, the force's pay, the State's nodes.
type Row = (DebtOrder, u32, u32, i128, usize);

/// Periods 2 to 6 on the tick's steps while the organization acts in public in each period of `acts`, and the
/// county's book at the end.
fn play(acts: &[u64]) -> (Vec<Row>, MaterialCircuitState) {
    let (catalog, mut state) = world();
    let force = tree_fixture::config(1);
    let mut tree = tree_fixture::opening();
    let mut rows = Vec::new();
    for period in 2..=6_u64 {
        // The county's session at the end of the period that closed reads City PD's file then.
        let file = tree_fixture::file_after(acts, period - 1);
        let threat = PerceivedThreat::from_city_pd(&file, 0, period - 1);
        county_review::choose_debt_order(county(), threat, &mut state).expect("the county chooses");
        let protects = debt(&state).protects;
        between_periods(&mut state);
        let before = total(&state);
        let closed = babylon_material_circuit::advance_material_circuit(&catalog, &state)
            .expect("the period closes");
        assert_eq!(
            total(&closed.state),
            before,
            "money is exact in period {period}"
        );
        state = closed.state;
        let (paid, asked) = force_paid(&state);
        let turn = state_tree_turn::state_tree_turn_paid(
            &force,
            Some((paid * force.payroll_micros / asked, force.payroll_micros)),
            &StateForces::default(),
            &file,
            &tree,
            0,
            &BTreeSet::new(),
            period,
        )
        .expect("the State's turn");
        tree = turn.record;
        let after = debt(&state);
        rows.push((
            protects,
            after.rate_bps,
            after.skips_in_year(),
            paid,
            tree.holding.len(),
        ));
    }
    (rows, state)
}

#[test]
fn a_county_short_of_its_rows_turns_to_city_pd_as_its_threat_grows_skips_and_pays_more() {
    // The organization acts in public in periods 2, 3 and 4; City PD documents each act the period after.
    let (rows_seen, state) = play(&[2, 3, 4]);
    let force_in_full = dollars(20);
    assert_eq!(
        rows_seen,
        vec![
            // First session: the county remembers its readings and keeps its creditors first. The service is
            // paid; the force takes the cut (33 = visit 5, service 3, grant 10, force 15). A partly paid force
            // keeps the State's root and no more.
            (DebtOrder::Creditors, 400, 0, dollars(15), 1),
            // Nothing documented yet (the act of period 2 is read in period 3): it waits. The service has grown
            // to 4 (1,300 at 4 per cent for a thirteenth of a year), so the force is paid 14.
            (DebtOrder::Creditors, 400, 0, dollars(14), 1),
            // City PD documented the act of period 2: the threat grew and its creditors' pressure did not, so
            // the county protects the force. It pays the force in full and skips its service: one step on the
            // rate. The paid force adopts a node on the grown threat.
            (DebtOrder::Force, 600, 1, force_in_full, 2),
            // Threat and pressure both grew since its change: it waits, still protecting the force, and each
            // skip adds a step.
            (DebtOrder::Force, 800, 2, force_in_full, 3),
            (DebtOrder::Force, 1_000, 3, force_in_full, 3),
        ]
    );
    let owed = debt(&state);
    assert!(
        owed.claims[0].arrears.micro_units() > 0,
        "the skipped service stays owed as arrears"
    );
}
