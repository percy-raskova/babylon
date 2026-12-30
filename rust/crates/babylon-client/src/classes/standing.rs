//! Where the people of the county stand, as the other side of the class plate reads it.
//!
//! One committed full reading becomes wells, particles, bodies, pulls and ties (ADR500). It is
//! a picture of the count the engine already keeps (ADR366) and computes nothing of its own:
//!
//! - A particle is a household group (ADR317 R4). It has one ball in each place where some of
//!   its people stand, as large as the people there, so a split group is seen in both places
//!   and no ball floats where nobody stands.
//! - A well is a place to stand: going along, fascism, or the movement. It is as deep as the
//!   hours of work of the people in it. People left stranded stand outside every well, since
//!   nobody keeps them alive.
//! - A body is a side that commands hours: the businesses, the State and the organization. Over
//!   them hangs what the order pays the county's people beyond their own labor.
//! - A pull is what a body pays a group, in the hours that group's own wage buys. No rate
//!   joins an hour to a dollar for the county (ADR317 R1): each group's money is set against
//!   that group's own hours alone.
//! - A tie joins two groups that work at one workplace or more in common.
//!
//! It is placed, not pulled: no force moves a ball, and each stands where its people do.

use babylon_kernel::economic_identity::EconomicFunction;
use babylon_persistence::observer_reader::{
    ClassOrientation, ClassRelation, CountyClassGraph, HouseholdGroup, MovementStanding,
};
use babylon_practice_contract as contract;
use bevy::prelude::{Vec2, Vec3};
use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};

use super::mapping;
use crate::household_names;
use crate::human_numbers;
use crate::tooltip;

/// How far each well stands from the centre of the plate.
const WELL_REACH: f32 = 5.4;
/// How far out the stranded stand, past every well.
const STRANDED_REACH: f32 = 8.3;
/// How deep the deepest well is.
pub(crate) const DEEPEST: f32 = 1.9;
/// How wide a well is: the distance at which its wall is steepest.
const WELL_WIDTH: f32 = 2.3;
/// The radius of a ball that holds every person of the county.
const WHOLE_COUNTY_RADIUS: f32 = 1.35;
/// The radius of the smallest ball: a crew of four is seen, though it is drawn too large.
const LEAST_RADIUS: f32 = 0.09;
/// The gap kept between two balls that stand in one place.
const BALL_GAP: f32 = 0.1;
/// How far apart the tries for a free place lie, and how many there are.
const TRY_STEP: f32 = 0.16;
const TRIES: u16 = 4_000;
/// The turn from one try to the next: the golden angle, so the tries fill a disc evenly.
const TRY_TURN: f32 = 2.399_963;
/// How far the drawn plate reaches from its centre.
pub(crate) const PLATE_REACH: f32 = 10.5;
/// The direction of the edge of the plate that faces the camera at its home pose.
pub(crate) const FRONT: f32 = PI / 2.0 - super::scene::HOME_YAW;

/// A side people can stand on.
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
        // The movement stands nearest to the player, and the two others behind it.
        let turn = match self {
            Self::GoingAlong => FRONT + TAU / 3.0,
            Self::Fascism => FRONT - TAU / 3.0,
            Self::Movement => FRONT,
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

/// Where people stand: in a well, or outside every one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Side {
    Well(WellKind),
    /// They went without, and nobody has shown them a way out.
    Stranded,
}

impl Side {
    pub(crate) const ALL: [Self; 4] = [
        Self::Well(WellKind::GoingAlong),
        Self::Well(WellKind::Fascism),
        Self::Well(WellKind::Movement),
        Self::Stranded,
    ];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Well(kind) => kind.name(),
            Self::Stranded => "Stranded",
        }
    }

    /// The middle of the place, about which its balls stand.
    pub(crate) fn centre(self) -> Vec2 {
        match self {
            Self::Well(kind) => kind.centre(),
            Self::Stranded => Vec2::from_angle(FRONT + TAU / 6.0) * STRANDED_REACH,
        }
    }

    /// The persons of `split` that stand here.
    pub(crate) const fn persons(self, split: &ClassOrientation) -> u64 {
        match self {
            Self::Well(kind) => kind.persons(split),
            Self::Stranded => split.stranded,
        }
    }
}

