use super::{ValueAccountsError, ValueReceipts};
use crate::value_accounts;
use crate::value_price::LabourAndMoney;
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, FinalDemandPrincipalId, HouseholdTimeReceipt, IncomeReceipt, IncomeStatement,
    LaborCompensation, MemberLaborUseReceipt, ShiftId, SiteId, StaffingMemberId, TradeTerms,
    UnitId, WageAccrualReceipt,
};

pub(crate) const HOUR: u64 = 1_000_000;

pub(crate) fn money(micros: i128) -> Currency {
    Currency::from_micro_units(micros)
}

pub(crate) fn site(key: u8) -> SiteId {
    SiteId::from_bytes([key; 32])
}

pub(crate) fn home(key: u8) -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([key; 32])
}

/// A member who made for 30 hours, handled for 5, kept machines for 3 and set them up for 2, and stood idle for 10.
pub(crate) fn day(key: u8) -> MemberLaborUseReceipt {
    MemberLaborUseReceipt {
        member_id: StaffingMemberId::from_bytes([key; 32]),
        site_id: site(key),
        unit_id: UnitId::from_bytes([9; 32]),
        payee: home(key),
        compensation: LaborCompensation::Wage(money(10)),
        period: 1,
        available_hours: 50,
        planned_hours: 50,
        unplanned_hours: 0,
        attended_hours: 50,
        unattended_hours: 0,
        production_hours: 30,
        handling_hours: 5,
        maintenance_hours: 3,
        installation_hours: 2,
        idle_hours: 10,
        accrued_wages: money(500),
        production_wages: money(300),
        handling_wages: money(50),
        maintenance_wages: money(30),
        installation_wages: money(20),
        idle_wages: money(100),
    }
}

pub(crate) fn wage(key: u8) -> WageAccrualReceipt {
    WageAccrualReceipt {
        shift: ShiftId::from_bytes([key; 32]),
        employer: AccountId::Site(site(key)),
        payee: AccountId::Household(home(key)),
        period: 1,
        obligated_hours: 50,
        amount: money(500),
    }
}

pub(crate) fn unpaid(key: u8, hours: u64) -> HouseholdTimeReceipt {
    HouseholdTimeReceipt {
        principal_id: home(key),
        period: 1,
        labor_unit_id: UnitId::from_bytes([9; 32]),
        endowment_hours: 200,
        attended_hours: 50,
        protected_hours: 20,
        protected_unresolved_hours: 0,
        unpaid_requested_hours: hours,
        unpaid_allocated_hours: hours,
        unpaid_unresolved_hours: 0,
        contribution_available_hours: 130 - hours,
    }
}

/// A workplace that sold for `sold` and used up `cost`, wages and supplies and wear, in what it sold.
pub(crate) fn sold(key: u8, sold: i128, cost: i128) -> IncomeReceipt {
    let zero = money(0);
    let earned = money(sold - cost);
    IncomeReceipt {
        account: AccountId::Site(site(key)),
        period: 1,
        opening_capital: money(5_000),
        opening_retained_earnings: money(5_000),
        opening_contributed_capital: zero,
        contributions_received: zero,
        closing_contributed_capital: zero,
        distributions_paid: zero,
        statement: IncomeStatement {
            sales: money(sold),
            wage_income: zero,
            cost_of_goods_sold: money(cost),
            productive_labor_capitalized: zero,
            installation_labor_capitalized: zero,
            equipment_wear_capitalized: zero,
            idle_labor_expense: zero,
            handling_expense: zero,
            maintenance_labor_expense: zero,
            maintenance_material_expense: zero,
            freight_loss_expense: zero,
            consumption_expense: zero,
            final_demand_outlay: zero,
            unused_service_expense: zero,
            tax_income: zero,
            tax_expense: zero,
            public_transfer_income: zero,
            public_transfer_expense: zero,
            distribution_income: zero,
            gift_income: zero,
            gift_expense: zero,
            agency_observation_labor_expense: zero,
        },
        net_income: earned,
        closing_retained_earnings: money(5_000 + sold - cost),
    }
}

/// A mill, a bank and a school, each with one member, and their homes.
struct Books {
    labor_use: Vec<MemberLaborUseReceipt>,
    wages: Vec<WageAccrualReceipt>,
    income: Vec<IncomeReceipt>,
    household_time: Vec<HouseholdTimeReceipt>,
}

