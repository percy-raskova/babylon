//! Leaf implementation for the parent module; public paths stay on the parent.

use std::collections::BTreeMap;

use babylon_bsl::identity_codec::StableBslValue;

use babylon_graph::stable_element::StableElementKey;

use babylon_tick::material_staffing::{StaffingComposition, STAFFING_COMPOSITION_ID};
use babylon_tick::material_world::{MaterialTickReceipts, MaterialWorldRegister};

use super::super::ProductionProjectionError;

use crate::production_observation::{
    CompletedProductionStaffing, ProductionStaffingAccount, ProductionStaffingSubject,
};
use crate::stored_tick::StoredEvent;

use super::members::{self, StaffingGraph, StaffingWitnesses};
use crate::graph_keyframe::GraphNodeView;
use crate::michigan_economy;
use crate::production_observation::ProductionStaffingMemberAccount;
use babylon_material_circuit::SiteId;
use babylon_material_circuit::UnitId;
use std::result::Result as StdResult;

pub(in crate::production_projection) type Result<T> = StdResult<T, ProductionProjectionError>;

pub(in crate::production_projection) const EVENT: &str = "WORKFORCE_STAFFING";

pub(in crate::production_projection) const INTEGER_FIELDS: [&str; 12] = [
    "period",
    "opening-employed",
    "opening-reserve",
    "previous-unretained-hours",
    "current-unretained-hours",
    "retained-hours",
    "target-employed",
    "hires",
    "separations",
    "closing-employed",
    "closing-reserve",
    "next-opening-hours",
];

pub(crate) fn project_staffing_accounts(
    composition: &StaffingComposition,
    graph: GraphNodeView<'_>,
    register: &MaterialWorldRegister,
    opening: Option<GraphNodeView<'_>>,
    events: &[StoredEvent],
    period_receipts: Option<&MaterialTickReceipts>,
) -> Result<Vec<ProductionStaffingAccount>> {
    let tick = register.completed_tick();
    if (tick == 0) != opening.is_none()
        || (tick == 0) != period_receipts.is_none()
        || (tick == 0 && !events.is_empty())
        || tick.checked_add(1) != Some(register.state().period)
        || opening.is_some_and(|prior| prior.scope != graph.scope)
    {
        return Err(ProductionProjectionError::History);
    }
    let mut receipts = event_receipts(events)?;
    let seeks = composition.seeks_in_place();
    let current_graph = StaffingGraph::new(graph)?.seeking_in_place(seeks);
    let prior_graph = opening
        .map(StaffingGraph::new)
        .transpose()?
        .map(|prior| prior.seeking_in_place(seeks));
    let mut witnesses = StaffingWitnesses::new(register, period_receipts)?;
    let mut labor = current_labor(register)?;
    let mut accounts = Vec::with_capacity(composition.bindings().len());
    for binding in composition.bindings() {
        let StableElementKey::Node {
            scenario,
            local_name,
        } = binding.subject()
        else {
            return Err(ProductionProjectionError::Content);
        };
        if scenario != graph.scope {
            return Err(ProductionProjectionError::State);
        }
        let closing = current_graph.stocks(binding)?;
        let pool = binding.pool();
        let next_hours = closing
            .employed
            .checked_mul(pool.policy().hours_per_person())
            .ok_or(ProductionProjectionError::Arithmetic)?;
        if labor.remove(&(pool.site_id(), pool.unit_id())) != Some(next_hours) {
            return Err(ProductionProjectionError::State);
        }
        let members = witnesses.project_members(binding, &current_graph, prior_graph.as_ref())?;
        let completed = if opening.is_some() {
            let key = binding
                .subject()
                .canonical_bytes()
                .map_err(|_| ProductionProjectionError::State)?;
            let values = receipts
                .remove(&key)
                .ok_or(ProductionProjectionError::History)?;
            Some(completed_account(
                tick,
                prior_graph
                    .as_ref()
                    .ok_or(ProductionProjectionError::History)?
                    .stocks(binding)?,
                closing,
                pool.policy().hours_per_person(),
                values,
                member_changes(&members)?,
            )?)
        } else {
            None
        };
        reconcile_member_changes(completed.as_ref(), &members)?;
        accounts.push(ProductionStaffingAccount {
            pool_id: michigan_economy::digest_hex(&pool.pool_id().as_bytes()),
            site_id: michigan_economy::digest_hex(&pool.site_id().as_bytes()),
            unit_id: michigan_economy::digest_hex(&pool.unit_id().as_bytes()),
            subject: ProductionStaffingSubject {
                scenario: scenario.clone(),
                local_name: local_name.clone(),
            },
            hours_per_person: pool.policy().hours_per_person(),
            labor_force: closing
                .employed
                .checked_add(closing.reserve)
                .ok_or(ProductionProjectionError::Arithmetic)?,
            employed: closing.employed,
            reserve: closing.reserve,
            previous_unretained_hours: closing.previous,
            next_opening_period: register.state().period,
            next_opening_hours: next_hours,
            members,
            completed,
        });
    }
    witnesses.finish()?;
    if !receipts.is_empty() || !labor.is_empty() {
        return Err(ProductionProjectionError::History);
    }
    Ok(accounts)
}

