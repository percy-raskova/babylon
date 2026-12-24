//! Hunger across the period boundary (ADR393): the persons who got no food at one close, and those the
//! rule `vitality/hunger` then decides have died.
//!
//! The close leaves on each household node how many of its living persons went the four weeks without
//! food. The rule, in the next period's vitality phase, sets them against those who had already gone
//! without in the period before, and writes how many starved. This module carries the first count to the
//! graph and the second to the close. It decides nothing.
//!
//! A household is a pool of persons. Its persons without food are the unmet part of its food need, in
//! whole persons: the reading of going without that the class orientation makes (ADR366).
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
    AdjustmentReceipt, FinalDemandPrincipalId, GoodId, MaterialCircuitTransition, StarvedHousehold,
};
use std::collections::BTreeMap;

/// The living persons of a household account who got no food in the period that closed.
pub const WITHOUT_FOOD: &str = "household/without-food";
/// Of the persons without food a period earlier, those still alive. The rule keeps it.
pub const WITHOUT_FOOD_BEFORE: &str = "household/without-food-before";
/// The persons the rule decided have starved. The next close buries them.
pub const STARVED: &str = "household/starved";
/// Every field of hunger on a household node, whole numbers of persons.
pub const FIELDS: [&str; 3] = [WITHOUT_FOOD, WITHOUT_FOOD_BEFORE, STARVED];
/// The rule that decides who starves.
pub const DECISION_RULE: &str = "vitality/hunger";
/// The native writer of who went without food.
pub const EVIDENCE_RULE: &str = "vitality/food-evidence";

/// Why hunger could not cross the period boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HungerError {
    /// A field is missing from the declarations or is not a whole number of persons.
    Field(&'static str),
    /// The declarations have hunger and the session was not told which good is food.
    Food,
    Carrier {
        household: FinalDemandPrincipalId,
        cause: MaterialStaffingError,
    },
    Arithmetic,
    Audit(ContractError),
}

/// Whether the campaign's declarations have hunger: all of its fields or none.
fn declared(context: StaffingEffectContext<'_>) -> Result<bool, HungerError> {
    let fields = &context.types.fields;
    if FIELDS.iter().all(|field| !fields.contains_key(*field)) {
        return Ok(false);
    }
    for field in FIELDS {
        if !fields
            .get(field)
            .is_some_and(|row| row.kind == FieldKind::Extensive && row.ty == BslType::Int)
        {
            return Err(HungerError::Field(field));
        }
    }
    Ok(true)
}

/// A count of persons on a household's node. A household that never went hungry carries none: a new
/// game writes no hunger on its many thousand nodes, so a count never written is nobody.
fn persons_at(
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
                .and_then(|node| persons_at(graph, context, node, STARVED))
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

/// The living persons of each account who got no food at this close. The dead of hunger were among those
/// without it, so they are taken off.
fn without_food(
    transition: &MaterialCircuitTransition,
    food: GoodId,
) -> Result<BTreeMap<FinalDemandPrincipalId, u64>, HungerError> {
    let mut dead = BTreeMap::new();
    for row in &transition.adjustments {
        if let AdjustmentReceipt::Starvation(row) = row {
            let persons = row.deaths.persons().map_err(|_| HungerError::Arithmetic)?;
            dead.insert(row.principal_id, persons);
        }
    }
    let mut without = BTreeMap::new();
    for row in &transition.household_consumption {
        if row.good_id != food || row.unmet_quantity == 0 {
            continue;
        }
        let Ok(at) = transition
            .household_lifecycle
            .binary_search_by_key(&row.principal_id, |life| life.principal_id)
        else {
            continue;
        };
        let opening = transition.household_lifecycle[at]
            .opening
            .persons()
            .map_err(|_| HungerError::Arithmetic)?;
        let persons = u128::from(opening)
            .checked_mul(u128::from(row.unmet_quantity))
            .and_then(|share| share.checked_div(u128::from(row.required_quantity)))
            .and_then(|persons| u64::try_from(persons).ok())
            .ok_or(HungerError::Arithmetic)?;
        let buried = dead.get(&row.principal_id).copied().unwrap_or_default();
        without.insert(row.principal_id, persons.saturating_sub(buried));
    }
    Ok(without)
}

/// Write the persons without food to each household node whose count changed, through the executor BSL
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
    let without = without_food(transition, food.ok_or(HungerError::Food)?)?;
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
            let persons = without.get(&principal).copied().unwrap_or_default();
            if persons_at(graph, context, node, WITHOUT_FOOD).map_err(carrier)? == persons {
                continue;
            }
            let write =
                material_staffing::typed_write(node, WITHOUT_FOOD, persons).map_err(carrier)?;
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
