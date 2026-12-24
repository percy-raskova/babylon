//! Hunger across the period boundary (ADR393): how much of its food a household went without at one close, and
//! those the rule `vitality/hunger` then decides have died.
//!
//! The close leaves on each household node the part of its food need that went unmet. The rule, in the next
//! period's vitality phase, shares the food that came over the household's ranks, poorest worst, runs their bodies
//! down, and writes how many starved. This module carries the first figure to the graph and the second to the close.
//! It decides nothing, and what the rule remembers of each rank is the rule's own.
use crate::material_staffing::{
    self, MaterialStaffingError, StaffingComposition, StaffingEffectContext,
};
use babylon_bsl::causal_contract::{
    self, AuditReceipt, ContractError, EvidenceClass, RuleContract, RuleRole,
};
use babylon_bsl::structural_verbs::EffectExecutor;
use babylon_bsl::types::{BslType, FieldKind};
use babylon_bsl::write_log::CollectingWriteLog;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_material_circuit::{
    FinalDemandPrincipalId, GoodId, MaterialCircuitTransition, StarvedHousehold,
};
use std::collections::BTreeMap;

/// The part of a household account's food need that the period that closed left unmet, in basis points.
pub const FOOD_SHORT: &str = "household/food-short-bps";
/// The persons the rule decided have starved. The next close buries them.
pub const STARVED: &str = "household/starved";
/// How unevenly the household's class shares its food: the spread of a lognormal curve, in basis points. The opening
/// seeds it where the UN food agency's figures give one, and the rule has the figure for everyone else.
pub const FOOD_SPREAD: &str = "household/food-spread-bps";
/// The fields that cross the period boundary, with their kinds; whole numbers all.
const CROSSING: [(&str, FieldKind); 2] = [
    (FOOD_SHORT, FieldKind::Intensive),
    (STARVED, FieldKind::Extensive),
];
/// The rule that decides who starves.
pub const DECISION_RULE: &str = "vitality/hunger";
/// The native writer of how much food went short.
pub const EVIDENCE_RULE: &str = "vitality/food-evidence";

/// Why hunger could not cross the period boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HungerError {
    /// A field is missing from the declarations or is not a whole number.
    Field(&'static str),
    /// The declarations have hunger and the session was not told which good is food.
    Food,
    Carrier {
        household: FinalDemandPrincipalId,
        cause: MaterialStaffingError,
    },
    Audit(ContractError),
}

/// Whether the campaign's declarations have hunger: both of its crossing fields or neither.
fn declared(context: StaffingEffectContext<'_>) -> Result<bool, HungerError> {
    let fields = &context.types.fields;
    if CROSSING
        .iter()
        .all(|(field, _)| !fields.contains_key(*field))
    {
        return Ok(false);
    }
    for (field, kind) in CROSSING {
        if !fields
            .get(field)
            .is_some_and(|row| row.kind == kind && row.ty == BslType::Int)
        {
            return Err(HungerError::Field(field));
        }
    }
    Ok(true)
}

/// A whole number on a household's node. A household that never went hungry carries none: a new game writes no
/// hunger on its many thousand nodes, so a number never written is nothing.
fn whole_at(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    node: NodeId,
    field: &'static str,
) -> Result<u64, MaterialStaffingError> {
    if graph.node_attribute(node, field).is_err() {
        // The node is resolved and living, so the one refusal left is a field never written.
        return Ok(0);
    }
    material_staffing::read_stock(graph, node, field, &context)
}

/// The persons of each household account the rule decided have starved, in the order of the accounts.
/// Empty for a campaign without hunger.
pub(crate) fn starved(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    composition: &StaffingComposition,
) -> Result<Vec<StarvedHousehold>, HungerError> {
    if !declared(context)? {
        return Ok(Vec::new());
    }
    let mut rows = Vec::new();
    for household in composition.households() {
        let principal_id = household.principal();
        let persons =
            material_staffing::resolve_node(graph, context, household.subject(), "HOUSEHOLD")
                .and_then(|node| whole_at(graph, context, node, STARVED))
                .map_err(|cause| HungerError::Carrier {
                    household: principal_id,
                    cause,
                })?;
        if persons > 0 {
            rows.push(StarvedHousehold {
                principal_id,
                persons,
            });
        }
    }
    rows.sort_unstable_by_key(|row| row.principal_id);
    Ok(rows)
}

/// The part of its food need each account went without at this close, in basis points; the accounts that got all of
/// it aren't named.
fn food_short(
    transition: &MaterialCircuitTransition,
    food: GoodId,
) -> BTreeMap<FinalDemandPrincipalId, u64> {
    transition
        .household_consumption
        .iter()
        .filter(|row| row.good_id == food)
        .filter_map(|row| {
            let short = u128::from(row.unmet_quantity.min(row.required_quantity)) * 10_000;
            let short = short.checked_div(u128::from(row.required_quantity))?;
            Some((row.principal_id, u64::try_from(short).ok()?))
        })
        .collect()
}

/// Write the part of its food that went short to each household node where it changed, through the executor BSL
/// uses, so that every write has its audit receipt.
pub(crate) fn publish(
    graph: &mut impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    composition: &StaffingComposition,
    transition: &MaterialCircuitTransition,
    food: Option<GoodId>,
) -> Result<Vec<AuditReceipt>, HungerError> {
    if !declared(context)? {
        return Ok(Vec::new());
    }
    let short = food_short(transition, food.ok_or(HungerError::Food)?);
    let mut log = CollectingWriteLog::new();
    {
        let mut executor =
            EffectExecutor::observed(context.types, context.enums, EVIDENCE_RULE, &mut log);
        for household in composition.households() {
            let principal = household.principal();
            let carrier = |cause| HungerError::Carrier {
                household: principal,
                cause,
            };
            let node =
                material_staffing::resolve_node(graph, context, household.subject(), "HOUSEHOLD")
                    .map_err(carrier)?;
            let short = short.get(&principal).copied().unwrap_or_default();
            if whole_at(graph, context, node, FOOD_SHORT).map_err(carrier)? == short {
                continue;
            }
            let write = material_staffing::typed_write(node, FOOD_SHORT, short).map_err(carrier)?;
            executor
                .apply_pending_write(&write, graph)
                .map_err(|error| carrier(error.into()))?;
        }
    }
    let contract = RuleContract {
        rule_id: EVIDENCE_RULE.to_owned(),
        role: RuleRole::Mechanic,
        evidence: EvidenceClass::Derived,
    };
    causal_contract::reduce_audit_receipts(&contract, &[], &log.records).map_err(HungerError::Audit)
}
