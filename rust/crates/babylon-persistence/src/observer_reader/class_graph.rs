//! One county's class hypergraph of ADR342 for one committed period, in aggregate.
//!
//! The reading is a view of the stored graph, never a new measure. A campaign keeps the whole
//! graph for its last two periods alone (`committed_material_tick_v4`), so an older period has
//! no class reading. A class node sums the six
//! `CLASS` hyperedges of the county over its households. A workforce group sums the `WORKFORCE`
//! memberships of the county's households alone, by the workplace's function and by whether
//! the workplace stands in the county. An owner node sums one company's `OWNERS` memberships of
//! the county's households alone. A link counts the households two nodes share and apportions
//! no person, hour or money amount between them.
//!
//! Persons and hours on the clock are whole numbers. The reading expresses money and
//! hours commanded or given in millionths. It refuses inexact or negative stored amounts.

use super::{ObserverEconomyError, ObserverEconomyReader};
use crate::economic_catalog::EconomicProjectionView;
use crate::economic_content::EconomicContentHandle;
use crate::graph_keyframe::{GraphSectionReference, StoredKeyframe};
use crate::identity::CampaignId;
use crate::michigan_economy;
use crate::national_economy::companies::CompanyKey;
use crate::national_household_allocation::HouseholdBudgetKey;
use crate::stored_tick::{self, StoredTickReadSource, StoredTickRelation};
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::stable_state::StableGraphState;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use babylon_tick::company_graph;
use postgres::{Row, Transaction};
use std::collections::{BTreeMap, BTreeSet};

/// The companies a county's graph names one by one; the others stand in one aggregate.
pub const NAMED_OWNERS: usize = 8;

/// The six relations of `ClassRelation`, in the declaration order the graph stores.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ClassRelation {
    Proletariat,
    LabourAristocracy,
    LabourReserve,
    Lumpen,
    Ownership,
    PublicRevenue,
}

impl ClassRelation {
    /// Every relation in declaration order.
    pub const ALL: [Self; 6] = [
        Self::Proletariat,
        Self::LabourAristocracy,
        Self::LabourReserve,
        Self::Lumpen,
        Self::Ownership,
        Self::PublicRevenue,
    ];

    /// The member name of the graph's `ClassRelation` enum.
    #[must_use]
    pub const fn member(self) -> &'static str {
        match self {
            Self::Proletariat => "PROLETARIAT",
            Self::LabourAristocracy => "LABOUR_ARISTOCRACY",
            Self::LabourReserve => "LABOUR_RESERVE",
            Self::Lumpen => "LUMPEN",
            Self::Ownership => "OWNERSHIP",
            Self::PublicRevenue => "PUBLIC_REVENUE",
        }
    }

    /// The tag that ends the local name of this relation's `CLASS` hyperedge.
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Proletariat => "proletariat",
            Self::LabourAristocracy => "labour-aristocracy",
            Self::LabourReserve => "labour-reserve",
            Self::Lumpen => "lumpen",
            Self::Ownership => "ownership",
            Self::PublicRevenue => "public-revenue",
        }
    }

    /// The declaration ordinal the graph stores for this relation.
    const fn ordinal(self) -> u64 {
        match self {
            Self::Proletariat => 0,
            Self::LabourAristocracy => 1,
            Self::LabourReserve => 2,
            Self::Lumpen => 3,
            Self::Ownership => 4,
            Self::PublicRevenue => 5,
        }
    }
}

/// One relation of the county, summed over the households that stand in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClassNode {
    pub relation: ClassRelation,
    /// The households with any nonzero amount in this relation.
    pub households: u64,
    pub persons: u64,
    /// Hours on the clock, whole.
    pub hours: u64,
    /// Income in millionths of the currency unit.
    pub income_micros: u64,
    /// The hours that their wages command over the world, in millionths of an hour: what their pay buys at the
    /// world's average pay of an hour given (ADR425).
    pub hours_commanded_micros: u64,
    /// The hours its households gave for those wages, on the clock and at home, in millionths of an hour, as the
    /// class reading stored them on the class's body (ADR425). `None` for a period kept before the bodies held them.
    pub hours_given_micros: Option<u64>,
    /// The hours the class commands through wages past the hours it gives, in millionths of an
    /// hour, as `economics/class-fundamental-theorem` stored it on the class's body (ADR365).
    /// `None` for a period kept before the class bodies were seeded.
    pub imperial_rent_micros: Option<u64>,
    /// What the households whose persons stand in the class weighed this period, as
    /// `class/orientation` stored it on the class's body (ADR366). `None` for a period kept
    /// before the orientation weighed on the bodies, and always in the public reading.
    pub survival: Option<ClassSurvival>,
    /// Whether the place was banded this period; only `Lumpen` carries it.
    pub banded: Option<bool>,
    /// Where the relation's persons survive this period (ledger 1.2).
    pub orientation: ClassOrientation,
}

/// What the households of a class weighed in one period: the two sides of the comparison each
/// household makes (ADR366 R2 and R3), summed over the households whose persons stand in the
/// class, each household whole. Money in millionths of the currency unit, hours whole.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SurvivalWeighing {
    /// What the order pays them beyond their own labour, which revolution would strip.
    pub rent_share_micros: u64,
    /// What the State paid them: public programs and transfers.
    pub social_wage_micros: u64,
    /// The raises won strikes brought them, which the order pays, whole.
    pub won_raise_micros: u64,
    /// What they bought beyond their needs.
    pub comforts_micros: u64,
    /// What the movement's fund paid their members.
    pub strike_pay_micros: u64,
    /// O: the hours the organization's members gave, the same for every class.
    pub organization_hours: u64,
    /// R: the paid hours the forces spent against the organization, the same for every class.
    pub repression_hours: u64,
}

/// The movement as the period opened, as the orientation read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovementStanding {
    /// The campaign has no organization.
    NoOrganization,
    /// The organization has not come through a fight with the State, so its provision does
    /// not count yet (ADR366 R5).
    Unproven,
    /// Its provision counts.
    Proven,
}

/// A class's survival figures for the period, and those of the period before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClassSurvival {
    pub now: SurvivalWeighing,
    /// `None` where the period before left no figures on the body.
    pub before: Option<SurvivalWeighing>,
    /// The part of the won raises the rent share already counts, in millionths: the share that
    /// commands hours beyond those given, paid out of imperial rent.
    pub won_raise_in_rent_micros: u64,
    pub movement: MovementStanding,
    /// `None` for a period kept before the break-up was read (ADR394).
    pub breakup: Option<ClassBreakup>,
}

/// What a class lost since the period before, as `decomposition/labour-aristocracy` stored it on the
/// class's body (ADR394). Only the labour aristocracy ever loses either.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClassBreakup {
    /// The persons it held a period earlier beyond those it holds.
    pub fell_out: u64,
    /// The imperial rent it had a period earlier beyond what it has, in millionths of an hour.
    pub imperial_rent_lost_micros: u64,
}

/// How the people in a relation lean this period (ADR425). Before the first close, all
/// four counts are zero and everyone is unread.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClassOrientation {
    /// Persons the orientation has not read.
    pub unread: u64,
    /// Persons who go along, and it holds.
    pub liberal: u64,
    /// Persons who survive with the movement.
    pub revolutionary: u64,
    /// Persons who lost ground and took the fascist offer to win it back.
    pub fascist: u64,
    /// Persons who went without or lost ground and have no proven way out.
    pub stranded: u64,
}

impl ClassOrientation {
    /// The order's hold on the relation: its persons who go along, liberal or fascist. A count,
    /// never a score; elections and the legislative route read it as the State's support.
    #[must_use]
    pub const fn order_holds(&self) -> u64 {
        self.liberal.saturating_add(self.fascist)
    }

