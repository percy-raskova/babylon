use super::{Book, Group, Kind, Payments, Terms};
use crate::{AccountId, FinalDemandPrincipalId, MaterialCircuitError, SiteId};
use std::collections::BTreeMap;

const DOLLAR: i128 = 1_000_000;
const POOR: FinalDemandPrincipalId = FinalDemandPrincipalId::from_bytes([1; 32]);
const PAID: FinalDemandPrincipalId = FinalDemandPrincipalId::from_bytes([2; 32]);
const RUNNERS: FinalDemandPrincipalId = FinalDemandPrincipalId::from_bytes([3; 32]);
const SUPPLIER: FinalDemandPrincipalId = FinalDemandPrincipalId::from_bytes([4; 32]);
const SHOP: SiteId = SiteId::from_bytes([5; 32]);

fn group(principal: FinalDemandPrincipalId, homes: u64, short: i128, spends: i128) -> Group {
    Group {
        principal,
        homes,
        short: short * DOLLAR,
        spends: spends * DOLLAR,
        jailed: 0,
        spent: 0,
        earned: 0,
        took: 0,
        robbed: 0,
    }
}

/// Ten homes that go $`short` short and thirty that spend $400 on drugs.
fn street(short: i128) -> Book {
    Book {
        terms: Terms {
            sellers_bps: 5_000,
            runners_bps: 2_500,
            selling_bps: 10_000,
            taken_bps: 2_000,
            shops_bps: 1_000,
        },
        groups: vec![group(POOR, 10, short, 0), group(PAID, 30, 0, 400)],
        runners: RUNNERS,
        supplier: SUPPLIER,
        shops: vec![(SHOP, 1)],
        jailed: Vec::new(),
        to_runners: 0,
        to_supplier: 0,
        from_shops: 0,
    }
}

fn money() -> BTreeMap<AccountId, i128> {
    BTreeMap::from([
        (AccountId::Household(POOR), 100 * DOLLAR),
        (AccountId::Household(PAID), 5_000 * DOLLAR),
        (AccountId::Household(RUNNERS), 0),
        (AccountId::Household(SUPPLIER), 0),
        (AccountId::Site(SHOP), 1_000 * DOLLAR),
    ])
}

/// Close the street over `money`, move its payments and answer what each account gained.
fn play(book: &mut Book, money: &BTreeMap<AccountId, i128>) -> BTreeMap<AccountId, i128> {
    let payments: Payments = book
        .close(|account| money.get(&account).copied())
        .expect("the street closes");
    let mut after = money.clone();
    for ((_, payer, payee), amount) in payments {
        assert!(amount > 0 && payer != payee);
        *after.get_mut(&payer).expect("a known payer") -= amount;
        *after.get_mut(&payee).expect("a known payee") += amount;
    }
    assert!(after.values().all(|cash| *cash >= 0), "{after:?}");
    assert_eq!(after.values().sum::<i128>(), money.values().sum::<i128>());
    after
        .into_iter()
        .map(|(account, cash)| (account, (cash - money[&account]) / DOLLAR))
        .collect()
}

#[test]
fn people_who_lack_little_sell_only_as_much_as_covers_it() {
    let mut book = street(80);
    let gained = play(&mut book, &money());
    // $160 of drugs: half to the sellers, a quarter to the runners, a quarter outside. Nothing is taken.
    assert_eq!(gained[&AccountId::Household(PAID)], -160);
    assert_eq!(gained[&AccountId::Household(POOR)], 80);
    assert_eq!(gained[&AccountId::Household(RUNNERS)], 40);
    assert_eq!(gained[&AccountId::Household(SUPPLIER)], 40);
    assert_eq!(book.groups[0].took + book.from_shops, 0);
}

#[test]
fn selling_never_makes_up_for_all_that_people_lack() {
    let mut book = street(80);
    book.terms.selling_bps = 4_000;
    play(&mut book, &money());
    // Four tenths of the $80 is sold, though buyers have more; a fifth of the $48 left is taken, and $38.40 is gone
    // without.
    assert_eq!(book.groups[0].earned, 32 * DOLLAR);
    assert_eq!(book.groups[1].spent, 64 * DOLLAR);
    assert_eq!(book.groups[0].took, 9_600_000);
}

