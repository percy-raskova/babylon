//! One county's class hypergraph of ADR342 for one committed period, in aggregate.
//!
//! The reading is a view of the stored graph, never a new measure. A class node sums the six
//! `CLASS` hyperedges of the county over its households. A workforce group sums the `WORKFORCE`
//! memberships of the county's households alone, by the workplace's function and by whether
//! the workplace stands in the county. An owner node sums one company's `OWNERS` memberships of
//! the county's households alone. A link counts the households two nodes share and apportions
//! no person, hour or money amount between them.
//!
//! Every amount is the exact integer the class reading stored. Persons and hours on the clock
//! are whole; income, wages, distributions, hours brought back through wages, hours of unknown
//! kind and units never measured are millionths. An amount that is not a nonnegative integer
//! refuses the whole reading instead of rounding.

use super::{ObserverEconomyError, ObserverEconomyReader};
use crate::economic_catalog::EconomicProjectionView;
use crate::identity::CampaignId;
use crate::michigan_economy;
use crate::national_economy::companies::CompanyKey;
use crate::stored_tick::{StoredTickReadSource, StoredTickRelation};
use babylon_graph::stable_element::StableElementKey;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use babylon_tick::company_graph;
use postgres::types::ToSql;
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
    /// Hours brought back through wages, in millionths of an hour.
    pub hours_commanded_micros: u64,
    /// Hours of unknown kind, in millionths of an hour.
    pub hours_unknown_micros: u64,
    /// Units never measured, in millionths of a unit.
    pub units_unmeasured_micros: u64,
    /// Whether the place was banded this period; only `Lumpen` carries it.
    pub banded: Option<bool>,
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
    pub reserve: u64,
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
}

type Reading<T> = Result<T, ObserverEconomyError>;

const REFUSED: ObserverEconomyError = ObserverEconomyError::InvalidProjection;

const RELATION: &str = "class/relation";
const COUNTY_FIPS: &str = "class/county-fips";
const BANDED: &str = "class/banded";
const PERSONS: &str = "class/persons";
const CLASS_HOURS: &str = "class/hours";
const INCOME: &str = "class/income";
const COMMANDED: &str = "class/hours-commanded";
const UNKNOWN: &str = "class/hours-unknown";
const UNMEASURED: &str = "class/units-unmeasured";
const EMPLOYED: &str = "workforce/employed";
const RESERVE: &str = "workforce/reserve";
const WORKFORCE_HOURS: &str = "workforce/hours";
const WAGES: &str = "workforce/wages";
const DISTRIBUTIONS: &str = "owners/distributions";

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
            (UNKNOWN, &mut node.hours_unknown_micros),
            (UNMEASURED, &mut node.units_unmeasured_micros),
        ] {
            let value = if field == INCOME {
                money(member, field)?
            } else {
                amount(&member.values, field)?
            };
            add(total, value)?;
            any |= value != 0;
        }
        if any {
            standing.insert(home);
        }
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
        hours_unknown_micros: 0,
        units_unmeasured_micros: 0,
        banded: None,
    }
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
    reserve: u64,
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
            let reserve = amount(&member.values, RESERVE)?;
            let hours = amount(&member.values, WORKFORCE_HOURS)?;
            let wages = money(member, WAGES)?;
            if employed == 0 && reserve == 0 && hours == 0 && wages == 0 {
                continue;
            }
            let sum = groups.entry(key).or_default();
            add(&mut sum.employed, employed)?;
            add(&mut sum.reserve, reserve)?;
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
    let classes = read_classes(county, &stored.classes)?;
    let groups = read_workforces(&stored.workforces, &classes.homes, workplaces)?;
    let mut named = read_owners(&stored.owners, &classes.homes)?;
    let others = named.split_off(named.len().min(NAMED_OWNERS));
    let mut other_homes = BTreeSet::new();
    let mut other_distributions = 0;
    for owner in &others {
        add(&mut other_distributions, owner.distributions)?;
        other_homes.extend(owner.homes.iter().copied());
    }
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
    targets.sort_by(|a, b| a.0.cmp(&b.0));
    let mut links = Vec::new();
    for (class, standing) in ClassRelation::ALL.into_iter().zip(&classes.standing) {
        for (target, homes) in &targets {
            let households = count(standing.intersection(homes).count())?;
            if households != 0 {
                links.push(ClassLink {
                    class,
                    target: target.clone(),
                    households,
                });
            }
        }
    }
    Ok(CountyClassGraph {
        county,
        households: count(classes.homes.len())?,
        classes: classes.nodes,
        workforces: groups
            .iter()
            .map(|(key, sum)| {
                Ok(WorkforceGroup {
                    key: *key,
                    workplaces: sum.workplaces,
                    households: count(sum.homes.len())?,
                    employed: sum.employed,
                    reserve: sum.reserve,
                    hours: sum.hours,
                    wages_micros: sum.wages,
                })
            })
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
                companies: count(others.len())?,
                households: count(other_homes.len())?,
                distributions_micros: other_distributions,
            })
        },
        links,
    })
}