    /// Add one membership's persons by how they lean (ADR425). The four counts come to all of its persons, or are all
    /// nothing before the first period is read.
    fn add(&mut self, member: &StoredMember) -> Reading<()> {
        let persons = amount(&member.values, PERSONS)?;
        let mut read = 0;
        for (field, total) in LEANINGS.into_iter().zip([
            &mut self.liberal,
            &mut self.revolutionary,
            &mut self.fascist,
            &mut self.stranded,
        ]) {
            let count = amount(&member.values, field)?;
            add(total, count)?;
            add(&mut read, count)?;
        }
        match read {
            0 => add(&mut self.unread, persons),
            all if all == persons => Ok(()),
            _ => Err(REFUSED),
        }
    }
}

/// Where a workplace stands against the county whose households work there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WorkplacePlacement {
    InCounty,
    OutsideCounty,
    /// The admitted opening names no site for the workplace.
    Unknown,
}

/// The key of one workforce group; `function` is absent only for an unknown workplace.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WorkforceGroupKey {
    pub function: Option<EconomicFunction>,
    pub placement: WorkplacePlacement,
}

/// The workforce relations of the county's households with the workplaces of one key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkforceGroup {
    pub key: WorkforceGroupKey,
    /// The workplaces with a nonzero membership of a household of this county.
    pub workplaces: u64,
    /// The county's households with a nonzero membership in one of those workplaces.
    pub households: u64,
    pub employed: u64,
    /// Of the employed, those whom the transfer misses: paid at or below their household group's line (ADR425).
    pub left_out: u64,
    /// Hours on the clock, whole.
    pub hours: u64,
    /// Wages in millionths of the currency unit.
    pub wages_micros: u64,
}

/// One company and its distributions to the county's households.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnerNode {
    /// The local name of the company's graph node.
    pub company: String,
    /// The function and the scope of the company, as the roster of the foundation names it;
    /// `None` where the foundation holds no roster, or its roster does not hold the company.
    pub label: Option<String>,
    /// The county's households with a claim on the company.
    pub households: u64,
    /// Distributions in millionths of the currency unit.
    pub distributions_micros: u64,
}

/// Every company outside the named owners, as one node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OtherOwners {
    pub companies: u64,
    /// The county's households with a claim on any of those companies, each counted once.
    pub households: u64,
    /// Distributions in millionths of the currency unit.
    pub distributions_micros: u64,
}

/// The far end of a link from a class node.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ClassLinkTarget {
    Workforce(WorkforceGroupKey),
    /// A named owner, by the local name of the company's graph node.
    Owner(String),
    OtherOwners,
}

/// The households a class node shares with a workforce group or an owner node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClassLink {
    pub class: ClassRelation,
    pub target: ClassLinkTarget,
    /// Never zero: a pair that shares no household has no link.
    pub households: u64,
}

/// One household group of the county: what it shows in every class it stands in.
///
/// Its persons, hours and wages are split over its classes, so they add up. Its rent share is
/// one figure of the whole group, which the orientation writes on each of its memberships.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HouseholdGroup {
    /// The local name of the group's graph node.
    pub name: String,
    /// The opening budget the group was formed from; `None` where the foundation names none.
    pub budget: Option<HouseholdBudgetKey>,
    /// The classes its persons stand in with their count, in declaration order.
    pub classes: Vec<(ClassRelation, u64)>,
    /// Where its persons survive this period, over all its classes.
    pub orientation: ClassOrientation,
    /// Hours on the clock, whole.
    pub hours: u64,
    /// What it was paid for its labour, in millionths of the currency unit.
    pub wages_micros: u64,
    /// Hours commanded by the group's wages at the world average pay, in millionths of an hour.
    pub hours_commanded_micros: u64,
    /// What the order pays it beyond its own labour, its share of profit with it, in millionths
    /// of the currency unit. `None` for a period kept before the orientation was read.
    pub rent_share_micros: Option<u64>,
    /// What the public budgets transferred to it, in millionths of the currency unit.
    pub transfers_micros: u64,
}

/// Two household groups of the county with workers at one workplace or more in common.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HouseholdTie {
    /// The group whose name sorts first.
    pub first: String,
    pub second: String,
    /// The workplaces where both have a worker.
    pub workplaces: u64,
    /// The workers each has at those workplaces.
    pub workers: (u64, u64),
}

/// One county's class hypergraph for one committed period.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CountyClassGraph {
    pub county: CountyGeoid,
    /// The county's households in its `CLASS` hyperedges, whatever their amounts.
    pub households: u64,
    /// The six relations in declaration order.
    pub classes: [ClassNode; 6],
    /// In key order.
    pub workforces: Vec<WorkforceGroup>,
    /// At most `NAMED_OWNERS` companies, the largest distributions first, then by name.
    pub owners: Vec<OwnerNode>,
    pub other_owners: Option<OtherOwners>,
    /// In class order, then in target order.
    pub links: Vec<ClassLink>,
    /// The household groups with a person in any class, in name order. One group's figures are
    /// no public statistic, so [`PublicClassGraph`] holds none.
    pub groups: Vec<HouseholdGroup>,
    /// In name order. The public reading holds none.
    pub ties: Vec<HouseholdTie>,
}

/// The least count of units over which a sum is a public statistic.
///
/// Designed, from the call of 2026-12-17 that county aggregates are public statistics: a sum
/// over one household is that household's own figure, and a sum over one workplace or one
/// company is that company's own figure. Fewer than two units is no aggregate, so the public
/// reading withholds it.
pub const PUBLIC_UNITS: u64 = 2;

/// Every company with a claimant in the county, as one node that names none of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnersAggregate {
    pub companies: u64,
    /// The county's households with a claim on any company, each counted once.
    pub households: u64,
    /// Distributions in millionths of the currency unit.
    pub distributions_micros: u64,
}

/// The far end of a link from a class node in the public reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PublicLinkTarget {
    Workforce(WorkforceGroupKey),
    /// The one node of every owner.
    Owners,
}

/// The households a class node shares with a workforce group or the owners, in the public
/// reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PublicClassLink {
    pub class: ClassRelation,
    pub target: PublicLinkTarget,
    /// Never zero: a pair that shares no household has no link.
    pub households: u64,
}

/// One county's class hypergraph for one committed period, as county statistics show it.
///
/// It holds sums alone: the class totals, the workforce groups by function, and every owner
/// as one node. No company is named, and a sum over fewer than [`PUBLIC_UNITS`] households,
/// workplaces or companies is withheld and counted, never shown as zero.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicClassGraph {
    pub county: CountyGeoid,
    /// The county's households in its `CLASS` hyperedges, whatever their amounts.
    pub households: u64,
    /// The relations whose totals show, in declaration order: those no household stands in
    /// and those two households or more stand in. Their orientation is withheld (empty): where
    /// persons survive is no public statistic.
    pub classes: Vec<ClassNode>,
    /// The relations one household alone stands in, in declaration order.
    pub withheld_classes: Vec<ClassRelation>,
    /// The groups of two workplaces or more and two households or more, in key order.
    pub workforces: Vec<WorkforceGroup>,
    /// The groups withheld as the figures of one workplace or one household.
    pub withheld_groups: u64,
    /// Every company with a claimant in the county; `None` when there is none or when the
    /// sum is withheld.
    pub owners: Option<OwnersAggregate>,
    /// The companies withheld because their sum is one company's or one household's figure.
    pub withheld_owners: u64,
    /// In class order, then in target order, between nodes the reading shows.
    pub links: Vec<PublicClassLink>,
}

/// One stored membership: the member's local name, its `f64` fields as stored bits, and its
/// money fields in micro-units as its exact lane stores them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredMember {
    pub name: String,
    pub values: BTreeMap<String, u64>,
    pub money: BTreeMap<String, i128>,
}

/// One stored hyperedge: its `f64` fields as stored bits and its members in position order.
///
/// The stable graph state stores a hyperedge's members in the byte order of their local
/// names, so a position says nothing about a member's part in the relation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredHyperedge {
    pub local_name: String,
    pub values: BTreeMap<String, u64>,
    pub members: Vec<StoredMember>,
}

