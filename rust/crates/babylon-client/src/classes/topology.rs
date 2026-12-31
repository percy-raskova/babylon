//! Where the hours of a county went, and who they tie together (ADR573).
//!
//! An hour is given by one group and goes to one thing: a workplace, a strike, or the organization. So the picture is one
//! graph, with a line for the hours that a group gave to a thing, and everything else on it is a sum of its lines:
//!
//! - A thing is as large as the hours given to it. A workplace whose people are out keeps a ring as large as it was,
//!   and their hours stand at the strike.
//! - Two groups are tied when they give hours to one thing. The reader counts a tie ([`SocialTie`]), and nothing here
//!   turns one.
//! - The own view is the same picture of fewer lines: those of the workplaces that the organization knows from the inside.
//!   Any other workplace is an outline with no number (UI-09).
//!
//! This module stands things where they are drawn and computes no figure but those sums. [`super::wells`] draws it.

use std::collections::{BTreeMap, BTreeSet};
use std::f32::consts::PI;

use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::{FinalDemandPrincipalId, SiteId};
use babylon_persistence::observer_reader::{
    ClassRelation, CountyTopology, Everybody, KnownTopology, MovementStanding, Shift, SocialAct,
    SocialTie, TieEnd, TieKind,
};
use bevy::prelude::{Vec2, Vec3};

use super::standing::{self, BodyKind, Kinds, Standing, WellKind, FRONT};
use crate::household_names;
use crate::organizer::OnTheRoll;

/// The radius of the largest thing, and of the smallest one that is drawn.
const THING_RADIUS: f32 = 0.72;
const LEAST_THING: f32 = 0.045;
/// The radius of an outline: a workplace that is there, and that we know nothing more of.
const OUTLINE: f32 = 0.17;
/// The gap between two things of a row, on each side of each.
const ROW_GAP: f32 = 0.28;
/// How high the two rows of workplaces stand at the back of the plate, and how far apart they are across it.
const ROWS: [(f32, f32); 2] = [(3.0, 0.0), (1.1, 1.1)];
/// How far back the rows stand, and how much nearer their ends come.
const ROW_BACK: f32 = 9.8;
const ROW_BEND: f32 = 0.12;
/// Where the strikes stand: over the way to the movement.
const STRIKE_REACH: f32 = 0.55;
const STRIKE_HEIGHT: f32 = 2.2;
const STRIKE_APART: f32 = 1.7;
/// The radius of the largest group of the own view, where the reading tells nothing of how many people it is.
const KNOWN_GROUP: f32 = 0.95;
const LEAST_GROUP: f32 = 0.16;
/// How far to the left of the plate's middle the groups of the own view stand, clear of the strikes in the middle and of
/// the organization at the right.
const KNOWN_LEFT: f32 = 3.4;

/// One committed reading of the topology, in the view that asked for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Topology {
    Full(Box<CountyTopology>),
    Known(Box<KnownTopology>),
}

impl Topology {
    /// How everybody on Earth spent the turn, place by place. The surveys publish it, so both views have it.
    pub(crate) const fn everybody(&self) -> &Everybody {
        match self {
            Self::Full(read) => &read.day.everybody,
            Self::Known(read) => &read.everybody,
        }
    }

    /// Every tie that the view may read.
    pub(crate) fn ties(&self) -> &[SocialTie] {
        match self {
            Self::Full(full) => &full.social.ties,
            Self::Known(known) => &known.ties.ties,
        }
    }

    /// Every act of the past year that the view may read.
    pub(crate) fn acts(&self) -> &[SocialAct] {
        match self {
            Self::Full(full) => &full.social.acts,
            Self::Known(known) => &known.ties.acts,
        }
    }

