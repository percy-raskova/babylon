//! The `[nations]` table (ADR480): the nations of a county's people, by household group, and how far the settler
//! program moves in a period.

use super::NationalGamePolicyError as Error;
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::ORDINARY_CHANCE;
use babylon_practice_contract::{FactionKind, OrganizerFactionTerms};
use babylon_tick::nation_work::NationChances;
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
    /// Of a militia's people beaten in a fight, one in this many leaves for good (ADR481).
    pub militia_leaves_one_in: u64,
    /// The periods the rest of them sit out after it.
    pub militia_out_periods: u64,
    pub nations: Vec<GameNation>,
    /// How everyone no nation is named for fares with employers (ADR482).
    pub unnamed: NationChances,
    /// The council of the oppressed nations' owners, where the county has one (ADR484).
    pub council: Option<GameOwnersCouncil>,
}

/// How a county buys the oppressed nations' owners off with contracts out of its police force's pay (ADR484), in basis
/// points of that pay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameOwnersCouncil {
    /// How far the part moves in a period.
    pub step_bps: u64,
    /// The most it can be.
    pub most_bps: u64,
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
    /// How its people fare with employers (ADR482).
    pub work: NationChances,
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
    #[serde(default = "one_in_four")]
    militia_leaves_one_in: u64,
    #[serde(default = "one_period")]
    militia_out_periods: u64,
    groups_source: String,
    /// How often one with a prison record is called back beside one of the same nation without.
    called_with_record_bps: u64,
    /// Of the people of the table's nations whom `record_bps` leaves out, and of everyone unnamed, who has a record.
    record_bps: u64,
    work_source: String,
    council: Option<GameOwnersCouncil>,
    nation: Vec<RawNation>,
}

/// What a table that doesn't say plays with: the numbers the Director approved (25 December 2026).
const fn one_in_four() -> u64 {
    4
}

const fn one_period() -> u64 {
    1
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
    /// How often one of its people is called back beside someone nobody turns away.
    #[serde(default = "ordinary")]
    called_bps: u64,
    /// How often one of them is let go beside anyone else.
    #[serde(default = "ordinary")]
    let_go_bps: u64,
    /// Of those who work or look for work, who looks as the game opens; the county's own share where no count says.
    #[serde(default)]
    looking_bps: u64,
    record_bps: Option<u64>,
    source: String,
}

const fn ordinary() -> u64 {
    ORDINARY_CHANCE
}

impl RawNations {
    /// Whether the table names a council of the oppressed nations' owners (ADR484).
    pub(super) const fn has_council(&self) -> bool {
        self.council.is_some()
    }

