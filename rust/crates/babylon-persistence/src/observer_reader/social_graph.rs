//! One county's social graph for one closed period (PER-210): its household groups, the ties between them, the acts they
//! took part in together and what pulls on them.
//!
//! Like the class reading it is a view of the stored graph and never a new measure. Every number says what it counts and
//! which book it is from ([`Figure`]). Every tie, act and pull names the homes, workplaces and companies it runs through by
//! the ids that the map, the workplace pages and the company pages use, so a reader can go from any of them to the others.
//!
//! What is not here is not in the game yet: kitchens and study. They come in as more [`ActKind`]s, and nothing below has to
//! change for them.

use super::{
    ClassNode, ClassRelation, KeptGraph, MovementStanding, Reading, StoredClassGraph,
    StoredHyperedge, DISTRIBUTIONS, EMPLOYED, LEFT_OUT, REFUSED,
};
use crate::economic_catalog::CapturedEconomicCatalog;
use crate::observer_reader::ObserverEconomyError;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::stable_state::StableGraphState;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::{CompanyId, FinalDemandPrincipalId, SiteId};
use babylon_tick::common_hours::{self, Common, Stood, Turned};
use babylon_tick::company_graph;
use babylon_tick::strike_reading::StrikeEnd;
use std::collections::{BTreeMap, BTreeSet};

/// What a figure counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FigureUnit {
    Persons,
    /// People at work; one person can work at more places than one.
    Workers,
    Hours,
    /// Millionths of an hour.
    MicroHours,
    /// Millionths of the currency unit.
    MicroMoney,
    Periods,
}

/// The book that a figure is from: the step of the period that wrote it, on the element of the graph that holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FigureBook {
    /// Who stands in which class, with their hours and income (ADR342, ADR425).
    Classes,
    /// Who works at which workplace, their hours and pay, and whom the transfer misses there (ADR425).
    Workforce,
    /// What each company paid its owners.
    Owners,
    /// Where people's survival puts them, and what they weighed (ADR366).
    Orientation,
    /// The hours each group struck, gave in help and worked through, by strike (ADR502).
    Strikes,
}

/// A number with what it counts and the book it is from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Figure {
    pub amount: u64,
    pub unit: FigureUnit,
    pub book: FigureBook,
}

impl Figure {
    const fn new(amount: u64, unit: FigureUnit, book: FigureBook) -> Self {
        Self { amount, unit, book }
    }

    /// The sum of two figures of one unit and one book.
    fn plus(self, amount: u64) -> Reading<Self> {
        Ok(Self {
            amount: self.amount.checked_add(amount).ok_or(REFUSED)?,
            ..self
        })
    }
}

/// A workplace that a tie, an act or a pull runs through.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SocialPlace {
    /// What the map and the workplace pages know it by.
    pub site: SiteId,
    /// The company it belongs to; `None` for a workplace of no company, as an office or an owner-run shop is.
    pub company: Option<CompanyId>,
    /// The county it stands in; `None` where it stands in no county.
    pub county: Option<CountyGeoid>,
}

/// One household group of the county.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SocialGroup {
    pub home: FinalDemandPrincipalId,
    /// The local name of the group's graph node, by which the class reading knows it.
    pub name: String,
    /// The classes its people stand in, in declaration order.
    pub classes: Vec<(ClassRelation, Figure)>,
    /// Where its people survive: going along, with the movement, with the fascists, and with nobody.
    pub standing: [Figure; 4],
    /// Its people whom the orientation has not read.
    pub unread: Figure,
    /// Its people who have a job, wherever they work.
    pub workers: Figure,
    pub hours: Figure,
    pub wages: Figure,
}

/// Which side of the line people stand on (ADR425): whether an hour's pay buys more labour than the hours they give.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CrewSide {
    /// Their pay buys more labour than they give: they live off the transfer.
    Gains,
    /// They give as much as they get, or more: the transfer misses them.
    Missed,
}

/// Who stands at one end of a tie.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TieEnd {
    /// A household group.
    Home(FinalDemandPrincipalId),
    /// The county's people at one workplace who stand on one side of the line there, of whatever group.
    Crew { site: SiteId, side: CrewSide },
}

