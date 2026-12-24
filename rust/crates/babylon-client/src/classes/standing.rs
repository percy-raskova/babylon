//! Where the people of the county stand, as the other side of the class plate reads it.
//!
//! One committed full reading becomes wells, particles, bodies, pulls and ties (ADR500). It is
//! a picture of the count the engine already keeps (ADR366) and computes nothing of its own:
//!
//! - A particle is a household group (ADR317 R4), as large as its people. It floats at the
//!   mean of the places its people stand, so a split group floats between them.
//! - A well is a place to stand: going along, fascism, or the movement. It is as deep as the
//!   hours of work of the people in it. People left stranded float outside every well, since
//!   nobody keeps them alive.
//! - A body is a side that commands hours: the businesses, the State and the organization. Over
//!   them hangs Φ, imperial rent, as large as the hours it hands the county's people.
//! - A pull is what a body pays a group, in the hours that group's own wage buys. No rate
//!   joins an hour to a dollar for the county (ADR317 R1): each group's money is set against
//!   that group's own hours alone.
//! - A tie joins two groups that work at one workplace or more in common.
//!
//! It is placed, not pulled: no force moves a particle, and each stands where its people do.

use babylon_kernel::economic_identity::EconomicFunction;
use babylon_persistence::national_household_allocation::HouseholdBudgetKey;
use babylon_persistence::observer_reader::{
    ClassOrientation, ClassRelation, CountyClassGraph, HouseholdGroup, MovementStanding,
};
use babylon_practice_contract::split_by_largest_remainder;
use bevy::prelude::{Vec2, Vec3};
use std::f32::consts::{PI, TAU};

use super::mapping;
use crate::human_numbers;

/// How far each well stands from the centre of the plate.
const WELL_REACH: f32 = 5.0;
/// How far out the stranded float, past every well.
const STRANDED_REACH: f32 = 8.4;
/// How deep the deepest well is.
pub(crate) const DEEPEST: f32 = 3.2;
/// How wide a well is: the distance at which its wall is steepest.
const WELL_WIDTH: f32 = 1.7;
/// How far a particle stands from the point its people average to, so two groups that split
/// alike do not hide each other. Its direction is its place in the reading.
const SPREAD: f32 = 1.15;
/// The radius of a particle that holds every person of the county.
const WHOLE_COUNTY_RADIUS: f32 = 1.3;
/// How far the drawn plate reaches from its centre.
pub(crate) const PLATE_REACH: f32 = 10.5;

/// A place people can stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum WellKind {
    /// They go along, and what the order pays them is not threatened.
    GoingAlong,
    /// They go along, and what the order pays them is threatened.
    Fascism,
    /// They survive with the movement.
    Movement,
}

impl WellKind {
    pub(crate) const ALL: [Self; 3] = [Self::GoingAlong, Self::Fascism, Self::Movement];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::GoingAlong => "Going along",
            Self::Fascism => "Fascism",
            Self::Movement => "The movement",
        }
    }

    /// The centre of the well on the plate.
    pub(crate) fn centre(self) -> Vec2 {
        let turn = match self {
            Self::GoingAlong => 5.0 * PI / 6.0,
            Self::Fascism => PI / 6.0,
            Self::Movement => 3.0 * PI / 2.0,
        };
        Vec2::from_angle(turn) * WELL_REACH
    }

    /// The persons of `split` that stand here.
    pub(crate) const fn persons(self, split: &ClassOrientation) -> u64 {
        match self {
            Self::GoingAlong => split.liberal,
            Self::Fascism => split.fascist,
            Self::Movement => split.revolutionary,
        }
    }
}

/// One well with who stands in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Well {
    pub(crate) kind: WellKind,
    pub(crate) persons: u64,
    /// The hours on the clock of the people in it.
    pub(crate) hours: u64,
}

/// A side that commands hours of work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum BodyKind {
    /// Φ: what the order pays the county's people beyond their own labour, profit included.
    Phi,
    /// The workplaces of the county's people that the State does not run.
    Businesses,
    /// The workplaces of public administration.
    State,
    /// The player's organization; absent in a campaign without one.
    Organization,
}

