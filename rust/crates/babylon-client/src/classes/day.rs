//! Everybody's hours of one turn, from the Earth down to a household group (ADR573).
//!
//! A place's hours are the sum of those of the places in it, so going up is adding, and going down opens a sum into what
//! it was made of. Nothing here divides one: a place that the reading has no parts of says so. This module holds no
//! system, and `super::day_sheet` draws what it says.

use std::collections::{BTreeMap, BTreeSet};

use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::FinalDemandPrincipalId;
use babylon_persistence::national_economy::World;
use babylon_persistence::national_household_allocation::HouseholdBudgetKey;
use babylon_persistence::observer_reader::{
    Day, Everybody, GroupDay, ObserverEconomyError, Priced,
};
use bevy::prelude::{Color, Resource};

use super::homes::Homes;
use super::standing::{Kinds, Standing};
use super::topology::Topology;
use crate::atlas::CountyAtlas;
use crate::household_names;
use crate::human_numbers;
use crate::map::UsState;
use crate::observer_map3d::money_map::rail;
use crate::observer_theme as theme;
use crate::selection::{self, Thing};

/// How many parts of a place show before the rest are told as one sum, and how small a part of its people joins that sum
/// even before.
const PARTS: usize = 7;
const SMALL_ONE_IN: u64 = 1_000;

/// How far up the player looks. The county is the one of the selection, so only the levels over it are kept here.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Level {
    Earth,
    Country,
    State(UsState),
    /// The county where the player stands.
    #[default]
    County,
}

impl Level {
    /// What the parts of the place are called.
    const fn parts(self) -> &'static str {
        match self {
            Self::Earth => "countries and regions",
            Self::Country => "states",
            Self::State(_) => "counties",
            Self::County => "household groups",
        }
    }
}

/// Whether all the parts of the place show, or the largest and one sum of the others.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct AllParts(pub(crate) bool);

/// Whose hours a row tells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Whose {
    /// Everybody of this level.
    Level(Level),
    County(CountyGeoid),
    /// A household group that every other screen knows too.
    Group(FinalDemandPrincipalId),
    /// A household group of another county than the one that the other screens read.
    Home,
    /// A country or a region abroad. The reading has no parts of it.
    Abroad(EconomicLocation),
    /// The sum of the parts that don't show by themselves.
    Others,
    /// The countries that stand on one side of what the first world draws from the third.
    World(World),
}

impl Whose {
    /// Whether the row is of the thing that is picked.
    fn is_picked(&self, picked: Option<&Thing>) -> bool {
        match (self, picked) {
            (Self::Group(home), Some(Thing::Group(picked))) => home == picked,
            (Self::Abroad(EconomicLocation::Foreign(region)), Some(Thing::Region(picked))) => {
                region == picked
            }
            _ => false,
        }
    }
}

/// One row of the sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) whose: Whose,
    pub(crate) name: String,
    pub(crate) day: Day,
    /// Whether these homes began the game with nobody paid. They stand together under words of their own.
    pub(crate) began_unpaid: bool,
    /// The hours of the world's work that their pay buys back. `None` for a region that broke away.
    pub(crate) buys_back: Option<u64>,
    /// The hours that make value there, at work and at home, against those that the dollars got for them stand for.
    /// `None` for a household group, whose work is counted where it's done, and where the game keeps no accounts of it.
    pub(crate) priced: Option<Priced>,
}

/// What the sheet shows: the places the player's place is in, the outermost first, and the parts of the last of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sheet {
    pub(crate) above: Vec<Row>,
    /// On the sheet of the Earth, the first world and the third, and whoever is in neither.
    pub(crate) worlds: Vec<Row>,
    pub(crate) parts: Vec<Row>,
    /// What an hour of the world's work stands for, in millionths of a dollar.
    pub(crate) an_hour: Option<i128>,
    /// Why there are no parts.
    pub(crate) no_parts: Option<&'static str>,
    /// The row of what is picked, by its place in [`Sheet::rows`]. Where that is on no row, the place the sheet is of.
    pub(crate) picked: usize,
}

/// The sides of what the first world draws from the third, in the order they are told.
const WORLDS: [(World, &str); 4] = [
    (World::First, "The first world"),
    (World::Third, "The third world"),
    (World::Rival, "On neither side"),
    (World::BrokenAway, "Broken away"),
];

impl Sheet {
    /// Every row, in the order they are drawn.
    pub(crate) fn rows(&self) -> impl Iterator<Item = &Row> {
        self.above.iter().chain(&self.worlds).chain(&self.parts)
    }

