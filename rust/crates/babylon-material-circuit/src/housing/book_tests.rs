use super::{self as book, Book, Decided, Group, Landlord, Owners, StrikeEnd, Tenancy, Terms};
use crate::housing::waiting::{AfterTerms, Waiting};
use crate::{
    AccountId, CompanyId, FinalDemandPrincipalId, HousingPayment, HousingPaymentKind,
    OrganizationAccountId,
};
use std::collections::BTreeMap;

const DOLLAR: i128 = 1_000_000;
const TENANTS: FinalDemandPrincipalId = FinalDemandPrincipalId::from_bytes([1; 32]);
const OWNERS: FinalDemandPrincipalId = FinalDemandPrincipalId::from_bytes([2; 32]);
const LANDLORD: OrganizationAccountId = OrganizationAccountId::from_bytes([3; 32]);
const STRIKE: OrganizationAccountId = OrganizationAccountId::from_bytes([4; 32]);
const BANK: CompanyId = CompanyId::from_bytes([5; 32]);

/// One landlord with 100 homes, 90 let to one group of 300 households at $800, a mortgage of $57,600 and one
/// period of it in hand.
fn book() -> Book {
    Book {
        terms: Terms {
            removals: 3,
            rent_share_bps: 5_000,
            catch_up_bps: 5_000,
            strike_cut_bps: 1_000,
            court_periods: 3,
            lender_periods: 3,
            meeting_homes: 12,
            officer_hours: 4,
            neighbor_hours: 2,
            after: AfterTerms::default(),
        },
        groups: vec![Group {
            principal: TENANTS,
            households: 300,
            owned: 210,
            unhoused: 0,
            waiting: Waiting::default(),
            out_of_work: (0, 750),
            wages: i128::from(u64::MAX),
            money: 0,
        }],
        landlords: vec![Landlord {
            account: LANDLORD,
            strike_account: STRIKE,
            lender: Some(BANK),
            owners: vec![(OWNERS, 1)],
            homes: 100,
            asking: 820 * DOLLAR,
            sitting: 800 * DOLLAR,
            floor: 200 * DOLLAR,
            mortgage: 57_600 * DOLLAR,
            reserve: 57_600 * DOLLAR,
            missed: 0,
            receiver: false,
            strike_periods: 0,
            decided: Decided::default(),
            tenants: vec![Tenancy {
                group: 0,
                homes: 90,
                ..Tenancy::default()
            }],
            cash: 0,
            collected: 0,
            taken: 0,
            new_filings: 0,
            new_orders: 0,
            evicted: 0,
            turned_away: 0,
            stood_empty: 0,
            bought: 0,
            closed_bps: 0,
            open_empty: 0,
            strike_end: StrikeEnd::None,
        }],
        owners: Owners::default(),
        door: None,
        taking_in: 0,
    }
}

/// The accounts beside the book, moved by the payments as the close would move them.
struct Money(BTreeMap<AccountId, i128>);

impl Money {
    fn of(tenants: i128) -> Self {
        Self(BTreeMap::from([
            (AccountId::Household(TENANTS), tenants * DOLLAR),
            (AccountId::Household(OWNERS), 0),
            (AccountId::Organization(LANDLORD), 57_600 * DOLLAR),
            (AccountId::Organization(STRIKE), 0),
            (AccountId::Company(BANK), 0),
        ]))
    }

    fn open(&mut self, book: &mut Book) -> Vec<HousingPayment> {
        let opened = self.0.clone();
        let rows = book
            .open(|account| opened.get(&account).copied())
            .expect("the homes open");
        for pair in rows.windows(2) {
            assert!(pair[0].key() < pair[1].key(), "the rows are canonical");
        }
        for row in &rows {
            let amount = row.amount.micro_units();
            assert!(amount > 0);
            for (account, delta) in [(row.payer, -amount), (row.payee, amount)] {
                let held = self.0.get_mut(&account).expect("a known account");
                *held += delta;
                assert!(*held >= 0, "{account:?} pays more than it has");
            }
        }
        for landlord in &book.landlords {
            assert_eq!(
                self.0[&AccountId::Organization(landlord.account)],
                landlord.cash
            );
            assert_eq!(
                self.0[&AccountId::Organization(landlord.strike_account)],
                landlord.held()
            );
        }
        rows
    }

    fn period(&mut self, book: &mut Book) -> Vec<HousingPayment> {
        let rows = self.open(book);
        let households = book.groups[0].households;
        book.close(|_| Some(households)).expect("the homes close");
        rows
    }

    fn at(&self, account: AccountId) -> i128 {
        self.0[&account] / DOLLAR
    }
}

#[test]
fn a_whole_period_of_rent_goes_to_the_lender_and_the_owner() {
    let (mut book, mut money) = (book(), Money::of(3_000_000));
    money.period(&mut book);
    assert_eq!(money.at(AccountId::Household(TENANTS)), 3_000_000 - 72_000);
    assert_eq!(money.at(AccountId::Company(BANK)), 57_600);
    assert_eq!(money.at(AccountId::Household(OWNERS)), 14_400);
    assert_eq!(book.landlords[0].behind(), 0);
    assert_eq!(book.landlords[0].stood_empty, 10);
}

