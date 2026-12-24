use super::ProductionValueAgainstPrice;
use crate::national_economy::{Holder, ProfitFromAbroad, ValueOpening, World};
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart, UsDependency};
use babylon_material_circuit::{
    AccountId, CashTransferPurpose, FinalDemandPrincipalId, MoneyLocation, MoneyPosting,
    MoneyTransferPurpose, MoneyTransferReceipt, SiteId,
};
use babylon_tick::value_accounts::{ValueAccountsError, ValueAgainstPricePage};
use babylon_tick::value_price::LabourAndMoney;
use std::collections::{BTreeMap, BTreeSet};

fn member(hours: u64, money: i128) -> LabourAndMoney {
    LabourAndMoney {
        micro_hours: hours * 1_000_000,
        money_micros: money * 1_000_000,
    }
}

fn site(key: u8) -> SiteId {
    SiteId::from_bytes([key; 32])
}

fn home(key: u8) -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([key; 32])
}

/// Two US workplaces and one US home, and a workplace and a home in Mexico.
fn page() -> ValueAgainstPricePage {
    ValueAgainstPricePage {
        melt: None,
        workplaces: BTreeMap::from([
            (site(1), member(100, 3_000)),
            (site(2), member(50, 2_000)),
            (site(3), member(300, 1_000)),
        ]),
        homes: BTreeMap::from([(home(1), member(50, 0)), (home(2), member(100, 0))]),
    }
}

fn opening() -> ValueOpening {
    let mexico = Some(EconomicLocation::Foreign(ForeignCounterpart::Mexico));
    ValueOpening {
        terms: BTreeMap::new(),
        countries: BTreeMap::from([
            (AccountId::Site(site(1)), None),
            (AccountId::Site(site(2)), None),
            (AccountId::Site(site(3)), mexico),
            (AccountId::Household(home(1)), None),
            (AccountId::Household(home(2)), mexico),
        ]),
        holders: BTreeMap::from([
            (ForeignCounterpart::Mexico, Holder::RulersOnACut),
            (ForeignCounterpart::China, Holder::OwnOwners),
        ]),
        people: BTreeMap::from([(None, 100), (mexico, 40)]),
    }
}

/// A payout of profit from a workplace to a household.
fn payout(from: u8, to: u8, dollars: i128) -> MoneyTransferReceipt {
    let posting = |account, dollars: i128| MoneyPosting {
        location: MoneyLocation::Cash(account),
        delta: Currency::from_micro_units(dollars * 1_000_000),
    };
    MoneyTransferReceipt {
        purpose: MoneyTransferPurpose::Cash(CashTransferPurpose::OwnershipDistribution),
        debit: posting(AccountId::Site(site(from)), -dollars),
        credit: posting(AccountId::Household(home(to)), dollars),
    }
}

/// Counties stand together as the United States, every other country stands alone, and profit paid inside one country
/// crosses no border.
#[test]
fn counties_are_one_country_and_the_world_makes_one_rate() {
    let payouts = [payout(3, 1, 200), payout(1, 1, 700)];
    let read = ProductionValueAgainstPrice::by_place(&page(), &payouts, &opening())
        .expect("the accounts add up");
    let row = |at: usize| {
        let row = &read.places[at];
        (
            row.opened_held_by,
            row.workplace_micro_hours / 1_000_000,
            row.home_micro_hours / 1_000_000,
            row.money_micro_units / 1_000_000,
            row.profit_from_abroad_micro_units / 1_000_000,
            row.profit_drawn_micro_units / 1_000_000,
            row.people,
        )
    };
    assert_eq!(read.places.len(), 2);
    assert_eq!(read.places[0].place, None);
    let (own, cut) = (Some(Holder::OwnOwners), Some(Holder::RulersOnACut));
    assert_eq!(row(0), (own, 150, 50, 5_000, 200, 200, 100));
    assert_eq!(row(1), (cut, 300, 100, 1_000, -200, 0, 40));
    let melt = read.melt().expect("hours were worked and money earned");
    assert_eq!(melt.money_micros, 6_000 * 1_000_000);
    assert_eq!(melt.micro_hours, 600 * 1_000_000);
}

