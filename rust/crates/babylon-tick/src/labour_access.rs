//! Access to the labour of the regions abroad (ADR392): what reaches the country from each region, and how a rule
//! cuts it.
//!
//! Each region that sells the country goods has a `REGION` node and one lane that every one of those shipments
//! passes. After each close the engine writes the grams that passed (`region/shipped-grams`). A rule in the
//! causal schedule before the material period may set `region/limited` and `region/limit-grams`, and the period's
//! dispatch then sends no more than that from the region. The engine decides nothing here: it measures and it
//! enforces, and only a rule limits.
//!
//! So that the player can see what the loss does at home, one `COUNTRY` node holds what each close left there:
//! the counties' people at work and what a person's needed goods cost. While a region is open its node keeps
//! those measures of the last close beside its own shipment; once a rule limits it they stay as they stood, with
//! the period in which the limit began and the imperial rent of the period before it.
use crate::material_staffing::{self, MaterialStaffingError, StaffingEffectContext};
use crate::material_world::PlaceMoves;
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
    CapacitySupply, ClosedMaterialPeriod, CorridorId, MaterialCatalog, MaterialCircuitState,
    MaterialCircuitTransition, SharedCapacitySupply,
};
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
/// The period in which the limit now on the region began, 0 while it is open.
pub const LIMITED_SINCE: &str = "region/limited-since";
/// The grams the region sent in its last open period.
pub const OPEN_GRAMS: &str = "region/open-grams";
/// The counties' people at work as the region's last open period closed.
pub const OPEN_AT_WORK: &str = "region/open-at-work";
/// What a person's needed goods cost in the region's last open period, in millionths of the currency unit.
pub const OPEN_NEEDS_PRICE: &str = "region/open-needs-price";
/// The classes' imperial rent in the region's last open period, in millionths of an hour.
pub const OPEN_RENT: &str = "region/open-rent";
/// The node type of the country's own measures.
pub const COUNTRY: &str = "COUNTRY";
/// The counties' people at work as the last period closed.
pub const AT_WORK: &str = "country/at-work";
/// What a person's needed goods cost in the last closed period, in millionths of the currency unit; 0 where
/// nobody asked a shop for any.
pub const NEEDS_PRICE: &str = "country/needs-price";
/// The fields that only the engine writes.
pub const ENGINE_FIELDS: [&str; 8] = [
    SHIPPED_GRAMS,
    LIMITED_SINCE,
    OPEN_GRAMS,
    OPEN_AT_WORK,
    OPEN_NEEDS_PRICE,
    OPEN_RENT,
    AT_WORK,
    NEEDS_PRICE,
];
/// The period in which the scenario cuts the region's labour off, 0 for never.
pub const LOSS_PERIOD: &str = "region/loss-period";
/// What the scenario leaves of the region's shipments, in basis points of the last period's.
pub const KEPT_BPS: &str = "region/kept-bps";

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
    /// A `region/limited` that is neither 0 nor 1.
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

/// What each region may send in the period in hand.
pub(crate) struct LabourAccess {
    regions: Vec<RegionLane>,
    limits: Vec<SharedCapacitySupply>,
}

/// What a closed period left at home, as the country's node keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Home {
    at_work: u64,
    needs_price: u64,
}

