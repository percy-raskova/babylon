//! The `[land]` table (ADR440, ADR511): each place's farmland, its wells, and what working it does.
use super::NationalGamePolicyError as Error;
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_tick::farmland;
use serde::Deserialize;
use std::collections::BTreeMap;

/// The most acres a place may hold: the arable land of the world is under four billion.
const MOST_ACRES: u64 = 10_000_000_000;
/// A thousand times the soil that forms.
const MOST_WEAR_PPM: u64 = 1_000_000_000;

/// The farmland of the game's places and the numbers that every place's soil shares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameLand {
    /// The part of a food batch's hours that is work on the land, in basis points.
    pub farm_share_bps: u16,
    /// The part of the harvest that is lost with the whole of the soil, in basis points.
    pub yield_loss_bps: u16,
    /// The soil that forms in a period, in billionths of the opening's.
    pub pace_ppb: u32,
    /// The food an hour of work by hand grows on common land, in grams (ADR441).
    pub hand_grams_per_hour: u32,
    /// The hours a period a member household gives to common land, where it has them free (ADR441).
    pub hand_hours_per_household: u32,
    /// Each place's land by its code (`babylon_tick::farmland::land_code`).
    pub places: BTreeMap<u64, GameLandPlace>,
}

/// One place's farmland as the game opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameLandPlace {
    pub acres: u64,
    /// How fast the opening's use wears the soil against how fast soil forms, in millionths.
    pub open_wear_ppm: u64,
    /// The soil that forms on an acre in a year, in pounds.
    pub formed_pounds: u64,
    /// The wells under it, where their stock is published (ADR511).
    pub wells: Option<GameLandWells>,
}

