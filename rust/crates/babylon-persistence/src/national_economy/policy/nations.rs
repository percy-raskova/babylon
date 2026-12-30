//! The `[nations]` table (ADR480): the nations of a county's people, by household group, and how far the settler
//! program moves in a period.

use super::admission::RawPace;
use super::NationalGamePolicyError as Error;
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::ORDINARY_CHANCE;
use babylon_practice_contract::{FactionBreakUp, FactionKind, OrganizerFactionTerms};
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
    /// The militia that acts for the settler program, where the county can grow one (ADR481), with what a lost fight
    /// costs it and what breaks it up (ADR507): tuned numbers, read from `[pace]`.
    pub militia: Option<OrganizerFactionTerms>,
    pub nations: Vec<GameNation>,
    /// How everyone no nation is named for fares with employers (ADR482).
    pub unnamed: NationChances,
    /// How many of their households own their home, and of a nation that no count says it of, in basis points (ADR436).
    pub owns_bps: u64,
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
    /// How many of its households own their home in the county, in basis points (ADR436).
    pub owns_bps: u64,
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
    /// How often one with a prison record is called back beside one of the same nation without.
    called_with_record_bps: u64,
    /// Of the people of the table's nations whom `record_bps` leaves out, and of everyone unnamed, who has a record.
    record_bps: u64,
    work_source: String,
    /// Of the county's households, those that own their home.
    owns_bps: u64,
    homes_source: String,
    arrests: RawArrests,
    council: Option<GameOwnersCouncil>,
    nation: Vec<RawNation>,
}

/// How the police of the county choose whom they arrest: one policy at a time, by its name (ADR486).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum ArrestPolicy {
    /// They go on arresting as the count of the people held says they have.
    ByTheRecord,
    /// They arrest people of every nation alike.
    Alike,
}

/// The policy, and the count of the people held that it goes by.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawArrests {
    policy: ArrestPolicy,
    /// The key of the nation that was counted.
    nation: String,
    /// Of the people held in the county's jail, those of the nation, and of the county's residents, in basis points.
    held_bps: u64,
    residents_bps: u64,
    source: String,
}

impl RawArrests {
    /// How often one of the nation's people is arrested beside anyone else, in ten-thousandths: the people held for
    /// each resident of the nation over the people held for each other resident.
    fn often(&self) -> Option<u64> {
        let part = |bps: u64| (1..10_000).contains(&bps).then_some(bps);
        let (held, residents) = (part(self.held_bps)?, part(self.residents_bps)?);
        if self.policy == ArrestPolicy::Alike {
            return Some(ORDINARY_CHANCE);
        }
        let others = residents * (10_000 - held);
        Some((ORDINARY_CHANCE * held * (10_000 - residents) + others / 2) / others)
    }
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
    /// Of its households, those that own their home; the county's own share where no count says.
    owns_bps: Option<u64>,
    source: String,
}

const fn ordinary() -> u64 {
    ORDINARY_CHANCE
}

/// What a lost fight costs the county's militia, and when it comes and what breaks it up: seven tuned numbers of `[pace]`, each there with
/// its unit and its reason.
fn militia_terms(pace: Option<&RawPace>) -> Result<OrganizerFactionTerms, Error> {
    let pace = pace.ok_or_else(|| Error::Profile("nations.militia without pace".to_owned()))?;
    let terms = OrganizerFactionTerms {
        kind: FactionKind::FascistVehicle,
        beaten_leave_one_in: RawPace::of(
            pace.militia_leaves_one_in.as_ref(),
            "militia_leaves_one_in",
        )?,
        beaten_out_periods: RawPace::of(pace.militia_out_periods.as_ref(), "militia_out_periods")?,
        comes_from_people: RawPace::of(
            pace.militia_comes_from_people.as_ref(),
            "militia_comes_from_people",
        )?,
        break_up: FactionBreakUp {
            losses: RawPace::of(
                pace.militia_breaks_up_at_losses.as_ref(),
                "militia_breaks_up_at_losses",
            )?,
            within_periods: RawPace::of(
                pace.militia_breaks_up_within_periods.as_ref(),
                "militia_breaks_up_within_periods",
            )?,
            under_people: RawPace::of(
                pace.militia_breaks_up_under_people.as_ref(),
                "militia_breaks_up_under_people",
            )?,
            gone_periods: RawPace::of(pace.militia_gone_periods.as_ref(), "militia_gone_periods")?,
        },
    };
    if terms.sound() {
        Ok(terms)
    } else {
        Err(Error::Profile("nations.militia".to_owned()))
    }
}

/// Whether every chance is one, and nobody is turned away for good or picked out more than ten times as often.
fn within_bounds(work: NationChances) -> bool {
    let parts = [
        work.called,
        work.called_with_record,
        work.looking_at_first,
        work.record_at_first,
    ];
    let often = 1..=10 * ORDINARY_CHANCE;
    parts.iter().all(|part| *part <= ORDINARY_CHANCE)
        && work.called > 0
        && work.called_with_record > 0
        && often.contains(&work.let_go)
        && often.contains(&work.arrested)
}