/// The people of one group who stand in one place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Ball {
    /// The group, by its place in [`Standing::particles`].
    pub(crate) particle: usize,
    pub(crate) side: Side,
    pub(crate) persons: u64,
    pub(crate) radius: f32,
    /// The centre of the ball, resting on the plate.
    pub(crate) at: Vec3,
}

/// One well with who stands in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Well {
    pub(crate) kind: WellKind,
    pub(crate) persons: u64,
    /// The hours on the clock of the people in it.
    pub(crate) hours: u64,
}

/// Φ, imperial rent: the hours of others that the county's pay buys beyond the hours it gave
/// (ADR425 C1.1). It is the one figure on the plate with that name. What the lines carry is
/// another (ADR500 T4). The reader checks the foundation and the workforce record. Require hours
/// given and rent from every class. Do not promote a partial reading to a county total.
fn imperial_rent_hours(graph: &CountyClassGraph) -> Option<u64> {
    if graph.groups.is_empty()
        || graph
            .groups
            .iter()
            .any(|group| group.rent_share_micros.is_none())
    {
        return None;
    }
    let micros = graph.classes.iter().try_fold(0_u128, |sum, class| {
        class.hours_given_micros?;
        Some(sum + u128::from(class.imperial_rent_micros?))
    })?;
    u64::try_from(micros / 1_000_000).ok()
}

