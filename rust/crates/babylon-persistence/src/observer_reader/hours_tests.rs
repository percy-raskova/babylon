//! What the world pays for an hour sets what a wage buys back, and nothing is won over the whole world.

use super::{Day, Everybody, GroupDay, Hours, PlaceDay, Shift, Workplace};
use crate::identity::CampaignId;
use crate::michigan_economy;
use crate::national_household_allocation::HouseholdBudgetKey;
use crate::observer_reader::saved_hours::{Page, Places};
use crate::observer_reader::{ObserverEconomyError, ObserverEconomyReader};
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::{FinalDemandPrincipalId, SiteId};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

const INDIA: EconomicLocation = EconomicLocation::Foreign(ForeignCounterpart::India);

fn county(code: &str) -> CountyGeoid {
    code.parse().expect("a county")
}

/// People who gave these hours at a workplace and at home, for these wages.
fn day(at_work: u64, at_home: u64, wages: u64) -> Day {
    Day {
        adults: 1,
        had: 300,
        at_work,
        at_home,
        free: 300 - at_work - at_home,
        wages,
        ..Day::default()
    }
}

fn world(apart: BTreeSet<EconomicLocation>) -> Everybody {
    Everybody::of(
        BTreeMap::from([
            (county("26163"), day(90, 90, 700)),
            (county("17031"), day(100, 80, 900)),
        ]),
        BTreeMap::from([(INDIA, day(84, 83, 37))]),
        apart,
    )
}

fn everybodys_day(world: &Everybody) -> Day {
    Everybody::sum(world.counties.values().chain(world.abroad.values())).expect("a small sum")
}

#[test]
fn over_the_whole_world_pay_buys_back_what_was_given() {
    let world = world(BTreeSet::new());
    let all = everybodys_day(&world);
    assert_eq!(world.buys_back(None, &all), Some(all.worked()));
    // What some get, others gave.
    let gain = |day: &Day| {
        let back = world.buys_back(None, day).expect("an average");
        i128::from(back) - i128::from(day.worked())
    };
    assert!(gain(&world.counties[&county("17031")]) > 0);
    assert!(gain(&world.abroad[&INDIA]) < 0);
}

#[test]
fn a_shift_that_no_workplace_paid_is_neither_given_nor_bought_back() {
    let police = Day {
        on_duty: 90,
        ..day(90, 60, 0)
    };
    assert_eq!(police.worked(), 60);
    assert_eq!(world(BTreeSet::new()).buys_back(None, &police), Some(0));
}

/// A region that broke away takes its hours with it, so an hour costs more and the same wage buys less of them.
#[test]
fn the_hours_of_a_region_that_broke_away_are_out_of_reach() {
    let before = world(BTreeSet::new());
    let after = world(BTreeSet::from([INDIA]));
    let wayne = before.counties[&county("26163")];
    assert_eq!(after.buys_back(Some(INDIA), &after.abroad[&INDIA]), None);
    assert!(after.buys_back(None, &wayne) < before.buys_back(None, &wayne));
    let country = Everybody::sum(after.counties.values()).expect("a small sum");
    assert_eq!(after.buys_back(None, &country), Some(country.worked()));
}

/// Wayne's page: two groups, a workplace at home that is struck and one in another county.
fn page() -> PlaceDay {
    let group = |id, name: &str, day| GroupDay {
        principal: FinalDemandPrincipalId::from_bytes([id; 32]),
        name: name.to_owned(),
        budget: Some(HouseholdBudgetKey::EarningLowerPaidHalf),
        day,
    };
    let groups = vec![
        group(1, "lower", day(90, 90, 700)),
        group(2, "better", day(100, 80, 900)),
    ];
    let place = |id, label: &str, at: &str| Workplace {
        site: SiteId::from_bytes([id; 32]),
        label: label.to_owned(),
        location: at.parse().expect("a place"),
    };
    let shift = |home: usize, site, hours| Shift {
        home: groups[home].principal,
        site: SiteId::from_bytes([site; 32]),
        hours,
    };
    PlaceDay {
        shifts: vec![shift(0, 11, 90), shift(1, 11, 60), shift(1, 12, 40)],
        struck: vec![shift(0, 11, 7)],
        workplaces: vec![
            place(11, "Wayne County, Michigan: Food (private)", "county:26163"),
            place(12, "Cook County, Illinois: Coal (private)", "county:17031"),
        ],
        here: Everybody::sum(groups.iter().map(|group| &group.day)).expect("a small sum"),
        groups,
        everybody: Everybody::default(),
    }
}

/// What the saved view keeps of the hours reads back as it was, through the text it is written in.
#[test]
fn the_hours_that_a_view_saves_read_back_as_they_were() {
    let (world, page) = (world(BTreeSet::new()), page());
    let text = serde_json::to_vec(&Places::of(&world)).expect("text");
    let places: Option<Places> = serde_json::from_slice(&text).expect("the same");
    assert_eq!(places.map(Places::everybody), Some(world.clone()));
    let text = serde_json::to_vec(&Page::of(&page)).expect("text");
    let read: Option<Page> = serde_json::from_slice(&text).expect("the same");
    assert_eq!(read.and_then(Page::day), Some(page.clone()));

    let mut stray = page;
    stray.workplaces.pop();
    assert!(
        Page::of(&stray).is_none(),
        "a shift to a workplace that the page doesn't have"
    );
}

