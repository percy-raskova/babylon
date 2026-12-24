use super::ProductionProjectionError;
use super::ProductionValueAgainstPrice;
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_material_circuit::{FinalDemandPrincipalId, SiteId};
use babylon_tick::value_accounts::ValueAgainstPricePage;
use babylon_tick::value_price::LabourAndMoney;
use std::collections::BTreeMap;

fn member(hours: u64, money: i128) -> LabourAndMoney {
    LabourAndMoney {
        micro_hours: hours * 1_000_000,
        money_micros: money * 1_000_000,
    }
}

fn place(text: &str) -> EconomicLocation {
    text.parse().expect("an authored place")
}

/// Two US counties with a workplace each and one home, and a workplace and a home in Mexico.
fn page() -> (
    ValueAgainstPricePage,
    BTreeMap<SiteId, EconomicLocation>,
    BTreeMap<FinalDemandPrincipalId, EconomicLocation>,
) {
    let site = |n| SiteId::from_bytes([n; 32]);
    let home = |n| FinalDemandPrincipalId::from_bytes([n; 32]);
    let mexico = EconomicLocation::Foreign(ForeignCounterpart::Mexico);
    let page = ValueAgainstPricePage {
        melt: None,
        workplaces: BTreeMap::from([
            (site(1), member(100, 3_000)),
            (site(2), member(50, 2_000)),
            (site(3), member(300, 1_000)),
        ]),
        homes: BTreeMap::from([(home(1), member(50, 0)), (home(2), member(100, 0))]),
    };
    let sites = BTreeMap::from([
        (site(1), place("county:26163")),
        (site(2), place("county:36061")),
        (site(3), mexico),
    ]);
    let homes = BTreeMap::from([(home(1), place("county:26163")), (home(2), mexico)]);
    (page, sites, homes)
}

/// Counties stand together as the United States, and every other country stands alone.
#[test]
fn counties_are_one_country_and_the_world_makes_one_rate() {
    let (page, sites, homes) = page();
    let read =
        ProductionValueAgainstPrice::by_place(&page, &sites, &homes).expect("the accounts add up");
    let row = |at: usize| {
        let row = &read.places[at];
        (
            row.place.is_none(),
            row.workplace_micro_hours / 1_000_000,
            row.home_micro_hours / 1_000_000,
            row.money_micro_units / 1_000_000,
        )
    };
    assert_eq!(read.places.len(), 2);
    assert_eq!(row(0), (true, 150, 50, 5_000));
    assert_eq!(row(1), (false, 300, 100, 1_000));
    let melt = read.melt().expect("hours were worked and money earned");
    assert_eq!(melt.money_micros, 6_000 * 1_000_000);
    assert_eq!(melt.micro_hours, 600 * 1_000_000);
}

/// At ten dollars an hour the US gave 200 hours for 500, and Mexico 400 for 100; what one gets the other gives.
#[test]
fn what_one_country_gets_in_labour_the_others_give() {
    let (page, sites, homes) = page();
    let read =
        ProductionValueAgainstPrice::by_place(&page, &sites, &homes).expect("the accounts add up");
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

/// A workplace the opening does not place is a fault, never a missing row.
#[test]
fn an_unplaced_workplace_refuses_the_accounts() {
    let (page, mut sites, homes) = page();
    sites.pop_first();
    assert_eq!(
        ProductionValueAgainstPrice::by_place(&page, &sites, &homes),
        Err(ProductionProjectionError::State)
    );
}
