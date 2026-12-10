//! The causal events of one material period (ADR340), written from the
//! receipts the period's actors left in the successor register.
//!
//! The organizer is wired: each receipt of the period is an act and its
//! outcome, and the organization's monthly meeting follows them with its
//! sitting, its answers, the membership changes, the liberal acts it
//! recognized and the split pressures it named. City PD is not yet: its act closes in the period it decided but
//! its cost is known only from the resolution one period later, so its events
//! do not fit one period's record checked on its own. Detention, State
//! adoption and pay steps come with their own adapters.

use std::collections::BTreeMap;

use babylon_practice_contract::{
    CausalEvent, DecisionKind, EventCause, EventDecision, EventError, EventId, OrganizerCommitment,
    OrganizerError, OrganizerMeetingReceipt, OrganizerPeriodJournalEntries, OrganizerReceipt,
    PeriodEvents, PeriodEventsError,
};

use crate::material_world::MaterialWorldRegister;

/// The events of the period `next` closed, in append order, and the bodies of
/// the decisions they name.
///
/// `opening` is the register the period opened from and `commitment` the
/// organizer order accepted for the period, if any.
///
/// A meeting's answer names the liberal act the meeting before recorded, and a
/// join names the sitting that invited the household. Those events closed one
/// period earlier, so the record admits as known causes exactly the events of
/// the meeting receipt `opening` holds for the period before.
///
/// # Errors
///
/// Returns the [`PeriodEventsError`] of the first event or decision body the
/// record refuses, and [`PeriodEventsError::UnrecordedDecision`] when a
/// receipt names an order that is neither `commitment` nor an aid gift
/// pending at the opening, or a meeting event names a decision the period
/// does not hold, so that no event cites a decision with no body. A meeting
/// receipt that does not follow the organizer receipts' events is refused as
/// [`EventError::OutOfOrder`], and one its register's config cannot turn into
/// events as [`EventError::InputMismatch`].
pub fn material_period_events(
    opening: &MaterialWorldRegister,
    next: &MaterialWorldRegister,
    commitment: Option<&OrganizerCommitment>,
) -> Result<PeriodEvents, PeriodEventsError> {
    let period = next.completed_tick();
    let mut events = Vec::new();
    let mut decisions = BTreeMap::new();
    let entries = next
        .organizer_journal()
        .and_then(|journal| journal.periods.iter().find(|entry| entry.period == period));
    let receipts = entries.map_or(&[][..], |entry| entry.receipts.as_slice());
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
    if let Some((entries, meeting)) =
        entries.and_then(|entry| entry.meeting.as_ref().map(|meeting| (entry, meeting)))
    {
        if meeting.first_ordinal != ordinal {
            return Err(EventError::OutOfOrder.into());
        }
        for event in meeting_events(next, meeting)? {
            for cause in &event.causes {
                let EventCause::Decision(digest) = cause else {
                    continue;
                };
                if !decisions.contains_key(digest) {
                    let decision = meeting_decision(commitment, entries, meeting, *digest)?
                        .ok_or(PeriodEventsError::UnrecordedDecision(*digest))?;
                    decisions.insert(*digest, decision);
                }
            }
            push(&mut events, &mut ordinal, event)?;
        }
    }
    let earlier = earlier_meeting_events(opening, period)?;
    PeriodEvents::try_new_after(period, &earlier, events, decisions.into_values().collect())
}

/// The events of one meeting receipt, by the organizer config of `register`.
fn meeting_events(
    register: &MaterialWorldRegister,
    meeting: &OrganizerMeetingReceipt,
) -> Result<Vec<CausalEvent>, EventError> {
    let config = register
        .organizer_config()
        .ok_or(EventError::InputMismatch)?;
    babylon_practice_contract::organization_meeting_events(config, meeting).map_err(|error| {
        match error {
            OrganizerError::Arithmetic => EventError::Arithmetic,
            _ => EventError::InputMismatch,
        }
    })
}

/// The identities of the events of the meeting `opening` holds for the period
/// before `period`: the only events of an earlier period a meeting's events
/// name. Empty when the opening holds no such meeting.
fn earlier_meeting_events(
    opening: &MaterialWorldRegister,
    period: u64,
) -> Result<Vec<EventId>, EventError> {
    let Some(meeting) = opening
        .organizer_journal()
        .and_then(|journal| {
            journal
                .periods
                .iter()
                .find(|entry| entry.period.checked_add(1) == Some(period))
        })
        .and_then(|entry| entry.meeting.as_ref())
    else {
        return Ok(Vec::new());
    };
    Ok(meeting_events(opening, meeting)?
        .iter()
        .map(CausalEvent::event_id)
        .collect())
}

/// The body of a decision a meeting event names and no organizer receipt's
/// act named: the accepted order that decided the meeting, the standing-work
/// receipt that decided it when no order was accepted, or a household's own
/// decision on its invitation or membership. `None` when the period holds no
/// such decision, which the caller refuses.
fn meeting_decision(
    commitment: Option<&OrganizerCommitment>,
    entries: &OrganizerPeriodJournalEntries,
    meeting: &OrganizerMeetingReceipt,
    digest: [u8; 32],
) -> Result<Option<EventDecision>, PeriodEventsError> {
    if let Some(order) = commitment.filter(|accepted| accepted.commitment_id == digest) {
        return EventDecision::from_body(digest, DecisionKind::OrganizerCommitment, order)
            .map(Some);
    }
    if let Some(receipt) = entries
        .receipts
        .iter()
        .find(|receipt| receipt.receipt_id == digest)
    {
        return EventDecision::from_body(digest, DecisionKind::OrganizerStandingWork, receipt)
            .map(Some);
    }
    meeting
        .membership
        .iter()
        .find(|row| row.decision_receipt == digest)
        .map(|row| EventDecision::from_body(digest, DecisionKind::OrganizationMembership, row))
        .transpose()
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
