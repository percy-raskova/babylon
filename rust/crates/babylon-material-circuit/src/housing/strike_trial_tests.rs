use crate::housing::book::{
    Book, Decided as LandlordDecided, Group, Landlord, StrikeEnd, Tenancy, Terms,
};
use crate::housing::owners::Owners;
use crate::housing::waiting::{AfterTerms, Waiting, SAVE_STEPS};
use crate::{
    AccountId, CompanyId, FinalDemandPrincipalId, MaterialCircuitError, OrganizationAccountId,
};
use std::collections::BTreeMap;

const DOLLAR: i128 = 1_000_000;

/// The rule of `homes.bsl`: a landlord gives way when what it has in hand no longer covers what it owes its lender
/// next.
fn decide(book: &mut Book) {
    for landlord in &mut book.landlords {
        landlord.decided.gives_way = landlord.striking() > 0 && landlord.mortgage > landlord.cash;
    }
}

/// Whether `homes` withholding beat the landlord of `book`.
fn wins(book: &Book, homes: u64) -> bool {
    let played = book.strike_wins(0, homes, &mut |book: &mut Book| {
        decide(book);
        Ok::<_, MaterialCircuitError>(())
    });
    played.expect("the strike is played out")
}

/// 48 homes, 45 of them let at $780, of which `late` are behind, a mortgage of the rent of 36 and `periods` of it in
/// hand. `unhoused` households look for a home, each with the money for one.
fn linwood(late: u64, periods: i128, unhoused: u64) -> Book {
    let mortgage = 36 * 780 * DOLLAR;
    Book {
        terms: Terms {
            removals: 3,
            rent_share_bps: 5_000,
            catch_up_bps: 5_000,
            strike_cut_bps: 1_000,
            court_periods: 3,
            lender_periods: 3,
            meeting_homes: 12,
            neighbor_hours: 1,
            officer_hours: 8,
            after: AfterTerms::default(),
        },
        groups: vec![Group {
            principal: FinalDemandPrincipalId::from_bytes([1; 32]),
            households: 500,
            owned: 455 - unhoused,
            unhoused,
            waiting: {
                let mut waiting = Waiting::default();
                waiting.since[1] = unhoused;
                waiting.saving[SAVE_STEPS - 1] = unhoused;
                waiting
            },
            out_of_work: (0, 750),
            wages: 2_000_000 * DOLLAR,
            money: 2_000_000 * DOLLAR,
        }],
        landlords: vec![Landlord {
            account: OrganizationAccountId::from_bytes([3; 32]),
            strike_account: OrganizationAccountId::from_bytes([4; 32]),
            lender: Some(CompanyId::from_bytes([5; 32])),
            owners: vec![(FinalDemandPrincipalId::from_bytes([2; 32]), 1)],
            homes: 48,
            asking: 780 * DOLLAR,
            sitting: 780 * DOLLAR,
            floor: 230 * DOLLAR,
            mortgage,
            reserve: periods.max(2) * mortgage,
            missed: 0,
            receiver: false,
            strike_periods: 0,
            decided: LandlordDecided {
                files: true,
                ..LandlordDecided::default()
            },
            tenants: vec![Tenancy {
                group: 0,
                homes: 45,
                late,
                owed_late: i128::from(late) * 780 * DOLLAR,
                ..Tenancy::default()
            }],
            cash: periods * mortgage,
            collected: 0,
            taken: 0,
            new_filings: 0,
            new_orders: 0,
            evicted: 0,
            turned_away: 0,
            stood_empty: 0,
            bought: 0,
            closed_bps: 0,
            open_empty: 3,
            strike_end: StrikeEnd::None,
        }],
        owners: Owners::default(),
        door: None,
        taking_in: 0,
    }
}

fn needs(book: &Book) -> Option<u64> {
    let count = book.committee_that_wins(0, &mut |book: &mut Book| {
        decide(book);
        Ok::<_, MaterialCircuitError>(())
    });
    count.expect("the strike is played out")
}

/// A strike of `homes` as the campaign plays it, period by period on the book itself, and how it ends.
fn played(mut book: Book, homes: u64) -> StrikeEnd {
    let household = AccountId::Household(book.groups[0].principal);
    let mut cash = BTreeMap::from([
        (household, book.groups[0].money),
        (
            AccountId::Organization(book.landlords[0].account),
            book.landlords[0].cash,
        ),
        (AccountId::Organization(book.landlords[0].strike_account), 0),
    ]);
    book.landlords[0].organize(homes);
    book.landlords[0].call_strike();
    for _ in 0..5 {
        let rows = book
            .open(|account| cash.get(&account).copied())
            .expect("it opens");
        for row in rows {
            for (account, change) in [(row.payer, -1), (row.payee, 1)] {
                *cash.entry(account).or_default() += change * row.amount.micro_units();
            }
        }
        // The tenants are paid their wages again before the next rent falls due.
        cash.insert(household, book.groups[0].money);
        book.close(|_| Some(500)).expect("it closes");
        if book.landlords[0].strike_end != StrikeEnd::None {
            return book.landlords[0].strike_end;
        }
        decide(&mut book);
    }
    StrikeEnd::None
}

#[test]
fn one_home_under_the_count_loses_in_court_and_the_count_itself_wins() {
    for (late, periods, unhoused) in [(0, 2, 0), (0, 2, 5), (2, 2, 5), (20, 2, 0), (0, 1, 5)] {
        let book = linwood(late, periods, unhoused);
        let count = needs(&book).expect("it can be beaten");
        assert_eq!(played(book.clone(), count), StrikeEnd::Won);
        assert_eq!(played(book, count - 1), StrikeEnd::Lost);
    }
}

#[test]
fn the_reserve_and_the_courts_periods_are_in_the_count() {
    // Ten homes already leave the lender short each period; the reserve carries the landlord to the court's ruling.
    let book = linwood(0, 2, 0);
    assert!(!wins(&book, 10));
    assert_eq!(needs(&book), Some(22));
    // With one period of its mortgage left, it holds out for less.
    let one = needs(&linwood(0, 1, 0)).expect("it can be beaten");
    assert!(one < 22, "{one}");
    // With more in hand than the whole strike costs it, nobody beats it before the court rules.
    assert_eq!(needs(&linwood(0, 6, 0)), None);
}

#[test]
fn homes_that_fill_during_the_strike_pay_the_landlord_longer() {
    let filled = needs(&linwood(0, 2, 5)).expect("it can be beaten");
    assert_eq!(filled, 25, "three empty homes find tenants who pay");
}

#[test]
fn a_landlord_whose_rule_never_gives_way_cannot_be_beaten() {
    let never = &mut |_: &mut Book| Ok::<_, MaterialCircuitError>(());
    assert_eq!(
        linwood(0, 2, 0)
            .committee_that_wins(0, never)
            .expect("played"),
        None
    );
}

#[test]
fn the_trial_leaves_the_book_as_it_was() {
    let book = linwood(4, 2, 5);
    let before = book.clone();
    needs(&book);
    assert_eq!(book, before);
}
