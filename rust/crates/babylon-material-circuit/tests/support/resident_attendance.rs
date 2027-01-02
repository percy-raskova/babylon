//! Actual handling proves resident payroll and mixed compensation cost attribution.
use babylon_material_circuit::AccountId;
use babylon_material_circuit::CashAccount;
use babylon_material_circuit::CircuitAccounting;
use babylon_material_circuit::EmploymentTerms;
use babylon_material_circuit::FinalDemandPrincipal;
use babylon_material_circuit::FinalDemandPrincipalId;
use babylon_material_circuit::HistoricalCostBook;
use babylon_material_circuit::LaborCompensation;
use babylon_material_circuit::MaterialCatalog;
use babylon_material_circuit::MaterialCircuitState;
use babylon_material_circuit::MaterialPurchase;
use babylon_material_circuit::MemberLaborCapacityRow;
use babylon_material_circuit::MonetaryBook;
use babylon_material_circuit::StaffingMemberId;

fn member(key: u8) -> StaffingMemberId {
    StaffingMemberId::from_bytes([key; 32])
}
fn other_household() -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([77; 32])
}

fn mixed(second: LaborCompensation) -> (MaterialCatalog, MaterialCircuitState) {
    let (catalog, mut state) = crate::opening();
    state.final_demand_principals.push(FinalDemandPrincipal {
        id: other_household(),
        location: "county:26099"
            .parse()
            .expect("the authored literal parses as the declared type"),
    });
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        unreachable!()
    };
    let mut snapshot = economy.book.snapshot();
    snapshot.accounts.push(CashAccount {
        id: AccountId::Household(other_household()),
        cash: crate::money(0),
    });
    economy.book =
        MonetaryBook::from_snapshot(snapshot).expect("the snapshot admits the derived value");
    economy.costs = HistoricalCostBook::open(
        &economy.book,
        economy.costs.snapshot().stocks,
        vec![],
        vec![],
        vec![],
    )
    .expect("the fixture opens the authored source");
    economy.employment = vec![
        EmploymentTerms {
            member_id: member(1),
            site_id: crate::store(),
            unit_id: crate::hours(),
            payee: crate::household(),
            compensation: LaborCompensation::Wage(crate::money(1)),
        },
        EmploymentTerms {
            member_id: member(2),
            site_id: crate::store(),
            unit_id: crate::hours(),
            payee: other_household(),
            compensation: second,
        },
    ];
    economy.member_labor = vec![
        MemberLaborCapacityRow {
            member_id: member(1),
            period: 1,
            available_hours: 2,
        },
        MemberLaborCapacityRow {
            member_id: member(2),
            period: 1,
            available_hours: 2,
        },
    ];
    (catalog, state)
}

#[test]
fn two_resident_payees_receive_only_their_own_funded_attendance() {
    let (catalog, state) = mixed(LaborCompensation::Wage(crate::money(2)));
    let closed = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the authored material state advances one period");
    assert_eq!(
        closed
            .wage_accruals
            .iter()
            .map(|r| r.amount.micro_units())
            .collect::<Vec<_>>(),
        [2, 4]
    );
    assert_eq!(
        crate::book(&closed.state)
            .cash(AccountId::Household(crate::household()))
            .expect("the fixture book holds the payer account"),
        crate::money(18)
    );
    assert_eq!(
        crate::book(&closed.state)
            .cash(AccountId::Household(other_household()))
            .expect("the fixture book holds the payer account"),
        crate::money(4)
    );
    assert_eq!(
        crate::book(&closed.state)
            .cash(AccountId::Site(crate::store()))
            .expect("the fixture book holds the payer account"),
        crate::money(2)
    );
    assert_eq!(closed.member_labor_use.len(), 2);
    assert_eq!(
        crate::book(&closed.state)
            .total_cash_and_reserves()
            .expect("the fixture book totals without overflow"),
        crate::money(24)
    );
}