impl BodyKind {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Phi => "Φ, imperial rent",
            Self::Businesses => "The businesses",
            Self::State => "The State",
            Self::Organization => "Your organization",
        }
    }

    /// Where the body stands: Φ over the middle of the plate, and any other over the well it
    /// holds people in, past its far wall.
    pub(crate) fn place(self) -> Vec3 {
        let (over, turn, height) = match self {
            Self::Phi => return Vec3::new(0.0, 4.6, 0.0),
            Self::Businesses => (WellKind::GoingAlong, 0.55, 2.4),
            Self::State => (WellKind::GoingAlong, -0.55, 2.4),
            Self::Organization => (WellKind::Movement, 0.0, 2.0),
        };
        let at = Vec2::from_angle(turn).rotate(over.centre()) * 1.55;
        Vec3::new(at.x, height, at.y)
    }
}

/// One body and the hours it commands this period.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Body {
    pub(crate) kind: BodyKind,
    pub(crate) hours: u64,
}

/// What a body pays a group, in the hours the group's own wage buys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Pull {
    pub(crate) from: BodyKind,
    pub(crate) money_micros: u64,
    /// `None` where the group was paid no wage, so its money buys no hours by its own pay.
    pub(crate) micro_hours: Option<u128>,
}

/// One household group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Particle {
    /// The local name of the group's graph node.
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) persons: u64,
    pub(crate) split: ClassOrientation,
    /// The class most of its people stand in; the first of two equal ones.
    pub(crate) class: ClassRelation,
    pub(crate) classes: Vec<(ClassRelation, u64)>,
    pub(crate) hours: u64,
    pub(crate) hours_commanded_micros: u64,
    /// What each side pays it, where it pays anything.
    pub(crate) pulls: Vec<Pull>,
}

/// What a tie between two groups shows this period.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum TieKind {
    /// They work at the same places, and nothing more is on the record.
    SideBySide,
    /// One side's pay buys more hours than it works and the other's does not.
    BoughtOff,
}

impl TieKind {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::SideBySide => "Side by side",
            Self::BoughtOff => "Bought off",
        }
    }
}

/// One tie, between two particles by their place in [`Standing::particles`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tie {
    pub(crate) ends: (usize, usize),
    pub(crate) kind: TieKind,
    pub(crate) workplaces: u64,
    /// The workers of both groups at those workplaces.
    pub(crate) workers: u64,
}

/// The other side of the class plate, for one committed full reading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Standing {
    pub(crate) wells: [Well; 3],
    pub(crate) bodies: Vec<Body>,
    pub(crate) particles: Vec<Particle>,
    pub(crate) ties: Vec<Tie>,
    /// Persons who went without and have no proven way out.
    pub(crate) stranded: u64,
    /// Persons the orientation has not read; they stand nowhere.
    pub(crate) unread: u64,
    /// The movement as the orientation read it; `None` for a period kept before it weighed.
    pub(crate) movement: Option<MovementStanding>,
    /// The paid hours the forces spent against the organization.
    pub(crate) repression_hours: u64,
}

/// The plain name of a household group.
fn group_name(group: &HouseholdGroup) -> String {
    match group.budget {
        Some(HouseholdBudgetKey::EarningNonowner) => "Paid households",
        Some(HouseholdBudgetKey::EarningOwner) => "Paid households with a business",
        Some(HouseholdBudgetKey::NoEarnerNonowner) => "Households nobody pays",
        Some(HouseholdBudgetKey::NoEarnerOwner) => "Business owners nobody pays",
        Some(HouseholdBudgetKey::CollectiveResidence) => "Shelters and group homes",
        Some(HouseholdBudgetKey::PooledExternal) => "People outside the county",
        Some(HouseholdBudgetKey::EarningLowerPaidHalf) => "The lower-paid half",
        Some(HouseholdBudgetKey::EarningBetterPaidForty) => "The better-paid 40%",
        None => return group.name.clone(),
    }
    .to_owned()
}

/// `money` in millionths of the hours the group's own wages buy; `None` where it has none.
fn bought(money: u64, group: &HouseholdGroup) -> Option<u128> {
    (group.wages_micros != 0).then(|| {
        u128::from(money) * u128::from(group.hours_commanded_micros)
            / u128::from(group.wages_micros)
    })
}

