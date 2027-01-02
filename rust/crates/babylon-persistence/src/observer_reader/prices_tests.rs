//! What some get in prices others gave, and the kept sums are the ones that were read.

use super::{Priced, Prices};
use crate::identity::CampaignId;
use crate::national_economy::World;
use crate::observer_reader::saved_hours::Work;
use crate::observer_reader::{Day, Everybody, ObserverEconomyError, ObserverEconomyReader};
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_material_circuit::{AccountId, CompanyId, SiteId};
use babylon_tick::value_price::LabourAndMoney;
use std::collections::{BTreeMap, BTreeSet};

const INDIA: EconomicLocation = EconomicLocation::Foreign(ForeignCounterpart::India);
const MICROS: u64 = 1_000_000;

fn county(code: &str) -> EconomicLocation {
    EconomicLocation::domestic_county(code.parse().expect("a county code")).expect("a county")
}

const fn work(hours: u64, dollars: i128) -> LabourAndMoney {
    LabourAndMoney {
        micro_hours: hours * MICROS,
        money_micros: dollars * MICROS as i128,
    }
}

fn at_home(hours: u64) -> Day {
    Day {
        adults: 1,
        had: 300,
        at_home: hours,
        free: 300 - hours,
        ..Day::default()
    }
}

/// 200 hours at work and 200 at home for 800 dollars, so an hour stands for two.
fn world() -> Everybody {
    let [wayne, cook] = ["26163", "17031"].map(county);
    let prices = Prices {
        places: BTreeMap::from([
            (wayne, work(50, 700)),
            (cook, work(50, -100)),
            (INDIA, work(100, 200)),
        ]),
        companies: BTreeMap::from([(CompanyId::from_bytes([7; 32]), work(20, 300))]),
        sites: BTreeMap::from([(SiteId::from_bytes([1; 32]), work(50, -100))]),
        ..Prices::default()
    };
    let homes = [("26163", 60), ("17031", 40)];
    Everybody::of(
        homes
            .map(|(code, hours)| (code.parse().expect("a county code"), at_home(hours)))
            .into(),
        BTreeMap::from([(INDIA, at_home(100))]),
        BTreeSet::new(),
    )
    .with_prices(Some(prices))
}

#[test]
fn what_prices_bring_some_they_take_from_others() {
    let world = world();
    assert_eq!(world.an_hour_stands_for(), Some(2_000_000));
    let prices = world.prices.as_ref().expect("the accounts");
    let of = |place, home| {
        let work = prices.over([place]).expect("a small sum");
        world.priced(&work, home).expect("a rate")
    };
    let hours = |hours: i128| hours * i128::from(MICROS);
    let [wayne, cook, india] =
        [(county("26163"), 60), (county("17031"), 40), (INDIA, 100)].map(|(at, home)| of(at, home));
    assert_eq!(wayne.gain(), hours(350 - 110));
    assert_eq!(cook.gain(), hours(-50 - 90), "a loss takes work away");
    assert_eq!(india.gain(), hours(100 - 200));
    assert_eq!(wayne.gain() + cook.gain() + india.gain(), 0);
    let whole = prices.over(prices.places.keys().copied());
    let earth = world.priced(&whole.expect("a small sum"), 200);
    assert_eq!(earth.map(|earth| earth.gain()), Some(0));
}

/// A region that broke away still sells, and its hours are still work.
#[test]
fn a_region_that_left_is_still_in_the_accounts() {
    let left = world().where_these_left(BTreeSet::from([INDIA]));
    assert_eq!((left.melt, left.prices), (world().melt, world().prices));
    let none = world().with_prices(None);
    assert_eq!(none.priced(&work(1, 1), 0), None);
}

#[test]
fn the_kept_sums_are_the_ones_that_were_read() {
    let prices = world().prices.expect("the accounts");
    let text = serde_json::to_vec(&Work::from(&prices)).expect("text");
    let kept: Work = serde_json::from_slice(&text).expect("the same rows");
    assert_eq!(kept.prices(), Some(prices));
}

/// Φ and value against price are two readings, and an exact sum ties them (ADR420 K9). What prices bring a place is what
/// its people's pay buys past their hours, the hours on the clock that make no value, and what the profits and the wages
/// stand for past what the wages buy.
#[expect(
    clippy::cast_precision_loss,
    reason = "the parts are set against a sum of a hundred billion hours, to the hour"
)]
fn it_adds_up_with_phi(
    everybody: &Everybody,
    work: &LabourAndMoney,
    (place, day): (EconomicLocation, &Day),
) {
    let melt = everybody.melt.expect("a rate");
    let hours = MICROS as f64;
    let stands_for =
        |micros: f64| micros / melt.money_micros as f64 * melt.micro_hours as f64 / hours;
    let abroad = matches!(place, EconomicLocation::Foreign(_)).then_some(place);
    let back = everybody.buys_back(abroad, day).expect("an average") as f64;
    let wages = day.wages as f64;
    let phi = back - day.worked() as f64;
    let no_value = (day.worked() - day.at_home) as f64 - work.micro_hours as f64 / hours;
    let profits = stands_for(work.money_micros as f64 - wages);
    let past_what_they_buy = stands_for(wages) - back;
    let row = everybody.priced(work, day.at_home).expect("a rate");
    let gain = row.gain() as f64 / hours;
    println!(
        "{place}: {gain:.0} = {phi:.0} of pay + {no_value:.0} without value + {profits:.0} of profit + \
         {past_what_they_buy:.0} that wages stand for past what they buy"
    );
    assert!((phi + no_value + profits + past_what_they_buy - gain).abs() < 1.0);
}