    /// The hours that the whole width of a bar stands for, one for every row. No row reaches further, so no bar is cut.
    pub(crate) fn widest(&self) -> u64 {
        self.rows().map(Row::longest).fold(WIDEST, u64::max)
    }

    /// What an hour's pay buys of the world's work in the first world, against the third. Imperial rent is this
    /// difference, so it leads.
    pub(crate) fn an_hour_s_pay(&self) -> Option<String> {
        let buys = |world| {
            let mut rows = self.worlds.iter();
            let row = rows.find(|row| row.whose == Whose::World(world))?;
            an_hour_buys(row.day.worked(), row.buys_back?)
        };
        Some(format!(
            "An hour of work in the first world is paid what buys {} of the world's work. In the third world it buys {}.",
            buys(World::First)?,
            buys(World::Third)?
        ))
    }
}

const GROUPS_NOT_KNOWN: &str =
    "Nobody publishes how each household group spends its hours. The topology shows what the \
     crews that you know gave theirs to.";

/// Where a turn's hours went, and its ink.
pub(crate) struct Share {
    pub(crate) name: &'static str,
    pub(crate) of: fn(&Day) -> u64,
    pub(crate) ink: Color,
}

/// The parts of a turn in the order they are drawn. With the hours that aren't counted they are all 672.
pub(crate) const SHARES: [Share; 6] = [
    Share {
        name: "at work",
        of: |day| day.at_work,
        ink: theme::HOURS_AT_WORK,
    },
    Share {
        name: "at home, unpaid",
        of: |day| day.at_home,
        ink: theme::HOURS_AT_HOME,
    },
    Share {
        name: "kept back",
        of: |day| day.kept,
        ink: theme::HOURS_KEPT,
    },
    Share {
        name: "given to an organization",
        of: |day| day.given,
        ink: theme::PRINT_RED,
    },
    Share {
        name: "left over",
        of: |day| day.free,
        ink: theme::HOURS_LEFT,
    },
    Share {
        name: "not counted, sleep and meals first",
        of: Day::uncounted,
        ink: theme::HOURS_UNCOUNTED,
    },
];

/// Whether somebody lived in a home of this kind as the game began, and nobody there was paid. Shelters and group homes
/// are neither, and nothing says who was paid in a place told as one.
pub(super) const fn began_unpaid(kind: HouseholdBudgetKey) -> bool {
    !(kind.earning() || kind.collective() || kind.pooled_external())
}

/// The fewest hours that the whole width of a bar stands for: a turn, and room for pay that buys back more.
const WIDEST: u64 = 768;

/// How much of a bar of `widest` hours one of these people's hours fill, in hundredths. Never more than all of it.
#[expect(
    clippy::cast_precision_loss,
    reason = "a length on the screen needs no more than a float has"
)]
pub(crate) fn hundredths(hours: u64, adults: u64, widest: u64) -> f32 {
    (hours as f32 / adults.max(1) as f32 / widest as f32 * 100.0).min(100.0)
}

/// What an hour's work of people who worked `given` hours buys of the world's work, where all their pay buys `back`.
pub(crate) fn an_hour_buys(given: u64, back: u64) -> Option<String> {
    let minutes = (u128::from(back) * 60).checked_div(u128::from(given))?;
    Some(if minutes < 60 {
        format!("{minutes} minutes")
    } else {
        format!("{} h {} min", minutes / 60, minutes % 60)
    })
}

/// A sum of these people's hours for each adult, rounded half up.
pub(crate) fn each(hours: u64, adults: u64) -> u64 {
    let adults = u128::from(adults.max(1));
    u64::try_from((u128::from(hours) + adults / 2) / adults).unwrap_or(u64::MAX)
}

impl Row {
    /// The hours of the world's work that the dollars got for theirs stand for.
    pub(crate) fn stands_for(&self) -> Option<u64> {
        u64::try_from(self.priced?.got / 1_000_000).ok()
    }

    /// The longest of what their pay buys back and what their dollars stand for, for each adult.
    fn longest(&self) -> u64 {
        let hours = self.buys_back.max(self.stands_for()).unwrap_or(0);
        hours.div_ceil(self.day.adults.max(1))
    }