/// Whether an event reports the staffing of a workplace.
pub(crate) fn is_staffing(event_type: &str, emitting_rule: &str) -> bool {
    event_type == EVENT || emitting_rule == STAFFING_COMPOSITION_ID
}

pub(in crate::production_projection) fn event_receipts(
    events: &[StoredEvent],
) -> Result<BTreeMap<Vec<u8>, [u64; 12]>> {
    let mut receipts = BTreeMap::new();
    for event in events {
        if !is_staffing(&event.event_type, &event.emitting_rule) {
            continue;
        }
        if event.event_type != EVENT
            || event.emitting_rule != STAFFING_COMPOSITION_ID
            || event.choice_receipt_ordinal.is_some()
        {
            return Err(ProductionProjectionError::History);
        }
        let (subject, values) = event_fields(event)?;
        if receipts
            .insert(
                subject
                    .canonical_bytes()
                    .map_err(|_| ProductionProjectionError::State)?,
                values,
            )
            .is_some()
        {
            return Err(ProductionProjectionError::History);
        }
    }
    Ok(receipts)
}

pub(in crate::production_projection) fn current_labor(
    register: &MaterialWorldRegister,
) -> Result<BTreeMap<(SiteId, UnitId), u64>> {
    let mut labor = BTreeMap::new();
    for row in register
        .state()
        .labor
        .iter()
        .filter(|row| row.period == register.state().period)
    {
        if labor
            .insert((row.site_id, row.unit_id), row.available)
            .is_some()
        {
            return Err(ProductionProjectionError::State);
        }
    }
    Ok(labor)
}

/// What the pool's members lost and moved, summed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::production_projection) struct MemberChanges {
    /// Residents removed from the employed and the reserve stocks before staffing.
    pub(in crate::production_projection) removed: (u64, u64),
    /// Residents who came of age or came home from jail, into the reserve before staffing.
    pub(in crate::production_projection) returned: u64,
    /// Persons who came to work from another pool, and persons who left the reserve for one.
    pub(in crate::production_projection) moved: (u64, u64),
}

fn member_changes(members: &[ProductionStaffingMemberAccount]) -> Result<MemberChanges> {
    let add = |sum: &mut u64, value: u64| {
        *sum = sum
            .checked_add(value)
            .ok_or(ProductionProjectionError::Arithmetic)?;
        Ok::<_, ProductionProjectionError>(())
    };
    let mut changes = MemberChanges::default();
    for member in members {
        let row = member
            .completed
            .as_ref()
            .ok_or(ProductionProjectionError::History)?;
        add(&mut changes.removed.0, row.employed_removed)?;
        add(&mut changes.removed.1, row.reserve_removed)?;
        add(&mut changes.returned, row.reserve_returned)?;
        add(&mut changes.moved.0, row.arrived)?;
        add(&mut changes.moved.1, row.left)?;
    }
    Ok(changes)
}