    /// The ties of `home` to other groups, those with the most people in them first.
    pub(crate) fn ties_of(&self, home: FinalDemandPrincipalId) -> Vec<TieSeen<'_>> {
        let mut found: Vec<TieSeen<'_>> = self
            .ties()
            .iter()
            .filter_map(|tie| {
                let [TieEnd::Home(first), TieEnd::Home(second)] = tie.ends else {
                    return None;
                };
                let (other, draws) = match (first == home, second == home) {
                    (true, _) => (second, true),
                    (_, true) => (first, false),
                    _ => return None,
                };
                Some(TieSeen { tie, other, draws })
            })
            .collect();
        found.sort_by_key(|seen| (std::cmp::Reverse(seen.weight()), seen.other, seen.tie.kind));
        found
    }

    /// Every tie between two groups: at most one of what they gave together, and one for each that draws on the other's work.
    pub(crate) fn between(&self, [one, other]: [FinalDemandPrincipalId; 2]) -> Vec<TieSeen<'_>> {
        let mut found = self.ties_of(one);
        found.retain(|seen| seen.other == other);
        found
    }
}

/// A tie as one of its ends sees it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TieSeen<'a> {
    pub(crate) tie: &'a SocialTie,
    pub(crate) other: FinalDemandPrincipalId,
    /// Whether the group that looks is the first end: the one that draws on the other's work, where the tie is of that
    /// kind.
    pub(crate) draws: bool,
}

impl TieSeen<'_> {
    /// The people that the tie runs through, or the hours that it was turned by where those are more.
    pub(crate) fn weight(&self) -> u64 {
        let people = self.tie.people.iter().flatten();
        let people: u64 = people.map(|figure| figure.amount).sum();
        let hours = self.tie.common.map_or(0, |common| {
            common.together.amount.saturating_add(common.against.amount)
        });
        people.max(hours)
    }
}

/// What a kind of tie is called.
pub(crate) const fn tie_name(kind: TieKind) -> &'static str {
    match kind {
        TieKind::SideBySide => "Side by side",
        TieKind::Solidarity => "In solidarity",
        TieKind::Against => "Against each other",
        TieKind::BoughtOff => "Bought off",
        TieKind::Extraction => "Living off their work",
    }
}

/// A group of households on the plate.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Group {
    pub(crate) home: FinalDemandPrincipalId,
    /// The local name of its graph node, by which the class reading knows it.
    pub(crate) id: String,
    pub(crate) name: String,
    /// Where it stands and how large its ball is; `None` where nobody has read where it stands.
    pub(crate) ball: Option<(Vec3, f32)>,
    /// The unpaid hours at home. The own view knows them of no single group.
    pub(crate) at_home: Option<u64>,
    /// How many of its people the class rules count in each class (ADR425), the largest first, so the first one colors
    /// its ball. The own view tells no class of anybody.
    pub(crate) classes: Vec<(ClassRelation, u64)>,
    /// How many of its people survive with the movement. Nobody told the own view, which has none.
    pub(crate) with_the_movement: u64,
}

/// What hours are given to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Spot {
    Workplace(SiteId),
    /// Every workplace in another county, as one.
    Elsewhere,
    /// A strike, by the first workplace that it came to.
    Strike(SiteId),
    /// The player's organization.
    Ours,
}

/// Who runs a workplace, which is the color of its ball.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RunBy {
    Business,
    Public,
}

/// A thing that groups give hours to.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Hub {
    pub(crate) spot: Spot,
    /// The workplaces it stands for: itself, or every one that a strike came to. A press on it picks the first.
    pub(crate) sites: Vec<SiteId>,
    pub(crate) name: String,
    pub(crate) run_by: RunBy,
    /// The hours given to it; `None` for an outline.
    pub(crate) hours: Option<u64>,
    /// The hours held back from it by a strike.
    pub(crate) held_back: u64,
    pub(crate) at: Vec3,
    pub(crate) radius: f32,
}

/// The hours that a group gave to a thing, by their places in [`Board::groups`] and [`Board::hubs`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Line {
    pub(crate) group: usize,
    pub(crate) hub: usize,
    pub(crate) hours: u64,
}

/// The county's own totals, which the key of the plate tells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Totals {
    pub(crate) at_work: u64,
    pub(crate) at_home: u64,
    pub(crate) given: u64,
    /// The hours held back by the strikes that the view may read of.
    pub(crate) held_back: u64,
}

