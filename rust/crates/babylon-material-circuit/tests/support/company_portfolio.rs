//! Due capital, actual purchases and refused orders on the equipment fixture.
use babylon_material_circuit::{
    AccountId, CashAccount, CompanyId, CompanyPayoutPolicy, CompanyPortfolioPolicy,
    CompanyPortfolioRegister, CompanyPortfolioSelection, DistributionPolicy, EquityCarryingValue,
    HistoricalCostBook, LaborCapacityRow, MaterialCatalog, MaterialCircuitError,
    MaterialCircuitState, MaterialCircuitTransition, MemberLaborCapacityRow, MonetaryBook,
    OwnershipClaim, PeriodCloseInputs, StaffingMemberId,
};
fn company_equipment() -> (MaterialCatalog, MaterialCircuitState, CompanyId) {
    let (mut catalog, mut start) = super::opening();
    super::configure_investment(&mut catalog, &mut start, 2, 0);
    let id = CompanyId::from_bytes([9; 32]);
    let owner = AccountId::Company(id);
    let mut d = catalog.into_definition();
    d.company_portfolios = Some(CompanyPortfolioPolicy { money_cost_ppm: 0 });
    d.company_payouts = vec![CompanyPayoutPolicy {
        company: id,
        earnings_bps: 0,
        claims: vec![(AccountId::Household(super::household()), 1)],
    }];
    for r in &mut start.labor {
        r.available = u64::from(r.period == 1);
    }
    let m = super::economy_mut(&mut start);
    for r in &mut m.member_labor {
        r.available_hours = u64::from(r.period == 1);
    }
    m.recurring
        .as_mut()
        .expect("monetary buying policy")
        .attendance[0]
        .planned_hours = 1;
    let mut cash = m.book.snapshot();
    cash.accounts.push(CashAccount {
        id: owner,
        cash: super::money(20),
    });
    m.book = MonetaryBook::from_snapshot(cash).expect("one opening treasury");
    let costs = m.costs.snapshot();
    let value = costs
        .accounts
        .iter()
        .find(|r| r.account == AccountId::Site(super::site()))
        .expect("operating site")
        .opening_capital;
    m.costs = HistoricalCostBook::open(
        &m.book,
        costs.stocks,
        costs.freight,
        vec![EquityCarryingValue {
            owner,
            issuer_site_id: super::site(),
            amount: value,
        }],
        costs.equipment,
    )
    .expect("parent held equity and treasury");
    m.financial.ownership = vec![OwnershipClaim {
        issuer_site_id: super::site(),
        beneficiary: owner,
        shares: 1,
    }];
    m.financial.distributions = vec![DistributionPolicy {
        issuer_site_id: super::site(),
        earnings_fraction_bps: 0,
        period_cap: super::money(0),
        cash_floor: super::money(0),
    }];
    (
        MaterialCatalog::try_new(d).expect("captured company limits"),
        start,
        id,
    )
}
fn selected(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
    register: &CompanyPortfolioRegister,
    selections: &[CompanyPortfolioSelection],
) -> Result<MaterialCircuitTransition, MaterialCircuitError> {
    let close = babylon_material_circuit::close_material_period_with_portfolios(
        catalog,
        opening,
        &[],
        &[],
        &[],
        Some(register),
        selections,
    )?;
    let period = close.next_period();
    close.finish_with_workforce(
        catalog,
        vec![LaborCapacityRow {
            site_id: super::site(),
            unit_id: super::hours(),
            period,
            available: 0,
        }],
        vec![MemberLaborCapacityRow {
            member_id: StaffingMemberId::from_bytes([1; 32]),
            period,
            available_hours: 0,
        }],
    )
}
/// The first period's evidence, as if the workplace had earned `income` in it.
fn earned(
    catalog: &MaterialCatalog,
    start: &MaterialCircuitState,
    first: &MaterialCircuitTransition,
    income: i128,
) -> CompanyPortfolioRegister {
    let mut register = CompanyPortfolioRegister::observe(catalog, start, first)
        .expect("completed material observations");
    register.companies[0].processes[0].income = super::money(income);
    register
}
#[test]
fn a_company_order_becomes_next_period_cash_and_purchase_after_restart() {
    let (catalog, start, company) = company_equipment();
    let first = babylon_material_circuit::advance_material_circuit(&catalog, &start)
        .expect("a founding period orders nothing");
    assert_eq!(first.investment[0].admitted_units, 0);
    let at_a_loss = CompanyPortfolioRegister::observe(&catalog, &start, &first)
        .expect("completed material observations");
    let workplace = &at_a_loss.companies[0].processes[0];
    assert_eq!(workplace.income, super::money(-2));
    // Two spent on the period, and its one machine wore out in it.
    assert_eq!(first.investment[0].installed_units, 0);
    assert_eq!(workplace.capital, super::money(2));
    // A machine that still stood would count at today's price of 20.
    let mut standing = first.clone();
    standing.investment[0].installed_units = 1;
    let standing = CompanyPortfolioRegister::observe(&catalog, &start, &standing)
        .expect("completed material observations");
    assert_eq!(standing.companies[0].processes[0].capital, super::money(22));
    let order = CompanyPortfolioSelection {
        company,
        evidence_period: 1,
        least_rate_ppm: 0,
    };
    let refused = selected(&catalog, &first.state, &at_a_loss, &[order])
        .expect("a workplace at a loss gets nothing");
    assert_eq!(refused.contributions, []);
    assert_eq!(refused.investment[0].admitted_units, 0);

    let observed = earned(&catalog, &start, &first, 2);
    let data = observed
        .canonical_bytes(&catalog, &first.state, 1)
        .expect("sealed observations");
    let restored = CompanyPortfolioRegister::decode(&catalog, &first.state, 1, &data)
        .expect("restore the full row");
    assert_eq!(restored, observed);
    for wrong in [
        vec![],
        vec![CompanyPortfolioSelection {
            evidence_period: 2,
            ..order
        }],
    ] {
        assert_eq!(
            selected(&catalog, &first.state, &observed, &wrong),
            Err(MaterialCircuitError::CompanyPortfolioSelection)
        );
    }
    let bought = selected(&catalog, &first.state, &restored, &[order])
        .expect("the treasury pays for the worn machine in the next period");
    assert_eq!(
        bought,
        selected(&catalog, &first.state, &observed, &[order]).expect("uninterrupted")
    );
    assert_eq!(bought.contributions.len(), 1);
    assert_eq!(
        bought.contributions[0].contributor,
        AccountId::Company(company)
    );
    assert_eq!(bought.contributions[0].paid, super::money(20));
    assert_eq!(bought.investment[0].admitted_units, 1);
    assert_eq!(bought.state.orders.len(), 1);
    assert_eq!(bought.state.capacity_reservations.equipment.cohorts, []);
    assert_eq!(
        super::economy(&bought.state)
            .book
            .cash(AccountId::Company(company))
            .expect("the buying company has a treasury account"),
        super::money(0)
    );
    let asked_more = selected(
        &catalog,
        &first.state,
        &restored,
        &[CompanyPortfolioSelection {
            least_rate_ppm: u64::MAX,
            ..order
        }],
    )
    .expect("an order may ask for more than any workplace earns");
    assert_eq!(asked_more.contributions, []);
    assert_eq!(asked_more.investment[0].admitted_units, 0);
}