pub(in crate::production_projection) fn reconcile_member_changes(
    completed: Option<&CompletedProductionStaffing>,
    members: &[ProductionStaffingMemberAccount],
) -> Result<()> {
    if completed.is_some_and(|done| {
        members
            .iter()
            .filter_map(|row| row.completed.as_ref())
            .try_fold((0_u64, 0_u64), |(hires, separations), row| {
                Some((
                    hires.checked_add(row.hires)?,
                    separations.checked_add(row.separations)?,
                ))
            })
            != Some((done.hires, done.separations))
    }) {
        return Err(ProductionProjectionError::History);
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(in crate::production_projection) struct Stocks {
    pub(in crate::production_projection) employed: u64,
    pub(in crate::production_projection) reserve: u64,
    pub(super) previous: u64,
}

pub(in crate::production_projection) fn integer(value: &StableBslValue) -> Result<u64> {
    let StableBslValue::Int(value) = value else {
        return Err(ProductionProjectionError::State);
    };
    let value = u64::try_from(*value).map_err(|_| ProductionProjectionError::State)?;
    Ok(value)
}

pub(in crate::production_projection) fn event_fields(
    event: &StoredEvent,
) -> Result<(&StableElementKey, [u64; 12])> {
    if event.fields.len() != INTEGER_FIELDS.len() + 1 {
        return Err(ProductionProjectionError::History);
    }
    let fields: BTreeMap<_, _> = event
        .fields
        .iter()
        .map(|(name, value)| (name.as_str(), value))
        .collect();
    if fields.len() != event.fields.len() {
        return Err(ProductionProjectionError::History);
    }
    let Some(StableBslValue::Node(subject @ StableElementKey::Node { .. })) = fields.get("subject")
    else {
        return Err(ProductionProjectionError::History);
    };
    let mut values = [0; 12];
    for (index, name) in INTEGER_FIELDS.iter().enumerate() {
        values[index] = integer(fields.get(name).ok_or(ProductionProjectionError::History)?)?;
    }
    Ok((subject, values))
}

pub(in crate::production_projection) fn completed_account(
    tick: u64,
    opening: Stocks,
    closing: Stocks,
    hours_per_person: u64,
    values: [u64; 12],
    changes: MemberChanges,
) -> Result<CompletedProductionStaffing> {
    let (employed_removed, reserve_removed) = changes.removed;
    let (arrived, left) = changes.moved;
    // The event is the decision before any move; the graph closes with the persons after the moves.
    let (decided_employed, decided_reserve, decided_hours) = members::decided_before_moves(
        (closing.employed, closing.reserve),
        changes.moved,
        hours_per_person,
    )?;
    let [period, opening_employed, opening_reserve, previous_unretained_hours, current_unretained_hours, retained_hours, target_employed, hires, separations, closing_employed, closing_reserve, next_opening_hours] =
        values;
    if period != tick
        || opening.employed.checked_sub(employed_removed) != Some(opening_employed)
        || opening
            .reserve
            .checked_sub(reserve_removed)
            .and_then(|n| n.checked_add(changes.returned))
            != Some(opening_reserve)
        || previous_unretained_hours != opening.previous
        || current_unretained_hours != closing.previous
        || closing_employed != decided_employed
        || closing_reserve != decided_reserve
        || target_employed != decided_employed
        || next_opening_hours != decided_hours
        || (hires > 0 && separations > 0)
        || hires > opening_reserve
        || separations > opening_employed
        || opening_employed
            .checked_add(hires)
            .and_then(|n| n.checked_sub(separations))
            != Some(decided_employed)
        || opening_reserve
            .checked_add(separations)
            .and_then(|n| n.checked_sub(hires))
            != Some(decided_reserve)
    {
        return Err(ProductionProjectionError::History);
    }
    Ok(CompletedProductionStaffing {
        period,
        opening_employed: opening.employed,
        opening_reserve: opening.reserve,
        employed_removed,
        reserve_removed,
        reserve_returned: changes.returned,
        previous_unretained_hours,
        current_unretained_hours,
        retained_hours,
        target_employed,
        hires,
        separations,
        arrived,
        left,
    })
}