/// What a tie is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TieKind {
    /// Two groups with people at the same workplaces, and as many hours together over the past year as against each other,
    /// as a rule none.
    SideBySide,
    /// Two groups that gave more hours together than against each other to the acts of the past year. Never where one of
    /// them drew profit from the other's work: that has to stop first.
    Solidarity,
    /// Two groups that gave more hours against each other than together to the acts of the past year: one side worked
    /// through what the other struck for.
    Against,
    /// The two sides of the line at one workplace: the order pays one more than its own hours buy, and leaves the other
    /// out.
    BoughtOff,
    /// The first group owns part of the company that the second works for, and drew profit from it this period.
    Extraction,
}

/// The people of one group at one workplace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SocialCrew {
    pub place: SocialPlace,
    pub home: FinalDemandPrincipalId,
    pub workers: Figure,
    /// Of those, the people the transfer misses (ADR425).
    pub missed: Figure,
}

/// A tie inside the county.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SocialTie {
    pub kind: TieKind,
    /// For [`TieKind::Extraction`] the owners and then the people who work for them, for [`TieKind::BoughtOff`] those who
    /// gain and then those left out, else in the order of the groups' ids.
    pub ends: [TieEnd; 2],
    /// The people of each end at the workplaces it runs through; `None` for owners.
    pub people: [Option<Figure>; 2],
    /// What passed from the second end to the first this period: the profit that the first drew from the companies the
    /// second works for, all of it and never a part per worker. `None` where nothing on the books passes.
    pub drawn: Option<Figure>,
    /// Every crew it runs through, in the order of the workplaces' ids and then the groups'; empty only where neither end
    /// has people at a workplace of the acts that tie them.
    pub through: Vec<SocialCrew>,
    /// The hours that the two groups gave to the same acts in the past year; `None` where they shared none, and for a tie
    /// that is not between two groups as they stand beside each other.
    pub common: Option<CommonHours>,
}

/// The hours two groups gave to the same acts in the past year. Hours that had nobody
/// of the other group beside them or against them are in neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommonHours {
    pub together: Figure,
    pub against: Figure,
}

impl CommonHours {
    /// How many hours more against than together: what the tie is short of solidarity, and below nothing past it.
    #[must_use]
    pub fn short_hours(&self) -> i128 {
        i128::from(self.against.amount) - i128::from(self.together.amount)
    }
}

/// What an act is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActKind {
    Strike,
}

/// One workplace of an act, and how the act went there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActPlace {
    /// The local name of the tie that holds the act here on the graph, the same from one period to the next.
    pub id: String,
    pub place: SocialPlace,
    /// The first period of it here.
    pub began: u64,
    pub periods: Figure,
    /// How it stands here, or how it ended.
    pub end: StrikeEnd,
}

/// What one group did in an act at one workplace: on the act's side, against it, or some of its people each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActPart {
    pub home: FinalDemandPrincipalId,
    pub place: SocialPlace,
    /// The hours it struck.
    pub hours: Figure,
    /// The periods it was out.
    pub periods: Figure,
    /// The hours its members gave to talking with people there.
    pub helped: Figure,
    /// The hours it worked there while people were out.
    pub through: Figure,
}

/// An act that groups took part in together, one tie among all of them: a strike that spread is one act with several
/// workplaces, and never one for each (ADR506).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SocialAct {
    pub kind: ActKind,
    /// The period in which the organization called it, or the first period of it where nobody did.
    pub called: u64,
    /// The workplaces it came to that somebody of this county was in it at, the earliest first; never empty.
    pub places: Vec<ActPlace>,
    /// What every group there did, of this county or another, by group and then workplace.
    pub parts: Vec<ActPart>,
}

impl SocialAct {
    /// The last period of it anywhere.
    #[must_use]
    pub fn last(&self) -> u64 {
        let last = |here: &ActPlace| (here.began + here.periods.amount).saturating_sub(1);
        self.places.iter().map(last).max().unwrap_or(self.called)
    }

    /// What each group gave to it and worked through it, over all of its workplaces; none on overflow.
    fn stood(&self) -> Option<BTreeMap<FinalDemandPrincipalId, Stood>> {
        let mut stood: BTreeMap<_, Stood> = BTreeMap::new();
        for part in &self.parts {
            let side = stood.entry(part.home).or_default();
            let given = part.hours.amount.checked_add(part.helped.amount)?;
            side.given = side.given.checked_add(given)?;
            side.through = side.through.checked_add(part.through.amount)?;
        }
        Some(stood)
    }

