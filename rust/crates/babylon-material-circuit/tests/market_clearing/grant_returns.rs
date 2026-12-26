//! Two places in Michigan with one and three residents, and the fund in Washington.
//! The first place pays a state office and the other pays a federal office.
use super::{
    service_support::{account, ServiceFixture, UTILITY},
    support::{dollars, site},
};
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::QcewOwnership as Owner;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    advance_material_circuit, close_material_period_with_inputs, decode_material_circuit_state,
    encode_material_circuit_state, AccountId, CashAccount, CircuitAccounting, GrantOpening,
    HistoricalCostBook, InstitutionLocation, MaterialCatalog, MaterialCircuitState,
    MaterialCircuitTransition, MonetaryBook, MonetaryCircuit, PeriodCloseInputs, PublicAccountId,
    PublicAllocation, PublicBudget, PublicSpendingRule, PublicTransferTreatment as Treatment,
    TaxBasis, TaxPolicy,
};

fn public(n: u8) -> PublicAccountId {
    PublicAccountId::from_bytes([n; 32])
}
fn cash(n: i128) -> Currency {
    Currency::from_micro_units(n)
}
fn place(n: u8) -> EconomicLocation {
    match n {
        0 => "county:26163",
        1 => "county:26125",
        _ => "county:11001",
    }
    .parse()
    .expect("named place")
}
fn money(s: &MaterialCircuitState) -> &MonetaryCircuit {
    let CircuitAccounting::Monetary(e) = &s.accounting else {
        panic!("money")
    };
    e
}
fn books(s: &mut MaterialCircuitState) -> &mut MonetaryCircuit {
    let CircuitAccounting::Monetary(e) = &mut s.accounting else {
        panic!("money")
    };
    e
}

fn local_rows(e: &mut MonetaryCircuit, n: u8) {
    let payer = public(n);
    let office = AccountId::Site(site(n + 1));
    let home = AccountId::Household(account(n));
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

fn fixture() -> (MaterialCatalog, MaterialCircuitState, GrantOpening) {
    let (catalog, mut state) = ServiceFixture::new(
        &[dollars(100); 2],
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
            .find(|x| x.id == account(n))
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
        recipient: AccountId::Site(site(2)),
        treatment: Treatment::ProviderOperatingGrant,
        priority: 256,
        amount_per_period: cash(100),
    });
    e.recurring.as_mut().expect("recurring").households[1].persons = 3;
    e.book = MonetaryBook::from_snapshot(snapshot).expect("funded");
    e.costs = HistoricalCostBook::open(&e.book, vec![], vec![], vec![], vec![]).expect("costs");
    let origins = GrantOpening::capture(
        public(2),
        &e.financial,
        [(account(0), place(0)), (account(1), place(1))],
        [
            (site(1), place(0), Some(Owner::StateGovernment)),
            (site(2), place(1), Some(Owner::FederalGovernment)),
        ],
    )
    .expect("origins");
    let mut next = advance_material_circuit(&catalog, &state)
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
    let closed = close_material_period_with_inputs(catalog, state, &inputs).expect("settled");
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
    let saved = encode_material_circuit_state(&catalog, &opening).expect("saved");
    let reopened = decode_material_circuit_state(&catalog, &saved).expect("reopened");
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

#[test]
fn an_office_return_does_not_displace_principal_or_the_period_held_in_reserve() {
    use babylon_material_circuit::{DebtBook, PublicDebtBorrower, PublicDebtTerms};
    let (catalog, mut opening, roster) = fixture();
    let mut def = catalog.into_definition();
    let account = public(1);
    let terms = PublicDebtTerms {
        base_rate_bps: 400,
        step_bps: 200,
        highest_rate_bps: 1800,
        bound_periods: 2,
        opening_debt: cash(0),
        borrowers: vec![PublicDebtBorrower {
            account,
            lenders: vec![site(1)],
            passes_on: false,
        }],
    };
    let book = DebtBook::seeded(account, &terms, cash(450), &[site(1)], &[1]).expect("principal");
    books(&mut opening).financial.debt_books.push(book);
    let e = books(&mut opening);
    e.costs
        .open_public_debt(&e.financial.debt_books)
        .expect("matching claims");
    def.market_clearing.as_mut().expect("market").public_debt = Some(terms);
    let catalog = MaterialCatalog::try_new(def).expect("holder");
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