/// PER-371: with no memory of the stop rule given, the entry that takes every input closes a company's choice
/// as the portfolio entry does, and refuses what it refuses.
#[test]
fn the_entry_with_every_input_closes_a_company_choice_as_the_portfolio_entry_does() {
    let (catalog, start, company) = company_equipment();
    let first = babylon_material_circuit::advance_material_circuit(&catalog, &start)
        .expect("company founding defers before a sample");
    let observed = earned(&catalog, &start, &first, 2);
    let replace = CompanyPortfolioSelection {
        company,
        evidence_period: 1,
        least_rate_ppm: 0,
    };
    let old = babylon_material_circuit::close_material_period_with_portfolios(
        &catalog,
        &first.state,
        &[],
        &[],
        &[],
        Some(&observed),
        &[replace],
    )
    .expect("the portfolio entry closes");
    let chosen = PeriodCloseInputs {
        previous: Some(&observed),
        selections: &[replace],
        ..PeriodCloseInputs::none()
    };
    let new = babylon_material_circuit::close_material_period_with_inputs(
        &catalog,
        &first.state,
        &chosen,
    )
    .expect("the entry closes");
    assert_eq!(format!("{new:?}"), format!("{old:?}"));
    let unchosen = PeriodCloseInputs {
        selections: &[],
        ..chosen
    };
    assert_eq!(
        babylon_material_circuit::close_material_period_with_inputs(
            &catalog,
            &first.state,
            &unchosen
        )
        .err(),
        Some(MaterialCircuitError::CompanyPortfolioSelection)
    );
}