/// The stored rows one county's reading needs.
///
/// The anchor of a `WORKFORCE` or `OWNERS` hyperedge is its one member without a membership
/// amount: the opening seeds the workplace or the company bare and every household with its
/// amounts. The hyperedge can omit the members that are not households of the county.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredClassGraph {
    pub classes: Vec<StoredHyperedge>,
    pub workforces: Vec<StoredHyperedge>,
    pub owners: Vec<StoredHyperedge>,
    /// The stored bits of `class-body/imperial-rent`, by the local name of each class body of
    /// the county; empty for a period kept before the class bodies were seeded.
    pub rents: BTreeMap<String, u64>,
    /// The stored bits of `class-body/hours-given` in the same way.
    pub given: BTreeMap<String, u64>,
    /// Each class body of the county that the orientation weighed on, by its local name, with
    /// those fields alone; empty for a period kept before it did.
    pub bodies: BTreeMap<String, StoredBody>,
}

/// The orientation's figures on one class body: its `f64` fields as stored bits and its money
/// in micro-units as its exact lane stores it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredBody {
    pub values: BTreeMap<String, u64>,
    pub money: BTreeMap<String, i128>,
}

type Reading<T> = Result<T, ObserverEconomyError>;

const REFUSED: ObserverEconomyError = ObserverEconomyError::InvalidProjection;

const RELATION: &str = "class/relation";
const COUNTY_FIPS: &str = "class/county-fips";
const BANDED: &str = "class/banded";
const PERSONS: &str = "class/persons";
/// A membership's persons by how they lean, in the order of [`ClassOrientation`].
const LEANINGS: [&str; 4] = babylon_tick::class_orientation::LEANINGS;
const RENT_SHARE: &str = "class/rent-share";
const CLASS_HOURS: &str = "class/hours";
const INCOME: &str = "class/income";
const COMMANDED: &str = "class/hours-commanded";
const EMPLOYED: &str = "workforce/employed";
const LEFT_OUT: &str = "workforce/left-out";
const WORKFORCE_HOURS: &str = "workforce/hours";
const WAGES: &str = "workforce/wages";
const DISTRIBUTIONS: &str = "owners/distributions";
const IMPERIAL_RENT: &str = "class-body/imperial-rent";
const GIVEN: &str = "class-body/hours-given";
const BODY_MOVEMENT: &str = "class-body/movement";
/// The orientation's figures of a body: each field of [`SurvivalWeighing`] with its field of
/// the period before, money first.
const WEIGHED_MONEY: [(&str, &str); 5] = [
    ("class-body/rent-share", "class-body/rent-share-before"),
    ("class-body/social-wage", "class-body/social-wage-before"),
    ("class-body/won-raise", "class-body/won-raise-before"),
    ("class-body/comforts", "class-body/comforts-before"),
    ("class-body/strike-pay", "class-body/strike-pay-before"),
];
const WEIGHED_HOURS: [(&str, &str); 2] = [
    (
        "class-body/movement-hours",
        "class-body/movement-hours-before",
    ),
    (
        "class-body/repression-hours",
        "class-body/repression-hours-before",
    ),
];
const WON_IN_RENT: &str = "class-body/won-raise-in-rent";
const FELL_OUT: &str = "class-body/fell-out";
const RENT_LOST: &str = "class-body/imperial-rent-lost";

/// The bits below the exponent of a binary64.
const FRACTION_BITS: u64 = 52;
/// The stored exponent at which the 53-bit significand is the value itself.
const UNIT_EXPONENT: u64 = 1075;

/// The nonnegative integer a binary64 of these bits holds, or a refusal: never a rounded amount.
///
/// The integer is rebuilt from the significand and the exponent, so no float is cast. A sign
/// bit, a fraction, a subnormal, an infinity, a `NaN` and a value of 2^64 or more are refused.
fn exact_integer(bits: u64) -> Reading<u64> {
    let exponent = (bits >> FRACTION_BITS) & 0x7ff;
    let fraction = bits & ((1 << FRACTION_BITS) - 1);
    if bits >> 63 != 0 || exponent == 0x7ff {
        return Err(REFUSED);
    }
    if exponent == 0 {
        return if fraction == 0 { Ok(0) } else { Err(REFUSED) };
    }
    let significand = fraction | (1 << FRACTION_BITS);
    if exponent >= UNIT_EXPONENT {
        let shift = exponent - UNIT_EXPONENT;
        // The significand fills 53 bits, so 11 more are all a `u64` has.
        if shift > 11 {
            return Err(REFUSED);
        }
        return Ok(significand << shift);
    }
    let shift = UNIT_EXPONENT - exponent;
    if shift > FRACTION_BITS || significand & ((1 << shift) - 1) != 0 {
        return Err(REFUSED);
    }
    Ok(significand >> shift)
}

fn amount(values: &BTreeMap<String, u64>, field: &str) -> Reading<u64> {
    exact_integer(*values.get(field).ok_or(REFUSED)?)
}

/// A membership's money from its exact lane, or a refusal: absent, negative or past `u64`.
fn money(member: &StoredMember, field: &str) -> Reading<u64> {
    u64::try_from(*member.money.get(field).ok_or(REFUSED)?).map_err(|_| REFUSED)
}

/// Whole hours in millionths of an hour.
fn micros(hours: u64) -> Reading<u64> {
    hours.checked_mul(1_000_000).ok_or(REFUSED)
}

fn add(total: &mut u64, value: u64) -> Reading<()> {
    *total = total.checked_add(value).ok_or(REFUSED)?;
    Ok(())
}

fn count(length: usize) -> Reading<u64> {
    u64::try_from(length).map_err(|_| REFUSED)
}

/// The six class nodes, the county's households, and the households that stand in each class.
struct ClassReading<'a> {
    nodes: [ClassNode; 6],
    homes: BTreeSet<&'a str>,
    standing: [BTreeSet<&'a str>; 6],
}

fn read_class<'a>(
    relation: ClassRelation,
    fips: u64,
    edge: &'a StoredHyperedge,
    homes: &mut BTreeSet<&'a str>,
) -> Reading<(ClassNode, BTreeSet<&'a str>)> {
    if amount(&edge.values, RELATION)? != relation.ordinal()
        || amount(&edge.values, COUNTY_FIPS)? != fips
    {
        return Err(REFUSED);
    }
    let banded = if relation == ClassRelation::Lumpen {
        match amount(&edge.values, BANDED)? {
            0 => Some(false),
            1 => Some(true),
            _ => return Err(REFUSED),
        }
    } else {
        None
    };
    let mut node = ClassNode {
        banded,
        ..empty_class(relation)
    };
    let mut standing = BTreeSet::new();
    let mut members = BTreeSet::new();
    for member in &edge.members {
        let home = member.name.as_str();
        if !members.insert(home) {
            return Err(REFUSED);
        }
        homes.insert(home);
        let mut any = false;
        for (field, total) in [
            (PERSONS, &mut node.persons),
            (CLASS_HOURS, &mut node.hours),
            (INCOME, &mut node.income_micros),
            (COMMANDED, &mut node.hours_commanded_micros),
        ] {
            let value = match field {
                INCOME => money(member, field)?,
                COMMANDED => micros(amount(&member.values, field)?)?,
                _ => amount(&member.values, field)?,
            };
            add(total, value)?;
            any |= value != 0;
        }
        if any {
            standing.insert(home);
        }
        node.orientation.add(member)?;
    }
    node.households = count(standing.len())?;
    Ok((node, standing))
}

const fn empty_class(relation: ClassRelation) -> ClassNode {
    ClassNode {
        relation,
        households: 0,
        persons: 0,
        hours: 0,
        income_micros: 0,
        hours_commanded_micros: 0,
        hours_given_micros: None,
        imperial_rent_micros: None,
        survival: None,
        banded: None,
        orientation: ClassOrientation {
            unread: 0,
            liberal: 0,
            revolutionary: 0,
            fascist: 0,
            stranded: 0,
        },
    }
}