/// The picture: who gave how many hours to what.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Board {
    pub(crate) groups: Vec<Group>,
    pub(crate) hubs: Vec<Hub>,
    pub(crate) lines: Vec<Line>,
    pub(crate) totals: Totals,
}

/// A thing before it is stood anywhere.
struct Place {
    spot: Spot,
    name: String,
    run_by: RunBy,
    /// Whether the view may read the hours given to it.
    counted: bool,
}

/// The hours of one closed period, as the view may read them.
struct Given<'a> {
    shifts: &'a [Shift],
    struck: &'a [Shift],
    acts: &'a [SocialAct],
    ours: Vec<(FinalDemandPrincipalId, u64)>,
}

/// The part of a workplace's label after its place: "Food (private)" of "Wayne County, Michigan: Food (private)".
fn short_label(label: &str) -> &str {
    label.split_once(": ").map_or(label, |(_, short)| short)
}

fn run_by(label: &str) -> RunBy {
    if label.to_lowercase().contains("government") {
        RunBy::Public
    } else {
        RunBy::Business
    }
}

impl Board {
    /// The whole county, in the full view. Its groups stand where their people survive.
    pub(crate) fn full(read: &CountyTopology, standing: &Standing, county: CountyGeoid) -> Self {
        let day = &read.day;
        let groups = day
            .groups
            .iter()
            .map(|group| {
                let at = standing
                    .particles
                    .iter()
                    .position(|particle| particle.id == group.name);
                let name = at.map_or(&group.name, |index| &standing.particles[index].name);
                let mut classes =
                    at.map_or_else(Vec::new, |index| standing.particles[index].classes.clone());
                classes.sort_by_key(|(_, people)| std::cmp::Reverse(*people));
                Group {
                    home: group.principal,
                    id: group.name.clone(),
                    name: name.clone(),
                    ball: at
                        .and_then(|index| standing.main_ball(index))
                        .map(|ball| (ball.at, ball.radius)),
                    at_home: Some(group.day.at_home),
                    classes,
                    with_the_movement: at
                        .map_or(0, |index| standing.particles[index].split.revolutionary),
                }
            })
            .collect();
        let is_here = |location: EconomicLocation| matches!(location, EconomicLocation::County(at) if at.geoid() == county);
        let (here, away): (Vec<_>, Vec<_>) = day
            .workplaces
            .iter()
            .partition(|place| is_here(place.location));
        let mut places: Vec<Place> = here
            .iter()
            .map(|place| Place {
                spot: Spot::Workplace(place.site),
                name: short_label(&place.label).to_owned(),
                run_by: run_by(&place.label),
                counted: true,
            })
            .collect();
        if !away.is_empty() {
            places.push(Place {
                spot: Spot::Elsewhere,
                name: "Workplaces in other counties".to_owned(),
                run_by: RunBy::Business,
                counted: true,
            });
        }
        let here: BTreeSet<SiteId> = here.iter().map(|place| place.site).collect();
        let labels: BTreeMap<SiteId, String> = day
            .workplaces
            .iter()
            .map(|place| (place.site, short_label(&place.label).to_owned()))
            .collect();
        let mut board = Self::stood(
            groups,
            places,
            &Given {
                shifts: &day.shifts,
                struck: &day.struck,
                acts: &read.social.acts,
                ours: day
                    .groups
                    .iter()
                    .map(|group| (group.principal, group.day.given))
                    .collect(),
            },
            (&|site| here.contains(&site), &labels),
            [day.here.at_work, day.here.at_home, day.here.given],
        );
        // A campaign that is only watched has no organization, so no hour runs to one.
        if standing.movement == Some(MovementStanding::NoOrganization) && board.totals.given == 0 {
            board.hubs.retain(|hub| hub.spot != Spot::Ours);
        }
        board
    }

