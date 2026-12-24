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
    /// The county's industries, most people first; those with no count come last, most workplaces first. A
    /// county with none of them has an empty list.
    #[must_use]
    pub fn county(&self, geoid: CountyGeoid) -> &[CountyIndustry] {
        self.0.get(&geoid).map_or(&[], Vec::as_slice)
    }
}

#[derive(Deserialize)]
struct Names {
    industries: Vec<Name>,
}

#[derive(Deserialize)]
struct Name {
    key: String,
    label: String,
}

fn names() -> Result<BTreeMap<String, String>, CountyIndustryError> {
    let names: Names = serde_json::from_str(NAMES).map_err(|_| CountyIndustryError::Names)?;
    Ok(names
        .industries
        .into_iter()
        .map(|name| (name.key, name.label))
        .collect())
}

fn parse_row(
    line: &str,
    names: &BTreeMap<String, String>,
) -> Option<(CountyGeoid, CountyIndustry)> {
    let fields: [&str; 5] = line.split(',').collect::<Vec<_>>().try_into().ok()?;
    let jobs = match (fields[3], fields[4]) {
        (count, "published") => IndustryJobs::Published(count.parse().ok()?),
        (count, "placed") => IndustryJobs::Placed(count.parse().ok()?),
        ("", "withheld") => IndustryJobs::Withheld,
        _ => return None,
    };
    Some((
        CountyGeoid::try_from(fields[0]).ok()?,
        CountyIndustry {
            label: names.get(fields[1])?.clone(),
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
    let names = names()?;
    let mut counties = BTreeMap::<CountyGeoid, Vec<CountyIndustry>>::new();
    let mut rows = 0;
    for (at, line) in text.lines().enumerate() {
        if at == 0 {
            if line != HEADER {
                return Err(CountyIndustryError::Row(0));
            }
            continue;
        }
        let (county, industry) = parse_row(line, &names).ok_or(CountyIndustryError::Row(at))?;
        counties.entry(county).or_default().push(industry);
        rows += 1;
    }
    if rows != ROWS {
        return Err(CountyIndustryError::Count(rows));
    }
    for industries in counties.values_mut() {
        industries.sort_by(|a, b| {
            (b.jobs.count(), b.workplaces, &a.label).cmp(&(a.jobs.count(), a.workplaces, &b.label))
        });
    }
    Ok(CountyIndustries(counties))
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
    fn a_count_nothing_bounds_is_left_out_and_comes_last() {
        let wayne = county("26163");
        let power = wayne
            .iter()
            .find(|row| row.label == "Power stations")
            .expect("Wayne has power stations");
        assert_eq!(power.jobs, IndustryJobs::Withheld);
        let first_blank = wayne
            .iter()
            .position(|row| row.jobs == IndustryJobs::Withheld)
            .expect("one is withheld");
        assert!(wayne[first_blank..]
            .iter()
            .all(|row| row.jobs == IndustryJobs::Withheld));
    }

    #[test]
    fn a_county_with_none_has_an_empty_list() {
        assert!(county("15005").is_empty());
    }

    #[test]
    fn changed_bytes_are_refused() {
        let mut bytes = ARTIFACT.to_vec();
        bytes[40] ^= 1;
        assert_eq!(decode(&bytes), Err(CountyIndustryError::Digest));
    }
}