/// The local name of the body of one class of the county.
fn body_name(county: CountyGeoid, relation: ClassRelation) -> String {
    format!("class-body-{}-{}", county.as_str(), relation.tag())
}

/// One whole number of hours of each class from its body, in millionths, or none at all for a period without bodies.
///
/// A county whose bodies stand at all holds one for each class: a missing body, or an amount that
/// is not a nonnegative integer, refuses the reading.
fn body_hours(
    county: CountyGeoid,
    stored: &BTreeMap<String, u64>,
) -> Reading<Option<BTreeMap<&'static str, u64>>> {
    if stored.is_empty() {
        return Ok(None);
    }
    if stored.len() != ClassRelation::ALL.len() {
        return Err(REFUSED);
    }
    ClassRelation::ALL
        .into_iter()
        .map(|relation| {
            let bits = stored.get(&body_name(county, relation)).ok_or(REFUSED)?;
            Ok((relation.tag(), micros(exact_integer(*bits)?)?))
        })
        .collect::<Reading<_>>()
        .map(Some)
}

/// A body's money from its exact lane, or a refusal: absent, negative or past `u64`.
fn body_money(body: &StoredBody, field: &str) -> Reading<u64> {
    u64::try_from(*body.money.get(field).ok_or(REFUSED)?).map_err(|_| REFUSED)
}

/// One period's figures of a body, from the fields `pick` takes of each pair.
fn weighing(
    body: &StoredBody,
    pick: fn((&'static str, &'static str)) -> &'static str,
) -> Reading<SurvivalWeighing> {
    let [rent, social, won, comforts, strike] = WEIGHED_MONEY.map(pick);
    let [organization, repression] = WEIGHED_HOURS.map(pick);
    Ok(SurvivalWeighing {
        rent_share_micros: body_money(body, rent)?,
        social_wage_micros: body_money(body, social)?,
        won_raise_micros: body_money(body, won)?,
        comforts_micros: body_money(body, comforts)?,
        strike_pay_micros: body_money(body, strike)?,
        organization_hours: amount(&body.values, organization)?,
        repression_hours: amount(&body.values, repression)?,
    })
}

/// A class's survival figures from its body. The period before stands where the body holds its
/// first field, and then must hold every one.
fn read_survival(body: &StoredBody) -> Reading<ClassSurvival> {
    let movement = match amount(&body.values, BODY_MOVEMENT)? {
        0 => MovementStanding::NoOrganization,
        1 => MovementStanding::Unproven,
        2 => MovementStanding::Proven,
        _ => return Err(REFUSED),
    };
    let before = if body.money.contains_key(WEIGHED_MONEY[0].1) {
        Some(weighing(body, |(_, before)| before)?)
    } else {
        None
    };
    let breakup = if body.values.contains_key(FELL_OUT) {
        Some(ClassBreakup {
            fell_out: amount(&body.values, FELL_OUT)?,
            imperial_rent_lost_micros: amount(&body.values, RENT_LOST)?,
        })
    } else {
        None
    };
    Ok(ClassSurvival {
        now: weighing(body, |(now, _)| now)?,
        before,
        won_raise_in_rent_micros: body_money(body, WON_IN_RENT)?,
        movement,
        breakup,
    })
}

/// What each class's households weighed, from its body, or none at all for a period the
/// orientation did not weigh on the bodies.
///
/// A county whose bodies carry the figures at all carries them on each class: a missing body,
/// field or code, or an amount that is not a nonnegative integer, refuses the reading.
fn read_survivals(
    county: CountyGeoid,
    bodies: &BTreeMap<String, StoredBody>,
    nodes: &mut [ClassNode; 6],
) -> Reading<()> {
    if bodies.is_empty() {
        return Ok(());
    }
    if bodies.len() != ClassRelation::ALL.len() {
        return Err(REFUSED);
    }
    for node in nodes {
        let body = bodies
            .get(&body_name(county, node.relation))
            .ok_or(REFUSED)?;
        node.survival = Some(read_survival(body)?);
    }
    Ok(())
}

fn read_classes(county: CountyGeoid, edges: &[StoredHyperedge]) -> Reading<ClassReading<'_>> {
    let mut reading = ClassReading {
        nodes: ClassRelation::ALL.map(empty_class),
        homes: BTreeSet::new(),
        standing: ClassRelation::ALL.map(|_| BTreeSet::new()),
    };
    if edges.is_empty() {
        return Ok(reading);
    }
    // Six hyperedges that hold the six distinct names hold each exactly once.
    if edges.len() != ClassRelation::ALL.len() {
        return Err(REFUSED);
    }
    let fips: u64 = county.as_str().parse().map_err(|_| REFUSED)?;
    for (index, relation) in ClassRelation::ALL.into_iter().enumerate() {
        let name = format!("class-{}-{}", county.as_str(), relation.tag());
        let edge = edges
            .iter()
            .find(|edge| edge.local_name == name)
            .ok_or(REFUSED)?;
        let (node, standing) = read_class(relation, fips, edge, &mut reading.homes)?;
        reading.nodes[index] = node;
        reading.standing[index] = standing;
    }
    Ok(reading)
}

/// The anchor of a relation hyperedge and its memberships of the county's households.
///
/// The anchor is the one member that is no household of the county and carries no membership
/// amount, at whatever position its name sorts. None or a second one refuses the reading.
fn county_members<'a>(
    edge: &'a StoredHyperedge,
    homes: &BTreeSet<&str>,
) -> Reading<(&'a str, Vec<&'a StoredMember>)> {
    let mut anchor = None;
    let mut members = Vec::new();
    for member in &edge.members {
        if homes.contains(member.name.as_str()) {
            members.push(member);
        } else if member.values.is_empty()
            && member.money.is_empty()
            && anchor.replace(member.name.as_str()).is_some()
        {
            return Err(REFUSED);
        }
    }
    Ok((anchor.ok_or(REFUSED)?, members))
}

#[derive(Default)]
struct GroupSum<'a> {
    workplaces: u64,
    homes: BTreeSet<&'a str>,
    employed: u64,
    left_out: u64,
    hours: u64,
    wages: u64,
}

fn read_workforces<'a>(
    edges: &'a [StoredHyperedge],
    homes: &BTreeSet<&str>,
    workplaces: &BTreeMap<&str, (EconomicFunction, WorkplacePlacement)>,
) -> Reading<BTreeMap<WorkforceGroupKey, GroupSum<'a>>> {
    let mut groups: BTreeMap<WorkforceGroupKey, GroupSum<'a>> = BTreeMap::new();
    for edge in edges {
        let (anchor, members) = county_members(edge, homes)?;
        let key = workplaces.get(anchor).map_or(
            WorkforceGroupKey {
                function: None,
                placement: WorkplacePlacement::Unknown,
            },
            |(function, placement)| WorkforceGroupKey {
                function: Some(*function),
                placement: *placement,
            },
        );
        let mut staffed = false;
        for member in members {
            let employed = amount(&member.values, EMPLOYED)?;
            let left_out = amount(&member.values, LEFT_OUT)?;
            if left_out > employed {
                return Err(REFUSED);
            }
            let hours = amount(&member.values, WORKFORCE_HOURS)?;
            let wages = money(member, WAGES)?;
            if employed == 0 && hours == 0 && wages == 0 {
                continue;
            }
            let sum = groups.entry(key).or_default();
            add(&mut sum.employed, employed)?;
            add(&mut sum.left_out, left_out)?;
            add(&mut sum.hours, hours)?;
            add(&mut sum.wages, wages)?;
            sum.homes.insert(member.name.as_str());
            if !staffed {
                add(&mut sum.workplaces, 1)?;
                staffed = true;
            }
        }
    }
    Ok(groups)
}

struct OwnerSum<'a> {
    company: &'a str,
    homes: BTreeSet<&'a str>,
    distributions: u64,
}