    /// What the bar says in words, for each adult.
    pub(crate) fn words(&self) -> String {
        let each = |hours| each(hours, self.day.adults);
        let mut words: Vec<String> = SHARES
            .iter()
            .filter(|share| (share.of)(&self.day) > 0)
            .map(|share| (each((share.of)(&self.day)), share.name))
            // An organization gets less than an hour from most, and "0 given" would say that nobody gave.
            .filter(|(hours, _)| *hours > 0)
            .map(|(hours, name)| {
                let name = name.split(',').next().unwrap_or(name);
                format!("{hours} {name}")
            })
            .collect();
        if words.is_empty() {
            words.push("nobody of 16 and over".to_owned());
        }
        words.join(", ")
    }

    /// What they give the world's work, and what their pay buys back of it.
    pub(crate) fn exchange(&self) -> String {
        let each = |hours| each(hours, self.day.adults);
        let gives = each(self.day.worked());
        self.buys_back.map_or_else(
            || format!("They give {gives}. Their region broke away, and its pay buys nothing here"),
            |back| format!("They give {gives} and their pay buys back {}", each(back)),
        )
    }

    /// What the row says of its hours: where they went, with what the pay for them buys back, and what they got in
    /// dollars.
    pub(crate) fn told(&self) -> (String, Option<String>) {
        let hours = format!("{}. {}.", self.words(), self.exchange());
        (
            hours,
            self.told_in_dollars().map(|words| format!("{words}.")),
        )
    }

    /// The hours that make value there, against those that the dollars got for them stand for. They are the hours of
    /// the workplaces and homes there, so they are not what these people give. What prices bring or take has no owner at
    /// the other end: everybody who gets fewer dollars for an hour gives some of it.
    pub(crate) fn told_in_dollars(&self) -> Option<String> {
        let priced = self.priced?;
        let each = |micro_hours: u128| {
            each(
                u64::try_from(micro_hours / 1_000_000).unwrap_or(u64::MAX),
                self.day.adults,
            )
        };
        let (given, gain) = (each(priced.given.into()), priced.gain());
        let got = match each(priced.got.unsigned_abs()) {
            got if priced.got < 0 => format!("{got} less than nothing"),
            got => got.to_string(),
        };
        let moved = each(gain.unsigned_abs());
        let ends = if self.whose == Whose::Level(Level::Earth) {
            ". Over the whole Earth it comes to zero".to_owned()
        } else if moved == 0 {
            String::new()
        } else if gain > 0 {
            format!(", so prices bring {moved} from everybody who gets fewer dollars for an hour")
        } else {
            format!(
                ", so prices take {moved} and spread them over everybody who gets more dollars for an hour"
            )
        };
        Some(format!(
            "Of the work done there, {given} hours each make value. The dollars got for them stand for {got}{ends}"
        ))
    }

    /// How many people the row is of.
    pub(crate) fn people(&self) -> String {
        let adults = human_numbers::grouped(self.day.adults.into());
        format!("{adults} people of 16 and over")
    }
}

/// What the sheet is made of.
#[derive(Clone, Copy)]
pub(crate) struct Sources<'a> {
    pub(crate) topology: &'a Topology,
    /// Where the groups stand, which has their names. The full view alone has it.
    pub(crate) standing: Option<&'a Standing>,
    pub(crate) atlas: Option<&'a CountyAtlas>,
    /// The county that the player stands in, and the one whose groups were read.
    pub(crate) county: CountyGeoid,
    pub(crate) read: CountyGeoid,
    /// The groups of the player's county, where that isn't the one the topology was read of.
    pub(crate) homes: &'a Homes,
    /// What the player picked. Its row shows by itself, however small it is.
    pub(crate) picked: Option<&'a Thing>,
}