/// A county whose hours didn't add up has no page. It is refused, and not shown as a county where nobody lives.
#[test]
fn a_county_that_people_live_in_and_that_has_no_page_is_refused() {
    let hours = || Hours {
        everybody: world(BTreeSet::new()),
        counties: BTreeMap::from([(county("26163"), page())]),
    };
    let wayne = hours().of(county("26163")).expect("a page");
    assert_eq!(wayne.everybody, hours().everybody);
    assert_eq!(wayne.groups, page().groups);
    assert_eq!(
        hours().of(county("17031")),
        Err(ObserverEconomyError::InvalidProjection)
    );
    let empty = hours().of(county("26099")).expect("nobody lives there");
    assert_eq!((empty.here, empty.groups.len()), (Day::default(), 0));
}

#[test]
fn a_world_without_wages_has_no_average() {
    let idle = Everybody::of(
        BTreeMap::from([(county("26163"), day(0, 90, 0))]),
        BTreeMap::new(),
        BTreeSet::new(),
    );
    assert_eq!(idle.buys_back(None, &day(90, 90, 700)), None);
}

/// The day and the class reading count the same turn two ways: out of its receipts, and by the rule that the game itself
/// follows. What a group's pay buys back is one number (ADR572), so they agree on it to the hour.
#[test]
#[ignore = "reads a saved game: BABYLON_OBSERVER_DSN, BABYLON_PLAYED_CAMPAIGN and BABYLON_PLAYED_TURNS"]
fn a_played_day_buys_back_what_the_class_reading_says() {
    let reader = ObserverEconomyReader::from_observer_env().expect("the full view of a saved game");
    let of = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name}"));
    let campaign = of("BABYLON_PLAYED_CAMPAIGN");
    let campaign = CampaignId::from_uuid(campaign.parse().expect("a campaign id"));
    let turns = of("BABYLON_PLAYED_TURNS");
    let (first, last) = turns.split_once('-').expect("first-last");
    let turn = |text: &str| text.parse::<u64>().expect("a turn");
    for tick in turn(first)..=turn(last) {
        let mut hours = Hours::default();
        let frame = reader
            .with_committed_receipts(campaign, tick, &mut None, |cursor, _, source| {
                let founding = source.identity.foundation_digest();
                let hash = *source.identity.tick_content_hash().as_bytes();
                let (admission, close) = cursor.displayed_frame(campaign, tick, founding, hash)?;
                let capture = admission.economic_catalog();
                let started = Instant::now();
                hours = super::hours_of(capture, &close.frame(&admission), tick, |_| true)?;
                println!("every county's hours in {:?}", started.elapsed());
                Ok::<_, ObserverEconomyError>((
                    michigan_economy::digest_hex(&founding),
                    michigan_economy::digest_hex(&hash),
                ))
            })
            .expect("a closed turn");
        // The hours of every county add up, and its page reads back.
        assert_eq!(hours.counties.len(), hours.everybody.counties.len());
        let started = Instant::now();
        let mut long = 0;
        for (at, day) in &hours.counties {
            let text = serde_json::to_vec(&Page::of(day)).expect("text");
            long += text.len();
            let read: Option<Page> = serde_json::from_slice(&text).expect("the same");
            assert_eq!(read.and_then(Page::day).as_ref(), Some(day), "{at}");
        }
        println!(
            "{} pages of {long} bytes, there and back in {:?}",
            hours.counties.len(),
            started.elapsed()
        );
        let wayne = county("26163");
        let (classes, topology) = reader
            .county_topology_for_frame(campaign, tick, wayne, (&frame.0, &frame.1), None)
            .expect("the topology of a kept turn");
        let day = &topology.day;
        let page = &hours.counties[&wayne];
        assert_eq!((&page.groups, &page.shifts), (&day.groups, &day.shifts));
        assert_eq!(
            (&page.struck, &page.workplaces),
            (&day.struck, &day.workplaces)
        );
        let everybody = &day.everybody;
        let groups = Everybody::sum(day.groups.iter().map(|group| &group.day));
        assert_eq!(groups, Ok(day.here), "a county is its groups");
        assert_eq!(everybody.counties.get(&wayne), Some(&day.here));
        for group in &day.groups {
            let mut read = classes.groups.iter();
            let Some(read) = read.find(|read| read.name == group.name) else {
                assert_eq!(group.day.at_work, 0, "{} works in no class", group.name);
                continue;
            };
            assert_eq!(read.wages_micros, group.day.wages, "{}", group.name);
            let told = read.hours_commanded_micros / 1_000_000;
            let back = everybody.buys_back(None, &group.day).expect("an average");
            // The class reading rounds each class of a group down by itself.
            let off = back.abs_diff(told);
            assert!(off <= 6, "{}: {back} here, {told} there", group.name);
        }
        let near = everybody.abroad.iter();
        let near = near.filter(|(at, _)| !everybody.apart.contains(at));
        let near = everybody.counties.values().chain(near.map(|(_, day)| day));
        let earth = Everybody::sum(near).expect("the Earth's hours fit");
        assert_eq!(everybody.buys_back(None, &earth), Some(earth.worked()));
        println!(
            "turn {tick}: {} hours given and bought back",
            earth.worked()
        );
    }
}