/// The well water under one place's farms, against what is left of it as the game opens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GameLandWells {
    /// The part of the harvest that is lost with all of the water, in basis points.
    pub loss_bps: u16,
    /// What the opening's farming pumps in a period, in parts per billion.
    pub pumped_ppb: u32,
    /// What comes back in a period, in parts per billion.
    pub refill_ppb: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawLand {
    farm_share_bps: u16,
    yield_loss_bps: u16,
    pace_ppb: u32,
    hand_grams_per_hour: u32,
    hand_hours_per_household: u32,
    place: Vec<RawLandPlace>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLandPlace {
    place: String,
    acres: u64,
    open_wear_ppm: u64,
    formed_pounds: u64,
    wells_loss_bps: Option<u16>,
    wells_pumped_ppb: Option<u32>,
    wells_refill_ppb: Option<u32>,
}

impl RawLandPlace {
    /// The place's wells: all three of its figures or none, each within a whole.
    ///
    /// # Errors
    /// `Profile("land.<place>")` for a row that has some of them, or one past a whole.
    fn wells(&self) -> Result<Option<GameLandWells>, Error> {
        let bad = || Error::Profile(format!("land.{}", self.place));
        let figures = (
            self.wells_loss_bps,
            self.wells_pumped_ppb,
            self.wells_refill_ppb,
        );
        match figures {
            (None, None, None) => Ok(None),
            (Some(loss_bps), Some(pumped_ppb), Some(refill_ppb)) => {
                let stands =
                    loss_bps < 10_000 && pumped_ppb <= 1_000_000_000 && refill_ppb <= 1_000_000_000;
                let wells = GameLandWells {
                    loss_bps,
                    pumped_ppb,
                    refill_ppb,
                };
                stands.then_some(Some(wells)).ok_or_else(bad)
            }
            _ => Err(bad()),
        }
    }
}

/// A place by its key: a state's two-digit FIPS code, `caribbean`, or a region abroad.
fn code(key: &str) -> Option<u64> {
    if key == "caribbean" {
        return Some(farmland::CARIBBEAN);
    }
    if let Some(region) = ForeignCounterpart::from_key(key) {
        return farmland::land_code(EconomicLocation::Foreign(region));
    }
    let state: u64 = (key.len() == 2).then(|| key.parse().ok()).flatten()?;
    (1..=56).contains(&state).then_some(state)
}

impl RawLand {
    /// The table, each share within a whole, the pace under the whole soil, an hour of hand work that grows a gram to
    /// a ton, no more hours from a household than a period of four weeks has, and each place once with land that wears.
    ///
    /// # Errors
    /// `Profile("land")` or, for a place, `Profile("land.<place>")`.
    pub(super) fn admit(self) -> Result<GameLand, Error> {
        if self.farm_share_bps > 10_000
            || self.yield_loss_bps >= 10_000
            || self.pace_ppb > 1_000_000_000
            || !(1..=1_000_000).contains(&self.hand_grams_per_hour)
            || !(1..=672).contains(&self.hand_hours_per_household)
            || self.place.is_empty()
        {
            return Err(Error::Profile("land".to_owned()));
        }
        let mut places = BTreeMap::new();
        for row in self.place {
            let bad = || Error::Profile(format!("land.{}", row.place));
            let stands = (1..=MOST_ACRES).contains(&row.acres)
                && row.open_wear_ppm <= MOST_WEAR_PPM
                && (1..=1_000_000).contains(&row.formed_pounds);
            let land = GameLandPlace {
                acres: row.acres,
                open_wear_ppm: row.open_wear_ppm,
                formed_pounds: row.formed_pounds,
                wells: row.wells()?,
            };
            let code = code(&row.place).filter(|_| stands).ok_or_else(bad)?;
            if places.insert(code, land).is_some() {
                return Err(bad());
            }
        }
        Ok(GameLand {
            farm_share_bps: self.farm_share_bps,
            yield_loss_bps: self.yield_loss_bps,
            pace_ppb: self.pace_ppb,
            hand_grams_per_hour: self.hand_grams_per_hour,
            hand_hours_per_household: self.hand_hours_per_household,
            places,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn admit(rows: &str) -> Result<GameLand, Error> {
        #[derive(Deserialize)]
        struct Table {
            land: RawLand,
        }
        let text =
            format!("[land]\nfarm_share_bps = 3620\nyield_loss_bps = 681\npace_ppb = 16269\nhand_grams_per_hour = 1290\nhand_hours_per_household = 20\n{rows}");
        toml::from_str::<Table>(&text)
            .expect("the table parses")
            .land
            .admit()
    }

    fn place(key: &str, acres: u64) -> String {
        format!(
            "[[land.place]]\nplace = \"{key}\"\nacres = {acres}\nopen_wear_ppm = 1000000\nformed_pounds = 10000\n"
        )
    }

    #[test]
    fn a_state_the_caribbean_and_a_region_each_take_their_code() {
        let rows = [place("26", 1), place("caribbean", 2), place("canada", 3)].concat();
        let land = admit(&rows).expect("the land");
        let acres: Vec<_> = land.places.iter().map(|(c, l)| (*c, l.acres)).collect();
        assert_eq!(acres, [(26, 1), (farmland::CARIBBEAN, 2), (101, 3)]);
    }

    #[test]
    fn a_place_named_twice_unknown_or_without_land_is_refused() {
        for rows in [
            [place("26", 1), place("26", 1)].concat(),
            place("michigan", 1),
            place("6", 1),
            place("57", 1),
            place("26", 0),
        ] {
            assert!(matches!(admit(&rows), Err(Error::Profile(_))), "{rows}");
        }
    }

    /// A place has all three figures of its wells or none of them, each within a whole (ADR511).
    #[test]
    fn wells_come_whole_or_not_at_all() {
        let wells = |loss: u32, pumped: u32| {
            format!(
                "{}wells_loss_bps = {loss}\nwells_pumped_ppb = {pumped}\nwells_refill_ppb = 5\n",
                place("06", 1)
            )
        };
        let land = admit(&(wells(2_512, 9) + &place("26", 1))).expect("the land");
        let figures = GameLandWells {
            loss_bps: 2_512,
            pumped_ppb: 9,
            refill_ppb: 5,
        };
        assert_eq!(land.places[&6].wells, Some(figures));
        assert_eq!(land.places[&26].wells, None);
        for rows in [
            wells(10_000, 9),
            wells(1, 1_000_000_001),
            place("06", 1) + "wells_loss_bps = 1\n",
        ] {
            assert!(matches!(admit(&rows), Err(Error::Profile(_))), "{rows}");
        }
    }
}
