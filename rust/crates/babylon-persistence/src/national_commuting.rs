//! Who lives in one county and works in another, 2016 to 2020.
//!
//! The counts are the Census Bureau's own, from the American Community Survey's county-to-county table. The share of
//! well-paid jobs of a pair is derived from the bureau's payroll record. `tools/make_county_commuting_reference.py`
//! writes the table.
use crate::national_counties::{CountyReference, NationalCountyReference};
use babylon_kernel::content_digest;
use babylon_kernel::geography::CountyGeoid;
use flate2::bufread::GzDecoder;
use std::collections::BTreeSet;
use std::fmt::{Display, Formatter, Result as FmtResult};
use std::io::Read;
use std::sync::OnceLock;

pub(crate) const ARTIFACT: &[u8] = include_bytes!(
    "../../../../src/babylon/data/reference/economy/county_commuting_reference_2020.csv.gz"
);
const SHA256: [u8; 32] = [
    57, 247, 132, 87, 179, 153, 236, 140, 151, 93, 229, 115, 30, 119, 77, 39, 48, 145, 243, 96,
    255, 5, 230, 68, 4, 177, 84, 3, 80, 171, 186, 253,
];
const HEADER: &str = "home_geoid,work_geoid,workers,margin,top_band_percent";
const ROWS: usize = 119_161;
const MAX_CSV_BYTES: u64 = 8_388_608;

/// Why the table was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NationalCommutingError {
    /// The bytes are not the ones the builder wrote.
    Digest,
    /// A line is not the table's shape, is out of order or names a county the game does not have; its number.
    Row(usize),
    /// The rows are not as many as the builder wrote, or a county has none of its people at work.
    Coverage,
}

impl Display for NationalCommutingError {
    fn fmt(&self, out: &mut Formatter<'_>) -> FmtResult {
        write!(out, "county commuting reference refused: {self:?}")
    }
}
impl std::error::Error for NationalCommutingError {}

/// The people who live in one county and work in another, or in the same one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CountyCommute {
    pub home: CountyGeoid,
    pub work: CountyGeoid,
    /// Observed: how many people.
    pub workers: u64,
    /// Observed: the survey's margin of error at 90 percent.
    pub margin: u64,
    /// Derived: of the pair's jobs on the payroll record, the percent that pay over $3,333 a month; `None` where the
    /// record has no job for the pair.
    pub top_band_percent: Option<u8>,
}

/// Every pair of counties that the survey found somebody in, by home and then by work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NationalCommutingReference {
    rows: Box<[CountyCommute]>,
}

fn parse_row(line: &str) -> Option<CountyCommute> {
    let fields: [&str; 5] = line.split(',').collect::<Vec<_>>().try_into().ok()?;
    let top_band_percent = match fields[4] {
        "" => None,
        percent => Some(percent.parse().ok().filter(|percent| *percent <= 100)?),
    };
    Some(CountyCommute {
        home: CountyGeoid::try_from(fields[0]).ok()?,
        work: CountyGeoid::try_from(fields[1]).ok()?,
        workers: fields[2].parse().ok().filter(|workers| *workers > 0)?,
        margin: fields[3].parse().ok()?,
        top_band_percent,
    })
}

impl NationalCommutingReference {
    /// # Errors
    /// Refuses other bytes than the builder's, and a table whose counties are not the game's.
    pub fn decode_captured(
        bytes: &[u8],
        counties: &NationalCountyReference,
    ) -> Result<Self, NationalCommutingError> {
        if bytes.len() != ARTIFACT.len() || content_digest::sha256_of(bytes) != SHA256 {
            return Err(NationalCommutingError::Digest);
        }
        let mut text = String::new();
        GzDecoder::new(bytes)
            .take(MAX_CSV_BYTES)
            .read_to_string(&mut text)
            .map_err(|_| NationalCommutingError::Digest)?;
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) {
            return Err(NationalCommutingError::Row(0));
        }
        let known: BTreeSet<CountyGeoid> = counties
            .counties()
            .iter()
            .map(CountyReference::geoid)
            .collect();
        let mut rows: Vec<CountyCommute> = Vec::with_capacity(ROWS);
        for (at, line) in (1..).zip(lines) {
            let row = parse_row(line).ok_or(NationalCommutingError::Row(at))?;
            let ordered = rows
                .last()
                .is_none_or(|last| (last.home, last.work) < (row.home, row.work));
            if !ordered || !known.contains(&row.home) || !known.contains(&row.work) {
                return Err(NationalCommutingError::Row(at));
            }
            rows.push(row);
        }
        let homes: BTreeSet<CountyGeoid> = rows.iter().map(|row| row.home).collect();
        if rows.len() != ROWS || homes != known {
            return Err(NationalCommutingError::Coverage);
        }
        Ok(Self {
            rows: rows.into_boxed_slice(),
        })
    }

    #[must_use]
    pub fn rows(&self) -> &[CountyCommute] {
        &self.rows
    }

    /// Observed: how many people live in the county and work in another, and how many live in another and work in it.
    #[must_use]
    pub fn out_and_in(&self, county: CountyGeoid) -> (u64, u64) {
        self.rows
            .iter()
            .filter(|row| row.home != row.work)
            .fold((0, 0), |(out, come_in), row| {
                (
                    out + if row.home == county { row.workers } else { 0 },
                    come_in + if row.work == county { row.workers } else { 0 },
                )
            })
    }
}

/// Load the packaged table. A recovered campaign uses its captured bytes.
/// # Errors
/// Refuses an unavailable or inconsistent county or commuting source.
pub fn national_commuting_reference(
) -> Result<&'static NationalCommutingReference, NationalCommutingError> {
    static REFERENCE: OnceLock<Result<NationalCommutingReference, NationalCommutingError>> =
        OnceLock::new();
    REFERENCE
        .get_or_init(|| {
            let counties = crate::national_counties::national_county_reference()
                .map_err(|_| NationalCommutingError::Coverage)?;
            NationalCommutingReference::decode_captured(ARTIFACT, counties)
        })
        .as_ref()
        .map_err(|error| *error)
}

#[cfg(test)]
mod tests {
    use super::{
        national_commuting_reference, CountyCommute, NationalCommutingError,
        NationalCommutingReference,
    };

    #[test]
    fn the_table_is_the_survey_s() {
        let table = national_commuting_reference().expect("the table loads");
        let sum = |keep: fn(&CountyCommute) -> bool| -> u64 {
            let rows = table.rows().iter().filter(|row| keep(row));
            rows.map(|row| row.workers).sum()
        };
        assert_eq!(sum(|_| true), 153_579_419);
        assert_eq!(sum(|row| row.home != row.work), 41_763_833);
        // Wayne to Oakland and Oakland to Wayne.
        let pair = |home: &str, work: &str| {
            let mut rows = table.rows().iter();
            rows.find(|row| row.home.as_str() == home && row.work.as_str() == work)
                .expect("the pair")
                .workers
        };
        let wayne = "26163".try_into().expect("a county");
        assert_eq!(table.out_and_in(wayne), (182_959, 242_549));
        assert!(pair("26163", "26125") > 100_000 && pair("26125", "26163") > 80_000);
    }

    #[test]
    fn other_bytes_are_refused() {
        let counties = crate::national_counties::national_county_reference().expect("counties");
        let mut bytes = super::ARTIFACT.to_vec();
        bytes[100] ^= 1;
        assert_eq!(
            NationalCommutingReference::decode_captured(&bytes, counties),
            Err(NationalCommutingError::Digest)
        );
    }
}