    /// What the organization knows of the county, in its own view: the crews at the workplaces it knows from the inside,
    /// and an outline for every other workplace on its `roll`. The plate is level, since nobody told it who survives how.
    pub(crate) fn known(read: &KnownTopology, roll: &[OnTheRoll]) -> Self {
        let mut workers = BTreeMap::<FinalDemandPrincipalId, u64>::new();
        for crew in &read.ties.crews {
            *workers.entry(crew.home).or_default() += crew.workers.amount;
        }
        let most = workers.values().copied().max().unwrap_or(0);
        let mut known: Vec<_> = read
            .groups
            .iter()
            .map(|group| (workers.get(&group.home).copied().unwrap_or(0), group))
            .collect();
        known.sort_by_key(|(people, group)| (std::cmp::Reverse(*people), group.home));
        let left = Vec2::from_angle(FRONT + PI / 2.0) * KNOWN_LEFT;
        let mut stood: Vec<(Vec2, f32)> = Vec::new();
        let mut kinds = Kinds::default();
        let groups = known
            .into_iter()
            .map(|(people, group)| {
                let kind = group.budget.map_or_else(
                    || group.name.clone(),
                    |key| household_names::name(key).to_owned(),
                );
                let radius = (standing::share(people.into(), most.into()).cbrt() * KNOWN_GROUP)
                    .max(LEAST_GROUP);
                let at = standing::free_point(&stood, radius);
                stood.push((at, radius));
                let at = left + at;
                Group {
                    home: group.home,
                    id: group.name.clone(),
                    name: kinds.next(&kind),
                    ball: Some((Vec3::new(at.x, radius, at.y), radius)),
                    at_home: None,
                    classes: Vec::new(),
                    with_the_movement: 0,
                }
            })
            .collect();
        let site = |place: &OnTheRoll| SiteId::from_bytes(place.site);
        let places = roll
            .iter()
            .map(|place| Place {
                spot: Spot::Workplace(site(place)),
                name: short_label(&place.name).to_owned(),
                run_by: run_by(&place.name),
                counted: place.inside,
            })
            .collect();
        let labels: BTreeMap<SiteId, String> = roll
            .iter()
            .map(|place| (site(place), short_label(&place.name).to_owned()))
            .collect();
        Self::stood(
            groups,
            places,
            &Given {
                shifts: &read.shifts,
                struck: &read.struck,
                acts: &read.ties.acts,
                ours: read
                    .groups
                    .iter()
                    .map(|group| (group.home, group.given))
                    .collect(),
            },
            (&|site| labels.contains_key(&site), &labels),
            [read.here.at_work, read.here.at_home, read.here.given],
        )
    }