/// Every company with a claimant in the county, the largest distributions first, then by name.
fn read_owners<'a>(
    edges: &'a [StoredHyperedge],
    homes: &BTreeSet<&str>,
) -> Reading<Vec<OwnerSum<'a>>> {
    let mut owners = Vec::new();
    for edge in edges {
        let (company, members) = county_members(edge, homes)?;
        if members.is_empty() {
            continue;
        }
        let mut sum = OwnerSum {
            company,
            homes: BTreeSet::new(),
            distributions: 0,
        };
        for member in members {
            add(&mut sum.distributions, money(member, DISTRIBUTIONS)?)?;
            sum.homes.insert(member.name.as_str());
        }
        owners.push(sum);
    }
    owners.sort_by(|a, b| {
        b.distributions
            .cmp(&a.distributions)
            .then(a.company.cmp(b.company))
    });
    Ok(owners)
}

/// The sums of one county's stored rows, with the households each sum stands on.
struct Sums<'a> {
    classes: ClassReading<'a>,
    groups: BTreeMap<WorkforceGroupKey, GroupSum<'a>>,
    /// Every company with a claimant in the county, the largest distributions first.
    owners: Vec<OwnerSum<'a>>,
}

fn sums<'a>(
    county: CountyGeoid,
    stored: &'a StoredClassGraph,
    workplaces: &BTreeMap<&str, (EconomicFunction, WorkplacePlacement)>,
) -> Reading<Sums<'a>> {
    let mut classes = read_classes(county, &stored.classes)?;
    let rents = body_hours(county, &stored.rents)?;
    let given = body_hours(county, &stored.given)?;
    for node in &mut classes.nodes {
        let of = |hours: &Option<BTreeMap<&str, u64>>| {
            hours
                .as_ref()
                .and_then(|hours| hours.get(node.relation.tag()).copied())
        };
        node.imperial_rent_micros = of(&rents);
        node.hours_given_micros = of(&given);
    }
    read_survivals(county, &stored.bodies, &mut classes.nodes)?;
    let groups = read_workforces(&stored.workforces, &classes.homes, workplaces)?;
    let owners = read_owners(&stored.owners, &classes.homes)?;
    Ok(Sums {
        classes,
        groups,
        owners,
    })
}

/// The household groups with a person in any class, in name order.
///
/// `edges` passed [`read_classes`], so each class stands once. The wages of a group are its
/// income where it sells its labour, and its transfers its income out of the public budgets.
fn read_groups(county: CountyGeoid, edges: &[StoredHyperedge]) -> Reading<Vec<HouseholdGroup>> {
    let mut groups: BTreeMap<&str, HouseholdGroup> = BTreeMap::new();
    for relation in ClassRelation::ALL {
        let name = format!("class-{}-{}", county.as_str(), relation.tag());
        for member in edges
            .iter()
            .filter(|edge| edge.local_name == name)
            .flat_map(|edge| &edge.members)
        {
            let first = !groups.contains_key(member.name.as_str());
            let rent = member
                .money
                .contains_key(RENT_SHARE)
                .then(|| money(member, RENT_SHARE))
                .transpose()?;
            let group = groups
                .entry(&member.name)
                .or_insert_with(|| HouseholdGroup {
                    name: member.name.clone(),
                    budget: None,
                    classes: Vec::new(),
                    orientation: ClassOrientation::default(),
                    hours: 0,
                    wages_micros: 0,
                    hours_commanded_micros: 0,
                    rent_share_micros: rent,
                    transfers_micros: 0,
                });
            if !first && group.rent_share_micros != rent {
                return Err(REFUSED);
            }
            let persons = amount(&member.values, PERSONS)?;
            if persons != 0 {
                group.classes.push((relation, persons));
            }
            group.orientation.add(member)?;
            add(&mut group.hours, amount(&member.values, CLASS_HOURS)?)?;
            add(
                &mut group.hours_commanded_micros,
                micros(amount(&member.values, COMMANDED)?)?,
            )?;
            let income = money(member, INCOME)?;
            match relation {
                ClassRelation::Proletariat | ClassRelation::LabourAristocracy => {
                    add(&mut group.wages_micros, income)?;
                }
                ClassRelation::PublicRevenue => add(&mut group.transfers_micros, income)?,
                ClassRelation::LabourReserve | ClassRelation::Lumpen | ClassRelation::Ownership => {
                }
            }
        }
    }
    Ok(groups
        .into_values()
        .filter(|group| !group.classes.is_empty())
        .collect())
}

/// Every pair of the county's household groups that both have a worker at one workplace or more,
/// in name order.
fn read_ties(edges: &[StoredHyperedge], homes: &BTreeSet<&str>) -> Reading<Vec<HouseholdTie>> {
    let mut ties: BTreeMap<(&str, &str), HouseholdTie> = BTreeMap::new();
    for edge in edges {
        let (_, members) = county_members(edge, homes)?;
        let mut workers: BTreeMap<&str, u64> = BTreeMap::new();
        for member in members {
            let employed = amount(&member.values, EMPLOYED)?;
            if employed != 0 {
                workers.insert(&member.name, employed);
            }
        }
        for (first, first_workers) in &workers {
            for (second, second_workers) in workers.range(*first..).skip(1) {
                let tie = ties.entry((first, second)).or_insert_with(|| HouseholdTie {
                    first: (*first).to_owned(),
                    second: (*second).to_owned(),
                    workplaces: 0,
                    workers: (0, 0),
                });
                add(&mut tie.workplaces, 1)?;
                add(&mut tie.workers.0, *first_workers)?;
                add(&mut tie.workers.1, *second_workers)?;
            }
        }
    }
    Ok(ties.into_values().collect())
}

/// The households each class shares with each target, in class order and then in the order
/// of `targets`; a pair that shares none is left out.
fn link_counts<T: Clone + Ord>(
    standing: &[BTreeSet<&str>; 6],
    mut targets: Vec<(T, &BTreeSet<&str>)>,
) -> Reading<Vec<(ClassRelation, T, u64)>> {
    targets.sort_by(|a, b| a.0.cmp(&b.0));
    let mut links = Vec::new();
    for (class, standing) in ClassRelation::ALL.into_iter().zip(standing) {
        for (target, homes) in &targets {
            let households = count(standing.intersection(homes).count())?;
            if households != 0 {
                links.push((class, target.clone(), households));
            }
        }
    }
    Ok(links)
}

fn workforce_group(key: WorkforceGroupKey, sum: &GroupSum<'_>) -> Reading<WorkforceGroup> {
    Ok(WorkforceGroup {
        key,
        workplaces: sum.workplaces,
        households: count(sum.homes.len())?,
        employed: sum.employed,
        left_out: sum.left_out,
        hours: sum.hours,
        wages_micros: sum.wages,
    })
}

/// The companies of `owners` as one sum: their count, the households with a claim on any of
/// them, and their distributions.
fn owner_total<'a>(owners: &[OwnerSum<'a>]) -> Reading<(u64, BTreeSet<&'a str>, u64)> {
    let mut homes = BTreeSet::new();
    let mut distributions = 0;
    for owner in owners {
        add(&mut distributions, owner.distributions)?;
        homes.extend(owner.homes.iter().copied());
    }
    Ok((count(owners.len())?, homes, distributions))
}

