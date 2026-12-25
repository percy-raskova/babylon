//! The soil lens (ADR440): each county reads its state's land, and what the page does not say stays unknown.
use crate::map_economy_lens::{CountyLensReading, LensUnavailable};
use crate::map_soil;
use babylon_persistence::observer_reader::ObserverCountyEconomy;
use babylon_persistence::runtime_session::{LandPage, LandPlace};

fn county(geoid: &str) -> ObserverCountyEconomy {
    ObserverCountyEconomy {
        county_geoid: geoid.to_owned(),
        annual_avg_estabs_count: None,
        annual_avg_emplvl: None,
        total_annual_wages: None,
        annual_avg_wkly_wage: None,
    }
}

/// A place with this much of its soil left, in parts per million.
fn place(code: u64, soil_ppm: u64) -> LandPlace {
    LandPlace {
        code,
        acres: 1_300_000,
        soil_ppb: soil_ppm * 1_000,
        hours_factor_ppb: 1_000_000_000,
        formed_tons: 6_500_000,
        tons_lost: 0,
        tons_lost_for_others: 0,
        made: 5_000,
        common_food: 0,
        wells_ppb: None,
        wells_loss_bps: 0,
        tons_kept: 0,
        acres_kept: 0,
    }
}

fn page() -> LandPage {
    LandPage {
        period: 6,
        places: vec![place(26, 999_100), place(35, 929_000), place(72, 910_000)],
    }
}

#[test]
fn every_county_reads_the_soil_its_state_has_lost() {
    let counties = ["26163", "26099", "35001", "72127", "78030"].map(county);
    let lens = map_soil::project(Some(&counties), Some(&page()));
    let lost = |geoid| lens.county(geoid).value();
    assert_eq!(lost("26163"), Some(9), "Wayne reads Michigan");
    assert_eq!(lost("26099"), Some(9), "and so does Macomb");
    assert_eq!(lost("35001"), Some(710));
    assert_eq!(lost("72127"), Some(900));
    assert_eq!(
        lost("78030"),
        Some(900),
        "the Virgin Islands share the reading"
    );
    assert_eq!(
        lens.maximum(),
        Some(900),
        "the most worn place sets the scale"
    );
}

#[test]
fn a_state_without_surveyed_farmland_is_not_modeled() {
    let counties = ["02020", "26163"].map(county);
    let lens = map_soil::project(Some(&counties), Some(&page()));
    let unavailable = CountyLensReading::Unavailable(LensUnavailable::NotModeled);
    assert_eq!(lens.county("02020"), unavailable);
}

#[test]
fn a_period_without_a_page_is_not_known() {
    let counties = ["26163"].map(county);
    let unknown = CountyLensReading::Unavailable(LensUnavailable::NotKnown);
    assert_eq!(
        map_soil::project(Some(&counties), None).county("26163"),
        unknown
    );
    let loading = CountyLensReading::Unavailable(LensUnavailable::Loading);
    assert_eq!(
        map_soil::project(None, Some(&page())).county("26163"),
        loading
    );
}
