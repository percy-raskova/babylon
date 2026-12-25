//! The industries of each county that turn what comes out of the ground into goods, 2024.
//!
//! Read from the Bureau of Labor Statistics' county jobs by `tools/make_county_industry_reference.py`. A count
//! the bureau withholds is either placed within a wider total it does publish, and says so, or left out. The
//! table is for reading only: no workplace, worker or good of a campaign comes from it.
use babylon_kernel::content_digest;
use babylon_kernel::geography::CountyGeoid;
use flate2::bufread::GzDecoder;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt::{Display, Formatter, Result as FmtResult};
use std::io::Read;
use std::sync::OnceLock;

const ARTIFACT: &[u8] = include_bytes!(
    "../../../../src/babylon/data/reference/economy/county_industry_reference_2024.csv.gz"
);
const NAMES: &str = include_str!("../../../../contracts/county_industries_v1.json");
const SHA256: [u8; 32] = [
    241, 0, 127, 129, 190, 119, 231, 100, 152, 114, 137, 17, 69, 151, 4, 132, 168, 154, 108, 157,
    32, 125, 103, 249, 128, 147, 3, 250, 190, 9, 185, 237,
];
const HEADER: &str = "county_geoid,industry,workplaces,jobs,jobs_rule";
const ROWS: usize = 33_924;
const MAX_CSV_BYTES: u64 = 4_194_304;

/// Why the table was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountyIndustryError {
    /// The bytes are not the ones the builder wrote.
    Digest,
    /// The industries' names do not parse.
    Names,
    /// A line is not the table's shape; the line's number.
    Row(usize),
    /// The rows are not as many as the builder wrote.
    Count(usize),
}

impl Display for CountyIndustryError {
    fn fmt(&self, out: &mut Formatter<'_>) -> FmtResult {
        write!(out, "county industries refused: {self:?}")
    }
}
impl std::error::Error for CountyIndustryError {}

/// How many people work in an industry of a county, by what the bureau says of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndustryJobs {
    /// Observed: the bureau's own count.
    Published(u64),
    /// Derived: filled in, within a wider total the bureau publishes.
    Placed(u64),
    /// The bureau withholds the count, and nothing published bounds it.
    Withheld,
}

impl IndustryJobs {
    /// The count, where there is one.
    #[must_use]
    pub const fn count(self) -> Option<u64> {
        match self {
            Self::Published(jobs) | Self::Placed(jobs) => Some(jobs),
            Self::Withheld => None,
        }
    }
}

/// One industry of one county.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CountyIndustry {
    /// The industry's name, as a page shows it.
    pub label: String,
    /// Observed: the bureau's count of its workplaces.
    pub workplaces: u64,
    /// The people at work in it.
    pub jobs: IndustryJobs,
}

/// Every county's industries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CountyIndustries(BTreeMap<CountyGeoid, Vec<CountyIndustry>>);

impl CountyIndustries {
    /// The county's industries: the mines, mills and plants, then the lines that carry power, gas and water.
    /// Each group has most people first, and those with no count last, most workplaces first. A county with
    /// none of them has an empty list.
    #[must_use]
    pub fn county(&self, geoid: CountyGeoid) -> &[CountyIndustry] {
        self.0.get(&geoid).map_or(&[], Vec::as_slice)
    }
}

#[derive(Deserialize)]
struct Names {
    industries: Vec<Name>,
    left_off: Vec<LeftOff>,
}

/// A row of the table that a page leaves off; the contract says why.
#[derive(Deserialize)]
struct LeftOff {
    county: String,
    industry: String,
}

#[derive(Deserialize)]
struct Name {
    key: String,
    label: String,
    /// It carries power, gas or water, and is listed after the mines, mills and plants.
    #[serde(default)]
    lines: bool,
}

fn names() -> Result<(BTreeMap<String, Name>, Vec<LeftOff>), CountyIndustryError> {
    let names: Names = serde_json::from_str(NAMES).map_err(|_| CountyIndustryError::Names)?;
    let industries = names
        .industries
        .into_iter()
        .map(|name| (name.key.clone(), name))
        .collect();
    Ok((industries, names.left_off))
}

fn parse_row(
    line: &str,
    names: &BTreeMap<String, Name>,
) -> Option<(CountyGeoid, bool, CountyIndustry)> {
    let fields: [&str; 5] = line.split(',').collect::<Vec<_>>().try_into().ok()?;
    let jobs = match (fields[3], fields[4]) {
        (count, "published") => IndustryJobs::Published(count.parse().ok()?),
        (count, "placed") => IndustryJobs::Placed(count.parse().ok()?),
        ("", "withheld") => IndustryJobs::Withheld,
        _ => return None,
    };
    let name = names.get(fields[1])?;
    Some((
        CountyGeoid::try_from(fields[0]).ok()?,
        name.lines,
        CountyIndustry {
            label: name.label.clone(),
            workplaces: fields[2].parse().ok()?,
            jobs,
        },
    ))
}