    /// Whether it still stands anywhere.
    #[must_use]
    pub fn stands(&self) -> bool {
        self.places
            .iter()
            .any(|here| here.end == StrikeEnd::Standing)
    }
}

/// Who pulls on a group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PullSource {
    /// What the order pays the group beyond its own labour. This is one side of its comparison (ADR366 R2) and not Φ:
    /// Φ is [`SocialTransfer`].
    OrderBeyondLabour,
    /// Public programs and transfers.
    State,
    /// The profit a company paid the group.
    Company(CompanyId),
}

/// One pull on one group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SocialPull {
    pub from: PullSource,
    pub to: FinalDemandPrincipalId,
    pub figure: Figure,
}

/// Φ of one class of the county (ADR425): what its pay buys of the world's labour at the average pay of the regions
/// still open, against the hours it gave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SocialTransfer {
    pub class: ClassRelation,
    pub commanded: Figure,
    pub given: Figure,
}

impl SocialTransfer {
    /// Φ in millionths of an hour: above nothing where the class gets more labour than it gives.
    #[must_use]
    pub fn phi_micro_hours(&self) -> i128 {
        i128::from(self.commanded.amount) - i128::from(self.given.amount)
    }
}

/// The movement against the forces, the same for every group of the county (ADR366).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SocialMovement {
    pub standing: MovementStanding,
    /// The hours the organization's members gave.
    pub given: Figure,
    /// The paid hours the forces spent against it.
    pub against: Figure,
}

/// One county's social graph for one closed period.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SocialGraph {
    pub county: CountyGeoid,
    /// In the order of their ids, as every list below that names no other.
    pub groups: Vec<SocialGroup>,
    /// In the order of [`TieKind`], then by ends.
    pub ties: Vec<SocialTie>,
    /// By the period they were called in, then by their first tie's name.
    pub acts: Vec<SocialAct>,
    /// By the group pulled, then by source. A pull of nothing is left out.
    pub pulls: Vec<SocialPull>,
    /// The classes that are paid for their labour. Empty for a period kept before their hours were.
    pub transfer: Vec<SocialTransfer>,
    /// `None` for a period kept before the orientation weighed on the classes.
    pub movement: Option<SocialMovement>,
}

/// The lasting ids of what the graph names.
#[derive(Clone, Debug, Default)]
pub(crate) struct SocialNames {
    pub(crate) homes: BTreeMap<String, FinalDemandPrincipalId>,
    pub(crate) places: BTreeMap<String, SocialPlace>,
    pub(crate) companies: BTreeMap<String, CompanyId>,
}

impl SocialNames {
    /// The names that the campaign of `catalog` opened with, in the graph `scope`. Nobody and nothing on this graph
    /// is founded later.
    pub(crate) fn of(scope: &str, catalog: &CapturedEconomicCatalog) -> Self {
        let local = |key: &StableElementKey| match key {
            StableElementKey::Node {
                scenario,
                local_name,
            } if scenario == scope => Some(local_name.clone()),
            _ => None,
        };
        let roster = catalog.national_companies();
        let owned: BTreeMap<SiteId, CompanyId> = roster
            .iter()
            .flat_map(|roster| &roster.members)
            .map(|row| (row.site, row.company.id()))
            .collect();
        let opening = catalog.opening();
        Self {
            homes: opening
                .households
                .iter()
                .filter_map(|home| Some((local(&home.subject)?, home.principal_id)))
                .collect(),
            places: opening
                .sites
                .iter()
                .filter_map(|site| {
                    let place = SocialPlace {
                        site: site.site_id,
                        company: owned.get(&site.site_id).copied(),
                        county: match site.location {
                            EconomicLocation::County(place) => Some(place.geoid()),
                            _ => None,
                        },
                    };
                    Some((local(&site.subject)?, place))
                })
                .collect(),
            companies: roster
                .iter()
                .flat_map(|roster| &roster.companies)
                .filter_map(|row| {
                    let id = row.key.id();
                    Some((local(&company_graph::company_key(scope, id))?, id))
                })
                .collect(),
        }
    }

    fn home(&self, name: &str) -> Reading<FinalDemandPrincipalId> {
        self.homes.get(name).copied().ok_or(REFUSED)
    }

    fn place(&self, name: &str) -> Reading<SocialPlace> {
        self.places.get(name).copied().ok_or(REFUSED)
    }
}

