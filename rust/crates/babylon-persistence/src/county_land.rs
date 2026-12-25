//! What each county's land is used for, counted from the 2024 national land cover map.
//!
//! `tools/make_county_land_cover_reference.py` counts the Geological Survey's 30-meter squares into the counties of
//! the lower 48 states. Alaska, Hawaii and the colonies have no yearly map, so they have no row. The table is for
//! reading only: no farm, home or acre of a campaign comes from it.
use babylon_kernel::content_digest;
use babylon_kernel::geography::CountyGeoid;
use flate2::bufread::GzDecoder;
use std::collections::BTreeMap;
use std::fmt::{Display, Formatter, Result as FmtResult};
use std::io::Read;
use std::sync::OnceLock;

const ARTIFACT: &[u8] =
    include_bytes!("../../../../src/babylon/data/reference/economy/county_land_cover_2024.csv.gz");
const SHA256: [u8; 32] = [
    65, 138, 160, 135, 16, 221, 180, 110, 91, 108, 206, 244, 235, 117, 130, 42, 128, 141, 218, 71,
    173, 111, 234, 216, 33, 234, 95, 73, 132, 151, 207, 128,
];
const ROWS: usize = 3_109;
const MAX_CSV_BYTES: u64 = 1_048_576;
/// The map's classes, one a column.
const CLASSES: usize = 16;
const HEADER: &str = "county_geoid,open_water,ice_and_snow,developed_open_space,developed_low,developed_medium,\
                      developed_high,barren,deciduous_forest,evergreen_forest,mixed_forest,shrub,grassland,\
                      pasture_and_hay,crops,woody_wetland,herbaceous_wetland";

/// One use of a county's land. Each takes some of the map's classes, and together they take every one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LandUse {
    /// Homes, workplaces, roads, and the lawns and parks between them.
    BuiltUp,
    Crops,
    PastureAndHay,
    Forest,
    GrassAndBrush,
    Wetland,
    Water,
    /// Rock, sand, clay, ice and open pits.
    Bare,
}

impl LandUse {
    /// The use that a column of the table counts toward.
    const OF: [Self; CLASSES] = [
        Self::Water,
        Self::Bare,
        Self::BuiltUp,
        Self::BuiltUp,
        Self::BuiltUp,
        Self::BuiltUp,
        Self::Bare,
        Self::Forest,
        Self::Forest,
        Self::Forest,
        Self::GrassAndBrush,
        Self::GrassAndBrush,
        Self::PastureAndHay,
        Self::Crops,
        Self::Wetland,
        Self::Wetland,
    ];
}

/// Why the table was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountyLandError {
    /// The bytes are not the ones the builder wrote.
    Digest,
    /// A line is not the table's shape; the line's number.
    Row(usize),
    /// The rows are not as many as the builder wrote.
    Count(usize),
}

impl Display for CountyLandError {
    fn fmt(&self, out: &mut Formatter<'_>) -> FmtResult {
        write!(out, "county land refused: {self:?}")
    }
}
impl std::error::Error for CountyLandError {}

/// Every mapped county's squares of land by use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CountyLand(BTreeMap<CountyGeoid, BTreeMap<LandUse, u64>>);

impl CountyLand {
    /// Each use the county has and its part of the whole in tenths of a percent, the largest first. The parts add up
    /// to 1,000. None for a county the map doesn't show.
    #[must_use]
    pub fn county(&self, geoid: CountyGeoid) -> Option<Vec<(LandUse, u16)>> {
        self.0.get(&geoid).map(tenths)
    }
}