#[test]
fn a_household_behind_is_filed_on_then_ordered_out_then_cleared() {
    let (mut book, mut money) = (book(), Money::of(3_000_000));
    // One in ten of the group is out of work, and nobody catches up.
    book.groups[0].out_of_work = (75, 750);
    book.terms.catch_up_bps = 0;
    money.period(&mut book);
    assert_eq!(book.landlords[0].tenants[0].late, 9);
    assert_eq!(book.landlords[0].owed(), 9 * 800 * DOLLAR);
    // The landlord's rule files at the end of the period.
    book.landlords[0].decided.files = true;
    money.period(&mut book);
    let row = book.landlords[0].tenants[0];
    // Who still owes after the demand has a case.
    assert_eq!((row.late, row.filed, row.ordered), (0, 9, 0));
    assert_eq!(row.owed_filed, 9 * 1_600 * DOLLAR);
    assert_eq!(book.landlords[0].new_filings, 9);
    money.period(&mut book);
    let row = book.landlords[0].tenants[0];
    assert_eq!((row.late, row.filed, row.ordered), (0, 0, 9));
    assert_eq!(row.owed_ordered, 9 * 2_400 * DOLLAR);
    assert_eq!(book.landlords[0].new_orders, 9);
    money.period(&mut book);
    // The officers clear three homes a period, however many orders wait.
    let row = book.landlords[0].tenants[0];
    assert_eq!((row.evicted, row.ordered, row.homes), (3, 6, 87));
    assert_eq!(row.owed_ordered, 6 * 3_200 * DOLLAR);
    assert_eq!(book.groups[0].unhoused, 3);
}

#[test]
fn a_household_that_pays_on_the_demand_is_never_filed_on() {
    let (mut book, mut money) = (book(), Money::of(3_000_000));
    book.groups[0].out_of_work = (75, 750);
    money.period(&mut book);
    assert_eq!(book.landlords[0].tenants[0].late, 9);
    book.landlords[0].decided.files = true;
    // Half of the nine have money again and pay; the rest have a case, and nobody who fell behind since does.
    money.period(&mut book);
    let row = book.landlords[0].tenants[0];
    let filed = row.filed;
    assert!((4..=5).contains(&filed), "{filed}");
    assert_eq!(book.landlords[0].new_filings, filed);
    assert!(row.late > 0);
}

#[test]
fn a_household_that_has_money_again_pays_all_it_owes() {
    let (mut book, mut money) = (book(), Money::of(3_000_000));
    book.groups[0].out_of_work = (75, 750);
    money.period(&mut book);
    book.groups[0].out_of_work = (0, 750);
    book.terms.catch_up_bps = 10_000;
    let rows = money.period(&mut book);
    assert_eq!(rows[0].amount.micro_units(), (90 + 9) * 800 * DOLLAR);
    assert_eq!(book.landlords[0].owed(), 0);
}

#[test]
fn an_empty_purse_pays_no_rent_it_does_not_have() {
    let (mut book, mut money) = (book(), Money::of(240_000));
    // Three households in ten rent: half their part of the group's money is $36,000, the rent of 45 homes.
    money.period(&mut book);
    assert_eq!(book.landlords[0].tenants[0].late, 45);
    assert_eq!(money.at(AccountId::Household(TENANTS)), 204_000);
}

#[test]
fn a_rent_strike_breaks_a_landlord_that_cannot_meet_its_mortgage() {
    let (mut book, mut money) = (book(), Money::of(3_000_000));
    let landlord = &mut book.landlords[0];
    landlord.organize(40);
    landlord.call_strike();
    assert_eq!(landlord.striking(), 40);
    money.period(&mut book);
    assert_eq!(book.landlords[0].held(), 40 * 800 * DOLLAR);
    // $40,000 came in and $57,600 went out.
    assert_eq!(book.landlords[0].cash, 40_000 * DOLLAR);
    // Its rule sees that it cannot pay its lender again and gives way.
    book.landlords[0].decided.gives_way = true;
    let before = money.at(AccountId::Household(TENANTS));
    money.period(&mut book);
    let landlord = &book.landlords[0];
    assert_eq!(landlord.strike_end, StrikeEnd::Won);
    assert_eq!(landlord.sitting, 720 * DOLLAR);
    assert_eq!((landlord.striking(), landlord.held()), (0, 0));
    // A tenth of what they held came back, and all 90 paid the lower rent.
    assert_eq!(
        before - money.at(AccountId::Household(TENANTS)),
        90 * 720 - 3_200
    );
}

#[test]
fn a_rent_strike_the_landlord_outlasts_is_lost_in_court() {
    let (mut book, mut money) = (book(), Money::of(3_000_000));
    book.landlords[0].organize(10);
    book.landlords[0].call_strike();
    for period in 1..=3 {
        money.period(&mut book);
        assert_eq!(book.landlords[0].held(), period * 8_000 * DOLLAR);
    }
    money.period(&mut book);
    assert_eq!(book.landlords[0].strike_end, StrikeEnd::Lost);
    assert_eq!(book.landlords[0].held(), 0);
    assert_eq!(book.landlords[0].tenants[0].committee, 10);
}

