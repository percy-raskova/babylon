//! Access to the labour of the regions abroad (ADR392): what reaches the country from each region, and how a rule
//! cuts it.
//!
//! Each region that sells the country goods has a `REGION` node and one lane that every one of those shipments
//! passes. After each close the engine writes the grams that passed (`region/shipped-grams`). A rule in the
//! causal schedule before the material period may set `region/limited` and `region/limit-grams`, and the period's
//! dispatch then sends no more than that from the region. The engine decides nothing here: it measures and it
//! enforces, and only a rule limits. A rule may also set `region/profits-stay`: while it stands, the part of the
//! region's workplaces' payouts that falls to owners outside the region goes to the households that work in them.
//!
//! So that the player can see what the loss does at home, one `COUNTRY` node holds what each close left there:
//! the counties' people at work, what a person paid for needed goods and how many went without. While a region is open its node keeps
//! those measures of the last close beside its own shipment; once a rule limits it they stay as they stood, with
//! the period in which the limit began and the imperial rent of the period before it.
//!
//! So that a region can break away over what happens inside it, the engine also writes how its people lived in the
//! last closed period: how many there are, the hours they gave, at home included, what their
//! wages brought back of them, and the hours that the taxes its government collected would hire at the region's own wage.
//! What those come to is the rules' to say (`content/scenarios/national/world-abroad.bsl`).
use crate::class_orientation;
use crate::company_graph;
use crate::material_staffing::{self, MaterialStaffingError, StaffingEffectContext};
use crate::material_world::PlaceMoves;
use crate::transfer::TransferReading;
use babylon_bsl::causal_contract::{
    self, AuditReceipt, ContractError, EvidenceClass, RuleContract, RuleRole,
};
use babylon_bsl::structural_verbs::{EffectExecutor, PendingWrite};
use babylon_bsl::write_log::CollectingWriteLog;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_kernel::content_digest;
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, CapacitySupply, CircuitAccounting, ClosedMaterialPeriod,
    CorridorId, FinalDemandPrincipalId, GoodId, MaterialCatalog, MaterialCircuitState,
    MaterialCircuitTransition, SharedCapacitySupply,
};
use babylon_recorded_labor::MICROS_PER_HOUR;
use std::collections::{BTreeMap, BTreeSet};