const STRIKE: &str = "STRIKE";
const BEGAN: &str = "strike/began";
const TURNS: &str = "strike/turns";
const CALLED: &str = "strike/called";
const END: &str = "strike/end";
const HOURS: &str = "strike/hours";
const TURNS_OUT: &str = "strike/turns-out";
const HELPED: &str = "strike/helped";
const THROUGH: &str = "strike/through";
/// How a strike stands, in the order the campaign declares.
const ENDS: [StrikeEnd; 4] = [
    StrikeEnd::Standing,
    StrikeEnd::Won,
    StrikeEnd::CalledOff,
    StrikeEnd::WentBack,
];

/// Every strike that a household of `homes` is in, with all of its members.
fn strikes(graph: &KeptGraph<'_>, homes: &BTreeSet<&str>) -> Reading<Vec<StoredHyperedge>> {
    graph.hyperedges(&graph.holding("strike", STRIKE, homes), None)
}

/// The people each group of the county has at each workplace, where it has any.
type Crews = BTreeMap<SocialPlace, BTreeMap<FinalDemandPrincipalId, SocialCrew>>;

fn crews(edges: &[StoredHyperedge], homes: &BTreeSet<&str>, names: &SocialNames) -> Reading<Crews> {
    let mut found = Crews::new();
    let people = |amount| Figure::new(amount, FigureUnit::Workers, FigureBook::Workforce);
    for edge in edges {
        let (place, members) = super::county_members(edge, homes)?;
        for member in members {
            let workers = super::amount(&member.values, EMPLOYED)?;
            let missed = super::amount(&member.values, LEFT_OUT)?;
            if missed > workers {
                return Err(REFUSED);
            }
            if workers != 0 {
                let place = names.place(place)?;
                let home = names.home(&member.name)?;
                let crew = SocialCrew {
                    place,
                    home,
                    workers: people(workers),
                    missed: people(missed),
                };
                found.entry(place).or_default().insert(home, crew);
            }
        }
    }
    Ok(found)
}

/// The people of one group who have a job, over every workplace.
fn workers_of(home: FinalDemandPrincipalId, crews: &Crews) -> Reading<Figure> {
    let nobody = Figure::new(0, FigureUnit::Workers, FigureBook::Workforce);
    let mut theirs = crews.values().filter_map(|here| here.get(&home));
    theirs.try_fold(nobody, |sum, crew| sum.plus(crew.workers.amount))
}

/// The people of `crews` that `of` counts.
fn people<'a>(
    crews: impl IntoIterator<Item = &'a SocialCrew>,
    of: impl Fn(&SocialCrew) -> u64,
) -> Reading<Option<Figure>> {
    crews
        .into_iter()
        .try_fold(
            Figure::new(0, FigureUnit::Workers, FigureBook::Workforce),
            |sum, crew| sum.plus(of(crew)),
        )
        .map(Some)
}

/// The ties of two groups with people at the same workplaces.
fn side_by_side(crews: &Crews) -> Reading<Vec<SocialTie>> {
    let mut ties: BTreeMap<[FinalDemandPrincipalId; 2], Vec<SocialCrew>> = BTreeMap::new();
    for here in crews.values() {
        for (first, one) in here {
            for (second, other) in here.range(*first..).skip(1) {
                ties.entry([*first, *second])
                    .or_default()
                    .extend([*one, *other]);
            }
        }
    }
    ties.into_iter()
        .map(|(ends, through)| {
            let of = |end| {
                people(
                    through.iter().filter(|crew| crew.home == end),
                    |crew: &SocialCrew| crew.workers.amount,
                )
            };
            Ok(SocialTie {
                kind: TieKind::SideBySide,
                ends: ends.map(TieEnd::Home),
                people: [of(ends[0])?, of(ends[1])?],
                drawn: None,
                through,
                common: None,
            })
        })
        .collect()
}

/// The tie across the line at each workplace that has people on both sides of it.
fn across_the_line(crews: &Crews) -> Reading<Vec<SocialTie>> {
    let mut ties = Vec::new();
    for (place, here) in crews {
        let gains = people(here.values(), |crew| {
            crew.workers.amount - crew.missed.amount
        })?;
        let missed = people(here.values(), |crew| crew.missed.amount)?;
        if [gains, missed]
            .iter()
            .flatten()
            .any(|figure| figure.amount == 0)
        {
            continue;
        }
        ties.push(SocialTie {
            kind: TieKind::BoughtOff,
            ends: [CrewSide::Gains, CrewSide::Missed].map(|side| TieEnd::Crew {
                site: place.site,
                side,
            }),
            people: [gains, missed],
            drawn: None,
            through: here.values().copied().collect(),
            common: None,
        });
    }
    Ok(ties)
}

