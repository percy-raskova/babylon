//! Staffing by place on the graph (PER-371): the tick's side of `staff_in_places`.
//!
//! A catalog whose market policy asks for `SeekingInPlace` is staffed here and nowhere else. The opening is
//! read as `apply_material_staffing` reads it and the household lifecycle takes its people out the same way;
//! then the engine decides, moves the people looking for work between the pools of their place and tests
//! each workplace for the stop rule. The graph takes each member's persons after the moves, each workplace's
//! request memory and what the stop rule remembers of it.

use super::composition::{self, OpeningStaffing};
use super::{
    MaterialStaffingError, StaffingComposition, StaffingEffectContext, StaffingEffects,
    EMPLOYED_POPULATION, PREVIOUS_UNRETAINED_HOURS, RESERVE_POPULATION, STAFFING_COMPOSITION_ID,
};
use babylon_bsl::causal_contract::{self, EvidenceClass, RuleContract, RuleRole};
use babylon_bsl::structural_verbs::{EffectExecutor, PendingWrite};
use babylon_bsl::types::{BslType, FieldKind};
use babylon_bsl::write_log::CollectingWriteLog;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_material_circuit::{
    ClosedMaterialPeriod, MaterialCatalog, PlaceStaffing, PoolMembers, SiteId,
    StaffingMemberReceipt, StopHold, UnitId, WorkplaceStanding, WorkplaceStandingRow,
};
use std::collections::{BTreeMap, BTreeSet};

/// Whether the stop rule holds the workplace back: 0 free, 1 held.
pub const STOP_HOLD: &str = "business/stop-hold";

/// Periods since the workplace last made or sold anything.
pub const PERIODS_SINCE_WORK: &str = "business/periods-since-work";

/// The same, counted again from 0 at a restart.
pub const QUIET_PERIODS: &str = "business/quiet-periods";

/// The whole dollars its restart asked of the company that owns it at the last close and did not get (ADR464).
pub const RESTART_ASKS: &str = "business/restart-asks";

/// What the stop rule remembers of a workplace from one close to the next, on its BUSINESS node.
pub const STANDING_FIELDS: [&str; 3] = [STOP_HOLD, PERIODS_SINCE_WORK, QUIET_PERIODS];

fn validate_standing_fields(
    context: StaffingEffectContext<'_>,
) -> Result<(), MaterialStaffingError> {
    for field in STANDING_FIELDS {
        if !context.types.fields.get(field).is_some_and(|declaration| {
            declaration.ty == BslType::Int && declaration.kind == FieldKind::Extensive
        }) {
            return Err(MaterialStaffingError::FieldDeclaration(field));
        }
    }
    Ok(())
}

/// Whether the world declares what a restart asked of a company. A game saved before ADR464 does not, and its catalog
/// has no company hold money back.
fn keeps_asks(context: StaffingEffectContext<'_>) -> bool {
    context
        .types
        .fields
        .get(RESTART_ASKS)
        .is_some_and(|declaration| {
            declaration.ty == BslType::Int && declaration.kind == FieldKind::Extensive
        })
}

/// What the stop rule remembers of every workplace, read from the BUSINESS nodes before the close.
///
/// A workplace the rule has not yet seen reads as free with nothing counted, which is the row the engine
/// makes for it.
/// # Errors
/// Refuses undeclared fields, a node that is not the workplace's, and a hold that is neither 0 nor 1.
pub fn read_standing(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    composition: &StaffingComposition,
) -> Result<WorkplaceStanding, MaterialStaffingError> {
    validate_standing_fields(context)?;
    let mut rows = composition::reserved(composition.bindings().len())?;
    for row in composition.bindings() {
        let node = composition::resolve_node(graph, context, row.subject(), "BUSINESS")?;
        let hold = match composition::read_stock(graph, node, STOP_HOLD, &context)? {
            0 => StopHold::Free,
            1 => StopHold::Held,
            _ => return Err(MaterialStaffingError::Standing),
        };
        rows.push(WorkplaceStandingRow {
            site_id: row.pool().site_id(),
            hold,
            periods_since_work: composition::read_stock(graph, node, PERIODS_SINCE_WORK, &context)?,
            quiet_periods: composition::read_stock(graph, node, QUIET_PERIODS, &context)?,
            restart_asks: if keeps_asks(context) {
                composition::read_stock(graph, node, RESTART_ASKS, &context)?
            } else {
                0
            },
        });
    }
    WorkplaceStanding::from_rows(rows).map_err(|_| MaterialStaffingError::Standing)
}