/// The native composition's governed rule identity: the grams that passed.
pub const EVIDENCE_RULE: &str = "imperial-rent/shipped";
/// The node type of a region abroad.
pub const REGION: &str = "REGION";
/// The region's wire code, so that a rule can name it.
pub const CODE: &str = "region/code";
/// The grams of goods the region sent the country in the last closed period.
pub const SHIPPED_GRAMS: &str = "region/shipped-grams";
/// 1 while a rule limits what the region sends, else 0.
pub const LIMITED: &str = "region/limited";
/// The most grams the region sends in a period while it is limited.
pub const LIMIT_GRAMS: &str = "region/limit-grams";
/// 1 while the region's workplaces pay no owner outside it, else 0.
pub const PROFITS_STAY: &str = "region/profits-stay";
/// The period in which the limit now on the region began, 0 while it is open.
pub const LIMITED_SINCE: &str = "region/limited-since";
/// The grams the region sent in its last open period.
pub const OPEN_GRAMS: &str = "region/open-grams";
/// The counties' people at work as the region's last open period closed.
pub const OPEN_AT_WORK: &str = "region/open-at-work";
/// What a person paid for needed goods in the region's last open period, in millionths of the currency unit.
pub const OPEN_NEEDS_PAID: &str = "region/open-needs-paid";
/// The counties' people who went without a needed good in the region's last open period.
pub const OPEN_WENT_WITHOUT: &str = "region/open-went-without";
/// The classes' imperial rent in the region's last open period, in hours.
pub const OPEN_RENT: &str = "region/open-rent";
/// The node type of the country's own measures.
pub const COUNTRY: &str = "COUNTRY";
/// The counties' people at work as the last period closed.
pub const AT_WORK: &str = "country/at-work";
/// What a person paid for needed goods in the last closed period, in millionths of the currency unit.
pub const NEEDS_PAID: &str = "country/needs-paid";
/// The counties' people who went without a needed good in the last closed period.
pub const WENT_WITHOUT: &str = "country/went-without";
/// The region's people as the last period closed.
pub const PERSONS: &str = "region/persons";
/// The hours that its people who were on the clock gave in it, at home included.
pub const HOURS_GIVEN: &str = "region/hours-given";
/// The hours that their wages brought back in it, nobody counted for more than they gave.
pub const HOURS_BACK: &str = "region/hours-back";
/// The hours that the taxes the region's government collected in it would hire at the region's own wage.
pub const STATE_HOURS: &str = "region/state-hours";
/// Of the goods its people needed in it, at the prices shops posted, the part they went without, in basis points.
pub const NEEDS_UNMET_BPS: &str = "region/needs-unmet-bps";
/// Of the food the people of its worst-off household account needed in it, the part they went without, in basis points.
pub const FOOD_SHORT_BPS: &str = "region/food-short-bps";
/// Its people who died of hunger in it (ADR393).
pub const STARVED: &str = "region/starved";
/// The fields that only the engine writes.
pub const ENGINE_FIELDS: [&str; 17] = [
    PERSONS,
    HOURS_GIVEN,
    HOURS_BACK,
    STATE_HOURS,
    NEEDS_UNMET_BPS,
    FOOD_SHORT_BPS,
    STARVED,
    SHIPPED_GRAMS,
    LIMITED_SINCE,
    OPEN_GRAMS,
    OPEN_AT_WORK,
    OPEN_NEEDS_PAID,
    OPEN_WENT_WITHOUT,
    OPEN_RENT,
    AT_WORK,
    NEEDS_PAID,
    WENT_WITHOUT,
];
/// Who holds the region's government: a [`Holder`].
pub const HOLDER: &str = "region/holder";
/// The people in the region's movement.
pub const MEMBERS: &str = "region/members";
/// The hours the movement fielded in the last period, those that movements abroad sent it included.
pub const MOVEMENT_HOURS: &str = "region/movement-hours";
/// Those of them that movements holding other regions sent.
pub const AID_HOURS: &str = "region/aid-hours";
/// The hours of police that the government's taxes paid for in the last period.
pub const POLICE_HOURS: &str = "region/police-hours";
/// Those of the period before it.
pub const POLICE_HOURS_BEFORE: &str = "region/police-hours-before";
/// The hours that a movement which holds its region sent abroad in the last period.
pub const SENT_HOURS: &str = "region/sent-hours";
/// 1 while a movement still fights in the region and can use such hours, else 0.
pub const NEEDS_AID: &str = "region/needs-aid";
/// Why the region broke away: a [`Cause`], 0 while it has not.
pub const CAUSE: &str = "region/cause";
/// The hours a member of a movement gives it in a period.
pub const MEMBER_HOURS: &str = "region/member-hours";
/// The hours of members' time that one person takes to win over.
pub const RECRUIT_HOURS: &str = "region/recruit-hours";
/// The hours of police time that one arrest takes.
pub const ARREST_HOURS: &str = "region/arrest-hours";
/// The part of a government's taxes that pays its police, in basis points.
pub const POLICE_BPS: &str = "region/police-bps";

/// Who holds a region's government (ADR333 W4, ADR334 V1), as the region's node keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Holder {
    /// Its own owners: a core or a rival state. No rule breaks it away.
    OwnOwners = 1,
    /// Rulers on a cut of what leaves the country.
    RulersOnACut = 2,
    /// Its working people, through their movement.
    WorkingPeople = 3,
}

impl Holder {
    /// The holder a node's code names.
    #[must_use]
    pub const fn from_code(code: u64) -> Option<Self> {
        match code {
            1 => Some(Self::OwnOwners),
            2 => Some(Self::RulersOnACut),
            3 => Some(Self::WorkingPeople),
            _ => None,
        }
    }
}

/// Why a region broke away, as the rule that broke it reads the period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Cause {
    /// Its own movement had grown strong enough.
    Movement = 1,
    /// Its movement would not have carried it but for the hours other revolutions sent.
    RevolutionsAbroad = 2,
    /// Its movement would not have carried it against last period's police: the government could not pay for them.
    Instability = 3,
}

impl Cause {
    /// The cause a node's code names.
    #[must_use]
    pub const fn from_code(code: u64) -> Option<Self> {
        match code {
            1 => Some(Self::Movement),
            2 => Some(Self::RevolutionsAbroad),
            3 => Some(Self::Instability),
            _ => None,
        }
    }
}