/// Aggregate one county's stored class hypergraph.
///
/// `workplaces` gives the function and placement of each workplace the opening admits, by the
/// local name of its graph node. With no `CLASS` hyperedge the county has no household, and
/// every node is empty.
///
/// A household stands in a class, or in a workforce, when any of its amounts there is not zero:
/// the opening seeds every household of a place into all six classes. A claim on a company
/// stands whatever it paid this period.
///
/// # Errors
/// `InvalidProjection` when a hyperedge has another shape than the seeded one, an amount is not
/// a nonnegative integer, or a sum leaves its range.
pub fn aggregate(
    county: CountyGeoid,
    stored: &StoredClassGraph,
    workplaces: &BTreeMap<&str, (EconomicFunction, WorkplacePlacement)>,
) -> Result<CountyClassGraph, ObserverEconomyError> {
    let Sums {
        classes,
        groups,
        owners: mut named,
    } = sums(county, stored, workplaces)?;
    let others = named.split_off(named.len().min(NAMED_OWNERS));
    let (other_companies, other_homes, other_distributions) = owner_total(&others)?;
    let mut targets: Vec<(ClassLinkTarget, &BTreeSet<&str>)> = groups
        .iter()
        .map(|(key, sum)| (ClassLinkTarget::Workforce(*key), &sum.homes))
        .collect();
    targets.extend(named.iter().map(|owner| {
        (
            ClassLinkTarget::Owner(owner.company.to_owned()),
            &owner.homes,
        )
    }));
    if !others.is_empty() {
        targets.push((ClassLinkTarget::OtherOwners, &other_homes));
    }
    let links = link_counts(&classes.standing, targets)?
        .into_iter()
        .map(|(class, target, households)| ClassLink {
            class,
            target,
            households,
        })
        .collect();
    let household_groups = read_groups(county, &stored.classes)?;
    let ties = read_ties(&stored.workforces, &classes.homes)?;
    Ok(CountyClassGraph {
        county,
        households: count(classes.homes.len())?,
        classes: classes.nodes,
        workforces: groups
            .iter()
            .map(|(key, sum)| workforce_group(*key, sum))
            .collect::<Reading<_>>()?,
        owners: named
            .iter()
            .map(|owner| {
                Ok(OwnerNode {
                    company: owner.company.to_owned(),
                    label: None,
                    households: count(owner.homes.len())?,
                    distributions_micros: owner.distributions,
                })
            })
            .collect::<Reading<_>>()?,
        other_owners: if others.is_empty() {
            None
        } else {
            Some(OtherOwners {
                companies: other_companies,
                households: count(other_homes.len())?,
                distributions_micros: other_distributions,
            })
        },
        links,
        groups: household_groups,
        ties,
    })
}

/// Aggregate one county's stored class hypergraph as county statistics show it.
///
/// The sums are those of [`aggregate`]. A class keeps its totals when no household or two
/// households or more stand in it. A workforce group shows when it holds two workplaces or
/// more and two households or more. Every company with a claimant in the county stands in
/// one node when there are two companies or more and two claimant households or more. Every
/// other sum is the figure of one household, one workplace or one company: it is withheld and
/// counted, and its links go with it.
///
/// # Errors
/// The refusals of [`aggregate`].
pub fn aggregate_public(
    county: CountyGeoid,
    stored: &StoredClassGraph,
    workplaces: &BTreeMap<&str, (EconomicFunction, WorkplacePlacement)>,
) -> Result<PublicClassGraph, ObserverEconomyError> {
    let Sums {
        classes,
        groups,
        owners,
    } = sums(county, stored, workplaces)?;
    let withheld = |households: u64| households != 0 && households < PUBLIC_UNITS;
    // Where a class's persons survive is the engine's reading of each household, not a figure
    // that public statistics count, so no class carries its orientation here, nor what its
    // households weighed to land there.
    let (shown_classes, withheld_classes): (Vec<ClassNode>, Vec<ClassNode>) = classes
        .nodes
        .iter()
        .map(|node| ClassNode {
            orientation: ClassOrientation::default(),
            survival: None,
            ..*node
        })
        .partition(|node| !withheld(node.households));
    // A withheld class stands on no household here, so no link joins it.
    let mut standing = classes.standing.clone();
    for (node, homes) in classes.nodes.iter().zip(&mut standing) {
        if withheld(node.households) {
            homes.clear();
        }
    }
    let mut targets: Vec<(PublicLinkTarget, &BTreeSet<&str>)> = Vec::new();
    let mut workforces = Vec::new();
    let mut withheld_groups = 0;
    for (key, sum) in &groups {
        let group = workforce_group(*key, sum)?;
        if group.workplaces < PUBLIC_UNITS || group.households < PUBLIC_UNITS {
            add(&mut withheld_groups, 1)?;
        } else {
            targets.push((PublicLinkTarget::Workforce(*key), &sum.homes));
            workforces.push(group);
        }
    }
    let (companies, owner_homes, distributions) = owner_total(&owners)?;
    let claimants = count(owner_homes.len())?;
    let shown_owners = companies >= PUBLIC_UNITS && claimants >= PUBLIC_UNITS;
    if shown_owners {
        targets.push((PublicLinkTarget::Owners, &owner_homes));
    }
    let links = link_counts(&standing, targets)?
        .into_iter()
        .map(|(class, target, households)| PublicClassLink {
            class,
            target,
            households,
        })
        .collect();
    Ok(PublicClassGraph {
        county,
        households: count(classes.homes.len())?,
        classes: shown_classes,
        withheld_classes: withheld_classes.iter().map(|node| node.relation).collect(),
        workforces,
        withheld_groups,
        owners: shown_owners.then_some(OwnersAggregate {
            companies,
            households: claimants,
            distributions_micros: distributions,
        }),
        withheld_owners: if shown_owners || companies == 0 {
            0
        } else {
            companies
        },
        links,
    })
}

const CLASS: &str = "CLASS";
const WORKFORCE: &str = "WORKFORCE";
const OWNERS: &str = "OWNERS";

/// Whether a local name starts with `kind` and a hyphen: the seeded name of each relation kind.
fn named(local_name: &str, kind: &str) -> bool {
    local_name
        .strip_prefix(kind)
        .is_some_and(|rest| rest.starts_with('-'))
}

/// One hyperedge of the kept graph: its type and its members in position order.
struct KeptHyperedge<'g> {
    kind: &'g str,
    members: &'g [String],
}

/// One period's whole stable graph, indexed for the class reading.
struct KeptGraph<'g> {
    graph: &'g StableGraphState,
    hyperedges: BTreeMap<&'g str, KeptHyperedge<'g>>,
}

impl<'g> KeptGraph<'g> {
    fn new(graph: &'g StableGraphState) -> Self {
        let hyperedges = graph
            .rows()
            .hyperedges()
            .iter()
            .map(|(local_name, kind, members)| {
                (
                    local_name.as_str(),
                    KeptHyperedge {
                        kind: kind.as_str(),
                        members,
                    },
                )
            })
            .collect();
        Self { graph, hyperedges }
    }

    /// Whether this period holds any `CLASS` hyperedge at all.
    fn has_classes(&self) -> bool {
        self.hyperedges
            .iter()
            .any(|(name, edge)| named(name, "class") && edge.kind == CLASS)
    }

    /// The names among `names` that are hyperedges, refused unless each is of `kind`.
    fn typed(&self, names: &[String], kind: &str) -> Reading<Vec<String>> {
        let mut found = Vec::new();
        for name in names.iter().collect::<BTreeSet<_>>() {
            if let Some(edge) = self.hyperedges.get(name.as_str()) {
                if edge.kind != kind {
                    return Err(REFUSED);
                }
                found.push(name.clone());
            }
        }
        Ok(found)
    }

    /// The hyperedges of `kind` whose seeded name starts with `prefix` and that hold any of
    /// `homes`, in name order.
    fn holding(&self, prefix: &str, kind: &str, homes: &BTreeSet<&str>) -> Vec<String> {
        self.hyperedges
            .iter()
            .filter(|(name, edge)| {
                named(name, prefix)
                    && edge.kind == kind
                    && edge
                        .members
                        .iter()
                        .any(|member| homes.contains(member.as_str()))
            })
            .map(|(name, _)| (*name).to_owned())
            .collect()
    }