impl Sources<'_> {
    const fn everybody(&self) -> &Everybody {
        self.topology.everybody()
    }

    fn county_name(&self, county: CountyGeoid) -> String {
        selection::name(self.atlas, county)
    }

    fn row(&self, whose: Whose, name: impl Into<String>, day: Day) -> Row {
        let abroad = match whose {
            Whose::Abroad(place) => Some(place),
            _ => None,
        };
        Row {
            buys_back: self.everybody().buys_back(abroad, &day),
            whose,
            name: name.into(),
            day,
            began_unpaid: false,
            priced: None,
        }
    }

    /// The same row, with what the work done at these places got in dollars.
    fn with_dollars(&self, row: Row, places: impl IntoIterator<Item = EconomicLocation>) -> Row {
        let everybody = self.everybody();
        let work = everybody
            .prices
            .as_ref()
            .and_then(|prices| prices.over(places).ok());
        Row {
            priced: work.and_then(|work| everybody.priced(&work, row.day.at_home)),
            ..row
        }
    }

    /// Every county that `holds` holds for, as a place.
    fn at(&self, holds: impl Fn(CountyGeoid) -> bool) -> Vec<EconomicLocation> {
        let counties = self.everybody().counties.keys().copied();
        counties
            .filter(|county| holds(*county))
            .filter_map(|county| EconomicLocation::domestic_county(county).ok())
            .collect()
    }

    /// The household groups of the player's county, each with a name of its own. The largest takes the name of its kind.
    fn groups(&self, groups: &[GroupDay]) -> Vec<Row> {
        let mut order: Vec<&GroupDay> =
            groups.iter().filter(|group| group.day.adults > 0).collect();
        order.sort_by_key(|group| (std::cmp::Reverse(group.day.adults), group.principal));
        let known = self.county == self.read;
        let mut kinds = Kinds::default();
        let rows = order.into_iter().map(|group| {
            let name = kinds.next(&household_names::of(&group.name, group.budget));
            // On the plate the group has this name already, and the groups there stand in the order of all their people.
            let plate = self.standing.filter(|_| known);
            let mut seen = plate.iter().flat_map(|all| &all.particles);
            let name = seen
                .find(|particle| particle.id == group.name)
                .map_or(name, |particle| particle.name.clone());
            let whose = if known {
                Whose::Group(group.principal)
            } else {
                Whose::Home
            };
            Row {
                began_unpaid: group.budget.is_some_and(began_unpaid),
                ..self.row(whose, name, group.day)
            }
        });
        rows.collect()
    }

    /// The sum of the counties of a state, or of the country.
    fn counties(&self, of: Option<UsState>) -> Result<Day, ObserverEconomyError> {
        let counties = self.everybody().counties.iter();
        let here = counties.filter(|(at, _)| of.is_none_or(|state| state.holds(at.as_str())));
        Everybody::sum(here.map(|(_, day)| day))
    }

    fn level(&self, level: Level) -> Result<Row, ObserverEconomyError> {
        let everybody = self.everybody();
        let (name, day) = match level {
            Level::Earth => {
                let all = everybody.counties.values().chain(everybody.abroad.values());
                ("Everybody on Earth".to_owned(), Everybody::sum(all)?)
            }
            Level::Country => ("The United States".to_owned(), self.counties(None)?),
            Level::State(state) => (state.name().to_owned(), self.counties(Some(state))?),
            Level::County => {
                let day = everybody.counties.get(&self.county).copied();
                (self.county_name(self.county), day.unwrap_or_default())
            }
        };
        let places = match level {
            Level::Earth => {
                let mut all = self.at(|_| true);
                all.extend(everybody.abroad.keys());
                all
            }
            Level::Country => self.at(|_| true),
            Level::State(state) => self.at(|county| state.holds(county.as_str())),
            Level::County => self.at(|county| county == self.county),
        };
        Ok(self.with_dollars(self.row(Whose::Level(level), name, day), places))
    }

    /// The countries of the Earth's sheet by where they stand: those whose owners draw from others, those that rulers on
    /// a cut hold, those that are neither, and those that broke away. The books say which is which, and no list does.
    fn worlds(&self, parts: &[Row]) -> Result<Vec<Row>, ObserverEconomyError> {
        let everybody = self.everybody();
        let Some(prices) = &everybody.prices else {
            return Ok(Vec::new());
        };
        let stands: BTreeMap<_, _> = prices.worlds(&everybody.apart).into_iter().collect();
        let mut rows = Vec::new();
        for (world, name) in WORLDS {
            let here = parts.iter().filter(|row| {
                let place = match row.whose {
                    Whose::Abroad(place) => Some(place),
                    _ => None,
                };
                stands.get(&place) == Some(&world)
            });
            let here: Vec<&Row> = here.collect();
            if here.is_empty() {
                continue;
            }
            let day = Everybody::sum(here.iter().map(|row| &row.day))?;
            let mut row = self.row(Whose::World(world), name, day);
            row.buys_back = here.iter().map(|row| row.buys_back).sum();
            row.priced = here
                .iter()
                .map(|row| row.priced)
                .reduce(|sum, more| sum?.plus(&more?))
                .flatten();
            rows.push(row);
        }
        Ok(rows)
    }

    /// The parts of a level, or why it has none.
    fn parts(&self, level: Level) -> Result<Result<Vec<Row>, &'static str>, ObserverEconomyError> {
        let everybody = self.everybody();
        Ok(Ok(match level {
            Level::Earth => {
                let abroad = everybody.abroad.iter().map(|(place, day)| {
                    let key = place.to_string();
                    let name = match (place, self.atlas) {
                        (EconomicLocation::Foreign(region), _) => rail::region_name(*region).into(),
                        (_, Some(atlas)) => rail::location(Some(&key), atlas),
                        (_, None) => key,
                    };
                    self.with_dollars(self.row(Whose::Abroad(*place), name, *day), [*place])
                });
                let mut parts = vec![self.level(Level::Country)?];
                parts.extend(abroad);
                parts
            }
            Level::Country => {
                let of = |county: &CountyGeoid| UsState::of_county(county.as_str());
                let states: BTreeSet<_> = everybody.counties.keys().filter_map(of).collect();
                let states = states
                    .into_iter()
                    .map(|state| self.level(Level::State(state)));
                states.collect::<Result<_, _>>()?
            }
            Level::State(state) => {
                let counties = everybody.counties.iter();
                let here = counties.filter(|(at, _)| state.holds(at.as_str()));
                here.map(|(at, day)| {
                    let row = self.row(Whose::County(*at), self.county_name(*at), *day);
                    self.with_dollars(row, EconomicLocation::domestic_county(*at).ok())
                })
                .collect()
            }
            Level::County => {
                let Topology::Full(read) = self.topology else {
                    return Ok(Err(GROUPS_NOT_KNOWN));
                };
                let groups = if self.county == self.read {
                    Ok(read.day.groups.as_slice())
                } else {
                    self.homes.of(self.county)
                };
                return Ok(groups.map(|groups| self.groups(groups)));
            }
        }))
    }

    /// The sheet of `level`: every level over it, and its parts with the most people first. Unless `all` of them are
    /// asked for, the small ones are told as one sum, so what shows still adds up to the place.
    pub(crate) fn sheet(self, level: Level, all: bool) -> Result<Sheet, ObserverEconomyError> {
        let down = match level {
            Level::Earth => [None; 3],
            Level::Country => [Some(level), None, None],
            Level::State(_) => [Some(Level::Country), Some(level), None],
            Level::County => {
                let state = UsState::of_county(self.county.as_str());
                [Some(Level::Country), state.map(Level::State), Some(level)]
            }
        };
        let mut sheet = Sheet {
            above: vec![self.level(Level::Earth)?],
            an_hour: self.everybody().an_hour_stands_for(),
            ..Sheet::default()
        };
        for level in down.into_iter().flatten() {
            sheet.above.push(self.level(level)?);
        }
        sheet.picked = sheet.above.len() - 1;
        let mut parts = match self.parts(level)? {
            Ok(parts) => parts,
            Err(why) => {
                sheet.no_parts = Some(why);
                return Ok(sheet);
            }
        };
        if level == Level::Earth {
            sheet.worlds = self.worlds(&parts)?;
        }
        parts.sort_by(|a, b| b.day.adults.cmp(&a.day.adults).then(a.name.cmp(&b.name)));
        let people: u64 = parts.iter().map(|row| row.day.adults).sum();
        let picked = |row: &Row| row.whose.is_picked(self.picked);
        let by_itself = |(at, row): (usize, &Row)| {
            let large = row.day.adults.saturating_mul(SMALL_ONE_IN) >= people;
            (at < PARTS && large) || picked(row)
        };
        let small = parts.iter().enumerate().filter(|part| !by_itself(*part));
        // One small part takes no more room than its sum would.
        if !all && small.count() > 1 {
            let (shown, others): (Vec<_>, Vec<_>) = parts
                .into_iter()
                .enumerate()
                .partition(|(at, row)| by_itself((*at, row)));
            let bare = |rows: Vec<(usize, Row)>| rows.into_iter().map(|(_, row)| row).collect();
            let others: Vec<Row> = bare(others);
            parts = bare(shown);
            let day = Everybody::sum(others.iter().map(|row| &row.day))?;
            let (count, what) = (others.len(), level.parts());
            let mut row = self.row(Whose::Others, format!("The other {count} {what}"), day);
            // One of them may have broken away, so what they buy back is the sum of what each does.
            row.buys_back = Some(others.iter().filter_map(|row| row.buys_back).sum());
            row.priced = others
                .iter()
                .map(|row| row.priced)
                .reduce(|sum, more| sum?.plus(&more?))
                .flatten();
            parts.push(row);
        }
        parts.sort_by_key(|row| row.began_unpaid);
        sheet.parts = parts;
        let at = sheet.rows().position(picked);
        sheet.picked = at.unwrap_or(sheet.picked);
        Ok(sheet)
    }
}

#[cfg(test)]
#[path = "day_tests.rs"]
pub(crate) mod tests;