fn particle(group: &HouseholdGroup) -> Particle {
    let persons = group.classes.iter().map(|(_, persons)| persons).sum();
    let mut class = (ClassRelation::Proletariat, 0);
    for (relation, persons) in &group.classes {
        if *persons > class.1 {
            class = (*relation, *persons);
        }
    }
    let pulls = [
        (BodyKind::Phi, group.rent_share_micros.unwrap_or_default()),
        (BodyKind::State, group.transfers_micros),
    ]
    .into_iter()
    .filter(|(_, money)| *money != 0)
    .map(|(from, money_micros)| Pull {
        from,
        money_micros,
        micro_hours: bought(money_micros, group),
    })
    .collect();
    Particle {
        id: group.name.clone(),
        name: group_name(group),
        persons,
        split: group.orientation,
        class: class.0,
        classes: group.classes.clone(),
        hours: group.hours,
        hours_commanded_micros: group.hours_commanded_micros,
        pulls,
    }
}

/// Whether the group's pay buys more hours than it works.
fn gains(particle: &Particle) -> bool {
    u128::from(particle.hours_commanded_micros) > u128::from(particle.hours) * 1_000_000
}

/// The hours of a group by where its people stand, in the order of [`WellKind::ALL`]. The
/// hours of its stranded and unread people stand in no well, and all of them add up.
fn hours_by_well(particle: &Particle) -> [u64; 3] {
    let split = &particle.split;
    let weights = [
        split.liberal,
        split.fascist,
        split.revolutionary,
        split.stranded,
        split.unread,
    ];
    let parts = split_by_largest_remainder(u128::from(particle.hours), &weights);
    let mut hours = [0; 3];
    if let Ok(parts) = parts {
        for (into, part) in hours.iter_mut().zip(parts) {
            *into = u64::try_from(part).unwrap_or(u64::MAX);
        }
    }
    hours
}

/// The persons who stand somewhere else than they did, of one group: those a place gained,
/// which are those the others lost, where the group's people did not grow or shrink.
pub(crate) fn moved(before: &ClassOrientation, now: &ClassOrientation) -> u64 {
    [
        (before.liberal, now.liberal),
        (before.fascist, now.fascist),
        (before.revolutionary, now.revolutionary),
        (before.stranded, now.stranded),
    ]
    .into_iter()
    .map(|(before, now)| now.saturating_sub(before))
    .sum()
}

impl Standing {
    /// Maps one full reading. The public reading withholds where persons stand, so nothing
    /// maps it.
    pub(crate) fn of(graph: &CountyClassGraph) -> Self {
        let particles: Vec<Particle> = graph.groups.iter().map(particle).collect();
        let mut wells = WellKind::ALL.map(|kind| Well {
            kind,
            persons: 0,
            hours: 0,
        });
        for particle in &particles {
            for (well, hours) in wells.iter_mut().zip(hours_by_well(particle)) {
                well.persons += well.kind.persons(&particle.split);
                well.hours += hours;
            }
        }
        let place = |name: &str| particles.iter().position(|particle| particle.id == name);
        let ties = graph
            .ties
            .iter()
            .filter_map(|tie| {
                let ends = (place(&tie.first)?, place(&tie.second)?);
                Some(Tie {
                    ends,
                    kind: if gains(&particles[ends.0]) == gains(&particles[ends.1]) {
                        TieKind::SideBySide
                    } else {
                        TieKind::BoughtOff
                    },
                    workplaces: tie.workplaces,
                    workers: tie.workers.0.saturating_add(tie.workers.1),
                })
            })
            .collect();
        // The movement's figures are the same on every class (ADR366).
        let survival = graph.classes.iter().find_map(|class| class.survival);
        let hours_of = |public: bool| {
            graph
                .workforces
                .iter()
                .filter(|group| {
                    (group.key.function == Some(EconomicFunction::PublicProvisioning)) == public
                })
                .map(|group| group.hours)
                .sum()
        };
        // The hours of Φ the county's people were handed, in whole hours.
        let phi: u128 = particles
            .iter()
            .flat_map(|particle| &particle.pulls)
            .filter(|pull| pull.from == BodyKind::Phi)
            .filter_map(|pull| pull.micro_hours)
            .sum();
        let mut bodies = vec![
            Body {
                kind: BodyKind::Phi,
                hours: u64::try_from(phi / 1_000_000).unwrap_or(u64::MAX),
            },
            Body {
                kind: BodyKind::Businesses,
                hours: hours_of(false),
            },
            Body {
                kind: BodyKind::State,
                hours: hours_of(true),
            },
        ];
        if let Some(survival) =
            survival.filter(|found| found.movement != MovementStanding::NoOrganization)
        {
            bodies.push(Body {
                kind: BodyKind::Organization,
                hours: survival.now.organization_hours,
            });
        }
        Self {
            wells,
            bodies,
            stranded: particles.iter().map(|found| found.split.stranded).sum(),
            unread: particles.iter().map(|found| found.split.unread).sum(),
            particles,
            ties,
            movement: survival.map(|found| found.movement),
            repression_hours: survival.map_or(0, |found| found.now.repression_hours),
        }
    }

