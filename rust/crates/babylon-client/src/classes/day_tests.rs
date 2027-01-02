//! Going up adds and going down opens the sum, so every level of the sheet holds the same hours.

use std::collections::{BTreeMap, BTreeSet};

use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_kernel::geography::CountyGeoid;
use babylon_persistence::national_economy::{Holder, World};
use babylon_persistence::national_household_allocation::HouseholdBudgetKey as Kind;
use babylon_persistence::observer_reader::{Day, Everybody, GroupDay, Prices};
use babylon_persistence::{ProductionPlaceValue, ProductionValueAgainstPrice};
use babylon_tick::value_price::LabourAndMoney;

use super::{Level, Row, Sheet, Sources, Whose, GROUPS_NOT_KNOWN};
use crate::class_graph::read;
use crate::classes::homes::Homes;
use crate::classes::topology::tests::{self as hours, LOWER};
use crate::classes::topology::Topology;
use crate::map::UsState;
use crate::selection::Thing;
use crate::turn_on_screen::TurnOnScreen;

const INDIA: EconomicLocation = EconomicLocation::Foreign(ForeignCounterpart::India);

fn full() -> Topology {
    Topology::Full(Box::new(hours::whole()))
}

fn sheet(topology: &Topology, county: CountyGeoid, level: Level, all: bool) -> Sheet {
    sheet_with(&Homes::default(), topology, county, level, all)
}

fn of<'a>(topology: &'a Topology, homes: &'a Homes, county: CountyGeoid) -> Sources<'a> {
    Sources {
        topology,
        standing: None,
        atlas: None,
        county,
        read: read::wayne(),
        homes,
        picked: None,
    }
}

fn sheet_with(
    homes: &Homes,
    topology: &Topology,
    county: CountyGeoid,
    level: Level,
    all: bool,
) -> Sheet {
    let sources = of(topology, homes, county);
    sources.sheet(level, all).expect("a small sum")
}

fn at_wayne(level: Level) -> Sheet {
    sheet(&full(), read::wayne(), level, false)
}

/// Pay that buys back more than the bars have room for makes the whole sheet's bars stand for more, so none is cut and
/// the hours of any two rows still compare.
#[test]
fn the_longest_row_of_a_sheet_sets_how_far_its_bars_reach() {
    let mut sheet = at_wayne(Level::County);
    let row = sheet.above.last_mut().expect("Wayne");
    let adults = row.day.adults;
    row.buys_back = Some(adults * 700);
    let short = sheet.widest();
    let row = sheet.above.last_mut().expect("Wayne");
    row.buys_back = Some(adults * 882);
    assert_eq!((short, sheet.widest()), (super::WIDEST, 882));
    let full = super::hundredths(adults * 882, adults, sheet.widest());
    assert!((full - 100.0).abs() < 0.01, "{full}");
}

fn michigan() -> Level {
    Level::State(UsState::of_county("26163").expect("Michigan"))
}

fn names(rows: &[Row]) -> Vec<&str> {
    rows.iter().map(|row| row.name.as_str()).collect()
}

fn sum(rows: &[Row]) -> Day {
    Everybody::sum(rows.iter().map(|row| &row.day)).expect("a small sum")
}

#[test]
fn every_level_is_the_sum_of_its_parts() {
    for level in [Level::Earth, Level::Country, michigan(), Level::County] {
        let sheet = at_wayne(level);
        let whole = sheet.above.last().expect("the level itself");
        assert_eq!(whole.whose, Whose::Level(level));
        assert_eq!(sum(&sheet.parts), whole.day, "{level:?}");
    }
}

#[test]
fn the_way_up_is_every_place_that_the_county_is_in() {
    let county = at_wayne(Level::County);
    assert_eq!(
        names(&county.above),
        [
            "Everybody on Earth",
            "The United States",
            "Michigan",
            "County 26163"
        ]
    );
    assert_eq!(
        names(&county.parts),
        ["The lower-paid half", "The better-paid 40%", "unread"],
        "a group that the opening gives no kind keeps its name in the books"
    );
    assert_eq!(county.parts[0].whose, Whose::Group(hours::home(LOWER)));
    let state = at_wayne(michigan());
    assert_eq!(names(&state.parts), ["County 26163", "County 26099"]);
    assert_eq!(
        names(&at_wayne(Level::Country).parts),
        ["Illinois", "Michigan"]
    );
    assert_eq!(
        names(&at_wayne(Level::Earth).parts),
        ["India", "China", "The United States"],
        "the most people first"
    );
}

