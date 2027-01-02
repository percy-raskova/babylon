//! Two places in Michigan with one and three residents, and the fund in Washington.
//! The first place pays a state office and the other pays a federal office.
use super::service_support::{self, ServiceFixture, UTILITY};
use super::support;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::QcewOwnership as Owner;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    AccountId, CashAccount, CircuitAccounting, GrantOpening, HistoricalCostBook,
    InstitutionLocation, MaterialCatalog, MaterialCircuitState, MaterialCircuitTransition,
    MonetaryBook, MonetaryCircuit, PeriodCloseInputs, PublicAccountId, PublicAllocation,
    PublicBudget, PublicSpendingRule, PublicTransferTreatment as Treatment, TaxBasis, TaxPolicy,
};

pub(super) fn public(n: u8) -> PublicAccountId {
    PublicAccountId::from_bytes([n; 32])
}
pub(super) fn cash(n: i128) -> Currency {
    Currency::from_micro_units(n)
}
pub(super) fn place(n: u8) -> EconomicLocation {
    match n {
        0 => "county:26163",
        1 => "county:26125",
        _ => "county:11001",
    }
    .parse()
    .expect("named place")
}
pub(super) fn money(s: &MaterialCircuitState) -> &MonetaryCircuit {
    let CircuitAccounting::Monetary(e) = &s.accounting else {
        panic!("money")
    };
    e
}
pub(super) fn books(s: &mut MaterialCircuitState) -> &mut MonetaryCircuit {
    let CircuitAccounting::Monetary(e) = &mut s.accounting else {
        panic!("money")
    };
    e
}

fn local_rows(e: &mut MonetaryCircuit, n: u8) {
    let payer = public(n);
    let office = AccountId::Site(support::site(n + 1));
    let home = AccountId::Household(service_support::account(n));
    for (source, basis) in [
        (office, TaxBasis::PositiveOperatingIncome),
        (home, TaxBasis::WageIncome),
    ] {
        e.financial.taxes.push(TaxPolicy {
            payer: source,
            public_recipient: payer,
            basis,
            rate_bps: 0,
            cash_floor: cash(0),
        });
    }
    for (recipient, treatment, priority) in [
        (office, Treatment::ProviderOperatingGrant, 0),
        (home, Treatment::HouseholdIncomeSupport, 1),
    ] {
        e.financial.public_allocations.push(PublicAllocation {
            public_account: payer,
            recipient,
            treatment,
            priority,
            amount_per_period: cash(100),
        });
    }
}

pub(super) fn fixture() -> (MaterialCatalog, MaterialCircuitState, GrantOpening) {
    let (catalog, mut state) = ServiceFixture::new(
        &[support::dollars(100); 2],
        &[vec![(UTILITY, 1)], vec![(UTILITY, 1)]],
    )
    .build();
    let mut definition = catalog.into_definition();
    let market = definition.market_clearing.as_mut().expect("market");
    market.public_budgets_follow_receipts = true;
    market.public_grants_cover_shortfalls = true;
    let catalog = MaterialCatalog::try_new(definition).expect("grants");
    for n in 0..2 {
        state
            .final_demand_principals
            .iter_mut()
            .find(|x| x.id == service_support::account(n))
            .expect("recipient")
            .location = place(n);
    }
    let e = books(&mut state);
    let mut snapshot = e.book.snapshot();
    for n in 0..3 {
        let id = AccountId::Public(public(n));
        snapshot.accounts.push(CashAccount {
            id,
            cash: cash(if n == 2 { 0 } else { 1_000 }),
        });
        e.financial.locations.push(InstitutionLocation {
            account: id,
            location: place(n),
        });
        e.financial.public_budgets.push(PublicBudget {
            public_account: public(n),
            period_cap: cash(if n == 2 { 0 } else { 200 }),
            cash_floor: cash(0),
            rule: if n == 2 {
                PublicSpendingRule::CashInProportion
            } else {
                PublicSpendingRule::CappedInOrder
            },
        });
        if n < 2 {
            local_rows(e, n);
        }
    }
    e.financial.public_allocations.push(PublicAllocation {
        public_account: public(2),
        recipient: AccountId::Public(public(1)),
        treatment: Treatment::PlaceGrant,
        priority: 256,
        amount_per_period: cash(100),
    });
    e.recurring.as_mut().expect("recurring").households[1].persons = 3;
    e.book = MonetaryBook::from_snapshot(snapshot).expect("funded");
    e.costs = HistoricalCostBook::open(&e.book, vec![], vec![], vec![], vec![]).expect("costs");
    let origins = GrantOpening::capture(
        public(2),
        &e.financial,
        [
            (service_support::account(0), place(0)),
            (service_support::account(1), place(1)),
        ],
        [
            (support::site(1), place(0), Some(Owner::StateGovernment)),
            (support::site(2), place(1), Some(Owner::FederalGovernment)),
        ],
    )
    .expect("origins");
    let mut next = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("first period")
        .state;
    // Model equal prior receipts. No new money is created.
    for row in &mut books(&mut next).financial.public_budgets {
        if row.public_account != public(2) {
            row.period_cap = cash(200);
        }
    }
    (catalog, next, origins)
}

