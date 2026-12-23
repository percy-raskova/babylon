//! Access to the labour of the regions abroad (ADR392): what reaches the country from each region, and how a rule
//! cuts it.
//!
//! Each region that sells the country goods has a `REGION` node and one lane that every one of those shipments
//! passes. After each close the engine writes the grams that passed (`region/shipped-grams`). A rule in the
//! causal schedule before the material period may set `region/limited` and `region/limit-grams`, and the period's
//! dispatch then sends no more than that from the region. The engine decides nothing here: it measures and it
//! enforces, and only a rule limits.
use crate::material_staffing::{self, MaterialStaffingError, StaffingEffectContext};
use babylon_bsl::causal_contract::{
    self, AuditReceipt, ContractError, EvidenceClass, RuleContract, RuleRole,
};
use babylon_bsl::structural_verbs::EffectExecutor;
use babylon_bsl::write_log::CollectingWriteLog;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_kernel::content_digest;
use babylon_kernel::economic_location::ForeignCounterpart;
use babylon_material_circuit::{
    CapacitySupply, ClosedMaterialPeriod, CorridorId, MaterialCatalog, MaterialCircuitState,
    SharedCapacitySupply,
};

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
    /// A `region/limited` that is neither 0 nor 1.
    Limit(ForeignCounterpart),
    /// The closed period has no such lane, or the lane sent more than it held.
    Lane(ForeignCounterpart),
    Audit(ContractError),
}

/// What each region may send in the period in hand.
pub(crate) struct LabourAccess {
    regions: Vec<(ForeignCounterpart, NodeId)>,
    limits: Vec<SharedCapacitySupply>,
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
        access.regions.push((region, node));
        let read = |field| material_staffing::read_stock(graph, node, field, &context);
        match read(LIMITED).map_err(fail)? {
            0 => {}
            1 => access.limits.push(SharedCapacitySupply {
                corridor_id: lane,
                grams_per_period: read(LIMIT_GRAMS).map_err(fail)?,
            }),
            _ => return Err(LabourAccessError::Limit(region)),
        }
    }
    Ok(access)
}

/// Write the grams each region sent in the closed period, through the observed executor that BSL uses.
pub(crate) fn publish(
    graph: &mut impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    access: &LabourAccess,
    shipped: &[u64],
) -> Result<Vec<AuditReceipt>, LabourAccessError> {
    if access.regions.is_empty() {
        return Ok(Vec::new());
    }
    let mut log = CollectingWriteLog::new();
    {
        let mut executor =
            EffectExecutor::observed(context.types, context.enums, EVIDENCE_RULE, &mut log);
        for ((region, node), grams) in access.regions.iter().zip(shipped) {
            let fail = |cause| LabourAccessError::Region {
                region: *region,
                cause,
            };
            let write =
                material_staffing::typed_write(*node, SHIPPED_GRAMS, *grams).map_err(fail)?;
            executor
                .apply_pending_write(&write, graph)
                .map_err(|error| fail(error.into()))?;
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
        .map(|&(region, _)| {
            sent(region_lane(region), access, opening, closed)
                .ok_or(LabourAccessError::Lane(region))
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