/// What each group of the county drew from each company, where it drew anything.
fn drawn(
    edges: &[StoredHyperedge],
    homes: &BTreeSet<&str>,
    names: &SocialNames,
) -> Reading<BTreeMap<(CompanyId, FinalDemandPrincipalId), u64>> {
    let mut found = BTreeMap::new();
    for edge in edges {
        let (company, members) = super::county_members(edge, homes)?;
        for member in members {
            let paid = super::money(member, DISTRIBUTIONS)?;
            if paid != 0 {
                let company = *names.companies.get(company).ok_or(REFUSED)?;
                found.insert((company, names.home(&member.name)?), paid);
            }
        }
    }
    Ok(found)
}

/// The ties of owners to the people who work for them.
fn extraction(
    crews: &Crews,
    drawn: &BTreeMap<(CompanyId, FinalDemandPrincipalId), u64>,
) -> Reading<Vec<SocialTie>> {
    let mut staff: BTreeMap<CompanyId, BTreeMap<FinalDemandPrincipalId, Vec<SocialCrew>>> =
        BTreeMap::new();
    for (place, here) in crews {
        let Some(company) = place.company else {
            continue;
        };
        let staff = staff.entry(company).or_default();
        for (home, crew) in here {
            staff.entry(*home).or_default().push(*crew);
        }
    }
    let mut ties: BTreeMap<[FinalDemandPrincipalId; 2], (Figure, Vec<SocialCrew>)> =
        BTreeMap::new();
    for ((company, owner), paid) in drawn {
        for (worker, through) in staff.get(company).into_iter().flatten() {
            if worker == owner {
                continue;
            }
            let (sum, places) = ties.entry([*owner, *worker]).or_insert((
                Figure::new(0, FigureUnit::MicroMoney, FigureBook::Owners),
                Vec::new(),
            ));
            *sum = sum.plus(*paid)?;
            places.extend(through);
        }
    }
    ties.into_iter()
        .map(|(ends, (drawn, mut through))| {
            through.sort_by_key(|crew| crew.place);
            Ok(SocialTie {
                kind: TieKind::Extraction,
                ends: ends.map(TieEnd::Home),
                people: [None, people(&through, |crew| crew.workers.amount)?],
                drawn: Some(drawn),
                through,
                common: None,
            })
        })
        .collect()
}

/// What two groups gave together and against each other in a year, and where.
type InCommon = (Common, BTreeSet<SocialPlace>);

/// The hours any two groups of the county gave to the same acts, of those that count once `period` has closed, and the
/// workplaces of those acts.
fn in_common(
    acts: &[SocialAct],
    period: u64,
    ours: &BTreeSet<FinalDemandPrincipalId>,
) -> Reading<BTreeMap<[FinalDemandPrincipalId; 2], InCommon>> {
    let mut found: BTreeMap<_, (Common, BTreeSet<SocialPlace>)> = BTreeMap::new();
    for act in acts {
        if !common_hours::counts(act.last(), period) {
            continue;
        }
        let mut stood = act.stood().ok_or(REFUSED)?;
        stood.retain(|home, _| ours.contains(home));
        for (first, one) in &stood {
            for (second, other) in stood.range(*first..).skip(1) {
                let common = Common::of(*one, *other).ok_or(REFUSED)?;
                if common == Common::default() {
                    continue;
                }
                let (sum, places) = found.entry([*first, *second]).or_default();
                *sum = sum.plus(common).ok_or(REFUSED)?;
                places.extend(act.places.iter().map(|here| here.place));
            }
        }
    }
    Ok(found)
}