fn play(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    opening: Option<&GrantOpening>,
) -> MaterialCircuitTransition {
    let inputs = PeriodCloseInputs {
        grant_opening: opening,
        ..PeriodCloseInputs::none()
    };
    let closed =
        babylon_material_circuit::close_material_period_with_inputs(catalog, state, &inputs)
            .expect("settled");
    let next = closed.next_period();
    let workers = money(state)
        .member_labor
        .iter()
        .filter(|r| r.period == next)
        .cloned()
        .collect();
    let hours = state
        .labor
        .iter()
        .filter(|r| r.period == next)
        .cloned()
        .collect();
    closed
        .finish_with_workforce(catalog, hours, workers)
        .expect("following period")
}

fn paid(t: &MaterialCircuitTransition, kind: Treatment) -> i128 {
    t.public_budgets
        .iter()
        .filter(|r| r.treatment == kind)
        .map(|r| r.paid.micro_units())
        .sum()
}

#[test]
fn capped_offices_return_only_once_and_no_new_receipt_is_spent_at_the_same_opening() {
    let (catalog, opening, roster) = fixture();
    let control = play(&catalog, &opening, None);
    let fixed = play(&catalog, &opening, Some(&roster));
    assert_eq!(paid(&control, Treatment::HouseholdIncomeSupport), 400);
    assert_eq!(paid(&fixed, Treatment::HouseholdIncomeSupport), 200);
    assert_eq!(paid(&fixed, Treatment::FederalGrantReturn), 100);
    assert_eq!(paid(&fixed, Treatment::StateGrantReturn), 75);
    assert_eq!(paid(&fixed, Treatment::ProviderOperatingGrant), 0);
    let balance = |n| {
        money(&fixed.state)
            .book
            .cash(AccountId::Public(public(n)))
            .expect("account")
            .micro_units()
    };
    assert_eq!([balance(0), balance(1), balance(2)], [625, 675, 100]);
    assert_eq!(
        money(&fixed.state).book.total_cash_and_reserves(),
        money(&opening).book.total_cash_and_reserves()
    );
    for r in &fixed.public_budgets {
        r.validate().expect("real payment");
    }
    let saved =
        babylon_material_circuit::encode_material_circuit_state(&catalog, &opening).expect("saved");
    let reopened = babylon_material_circuit::decode_material_circuit_state(&catalog, &saved)
        .expect("reopened");
    assert_eq!(fixed, play(&catalog, &reopened, Some(&roster)));
}

#[test]
fn a_short_place_never_borrows_a_refund_or_uses_an_incoming_share_to_pay_one() {
    let (catalog, mut opening, roster) = fixture();
    let e = books(&mut opening);
    let row = e
        .financial
        .public_budgets
        .iter_mut()
        .find(|b| b.public_account == public(1))
        .expect("payer");
    // 800 in the bank, 705 protected, 100 due to residents, 100 former office offer.
    row.cash_floor = cash(705);
    let result = play(&catalog, &opening, Some(&roster));
    assert_eq!(paid(&result, Treatment::StateGrantReturn), 75);
    assert_eq!(paid(&result, Treatment::FederalGrantReturn), 0);
    assert_eq!(paid(&result, Treatment::HouseholdIncomeSupport), 195);
    assert_eq!(
        money(&result.state)
            .book
            .cash(AccountId::Public(public(1)))
            .expect("cash"),
        cash(780)
    );
}