fn decode(bytes: &[u8]) -> Result<CountyIndustries, CountyIndustryError> {
    if content_digest::sha256_of(bytes) != SHA256 {
        return Err(CountyIndustryError::Digest);
    }
    let mut text = String::new();
    GzDecoder::new(bytes)
        .take(MAX_CSV_BYTES)
        .read_to_string(&mut text)
        .map_err(|_| CountyIndustryError::Digest)?;
    let (names, left_off) = names()?;
    let mut counties = BTreeMap::<CountyGeoid, Vec<(bool, CountyIndustry)>>::new();
    let (mut rows, mut dropped) = (0, 0);
    for (at, line) in text.lines().enumerate() {
        if at == 0 {
            if line != HEADER {
                return Err(CountyIndustryError::Row(0));
            }
            continue;
        }
        let (county, lines, industry) =
            parse_row(line, &names).ok_or(CountyIndustryError::Row(at))?;
        rows += 1;
        if left_off
            .iter()
            .any(|row| line.starts_with(&format!("{},{},", row.county, row.industry)))
        {
            dropped += 1;
        } else {
            counties.entry(county).or_default().push((lines, industry));
        }
    }
    if rows != ROWS {
        return Err(CountyIndustryError::Count(rows));
    }
    if dropped != left_off.len() {
        return Err(CountyIndustryError::Names);
    }
    let sorted = counties.into_iter().map(|(county, mut industries)| {
        industries.sort_by(|(a_lines, a), (b_lines, b)| {
            (a_lines, b.jobs.count(), b.workplaces, &a.label).cmp(&(
                b_lines,
                a.jobs.count(),
                a.workplaces,
                &b.label,
            ))
        });
        let industries = industries.into_iter().map(|(_, row)| row).collect();
        (county, industries)
    });
    Ok(CountyIndustries(sorted.collect()))
}

/// The packaged table, decoded once.
///
/// # Errors
/// Refuses changed bytes and rows out of shape.
pub fn county_industries() -> Result<&'static CountyIndustries, CountyIndustryError> {
    static TABLE: OnceLock<Result<CountyIndustries, CountyIndustryError>> = OnceLock::new();
    TABLE
        .get_or_init(|| decode(ARTIFACT))
        .as_ref()
        .map_err(|error| *error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn county(geoid: &str) -> &'static [CountyIndustry] {
        county_industries()
            .expect("the packaged table decodes")
            .county(CountyGeoid::try_from(geoid).expect("a county"))
    }

    #[test]
    fn wayne_leads_with_its_car_plants() {
        let wayne = county("26163");
        assert_eq!(wayne[0].label, "Car and truck plants");
        assert_eq!(wayne[0].workplaces, 28);
        assert_eq!(wayne[0].jobs, IndustryJobs::Published(25_938));
        assert_eq!(wayne[1].label, "Car parts and bodies");
    }

    #[test]
    fn plants_come_before_lines_and_a_blank_count_comes_last_in_each() {
        let labels = |geoid: &str| -> Vec<&str> {
            county(geoid).iter().map(|row| row.label.as_str()).collect()
        };
        let wayne = county("26163");
        let power = wayne
            .iter()
            .position(|row| row.label == "Power stations")
            .expect("Wayne has power stations");
        assert_eq!(wayne[power].jobs, IndustryJobs::Withheld);
        assert!(wayne[power..]
            .iter()
            .all(|row| row.jobs == IndustryJobs::Withheld));
        assert_eq!(
            labels("26163")[wayne.len() - 3..],
            [
                "Gas supply",
                "Power lines and supply",
                "Water and sewer works"
            ]
        );
        assert_eq!(
            labels("04011"),
            [
                "Copper, nickel, lead and zinc mines",
                "Gold, silver and other metal mines",
                "Water and sewer works",
                "Gas supply",
                "Power lines and supply",
            ]
        );
    }

    /// The bureau files a workplace in Wayne under copper mining, and Wayne has no copper mine.
    #[test]
    fn a_mine_that_is_no_mine_is_left_off() {
        assert!(county("26163")
            .iter()
            .all(|row| !row.label.starts_with("Copper, nickel")));
        assert!(county("04007")
            .iter()
            .any(|row| row.label.starts_with("Copper, nickel")));
    }

    #[test]
    fn a_county_with_none_has_an_empty_list() {
        assert_eq!(county("15005"), []);
    }

    #[test]
    fn changed_bytes_are_refused() {
        let mut bytes = ARTIFACT.to_vec();
        bytes[40] ^= 1;
        assert_eq!(decode(&bytes), Err(CountyIndustryError::Digest));
    }
}
