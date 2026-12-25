use super::super::book::{Book, Decided, Door, DoorAt, Group, Landlord, StrikeEnd, Tenancy, Terms};
use super::super::waiting::{AfterTerms, Waiting};
use super::{LoanTerms, Loans, Owners, LATE_STEPS, REDEEM_STEPS};
use crate::{
    AccountId, CompanyId, FinalDemandPrincipalId, HousingPayment, HousingPaymentKind,
    OrganizationAccountId,
};
use std::collections::BTreeMap;

const DOLLAR: i128 = 1_000_000;
const OWNERS: FinalDemandPrincipalId = FinalDemandPrincipalId::from_bytes([1; 32]);
const RICH: FinalDemandPrincipalId = FinalDemandPrincipalId::from_bytes([2; 32]);
const LANDLORD: OrganizationAccountId = OrganizationAccountId::from_bytes([3; 32]);
const STRIKE: OrganizationAccountId = OrganizationAccountId::from_bytes([4; 32]);
const BANK: CompanyId = CompanyId::from_bytes([5; 32]);
const PRICE: i128 = 100_000 * DOLLAR;

/// 1,000 owners who each owe $90,000 on a $100,000 home and pay $800 a period, and one landlord with 100 homes and
/// $1,000,000 past what it keeps in hand. Nobody is out of work.
fn book() -> Book {
    Book {
        terms: Terms {
            removals: 50,
            rent_share_bps: 5_000,
            catch_up_bps: 0,
            strike_cut_bps: 1_000,
            court_periods: 3,
            lender_periods: 3,
            meeting_homes: 12,
            officer_hours: 4,
            neighbor_hours: 2,
            after: AfterTerms::default(),
        },
        groups: vec![Group {
            principal: OWNERS,
            households: 1_000,
            owned: 1_000,
            unhoused: 0,
            waiting: Waiting::default(),
            out_of_work: (0, 1_000),
            wages: i128::from(u64::MAX),
            money: 0,
        }],
        landlords: vec![Landlord {
            account: LANDLORD,
            strike_account: STRIKE,
            lender: None,
            owners: vec![(RICH, 1)],
            homes: 100,
            asking: 800 * DOLLAR,
            sitting: 800 * DOLLAR,
            floor: 200 * DOLLAR,
            mortgage: 0,
            reserve: 0,
            missed: 0,
            receiver: false,
            strike_periods: 0,
            decided: Decided::default(),
            tenants: vec![Tenancy::default()],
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
        owners: Owners {
            terms: LoanTerms {
                rate: 3_000_000,
                late_periods: 5,
                redeem_periods: 7,
                long_redeem_periods: 13,
                mostly_owed_bps: 6_667,
            },
            price: PRICE,
            lender: Some(BANK),
            loans: vec![Loans {
                group: 0,
                square: 1_000,
                owed: 90_000_000 * DOLLAR,
                borrowed: 100_000_000 * DOLLAR,
                payment: 800 * DOLLAR,
                soonest: 200,
                latest: 200,
                ..Loans::default()
            }],
        },
        door: None,
        taking_in: 0,
    }
}

/// One period with `purse` dollars in the group's hands and `landlord` in the landlord's.
fn period(book: &mut Book, purse: i128, landlord: i128) -> Vec<HousingPayment> {
    let cash = BTreeMap::from([
        (AccountId::Household(OWNERS), purse * DOLLAR),
        (AccountId::Household(RICH), 0),
        (AccountId::Organization(LANDLORD), landlord * DOLLAR),
        (AccountId::Organization(STRIKE), 0),
        (AccountId::Company(BANK), 0),
    ]);
    let homes = everywhere(book);
    let payments = book
        .open(|account| cash.get(&account).copied())
        .expect("the period opens");
    book.close(|_| Some(1_000)).expect("the period closes");
    assert_eq!(everywhere(book), homes, "no home is made or lost");
    payments
}

/// Every home of the place: lived in by its owner, a landlord's, or a lender's.
fn everywhere(book: &Book) -> u64 {
    book.groups.iter().map(|row| row.owned).sum::<u64>()
        + book.landlords.iter().map(|row| row.homes).sum::<u64>()
        + book.owners.unsold()
}

fn paid(payments: &[HousingPayment], kind: HousingPaymentKind) -> i128 {
    payments
        .iter()
        .filter(|row| row.kind == kind)
        .map(|row| row.amount.micro_units() / DOLLAR)
        .sum()
}

#[test]
fn a_payment_is_interest_first_and_the_rest_comes_off_the_loan() {
    let mut book = book();
    let payments = period(&mut book, 5_000_000, 0);
    assert_eq!(
        paid(&payments, HousingPaymentKind::HomeLoanInterest),
        270_000
    );
    assert_eq!(
        paid(&payments, HousingPaymentKind::HomeLoanPrincipal),
        530_000
    );
    let loans = &book.owners.loans[0];
    assert_eq!(loans.square, 1_000);
    assert_eq!(loans.owed, 89_470_000 * DOLLAR);
}

#[test]
fn a_home_is_lost_only_after_every_step_of_the_law() {
    let mut book = book();
    // The group has nothing at all, so nobody pays from the first period on.
    let mut seen = Vec::new();
    for at in 1..=14 {
        period(&mut book, 0, 0);
        let loans = &book.owners.loans[0];
        seen.push((at, loans.behind(), loans.foreclosed, loans.put_out));
        if at <= LATE_STEPS as u64 {
            assert_eq!(loans.behind(), 1_000, "period {at}: late or given notice");
        }
    }
    let first = |pick: fn(&(u64, u64, u64, u64)) -> bool| {
        seen.iter().find(|row| pick(row)).expect("a period").0
    };
    assert_eq!(
        first(|row| row.2 > 0),
        7,
        "five periods late, one of notice, then the sale"
    );
    assert_eq!(
        first(|row| row.3 > 0),
        14,
        "seven periods to buy it back, then the officers"
    );
    assert_eq!(
        book.owners.loans[0].put_out, 50,
        "as many as the officers have hands for"
    );
    assert_eq!(book.owners.unsold(), 50);
    assert_eq!(book.groups[0].unhoused, 50);
}

#[test]
fn an_owner_who_has_paid_much_of_the_loan_gets_the_longer_time() {
    let mut book = book();
    book.owners.loans[0].borrowed = 200_000_000 * DOLLAR;
    for _ in 1..=19 {
        period(&mut book, 0, 0);
        assert_eq!(book.owners.loans[0].put_out, 0);
    }
    period(&mut book, 0, 0);
    assert_eq!(
        book.owners.loans[0].put_out, 50,
        "thirteen periods instead of seven"
    );
    assert_eq!(REDEEM_STEPS, 13);
}

#[test]
fn whoever_finds_the_money_again_pays_all_they_missed() {
    let mut book = book();
    period(&mut book, 0, 0);
    assert_eq!(book.owners.loans[0].late[0], 1_000);
    book.terms.catch_up_bps = 10_000;
    let payments = period(&mut book, 5_000_000, 0);
    let all = paid(&payments, HousingPaymentKind::HomeLoanInterest)
        + paid(&payments, HousingPaymentKind::HomeLoanPrincipal);
    assert_eq!(all, 1_600_000);
    assert_eq!(book.owners.loans[0].square, 1_000);
}

#[test]
fn people_at_the_door_keep_their_neighbours_home_and_the_order_is_asked_for_again() {
    let mut book = book();
    for _ in 1..=13 {
        period(&mut book, 0, 0);
    }
    book.door = Some(Door {
        at: DoorAt::Lender,
        hours: 24,
    });
    period(&mut book, 0, 0);
    let loans = &book.owners.loans[0];
    assert_eq!(loans.put_out, 46);
    assert_eq!(loans.redeeming[0], 4, "four orders lapse");
    book.door = Some(Door {
        at: DoorAt::Landlord(0),
        hours: 24,
    });
    period(&mut book, 0, 0);
    assert_eq!(
        book.owners.loans[0].put_out, 50,
        "a landlord's door shields nobody from a lender"
    );
}

#[test]
fn a_landlord_that_buys_pays_the_lender_first_and_the_last_owner_the_rest() {
    let mut book = book();
    for _ in 1..=14 {
        period(&mut book, 0, 0);
    }
    book.landlords[0].decided.buys = true;
    let payments = period(&mut book, 0, 1_050_000);
    assert_eq!(book.landlords[0].bought, 10);
    assert_eq!(
        book.owners.stood_unsold(),
        40,
        "fifty stood at the opening, and the officers' new ones do not count yet"
    );
    assert_eq!(book.landlords[0].homes, 110);
    let to = |payee: AccountId| -> i128 {
        payments
            .iter()
            .filter(|row| row.kind == HousingPaymentKind::HomePurchase && row.payee == payee)
            .map(|row| row.amount.micro_units() / DOLLAR)
            .sum()
    };
    assert_eq!(to(AccountId::Company(BANK)), 900_000);
    assert_eq!(to(AccountId::Household(OWNERS)), 100_000);
    assert_eq!(paid(&payments, HousingPaymentKind::RentTake), 50_000);
}

#[test]
fn loans_end_one_after_another_and_leave_nothing_owed() {
    let mut book = book();
    let loans = &mut book.owners.loans[0];
    loans.soonest = 1;
    loans.latest = 10;
    // Ten hundreds of homes with one to ten payments left, at no interest.
    book.owners.terms.rate = 0;
    book.owners.loans[0].owed = 800 * DOLLAR * 100 * 55;
    for at in 1..=10 {
        period(&mut book, 5_000_000, 0);
        assert_eq!(book.owners.loans[0].paid_off, 100, "period {at}");
        assert_eq!(
            book.owners.loans[0].owed,
            800 * DOLLAR * 100 * (1..=10 - at).sum::<i128>()
        );
    }
    assert_eq!(book.owners.loans[0].paying(), 0);
    assert_eq!(book.groups[0].owned, 1_000, "the homes are theirs");
}

#[test]
fn what_a_group_has_in_its_homes_follows_the_price_and_the_age_of_each_loan() {
    let mut book = book();
    let owners = &mut book.owners;
    owners.terms.rate = 0;
    let loans = &mut owners.loans[0];
    // Ten hundreds of homes with one to ten payments of $20,000 left.
    (loans.soonest, loans.latest, loans.payment) = (1, 10, 20_000 * DOLLAR);
    loans.owed = 20_000 * DOLLAR * 100 * 55;
    let stake = owners.stake(0, 1_200).expect("stake");
    assert_eq!(
        (stake.paid_off, stake.square, stake.behind),
        (200, 1_000, 0)
    );
    assert_eq!(stake.under_water, 500, "six payments or more pass $100,000");
    // $80,000 down to nothing, a hundred homes each, and 200 homes owned outright.
    assert_eq!(stake.equity, (200_000 * 100 + 100_000 * 200) * DOLLAR);
    owners.price /= 2;
    let fallen = owners.stake(0, 1_200).expect("stake");
    assert_eq!(fallen.under_water, 800);
    assert_eq!(fallen.equity, (40_000 * 100 + 50_000 * 200) * DOLLAR);
}

#[test]
fn owners_who_are_organized_come_to_the_door() {
    let mut book = book();
    for _ in 1..=13 {
        period(&mut book, 0, 0);
    }
    book.owners.organize(12);
    assert_eq!(book.owners.loans[0].committee, 12);
    book.door = Some(Door {
        at: DoorAt::Lender,
        hours: 11,
    });
    period(&mut book, 0, 0);
    // Eleven hours and twelve homes at two hours each outnumber four officers' hours at seven doors.
    assert_eq!(book.owners.loans[0].stopped, 7);
}