#[test]
fn a_partial_return_never_spends_the_same_amount_twice() {
    let (catalog, mut opening, roster) = fixture();
    for free in [0, 1, 98, 99, 100, 101, 149, 150, 199, 200, 201, 800] {
        let budget = books(&mut opening)
            .financial
            .public_budgets
            .iter_mut()
            .find(|b| b.public_account == public(1))
            .expect("payer");
        budget.cash_floor = cash(800 - free);
        let result = play(&catalog, &opening, Some(&roster));
        // An unfunded grant does not even raise the support request of the household.
        let asked: i128 = result
            .public_budgets
            .iter()
            .filter(|r| r.treatment == Treatment::HouseholdIncomeSupport)
            .map(|r| r.requested.micro_units())
            .sum();
        assert_eq!(asked, 200);
        let refund = (free - 100).clamp(0, 100);
        assert_eq!(paid(&result, Treatment::FederalGrantReturn), refund);
        assert_eq!(
            paid(&result, Treatment::HouseholdIncomeSupport),
            100 + free.min(100)
        );
        assert_eq!(
            money(&result.state).book.total_cash_and_reserves(),
            money(&opening).book.total_cash_and_reserves()
        );
        assert_eq!(
            money(&result.state)
                .book
                .cash(AccountId::Public(public(1)))
                .expect("cash"),
            cash(875 - free.min(200))
        );
    }
}

fn indebted_fixture(principal: i128) -> (MaterialCatalog, MaterialCircuitState, GrantOpening) {
    county_with_debt(principal, 1)
}

fn county_with_debt(
    principal: i128,
    county: u8,
) -> (MaterialCatalog, MaterialCircuitState, GrantOpening) {
    use babylon_material_circuit::{DebtBook, PublicDebtBorrower, PublicDebtTerms};
    let (catalog, mut opening, roster) = fixture();
    let mut def = catalog.into_definition();
    let account = public(county);
    let terms = PublicDebtTerms {
        base_rate_bps: 400,
        step_bps: 200,
        highest_rate_bps: 1800,
        bound_periods: 2,
        opening_debt: cash(0),
        borrowers: vec![PublicDebtBorrower {
            account,
            lenders: vec![support::site(1)],
            passes_on: false,
        }],
    };
    let book = DebtBook::seeded(account, &terms, cash(principal), &[support::site(1)], &[1])
        .expect("principal");
    books(&mut opening).financial.debt_books.push(book);
    let e = books(&mut opening);
    e.costs
        .open_public_debt(&e.financial.debt_books)
        .expect("matching claims");
    def.market_clearing.as_mut().expect("market").public_debt = Some(terms);
    (
        MaterialCatalog::try_new(def).expect("holder"),
        opening,
        roster,
    )
}

#[test]
fn an_office_return_does_not_displace_principal_or_the_period_held_in_reserve() {
    let (catalog, opening, roster) = indebted_fixture(450);
    let account = public(1);
    let control = play(&catalog, &opening, None);
    let result = play(&catalog, &opening, Some(&roster));
    let debt = |t: &MaterialCircuitTransition| {
        money(&t.state).financial.debt_books[0]
            .owed()
            .expect("owed")
    };
    assert_eq!(debt(&control), cash(0));
    assert_eq!(debt(&result), cash(0));
    assert_eq!(paid(&result, Treatment::FederalGrantReturn), 50);
    assert_eq!(
        money(&result.state)
            .book
            .cash(AccountId::Public(account))
            .expect("cash"),
        cash(200 + 75)
    );
    assert_eq!(
        money(&result.state).book.total_cash_and_reserves(),
        money(&opening).book.total_cash_and_reserves()
    );
}

