//! The World map colored by the soil its farms have lost (ADR440).
//!
//! A farm survey reads whole states, so every county wears its state's reading, and the two Caribbean dependencies
//! share one. A county of a state without surveyed farmland has no reading.

use crate::map_economy_lens::{
    self, CountyLensReading, LensUnavailable, MapLens, MapLensProjection,
};
use crate::organizer::{land, OrganizerClient};
use babylon_persistence::observer_reader::{ObserverCountyEconomy, ObserverEconomySnapshot};
use babylon_persistence::runtime_session::LandPage;
use std::collections::BTreeMap;

/// The key that chooses the lens, as its control and its help text name it.
pub(crate) const KEY_LABEL: &str = "Soil [9]";

/// The lens's name on the map.
pub(crate) const LABEL: &str = "Soil lost";

/// The soil a place opened the game with, in the parts the lens reads.
const PARTS: u64 = 10_000;
const PPB_IN_A_PART: u64 = 1_000_000_000 / PARTS;

const UNIT: &str = "of every 10,000 parts of the soil it opened with";
const EVIDENCE: &str =
    "DESIGNED | farmland by state, from the government's soil survey and farm census";

/// What the lens shows and how to read it, for the lens help text.
pub(crate) fn help() -> String {
    format!(
        "{EVIDENCE} | key 9\nHow much of the soil a state's farms opened the game with is gone. Farming wears \
         soil far faster than it forms, so what is lost is gone for good, and worn soil makes the same food take more \
         hours. \
         Every county shows its state's reading. The land board lists the places abroad."
    )
}

/// The code of the land a county's farms stand on: its state, or the Caribbean dependencies' one.
fn land_code(geoid: &str) -> Option<u64> {
    const VIRGIN_ISLANDS: u64 = 78;
    const CARIBBEAN: u64 = 72;
    let state = geoid.get(..2)?.parse().ok()?;
    Some(if state == VIRGIN_ISLANDS {
        CARIBBEAN
    } else {
        state
    })
}

/// What `lens` reads at `period`: the soil from the organizer's page of the land, and every other lens from the
/// observation.
pub(crate) fn read(
    lens: &MapLens,
    snapshot: Option<&ObserverEconomySnapshot>,
    organizer: Option<&OrganizerClient>,
    period: u64,
) -> MapLensProjection {
    if *lens != MapLens::Soil {
        return map_economy_lens::project_map_lens(snapshot, lens);
    }
    let page = organizer.and_then(|client| land::page_at(client, period));
    project(snapshot.map(|snapshot| snapshot.counties.as_slice()), page)
}

/// The soil lost by the farms around each county, where `page` is the viewed period's.
fn project(
    counties: Option<&[ObserverCountyEconomy]>,
    page: Option<&LandPage>,
) -> MapLensProjection {
    let mut result = MapLensProjection {
        label: LABEL.to_owned(),
        good_label: None,
        unit: UNIT.to_owned(),
        evidence: EVIDENCE,
        counties: BTreeMap::new(),
        unavailable: LensUnavailable::Loading,
    };
    let (Some(counties), Some(page)) = (counties, page) else {
        if counties.is_some() {
            result.unavailable = LensUnavailable::NotKnown;
        }
        return result;
    };
    result.unavailable = LensUnavailable::NotModeled;
    let lost: BTreeMap<_, _> = page
        .places
        .iter()
        .map(|place| {
            let left = (place.soil_ppb / PPB_IN_A_PART).min(PARTS);
            (place.code, PARTS - left)
        })
        .collect();
    for county in counties {
        let reading = land_code(&county.county_geoid).and_then(|code| lost.get(&code));
        if let Some(lost) = reading {
            let reading = CountyLensReading::Available(*lost);
            result.counties.insert(county.county_geoid.clone(), reading);
        }
    }
    result
}

#[cfg(test)]
#[path = "map_soil_tests.rs"]
mod tests;