/// The accounts of a played turn, checked against its receipts one workplace at a time, with the figures printed so that
/// somebody can do them again by hand.
#[test]
#[ignore = "reads a saved game: BABYLON_OBSERVER_DSN, BABYLON_PLAYED_CAMPAIGN and BABYLON_PLAYED_TURNS"]
fn a_played_turn_adds_up_to_nothing_over_the_world() {
    let reader = ObserverEconomyReader::from_observer_env().expect("the full view of a saved game");
    let of = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name}"));
    let campaign = of("BABYLON_PLAYED_CAMPAIGN");
    let campaign = CampaignId::from_uuid(campaign.parse().expect("a campaign id"));
    let turns = of("BABYLON_PLAYED_TURNS");
    let last = turns.split_once('-').expect("first-last").1;
    let tick = last.parse::<u64>().expect("a turn");
    let wayne = county("26163");
    reader
        .with_committed_receipts(campaign, tick, &mut None, |cursor, _, source| {
            let founding = source.identity.foundation_digest();
            let hash = *source.identity.tick_content_hash().as_bytes();
            let (admission, close) = cursor.displayed_frame(campaign, tick, founding, hash)?;
            let capture = admission.economic_catalog();
            let frame = close.frame(&admission);
            let geoid = "26163".parse().expect("Wayne");
            let everybody =
                super::super::hours::hours_of(capture, &frame, tick, |at| at == geoid)?.everybody;
            let prices = everybody.prices.as_ref().expect("the accounts");
            let homes = |place: &EconomicLocation| match place {
                EconomicLocation::County(at) => everybody.counties.get(&at.geoid()),
                place => everybody.abroad.get(place),
            };
            let told = |name: &str, work: &LabourAndMoney, home: u64| {
                let Priced { given, got } = everybody.priced(work, home).expect("a rate");
                println!(
                    "{name}: {} micro-hours at work and {home} hours at home for {} micro-dollars: \
                     gave {given}, got {got}, {} more",
                    work.micro_hours,
                    work.money_micros,
                    got - i128::from(given)
                );
                got - i128::from(given)
            };
            println!("turn {tick}, melt {:?}", everybody.melt);
            // Every place's gain, and the whole Earth's: each place rounds its own down by less than a micro-hour.
            let mut sum = 0;
            let mut places: BTreeSet<EconomicLocation> = prices.places.keys().copied().collect();
            places.extend(everybody.abroad.keys());
            places.extend(everybody.counties.keys().map(|at| {
                EconomicLocation::domestic_county(*at).expect("a county where people live")
            }));
            for place in &places {
                let work = prices.over([*place])?;
                let home = homes(place).map_or(0, |day| day.at_home);
                let show = matches!(place, EconomicLocation::Foreign(_)) || *place == wayne;
                sum += if show {
                    told(&place.to_string(), &work, home)
                } else {
                    let row = everybody.priced(&work, home).expect("a rate");
                    row.gain()
                };
            }
            assert!(
                sum.unsigned_abs() <= places.len() as u128,
                "{sum} over the Earth"
            );
            for place in [wayne, INDIA] {
                let work = prices.over([place])?;
                it_adds_up_with_phi(&everybody, &work, (place, homes(&place).expect("a day")));
            }
            for (place, world) in prices.worlds(&BTreeSet::new()) {
                let side: World = world;
                println!("{place:?} {side:?}");
            }
            let labels: BTreeMap<SiteId, &str> = capture
                .opening()
                .sites
                .iter()
                .filter(|site| site.location == wayne)
                .map(|site| (site.site_id, site.label.as_str()))
                .collect();
            for (site, label) in &labels {
                let Some(work) = prices.sites.get(site) else {
                    println!("{label}: no price pays for it");
                    continue;
                };
                told(label, work, 0);
                let rows = frame.receipts.member_labor_use.iter();
                let rows = rows.filter(|row| row.site_id == *site);
                let hours: u64 = rows.map(|row| row.attended_hours).sum();
                let wages = frame.receipts.wage_accruals.iter();
                let wages = wages.filter(|row| row.employer == AccountId::Site(*site));
                let wages: i128 = wages.map(|row| row.amount.micro_units()).sum();
                let mut income = frame.receipts.income.iter();
                let income = income.find(|row| row.account == AccountId::Site(*site));
                println!("  {hours} hours attended, {wages} micro-dollars of wages, {income:?}");
            }
            Ok::<_, ObserverEconomyError>(())
        })
        .expect("a closed turn");
}