    /// How deep each well is drawn: its hours' share of all the hours in the wells.
    pub(crate) fn depths(&self) -> [f32; 3] {
        let deepest = self.wells.iter().map(|well| well.hours).max().unwrap_or(0);
        self.wells
            .map(|well| share(well.hours.into(), deepest.into()) * DEEPEST)
    }

    /// The height of the plate at `at`: level far from every well.
    pub(crate) fn height(depths: [f32; 3], at: Vec2) -> f32 {
        WellKind::ALL
            .into_iter()
            .zip(depths)
            .map(|(kind, depth)| {
                let far = at.distance_squared(kind.centre());
                -depth * (-far / (2.0 * WELL_WIDTH * WELL_WIDTH)).exp()
            })
            .sum()
    }

    /// The radius each particle is drawn with: its volume is its share of the county's people.
    pub(crate) fn radius(&self, particle: &Particle) -> f32 {
        let all: u64 = self.particles.iter().map(|found| found.persons).sum();
        share(particle.persons.into(), all.into()).cbrt() * WHOLE_COUNTY_RADIUS
    }

    /// Where the particle at `index` stands, resting on the plate; `None` where none of its
    /// people has been read.
    pub(crate) fn place(&self, index: usize) -> Option<Vec3> {
        let particle = self.particles.get(index)?;
        let at = mean_place(&particle.split, index, self.particles.len())?;
        let height = Self::height(self.depths(), at);
        Some(Vec3::new(at.x, height + self.radius(particle), at.y))
    }

    /// The largest pull on any group, which every pull's width is a share of.
    pub(crate) fn strongest_pull(&self) -> u128 {
        self.particles
            .iter()
            .flat_map(|particle| &particle.pulls)
            .filter_map(|pull| pull.micro_hours)
            .max()
            .unwrap_or(0)
    }
}

/// The mean of the places a group's people stand, set off by its place in the reading.
fn mean_place(split: &ClassOrientation, index: usize, of: usize) -> Option<Vec2> {
    let read = u128::from(split.liberal)
        + u128::from(split.fascist)
        + u128::from(split.revolutionary)
        + u128::from(split.stranded);
    if read == 0 {
        return None;
    }
    let turn = TAU * share(index as u128, of as u128);
    let wells: Vec2 = WellKind::ALL
        .into_iter()
        .map(|kind| kind.centre() * share(kind.persons(split).into(), read))
        .sum();
    // The stranded stand past the rim, each group in its own direction.
    let outside = Vec2::from_angle(PI / 2.0 + (turn - PI) * 0.12) * STRANDED_REACH;
    Some(wells + outside * share(split.stranded.into(), read) + Vec2::from_angle(turn) * SPREAD)
}

/// `part / whole` for a drawing, from 0 to 1; 0 when `whole` is 0.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "a display share needs no more than the 24 bits of an f32, and it lies in 0..=1"
)]
pub(crate) fn share(part: u128, whole: u128) -> f32 {
    if whole == 0 {
        return 0.0;
    }
    (part.min(whole) as f64 / whole as f64) as f32
}

fn people(count: u64) -> String {
    human_numbers::grouped(count.into())
}

fn hours(count: u128) -> String {
    format!("{} hours", human_numbers::grouped(count))
}

impl Standing {
    /// The words of a well's tooltip.
    pub(crate) fn well_lines(&self, kind: WellKind) -> Vec<String> {
        let mut lines: Vec<String> = self
            .wells
            .iter()
            .filter(|well| well.kind == kind)
            .map(|well| {
                format!(
                    "{} people stand here. They work {} a turn, which is how deep the well is.",
                    people(well.persons),
                    hours(well.hours.into())
                )
            })
            .collect();
        match kind {
            WellKind::GoingAlong => lines.push(
                "What the order pays them isn't threatened, so they go along with it.".to_owned(),
            ),
            WellKind::Fascism => lines.push(
                "What the order pays them is threatened, and they still live off it. They climb \
                 out only once it no longer covers them."
                    .to_owned(),
            ),
            WellKind::Movement => lines.push(
                match self.movement {
                    Some(MovementStanding::Proven) => {
                        "The movement has proven it can keep people alive."
                    }
                    Some(MovementStanding::Unproven) => {
                        "Nobody can come here yet. The movement hasn't proven it can keep \
                         people alive."
                    }
                    Some(MovementStanding::NoOrganization) => {
                        "Nobody can come here. This campaign has no organization."
                    }
                    None => "This turn was kept before the game weighed the movement.",
                }
                .to_owned(),
            ),
        }
        lines
    }