    /// Draws a line for every hour given, and stands each thing with its hours.
    fn stood(
        groups: Vec<Group>,
        places: Vec<Place>,
        given: &Given<'_>,
        (is_here, labels): (&dyn Fn(SiteId) -> bool, &BTreeMap<SiteId, String>),
        [at_work, at_home, ours]: [u64; 3],
    ) -> Self {
        let mut hubs: Vec<Hub> = places
            .into_iter()
            .map(|place| Hub {
                spot: place.spot,
                sites: match place.spot {
                    Spot::Workplace(site) => vec![site],
                    Spot::Elsewhere | Spot::Strike(_) | Spot::Ours => Vec::new(),
                },
                name: place.name,
                run_by: place.run_by,
                hours: place.counted.then_some(0),
                held_back: 0,
                at: Vec3::ZERO,
                radius: OUTLINE,
            })
            .collect();
        let strikes = strikes(given, labels);
        let struck_at: BTreeMap<SiteId, Spot> = strikes
            .iter()
            .flat_map(|hub| hub.sites.iter().map(|site| (*site, hub.spot)))
            .collect();
        hubs.extend(strikes);
        hubs.push(Hub {
            spot: Spot::Ours,
            sites: Vec::new(),
            name: BodyKind::Organization.name().to_owned(),
            run_by: RunBy::Business,
            hours: Some(0),
            held_back: 0,
            at: BodyKind::Organization.place(),
            radius: LEAST_THING,
        });
        let workplace = |site: SiteId| {
            if is_here(site) {
                Spot::Workplace(site)
            } else {
                Spot::Elsewhere
            }
        };
        let mut sums = BTreeMap::<(FinalDemandPrincipalId, Spot), u64>::new();
        let worked = given
            .shifts
            .iter()
            .map(|shift| (shift.home, workplace(shift.site), shift.hours));
        let struck = given
            .struck
            .iter()
            .filter_map(|shift| Some((shift.home, *struck_at.get(&shift.site)?, shift.hours)));
        let ours_given = given
            .ours
            .iter()
            .map(|(home, hours)| (*home, Spot::Ours, *hours));
        for (home, spot, hours) in worked.chain(struck).chain(ours_given) {
            if hours > 0 {
                let sum = sums.entry((home, spot)).or_default();
                *sum = sum.saturating_add(hours);
            }
        }
        for shift in given.struck {
            if let Some(hub) = hubs
                .iter_mut()
                .find(|hub| hub.spot == workplace(shift.site))
            {
                hub.held_back = hub.held_back.saturating_add(shift.hours);
            }
        }
        let mut lines = Vec::new();
        for ((home, spot), hours) in sums {
            let group = groups.iter().position(|group| group.home == home);
            let hub = hubs.iter().position(|hub| hub.spot == spot);
            let (Some(group), Some(hub)) = (group, hub) else {
                continue;
            };
            if let Some(sum) = hubs[hub].hours.as_mut() {
                *sum = sum.saturating_add(hours);
            }
            lines.push(Line { group, hub, hours });
        }
        let held_back = given.struck.iter().map(|shift| shift.hours).sum();
        stand(&mut hubs);
        Self {
            groups,
            hubs,
            lines,
            totals: Totals {
                at_work,
                at_home,
                given: ours,
                held_back,
            },
        }
    }
}

/// A thing for each act that people are out in, with the workplaces it came to: a strike that spread is one.
fn strikes(given: &Given<'_>, labels: &BTreeMap<SiteId, String>) -> Vec<Hub> {
    let mut left: BTreeSet<SiteId> = given.struck.iter().map(|shift| shift.site).collect();
    let mut acts: Vec<Vec<SiteId>> = Vec::new();
    for act in given.acts.iter().filter(|act| act.stands()) {
        let came_to = act.places.iter().map(|place| place.place.site);
        let sites: Vec<SiteId> = came_to.filter(|site| left.remove(site)).collect();
        if !sites.is_empty() {
            acts.push(sites);
        }
    }
    // The last period of an act that has ended still has its hours.
    acts.extend(left.into_iter().map(|site| vec![site]));
    acts.into_iter()
        .map(|sites| {
            let name = match sites.as_slice() {
                [site] => labels.get(site).map_or_else(
                    || "On strike elsewhere".to_owned(),
                    |label| format!("On strike at {label}"),
                ),
                many => format!("On strike at {} workplaces", many.len()),
            };
            Hub {
                spot: Spot::Strike(sites[0]),
                sites,
                name,
                run_by: RunBy::Business,
                hours: Some(0),
                held_back: 0,
                at: Vec3::ZERO,
                radius: LEAST_THING,
            }
        })
        .collect()
}

