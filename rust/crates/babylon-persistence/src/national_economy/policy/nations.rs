//! The `[nations]` table (ADR480): the nations of a county's people, by household group, and how far the settler
//! program moves in a period.

use super::NationalGamePolicyError as Error;
use babylon_kernel::geography::CountyGeoid;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// The key of the people no nation is named for, whom the opening counts itself.
pub(crate) const UNNAMED: &str = "unnamed";

/// A county's nations as the game opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameNationsPolicy {
    pub county: CountyGeoid,
    /// How far the settler program's cut moves in a period, in basis points.
    pub step_bps: u64,
    /// Whether the county can grow a militia that acts for the settler program (ADR481).
    pub militia: bool,
    pub nations: Vec<GameNation>,
}

/// One nation, or one national minority, of the county.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameNation {
    pub key: String,
    /// Whether it is held down here.
    pub oppressed: bool,
    /// Whether it is the nation that the settler program pays.
    pub settler: bool,
    /// Of each household group's persons, those who belong, in basis points, by the group's budget label.
    pub persons_bps: BTreeMap<String, u64>,
    /// Of its own persons, those whom another nation of the table counts too, in basis points.
    pub also_counted_bps: u64,
}

impl GameNation {
    /// The share of a group's persons this nation alone stands for, in basis points of basis points.
    pub(crate) fn own_weight(&self, label: &str) -> u64 {
        self.persons_bps.get(label).copied().unwrap_or(0) * (10_000 - self.also_counted_bps)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawNations {
    evidence_class: String,
    county: String,
    step_bps: u64,
    #[serde(default)]
    militia: bool,
    groups_source: String,
    nation: Vec<RawNation>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawNation {
    key: String,
    oppressed: bool,
    settler: bool,
    persons_bps: BTreeMap<String, u64>,
    #[serde(default)]
    also_counted_bps: u64,
    source: String,
}

impl RawNations {
    /// The table admitted: one settler nation and never an oppressed one, the same groups in every row, and no
    /// group's persons counted past the whole.
    pub(super) fn admit(self) -> Result<GameNationsPolicy, Error> {
        if self.evidence_class != "Designed" {
            return Err(Error::Evidence);
        }
        let county = CountyGeoid::try_from(self.county.as_str()).map_err(|_| Error::Location)?;
        let sourced = std::iter::once(&self.groups_source)
            .chain(self.nation.iter().map(|row| &row.source))
            .all(|text| !text.trim().is_empty());
        let nations: Vec<GameNation> = self
            .nation
            .into_iter()
            .map(|row| GameNation {
                key: row.key,
                oppressed: row.oppressed,
                settler: row.settler,
                persons_bps: row.persons_bps,
                also_counted_bps: row.also_counted_bps,
            })
            .collect();
        let keys: BTreeSet<&str> = nations.iter().map(|row| row.key.as_str()).collect();
        let groups: BTreeSet<&String> = nations
            .iter()
            .flat_map(|row| row.persons_bps.keys())
            .collect();
        let sound = sourced
            && (1..=10_000).contains(&self.step_bps)
            && !groups.is_empty()
            && keys.len() == nations.len()
            && keys
                .iter()
                .all(|key| *key != UNNAMED && super::homes::key(key))
            && nations.iter().filter(|row| row.settler).count() == 1
            && nations.iter().any(|row| row.oppressed)
            && nations.iter().all(|row| {
                !(row.settler && row.oppressed)
                    && row.also_counted_bps < 10_000
                    && row.persons_bps.len() == groups.len()
                    && row.persons_bps.values().all(|share| *share <= 10_000)
            })
            && groups.iter().all(|group| {
                nations.iter().map(|row| row.own_weight(group)).sum::<u64>() <= 100_000_000
            });
        if !sound {
            return Err(Error::Profile("nations".into()));
        }
        Ok(GameNationsPolicy {
            county,
            step_bps: self.step_bps,
            militia: self.militia,
            nations,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = r#"
evidence_class = "Designed"
county = "26163"
step_bps = 1000
groups_source = "a source"
nation = [
    { key = "settler", oppressed = false, settler = true, persons_bps = { earning-owner = 6000 }, source = "a source" },
    { key = "black", oppressed = true, settler = false, persons_bps = { earning-owner = 3500 }, source = "a source" },
    { key = "migrants", oppressed = true, settler = false, persons_bps = { earning-owner = 1000 }, also_counted_bps = 5000, source = "a source" },
]
"#;

    fn admit(table: &str) -> Result<GameNationsPolicy, Error> {
        toml::from_str::<RawNations>(table)
            .expect("the table parses")
            .admit()
    }

    #[test]
    fn people_counted_twice_do_not_fill_a_group_twice() {
        let policy = admit(TABLE).expect("the table is sound");
        assert_eq!(policy.nations[2].own_weight("earning-owner"), 5_000_000);
        let refused = Err(Error::Profile("nations".into()));
        assert_eq!(admit(&TABLE.replace("= 5000", "= 4999")), refused);
    }

    #[test]
    fn a_table_without_one_settler_nation_is_refused() {
        let refused = Err(Error::Profile("nations".into()));
        for (from, to) in [
            ("settler = true", "settler = false"),
            ("oppressed = false", "oppressed = true"),
            (
                "oppressed = true, settler = false",
                "oppressed = false, settler = true",
            ),
            ("\"black\"", "\"unnamed\""),
            ("step_bps = 1000", "step_bps = 0"),
            ("{ earning-owner = 3500 }", "{ no-earner-owner = 3500 }"),
        ] {
            assert_eq!(admit(&TABLE.replace(from, to)), refused, "{to}");
        }
    }
}