const MILL: u8 = 1;
const BANK: u8 = 2;
const SCHOOL: u8 = 3;

fn books() -> Books {
    let keys = [MILL, BANK, SCHOOL];
    Books {
        labor_use: keys.map(day).to_vec(),
        wages: keys.map(wage).to_vec(),
        // The mill earns 700 beside its wages of 500, the bank 100 and uses up 400.
        income: vec![
            sold(MILL, 2_000, 1_300),
            sold(BANK, 1_000, 900),
            sold(SCHOOL, 0, 500),
        ],
        household_time: vec![unpaid(MILL, 40), unpaid(BANK, 60), unpaid(SCHOOL, 20)],
    }
}

fn receipts(books: &Books) -> ValueReceipts<'_> {
    ValueReceipts {
        labor_use: &books.labor_use,
        wages: &books.wages,
        income: &books.income,
        household_time: &books.household_time,
    }
}

/// The mill makes value in every hour and the bank in none; no price pays for the school, so it stands in no account.
fn terms() -> [TradeTerms; 3] {
    [
        (MILL, Some(10_000), false),
        (BANK, Some(0), true),
        (SCHOOL, None, true),
    ]
    .map(|(key, making_bps, sells_a_service)| TradeTerms {
        making_bps,
        sells_a_service,
        pay: vec![],
        sites: vec![site(key)],
    })
}

fn member(hours: u64, money_micros: i128) -> LabourAndMoney {
    LabourAndMoney {
        micro_hours: hours * HOUR,
        money_micros,
    }
}

#[test]
fn a_workplace_gives_the_hours_it_worked_and_gets_its_wages_and_what_it_earned() {
    let page = value_accounts::read(&receipts(&books()), &terms()).expect("the books read");
    // 40 of the 50 hours were worked. The mill's cost of supplies goes on into its price and counts nowhere.
    assert_eq!(page.workplaces[&site(MILL)], member(40, 1_200));
    // The bank makes no hour, and what it used up is paid out of its share: all that it sold for.
    assert_eq!(page.workplaces[&site(BANK)], member(0, 1_000));
}

#[test]
fn homes_give_their_unpaid_hours_at_a_price_of_zero_and_a_place_without_a_price_is_left_out() {
    let page = value_accounts::read(&receipts(&books()), &terms()).expect("the books read");
    assert_eq!(page.homes[&home(BANK)], member(60, 0));
    assert_eq!(page.homes.len(), 3, "the school's worker keeps a home too");
    assert!(!page.workplaces.contains_key(&site(SCHOOL)));
    let melt = page.melt.expect("a world that works and earns");
    assert_eq!(melt.money_micros, 2_200);
    assert_eq!(melt.micro_hours, (40 + 120) * HOUR);
}

#[test]
fn what_homes_give_is_exactly_what_workplaces_get() {
    let page = value_accounts::read(&receipts(&books()), &terms()).expect("the books read");
    let melt = page.melt.expect("a world that works and earns");
    let balance = |rows: Vec<&LabourAndMoney>| {
        rows.into_iter()
            .map(|row| {
                let sides = row.sides(&melt).expect("in range");
                sides.b.cast_signed() - sides.a.cast_signed()
            })
            .sum::<i128>()
    };
    let homes = balance(page.homes.values().collect());
    assert_eq!(homes, -balance(page.workplaces.values().collect()));
    assert_eq!(
        homes / melt.money_micros.cast_signed(),
        -i128::from(120 * HOUR)
    );
}

#[test]
fn a_dearer_supply_changes_nothing_where_the_price_passes_it_on() {
    let mut dearer = books();
    dearer.income[0] = sold(MILL, 3_000, 2_300);
    let before = value_accounts::read(&receipts(&books()), &terms()).expect("the books read");
    assert_eq!(
        value_accounts::read(&receipts(&dearer), &terms()),
        Ok(before)
    );
}

#[test]
fn a_statement_that_does_not_add_up_is_refused_by_its_workplace() {
    let mut wrong = books();
    wrong.income[1].statement.cost_of_goods_sold = money(-1);
    assert_eq!(
        value_accounts::read(&receipts(&wrong), &terms()),
        Err(ValueAccountsError::Statement(site(BANK)))
    );
}