#[test]
fn a_household_without_a_home_takes_an_empty_one_it_can_pay_for() {
    let (mut book, mut money) = (book(), Money::of(3_000_000));
    book.groups[0].owned = 205;
    book.groups[0].unhoused = 5;
    book.groups[0].waiting.arrive(5);
    money.period(&mut book);
    assert_eq!(book.groups[0].unhoused, 0);
    assert_eq!(book.landlords[0].tenants[0].homes, 95);
    // The mean rent of the let homes took in five at the asking rent.
    assert_eq!(
        book.landlords[0].sitting,
        (90 * 800 + 5 * 820) * DOLLAR / 95
    );
    // With nothing empty, the next is turned away.
    book.landlords[0].homes = 95;
    book.groups[0].unhoused = 1;
    book.groups[0].waiting.arrive(1);
    book.groups[0].owned = 204;
    money.period(&mut book);
    assert_eq!(book.landlords[0].turned_away, 1);
    assert_eq!(book.groups[0].unhoused, 1);
}

/// Two groups live with one landlord, and only the first has people who look for a home.
#[test]
fn nobody_s_rent_changes_because_someone_else_moved_in() {
    let mut book = book();
    let second = FinalDemandPrincipalId::from_bytes([77; 32]);
    let mut other = book.groups[0];
    other.principal = second;
    book.groups[0].owned = 235;
    book.groups[0].unhoused = 5;
    book.groups[0].waiting.arrive(5);
    other.owned = 270;
    book.groups.push(other);
    book.landlords[0].tenants[0].homes = 60;
    book.landlords[0].tenants.push(Tenancy {
        group: 1,
        homes: 30,
        ..Tenancy::default()
    });
    let rows = book
        .open(|_| Some(3_000_000 * DOLLAR))
        .expect("the period opens");
    let paid = |principal| -> i128 {
        rows.iter()
            .filter(|row| {
                row.kind == HousingPaymentKind::Rent && row.payer == AccountId::Household(principal)
            })
            .map(|row| row.amount.micro_units())
            .sum()
    };
    assert_eq!(book.landlords[0].tenants[0].moved_in, 5);
    assert_eq!(paid(TENANTS), (60 * 800 + 5 * 820) * DOLLAR);
    assert_eq!(paid(second), 30 * 800 * DOLLAR);
    assert_eq!(
        book.landlords[0].sitting,
        (90 * 800 + 5 * 820) * DOLLAR / 95
    );
}

#[test]
fn three_missed_payments_put_the_lender_in_charge_of_the_rents() {
    let (mut book, mut money) = (book(), Money::of(0));
    *money
        .0
        .get_mut(&AccountId::Organization(LANDLORD))
        .expect("the landlord") = 0;
    for missed in 1..=3 {
        money.period(&mut book);
        assert_eq!(book.landlords[0].missed, missed);
        assert_eq!(book.landlords[0].receiver, missed == 3, "{missed}");
    }
    *money
        .0
        .get_mut(&AccountId::Household(TENANTS))
        .expect("tenants") = 9_000_000 * DOLLAR;
    book.groups[0].out_of_work = (0, 750);
    money.period(&mut book);
    assert_eq!(book.landlords[0].cash, 0);
    assert_eq!(money.at(AccountId::Household(OWNERS)), 0);
}

#[test]
fn homes_follow_their_households() {
    let (mut book, mut money) = (book(), Money::of(3_000_000));
    money.open(&mut book);
    book.close(|_| Some(280)).expect("the homes close");
    let rented = book.rented(0);
    assert_eq!(book.groups[0].owned + rented, 280);
    assert_eq!(rented, 84);
    money.open(&mut book);
    book.close(|_| Some(284)).expect("the homes close");
    assert_eq!(book.groups[0].unhoused, 4);
}

#[test]
fn shares_add_up_and_never_pass_their_weight() {
    assert_eq!(book::apportion(10, &[1, 1, 1]), vec![1, 1, 1]);
    assert_eq!(book::apportion(2, &[1, 1, 1]), vec![1, 1, 0]);
    assert_eq!(book::apportion(0, &[5, 5]), vec![0, 0]);
    assert_eq!(book::apportion(7, &[10, 0, 4]), vec![5, 0, 2]);
}

#[test]
fn those_without_work_fall_behind_by_the_part_of_the_groups_money_that_is_wages() {
    // A tenth of the group's people are out of work; its money is $4,000 a household.
    let behind = |wages: i128| {
        let mut book = book();
        book.groups[0].out_of_work = (75, 750);
        book.groups[0].wages = wages * DOLLAR;
        Money::of(1_200_000).open(&mut book);
        book.landlords[0].tenants[0].late
    };
    assert_eq!(behind(1_200_000), 9, "it lives on wages alone");
    assert_eq!(behind(600_000), 4, "half of its money is relief");
    assert_eq!(behind(0), 0, "it lives on pensions");
}