#[test]
fn interest_due_and_the_force_are_paid_in_order_before_an_unused_grant_returns() {
    use babylon_material_circuit::{AdjustmentReceipt, DebtOrder, PublicDebtEvent};
    use DebtOrder::{Creditors, Force};
    let (catalog, mut opening, roster) = indebted_fixture(325);
    let account = public(1);
    // No idle money for principal in this close. The 325 at four percent
    // yearly incurs one micro-unit of interest for the next opening.
    let f = &mut books(&mut opening).financial;
    f.public_allocations.push(PublicAllocation {
        public_account: account,
        recipient: AccountId::Site(support::site(2)),
        treatment: Treatment::AgencyPayroll,
        priority: 0,
        amount_per_period: cash(60),
    });
    f.public_allocations.sort_by_key(|row| {
        (
            row.public_account,
            row.priority,
            row.recipient,
            row.treatment,
        )
    });
    f.public_budgets[1].cash_floor = cash(800);
    let charged = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
        .expect("interest accrues");
    assert!(charged.adjustments.iter().any(|row| matches!(
        row, AdjustmentReceipt::PublicDebt(debt)
            if debt.account == account && debt.event == PublicDebtEvent::Charged && debt.amount == cash(1)
    )));
    let mut due = charged.state;
    let f = &mut books(&mut due).financial;
    assert_eq!(f.debt_books[0].service_due().expect("interest"), cash(1));
    // As in the fixture, model prior receipts without adding a cent.
    f.public_budgets[0].period_cap = cash(200);
    f.public_budgets[1].period_cap = cash(260);
    for (order, free, payroll, service, repaid, returned, balance) in [
        (Creditors, 60, 59, 1, 0, 0, 815),
        (Force, 60, 60, 0, 0, 0, 815),
        // 260 reserve + 100 support + 60 force + 1 interest + 325 principal
        // leaves the first micro-unit of a federal return at 747 free.
        (Creditors, 746, 60, 1, 325, 0, 389),
        (Creditors, 747, 60, 1, 325, 1, 388),
        (Creditors, 800, 60, 1, 325, 54, 335),
    ] {
        let f = &mut books(&mut due).financial;
        f.public_budgets[1].cash_floor = cash(800 - free);
        f.debt_books[0].protects = order;
        let saved = babylon_material_circuit::encode_material_circuit_state(&catalog, &due)
            .expect("save debt due");
        let reopened = babylon_material_circuit::decode_material_circuit_state(&catalog, &saved)
            .expect("reopen debt due");
        let close = play(&catalog, &due, Some(&roster));
        assert_eq!(close, play(&catalog, &reopened, Some(&roster)));
        let after = money(&close.state);
        let debt = &after.financial.debt_books[0];
        assert_eq!(debt.last.sold, cash(0));
        assert_eq!(debt.rate_bps, if service == 0 { 600 } else { 400 });
        assert_eq!(debt.last.service_due, cash(1));
        assert_eq!(debt.last.service_paid, cash(service));
        assert_eq!(debt.last.repaid, cash(repaid));
        assert_eq!(debt.force_share(), Some((payroll, 60)));
        assert_eq!(paid(&close, Treatment::AgencyPayroll), payroll);
        assert_eq!(
            paid(&close, Treatment::HouseholdIncomeSupport),
            if free == 60 { 100 } else { 200 }
        );
        assert_eq!(paid(&close, Treatment::FederalGrantReturn), returned);
        assert_eq!(paid(&close, Treatment::StateGrantReturn), 75);
        let event_total = |event| {
            close
                .adjustments
                .iter()
                .filter_map(|row| match row {
                    AdjustmentReceipt::PublicDebt(r)
                        if r.account == account && r.event == event =>
                    {
                        Some(r.amount.micro_units())
                    }
                    _ => None,
                })
                .sum::<i128>()
        };
        assert_eq!(event_total(PublicDebtEvent::Repaid), repaid);
        assert_eq!(event_total(PublicDebtEvent::Paid), service);
        assert_eq!(event_total(PublicDebtEvent::Overdue), 1 - service);
        // The 75 from the neighboring county arrives after all these decisions.
        assert_eq!(
            after.book.cash(AccountId::Public(account)).expect("cash"),
            cash(balance)
        );
        assert_eq!(
            after.book.total_cash_and_reserves(),
            money(&due).book.total_cash_and_reserves()
        );
    }
}