#[test]
fn selling_has_room_for_what_buyers_spend_and_a_part_of_the_rest_is_taken() {
    let mut book = street(700);
    let gained = play(&mut book, &money());
    // Buyers' $400 leaves the sellers $200 of their $700. A fifth of the $500 left is taken: $10 from the shop, and
    // $90 from the forty homes, $22.50 of it from their own neighbours, which stays in the group.
    assert_eq!(book.groups[0].earned, 200 * DOLLAR);
    assert_eq!(book.groups[0].took, 100 * DOLLAR);
    assert_eq!(book.from_shops, 10 * DOLLAR);
    assert_eq!(book.groups[0].robbed, 22_500_000);
    assert_eq!(book.groups[1].robbed, 67_500_000);
    assert_eq!(gained[&AccountId::Site(SHOP)], -10);
    assert_eq!(gained[&AccountId::Household(PAID)], -467);
    assert_eq!(gained[&AccountId::Household(POOR)], 277);
}

#[test]
fn a_street_where_nobody_goes_short_is_quiet() {
    let mut book = street(0);
    let gained = play(&mut book, &money());
    assert!(gained.values().all(|dollars| *dollars == 0));
    assert_eq!(book.groups[1].spent, 0);
}

#[test]
fn relief_shrinks_the_street_dollar_for_dollar() {
    let (mut more, mut less) = (street(700), street(600));
    play(&mut more, &money());
    play(&mut less, &money());
    assert_eq!(more.groups[0].took - less.groups[0].took, 20 * DOLLAR);
}

#[test]
fn nobody_pays_more_than_they_have() {
    let mut money = money();
    money.insert(AccountId::Household(PAID), 50 * DOLLAR);
    money.insert(AccountId::Site(SHOP), 3 * DOLLAR);
    let mut book = street(700);
    let gained = play(&mut book, &money);
    assert_eq!(book.groups[1].spent, 50 * DOLLAR);
    assert_eq!(book.from_shops, 3 * DOLLAR);
    assert_eq!(gained[&AccountId::Site(SHOP)], -3);
}

#[test]
fn every_micro_unit_is_paid_to_someone() {
    let mut book = street(1);
    book.groups[0].short = 333_333;
    book.groups[1].spends = 777_777;
    book.groups
        .push(group(FinalDemandPrincipalId::from_bytes([6; 32]), 7, 0, 0));
    book.groups[2].short = 100_001;
    book.groups[2].spends = 1_000_003;
    let mut money = money();
    money.insert(AccountId::Household(book.groups[2].principal), 2 * DOLLAR);
    play(&mut book, &money);
    let spent: i128 = book.groups.iter().map(|row| row.spent).sum();
    let earned: i128 = book.groups.iter().map(|row| row.earned).sum();
    assert_eq!(spent, earned + book.to_runners + book.to_supplier);
    let robbed: i128 = book.groups.iter().map(|row| row.robbed).sum();
    let took: i128 = book.groups.iter().map(|row| row.took).sum();
    assert_eq!(took, robbed + book.from_shops);
}

#[test]
fn a_book_out_of_range_is_refused() {
    let refused = |change: fn(&mut Book)| {
        let mut book = street(700);
        change(&mut book);
        book.close(|account| money().get(&account).copied()).err()
    };
    let broken = Some(MaterialCircuitError::StreetInvariant);
    assert_eq!(refused(|book| book.terms.sellers_bps = 0), broken);
    assert_eq!(refused(|book| book.terms.runners_bps = 5_001), broken);
    assert_eq!(refused(|book| book.terms.selling_bps = 10_001), broken);
    assert_eq!(refused(|book| book.terms.taken_bps = 10_001), broken);
    assert_eq!(refused(|book| book.groups[0].short = -1), broken);
    assert_eq!(refused(|book| book.supplier = RUNNERS), broken);
    assert_eq!(
        refused(|book| book.shops[0].0 = SiteId::from_bytes([9; 32])),
        broken
    );
}

#[test]
fn a_sale_and_a_theft_between_the_same_two_are_two_payments() {
    let mut book = street(700);
    let money = money();
    let payments = book
        .close(|account| money.get(&account).copied())
        .expect("the street closes");
    let between = |kind| payments[&(kind, AccountId::Household(PAID), AccountId::Household(POOR))];
    assert_eq!(between(Kind::Sale), 200 * DOLLAR);
    assert_eq!(between(Kind::Theft), 67_500_000);
}