    /// The words of a body's tooltip.
    pub(crate) fn body_lines(&self, kind: BodyKind) -> Vec<String> {
        let commanded = self
            .bodies
            .iter()
            .find(|body| body.kind == kind)
            .map_or(0, |body| body.hours);
        let mut lines = vec![match kind {
            BodyKind::Phi => format!(
                "Hands the county's people {} a turn beyond their own labor, profit included.",
                hours(commanded.into())
            ),
            BodyKind::Businesses | BodyKind::State | BodyKind::Organization => format!(
                "Commands {} of work a turn. Its size shows them.",
                hours(commanded.into())
            ),
        }];
        lines.push(match kind {
            BodyKind::Phi => "Its lines run to each group it pays. The game reads it as the \
                              labor in what their pay buys."
                .to_owned(),
            BodyKind::Businesses => {
                "The hours worked in the workplaces that the State doesn't run.".to_owned()
            }
            BodyKind::State => {
                "Its lines are what the public budgets transfer to each group.".to_owned()
            }
            BodyKind::Organization => format!(
                "The police spent {} against it.",
                hours(self.repression_hours.into())
            ),
        });
        lines
    }

    /// The words of a particle's tooltip.
    pub(crate) fn particle_lines(&self, particle: &Particle) -> Vec<String> {
        let split = &particle.split;
        let mut lines = vec![format!("{} people", people(particle.persons))];
        let stands: Vec<String> = WellKind::ALL
            .into_iter()
            .map(|kind| (kind.persons(split), kind.name().to_lowercase()))
            .chain([
                (split.stranded, "stranded".to_owned()),
                (split.unread, "not read yet".to_owned()),
            ])
            .filter(|(count, _)| *count != 0)
            .map(|(count, place)| format!("{} {place}", people(count)))
            .collect();
        lines.push(format!("Where they stand: {}", stands.join(", ")));
        let classes: Vec<String> = particle
            .classes
            .iter()
            .map(|(class, count)| format!("{} {}", people(*count), mapping::class_name(*class)))
            .collect();
        lines.push(format!("Class: {}", classes.join(", ")));
        if particle.hours != 0 {
            lines.push(format!(
                "They give {} and their pay buys {}",
                hours(particle.hours.into()),
                hours(u128::from(particle.hours_commanded_micros) / 1_000_000)
            ));
        }
        for pull in &particle.pulls {
            let money = human_numbers::currency_to_dollar(pull.money_micros.into());
            let what = match pull.from {
                BodyKind::Phi => "beyond their own labor",
                BodyKind::State | BodyKind::Businesses | BodyKind::Organization => {
                    "in public money"
                }
            };
            lines.push(pull.micro_hours.map_or_else(
                || format!("The order pays them {money} {what}. Nobody there is paid a wage"),
                |bought| {
                    format!(
                        "The order pays them {money} {what}, which buys {}",
                        hours(bought / 1_000_000)
                    )
                },
            ));
        }
        lines
    }

    /// The words of a particle's ties, the most workers first.
    pub(crate) fn tie_lines(&self, index: usize) -> Vec<String> {
        let mut ties: Vec<(&Tie, usize)> = self
            .ties
            .iter()
            .filter_map(|tie| match tie.ends {
                (first, second) if first == index => Some((tie, second)),
                (first, second) if second == index => Some((tie, first)),
                _ => None,
            })
            .collect();
        ties.sort_by_key(|(tie, other)| (std::cmp::Reverse(tie.workers), *other));
        ties.into_iter()
            .map(|(tie, other)| {
                format!(
                    "{} with {} at {} workplaces",
                    tie.kind.name(),
                    self.particles[other].name,
                    human_numbers::grouped(tie.workplaces.into())
                )
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "standing_tests.rs"]
pub(super) mod tests;