/// The region's stable node.
#[must_use]
pub fn region_key(scope: &str, region: ForeignCounterpart) -> StableElementKey {
    StableElementKey::Node {
        scenario: scope.to_owned(),
        local_name: format!("region-{}", region.as_str().replace('_', "-")),
    }
}

/// The stable node of the country's own measures.
#[must_use]
pub fn country_key(scope: &str) -> StableElementKey {
    StableElementKey::Node {
        scenario: scope.to_owned(),
        local_name: "country".to_owned(),
    }
}

/// The lane that every shipment of goods from the region to the country passes.
#[must_use]
pub fn region_lane(region: ForeignCounterpart) -> CorridorId {
    let mut bytes = b"ForeignRegionLaneV1\0".to_vec();
    bytes.extend_from_slice(region.as_str().as_bytes());
    CorridorId::from_bytes(content_digest::sha256_of(&bytes))
}

/// A region whose node, fields or lane failed validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LabourAccessError {
    Region {
        region: ForeignCounterpart,
        cause: MaterialStaffingError,
    },
    /// The country's node or its measures failed validation.
    Country(MaterialStaffingError),
    /// A measure of the country does not fit its integer, or a receipt of the period does not add up.
    Measure,
    /// A `region/limited` or a `region/profits-stay` that is neither 0 nor 1.
    Limit(ForeignCounterpart),
    /// The closed period has no such lane, or the lane sent more than it held.
    Lane(ForeignCounterpart),
    Audit(ContractError),
}

/// A region's node and whether a rule limits it in the period in hand.
struct RegionLane {
    region: ForeignCounterpart,
    node: NodeId,
    limited: bool,
}

/// What each region may send in the period in hand, goods and profits.
pub(crate) struct LabourAccess {
    regions: Vec<RegionLane>,
    limits: Vec<SharedCapacitySupply>,
    kept_at: Vec<EconomicLocation>,
}

/// What a closed period left at home, as the country's node keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Home {
    at_work: u64,
    needs_paid: u64,
    went_without: u64,
}

impl Home {
    /// Read the counties' people at work, what a person paid for needed goods and how many people went without from
    /// a closed period's receipts.
    ///
    /// What is paid is the money that changed hands for units that came: a shop with almost nothing left sells its
    /// last units very dear (ADR312), and a price on units that nobody got is no cost. A household's people who went
    /// without are the largest share of any one needed good that went unmet, the fewest it could be, as the class
    /// orientation counts them.
    /// A world without the regions' lanes has no country node, and reads zeros.
    pub(crate) fn read(
        access: &LabourAccess,
        opening: &MaterialCircuitState,
        transition: &MaterialCircuitTransition,
    ) -> Result<Self, LabourAccessError> {
        if access.regions.is_empty() {
            return Ok(Self {
                at_work: 0,
                needs_paid: 0,
                went_without: 0,
            });
        }
        let counties: BTreeSet<_> = opening
            .final_demand_principals
            .iter()
            .filter(|resident| matches!(resident.location, EconomicLocation::County(_)))
            .map(|resident| resident.id)
            .collect();
        let bad = || LabourAccessError::Measure;
        let moves = PlaceMoves::new(&transition.adjustments).map_err(|_| bad())?;
        let mut at_work = 0_u64;
        for row in &transition.staffing_members {
            if matches!(row.member.residence(), EconomicLocation::County(_)) {
                let (employed, _) = moves.closing(row).map_err(|_| bad())?;
                at_work = at_work.checked_add(employed).ok_or_else(bad)?;
            }
        }
        let mut persons = BTreeMap::new();
        for row in &transition.household_lifecycle {
            if counties.contains(&row.principal_id) {
                let people = u128::from(row.closing.persons().map_err(|_| bad())?);
                *persons.entry(row.principal_id).or_insert(0_u128) += people;
            }
        }
        let mut needed = BTreeSet::new();
        let mut without: BTreeMap<_, u128> = BTreeMap::new();
        for row in &transition.household_consumption {
            if row.required_quantity == 0 || !counties.contains(&row.principal_id) {
                continue;
            }
            needed.insert((row.good_id, row.unit_id));
            let people = persons.get(&row.principal_id).copied().unwrap_or(0);
            let short = people
                .checked_mul(u128::from(row.unmet_quantity))
                .ok_or_else(bad)?
                / u128::from(row.required_quantity);
            let most = without.entry(row.principal_id).or_default();
            *most = (*most).max(short.min(people));
        }
        let mut paid = 0_u128;
        for row in &transition.household_demand {
            if counties.contains(&row.principal_id) && needed.contains(&(row.good_id, row.unit_id))
            {
                let price = u128::try_from(row.unit_price.micro_units()).map_err(|_| bad())?;
                paid += price
                    .checked_mul(u128::from(row.fulfilled_quantity))
                    .ok_or_else(bad)?;
            }
        }
        let needs_paid = paid.checked_div(persons.values().sum()).unwrap_or(0);
        Ok(Self {
            at_work,
            needs_paid: u64::try_from(needs_paid).map_err(|_| bad())?,
            went_without: u64::try_from(without.values().sum::<u128>()).map_err(|_| bad())?,
        })
    }
}