/// What the people in jail would have brought home is lost: first what they would have sold, then what they would have
/// taken. Nobody sells it for them.
#[test]
fn what_people_in_jail_would_have_brought_home_is_lost() {
    let mut free = street(80);
    play(&mut free, &money());
    let mut inside = street(80);
    inside.groups[0].jailed = 30 * DOLLAR;
    play(&mut inside, &money());
    assert_eq!(inside.groups[0].earned, free.groups[0].earned - 30 * DOLLAR);
    // $30 more is lacked, and a fifth of what is lacked is taken.
    assert_eq!(inside.groups[0].took, 6 * DOLLAR);
    inside = street(80);
    inside.groups[0].jailed = 90 * DOLLAR;
    play(&mut inside, &money());
    assert_eq!(inside.groups[0].earned, 0);
    assert_eq!(inside.groups[0].took, 6 * DOLLAR, "$16 less $10");
}

#[test]
fn a_street_closes_the_same_way_twice_and_never_on_top_of_itself() {
    let cash = money();
    let balance = |id| cash.get(&id).copied();
    let (mut once, mut again) = (street(700), street(700));
    let payments = once.close(balance).expect("valid accounts");
    assert_eq!(again.close(balance), Ok(payments));
    assert_eq!(once, again);
    assert_eq!(
        once.close(balance),
        Err(MaterialCircuitError::StreetInvariant)
    );
}

#[test]
fn neither_the_same_purse_twice_nor_an_unknown_payee_can_settle() {
    let broken = Err(MaterialCircuitError::StreetInvariant);
    let mut cash = money();
    let mut book = street(700);
    book.groups.push(book.groups[0]);
    assert_eq!(book.close(|id| cash.get(&id).copied()), broken);
    book = street(700);
    book.shops.push(book.shops[0]);
    assert_eq!(book.close(|id| cash.get(&id).copied()), broken);
    book = street(700);
    cash.remove(&AccountId::Household(SUPPLIER));
    assert_eq!(book.close(|id| cash.get(&id).copied()), broken);
    cash.insert(AccountId::Household(SUPPLIER), -1);
    assert_eq!(book.close(|id| cash.get(&id).copied()), broken);
    book = street(700);
    book.groups[0].short = i128::MAX;
    assert_eq!(
        book.close(|_| Some(0)),
        Err(MaterialCircuitError::Arithmetic)
    );
}

#[test]
fn two_one_micro_payments_preserve_the_sellers_cap_and_supplier_share() {
    let mut book = street(0);
    book.groups[0].short = 1;
    book.groups[0].spends = 1;
    book.groups[1].spends = 1;
    book.close(|_| Some(1)).expect("each buyer pays one");
    assert_eq!(book.groups[0].earned, 1);
    assert_eq!(book.to_supplier, 1);
}

#[test]
fn two_one_micro_losses_do_not_cover_the_first_need_twice() {
    let mut book = street(0);
    book.terms.shops_bps = 0;
    book.terms.taken_bps = 10_000;
    for group in &mut book.groups {
        group.homes = 1;
        group.short = 1;
        group.spends = 0;
    }
    book.close(|_| Some(1)).expect("one from each home");
    assert_eq!(book.groups[0].took, 1);
    assert_eq!(book.groups[1].took, 1);
}

#[test]
fn rounding_across_small_purses_conserves_every_claim() {
    for first in 0..=8 {
        for second in 0..=8 {
            for lacking in 0..=20 {
                let mut book = street(0);
                book.groups[0].short = lacking;
                book.groups[0].spends = first;
                book.groups[1].short = 3;
                book.groups[1].spends = second;
                book.terms.taken_bps = 10_000;
                let payments = book.close(|_| Some(20)).expect("covered payments");
                let closed = &book;
                let sale: i128 = closed.groups.iter().map(|g| g.spent).sum();
                let earned: i128 = closed.groups.iter().map(|g| g.earned).sum();
                let taken: i128 = closed.groups.iter().map(|g| g.took).sum();
                let robbed: i128 = closed.groups.iter().map(|g| g.robbed).sum();
                assert_eq!(earned, i128::midpoint(first, second).min(lacking + 3));
                assert_eq!(sale, earned + closed.to_runners + closed.to_supplier);
                assert_eq!(closed.to_runners, sale / 4);
                assert_eq!(taken, robbed + closed.from_shops);
                for group in &closed.groups {
                    assert!(group.earned + group.took <= group.short);
                    assert!(group.spent + group.robbed <= 20);
                }
                assert!(payments.iter().all(|((_, a, b), n)| a != b && *n > 0));
            }
        }
    }
}