    /// The named hyperedges with their members in position order; a hyperedge with no member
    /// is left out.
    ///
    /// With `homes`, a hyperedge keeps those members and the members without any membership
    /// amount, and no hyperedge value. Without, it keeps every member and its values.
    fn hyperedges(
        &self,
        names: &[String],
        homes: Option<&BTreeSet<&str>>,
    ) -> Reading<Vec<StoredHyperedge>> {
        let mut edges: BTreeMap<&str, StoredHyperedge> = BTreeMap::new();
        let mut places: BTreeMap<(&str, &str), usize> = BTreeMap::new();
        for name in names {
            let Some(edge) = self.hyperedges.get(name.as_str()) else {
                continue;
            };
            if edge.members.is_empty() {
                continue;
            }
            let stored = edges
                .entry(name.as_str())
                .or_insert_with(|| StoredHyperedge {
                    local_name: name.clone(),
                    values: BTreeMap::new(),
                    members: Vec::new(),
                });
            for member in edge.members {
                places.insert((name.as_str(), member.as_str()), stored.members.len());
                stored.members.push(StoredMember {
                    name: member.clone(),
                    values: BTreeMap::new(),
                    money: BTreeMap::new(),
                });
            }
        }
        let rows = self.graph.rows();
        for (local_name, member, qname, bits) in rows.membership_f64() {
            if let Some(edge) = edges.get_mut(local_name.as_str()) {
                let place = *places
                    .get(&(local_name.as_str(), member.as_str()))
                    .ok_or(REFUSED)?;
                edge.members[place].values.insert(qname.clone(), *bits);
            }
        }
        for (local_name, member, qname, micros) in rows.membership_currency() {
            if let Some(edge) = edges.get_mut(local_name.as_str()) {
                let place = *places
                    .get(&(local_name.as_str(), member.as_str()))
                    .ok_or(REFUSED)?;
                edge.members[place].money.insert(qname.clone(), *micros);
            }
        }
        if let Some(homes) = homes {
            for edge in edges.values_mut() {
                edge.members.retain(|member| {
                    homes.contains(member.name.as_str())
                        || (member.values.is_empty() && member.money.is_empty())
                });
                for member in &mut edge.members {
                    if !homes.contains(member.name.as_str()) {
                        member.values.clear();
                        member.money.clear();
                    }
                }
            }
        } else {
            for (local_name, qname, bits) in rows.hyperedge_f64() {
                if let Some(edge) = edges.get_mut(local_name.as_str()) {
                    edge.values.insert(qname.clone(), *bits);
                }
            }
        }
        Ok(edges.into_values().collect())
    }

    /// The orientation's fields of each of `bodies` that carries its code: every field but the
    /// imperial rent and the place and relation the opening seeds.
    fn weighed_bodies(&self, bodies: &BTreeSet<String>) -> BTreeMap<String, StoredBody> {
        let rows = self.graph.rows();
        let weighed = |qname: &str| {
            qname == BODY_MOVEMENT
                || qname == WON_IN_RENT
                || qname == FELL_OUT
                || qname == RENT_LOST
                || WEIGHED_MONEY
                    .iter()
                    .chain(&WEIGHED_HOURS)
                    .any(|(now, before)| qname == *now || qname == *before)
        };
        let mut found: BTreeMap<String, StoredBody> = BTreeMap::new();
        for (local_name, qname, bits) in rows.node_f64() {
            if bodies.contains(local_name) && weighed(qname) {
                found
                    .entry(local_name.clone())
                    .or_default()
                    .values
                    .insert(qname.clone(), *bits);
            }
        }
        for (local_name, qname, micros) in rows.node_currency() {
            if bodies.contains(local_name) && weighed(qname) {
                found
                    .entry(local_name.clone())
                    .or_default()
                    .money
                    .insert(qname.clone(), *micros);
            }
        }
        found.retain(|_, body| body.values.contains_key(BODY_MOVEMENT));
        found
    }

    /// The rows of one county: its six classes, then the relations its households stand in.
    fn county(&self, county: CountyGeoid) -> Reading<StoredClassGraph> {
        let names: Vec<String> = ClassRelation::ALL
            .iter()
            .map(|relation| format!("class-{}-{}", county.as_str(), relation.tag()))
            .collect();
        let found = self.typed(&names, CLASS)?;
        if found.is_empty() {
            return if self.has_classes() {
                Ok(StoredClassGraph::default())
            } else {
                Err(ObserverEconomyError::ClassHypergraphNotCaptured)
            };
        }
        let classes = self.hyperedges(&found, None)?;
        let homes: BTreeSet<&str> = classes
            .iter()
            .flat_map(|edge| edge.members.iter().map(|member| member.name.as_str()))
            .collect();
        let bodies: BTreeSet<String> = ClassRelation::ALL
            .into_iter()
            .map(|relation| body_name(county, relation))
            .collect();
        let of = |field: &str| {
            self.graph
                .rows()
                .node_f64()
                .iter()
                .filter(|(local_name, qname, _)| qname == field && bodies.contains(local_name))
                .map(|(local_name, _, bits)| (local_name.clone(), *bits))
                .collect()
        };
        let rents = of(IMPERIAL_RENT);
        let given = of(GIVEN);
        let bodies = self.weighed_bodies(&bodies);
        let workforces = self.holding("workforce", WORKFORCE, &homes);
        let owners = self.holding("owners", OWNERS, &homes);
        let workforces = self.hyperedges(&workforces, Some(&homes))?;
        let owners = self.hyperedges(&owners, Some(&homes))?;
        Ok(StoredClassGraph {
            classes,
            workforces,
            owners,
            rents,
            given,
            bodies,
        })
    }
}

/// One county's stored rows from a period's whole stable graph.
///
/// # Errors
/// `ClassHypergraphNotCaptured` when the graph holds no `CLASS` hyperedge, and
/// `InvalidProjection` when a county's class hyperedge has another type or a membership amount
/// names no member.
pub(crate) fn county_rows(
    graph: &StableGraphState,
    county: CountyGeoid,
) -> Result<StoredClassGraph, ObserverEconomyError> {
    KeptGraph::new(graph).county(county)
}

/// The whole stable graph of a period that keeps its keyframe: the tail and the period before
/// it. The keyframe is authenticated against the stable graph section the period's checkpoint
/// names and against the period's nine component digests.
fn kept_graph(
    transaction: &mut Transaction<'_>,
    campaign: CampaignId,
    period: i64,
    scope: &str,
) -> Reading<StableGraphState> {
    let observer = StoredTickReadSource::FullObserver;
    let keyframe = transaction
        .query_opt(
            &format!(
                "SELECT codec, decoded_length, decoded_sha256, frame FROM {keyframe} \
                 WHERE campaign_id = $1::uuid AND resolve_tick = $2",
                keyframe = observer.relation(StoredTickRelation::GraphKeyframe)
            ),
            &[campaign.as_uuid(), &period],
        )
        .map_err(|_| ObserverEconomyError::Database)?
        .ok_or(ObserverEconomyError::ClassHypergraphPeriodNotKept)?;
    let section = transaction
        .query_one(
            &format!(
                "SELECT decoded_length, decoded_sha256 FROM {section} \
                 WHERE campaign_id = $1::uuid AND resolve_tick = $2 \
                 AND section_tag = 1 AND ordinal = 0 AND source_tag = 1",
                section = observer.relation(StoredTickRelation::CheckpointSection)
            ),
            &[campaign.as_uuid(), &period],
        )
        .map_err(|_| ObserverEconomyError::Database)?;
    let digests = transaction
        .query(
            &format!(
                "SELECT component_tag, row_count, body_bytes, component_sha256 FROM {digest} \
                 WHERE campaign_id = $1::uuid AND resolve_tick = $2 ORDER BY component_tag",
                digest = observer.relation(StoredTickRelation::GraphComponentDigest)
            ),
            &[campaign.as_uuid(), &period],
        )
        .map_err(|_| ObserverEconomyError::Database)?;
    let digests = stored_tick::decode_graph_component_digests(&digests).map_err(|_| REFUSED)?;
    let reference = GraphSectionReference {
        decoded_length: usize::try_from(section.try_get::<_, i64>(0).map_err(|_| REFUSED)?)
            .map_err(|_| REFUSED)?,
        sha256: digest32(&section, 1)?,
    };
    StoredKeyframe {
        codec: keyframe.try_get(0).map_err(|_| REFUSED)?,
        decoded_length: keyframe.try_get(1).map_err(|_| REFUSED)?,
        decoded_sha256: digest32(&keyframe, 2)?,
        frame: keyframe.try_get(3).map_err(|_| REFUSED)?,
    }
    .admit(scope, reference, &digests)
    .map_err(|_| REFUSED)
}