/// Each pool's members, in the composition's order: by member id, which is the order the engine reads.
fn pool_members(opening: &OpeningStaffing) -> Result<Vec<PoolMembers>, MaterialStaffingError> {
    let mut pools = composition::reserved(opening.members.len())?;
    for (pool, members) in opening.state.pools().iter().zip(&opening.members) {
        pools.push(PoolMembers {
            pool_id: pool.binding().pool_id(),
            members: members.clone(),
        });
    }
    Ok(pools)
}

/// The writes of one pool: its request memory, and each member's persons after the moves.
fn pool_writes(
    opening: &OpeningStaffing,
    placed: &PlaceStaffing,
    index: usize,
    writes: &mut Vec<PendingWrite>,
) -> Result<(), MaterialStaffingError> {
    let receipt = &placed.receipts[index];
    let after = &placed.members[index];
    let before = &opening.members[index];
    // The engine returns a pool's rows in member order, which is the order of the nodes.
    if after.pool_id != receipt.binding().pool_id()
        || after.members.len() != before.len()
        || after
            .members
            .iter()
            .zip(before)
            .any(|(now, then)| now.binding().member_id() != then.binding().member_id())
    {
        return Err(MaterialStaffingError::NodeBinding);
    }
    writes.push(composition::typed_write(
        opening.workplaces[index],
        PREVIOUS_UNRETAINED_HOURS,
        receipt.current_unretained_hours(),
    )?);
    for (node, member) in opening.member_nodes[index].iter().zip(&after.members) {
        writes.push(composition::typed_write(
            *node,
            EMPLOYED_POPULATION,
            member.employed(),
        )?);
        writes.push(composition::typed_write(
            *node,
            RESERVE_POPULATION,
            member.reserve(),
        )?);
    }
    Ok(())
}

/// The writes of what the stop rule remembers after the close, one workplace a row; with what its restart asked of its
/// company where the world keeps that (ADR464).
fn standing_writes(
    workplaces: &BTreeMap<SiteId, NodeId>,
    (standing, keeps_asks): (&WorkplaceStanding, bool),
    writes: &mut Vec<PendingWrite>,
) -> Result<(), MaterialStaffingError> {
    for row in standing.rows() {
        // A workplace with no pool has no node to keep its standing: refused, never dropped.
        let node = *workplaces
            .get(&row.site_id)
            .ok_or(MaterialStaffingError::Standing)?;
        let hold = match row.hold {
            StopHold::Free => 0,
            StopHold::Held => 1,
        };
        writes.push(composition::typed_write(node, STOP_HOLD, hold)?);
        writes.push(composition::typed_write(
            node,
            PERIODS_SINCE_WORK,
            row.periods_since_work,
        )?);
        writes.push(composition::typed_write(
            node,
            QUIET_PERIODS,
            row.quiet_periods,
        )?);
        if keeps_asks {
            writes.push(composition::typed_write(
                node,
                RESTART_ASKS,
                row.restart_asks,
            )?);
        } else if row.restart_asks > 0 {
            return Err(MaterialStaffingError::Standing);
        }
    }
    Ok(())
}