/// `ties` of groups side by side turned by the hours they gave to the same acts, with a tie more for each two groups that
/// only an act has brought together. `drawing` are the pairs in which one draws profit from the other's work.
fn turn(
    mut ties: Vec<SocialTie>,
    mut common: BTreeMap<[FinalDemandPrincipalId; 2], (Common, BTreeSet<SocialPlace>)>,
    crews: &Crews,
    drawing: &BTreeSet<[FinalDemandPrincipalId; 2]>,
) -> Reading<Vec<SocialTie>> {
    let hours = |amount| Figure::new(amount, FigureUnit::Hours, FigureBook::Strikes);
    let turned = |ends: &[FinalDemandPrincipalId; 2], common: Common| {
        let kind = match common.turned() {
            Turned::Against => TieKind::Against,
            Turned::Together if !drawing.contains(ends) => TieKind::Solidarity,
            Turned::Together | Turned::Neither => TieKind::SideBySide,
        };
        let told = CommonHours {
            together: hours(common.together),
            against: hours(common.against),
        };
        (kind, Some(told))
    };
    for tie in &mut ties {
        let [TieEnd::Home(first), TieEnd::Home(second)] = tie.ends else {
            return Err(REFUSED);
        };
        let ends = [first, second];
        if let Some((sum, _)) = common.remove(&ends) {
            (tie.kind, tie.common) = turned(&ends, sum);
        }
    }
    for (ends, (sum, places)) in common {
        let through: Vec<SocialCrew> = places
            .iter()
            .filter_map(|place| crews.get(place))
            .flat_map(|here| ends.iter().filter_map(|end| here.get(end)))
            .copied()
            .collect();
        let of = |end| {
            let theirs = through.iter().filter(|crew| crew.home == end);
            people(theirs, |crew: &SocialCrew| crew.workers.amount)
        };
        let (kind, told) = turned(&ends, sum);
        ties.push(SocialTie {
            kind,
            ends: ends.map(TieEnd::Home),
            people: [of(ends[0])?, of(ends[1])?],
            drawn: None,
            through,
            common: told,
        });
    }
    Ok(ties)
}

/// Every tie among the groups of `ours`: of their crews, of the owners among them, and of the acts that they took part in.
fn tied(
    crews: &Crews,
    drawn: &BTreeMap<(CompanyId, FinalDemandPrincipalId), u64>,
    acts: &[SocialAct],
    period: u64,
    ours: &BTreeSet<FinalDemandPrincipalId>,
) -> Reading<Vec<SocialTie>> {
    let extraction = extraction(crews, drawn)?;
    let drawing = extraction
        .iter()
        .filter_map(|tie| match tie.ends {
            [TieEnd::Home(owner), TieEnd::Home(worker)] => {
                Some([owner.min(worker), owner.max(worker)])
            }
            _ => None,
        })
        .collect();
    let common = in_common(acts, period, ours)?;
    let mut ties = turn(side_by_side(crews)?, common, crews, &drawing)?;
    ties.extend(across_the_line(crews)?);
    ties.extend(extraction);
    ties.sort_by_key(|tie| (tie.kind, tie.ends));
    Ok(ties)
}

/// The acts that the strikes of `strikes` are parts of. Every tie of a strike that spread names the period the whole of it
/// was called in, and people come out in a later one. A walkout nobody called names its own first period: it is an act by
/// itself, whatever else began then.
fn acts(strikes: &[StoredHyperedge], names: &SocialNames) -> Reading<Vec<SocialAct>> {
    let mut acts: BTreeMap<(u64, Option<&str>), SocialAct> = BTreeMap::new();
    for strike in strikes {
        let (here, parts) = strike_at(strike, names)?;
        let called = super::amount(&strike.values, CALLED)?;
        if called > here.began {
            return Err(REFUSED);
        }
        let alone = (called == here.began).then_some(strike.local_name.as_str());
        let act = acts.entry((called, alone)).or_insert_with(|| SocialAct {
            kind: ActKind::Strike,
            called,
            places: Vec::new(),
            parts: Vec::new(),
        });
        act.places.push(here);
        act.parts.extend(parts);
    }
    let mut acts: Vec<SocialAct> = acts.into_values().collect();
    for act in &mut acts {
        act.places
            .sort_by(|a, b| (a.began, a.place, &a.id).cmp(&(b.began, b.place, &b.id)));
        act.parts.sort_by_key(|part| (part.home, part.place));
    }
    Ok(acts)
}