impl Home {
    /// Read the counties' people at work and what a person's needed goods cost from a closed period's receipts.
    ///
    /// The cost is each needed good's average posted price over the counties' orders of the period, weighted by
    /// what they asked for, times what the counties' households needed of it, over their residents.
    /// A world without the regions' lanes has no country node, and reads zeros.
    pub(crate) fn read(
        access: &LabourAccess,
        opening: &MaterialCircuitState,
        transition: &MaterialCircuitTransition,
    ) -> Result<Self, LabourAccessError> {
        if access.regions.is_empty() {
            return Ok(Self {
                at_work: 0,
                needs_price: 0,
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
        let mut persons = 0_u128;
        for row in &transition.household_lifecycle {
            if counties.contains(&row.principal_id) {
                persons += u128::from(row.closing.persons().map_err(|_| bad())?);
            }
        }
        let mut asked: BTreeMap<_, (u128, u128)> = BTreeMap::new();
        for row in &transition.household_demand {
            if counties.contains(&row.principal_id) {
                let price = u128::try_from(row.unit_price.micro_units()).map_err(|_| bad())?;
                let quantity = u128::from(row.requested_quantity);
                let good = asked.entry((row.good_id, row.unit_id)).or_default();
                good.0 += quantity;
                good.1 += quantity.checked_mul(price).ok_or_else(bad)?;
            }
        }
        let mut needed: BTreeMap<_, u128> = BTreeMap::new();
        for row in &transition.household_consumption {
            if counties.contains(&row.principal_id) {
                *needed.entry((row.good_id, row.unit_id)).or_default() +=
                    u128::from(row.required_quantity);
            }
        }
        let mut cost = 0_u128;
        for (good, quantity) in needed {
            let Some((units, spent)) = asked.get(&good).filter(|(units, _)| *units > 0) else {
                continue;
            };
            // The needed units at the average price; money first, so that the division is the last step.
            cost += quantity.checked_mul(*spent).ok_or_else(bad)? / units;
        }
        let needs_price = cost.checked_div(persons).unwrap_or(0);
        Ok(Self {
            at_work,
            needs_price: u64::try_from(needs_price).map_err(|_| bad())?,
        })
    }
}

impl LabourAccess {
    /// The limited regions' lanes, for the period's dispatch.
    pub(crate) fn limits(&self) -> &[SharedCapacitySupply] {
        &self.limits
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
        let limited = match read(LIMITED).map_err(fail)? {
            0 => false,
            1 => true,
            _ => return Err(LabourAccessError::Limit(region)),
        };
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
        total = whole(rent)
            .and_then(|rent| total.checked_add(rent))
            .ok_or(LabourAccessError::Measure)?;
    }
    Ok(total)
}

/// A stored whole number, if it is one that a real holds exactly.
fn whole(value: f64) -> Option<u64> {
    (value.fract() == 0.0 && (0.0..=9.0e15).contains(&value)).then(|| {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "checked above to be a whole number in the exact range of a real"
        )]
        let whole = value as u64;
        whole
    })
}

/// Every write of one close, read before the first of them is applied: the country's measures, what each region
/// sent, the last open measures of a region still open, and the start of a limit that this period began.
fn writes(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    access: &LabourAccess,
    shipped: &[u64],
    home: Home,
    period: u64,
) -> Result<Vec<PendingWrite>, LabourAccessError> {
    let country = material_staffing::resolve_node(
        graph,
        context,
        &country_key(context.resolver.scenario_scope()),
        COUNTRY,
    )
    .map_err(LabourAccessError::Country)?;
    let mut writes = Vec::new();
    for (field, value) in [(AT_WORK, home.at_work), (NEEDS_PRICE, home.needs_price)] {
        writes.push(
            material_staffing::typed_write(country, field, value)
                .map_err(LabourAccessError::Country)?,
        );
    }
    let rent = stored_rent(graph)?;
    for (row, grams) in access.regions.iter().zip(shipped) {
        let fail = |cause| LabourAccessError::Region {
            region: row.region,
            cause,
        };
        let since = material_staffing::read_stock(graph, row.node, LIMITED_SINCE, &context)
            .map_err(fail)?;
        let mut fields = vec![(SHIPPED_GRAMS, *grams)];
        match (row.limited, since) {
            (true, 0) => fields.extend([(LIMITED_SINCE, period), (OPEN_RENT, rent)]),
            (true, _) => {}
            (false, _) => fields.extend([
                (LIMITED_SINCE, 0),
                (OPEN_GRAMS, *grams),
                (OPEN_AT_WORK, home.at_work),
                (OPEN_NEEDS_PRICE, home.needs_price),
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
    shipped: &[u64],
    home: Home,
    period: u64,
) -> Result<Vec<AuditReceipt>, LabourAccessError> {
    if access.regions.is_empty() {
        return Ok(Vec::new());
    }
    let writes = writes(graph, context, access, shipped, home, period)?;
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
