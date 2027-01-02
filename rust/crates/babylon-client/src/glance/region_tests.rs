//! A region abroad says one number from every screen, in both views, whether it's held or free.

use std::collections::BTreeMap;

use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_persistence::national_economy::Holder;
use babylon_persistence::observer_reader::{CountyTopology, Prices};
use babylon_persistence::runtime_session::{
    AbroadPage, HomeMeasures, RegionAbroad, RegionHolder, RegionLoss, RegionStanding, WageWork,
};
use babylon_persistence::turn_graph::Flows;
use babylon_persistence::{ProductionPlaceValue, ProductionValueAgainstPrice};

use super::super::reading::tests::Turn;
use super::super::reading::{Stop, NOT_COUNTED, NOT_KNOWN};
use crate::circulation::support as payments;
use crate::classes::topology::tests as hours;
use crate::classes::topology::Topology;
use crate::turn_money::PaidFor;
use crate::turn_money::TurnMoney;

const INDIA: ForeignCounterpart = ForeignCounterpart::India;
const THERE: EconomicLocation = EconomicLocation::Foreign(INDIA);

const HOME: HomeMeasures = HomeMeasures {
    at_work: 160_000_000,
    needs_paid_micros: 0,
    went_without: 0,
    rent_hours: 0,
};

fn row(shipped_grams: u64, holder: RegionHolder, since: Option<u64>) -> RegionAbroad {
    RegionAbroad {
        region: THERE,
        shipped_grams,
        standing: RegionStanding {
            holder,
            hours_given: 100,
            hours_back: 50,
            hours_beyond: 0,
            needs_unmet_bps: 0,
            movement_hours: 0,
            helped_hours: 0,
            aid_hours: 0,
            police_hours: 10,
        },
        loss: since.map(|since| RegionLoss {
            since,
            open_grams: 9,
            home: HOME,
            cause: None,
        }),
    }
}

fn page(row: RegionAbroad) -> AbroadPage {
    AbroadPage {
        period: 3,
        home: HOME,
        wage_work: WageWork::default(),
        regions: vec![row],
    }
}

/// The hours of the world, where India's rulers live on a cut, or where it has left.
fn world(left: bool) -> CountyTopology {
    let mut whole = hours::whole();
    let everybody = &mut whole.day.everybody;
    if left {
        everybody.apart.insert(THERE);
    }
    let of = |place, holder| ProductionPlaceValue {
        place,
        opened_held_by: Some(holder),
        people: 100,
        workplace_micro_hours: 1,
        home_micro_hours: 0,
        money_micro_units: 0,
        profit_from_abroad_micro_units: 0,
        profit_drawn_micro_units: 0,
    };
    everybody.prices = Some(Prices {
        countries: ProductionValueAgainstPrice {
            places: vec![
                of(None, Holder::OwnOwners),
                of(Some(THERE), Holder::RulersOnACut),
            ],
        },
        places: BTreeMap::new(),
        ..Prices::default()
    });
    whole
}

/// What each screen says of India, the market first.
fn says(turn: &mut Turn) -> [String; 6] {
    turn.selection.pick_region(INDIA);
    assert_eq!(turn.sources().picked().words, "India");
    Stop::ALL.map(|stop| turn.sources().at(stop).words)
}

#[test]
fn a_picked_region_says_one_number_from_every_screen() {
    let mut turn = Turn::full().with_hours(Topology::Full(Box::new(world(false))));
    let held = row(3_024_512_000_000, RegionHolder::RulersOnACut, None);
    turn.abroad = Some(page(held));
    let production = turn.snapshot.production.as_mut().expect("the workplaces");
    production.sites[0].location = THERE;
    let mut money = payments::money();
    let wayne = Some(payments::place("county:26163"));
    let billion = payments::BILLION;
    money.flows = Flows::gather([
        (Some(THERE), wayne, PaidFor::Profits, 2 * billion),
        // A company with workplaces in many places is of this country too.
        (Some(THERE), None, PaidFor::Profits, billion / 4),
        (Some(THERE), Some(THERE), PaidFor::Profits, 9 * billion),
        (wayne, Some(THERE), PaidFor::Goods, 3 * billion),
    ])
    .expect("the money fits");
    turn.money = TurnMoney::read(None, Ok(money));
    // Its people gave 16,800 hours and got $4,000 of the world's $48,000, which buys them 3,048 of its 36,580 hours.
    assert_eq!(
        says(&mut turn),
        [
            "no US-owned plants",
            "sent us 3.0m tonnes",
            "1 workplace",
            "paid owners here $2.3bn",
            "held by rulers on a cut",
            "an hour buys 10 minutes",
        ]
    );
}

#[test]
fn a_free_region_says_since_when_and_sends_nothing() {
    let mut turn = Turn::full().with_hours(Topology::Full(Box::new(world(true))));
    turn.abroad = Some(page(row(0, RegionHolder::WorkingPeople, Some(44))));
    let [_, map, _, money, classes, day] = says(&mut turn);
    assert_eq!(map, "sent us nothing");
    assert_eq!(money, "paid owners here nothing");
    assert_eq!(classes, "free since period 44");
    assert_eq!(day, "its pay buys nothing here");
    // Its goods can be shut out while its rulers still hold it.
    turn.abroad = Some(page(row(0, RegionHolder::RulersOnACut, Some(44))));
    assert_eq!(says(&mut turn)[4], "shut out since period 44");
}

/// The page about the world abroad may not be kept for a turn. Everybody's hours still say who holds the region.
#[test]
fn without_the_page_everybody_s_hours_say_who_holds_it() {
    for (left, words) in [(false, "held by rulers on a cut"), (true, "free")] {
        let mut turn = Turn::full().with_hours(Topology::Full(Box::new(world(left))));
        let said = says(&mut turn);
        assert_eq!((said[1].as_str(), said[4].as_str()), (NOT_COUNTED, words));
    }
}

#[test]
fn the_own_view_knows_the_region_but_not_who_paid_whom() {
    let mut known = hours::known();
    known.everybody = world(false).day.everybody;
    let mut turn = Turn::known().with_hours(Topology::Known(Box::new(known)));
    turn.abroad = Some(page(row(230_000_000_000, RegionHolder::RulersOnACut, None)));
    let [_, map, work, money, classes, day] = says(&mut turn);
    assert_eq!(map, "sent us 230,000 tonnes");
    assert_eq!(work, "8,400 hours");
    assert_eq!(money, NOT_KNOWN);
    assert_eq!(classes, "held by rulers on a cut");
    assert_eq!(day, "an hour buys 10 minutes");
}