/// The existing store employs residents of two counties. Work goes to the store,
/// wages go home, and paid idle time contributes no work to either county.
#[test]
fn one_macomb_hour_of_work_reaches_wayne_and_both_paid_hours_go_home() {
    use babylon_material_circuit::{MoneyLocation, MoneyTransferPurpose};

    let (catalog, opening) = mixed(LaborCompensation::Wage(crate::money(2)));
    let (state, _) = babylon_material_circuit::admit_material_purchase(
        &catalog,
        &opening,
        MaterialPurchase::LocalFinalDemand(crate::retail()),
        crate::money(4),
    )
    .expect("the Wayne household orders two units");
    let closed = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the staffed store delivers the order");
    let [site] = closed.labor_use.as_slice() else {
        panic!("only the store employs workers");
    };
    let store = catalog
        .merchants
        .iter()
        .find(|m| m.site_id == site.site_id)
        .expect("retailer");
    assert_eq!(store.location, "county:26163".parse().expect("Wayne"));
    assert_eq!(closed.local_fulfillments[0].quantity, 2);
    assert_eq!(closed.member_labor_use.len(), 2);
    let attendance = |id| {
        let row = closed
            .member_labor_use
            .iter()
            .find(|r| r.member_id == id)
            .expect("member");
        row.validate().expect("hours and wages balance");
        assert_eq!(row.site_id, site.site_id);
        assert_eq!(
            (row.attended_hours, row.handling_hours, row.idle_hours),
            (2, 1, 1)
        );
        row
    };
    let local = attendance(member(1));
    let away = attendance(member(2));
    assert_eq!(
        (local.payee, away.payee),
        (crate::household(), other_household())
    );
    for endpoint in [&opening, &closed.state] {
        let home = |payee| {
            endpoint
                .final_demand_principals
                .iter()
                .find(|p| p.id == payee)
                .expect("resident household")
                .location
        };
        assert_eq!(home(local.payee), store.location);
        assert_eq!(home(away.payee), "county:26099".parse().expect("Macomb"));
    }

    // Compare the resident's work with the employer's use net of local work.
    let incoming = site
        .used_hours
        .checked_sub(local.handling_hours)
        .expect("local hours fit");
    assert_eq!(incoming, away.handling_hours);
    assert_eq!(site.paid_idle_hours, local.idle_hours + away.idle_hours);
    assert_eq!(site.funded_hours, site.used_hours + site.paid_idle_hours);
    assert_eq!(site.funded_hours, 4);

    let employer = AccountId::Site(site.site_id);
    let resident = AccountId::Household(away.payee);
    let wage = closed
        .wage_accruals
        .iter()
        .find(|r| r.payee == resident)
        .expect("Macomb wage");
    assert_eq!(wage.employer, employer);
    assert_eq!(wage.obligated_hours, away.attended_hours);
    assert_eq!(wage.amount, crate::money(4));
    assert_eq!(wage.amount, away.accrued_wages);
    let payment = closed
        .money_transfers
        .iter()
        .find(|t| t.purpose == MoneyTransferPurpose::WagePayment(wage.shift))
        .expect("the Macomb shift is paid");
    assert_eq!(
        payment.debit.location,
        MoneyLocation::PayrollReserve(wage.shift)
    );
    assert_eq!(payment.credit.location, MoneyLocation::Cash(resident));
    assert_eq!(payment.credit.delta, wage.amount);
    assert_eq!(payment.debit.delta, crate::money(-4));
    let cash = crate::book(&closed.state);
    assert_eq!(cash.cash(resident).expect("Macomb"), crate::money(4));
    assert_eq!(
        cash.cash(AccountId::Household(local.payee)).expect("Wayne"),
        crate::money(10)
    );
    assert_eq!(cash.cash(employer).expect("store"), crate::money(10));
    assert_eq!(cash.total_cash_and_reserves(), Ok(crate::money(24)));
}

#[test]
fn owner_and_family_hours_do_real_work_without_wages_or_ownership_claims() {
    for mode in [
        LaborCompensation::WorkingOwner,
        LaborCompensation::UnpaidFamily,
    ] {
        let (catalog, opening) = mixed(mode);
        let (state, _) = babylon_material_circuit::admit_material_purchase(
            &catalog,
            &opening,
            MaterialPurchase::LocalFinalDemand(crate::retail()),
            crate::money(4),
        )
        .expect("the fixture admits the authored purchase");
        let closed = babylon_material_circuit::advance_material_circuit(&catalog, &state)
            .expect("the authored material state advances one period");
        assert_eq!(closed.local_fulfillments[0].quantity, 2);
        assert_eq!(closed.wage_accruals.len(), 1);
        assert_eq!(closed.wage_accruals[0].amount, crate::money(2));
        let account = closed
            .income
            .iter()
            .find(|r| r.account == AccountId::Site(crate::store()))
            .expect("the fixture holds the searched element");
        assert_eq!(account.statement.handling_expense, crate::money(1));
        assert_eq!(account.statement.idle_labor_expense, crate::money(1));
        assert_eq!(closed.member_labor_use[0].handling_hours, 1);
        assert_eq!(closed.member_labor_use[1].handling_hours, 1);
        assert_eq!(closed.member_labor_use[1].accrued_wages, crate::money(0));
        assert_eq!(
            crate::book(&closed.state)
                .cash(AccountId::Household(other_household()))
                .expect("the fixture book holds the payer account"),
            crate::money(0)
        );
        assert_eq!(closed.labor_use[0].non_wage_hours, 2);
        assert_eq!(closed.labor_use[0].unpaid_idle_hours, 1);
    }
}

#[test]
fn conflicting_member_hours_refuse_before_payroll_or_goods_change() {
    let (catalog, mut state) = mixed(LaborCompensation::WorkingOwner);
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        unreachable!()
    };
    economy.member_labor[1].available_hours += 1;
    let original = state.clone();
    assert!(babylon_material_circuit::advance_material_circuit(&catalog, &state).is_err());
    assert_eq!(state, original);
}