const CLASS: &str = "CLASS";
const WORKFORCE: &str = "WORKFORCE";
const OWNERS: &str = "OWNERS";

/// The half-open range of the local names that start with `kind` and a hyphen.
///
/// Local names collate in byte order and `.` is the byte after `-`, so the range is one
/// interval of the primary key.
fn name_range(kind: &str) -> (String, String) {
    (format!("{kind}-"), format!("{kind}."))
}

fn relation(table: StoredTickRelation) -> &'static str {
    StoredTickReadSource::FullObserver.relation(table)
}

fn text(row: &Row, column: usize) -> Reading<String> {
    row.try_get(column).map_err(|_| REFUSED)
}

fn stored_bits(row: &Row, column: usize) -> Reading<u64> {
    let bits: i64 = row.try_get(column).map_err(|_| REFUSED)?;
    Ok(u64::from_be_bytes(bits.to_be_bytes()))
}

/// One period of one campaign in the observer's committed graph views.
struct StoredPeriod<'a, 'b> {
    transaction: &'a mut Transaction<'b>,
    campaign: CampaignId,
    tick: i64,
}

impl StoredPeriod<'_, '_> {
    fn query(&mut self, sql: &str, rest: &[&(dyn ToSql + Sync)]) -> Reading<Vec<Row>> {
        let mut parameters: Vec<&(dyn ToSql + Sync)> = vec![self.campaign.as_uuid(), &self.tick];
        parameters.extend_from_slice(rest);
        self.transaction
            .query(sql, &parameters)
            .map_err(|_| ObserverEconomyError::Database)
    }

    /// Whether this period stores any `CLASS` hyperedge at all.
    fn has_classes(&mut self) -> Reading<bool> {
        let (low, high) = name_range("class");
        let sql = format!(
            "SELECT 1 FROM {edge} WHERE campaign_id = $1::uuid AND resolve_tick = $2 \
             AND local_name >= $3 AND local_name < $4 AND hyperedge_type = $5 LIMIT 1",
            edge = relation(StoredTickRelation::GraphHyperedge)
        );
        Ok(!self.query(&sql, &[&low, &high, &CLASS])?.is_empty())
    }

    /// The names among `names` that are hyperedges of `kind`.
    fn typed(&mut self, names: &[String], kind: &str) -> Reading<Vec<String>> {
        let sql = format!(
            "SELECT local_name, hyperedge_type FROM {edge} \
             WHERE campaign_id = $1::uuid AND resolve_tick = $2 AND local_name = ANY($3::text[]) \
             ORDER BY local_name",
            edge = relation(StoredTickRelation::GraphHyperedge)
        );
        let mut found = Vec::new();
        for row in self.query(&sql, &[&names])? {
            if text(&row, 1)? != kind {
                return Err(REFUSED);
            }
            found.push(text(&row, 0)?);
        }
        Ok(found)
    }