/// The engine's decision for each member before any move, in the register's order (pool, then member).
///
/// These are the receipts the register joins to the period's hours and to the lifecycle's attrition, so they
/// keep each member's true opening. A member's persons after the moves are on its node and in
/// `PlaceStaffing::members`; the moves themselves are in the transition's `adjustments`.
fn decided_receipts(placed: &PlaceStaffing) -> Vec<StaffingMemberReceipt> {
    let mut rows = placed.member_receipts.clone();
    rows.sort_unstable_by_key(|row| (row.pool_id, row.member.member_id()));
    rows
}

/// Staff a closed period by place and write the result to the graph.
///
/// Every read and the engine's whole decision finish before the first write. The caller supplies a detached
/// candidate and discards it on any error, as for `apply_material_staffing`. The returned `PlaceStaffing` is
/// what `finish_with_place_staffing` takes. Where employers move pay, none of the workplaces and units of
/// `contracted`, which a contract covers at this close, cuts (PF11).
/// # Errors
/// As `apply_material_staffing`; `Place(..)` when the engine's staffing by place refuses; `Standing` when a
/// workplace the stop rule remembers has no node.
pub fn apply_place_staffing(
    graph: &mut impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    composition: &StaffingComposition,
    catalog: &MaterialCatalog,
    closed: &ClosedMaterialPeriod,
    contracted: &BTreeSet<(SiteId, UnitId)>,
) -> Result<(StaffingEffects, PlaceStaffing), MaterialStaffingError> {
    validate_standing_fields(context)?;
    let lifecycle = closed.household_lifecycle();
    let mut opening =
        composition::read_opening(graph, context, composition, closed.closing_period(), |_| {
            false
        })?;
    let attrition = opening.apply_resident_attrition(lifecycle)?;
    let members = pool_members(&opening)?;
    let placed = closed
        .staff_in_places_under_contracts(
            catalog,
            &opening.state,
            &members,
            composition.places(),
            contracted,
        )
        .map_err(MaterialStaffingError::Place)?;
    if placed.receipts.len() != opening.workplaces.len()
        || placed.members.len() != opening.workplaces.len()
    {
        return Err(MaterialStaffingError::NodeBinding);
    }
    let mut pending = Vec::new();
    let mut committed_events = composition::reserved(placed.receipts.len())?;
    let mut workplaces = BTreeMap::new();
    for (index, receipt) in placed.receipts.iter().enumerate() {
        pool_writes(&opening, &placed, index, &mut pending)?;
        committed_events.push(composition::staffing_event(
            opening.workplaces[index],
            receipt,
        )?);
        workplaces.insert(receipt.binding().site_id(), opening.workplaces[index]);
    }
    standing_writes(
        &workplaces,
        (&placed.standing, keeps_asks(context)),
        &mut pending,
    )?;
    let mut log = CollectingWriteLog::new();
    log.records
        .try_reserve_exact(pending.len())
        .map_err(|_| MaterialStaffingError::Allocation)?;
    {
        let mut executor = EffectExecutor::observed(
            context.types,
            context.enums,
            STAFFING_COMPOSITION_ID,
            &mut log,
        );
        for write in &pending {
            executor
                .apply_pending_write(write, graph)
                .map_err(MaterialStaffingError::from)?;
        }
    }
    let event_types = committed_events
        .iter()
        .map(|event| event.event_type().to_owned())
        .collect::<Vec<_>>();
    let contract = RuleContract {
        rule_id: STAFFING_COMPOSITION_ID.to_owned(),
        role: RuleRole::Mechanic,
        evidence: EvidenceClass::Designed,
    };
    let audit_receipts =
        causal_contract::reduce_audit_receipts(&contract, &event_types, &log.records)
            .map_err(MaterialStaffingError::Audit)?;
    let mut next_member_labor = placed.member_labor.clone();
    next_member_labor.sort_unstable_by_key(|row| (row.period, row.member_id));
    let effects = StaffingEffects {
        staffing_receipts: placed.receipts.clone(),
        member_receipts: decided_receipts(&placed),
        attrition,
        next_member_labor,
        next_labor: placed.labor.clone(),
        writes: log.records,
        audit_receipts,
        committed_events,
    };
    Ok((effects, placed))
}