/// Over the Earth what comes back is what was given, and only there.
#[test]
fn pay_buys_back_what_was_given_over_the_earth_alone() {
    let sheet = at_wayne(Level::Earth);
    let earth = &sheet.above[0];
    assert_eq!(earth.buys_back, Some(earth.day.worked()));
    let country = &sheet.parts[2];
    assert!(country.buys_back > Some(country.day.worked()));
    let india = &sheet.parts[0];
    assert!(india.buys_back < Some(india.day.worked()));
}

#[test]
fn the_small_parts_are_told_as_one_and_nothing_is_lost() {
    let mut read = hours::whole();
    let everybody = &mut read.day.everybody;
    for code in 1..=12_u64 {
        let county = hours::county(&format!("55{:03}", code * 2 - 1));
        let day = Day {
            adults: code,
            had: 300 * code,
            free: 300 * code,
            ..Day::default()
        };
        everybody.counties.insert(county, day);
    }
    let topology = Topology::Full(Box::new(read));
    let wisconsin = Level::State(UsState::of_county("55001").expect("Wisconsin"));
    let some = sheet(&topology, hours::county("55001"), wisconsin, false);
    assert_eq!(some.parts.len(), 8);
    let others = some.parts.last().expect("the others");
    assert_eq!(
        (others.name.as_str(), &others.whose),
        ("The other 5 counties", &Whose::Others)
    );
    let all = sheet(&topology, hours::county("55001"), wisconsin, true);
    assert_eq!(all.parts.len(), 12);
    assert_eq!(sum(&some.parts), sum(&all.parts));
}

/// The averages of a place are published. What one household group does with its hours isn't.
#[test]
fn the_own_view_tells_every_place_and_no_household_group() {
    let known = Topology::Known(Box::new(hours::known()));
    let county = sheet(&known, read::wayne(), Level::County, false);
    assert_eq!(county.above, at_wayne(Level::County).above);
    assert_eq!(
        (county.parts.len(), county.no_parts),
        (0, Some(GROUPS_NOT_KNOWN))
    );
    for level in [Level::Earth, Level::Country, michigan()] {
        assert_eq!(sheet(&known, read::wayne(), level, false), at_wayne(level));
    }
}

/// A household group of `adults` people that has nothing but hours left over.
pub(crate) fn at_leisure(id: u8, budget: Kind, adults: u64) -> GroupDay {
    GroupDay {
        principal: hours::home(id),
        name: format!("household-{id}"),
        budget: Some(budget),
        day: Day {
            adults,
            had: 300 * adults,
            free: 300 * adults,
            ..Day::default()
        },
    }
}

fn macomb_with(groups: Vec<GroupDay>) -> Sheet {
    let macomb = hours::county("26099");
    let homes = Homes::read_as(TurnOnScreen::at(1), macomb, Ok(groups));
    sheet_with(&homes, &full(), macomb, Level::County, false)
}

#[test]
fn any_county_opens_down_to_its_household_groups() {
    let macomb = hours::county("26099");
    let coming = sheet(&full(), macomb, Level::County, false);
    assert_eq!(coming.parts, []);
    assert!(coming.no_parts.expect("why").starts_with("Reading"));
    let read = macomb_with(vec![
        at_leisure(4, Kind::EarningLowerPaidHalf, 500),
        at_leisure(5, Kind::EarningOwner, 0),
        at_leisure(6, Kind::CollectiveResidence, 30),
    ]);
    assert_eq!(
        names(&read.parts),
        ["The lower-paid half", "Shelters and group homes"],
        "a group with nobody of 16 and over has no hours"
    );
    // The other screens know Wayne's groups alone, so a press on one of these would name nothing.
    assert!(read.parts.iter().all(|row| row.whose == Whose::Home));
}

/// The homes that began with nobody paid stand last, and the largest group of a kind takes the kind's name.
#[test]
fn homes_that_began_with_nobody_paid_stand_together_after_the_others() {
    let read = macomb_with(vec![
        at_leisure(4, Kind::NoEarnerNonowner, 900),
        at_leisure(5, Kind::EarningLowerPaidHalf, 40),
        at_leisure(6, Kind::EarningLowerPaidHalf, 500),
        at_leisure(7, Kind::NoEarnerOwner, 700),
        at_leisure(8, Kind::CollectiveResidence, 60),
    ]);
    let rows: Vec<_> = read
        .parts
        .iter()
        .map(|row| (row.name.as_str(), row.began_unpaid))
        .collect();
    assert_eq!(
        rows,
        [
            ("The lower-paid half", false),
            ("Shelters and group homes", false),
            ("Others from the lower-paid half", false),
            ("Households that started unpaid", true),
            ("Business owners who started unpaid", true),
        ]
    );
}

