//! The causal events of one material period (ADR340), written from the
//! receipts the period's actors left in the successor register.
//!
//! The organizer is wired: each receipt of the period is an act and its
//! outcome. City PD is wired in `city_pd_period_events`: its visit and its
//! detention are filed in the period they resolve in, caused by the decision
//! of the period before, and the State's tree adoption in the period it is
//! decided. Pay steps come with their own adapter.

use std::collections::BTreeMap;

use babylon_practice_contract::{
    CausalEvent, DecisionKind, EventDecision, EventError, OrganizerCommitment, OrganizerReceipt,
    PeriodEvents, PeriodEventsError,
};

use crate::material_world::MaterialWorldRegister;

/// The events of the period `next` closed, in append order, and the bodies of
/// the decisions they name.
///
/// `opening` is the register the period opened from and `commitment` the
/// organizer order accepted for the period, if any.
///
/// # Errors
///
/// Returns the [`PeriodEventsError`] of the first event or decision body the
/// record refuses, and [`PeriodEventsError::UnrecordedDecision`] when a
/// receipt names an order that is neither `commitment` nor an aid gift
/// pending at the opening, so that no act cites a decision with no body.
pub fn material_period_events(
    opening: &MaterialWorldRegister,
    next: &MaterialWorldRegister,
    commitment: Option<&OrganizerCommitment>,
) -> Result<PeriodEvents, PeriodEventsError> {
    let period = next.completed_tick();
    let mut events = Vec::new();
    let mut decisions = BTreeMap::new();
    let receipts = next
        .organizer_journal()
        .and_then(|journal| journal.periods.iter().find(|entry| entry.period == period))
        .map_or(&[][..], |entry| entry.receipts.as_slice());
    let mut ordinal = 0_u32;
    for receipt in receipts {
        // A receipt of standing work no order named is its own decision.
        let digest = receipt.commitment_id.unwrap_or(receipt.receipt_id);
        let decision = organizer_decision(opening, commitment, receipt)?
            .ok_or(PeriodEventsError::UnrecordedDecision(digest))?;
        decisions.insert(decision.digest, decision);
        let act = babylon_practice_contract::organizer_receipt_events(receipt, digest, ordinal)?;
        push(&mut events, &mut ordinal, act.act)?;
        if let Some(outcome) = act.outcome {
            push(&mut events, &mut ordinal, outcome)?;
        }
    }
    // City PD's acts of the period follow the organizer's (ADR344).
    let city_pd = crate::city_pd_period_events::city_pd_period_events(opening, next, ordinal)?;
    for decision in city_pd.decisions {
        decisions.insert(decision.digest, decision);
    }
    for event in city_pd.events {
        push(&mut events, &mut ordinal, event)?;
    }
    PeriodEvents::try_new(period, events, decisions.into_values().collect())
}

fn push(
    events: &mut Vec<CausalEvent>,
    ordinal: &mut u32,
    event: CausalEvent,
) -> Result<(), EventError> {
    *ordinal = event.ordinal.checked_add(1).ok_or(EventError::Arithmetic)?;
    events.push(event);
    Ok(())
}

/// The body of the decision behind one organizer receipt: the accepted order
/// it names, from this period or from an aid gift still pending at the
/// opening, or the receipt itself when standing work ran with no order.
/// `None` when the receipt names an order neither place holds, which the
/// caller refuses.
fn organizer_decision(
    opening: &MaterialWorldRegister,
    commitment: Option<&OrganizerCommitment>,
    receipt: &OrganizerReceipt,
) -> Result<Option<EventDecision>, PeriodEventsError> {
    let Some(id) = receipt.commitment_id else {
        return EventDecision::from_body(
            receipt.receipt_id,
            DecisionKind::OrganizerStandingWork,
            receipt,
        )
        .map(Some);
    };
    let pending = opening.organizer_state().and_then(|state| {
        state
            .pending_aid
            .iter()
            .map(|pending| &pending.gift.commitment)
            .find(|gift| gift.commitment_id == id)
    });
    commitment
        .filter(|accepted| accepted.commitment_id == id)
        .or(pending)
        .map(|order| EventDecision::from_body(id, DecisionKind::OrganizerCommitment, order))
        .transpose()
}