/// The parts of the whole in tenths of a percent, rounded so that they add up: what rounding down leaves over goes to
/// the largest remainders.
fn tenths(squares: &BTreeMap<LandUse, u64>) -> Vec<(LandUse, u16)> {
    let whole: u64 = squares.values().sum();
    let mut parts: Vec<_> = squares
        .iter()
        .map(|(used, count)| (*used, count * 1_000 / whole, count * 1_000 % whole))
        .collect();
    let left = 1_000 - parts.iter().map(|part| part.1).sum::<u64>();
    parts.sort_by_key(|(used, _, rest)| (std::cmp::Reverse(*rest), *used));
    for part in parts.iter_mut().zip(0..left).map(|(part, _)| part) {
        part.1 += 1;
    }
    parts.sort_by_key(|(used, part, _)| (std::cmp::Reverse(*part), *used));
    parts
        .into_iter()
        .filter_map(|(used, part, _)| Some((used, u16::try_from(part).ok()?)))
        .collect()
}

fn parse_row(line: &str) -> Option<(CountyGeoid, BTreeMap<LandUse, u64>)> {
    let (county, counts) = line.split_once(',')?;
    let counts: Vec<u64> = counts
        .split(',')
        .map(|count| count.parse().ok())
        .collect::<Option<_>>()?;
    let counts: [u64; CLASSES] = counts.try_into().ok()?;
    let mut squares = BTreeMap::new();
    for (used, count) in LandUse::OF.into_iter().zip(counts) {
        if count > 0 {
            *squares.entry(used).or_default() += count;
        }
    }
    (!squares.is_empty()).then_some((CountyGeoid::try_from(county).ok()?, squares))
}

fn decode(bytes: &[u8]) -> Result<CountyLand, CountyLandError> {
    if content_digest::sha256_of(bytes) != SHA256 {
        return Err(CountyLandError::Digest);
    }
    let mut csv = String::new();
    GzDecoder::new(bytes)
        .take(MAX_CSV_BYTES)
        .read_to_string(&mut csv)
        .map_err(|_| CountyLandError::Row(0))?;
    let mut lines = csv.lines();
    if lines.next() != Some(HEADER) {
        return Err(CountyLandError::Row(1));
    }
    let mut table = BTreeMap::new();
    for (index, line) in lines.enumerate() {
        let (county, squares) = parse_row(line).ok_or(CountyLandError::Row(index + 2))?;
        table.insert(county, squares);
    }
    if table.len() == ROWS {
        Ok(CountyLand(table))
    } else {
        Err(CountyLandError::Count(table.len()))
    }
}

/// The packaged table, decoded once.
///
/// # Errors
/// The table's refusal, where its bytes are not the builder's.
pub fn county_land() -> Result<&'static CountyLand, CountyLandError> {
    static TABLE: OnceLock<Result<CountyLand, CountyLandError>> = OnceLock::new();
    TABLE
        .get_or_init(|| decode(ARTIFACT))
        .as_ref()
        .map_err(|error| *error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn county(geoid: &str) -> Option<Vec<(LandUse, u16)>> {
        county_land()
            .expect("the packaged table decodes")
            .county(CountyGeoid::try_from(geoid).expect("a county"))
    }

    #[test]
    fn wayne_is_built_up_and_iowa_s_grundy_is_crops() {
        let wayne = county("26163").expect("Wayne is on the map");
        assert_eq!(
            wayne[..3],
            [
                (LandUse::BuiltUp, 806),
                (LandUse::Forest, 80),
                (LandUse::Wetland, 38)
            ]
        );
        assert_eq!(
            county("19075").expect("Grundy is on the map")[0].0,
            LandUse::Crops
        );
    }

    #[test]
    fn every_county_s_parts_add_up_to_the_whole() {
        let table = county_land().expect("the packaged table decodes");
        for squares in table.0.values() {
            let parts = tenths(squares);
            assert_eq!(parts.iter().map(|part| part.1).sum::<u16>(), 1_000);
            assert!(parts.windows(2).all(|pair| pair[0].1 >= pair[1].1));
        }
    }

    #[test]
    fn a_county_with_no_yearly_map_has_no_figure() {
        assert_eq!(county("02020"), None);
        assert_eq!(county("15003"), None);
    }

    #[test]
    fn changed_bytes_are_refused() {
        let mut bytes = ARTIFACT.to_vec();
        bytes[40] ^= 1;
        assert_eq!(decode(&bytes), Err(CountyLandError::Digest));
    }
}