/// How a strike went at the workplace of its tie, and what each group gave to it there.
fn strike_at(strike: &StoredHyperedge, names: &SocialNames) -> Reading<(ActPlace, Vec<ActPart>)> {
    let mut at = strike
        .members
        .iter()
        .filter_map(|member| names.places.get(&member.name));
    let (Some(place), None) = (at.next(), at.next()) else {
        return Err(REFUSED);
    };
    let figure = |amount, unit| Figure::new(amount, unit, FigureBook::Strikes);
    let parts = strike
        .members
        .iter()
        .filter(|member| !names.places.contains_key(&member.name))
        .map(|member| {
            Ok(ActPart {
                home: names.home(&member.name)?,
                place: *place,
                hours: figure(super::amount(&member.values, HOURS)?, FigureUnit::Hours),
                periods: figure(
                    super::amount(&member.values, TURNS_OUT)?,
                    FigureUnit::Periods,
                ),
                helped: figure(super::amount(&member.values, HELPED)?, FigureUnit::Hours),
                through: figure(super::amount(&member.values, THROUGH)?, FigureUnit::Hours),
            })
        })
        .collect::<Reading<Vec<_>>>()?;
    let end = usize::try_from(super::amount(&strike.values, END)?).map_err(|_| REFUSED)?;
    let here = ActPlace {
        id: strike.local_name.clone(),
        place: *place,
        began: super::amount(&strike.values, BEGAN)?,
        periods: figure(super::amount(&strike.values, TURNS)?, FigureUnit::Periods),
        end: *ENDS.get(end).ok_or(REFUSED)?,
    };
    Ok((here, parts))
}

/// Φ of each class that is paid for its labour.
fn transfer(classes: &[ClassNode; 6]) -> Vec<SocialTransfer> {
    let hours = |amount| Figure::new(amount, FigureUnit::MicroHours, FigureBook::Classes);
    classes
        .iter()
        .filter(|node| {
            matches!(
                node.relation,
                ClassRelation::Proletariat | ClassRelation::LabourAristocracy
            )
        })
        .filter_map(|node| {
            Some(SocialTransfer {
                class: node.relation,
                commanded: hours(node.hours_commanded_micros),
                given: hours(node.hours_given_micros?),
            })
        })
        .collect()
}

/// One county's social graph from its stored rows and the strikes its households are in.
///
/// # Errors
/// `InvalidProjection` for a stored amount that is not a whole number of its unit, and for a home, a workplace or a
/// company that the campaign's opening doesn't hold.
pub(crate) fn read(
    county: CountyGeoid,
    stored: &StoredClassGraph,
    strikes: &[StoredHyperedge],
    period: u64,
    names: &SocialNames,
) -> Result<SocialGraph, ObserverEconomyError> {
    let homes = super::read_classes(county, &stored.classes)?.homes;
    // The classes' own sums, with nothing said of the workplaces' trades.
    let classes = super::sums(county, stored, &BTreeMap::new())?.classes.nodes;
    let crews = crews(&stored.workforces, &homes, names)?;
    let drawn = drawn(&stored.owners, &homes, names)?;
    let mut pulls = Vec::new();
    let mut groups = Vec::new();
    for group in super::read_groups(county, &stored.classes)? {
        let home = names.home(&group.name)?;
        let people = |amount, book| Figure::new(amount, FigureUnit::Persons, book);
        let stands = |amount| people(amount, FigureBook::Orientation);
        let orientation = group.orientation;
        let rent = group.rent_share_micros.unwrap_or_default();
        for (from, amount, book) in [
            (PullSource::OrderBeyondLabour, rent, FigureBook::Orientation),
            (
                PullSource::State,
                group.transfers_micros,
                FigureBook::Classes,
            ),
        ] {
            if amount != 0 {
                pulls.push(SocialPull {
                    from,
                    to: home,
                    figure: Figure::new(amount, FigureUnit::MicroMoney, book),
                });
            }
        }
        groups.push(SocialGroup {
            home,
            name: group.name,
            classes: group
                .classes
                .iter()
                .map(|(class, persons)| (*class, people(*persons, FigureBook::Classes)))
                .collect(),
            standing: [
                stands(orientation.liberal),
                stands(orientation.revolutionary),
                stands(orientation.fascist),
                stands(orientation.stranded),
            ],
            unread: stands(orientation.unread),
            workers: workers_of(home, &crews)?,
            hours: Figure::new(group.hours, FigureUnit::Hours, FigureBook::Classes),
            wages: Figure::new(
                group.wages_micros,
                FigureUnit::MicroMoney,
                FigureBook::Classes,
            ),
        });
    }
    pulls.extend(drawn.iter().map(|((company, home), paid)| SocialPull {
        from: PullSource::Company(*company),
        to: *home,
        figure: Figure::new(*paid, FigureUnit::MicroMoney, FigureBook::Owners),
    }));
    groups.sort_by_key(|group| group.home);
    pulls.sort_by_key(|pull| (pull.to, pull.from));
    let acts = acts(strikes, names)?;
    let ours = groups
        .iter()
        .map(|group: &SocialGroup| group.home)
        .collect();
    let ties = tied(&crews, &drawn, &acts, period, &ours)?;
    let hours = |amount| Figure::new(amount, FigureUnit::Hours, FigureBook::Orientation);
    let movement = classes
        .iter()
        .find_map(|class| class.survival)
        .map(|survival| SocialMovement {
            standing: survival.movement,
            given: hours(survival.now.organization_hours),
            against: hours(survival.now.repression_hours),
        });
    Ok(SocialGraph {
        county,
        groups,
        ties,
        acts,
        pulls,
        transfer: transfer(&classes),
        movement,
    })
}