/// How a region's people lived in a closed period: persons, hours, and the part of their needs unmet.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct RegionLife {
    persons: u64,
    given: u64,
    back: u64,
    state: u64,
    unmet_bps: u64,
    food_short_bps: u64,
    starved: u64,
}

impl RegionLife {
    /// Read each region's life from a closed period's receipts, in the order of `access`. `food` is the good that
    /// people starve without; a session that names none reads nobody short of it.
    pub(crate) fn read(
        access: &LabourAccess,
        opening: &MaterialCircuitState,
        transition: &MaterialCircuitTransition,
        transfer: &TransferReading,
        food: Option<GoodId>,
    ) -> Result<Vec<Self>, LabourAccessError> {
        if access.regions.is_empty() {
            return Ok(Vec::new());
        }
        let bad = || LabourAccessError::Measure;
        let region_of = |location| match location {
            EconomicLocation::Foreign(region) => Some(region),
            _ => None,
        };
        let homes: BTreeMap<_, _> = opening
            .final_demand_principals
            .iter()
            .filter_map(|row| Some((row.id, region_of(row.location)?)))
            .collect();
        let mut totals: BTreeMap<ForeignCounterpart, Totals> = BTreeMap::new();
        for row in &transition.household_lifecycle {
            if let Some(region) = homes.get(&row.principal_id) {
                totals.entry(*region).or_default().persons +=
                    u128::from(row.closing.persons().map_err(|_| bad())?);
            }
        }
        for row in &transition.wage_accruals {
            let AccountId::Household(principal) = row.payee else {
                continue;
            };
            if let Some(region) = homes.get(&principal) {
                let totals = totals.entry(*region).or_default();
                totals.clock += u128::from(row.obligated_hours);
                totals.wages += u128::try_from(row.amount.micro_units()).map_err(|_| bad())?;
            }
        }
        for (principal, read) in &transfer.households {
            if let Some(region) = homes.get(principal) {
                let totals = totals.entry(*region).or_default();
                totals.given += read.given;
                totals.back += read.returned;
            }
        }
        needs_of_regions(&homes, transition, &mut totals)?;
        hunger_of_regions(&homes, transition, food, &mut totals)?;
        if let CircuitAccounting::Monetary(economy) = &opening.accounting {
            let governments: BTreeMap<_, _> = economy
                .financial
                .locations
                .iter()
                .filter_map(|row| Some((row.account, region_of(row.location)?)))
                .collect();
            for row in &transition.taxes {
                if let Some(region) = governments.get(&AccountId::Public(row.public_recipient)) {
                    totals.entry(*region).or_default().taxes +=
                        u128::try_from(row.collected.micro_units()).map_err(|_| bad())?;
                }
            }
        }
        access
            .regions
            .iter()
            .map(|row| {
                totals
                    .get(&row.region)
                    .map_or(Some(Self::default()), Totals::life)
                    .ok_or_else(bad)
            })
            .collect()
    }