    /// The table admitted: one settler nation and never an oppressed one, the same groups in every row, and no
    /// group's persons counted past the whole.
    pub(super) fn admit(self) -> Result<GameNationsPolicy, Error> {
        if self.evidence_class != "Designed" {
            return Err(Error::Evidence);
        }
        let county = CountyGeoid::try_from(self.county.as_str()).map_err(|_| Error::Location)?;
        let work = |called: u64, let_go: u64, looking: u64, record: Option<u64>| NationChances {
            called,
            called_with_record: self.called_with_record_bps,
            let_go,
            looking_at_first: looking,
            record_at_first: record.unwrap_or(self.record_bps),
        };
        let sourced = [&self.groups_source, &self.work_source]
            .into_iter()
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
                work: work(
                    row.called_bps,
                    row.let_go_bps,
                    row.looking_bps,
                    row.record_bps,
                ),
            })
            .collect();
        let faction = OrganizerFactionTerms {
            kind: FactionKind::FascistVehicle,
            beaten_leave_one_in: self.militia_leaves_one_in,
            beaten_out_periods: self.militia_out_periods,
        };
        let keys: BTreeSet<&str> = nations.iter().map(|row| row.key.as_str()).collect();
        let groups: BTreeSet<&String> = nations
            .iter()
            .flat_map(|row| row.persons_bps.keys())
            .collect();
        let unnamed = work(ORDINARY_CHANCE, ORDINARY_CHANCE, 0, None);
        let chances = nations
            .iter()
            .map(|row| row.work)
            .chain([unnamed])
            .all(|work| {
                let parts = [
                    work.called,
                    work.called_with_record,
                    work.looking_at_first,
                    work.record_at_first,
                ];
                parts.iter().all(|part| *part <= ORDINARY_CHANCE)
                    && work.called > 0
                    && work.called_with_record > 0
                    && (1..=10 * ORDINARY_CHANCE).contains(&work.let_go)
            });
        let sound = sourced
            && chances
            && (1..=10_000).contains(&self.step_bps)
            && self.council.is_none_or(|council| {
                (1..=council.most_bps).contains(&council.step_bps) && council.most_bps <= 10_000
            })
            && faction.sound()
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
            militia_leaves_one_in: self.militia_leaves_one_in,
            militia_out_periods: self.militia_out_periods,
            nations,
            unnamed,
            council: self.council,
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
called_with_record_bps = 5400
record_bps = 590
work_source = "a source"
nation = [
    { key = "settler", oppressed = false, settler = true, persons_bps = { earning-owner = 6000 }, source = "a source" },
    { key = "black", oppressed = true, settler = false, persons_bps = { earning-owner = 3500 }, called_bps = 7400, let_go_bps = 18000, looking_bps = 1370, record_bps = 2342, source = "a source" },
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

    /// A mod says what a beaten militia loses; a table that is silent plays with one in four and one period.
    #[test]
    fn a_table_sets_what_a_beaten_militia_loses() {
        let losses = |more: &str| {
            let table = TABLE.replace("step_bps = 1000", &format!("step_bps = 1000\n{more}"));
            admit(&table).map(|policy| (policy.militia_leaves_one_in, policy.militia_out_periods))
        };
        assert_eq!(losses("militia = true"), Ok((4, 1)));
        assert_eq!(
            losses("militia_leaves_one_in = 2\nmilitia_out_periods = 3"),
            Ok((2, 3))
        );
        let refused = Err(Error::Profile("nations".into()));
        assert_eq!(losses("militia_leaves_one_in = 0"), refused);
        assert_eq!(losses("militia_out_periods = 14"), refused);
    }

    #[test]
    fn a_council_s_contracts_move_by_a_step_up_to_a_most() {
        let with =
            |council: &str| admit(&TABLE.replace("nation = [", &format!("{council}\nnation = [")));
        let policy = with("council = { step_bps = 100, most_bps = 1000 }").expect("sound");
        let council = policy.council.expect("a council");
        assert_eq!((council.step_bps, council.most_bps), (100, 1_000));
        assert_eq!(admit(TABLE).expect("sound").council, None);
        for (step, most) in [(0, 1_000), (1_001, 1_000), (100, 10_001)] {
            assert_eq!(
                with(&format!(
                    "council = {{ step_bps = {step}, most_bps = {most} }}"
                )),
                Err(Error::Profile("nations".into()))
            );
        }
    }

    #[test]
    fn a_nation_with_no_figure_of_its_own_fares_as_everyone_does() {
        let policy = admit(TABLE).expect("the table is sound");
        let of = |called, let_go, looking_at_first, record_at_first| NationChances {
            called,
            called_with_record: 5_400,
            let_go,
            looking_at_first,
            record_at_first,
        };
        let works: Vec<_> = policy.nations.iter().map(|row| row.work).collect();
        let anyone = of(10_000, 10_000, 0, 590);
        assert_eq!(works, [anyone, of(7_400, 18_000, 1_370, 2_342), anyone]);
        assert_eq!(policy.unnamed, anyone);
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
            ("called_bps = 7400", "called_bps = 0"),
            ("called_bps = 7400", "called_bps = 10001"),
            ("let_go_bps = 18000", "let_go_bps = 0"),
            ("record_bps = 590", "record_bps = 10001"),
            ("{ earning-owner = 3500 }", "{ no-earner-owner = 3500 }"),
        ] {
            assert_eq!(admit(&TABLE.replace(from, to)), refused, "{to}");
        }
    }
}