    /// The hyperedges of `kind` that hold any of `homes`, found without reading other kinds.
    ///
    /// No index leads with the member. The seeded local name of each kind starts with its own
    /// prefix, so the read is one range of the membership key `(campaign, tick, local_name,
    /// member)` with the member tested inside it, and the type is checked against the hyperedge.
    fn holding(&mut self, prefix: &str, kind: &str, homes: &[String]) -> Reading<Vec<String>> {
        let (low, high) = name_range(prefix);
        let sql = format!(
            "SELECT m.local_name FROM {member} AS m JOIN {edge} AS e \
             ON e.campaign_id = m.campaign_id AND e.resolve_tick = m.resolve_tick \
             AND e.local_name = m.local_name \
             WHERE m.campaign_id = $1::uuid AND m.resolve_tick = $2 \
             AND m.local_name >= $3 AND m.local_name < $4 AND m.member = ANY($5::text[]) \
             AND e.hyperedge_type = $6 GROUP BY m.local_name ORDER BY m.local_name",
            member = relation(StoredTickRelation::GraphHyperedgeMember),
            edge = relation(StoredTickRelation::GraphHyperedge)
        );
        self.query(&sql, &[&low, &high, &homes, &kind])?
            .iter()
            .map(|row| text(row, 0))
            .collect()
    }

    /// The named hyperedges with their members in position order.
    ///
    /// With `homes`, a hyperedge keeps those members and its anchor alone. The anchor is the
    /// member without a membership amount; the anti-join reads one range of the amounts' key.
    fn hyperedges(
        &mut self,
        names: &[String],
        homes: Option<&[String]>,
    ) -> Reading<Vec<StoredHyperedge>> {
        let mut edges: BTreeMap<String, StoredHyperedge> = BTreeMap::new();
        let mut places: BTreeMap<(String, String), usize> = BTreeMap::new();
        let (anchored, held) = if homes.is_some() {
            (
                format!(
                    " AND (m.member = ANY($4::text[]) OR NOT (EXISTS (SELECT 1 FROM {field} AS f \
                     WHERE f.campaign_id = m.campaign_id AND f.resolve_tick = m.resolve_tick \
                     AND f.local_name = m.local_name AND f.member = m.member) \
                     OR EXISTS (SELECT 1 FROM {money} AS c \
                     WHERE c.campaign_id = m.campaign_id AND c.resolve_tick = m.resolve_tick \
                     AND c.local_name = m.local_name AND c.member = m.member)))",
                    field = relation(StoredTickRelation::GraphHyperedgeMemberF64),
                    money = relation(StoredTickRelation::GraphHyperedgeMemberCurrency)
                ),
                " AND member = ANY($4::text[])",
            )
        } else {
            (String::new(), "")
        };
        let sql = format!(
            "SELECT m.local_name, m.member FROM {member} AS m \
             WHERE m.campaign_id = $1::uuid AND m.resolve_tick = $2 \
             AND m.local_name = ANY($3::text[]){anchored} ORDER BY m.local_name, m.\"position\"",
            member = relation(StoredTickRelation::GraphHyperedgeMember)
        );
        let mut parameters: Vec<&(dyn ToSql + Sync)> = vec![&names];
        if let Some(homes) = &homes {
            parameters.push(homes);
        }
        for row in self.query(&sql, &parameters)? {
            let (local_name, name) = (text(&row, 0)?, text(&row, 1)?);
            let edge = edges
                .entry(local_name.clone())
                .or_insert_with(|| StoredHyperedge {
                    local_name: local_name.clone(),
                    values: BTreeMap::new(),
                    members: Vec::new(),
                });
            places.insert((local_name, name.clone()), edge.members.len());
            edge.members.push(StoredMember {
                name,
                values: BTreeMap::new(),
                money: BTreeMap::new(),
            });
        }
        let sql = format!(
            "SELECT local_name, member, qname, value_bits FROM {field} \
             WHERE campaign_id = $1::uuid AND resolve_tick = $2 \
             AND local_name = ANY($3::text[]){held}",
            field = relation(StoredTickRelation::GraphHyperedgeMemberF64)
        );
        for row in self.query(&sql, &parameters)? {
            let key = (text(&row, 0)?, text(&row, 1)?);
            let place = *places.get(&key).ok_or(REFUSED)?;
            let edge = edges.get_mut(&key.0).ok_or(REFUSED)?;
            edge.members[place]
                .values
                .insert(text(&row, 2)?, stored_bits(&row, 3)?);
        }
        let sql = format!(
            "SELECT local_name, member, qname, micro_units::text FROM {money} \
             WHERE campaign_id = $1::uuid AND resolve_tick = $2 \
             AND local_name = ANY($3::text[]){held}",
            money = relation(StoredTickRelation::GraphHyperedgeMemberCurrency)
        );
        for row in self.query(&sql, &parameters)? {
            let key = (text(&row, 0)?, text(&row, 1)?);
            let place = *places.get(&key).ok_or(REFUSED)?;
            let edge = edges.get_mut(&key.0).ok_or(REFUSED)?;
            let micros = text(&row, 3)?.parse::<i128>().map_err(|_| REFUSED)?;
            edge.members[place].money.insert(text(&row, 2)?, micros);
        }
        if homes.is_none() {
            let sql = format!(
                "SELECT local_name, qname, value_bits FROM {field} \
                 WHERE campaign_id = $1::uuid AND resolve_tick = $2 \
                 AND local_name = ANY($3::text[])",
                field = relation(StoredTickRelation::GraphHyperedgeF64)
            );
            for row in self.query(&sql, &[&names])? {
                edges
                    .get_mut(&text(&row, 0)?)
                    .ok_or(REFUSED)?
                    .values
                    .insert(text(&row, 1)?, stored_bits(&row, 2)?);
            }
        }
        Ok(edges.into_values().collect())
    }