    /// The measures by field.
    const fn fields(self) -> [(&'static str, u64); 7] {
        [
            (PERSONS, self.persons),
            (HOURS_GIVEN, self.given),
            (HOURS_BACK, self.back),
            (STATE_HOURS, self.state),
            (NEEDS_UNMET_BPS, self.unmet_bps),
            (FOOD_SHORT_BPS, self.food_short_bps),
            (STARVED, self.starved),
        ]
    }
}

/// Add up the goods that each region's people needed and those they went without, at the least price a shop posts
/// them: what the good costs to bring, not what a shortage bid it up to (ADR408). A good that no shop offered a
/// household counts at the least price posted to anybody, and one that nobody was offered has no price to count at.
fn needs_of_regions(
    homes: &BTreeMap<FinalDemandPrincipalId, ForeignCounterpart>,
    transition: &MaterialCircuitTransition,
    totals: &mut BTreeMap<ForeignCounterpart, Totals>,
) -> Result<(), LabourAccessError> {
    let bad = || LabourAccessError::Measure;
    let prices = class_orientation::posted_prices(
        &transition.market_clearings,
        &transition.household_demand,
    )
    .map_err(|_| bad())?;
    let mut least = BTreeMap::new();
    for ((_, good, unit), price) in &prices {
        least
            .entry((*good, *unit))
            .and_modify(|least: &mut u128| *least = (*least).min(*price))
            .or_insert(*price);
    }
    for row in &transition.household_consumption {
        let Some(region) = homes.get(&row.principal_id) else {
            continue;
        };
        let Some(price) = prices
            .get(&(row.principal_id, row.good_id, row.unit_id))
            .or_else(|| least.get(&(row.good_id, row.unit_id)))
        else {
            continue;
        };
        let worth = |quantity: u64| price.checked_mul(u128::from(quantity)).ok_or_else(bad);
        let totals = totals.entry(*region).or_default();
        totals.needed += worth(row.required_quantity)?;
        totals.unmet += worth(row.unmet_quantity.min(row.required_quantity))?;
    }
    Ok(())
}

/// Find how much of its food each region's worst-off household account went without, and add up the people who died
/// of hunger there. The mean over a region would hide the account that starves.
fn hunger_of_regions(
    homes: &BTreeMap<FinalDemandPrincipalId, ForeignCounterpart>,
    transition: &MaterialCircuitTransition,
    food: Option<GoodId>,
    totals: &mut BTreeMap<ForeignCounterpart, Totals>,
) -> Result<(), LabourAccessError> {
    let bad = || LabourAccessError::Measure;
    for row in &transition.household_consumption {
        let (Some(region), true) = (homes.get(&row.principal_id), Some(row.good_id) == food) else {
            continue;
        };
        let short = u128::from(row.unmet_quantity.min(row.required_quantity))
            .checked_mul(10_000)
            .and_then(|short| short.checked_div(u128::from(row.required_quantity)))
            .unwrap_or(0);
        let totals = totals.entry(*region).or_default();
        totals.food_short_bps = totals.food_short_bps.max(short);
    }
    for row in &transition.adjustments {
        let AdjustmentReceipt::Starvation(row) = row else {
            continue;
        };
        if let Some(region) = homes.get(&row.principal_id) {
            totals.entry(*region).or_default().starved +=
                u128::from(row.deaths.persons().map_err(|_| bad())?);
        }
    }
    Ok(())
}

/// A region's sums over a period's receipts: people, hours, micro-hours and money.
#[derive(Default)]
struct Totals {
    persons: u128,
    /// Hours on the clock.
    clock: u128,
    /// In micro-hours, at home included.
    given: u128,
    /// In micro-hours, nobody counted for more than they gave.
    back: u128,
    wages: u128,
    taxes: u128,
    /// The goods needed and those gone without, in money at posted prices.
    needed: u128,
    unmet: u128,
    /// The largest part of its food that one household account went without, in basis points.
    food_short_bps: u128,
    starved: u128,
}

impl Totals {
    fn life(&self) -> Option<RegionLife> {
        Some(RegionLife {
            persons: u64::try_from(self.persons).ok()?,
            given: u64::try_from(self.given / MICROS_PER_HOUR).ok()?,
            back: u64::try_from(self.back / MICROS_PER_HOUR).ok()?,
            state: u64::try_from(
                self.taxes
                    .checked_mul(self.clock)?
                    .checked_div(self.wages)
                    .unwrap_or(0),
            )
            .ok()?,
            unmet_bps: u64::try_from(
                self.unmet
                    .checked_mul(10_000)?
                    .checked_div(self.needed)
                    .unwrap_or(0),
            )
            .ok()?,
            food_short_bps: u64::try_from(self.food_short_bps).ok()?,
            starved: u64::try_from(self.starved).ok()?,
        })
    }
}

/// What a close leaves on the regions' and the country's nodes.
pub(crate) struct Closed<'a> {
    /// The grams each region sent, in the order of the access.
    pub(crate) shipped: &'a [u64],
    /// How each region's people lived, in the same order.
    pub(crate) lives: &'a [RegionLife],
    pub(crate) home: Home,
}

