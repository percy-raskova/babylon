use super::super::book::{Book, Decided, Group, Landlord, StrikeEnd, Tenancy, Terms};
use super::super::owners::Owners;
use super::{AfterTerms, Waiting, SAVE_STEPS, SPREAD_AT, WAIT_STEPS};
use crate::{AccountId, FinalDemandPrincipalId, OrganizationAccountId};

const DOLLAR: i128 = 1_000_000;
const TENANTS: FinalDemandPrincipalId = FinalDemandPrincipalId::from_bytes([1; 32]);
const OWNERS: FinalDemandPrincipalId = FinalDemandPrincipalId::from_bytes([2; 32]);
const LANDLORD: OrganizationAccountId = OrganizationAccountId::from_bytes([3; 32]);
const STRIKE: OrganizationAccountId = OrganizationAccountId::from_bytes([4; 32]);

/// 10,000 households paid wages, 4,000 of them renting from one landlord with 4,200 homes at $800, half of its
/// homes closed to a record.
fn book() -> Book {
    Book {
        terms: Terms {
            removals: 100,
            rent_share_bps: 5_000,
            catch_up_bps: 5_000,
            strike_cut_bps: 1_000,
            court_periods: 3,
            lender_periods: 3,
            meeting_homes: 12,
            officer_hours: 4,
            neighbor_hours: 2,
            after: AfterTerms {
                record_periods: 91,
                moves_bps: 0,
                beds: 40,
                shelter_bps: 300,
                host_hours: 10,
                spread_bps: [0; SPREAD_AT.len()],
            },
        },
        groups: vec![Group {
            principal: TENANTS,
            households: 10_000,
            owned: 6_000,
            unhoused: 0,
            waiting: Waiting::default(),
            out_of_work: (0, 10_000),
            wages: i128::from(u64::MAX),
            money: 0,
        }],
        landlords: vec![Landlord {
            account: LANDLORD,
            strike_account: STRIKE,
            lender: None,
            owners: vec![(OWNERS, 1)],
            homes: 4_200,
            asking: 800 * DOLLAR,
            sitting: 800 * DOLLAR,
            floor: 200 * DOLLAR,
            mortgage: 0,
            reserve: 0,
            missed: 0,
            receiver: false,
            strike_periods: 0,
            decided: Decided::default(),
            tenants: vec![Tenancy {
                group: 0,
                homes: 4_000,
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
            closed_bps: 5_000,
            open_empty: 100,
            strike_end: StrikeEnd::None,
        }],
        owners: Owners::default(),
        door: None,
        taking_in: 0,
    }
}

/// One period with `money` dollars in the hands of each of the group's households.
fn period(book: &mut Book, money: i128) {
    let households = book.groups[0].households;
    book.open(|account| match account {
        AccountId::Household(TENANTS) => Some(money * i128::from(households) * DOLLAR),
        _ => Some(0),
    })
    .expect("the period opens");
    book.close(|_| Some(households)).expect("the period closes");
    let group = &book.groups[0];
    assert_eq!(group.waiting.all(), group.unhoused);
    let landlord = &book.landlords[0];
    assert!(landlord.open_empty <= landlord.empty());
    assert!(landlord.empty() - landlord.open_empty <= landlord.homes - landlord.open_homes());
}

/// The officers clear `count` homes as the next period closes.
fn order_out(book: &mut Book, count: u64) {
    let row = &mut book.landlords[0].tenants[0];
    row.ordered = count;
    row.owed_ordered = i128::from(count) * 1_600 * DOLLAR;
}

/// A book whose officers have just put 100 households out.
fn put_out() -> Book {
    let mut book = book();
    // Nobody has money again before the officers come.
    book.terms.catch_up_bps = 0;
    order_out(&mut book, 100);
    period(&mut book, 6_000);
    assert_eq!(book.groups[0].unhoused, 100);
    book.terms.catch_up_bps = 5_000;
    book
}

#[test]
fn a_household_put_out_finds_money_then_saves_then_rents() {
    let mut book = put_out();
    let waiting = book.groups[0].waiting;
    assert_eq!((waiting.broke(), waiting.record), (100, 100));
    // Half have money again; none has saved yet.
    period(&mut book, 6_000);
    assert_eq!(book.groups[0].waiting.saving, [50, 0]);
    assert_eq!(book.groups[0].unhoused, 100);
    // Two rents are within half of a period's money, so one period of saving is enough.
    period(&mut book, 6_000);
    assert_eq!(book.groups[0].waiting.housed, 50);
    assert_eq!(book.groups[0].unhoused, 50);
    assert_eq!(book.groups[0].waiting.record, 98, "the record goes along");
}

#[test]
fn a_poorer_household_saves_a_period_longer() {
    let mut book = put_out();
    for _ in 0..2 {
        period(&mut book, 2_000);
        assert_eq!(book.groups[0].unhoused, 100);
    }
    period(&mut book, 2_000);
    assert_eq!(book.groups[0].waiting.housed, 50);
}

#[test]
fn nobody_without_work_has_money_again() {
    let mut book = put_out();
    book.groups[0].out_of_work = (10_000, 10_000);
    book.terms.catch_up_bps = 10_000;
    period(&mut book, 6_000);
    assert_eq!(book.groups[0].waiting.broke(), 100);
    // A group that lives on pensions loses nothing with its work.
    book.groups[0].wages = 0;
    period(&mut book, 6_000);
    assert_eq!(book.groups[0].waiting.broke(), 0);
}

#[test]
fn a_record_closes_half_the_homes_until_other_tenants_move() {
    let mut book = put_out();
    book.landlords[0].open_empty = 100;
    book.terms.catch_up_bps = 10_000;
    // As many empty homes are closed to a record as there are closed homes to stand empty.
    book.landlords[0].homes = 3_930;
    book.landlords[0].open_empty = 10;
    period(&mut book, 6_000);
    period(&mut book, 6_000);
    let waiting = book.groups[0].waiting;
    assert_eq!((waiting.housed, waiting.refused), (10, 90));
    assert_eq!(book.landlords[0].empty(), 20);
    // Others move: some leave a home that is open to a record and take one that is not.
    book.terms.after.moves_bps = 10_000;
    period(&mut book, 6_000);
    assert_eq!(book.groups[0].waiting.housed, 10);
    // Ten homes stand empty now, and a little under half of the others' homes are open.
    period(&mut book, 6_000);
    assert_eq!(book.groups[0].waiting.housed, 4);
}

#[test]
fn a_wait_is_counted_to_a_year_and_those_who_waited_longest_go_first() {
    let mut book = put_out();
    book.groups[0].out_of_work = (10_000, 10_000);
    for periods in 1..WAIT_STEPS {
        assert_eq!(book.groups[0].waiting.a_year(), 0, "{periods}");
        period(&mut book, 6_000);
    }
    assert_eq!(book.groups[0].waiting.a_year(), 100);
    // Half of the 20 pay up before the officers come.
    order_out(&mut book, 20);
    period(&mut book, 6_000);
    let mut waiting = book.groups[0].waiting;
    assert_eq!((waiting.a_year(), waiting.since[0]), (100, 10));
    waiting.leave(30);
    assert_eq!((waiting.a_year(), waiting.since[0]), (70, 10));
}

#[test]
fn shelters_fill_and_the_rest_are_outside() {
    let mut book = put_out();
    book.groups[0].out_of_work = (10_000, 10_000);
    book.terms.after.shelter_bps = 2_000;
    let place = |book: &Book| {
        let waiting = book.groups[0].waiting;
        (waiting.with_others(), waiting.shelter, waiting.outside)
    };
    assert_eq!(place(&book), (97, 3, 0));
    period(&mut book, 6_000);
    assert_eq!(place(&book), (78, 22, 0));
    period(&mut book, 6_000);
    assert_eq!(place(&book), (63, 37, 0));
    period(&mut book, 6_000);
    assert_eq!(place(&book), (51, 40, 9));
}

#[test]
fn members_take_in_those_outside_then_those_in_shelters() {
    let mut book = put_out();
    book.groups[0].out_of_work = (10_000, 10_000);
    book.terms.after.shelter_bps = 0;
    book.groups[0].waiting.shelter = 30;
    book.groups[0].waiting.outside = 4;
    book.taking_in = 95;
    period(&mut book, 6_000);
    let waiting = book.groups[0].waiting;
    assert_eq!(
        (waiting.hosted, waiting.shelter, waiting.outside),
        (9, 25, 0)
    );
    assert_eq!(book.taking_in, 0, "the hours are spent once");
    // They leave with a home like anyone else.
    let mut waiting = waiting;
    waiting.leave(100);
    assert_eq!((waiting.hosted, waiting.all()), (0, 0));
}

#[test]
fn members_take_in_households_that_found_no_home_in_the_period() {
    // Half of those without a home find one in the period, so half of the households taken in before they looked
    // would be gone at its close, and half of the members' hours with them.
    let mut book = put_out();
    book.terms.after.shelter_bps = 0;
    let waiting = &mut book.groups[0].waiting;
    waiting.shelter = waiting.all();
    waiting.saving[SAVE_STEPS - 1] = waiting.all() / 2;
    book.taking_in = 4 * book.terms.after.host_hours;
    period(&mut book, 6_000);
    let waiting = book.groups[0].waiting;
    assert!(waiting.housed > 0, "{waiting:?}");
    assert_eq!(waiting.hosted, 4, "{waiting:?}");
}

#[test]
fn pay_that_does_not_carry_the_rent_keeps_a_household_out() {
    let terms = AfterTerms {
        spread_bps: [0, 100, 400, 1_000, 3_000, 6_000, 9_000],
        ..AfterTerms::default()
    };
    assert_eq!(terms.priced_out(4_000, 800, 10_000), 100);
    assert_eq!(terms.priced_out(3_555, 800, 10_000), 250);
    assert_eq!(terms.priced_out(100, 800, 10_000), 9_000);
    assert_eq!(terms.priced_out(0, 800, 10_000), 10_000);
    // Without wages everybody has the same, and a group half on wages has half the spread.
    assert_eq!(terms.priced_out(1_600, 800, 0), 0);
    assert_eq!(terms.priced_out(1_599, 800, 0), 10_000);
    assert_eq!(terms.priced_out(1_600, 800, 5_000), 3_000);

    let mut book = put_out();
    book.terms.after.spread_bps = [1_000; SPREAD_AT.len()];
    book.terms.catch_up_bps = 10_000;
    period(&mut book, 2_000);
    assert_eq!(book.groups[0].waiting.unable(), 10);
    for _ in 0..3 {
        period(&mut book, 2_000);
    }
    assert_eq!(book.groups[0].unhoused, 10);
    // Once pay covers a rent they look like anyone else.
    book.terms.after.spread_bps = [0; SPREAD_AT.len()];
    for _ in 0..3 {
        period(&mut book, 2_000);
    }
    assert_eq!(book.groups[0].unhoused, 0);
}

#[test]
fn those_who_leave_the_place_leave_the_wait() {
    let mut book = put_out();
    book.groups[0].out_of_work = (10_000, 10_000);
    book.open(|account| match account {
        AccountId::Household(TENANTS) => Some(60_000_000 * DOLLAR),
        _ => Some(0),
    })
    .expect("the period opens");
    book.close(|_| Some(9_960)).expect("the period closes");
    assert_eq!(book.groups[0].unhoused, 60);
    assert_eq!(book.groups[0].waiting.all(), 60);
}

#[test]
fn the_parts_of_a_wait_never_pass_the_whole() {
    let mut waiting = Waiting::default();
    waiting.since[3] = 7;
    waiting.saving = [2, 3];
    waiting.shelter = 4;
    waiting.price_out(5_000);
    assert_eq!((waiting.looking(), waiting.unable()), (4, 3));
    assert!(waiting.sound());
    waiting.price_out(0);
    assert_eq!((waiting.looking(), waiting.unable()), (7, 0));
    assert_eq!(waiting.saving.len(), SAVE_STEPS);
}

#[test]
fn a_won_strike_opens_the_landlords_homes_to_anyone() {
    let mut book = book();
    let landlord = &mut book.landlords[0];
    landlord.organize(40);
    landlord.call_strike();
    period(&mut book, 6_000);
    assert_eq!(book.landlords[0].closed_bps, 5_000);
    book.landlords[0].decided.gives_way = true;
    period(&mut book, 6_000);
    let landlord = &book.landlords[0];
    assert_eq!(landlord.strike_end, StrikeEnd::Won);
    assert_eq!((landlord.closed_bps, landlord.open_empty), (0, 200));
}