/// ADR331 G9. The order of the two public identifiers must not shorten the grant delay.
fn grant_fixture(payer: u8, recipient: u8) -> (MaterialCatalog, MaterialCircuitState) {
    let (catalog, mut state, _) = if recipient == 1 {
        indebted_fixture(0)
    } else {
        fixture()
    };
    let f = &mut books(&mut state).financial;
    f.public_allocations.retain(|r| {
        r.public_account == public(recipient) && r.treatment == Treatment::HouseholdIncomeSupport
    });
    for budget in &mut f.public_budgets {
        if budget.public_account == public(payer) {
            budget.rule = PublicSpendingRule::CashInProportion;
            budget.period_cap = cash(0);
            budget.cash_floor = cash(750);
        } else if budget.public_account == public(recipient) {
            budget.cash_floor = cash(800);
            budget.period_cap = cash(100);
        }
    }
    f.public_allocations.push(PublicAllocation {
        public_account: public(payer),
        recipient: AccountId::Public(public(recipient)),
        treatment: Treatment::PlaceGrant,
        priority: 256,
        amount_per_period: cash(100),
    });
    f.public_allocations.sort_by_key(|r| r.public_account);
    (catalog, state)
}

#[test]
fn a_place_grant_funds_the_next_budget_only_for_the_amount_actually_paid() {
    for (payer, recipient) in [(0, 1), (1, 0)] {
        let (catalog, opening) = grant_fixture(payer, recipient);
        let first = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
            .expect("the grant closes with the fixture's full labor schedule");
        let payment = first
            .public_budgets
            .iter()
            .find(|r| r.treatment == Treatment::PlaceGrant)
            .expect("a ranked transfer");
        assert_eq!(
            (payment.requested, payment.paid, payment.unfunded),
            (cash(100), cash(50), cash(50))
        );
        assert_eq!(paid(&first, Treatment::HouseholdIncomeSupport), 0);
        let local = &money(&first.state).financial.public_budgets[usize::from(recipient)];
        assert_eq!(local.period_cap, cash(50));
        if recipient == 1 {
            let debt = &money(&first.state).financial.debt_books[0];
            assert_eq!(debt.receipts(), cash(0), "the grant cannot enlarge credit");
        }
        let saved = babylon_material_circuit::encode_material_circuit_state(&catalog, &first.state)
            .expect("the grant and budget save");
        let restored = babylon_material_circuit::decode_material_circuit_state(&catalog, &saved)
            .expect("the grant and budget open");
        let second = play(&catalog, &restored, None);
        assert_eq!(second, play(&catalog, &first.state, None));
        assert_eq!(paid(&second, Treatment::PlaceGrant), 0);
        assert_eq!(paid(&second, Treatment::HouseholdIncomeSupport), 50);
        assert_eq!(
            money(&second.state).financial.public_budgets[usize::from(recipient)].period_cap,
            cash(0)
        );
        assert_eq!(
            money(&opening).book.total_cash_and_reserves(),
            money(&second.state).book.total_cash_and_reserves()
        );
    }
}

#[test]
fn a_place_grant_requires_distinct_budgets_in_the_right_direction() {
    let (catalog, opening) = grant_fixture(0, 1);
    for (source, target, priority) in [
        (0, AccountId::Public(public(0)), 256),
        (0, AccountId::Public(public(2)), 256),
        (0, AccountId::Site(support::site(1)), 256),
        (0, AccountId::Public(public(1)), u32::MAX),
        (1, AccountId::Public(public(0)), 256),
    ] {
        let mut bad = opening.clone();
        let f = &mut books(&mut bad).financial;
        let grant = f
            .public_allocations
            .iter_mut()
            .find(|r| r.treatment == Treatment::PlaceGrant)
            .expect("a place grant");
        grant.public_account = public(source);
        grant.recipient = target;
        grant.priority = priority;
        f.public_allocations
            .sort_by_key(|r| (r.public_account, r.priority, r.recipient, r.treatment));
        assert!(matches!(
            babylon_material_circuit::encode_material_circuit_state(&catalog, &bad),
            Err(babylon_material_circuit::MaterialCircuitError::FinancialInvariant)
        ));
    }
}