impl LabourAccess {
    /// A region needs the transfer reading even in a world without a class ledger.
    pub(crate) fn has_regions(&self) -> bool {
        !self.regions.is_empty()
    }

    /// The workplaces and households of the regions that no goods come from any more.
    pub(crate) fn broken_away(&self, opening: &MaterialCircuitState) -> BTreeSet<AccountId> {
        let shut: BTreeSet<_> = self
            .limits
            .iter()
            .filter(|limit| limit.grams_per_period == 0)
            .map(|limit| limit.corridor_id)
            .collect();
        let apart = |location| match location {
            EconomicLocation::Foreign(region) => shut.contains(&region_lane(region)),
            EconomicLocation::County(_) | EconomicLocation::Dependency(_) => false,
        };
        let CircuitAccounting::Monetary(economy) = &opening.accounting else {
            return BTreeSet::new();
        };
        let accounts = economy.financial.locations.iter();
        let homes = opening.final_demand_principals.iter();
        accounts
            .filter(|row| apart(row.location))
            .map(|row| row.account)
            .chain(
                homes
                    .filter(|row| apart(row.location))
                    .map(|row| AccountId::Household(row.id)),
            )
            .collect()
    }

    /// The limited regions' lanes, for the period's dispatch.
    pub(crate) fn limits(&self) -> &[SharedCapacitySupply] {
        &self.limits
    }

    /// The regions whose workplaces pay no owner outside them this period.
    pub(crate) fn kept_at(&self) -> &[EconomicLocation] {
        &self.kept_at
    }
}

/// Read each region's limit from the graph as the rules of the period left it. A catalog without the regions'
/// lanes reads nothing.
pub(crate) fn read(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    catalog: &MaterialCatalog,
) -> Result<LabourAccess, LabourAccessError> {
    let mut access = LabourAccess {
        regions: Vec::new(),
        limits: Vec::new(),
        kept_at: Vec::new(),
    };
    let CapacitySupply::Rolling(supply) = &catalog.capacity_policy else {
        return Ok(access);
    };
    for region in ForeignCounterpart::ALL {
        let lane = region_lane(region);
        if supply
            .shared
            .binary_search_by_key(&lane, |row| row.corridor_id)
            .is_err()
        {
            continue;
        }
        let fail = |cause| LabourAccessError::Region { region, cause };
        let key = region_key(context.resolver.scenario_scope(), region);
        let node = material_staffing::resolve_node(graph, context, &key, REGION).map_err(fail)?;
        let read = |field| material_staffing::read_stock(graph, node, field, &context);
        let switch = |field| match read(field).map_err(fail)? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(LabourAccessError::Limit(region)),
        };
        let limited = switch(LIMITED)?;
        if switch(PROFITS_STAY)? {
            access.kept_at.push(EconomicLocation::Foreign(region));
        }
        if limited {
            access.limits.push(SharedCapacitySupply {
                corridor_id: lane,
                grams_per_period: read(LIMIT_GRAMS).map_err(fail)?,
            });
        }
        access.regions.push(RegionLane {
            region,
            node,
            limited,
        });
    }
    Ok(access)
}

/// The classes' imperial rent as the rule stored it on their bodies, in millionths of an hour. The rule runs after
/// the material period, so during the period's own close this is the rent of the period before.
fn stored_rent(graph: &impl GraphSubstrate) -> Result<u64, LabourAccessError> {
    let fail = |cause| LabourAccessError::Country(cause);
    let mut total = 0_u64;
    for body in graph.nodes("CLASS_BODY") {
        let rent = graph
            .node_attribute(body, "class-body/imperial-rent")
            .map_err(|source| {
                fail(MaterialStaffingError::FieldRead {
                    field: "class-body/imperial-rent",
                    source,
                })
            })?;
        total = company_graph::whole_number(rent)
            .and_then(|rent| total.checked_add(rent))
            .ok_or(LabourAccessError::Measure)?;
    }
    Ok(total)
}