#[test]
fn a_group_of_a_handful_is_told_with_the_other_small_ones() {
    let crew = |id| at_leisure(id, Kind::EarningLowerPaidHalf, 5);
    let half = || at_leisure(4, Kind::EarningLowerPaidHalf, 90_000);
    let alone = macomb_with(vec![half(), crew(5)]);
    assert_eq!(
        names(&alone.parts),
        ["The lower-paid half", "Others from the lower-paid half"],
        "one of them takes no more room than a sum of one"
    );
    let two = macomb_with(vec![half(), crew(5), crew(6)]);
    assert_eq!(
        names(&two.parts),
        ["The lower-paid half", "The other 2 household groups"]
    );
    assert_eq!(two.parts[1].day.adults, 10);
}

#[test]
fn a_picked_group_shows_by_itself_however_small_it_is() {
    let mut read = hours::whole();
    read.day.groups = vec![
        at_leisure(LOWER, Kind::EarningLowerPaidHalf, 90_000),
        at_leisure(4, Kind::EarningLowerPaidHalf, 7),
        at_leisure(5, Kind::EarningLowerPaidHalf, 6),
        at_leisure(6, Kind::EarningLowerPaidHalf, 5),
    ];
    let topology = Topology::Full(Box::new(read));
    let homes = Homes::default();
    let crew = Thing::Group(hours::home(5));
    let sources = Sources {
        picked: Some(&crew),
        ..of(&topology, &homes, read::wayne())
    };
    let sheet = sources.sheet(Level::County, false).expect("a small sum");
    assert_eq!(
        names(&sheet.parts),
        [
            "The lower-paid half",
            "Others from the lower-paid half, 2",
            "The other 2 household groups"
        ]
    );
    assert_eq!(sheet.parts[2].day.adults, 12);
}

#[test]
fn a_row_says_the_hours_of_one_person() {
    let county = at_wayne(Level::County);
    let wayne = county.above.last().expect("the county");
    assert_eq!(wayne.people(), "100 people of 16 and over");
    assert_eq!(
        wayne.words(),
        "13 at work, 9 at home, 1 kept back, 7 left over, 642 not counted"
    );
    assert_eq!(wayne.exchange(), "They give 22 and their pay buys back 69");
}

#[test]
fn a_region_that_broke_away_buys_nothing_here() {
    let mut read = hours::whole();
    let everybody = std::mem::take(&mut read.day.everybody);
    read.day.everybody = Everybody::of(
        everybody.counties,
        everybody.abroad,
        BTreeSet::from([INDIA]),
    );
    let sheet = sheet(
        &Topology::Full(Box::new(read)),
        read::wayne(),
        Level::Earth,
        false,
    );
    let india = &sheet.parts[0];
    assert_eq!((india.name.as_str(), india.buys_back), ("India", None));
    assert!(india.exchange().contains("broke away"));
}

/// The same turn, where the work of every place got dollars: 6,000 in the United States, 2,000 in China and 500 in India,
/// for a thousand hours at work in each. The United States draws profit from India, which rulers on a cut hold.
fn in_dollars() -> Topology {
    let mut read = hours::whole();
    let work = |hours: u64, dollars: i128| LabourAndMoney {
        micro_hours: hours * 1_000_000,
        money_micros: dollars * 1_000_000,
    };
    let county = |code: &str| {
        EconomicLocation::domestic_county(hours::county(code)).expect("a county of the country")
    };
    let china = EconomicLocation::Foreign(ForeignCounterpart::China);
    let row = |place, holder, drawn| ProductionPlaceValue {
        place,
        opened_held_by: Some(holder),
        people: 1_000,
        workplace_micro_hours: 0,
        home_micro_hours: 0,
        money_micro_units: 0,
        profit_from_abroad_micro_units: 0,
        profit_drawn_micro_units: drawn,
    };
    let prices = Prices {
        places: BTreeMap::from([
            (county("26163"), work(600, 5_000)),
            (county("26099"), work(400, 1_000)),
            (china, work(1_000, 2_000)),
            (INDIA, work(1_000, 500)),
        ]),
        countries: ProductionValueAgainstPrice {
            places: vec![
                row(None, Holder::OwnOwners, 900),
                row(Some(china), Holder::OwnOwners, 0),
                row(Some(INDIA), Holder::RulersOnACut, 0),
            ],
        },
        ..Prices::default()
    };
    let everybody = std::mem::take(&mut read.day.everybody);
    read.day.everybody = everybody.with_prices(Some(prices));
    Topology::Full(Box::new(read))
}