/// What the crews at some workplaces of a county have between them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KnownTies {
    /// The county's people at those workplaces, by workplace and then group.
    pub crews: Vec<SocialCrew>,
    /// The ties that run through those workplaces alone. What an owner drew is left out: only the books say it.
    pub ties: Vec<SocialTie>,
    /// What was done at those workplaces.
    pub acts: Vec<SocialAct>,
}

/// The county's social graph as somebody reads it who knows the workplaces of `inside` and no other. It is the same
/// reading of less: whoever knows every workplace finds the ties and the acts of the whole.
///
/// # Errors
/// Those of [`read`].
pub(super) fn known(
    county: CountyGeoid,
    stored: &StoredClassGraph,
    strikes: &[StoredHyperedge],
    period: u64,
    (names, inside): (&SocialNames, &BTreeSet<SiteId>),
) -> Reading<KnownTies> {
    let homes = super::read_classes(county, &stored.classes)?.homes;
    let mut crews = crews(&stored.workforces, &homes, names)?;
    crews.retain(|place, _| inside.contains(&place.site));
    let owners: BTreeSet<CompanyId> = crews.keys().filter_map(|place| place.company).collect();
    let mut drawn = drawn(&stored.owners, &homes, names)?;
    drawn.retain(|(company, _), _| owners.contains(company));
    let known_strikes: Vec<StoredHyperedge> = strikes
        .iter()
        .filter(|strike| {
            strike.members.iter().any(|member| {
                let place = names.places.get(&member.name);
                place.is_some_and(|place| inside.contains(&place.site))
            })
        })
        .cloned()
        .collect();
    let acts = acts(&known_strikes, names)?;
    let ours = homes
        .iter()
        .map(|name| names.home(name))
        .collect::<Reading<_>>()?;
    let mut ties = tied(&crews, &drawn, &acts, period, &ours)?;
    for tie in &mut ties {
        tie.drawn = None;
    }
    Ok(KnownTies {
        crews: crews
            .values()
            .flat_map(|here| here.values().copied())
            .collect(),
        ties,
        acts,
    })
}

/// The county's stored rows of a whole stable graph, and every strike that its people are in.
///
/// # Errors
/// Those of the county's class rows.
pub(super) fn rows(
    graph: &StableGraphState,
    county: CountyGeoid,
) -> Reading<(StoredClassGraph, Vec<StoredHyperedge>)> {
    let stored = super::county_rows(graph, county)?;
    let homes = super::read_classes(county, &stored.classes)?.homes;
    let strikes = strikes(&KeptGraph::new(graph), &homes)?;
    drop(homes);
    Ok((stored, strikes))
}

/// One county's social graph from the whole stable graph that the close of `period` left.
///
/// # Errors
/// Those of [`read`], and of the county's class rows.
#[cfg(test)]
pub(crate) fn of_period(
    graph: &StableGraphState,
    period: u64,
    county: CountyGeoid,
    names: &SocialNames,
) -> Result<SocialGraph, ObserverEconomyError> {
    let (stored, strikes) = rows(graph, county)?;
    read(county, &stored, &strikes, period, names)
}

#[cfg(test)]
#[path = "social_graph_tests.rs"]
mod tests;