impl RawNations {
    /// Whether the table names a council of the oppressed nations' owners (ADR484).
    pub(super) const fn has_council(&self) -> bool {
        self.council.is_some()
    }

    /// The table admitted: one settler nation and never an oppressed one, the same groups in every row, and no
    /// group's persons counted past the whole.
    pub(super) fn admit(self, pace: Option<&RawPace>) -> Result<GameNationsPolicy, Error> {
        if self.evidence_class != "Designed" {
            return Err(Error::Evidence);
        }
        let militia = self.militia.then(|| militia_terms(pace)).transpose()?;
        let county = CountyGeoid::try_from(self.county.as_str()).map_err(|_| Error::Location)?;
        let work = |called: u64, let_go: u64, looking: u64, record: Option<u64>| NationChances {
            called,
            called_with_record: self.called_with_record_bps,
            let_go,
            looking_at_first: looking,
            record_at_first: record.unwrap_or(self.record_bps),
            arrested: ORDINARY_CHANCE,
        };
        let refused = || Error::Profile("nations".into());
        let arrested = self.arrests.often().ok_or_else(refused)?;
        if !self.nation.iter().any(|row| row.key == self.arrests.nation) {
            return Err(refused());
        }
        let sourced = [
            &self.groups_source,
            &self.work_source,
            &self.homes_source,
            &self.arrests.source,
        ]
        .into_iter()
        .chain(self.nation.iter().map(|row| &row.source))
        .all(|text| !text.trim().is_empty());
        let nations: Vec<GameNation> = self
            .nation
            .into_iter()
            .map(|row| GameNation {
                work: NationChances {
                    arrested: if row.key == self.arrests.nation {
                        arrested
                    } else {
                        ORDINARY_CHANCE
                    },
                    ..work(
                        row.called_bps,
                        row.let_go_bps,
                        row.looking_bps,
                        row.record_bps,
                    )
                },
                key: row.key,
                oppressed: row.oppressed,
                settler: row.settler,
                persons_bps: row.persons_bps,
                also_counted_bps: row.also_counted_bps,
                owns_bps: row.owns_bps.unwrap_or(self.owns_bps),
            })
            .collect();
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
            .all(within_bounds);
        let sound = sourced
            && chances
            && (1..=10_000).contains(&self.step_bps)
            && (1..=10_000).contains(&self.owns_bps)
            && nations.iter().all(|row| row.owns_bps <= 10_000)
            && self.council.is_none_or(|council| {
                (1..=council.most_bps).contains(&council.step_bps) && council.most_bps <= 10_000
            })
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
            return Err(refused());
        }
        Ok(GameNationsPolicy {
            county,
            step_bps: self.step_bps,
            militia,
            nations,
            unnamed,
            owns_bps: self.owns_bps,
            council: self.council,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::*;

    const TABLE: &str = r#"
evidence_class = "Designed"
county = "26163"
step_bps = 1000
groups_source = "a source"
called_with_record_bps = 5400
record_bps = 590
work_source = "a source"
owns_bps = 6400
homes_source = "a source"
arrests = { policy = "by-the-record", nation = "black", held_bps = 7600, residents_bps = 3800, source = "a source" }
nation = [
    { key = "settler", oppressed = false, settler = true, persons_bps = { earning-owner = 6000 }, source = "a source" },
    { key = "black", oppressed = true, settler = false, persons_bps = { earning-owner = 3500 }, called_bps = 7400, let_go_bps = 18000, looking_bps = 1370, record_bps = 2342, owns_bps = 4700, source = "a source" },
    { key = "migrants", oppressed = true, settler = false, persons_bps = { earning-owner = 1000 }, also_counted_bps = 5000, source = "a source" },
]
"#;

    fn admit(table: &str) -> Result<GameNationsPolicy, Error> {
        toml::from_str::<RawNations>(table)
            .expect("the table parses")
            .admit(None)
    }

    #[test]
    fn people_counted_twice_do_not_fill_a_group_twice() {
        let policy = admit(TABLE).expect("the table is sound");
        assert_eq!(policy.nations[2].own_weight("earning-owner"), 5_000_000);
        let refused = Err(Error::Profile("nations".into()));
        assert_eq!(admit(&TABLE.replace("= 5000", "= 4999")), refused);
    }

    /// The seven numbers of `[pace]` a militia plays by, with `value` in the place of the one called `key`.
    fn pace(key: &str, value: u32) -> RawPace {
        let rows = [
            ("police_abroad", 150),
            ("movements_abroad", 12),
            ("militia_leaves_one_in", 4),
            ("militia_out_periods", 1),
            ("militia_comes_from_people", 12),
            ("militia_breaks_up_at_losses", 2),
            ("militia_breaks_up_within_periods", 3),
            ("militia_breaks_up_under_people", 12),
            ("militia_gone_periods", 13),
        ];
        let mut text = String::new();
        for (name, usual) in rows {
            let value = if name == key { value } else { usual };
            let row = "unit = \"u\"\ntarget = \"t\"\nreason = \"r\"\nrecord = \"d\"\n";
            writeln!(text, "[{name}]\nvalue = {value}\n{row}").expect("text takes a line");
        }
        toml::from_str(&text).expect("the rows are whole")
    }

    /// What a beaten militia loses and what breaks it up are a mod's to set, down to one that never breaks up. A
    /// militia without its numbers is refused, and a table without a militia asks for none.
    #[test]
    fn a_militia_plays_by_the_tuned_numbers() {
        let with = TABLE.replace("step_bps = 1000", "step_bps = 1000\nmilitia = true");
        let read = |pace: Option<&RawPace>| {
            let raw: RawNations = toml::from_str(&with).expect("the table parses");
            raw.admit(pace).map(|policy| {
                let terms = policy.militia.expect("a militia");
                let up = terms.break_up;
                [
                    terms.beaten_leave_one_in,
                    terms.beaten_out_periods,
                    terms.comes_from_people,
                    up.losses,
                    up.within_periods,
                    up.under_people,
                    up.gone_periods,
                ]
            })
        };
        assert_eq!(read(Some(&pace("", 0))), Ok([4, 1, 12, 2, 3, 12, 13]));
        assert_eq!(
            read(Some(&pace("militia_breaks_up_at_losses", 0))),
            Ok([4, 1, 12, 0, 3, 12, 13])
        );
        assert_eq!(
            read(Some(&pace("militia_comes_from_people", 0))),
            Ok([4, 1, 0, 2, 3, 12, 13]),
            "a mod's militia may come as soon as it outnumbers us"
        );
        for (key, value) in [
            ("militia_leaves_one_in", 0),
            ("militia_out_periods", 14),
            ("militia_breaks_up_at_losses", 14),
            ("militia_breaks_up_within_periods", 14),
            ("militia_gone_periods", 53),
        ] {
            let refused = Err(Error::Profile("nations.militia".into()));
            assert_eq!(read(Some(&pace(key, value))), refused, "{key}");
        }
        assert!(read(None).is_err());
        assert_eq!(admit(TABLE).expect("sound").militia, None);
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

    /// ADR486: the policy has a name, and its number is the two counts beside it.
    #[test]
    fn whom_the_police_arrest_is_a_policy_with_a_name() {
        let arrested = |from: &str, to: &str| {
            admit(&TABLE.replace(from, to)).map(|policy| {
                let rows = policy.nations.iter().map(|row| row.work.arrested);
                rows.collect::<Vec<_>>()
            })
        };
        assert_eq!(arrested("", ""), Ok(vec![10_000, 51_667, 10_000]));
        assert_eq!(arrested("by-the-record", "alike"), Ok(vec![10_000; 3]));
        // A jail that holds a nation as the county counts it arrests nobody more often.
        assert_eq!(
            arrested("held_bps = 7600", "held_bps = 3800"),
            Ok(vec![10_000; 3])
        );
        let refused = Err(Error::Profile("nations".into()));
        for (from, to) in [
            ("held_bps = 7600", "held_bps = 10000"),
            ("residents_bps = 3800", "residents_bps = 0"),
            ("nation = \"black\", held", "nation = \"nobody\", held"),
            (
                "residents_bps = 3800, source = \"a source\"",
                "residents_bps = 3800, source = \" \"",
            ),
        ] {
            assert_eq!(arrested(from, to), refused, "{to}");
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
            arrested: 10_000,
        };
        let works: Vec<_> = policy.nations.iter().map(|row| row.work).collect();
        let anyone = of(10_000, 10_000, 0, 590);
        let black = NationChances {
            arrested: 51_667,
            ..of(7_400, 18_000, 1_370, 2_342)
        };
        assert_eq!(works, [anyone, black, anyone]);
        assert_eq!(policy.unnamed, anyone);
        let owns: Vec<_> = policy.nations.iter().map(|row| row.owns_bps).collect();
        assert_eq!(
            (owns, policy.owns_bps),
            (vec![6_400, 4_700, 6_400], 6_400),
            "a nation no count says it of owns as the county does"
        );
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
            ("owns_bps = 6400", "owns_bps = 0"),
            ("owns_bps = 4700", "owns_bps = 10001"),
            ("homes_source = \"a source\"", "homes_source = \" \""),
            ("{ earning-owner = 3500 }", "{ no-earner-owner = 3500 }"),
        ] {
            assert_eq!(admit(&TABLE.replace(from, to)), refused, "{to}");
        }
    }
}