/// A side that commands hours of work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum BodyKind {
    /// What the order pays the county's people beyond their own labour, profit included. It isn't Φ:
    /// a group's share is counted at the group's own wage, and profit is in it.
    Order,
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
            Self::Order => "What the order pays",
            Self::Businesses => "The businesses",
            Self::State => "The State",
            Self::Organization => "Your organization",
        }
    }

    /// Where the body stands: the order over the middle of the plate, and any other over the well it
    /// holds people in, past its far wall.
    pub(crate) fn place(self) -> Vec3 {
        let (over, turn, height) = match self {
            Self::Order => return Vec3::new(0.0, 4.6, 0.0),
            Self::Businesses => (WellKind::GoingAlong, 0.55, 2.4),
            Self::State => (WellKind::GoingAlong, -0.55, 2.4),
            Self::Organization => (WellKind::Movement, -0.62, 1.6),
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
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Standing {
    /// Φ in hours, where both readings are complete.
    imperial_rent: Option<u64>,
    pub(crate) wells: [Well; 3],
    pub(crate) bodies: Vec<Body>,
    pub(crate) particles: Vec<Particle>,
    /// One ball for each place where some of a group's people stand.
    pub(crate) balls: Vec<Ball>,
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
    group.budget.map_or_else(
        || group.name.clone(),
        |key| household_names::name(key).to_owned(),
    )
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
        (BodyKind::Order, group.rent_share_micros.unwrap_or_default()),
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
    let parts = contract::split_by_largest_remainder(u128::from(particle.hours), &weights);
    let mut hours = [0; 3];
    if let Ok(parts) = parts {
        for (into, part) in hours.iter_mut().zip(parts) {
            *into = u64::try_from(part).unwrap_or(u64::MAX);
        }
    }
    hours
}

/// Tells groups of one kind apart: the largest keeps the name of the kind, and any other is the
/// people it holds, out of that kind.
fn tell_apart(particles: &mut [Particle]) {
    let mut largest: BTreeMap<String, (u64, usize)> = BTreeMap::new();
    for (index, particle) in particles.iter().enumerate() {
        let found = largest.entry(particle.name.clone()).or_default();
        if particle.persons > found.0 {
            *found = (particle.persons, index);
        }
    }
    for (index, particle) in particles.iter_mut().enumerate() {
        if largest[&particle.name].1 != index {
            let kind = particle.name.to_lowercase();
            particle.name = format!("{} from {kind}", counted_people(particle.persons));
        }
    }
}

/// Where each group's people stand, one ball for each place: the ball of the largest group at the
/// middle of the place, and every other at the nearest free point of a spiral about it. The order
/// goes by whole groups, so people who change sides don't shuffle the balls of a place.
fn balls(particles: &[Particle], depths: [f32; 3]) -> Vec<Ball> {
    let county: u64 = particles.iter().map(|found| found.persons).sum();
    let mut placed: Vec<Ball> = Vec::new();
    for side in Side::ALL {
        let mut here: Vec<(u64, usize)> = particles
            .iter()
            .enumerate()
            .map(|(index, particle)| (side.persons(&particle.split), index))
            .filter(|(persons, _)| *persons != 0)
            .collect();
        here.sort_by_key(|(_, index)| (std::cmp::Reverse(particles[*index].persons), *index));
        let mut stood: Vec<(Vec2, f32)> = Vec::new();
        for (persons, particle) in here {
            let radius = (share(persons.into(), county.into()).cbrt() * WHOLE_COUNTY_RADIUS)
                .max(LEAST_RADIUS);
            let at = side.centre() + free_point(&stood, radius);
            stood.push((at - side.centre(), radius));
            let height = Standing::height(depths, at) + radius;
            placed.push(Ball {
                particle,
                side,
                persons,
                radius,
                at: Vec3::new(at.x, height, at.y),
            });
        }
    }
    placed
}

/// The first point of the spiral where a ball of `radius` covers none that stands.
pub(super) fn free_point(stood: &[(Vec2, f32)], radius: f32) -> Vec2 {
    let point = |step: u16| {
        let step = f32::from(step);
        Vec2::from_angle(step * TRY_TURN) * TRY_STEP * step.sqrt()
    };
    (0..TRIES)
        .map(point)
        .find(|at| {
            stood
                .iter()
                .all(|(other, wide)| at.distance(*other) >= wide + radius + BALL_GAP)
        })
        .unwrap_or_else(|| point(TRIES))
}

impl Standing {
    /// Maps one full reading. The public reading withholds where persons stand, so nothing
    /// maps it.
    pub(crate) fn of(graph: &CountyClassGraph) -> Self {
        let mut particles: Vec<Particle> = graph.groups.iter().map(particle).collect();
        tell_apart(&mut particles);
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
        // The body is as large as the sum of its lines, in whole hours.
        let paid: u128 = particles
            .iter()
            .flat_map(|particle| &particle.pulls)
            .filter(|pull| pull.from == BodyKind::Order)
            .filter_map(|pull| pull.micro_hours)
            .sum();
        let mut bodies = vec![
            Body {
                kind: BodyKind::Order,
                hours: u64::try_from(paid / 1_000_000).unwrap_or(u64::MAX),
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
        let balls = balls(&particles, depths_of(&wells));
        Self {
            imperial_rent: imperial_rent_hours(graph),
            balls,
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

    /// How deep each well is drawn: its hours' share of the hours in the fullest one.
    pub(crate) fn depths(&self) -> [f32; 3] {
        depths_of(&self.wells)
    }

    /// The height of the plate at `at`: level far from every well.
    pub(crate) fn height(depths: [f32; 3], at: Vec2) -> f32 {
        -Self::deep(depths, at).iter().sum::<f32>()
    }

    /// How far each well draws the plate down at `at`.
    pub(crate) fn deep(depths: [f32; 3], at: Vec2) -> [f32; 3] {
        let mut wells = WellKind::ALL.into_iter().zip(depths);
        [(); 3].map(|()| {
            wells.next().map_or(0.0, |(kind, depth)| {
                let far = at.distance_squared(kind.centre());
                depth * (-far / (2.0 * WELL_WIDTH * WELL_WIDTH)).exp()
            })
        })
    }

    /// The ball of the group at `particle` where most of its people stand, which its pulls and its
    /// ties run to; `None` where none of its people has been read.
    pub(crate) fn main_ball(&self, particle: usize) -> Option<&Ball> {
        self.balls
            .iter()
            .filter(|ball| ball.particle == particle)
            .reduce(|main, ball| {
                if ball.persons > main.persons {
                    ball
                } else {
                    main
                }
            })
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

fn depths_of(wells: &[Well; 3]) -> [f32; 3] {
    let deepest = wells.iter().map(|well| well.hours).max().unwrap_or(0);
    wells.map(|well| share(well.hours.into(), deepest.into()) * DEEPEST)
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

fn counted_people(count: u64) -> String {
    tooltip::counted(count.into(), "person", "people")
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

    /// The words of the box of the people outside every well.
    pub(crate) fn stranded_lines(&self) -> Vec<String> {
        vec![
            format!("{} went without this turn.", counted_people(self.stranded)),
            "The order doesn't cover them, and nobody has shown them another way to live."
                .to_owned(),
        ]
    }

    /// The words of a body's tooltip.
    pub(crate) fn body_lines(&self, kind: BodyKind) -> Vec<String> {
        let commanded = self
            .bodies
            .iter()
            .find(|body| body.kind == kind)
            .map_or(0, |body| body.hours);
        let mut lines = vec![match kind {
            BodyKind::Order if self.imperial_rent.is_none() => {
                "The household total is unknown for this turn.".to_owned()
            }
            BodyKind::Order => format!(
                "Its lines add up to {} this turn, including profit.",
                hours(commanded.into())
            ),
            BodyKind::Businesses | BodyKind::State | BodyKind::Organization => format!(
                "Commands {} of work a turn. Its size shows them.",
                hours(commanded.into())
            ),
        }];
        lines.push(match kind {
            BodyKind::Order => "Each line shows what the group's share buys at its own wage. Groups without wages show money only."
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
        if let (BodyKind::Order, Some(rent)) = (kind, self.imperial_rent) {
            lines.push(format!(
                "Φ, imperial rent, is {}: what pay here buys of other workers' time, beyond the hours given.",
                hours(rent.into())
            ));
        }
        lines
    }

    /// What a body is called on the plate, over the hours it commands. The order has no figure where a part of
    /// the county's hours is missing (ADR425).
    pub(crate) fn body_name(&self, body: &Body) -> String {
        let name = body.kind.name();
        if body.kind == BodyKind::Order && self.imperial_rent.is_none() {
            return name.to_owned();
        }
        format!("{name}\n{}", hours(body.hours.into()))
    }

    /// The words of a particle's tooltip.
    pub(crate) fn particle_lines(&self, particle: &Particle) -> Vec<String> {
        let split = &particle.split;
        let mut lines = vec![counted_people(particle.persons)];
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
                "They work {} on the clock and their pay buys {}",
                hours(particle.hours.into()),
                hours(u128::from(particle.hours_commanded_micros) / 1_000_000)
            ));
        }
        for pull in &particle.pulls {
            if pull.from == BodyKind::Order && self.imperial_rent.is_none() {
                lines.push("The order pays them more than their own labor".to_owned());
                continue;
            }
            let money = human_numbers::currency_to_dollar(pull.money_micros.into());
            let what = match pull.from {
                BodyKind::Order => "beyond their own labor, including profit",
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
                    "{} with {} at {}",
                    tie.kind.name(),
                    self.particles[other].name.to_lowercase(),
                    tooltip::counted(tie.workplaces.into(), "workplace", "workplaces")
                )
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "standing_tests.rs"]
pub(super) mod tests;