/// Every write of one close, read before the first of them is applied: the country's measures, how each region's
/// people lived and what it sent, the last open measures of a region still open, and the start of a limit that this period began.
fn writes(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    access: &LabourAccess,
    closed: &Closed<'_>,
    period: u64,
) -> Result<Vec<PendingWrite>, LabourAccessError> {
    let country = material_staffing::resolve_node(
        graph,
        context,
        &country_key(context.resolver.scenario_scope()),
        COUNTRY,
    )
    .map_err(LabourAccessError::Country)?;
    let home = closed.home;
    let mut writes = Vec::new();
    for (field, value) in [
        (AT_WORK, home.at_work),
        (NEEDS_PAID, home.needs_paid),
        (WENT_WITHOUT, home.went_without),
    ] {
        writes.push(
            material_staffing::typed_write(country, field, value)
                .map_err(LabourAccessError::Country)?,
        );
    }
    let rent = stored_rent(graph)?;
    for ((row, grams), life) in access.regions.iter().zip(closed.shipped).zip(closed.lives) {
        let fail = |cause| LabourAccessError::Region {
            region: row.region,
            cause,
        };
        let since = material_staffing::read_stock(graph, row.node, LIMITED_SINCE, &context)
            .map_err(fail)?;
        let mut fields = vec![(SHIPPED_GRAMS, *grams)];
        fields.extend(life.fields());
        match (row.limited, since) {
            (true, 0) => fields.extend([(LIMITED_SINCE, period), (OPEN_RENT, rent)]),
            (true, _) => {}
            (false, _) => fields.extend([
                (LIMITED_SINCE, 0),
                (OPEN_GRAMS, *grams),
                (OPEN_AT_WORK, home.at_work),
                (OPEN_NEEDS_PAID, home.needs_paid),
                (OPEN_WENT_WITHOUT, home.went_without),
            ]),
        }
        for (field, value) in fields {
            writes.push(material_staffing::typed_write(row.node, field, value).map_err(fail)?);
        }
    }
    Ok(writes)
}

/// Write what the closed period left at home and what each region sent, through the observed executor that BSL
/// uses.
pub(crate) fn publish(
    graph: &mut impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    access: &LabourAccess,
    closed: &Closed<'_>,
    period: u64,
) -> Result<Vec<AuditReceipt>, LabourAccessError> {
    if access.regions.is_empty() {
        return Ok(Vec::new());
    }
    let writes = writes(graph, context, access, closed, period)?;
    let mut log = CollectingWriteLog::new();
    {
        let mut executor =
            EffectExecutor::observed(context.types, context.enums, EVIDENCE_RULE, &mut log);
        for write in &writes {
            executor
                .apply_pending_write(write, graph)
                .map_err(|error| LabourAccessError::Country(error.into()))?;
        }
    }
    let contract = RuleContract {
        rule_id: EVIDENCE_RULE.to_owned(),
        role: RuleRole::Mechanic,
        evidence: EvidenceClass::Derived,
    };
    causal_contract::reduce_audit_receipts(&contract, &[], &log.records)
        .map_err(LabourAccessError::Audit)
}

/// The grams each region sent: what its lane held for the period less what the dispatch left.
pub(crate) fn shipped(
    access: &LabourAccess,
    opening: &MaterialCircuitState,
    closed: &ClosedMaterialPeriod,
) -> Result<Vec<u64>, LabourAccessError> {
    access
        .regions
        .iter()
        .map(|row| {
            sent(region_lane(row.region), access, opening, closed)
                .ok_or(LabourAccessError::Lane(row.region))
        })
        .collect()
}

fn sent(
    lane: CorridorId,
    access: &LabourAccess,
    opening: &MaterialCircuitState,
    closed: &ClosedMaterialPeriod,
) -> Option<u64> {
    let period = closed.closing_period();
    let held = opening
        .corridor_capacities
        .iter()
        .find(|row| row.period == period && row.corridor_id == lane)?
        .available_grams;
    let limit = access.limits.iter().find(|row| row.corridor_id == lane);
    limit
        .map_or(held, |row| held.min(row.grams_per_period))
        .checked_sub(closed.unused_shared_grams(lane)?)
}
