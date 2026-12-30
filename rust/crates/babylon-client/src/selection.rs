//! The one thing the player picked, which every screen reads and writes (ADR570, UI-08).
//!
//! A screen keeps no choice of its own. It draws what the selection becomes on it: a county is the
//! land on the map, a factory yard in Production and a gate among the ties. So what is picked on
//! one screen is picked on all of them.
//!
//! A thing is named by its game identity, never by its row in a file or its place in a list.

use babylon_kernel::geography::CountyGeoid;
use bevy::prelude::*;

use crate::atlas::{County, CountyAtlas};

/// What the player picked.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    county: Option<CountyGeoid>,
}

impl Selection {
    /// The county the player stands in: the one they picked, or the one that what they picked is in.
    #[must_use]
    pub const fn county(&self) -> Option<CountyGeoid> {
        self.county
    }

    /// Stands in `county`, or in none.
    pub const fn stand_in(&mut self, county: Option<CountyGeoid>) {
        self.county = county;
    }

    /// Whether the player stands in `county`.
    #[must_use]
    pub fn is_in(&self, county: CountyGeoid) -> bool {
        self.county == Some(county)
    }

    /// The row of the county in the atlas. `None` where the atlas doesn't draw it.
    pub(crate) fn row(&self, atlas: &CountyAtlas) -> Option<usize> {
        atlas.index_of_fips(self.county?.as_str())
    }

    /// The county as the atlas draws it.
    pub(crate) fn drawn<'a>(&self, atlas: &'a CountyAtlas) -> Option<County<'a>> {
        drawn(atlas, self.county?)
    }
}

/// `county` as the atlas draws it.
pub(crate) fn drawn(atlas: &CountyAtlas, county: CountyGeoid) -> Option<County<'_>> {
    atlas.county(atlas.index_of_fips(county.as_str())?)
}

/// The identity of an atlas row.
pub(crate) fn county_at(atlas: &CountyAtlas, row: usize) -> Option<CountyGeoid> {
    CountyGeoid::try_from(atlas.county(row)?.fips).ok()
}

/// Test support: a player who stands somewhere, and the counties the fixtures stand them in.
#[cfg(test)]
pub(crate) mod support {
    use super::{CountyGeoid, Selection};

    impl Selection {
        pub(crate) const fn of_county(county: Option<CountyGeoid>) -> Self {
            Self { county }
        }
    }

    pub(crate) fn county(code: &str) -> CountyGeoid {
        code.parse().expect("the authored code names a county")
    }

    pub(crate) fn macomb() -> CountyGeoid {
        county("26099")
    }

    pub(crate) fn washtenaw() -> CountyGeoid {
        county("26161")
    }
}