/// The debt book stays with the county. Its municipal office pays the existing
/// workplace before the county replenishes the office for the following turn.
pub(super) fn municipal_budget(office: u8) -> (MaterialCatalog, MaterialCircuitState) {
    let local = 1 - office;
    let (catalog, mut state, _) = county_with_debt(0, local);
    let mut def = catalog.into_definition();
    def.market_clearing
        .as_mut()
        .expect("market")
        .public_grants_cover_shortfalls = false;
    let site = AccountId::Site(support::site(local + 1));
    let county = public(local);
    let f = &mut books(&mut state).financial;
    f.taxes.retain(|row| row.public_recipient != public(office));
    f.locations
        .iter_mut()
        .find(|l| l.account == AccountId::Public(public(office)))
        .expect("office")
        .location = place(local);
    let municipal = &mut f.public_budgets[usize::from(office)];
    municipal.rule = PublicSpendingRule::CappedInOrder;
    municipal.period_cap = cash(100);
    municipal.cash_floor = cash(700);
    f.public_budgets[usize::from(local)].period_cap = cash(120);
    f.public_budgets[usize::from(local)].cash_floor = cash(740);
    f.public_allocations = vec![
        PublicAllocation {
            public_account: county,
            recipient: AccountId::Public(public(office)),
            treatment: Treatment::CityOfficeGrant,
            priority: 0,
            amount_per_period: cash(100),
        },
        PublicAllocation {
            public_account: county,
            recipient: site,
            treatment: Treatment::AgencyPayroll,
            priority: 0,
            amount_per_period: cash(20),
        },
        PublicAllocation {
            public_account: public(office),
            recipient: site,
            treatment: Treatment::ProviderOperatingGrant,
            priority: 0,
            amount_per_period: cash(100),
        },
    ];
    f.public_allocations
        .sort_by_key(|r| (r.public_account, r.priority, r.recipient, r.treatment));
    (
        MaterialCatalog::try_new(def).expect("county funding"),
        state,
    )
}

#[test]
fn municipal_cash_is_replenished_after_spending_and_a_cut_reaches_the_next_period() {
    let (catalog, state) = municipal_budget(0);
    let first =
        babylon_material_circuit::advance_material_circuit(&catalog, &state).expect("one close");
    assert_eq!(paid(&first, Treatment::ProviderOperatingGrant), 100);
    assert_eq!(paid(&first, Treatment::CityOfficeGrant), 50);
    assert_eq!(paid(&first, Treatment::AgencyPayroll), 10);
    let after = money(&first.state);
    assert_eq!(after.financial.debt_books[0].force_share(), Some((10, 20)));
    assert_eq!(after.financial.public_budgets[0].period_cap, cash(50));
    let saved = babylon_material_circuit::encode_material_circuit_state(&catalog, &first.state)
        .expect("stored");
    let restored = babylon_material_circuit::decode_material_circuit_state(&catalog, &saved)
        .expect("restored");
    let second = play(&catalog, &restored, None);
    assert_eq!(second, play(&catalog, &first.state, None));
    assert_eq!(paid(&second, Treatment::ProviderOperatingGrant), 50);
    assert_eq!(
        money(&state).book.total_cash_and_reserves(),
        money(&second.state).book.total_cash_and_reserves()
    );
}

#[test]
fn municipal_reserve_is_not_paid_twice_when_the_office_needs_nothing() {
    let (_, state) = municipal_budget(0);
    let (catalog, _, _) = indebted_fixture(0);
    let first = play(&catalog, &state, None);
    assert_eq!(paid(&first, Treatment::ProviderOperatingGrant), 0);
    assert_eq!(paid(&first, Treatment::CityOfficeGrant), 0);
    assert_eq!(paid(&first, Treatment::AgencyPayroll), 20);
    assert_eq!(
        money(&first.state).financial.public_budgets[0].period_cap,
        cash(100)
    );
}