fn digest32(row: &Row, column: usize) -> Reading<[u8; 32]> {
    row.try_get::<_, Vec<u8>>(column)
        .ok()
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or(REFUSED)
}

/// The function and placement of every workplace the opening admits, by graph local name.
fn admitted_workplaces<'a>(
    view: &EconomicProjectionView<'a>,
    county: CountyGeoid,
) -> BTreeMap<&'a str, (EconomicFunction, WorkplacePlacement)> {
    view.opening
        .sites
        .iter()
        .filter_map(|site| match &site.subject {
            StableElementKey::Node {
                scenario,
                local_name,
            } if scenario == view.scenario_id => Some((
                local_name.as_str(),
                (
                    site.function,
                    match site.location {
                        EconomicLocation::County(place) if place.geoid() == county => {
                            WorkplacePlacement::InCounty
                        }
                        _ => WorkplacePlacement::OutsideCounty,
                    },
                ),
            )),
            _ => None,
        })
        .collect()
}

/// The label of each company of `roster`, by the local name of its graph node in `scope`.
fn company_labels(
    scope: &str,
    roster: impl IntoIterator<Item = CompanyKey>,
) -> BTreeMap<String, String> {
    roster
        .into_iter()
        .filter_map(|key| match company_graph::company_key(scope, key.id()) {
            StableElementKey::Node { local_name, .. } => Some((local_name, key.label())),
            _ => None,
        })
        .collect()
}

/// Gives each named owner the label of its company. An owner that `labels` does not hold
/// keeps none, and shows under the local name of its graph node.
fn label_owners(graph: &mut CountyClassGraph, labels: &BTreeMap<String, String>) {
    for owner in &mut graph.owners {
        owner.label = labels.get(&owner.company).cloned();
    }
}

impl ObserverEconomyReader {
    /// Read one county's class hypergraph at an exact committed period of an observed frame.
    ///
    /// `foundation` and `tick_hash` are the lowercase hexadecimal foundation digest and tick
    /// content hash of the frame the caller shows.
    ///
    /// # Errors
    /// Refuses restricted credentials and the founding boundary (`TickAbsent`), a frame that
    /// is no longer the committed one (`SourceChanged`), a campaign without the class
    /// hypergraph (`ClassHypergraphNotCaptured`), a period older than the two the campaign
    /// keeps whole (`ClassHypergraphPeriodNotKept`), and stored amounts that are not exact
    /// integers or a kept graph that fails its digests (`InvalidProjection`).
    pub fn county_class_graph_for_frame(
        &self,
        campaign: CampaignId,
        tick: u64,
        county: CountyGeoid,
        foundation: &str,
        tick_hash: &str,
    ) -> Result<CountyClassGraph, ObserverEconomyError> {
        let frame = (campaign, tick, foundation, tick_hash);
        self.county_reading_for_frame(frame, county, full_reading)
    }

    /// Read one county's class hypergraph at an exact committed period of an observed frame,
    /// as county statistics show it (`aggregate_public`): no company named, and no figure
    /// of one household, one workplace or one company.
    ///
    /// The read takes the same authenticated period as [`Self::county_class_graph_for_frame`]
    /// and returns only the public sums, so a caller of this read never holds a company's
    /// name or its own figures.
    ///
    /// # Errors
    /// The refusals of [`Self::county_class_graph_for_frame`].
    pub fn county_public_class_graph_for_frame(
        &self,
        campaign: CampaignId,
        tick: u64,
        county: CountyGeoid,
        foundation: &str,
        tick_hash: &str,
    ) -> Result<PublicClassGraph, ObserverEconomyError> {
        let frame = (campaign, tick, foundation, tick_hash);
        self.county_reading_for_frame(frame, county, |county, stored, expected| {
            aggregate_public(
                county,
                stored,
                &admitted_workplaces(&expected.view(), county),
            )
        })
    }

    /// Authenticates the period of the frame `(campaign, tick, foundation, tick_hash)` and
    /// projects the county's stored rows of its kept graph with `project`.
    fn county_reading_for_frame<T>(
        &self,
        (campaign, tick, foundation, tick_hash): (CampaignId, u64, &str, &str),
        county: CountyGeoid,
        project: impl FnOnce(
            CountyGeoid,
            &StoredClassGraph,
            &EconomicContentHandle,
        ) -> Result<T, ObserverEconomyError>,
    ) -> Result<T, ObserverEconomyError> {
        self.with_statement_source(campaign, tick, |transaction, expected| {
            let (period, hash) = authenticated_period(
                transaction,
                (campaign, tick, foundation, tick_hash),
                expected,
            )?;
            let scope = expected.foundation_graph().scenario_scope();
            let graph = kept_graph(transaction, campaign, period, scope)?;
            let stored = county_rows(&graph, county)?;
            drop(graph);
            Ok((project(county, &stored, expected)?, Some(hash)))
        })
    }
}

/// The number and the tick identity of a closed period, once the frame `(campaign, tick, foundation, tick_hash)`
/// is still the committed one.
pub(super) fn authenticated_period(
    transaction: &mut Transaction<'_>,
    (campaign, tick, foundation, tick_hash): (CampaignId, u64, &str, &str),
    expected: &EconomicContentHandle,
) -> Result<(i64, [u8; 32]), ObserverEconomyError> {
    let period = i64::try_from(tick).map_err(|_| ObserverEconomyError::TickAbsent)?;
    if period == 0 {
        return Err(ObserverEconomyError::TickAbsent);
    }
    let committed = transaction
        .query_opt(
            "SELECT tick_content_hash FROM public.v_committed_tick_status_v1 \
             WHERE campaign_id = $1 AND resolve_tick = $2",
            &[campaign.as_uuid(), &period],
        )
        .map_err(|_| ObserverEconomyError::Database)?
        .ok_or(ObserverEconomyError::TickAbsent)?;
    let hash: [u8; 32] = committed
        .try_get::<_, Vec<u8>>(0)
        .ok()
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or(REFUSED)?;
    if michigan_economy::digest_hex(&expected.digest()) != foundation
        || michigan_economy::digest_hex(&hash) != tick_hash
    {
        return Err(ObserverEconomyError::SourceChanged);
    }
    Ok((period, hash))
}

/// The full reading of one county: [`aggregate`], with each named owner's company label.
fn full_reading(
    county: CountyGeoid,
    stored: &StoredClassGraph,
    expected: &EconomicContentHandle,
) -> Result<CountyClassGraph, ObserverEconomyError> {
    let scope = expected.foundation_graph().scenario_scope();
    let view = expected.view();
    let mut graph = aggregate(county, stored, &admitted_workplaces(&view, county))?;
    // A foundation without a roster of companies names none: the owners keep the local names
    // of their graph nodes.
    let roster = expected
        .foundation()
        .graph_foundation()
        .content_bundle()
        .economic_catalog()
        .and_then(|catalog| catalog.national_companies())
        .into_iter()
        .flat_map(|roster| roster.companies.iter().map(|company| company.key));
    label_owners(&mut graph, &company_labels(scope, roster));
    let catalog = expected
        .foundation()
        .graph_foundation()
        .content_bundle()
        .economic_catalog();
    let budgets: BTreeMap<&str, HouseholdBudgetKey> = view
        .opening
        .households
        .iter()
        .filter_map(|home| match &home.subject {
            StableElementKey::Node { local_name, .. } => Some((
                local_name.as_str(),
                catalog?.national_household_budget(home.principal_id)?,
            )),
            _ => None,
        })
        .collect();
    for group in &mut graph.groups {
        group.budget = budgets.get(group.name.as_str()).copied();
    }
    Ok(graph)
}

#[path = "rent_history.rs"]
pub(super) mod rent_history;

#[cfg(test)]
#[path = "class_graph_tests.rs"]
mod tests;