/// One row says its hours in words: the thing that is picked where it's on the sheet, else the place that the sheet is of.
#[test]
fn the_row_of_what_is_picked_is_the_one_that_speaks() {
    let (topology, homes) = (full(), Homes::default());
    let speaks = |level, picked: Option<&Thing>| {
        let sources = Sources {
            picked,
            ..of(&topology, &homes, read::wayne())
        };
        let sheet = sources.sheet(level, false).expect("a small sum");
        let row = sheet.rows().nth(sheet.picked).expect("a row");
        row.name.clone()
    };
    let india = Thing::Region(ForeignCounterpart::India);
    assert_eq!(speaks(Level::Earth, None), "Everybody on Earth");
    assert_eq!(speaks(Level::Earth, Some(&india)), "India");
    assert_eq!(
        speaks(Level::Country, Some(&india)),
        "The United States",
        "India is on no row of the country"
    );
    let better = Thing::Group(hours::home(hours::BETTER));
    assert_eq!(speaks(Level::County, Some(&better)), "The better-paid 40%");
    assert_eq!(speaks(Level::County, None), "County 26163");
}

/// What prices bring some, they take from others: every level is its parts, and the Earth is left with nothing.
#[test]
fn hours_against_dollars_add_up_to_nothing_over_the_earth() {
    let topology = in_dollars();
    let of = |level| sheet(&topology, read::wayne(), level, false);
    let gain = |row: &Row| row.priced.expect("the accounts").gain();
    for level in [Level::Earth, Level::Country, michigan()] {
        let sheet = of(level);
        let whole = gain(sheet.above.last().expect("the level itself"));
        let parts: i128 = sheet.parts.iter().map(gain).sum();
        // Each sum rounds down by less than a millionth of an hour.
        assert!(whole.abs_diff(parts) <= 4, "{level:?}: {whole} and {parts}");
    }
    let earth = of(Level::Earth);
    assert!(gain(&earth.above[0]).unsigned_abs() <= 1);
    let words = |row: &Row| row.told_in_dollars().expect("words");
    assert!(words(&earth.above[0]).ends_with("Over the whole Earth it comes to zero"));
    let [india, _, country] = earth.parts.as_slice() else {
        panic!("three countries");
    };
    assert!(gain(india) < 0 && gain(country) > 0);
    assert!(
        words(india).ends_with("spread them over everybody who gets more dollars for an hour"),
        "{}",
        words(india)
    );
    assert!(words(country).contains(", so prices bring "));
    // The hours that make value are those of the places there. "They give" is kept for what the people there give.
    for row in &earth.above {
        assert!(!words(row).contains("give"), "{}", words(row));
        assert!(row.exchange().starts_with("They give "));
    }
    // A home's hours are in its county. What its people do at work is counted where they do it.
    let homes = of(Level::County);
    assert!(homes.parts.iter().all(|row| row.priced.is_none()));
    assert!(homes.above.iter().all(|row| row.priced.is_some()));
}

/// Imperial rent leads: the first world stands against the third before any country does, by what the books say.
#[test]
fn the_first_world_stands_against_the_third_first() {
    let earth = sheet(&in_dollars(), read::wayne(), Level::Earth, false);
    let worlds: Vec<_> = earth
        .worlds
        .iter()
        .map(|row| (row.name.as_str(), &row.whose, row.day))
        .collect();
    let of = |name: &str| {
        let mut parts = earth.parts.iter();
        parts.find(|row| row.name == name).expect("a country").day
    };
    assert_eq!(
        worlds,
        [
            (
                "The first world",
                &Whose::World(World::First),
                of("The United States")
            ),
            ("The third world", &Whose::World(World::Third), of("India")),
            ("On neither side", &Whose::World(World::Rival), of("China")),
        ]
    );
    let pay = earth.an_hour_s_pay().expect("both sides");
    assert!(
        pay.starts_with("An hour of work in the first world is paid what buys "),
        "{pay}"
    );
    assert_eq!(at_wayne(Level::Earth).an_hour_s_pay(), None, "no accounts");
    let country = sheet(&in_dollars(), read::wayne(), Level::Country, false);
    assert_eq!(country.worlds, []);
}