#[test]
fn municipal_funding_refuses_a_wrong_workplace_amount_or_place() {
    let (catalog, opening) = municipal_budget(0);
    for i in 0..4 {
        let mut bad = opening.clone();
        let f = &mut books(&mut bad).financial;
        match i {
            0 => f.public_allocations[0].recipient = AccountId::Site(support::site(1)),
            1 => f.public_allocations[0].amount_per_period = cash(99),
            2 => {
                f.public_allocations.push(PublicAllocation {
                    public_account: public(1),
                    recipient: AccountId::Site(support::site(1)),
                    treatment: Treatment::AgencyPayroll,
                    priority: 0,
                    amount_per_period: cash(20),
                });
                f.public_allocations
                    .sort_by_key(|r| (r.public_account, r.priority, r.recipient, r.treatment));
            }
            _ => {
                f.locations
                    .iter_mut()
                    .find(|r| r.account == AccountId::Public(public(0)))
                    .expect("office")
                    .location = place(0);
            }
        }
        assert!(matches!(
            babylon_material_circuit::encode_material_circuit_state(&catalog, &bad),
            Err(babylon_material_circuit::MaterialCircuitError::FinancialInvariant)
        ));
    }
}

#[test]
fn municipal_office_does_not_claim_a_resident_or_return_its_grant_to_the_fund() {
    let (_, state) = municipal_budget(0);
    let e = money(&state);
    let capture = |owner| {
        GrantOpening::capture(
            public(2),
            &e.financial,
            [(service_support::account(1), place(1))],
            [(support::site(2), place(1), Some(owner))],
        )
    };
    let local = capture(Owner::LocalGovernment).expect("a county tax and a municipal grant");
    assert_eq!(
        local
            .populations(&e.recurring.as_ref().expect("residents").households[1..])
            .expect("one place")
            .len(),
        1
    );
    assert!(local
        .origin(
            public(0),
            AccountId::Site(support::site(2)),
            Treatment::ProviderOperatingGrant
        )
        .is_none());
    assert!(capture(Owner::StateGovernment).is_err());
    assert!(capture(Owner::FederalGovernment).is_err());
}

#[test]
fn municipal_grant_covers_spending_even_if_the_county_sorts_first() {
    use babylon_material_circuit::{DistributionPolicy, EquityCarryingValue, OwnershipClaim};
    let (_, mut state) = municipal_budget(1);
    let (catalog, _, _) = county_with_debt(0, 0);
    let e = books(&mut state);
    let site = support::site(1);
    let owner = AccountId::Public(public(0));
    e.financial.ownership.push(OwnershipClaim {
        issuer_site_id: site,
        beneficiary: owner,
        shares: 1,
    });
    let mut costs = e.costs.snapshot();
    costs.equity.push(EquityCarryingValue {
        owner,
        issuer_site_id: site,
        amount: cash(0),
    });
    e.costs = HistoricalCostBook::from_snapshot(costs).expect("the public share");
    e.financial.distributions.push(DistributionPolicy {
        issuer_site_id: site,
        earnings_fraction_bps: 0,
        period_cap: cash(0),
        cash_floor: e
            .book
            .cash(AccountId::Site(site))
            .expect("site cash")
            .checked_add(support::dollars(1_000))
            .expect("reserve above cash"),
    });
    let first =
        babylon_material_circuit::advance_material_circuit(&catalog, &state).expect("county first");
    assert_eq!(paid(&first, Treatment::ProviderOperatingGrant), 100);
    assert_eq!(paid(&first, Treatment::CityOfficeGrant), 50);
    let after = money(&first.state);
    assert_eq!(after.financial.public_budgets[1].period_cap, cash(50));
    assert_eq!(
        after
            .book
            .cash(AccountId::Public(public(1)))
            .expect("office"),
        cash(750)
    );
    assert_eq!(
        paid(
            &babylon_material_circuit::advance_material_circuit(&catalog, &first.state)
                .expect("next period"),
            Treatment::ProviderOperatingGrant
        ),
        50
    );
}
