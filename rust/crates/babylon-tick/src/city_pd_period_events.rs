//! City PD's causal events of one material period (ADR340, ADR344).
//!
//! City PD decides at the close of one period and the act resolves in the
//! next. Its act and outcome are filed in the period they resolve in, and the
//! act's cause is the digest of the decision of the period before. The State's
//! tree adoption is decided and takes effect at one close, so it is filed in
//! that period.
//!
//! The organization's support act is not filed here. Its cause is the
//! detention's outcome, an event of an earlier period, and a period's record
//! does not yet admit a cause from an earlier period.

use babylon_practice_contract::{
    CausalEvent, CityPdDecision, DecisionKind, DetentionDraw, DetentionPayment, EventCost,
    EventDecision, EventError, PeriodEventsError, StateTreeDecisionBasis, TreeNodeId,
    DETAIN_KNOWN_ORGANIZERS,
};

use crate::material_world::state_tree_turn;
use crate::material_world::{CityPdRegister, MaterialWorldRegister};

/// City PD's events of one period and the bodies of the decisions they name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CityPdPeriodEvents {
    /// The events, with consecutive ordinals from the one given.
    pub events: Vec<CausalEvent>,
    pub decisions: Vec<EventDecision>,
}

fn next_ordinal(first: u32, events: &[CausalEvent]) -> Result<u32, EventError> {
    u32::try_from(events.len())
        .ok()
        .and_then(|count| first.checked_add(count))
        .ok_or(EventError::Arithmetic)
}

/// City PD's events of the period `next` closed, with ordinals from `ordinal`.
///
/// In order: the visit decided the period before, as its act and outcome; the
/// detention decided the period before, as its act and the outcome that
/// records the drawn length; then the tree node the State adopted at this
/// close. `opening` is the register the period opened from.
///
/// # Errors
///
/// Returns the [`PeriodEventsError`] of the first adapter that refuses its
/// inputs, and [`EventError::InputMismatch`] when the two registers do not
/// describe one City PD period.
pub fn city_pd_period_events(
    opening: &MaterialWorldRegister,
    next: &MaterialWorldRegister,
    ordinal: u32,
) -> Result<CityPdPeriodEvents, PeriodEventsError> {
    let (Some(before), Some(after)) = (opening.city_pd(), next.city_pd()) else {
        return Ok(CityPdPeriodEvents::default());
    };
    let period = next.completed_tick();
    let mut filed = CityPdPeriodEvents::default();
    visit_events(before, after, period, ordinal, &mut filed)?;
    detention_events(before, after, period, ordinal, &mut filed)?;
    adoption_events(before, after, period, ordinal, &mut filed)?;
    Ok(filed)
}

/// The visit City PD decided the period before and paid for in `period`.
fn visit_events(
    before: &CityPdRegister,
    after: &CityPdRegister,
    period: u64,
    ordinal: u32,
    filed: &mut CityPdPeriodEvents,
) -> Result<(), PeriodEventsError> {
    let Some(decision) = &before.state.last_decision else {
        return Ok(());
    };
    let CityPdDecision::Selected(intent) = &decision.decision else {
        return Ok(());
    };
    let Some(attempt) = after.attempts.iter().find(|attempt| {
        attempt.receipt.resolve_period == period && attempt.receipt.intent_id == intent.intent_id
    }) else {
        return Ok(());
    };
    let act_ordinal = next_ordinal(ordinal, &filed.events)?;
    let visit = babylon_practice_contract::city_pd_events(
        decision,
        Some(&attempt.receipt),
        act_ordinal,
        act_ordinal.checked_add(1).ok_or(EventError::Arithmetic)?,
    )?;
    filed.decisions.push(EventDecision::from_body(
        decision.decision_id,
        DecisionKind::CityPdDecision,
        decision,
    )?);
    filed.events.push(visit.act);
    filed.events.extend(visit.outcome);
    Ok(())
}

/// The detention City PD decided the period before, which began in `period`.
fn detention_events(
    before: &CityPdRegister,
    after: &CityPdRegister,
    period: u64,
    ordinal: u32,
    filed: &mut CityPdPeriodEvents,
) -> Result<(), PeriodEventsError> {
    let Some(pending) = before
        .detention
        .as_ref()
        .and_then(|record| record.pending.as_ref())
    else {
        return Ok(());
    };
    let CityPdDecision::Detain(intent) = &pending.decision.decision else {
        return Err(EventError::InputMismatch.into());
    };
    let held = after
        .detention
        .as_ref()
        .and_then(|record| {
            record.held.iter().find(|row| {
                row.detention.participant_id == intent.target_member_id
                    && row.detention.from_period == period
            })
        })
        .ok_or(EventError::InputMismatch)?;
    let decision = pending
        .detention_decision()
        .map_err(|_| EventError::InputMismatch)?;
    let node = TreeNodeId::new(DETAIN_KNOWN_ORGANIZERS).map_err(|_| EventError::InputMismatch)?;
    let node = babylon_practice_contract::state_tree_catalog()
        .get(&node)
        .ok_or(EventError::InputMismatch)?
        .identity();
    // Support shortens the detention after it began; the outcome records it as it was drawn.
    let mut drawn = held.detention;
    drawn.supported_at = None;
    let act = babylon_practice_contract::detention_events(
        &decision,
        &drawn,
        DetentionDraw {
            periods: held.detention.periods,
            drawn: held.drawn,
        },
        before.config.actor_id,
        node,
        DetentionPayment {
            available: pending.available,
            price: EventCost {
                hours: intent.price_hours,
                money_micros: intent.price_micros,
            },
        },
        next_ordinal(ordinal, &filed.events)?,
    )?
    .ok_or(EventError::InputMismatch)?;
    filed.decisions.push(EventDecision::from_body(
        intent.ranking_digest,
        DecisionKind::CityPdDecision,
        pending,
    )?);
    filed.events.push(act.act);
    filed.events.extend(act.outcome);
    Ok(())
}

/// The tree node the State adopted at the close of `period`, if it adopted one.
fn adoption_events(
    before: &CityPdRegister,
    after: &CityPdRegister,
    period: u64,
    ordinal: u32,
    filed: &mut CityPdPeriodEvents,
) -> Result<(), PeriodEventsError> {
    let Some(record) = &before.state_tree else {
        return Ok(());
    };
    // The turn read the cases and the file as City PD's resolution of the period left them.
    let turn = state_tree_turn::state_tree_turn(
        &after.config,
        &after.state.cases,
        record,
        after.known_members(),
        period,
    )
    .map_err(|_| EventError::InputMismatch)?;
    let basis = StateTreeDecisionBasis {
        threat_now: &turn.threat,
        memory: &record.memory,
        available: turn.available,
    };
    let Some(event) = babylon_practice_contract::state_adoption_events(
        &babylon_practice_contract::state_tree_catalog(),
        &turn.decision,
        after.config.actor_id,
        basis,
        period,
        next_ordinal(ordinal, &filed.events)?,
    )?
    else {
        return Ok(());
    };
    filed.decisions.push(EventDecision::from_body(
        babylon_practice_contract::state_tree_decision_digest(
            &turn.threat,
            &record.memory,
            turn.available,
        ),
        DecisionKind::StateTreeDecision,
        &basis.body(),
    )?);
    filed.events.push(event);
    Ok(())
}