    /// The rows of one county: its six classes, then the relations its households stand in.
    fn county(&mut self, county: CountyGeoid) -> Reading<StoredClassGraph> {
        let names: Vec<String> = ClassRelation::ALL
            .iter()
            .map(|relation| format!("class-{}-{}", county.as_str(), relation.tag()))
            .collect();
        let found = self.typed(&names, CLASS)?;
        if found.is_empty() {
            return if self.has_classes()? {
                Ok(StoredClassGraph::default())
            } else {
                Err(ObserverEconomyError::ClassHypergraphNotCaptured)
            };
        }
        let classes = self.hyperedges(&found, None)?;
        let homes: Vec<String> = classes
            .iter()
            .flat_map(|edge| edge.members.iter().map(|member| member.name.clone()))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let workforces = self.holding("workforce", WORKFORCE, &homes)?;
        let owners = self.holding("owners", OWNERS, &homes)?;
        Ok(StoredClassGraph {
            classes,
            workforces: self.hyperedges(&workforces, Some(&homes))?,
            owners: self.hyperedges(&owners, Some(&homes))?,
        })
    }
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
    /// hypergraph (`ClassHypergraphNotCaptured`), and stored amounts that are not exact
    /// integers (`InvalidProjection`).
    pub fn county_class_graph_for_frame(
        &self,
        campaign: CampaignId,
        tick: u64,
        county: CountyGeoid,
        foundation: &str,
        tick_hash: &str,
    ) -> Result<CountyClassGraph, ObserverEconomyError> {
        self.with_statement_source(campaign, tick, |transaction, expected| {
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
            let stored = StoredPeriod {
                transaction,
                campaign,
                tick: period,
            }
            .county(county)?;
            let view = expected.view();
            let mut graph = aggregate(county, &stored, &admitted_workplaces(&view, county))?;
            // A foundation without a roster of companies names none: the owners keep the
            // local names of their graph nodes.
            let roster = expected
                .foundation()
                .graph_foundation()
                .content_bundle()
                .economic_catalog()
                .and_then(|catalog| catalog.national_companies())
                .into_iter()
                .flat_map(|roster| roster.companies.iter().map(|company| company.key));
            let scope = expected.foundation_graph().scenario_scope();
            label_owners(&mut graph, &company_labels(scope, roster));
            Ok((graph, Some(hash)))
        })
    }
}

#[cfg(test)]
#[path = "class_graph_tests.rs"]
mod tests;