/// Stands the things: the workplaces in two rows at the back, each row out from its middle with the largest first, and
/// the strikes over the way to the movement. A workplace keeps its place and its room while its people are out.
fn stand(hubs: &mut [Hub]) {
    let whole = |hub: &Hub| hub.hours.unwrap_or(0).saturating_add(hub.held_back);
    let most = hubs.iter().map(whole).max().unwrap_or(0);
    let radius_of = |hours: u64| {
        (standing::share(hours.into(), most.into()).cbrt() * THING_RADIUS).max(LEAST_THING)
    };
    let mut order: Vec<usize> = (0..hubs.len()).collect();
    order.sort_by_key(|index| {
        let hub = &hubs[*index];
        (hub.hours.is_none(), std::cmp::Reverse(whole(hub)), hub.spot)
    });
    let back = Vec2::from_angle(FRONT + PI);
    let right = Vec2::new(-back.y, back.x);
    let mut reach = [[0.0_f32; 2]; 2];
    let (mut placed, mut struck) = (0_usize, 0_u8);
    for index in order {
        let hub = &mut hubs[index];
        hub.radius = hub.hours.map_or(OUTLINE, radius_of);
        match hub.spot {
            Spot::Ours => continue,
            Spot::Strike(_) => {
                let at = WellKind::Movement.centre() * STRIKE_REACH
                    + right * STRIKE_APART * f32::from(struck);
                hub.at = Vec3::new(at.x, STRIKE_HEIGHT, at.y);
                struck = struck.saturating_add(1);
                continue;
            }
            Spot::Workplace(_) | Spot::Elsewhere => {}
        }
        let room = radius_of(whole(hub)).max(hub.radius) + ROW_GAP;
        let (row, side) = (placed % 2, placed / 2 % 2);
        let along = if placed < 2 {
            reach[row] = [room, room];
            0.0
        } else {
            let at = reach[row][side] + room;
            reach[row][side] = at + room;
            if side == 0 {
                at
            } else {
                -at
            }
        };
        placed += 1;
        let (height, shift) = ROWS[row];
        let along = along + shift;
        let at = back * along.abs().mul_add(-ROW_BEND, ROW_BACK) + right * along;
        hub.at = Vec3::new(at.x, height, at.y);
    }
}

/// How strongly a part is drawn, by what is picked or asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Strength {
    /// Nothing is picked.
    Plain,
    /// It is of what is picked.
    Strong,
    /// It isn't.
    Faint,
}

/// What the player looks at: what they picked, or the workplaces that answer the question they asked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Focus {
    pub(crate) groups: Vec<usize>,
    pub(crate) hubs: Vec<usize>,
    /// Whether anything is looked at. A question that no workplace answers lights none, and dims them all.
    pub(crate) looking: bool,
}

impl Focus {
    pub(crate) fn line(&self, line: &Line) -> Strength {
        self.strength(self.groups.contains(&line.group) || self.hubs.contains(&line.hub))
    }

    pub(crate) fn hub(&self, board: &Board, hub: usize) -> Strength {
        let reached = || {
            let lines = board.lines.iter().filter(|line| line.hub == hub);
            lines
                .map(|line| line.group)
                .any(|group| self.groups.contains(&group))
        };
        self.strength(self.hubs.contains(&hub) || reached())
    }

    fn strength(&self, seen: bool) -> Strength {
        match (self.looking, seen) {
            (false, _) => Strength::Plain,
            (true, true) => Strength::Strong,
            (true, false) => Strength::Faint,
        }
    }
}

impl Board {
    pub(crate) fn group(&self, home: FinalDemandPrincipalId) -> Option<usize> {
        self.groups.iter().position(|group| group.home == home)
    }

    /// The things at a workplace: itself, and the strike there. A workplace in another county is among the others.
    pub(crate) fn hubs_at(&self, site: SiteId) -> Vec<usize> {
        (0..self.hubs.len())
            .filter(|index| self.hubs[*index].sites.contains(&site))
            .collect()
    }

    /// The hours of each group at a thing, the most first.
    pub(crate) fn crew(&self, hub: usize) -> Vec<&Line> {
        let mut crew: Vec<&Line> = self.lines.iter().filter(|line| line.hub == hub).collect();
        crew.sort_by_key(|line| (std::cmp::Reverse(line.hours), line.group));
        crew
    }

    /// What a group gave its hours to, the most first.
    pub(crate) fn hours_of(&self, group: usize) -> Vec<&Line> {
        let mut given: Vec<&Line> = self
            .lines
            .iter()
            .filter(|line| line.group == group)
            .collect();
        given.sort_by_key(|line| (std::cmp::Reverse(line.hours), line.hub));
        given
    }
}

#[cfg(test)]
#[path = "topology_tests.rs"]
pub(crate) mod tests;