/// At ten dollars an hour the US gave 200 hours for 500, and Mexico 400 for 100; what one gets the other gives.
#[test]
fn what_one_country_gets_in_labour_the_others_give() {
    let read = ProductionValueAgainstPrice::by_place(&page(), &[], &opening())
        .expect("the accounts add up");
    let rows = read.sides().expect("the rate stands");
    let hours: Vec<_> = rows
        .iter()
        .map(|(_, sides)| {
            let hour = 6_000 * 1_000_000 * 1_000_000;
            (sides.a / hour, sides.b / hour)
        })
        .collect();
    assert_eq!(hours, [(200, 500), (400, 100)]);
}

/// A dependency is held by the United States, so it stands in no world of its own.
#[test]
fn a_dependency_stands_in_no_world() {
    let mut opening = opening();
    let guam = EconomicLocation::Dependency(UsDependency::Guam);
    opening
        .countries
        .insert(AccountId::Site(site(3)), Some(guam));
    let read =
        ProductionValueAgainstPrice::by_place(&page(), &[], &opening).expect("the accounts add up");
    let worlds = read.worlds(&BTreeSet::new()).expect("the sums stand");
    assert!(read.places.iter().any(|row| row.place == Some(guam)));
    assert!(worlds.iter().all(|(place, _)| *place != Some(guam)));
}

/// The owners of the US and of China draw 200 and 1 from Mexico, whose own draw 0.1 a person from the US. That is the
/// line, so the US is of the first world and China, at 0.01, is a rival. Mexico leaves the third world when its people
/// hold it, and the line stays where it was.
#[test]
fn the_books_say_which_world_a_country_is_in() {
    let (mexico, china) = (
        Some(EconomicLocation::Foreign(ForeignCounterpart::Mexico)),
        Some(EconomicLocation::Foreign(ForeignCounterpart::China)),
    );
    let mut opening = opening();
    opening
        .countries
        .insert(AccountId::Household(home(3)), china);
    opening.people.insert(china, 100);
    let payouts = [payout(3, 1, 200), payout(3, 3, 1), payout(1, 2, 4)];
    let read = ProductionValueAgainstPrice::by_place(&page(), &payouts, &opening)
        .expect("the accounts add up");
    let worlds = |away: &[ForeignCounterpart]| {
        let away = away.iter().copied().collect();
        BTreeMap::from_iter(read.worlds(&away).expect("the sums stand"))
    };
    let opened = worlds(&[]);
    assert_eq!(opened[&None], World::First);
    assert_eq!(opened[&china], World::Rival);
    assert_eq!(opened[&mexico], World::Third);
    let later = worlds(&[ForeignCounterpart::Mexico]);
    assert_eq!(later[&None], World::First);
    assert_eq!(later[&china], World::Rival);
    assert_eq!(later[&mexico], World::BrokenAway);
}

/// Turn 49 of a test game on 24 December 2026, two regions gone: the rule gives the Director's split of 28 November.
#[test]
fn the_books_of_turn_49_give_the_approved_split() {
    let drawn = |micros, people| ProfitFromAbroad { micros, people };
    let line = drawn(663_374_364, 5_531_513_381);
    for (country, micros, people, world) in [
        ("United States", 36_805_103_000, 335_170_006, World::First),
        ("Canada", 847_645_024, 40_089_865, World::First),
        ("Japan", 856_858_557, 124_834_911, World::First),
        ("European Union", 2_312_596_751, 454_164_856, World::First),
        ("rest of Europe", 1_077_983_346, 152_843_511, World::First),
        ("China", 46_067_664, 1_431_729_205, World::Rival),
        ("Russia", 0, 146_086_468, World::Rival),
    ] {
        let read = World::read(Holder::OwnOwners, drawn(micros, people), line);
        assert_eq!(read, world, "{country}");
    }
    assert_eq!(World::read(Holder::OwnOwners, line, line), World::Rival);
    assert!(drawn(u64::MAX, 1).above(drawn(1, u64::MAX)));
}

/// An account the opening does not place is a fault, never a missing row.
#[test]
fn an_unplaced_workplace_refuses_the_accounts() {
    let mut opening = opening();
    let account = AccountId::Site(site(1));
    opening.countries.remove(&account);
    assert_eq!(
        ProductionValueAgainstPrice::by_place(&page(), &[], &opening),
        Err(ValueAccountsError::Unplaced(account))
    );
}
