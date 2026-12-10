//! The causal events of one material period (ADR340), written from the
//! receipts the period's actors left in the successor register.
//!
//! The organizer is wired: each receipt of the period is an act and its
//! outcome. The pay fight is wired: what the weighings of the close decided
//! are outcomes of the organization's call, whichever period it was put in.
//! City PD is wired in `city_pd_period_events`: its visit and its detention
//! are filed in the period they resolve in, caused by the decision of the
//! period before, and the State's tree adoption in the period it is decided.
//! Pay steps come with their own adapter.

use std::collections::BTreeMap;
use std::fmt::Write;

use babylon_material_circuit::{Employer, SiteId, Stoppage, UnitId};
use babylon_practice_contract::{
    ActEvents, CausalEvent, DecisionKind, EarlierEvent, EventCause, EventCost, EventDecision,
    EventError, EventId, EventKind, OrganizerCommitment, OrganizerOutcome, OrganizerPeriodJournal,
    OrganizerReceipt, PeriodEvents, PeriodEventsError,
};

use crate::material_world::{MaterialWorldRegister, PayFightOutcomes};

/// The events of the period `next` closed, in append order, and the bodies of
/// the decisions they name.
///
/// `opening` is the register the period opened from, `commitment` the
/// organizer order accepted for the period, if any, and `pay_fight` what the
/// pay fight's weighings of the close decided, where the world weighs it.
/// The organizer's events come first, then the support its meeting paid for
/// detained members, then City PD's, then the pay fight's.
///
/// # Errors
///
/// Returns the [`PeriodEventsError`] of the first event or decision body the
/// record refuses, [`PeriodEventsError::UnrecordedDecision`] when a
/// receipt names an order that is neither `commitment` nor an aid gift
/// pending at the opening, so that no act cites a decision with no body, and
/// [`EventError::OutcomeWithoutEventCause`] when the pay fight decided
/// something and the journal holds no act that put a call.
pub fn material_period_events(
    opening: &MaterialWorldRegister,
    next: &MaterialWorldRegister,
    commitment: Option<&OrganizerCommitment>,
    pay_fight: Option<&PayFightOutcomes>,
) -> Result<PeriodEvents, PeriodEventsError> {
    let period = next.completed_tick();
    let mut events = Vec::new();
    let mut decisions = BTreeMap::new();
    let mut ordinal = 0_u32;
    for (receipt, act) in organizer_acts(next.organizer_journal(), period)? {
        // A receipt of standing work no order named is its own decision.
        let digest = receipt.commitment_id.unwrap_or(receipt.receipt_id);
        let decision = organizer_decision(opening, commitment, receipt)?
            .ok_or(PeriodEventsError::UnrecordedDecision(digest))?;
        decisions.insert(decision.digest, decision);
        push(&mut events, &mut ordinal, act.act)?;
        if let Some(outcome) = act.outcome {
            push(&mut events, &mut ordinal, outcome)?;
        }
    }
    // Every source of earlier causes adds to one list, cited once at the end.
    let mut earlier = Vec::new();
    // The support the organization's meeting paid cites the detention's outcome (ADR344 R1).
    let support =
        crate::city_pd_period_events::organization_support_events(opening, next, ordinal)?;
    earlier.extend(support.earlier);
    for event in support.events {
        push(&mut events, &mut ordinal, event)?;
    }
    // City PD's acts of the period follow the organization's (ADR344).
    let city_pd = crate::city_pd_period_events::city_pd_period_events(opening, next, ordinal)?;
    for decision in city_pd.decisions {
        decisions.insert(decision.digest, decision);
    }
    for event in city_pd.events {
        push(&mut events, &mut ordinal, event)?;
    }
    if let Some(outcomes) = pay_fight.filter(|outcomes| !outcomes.is_empty()) {
        // A call withdrawn in the period still stood when its people were out.
        let called = outcomes
            .called_period
            .or_else(|| {
                let call = opening.organizer_state()?.strike_call?;
                Some(call.called_period)
            })
            .ok_or(EventError::OutcomeWithoutEventCause)?;
        let call = strike_called_act(next.organizer_journal(), called)?
            .ok_or(EventError::OutcomeWithoutEventCause)?;
        if called != period {
            earlier.push(EarlierEvent {
                id: call,
                period: called,
            });
        }
        for event in pay_fight_events(outcomes, call, period, ordinal)? {
            push(&mut events, &mut ordinal, event)?;
        }
    }
    PeriodEvents::try_new_citing(period, earlier, events, decisions.into_values().collect())
}

/// The pay fight's outcomes of the close of `period` (ADR323), each caused by
/// `call`, the event of the act that put the organization's call.
///
/// The events take `ordinal` onward in the weighings' own order: each employer
/// that gave way (PF7) with the rate order it wrote, by workplace and unit;
/// the call that ended as won (PF11), caused also by its employer giving way;
/// then each household's decision for the next period (PF5), by workplace,
/// unit and household.
///
/// # Errors
///
/// Returns [`EventError::InputMismatch`] for an employer that gave way at
/// another close, a decision for a period other than the next, or a call
/// ended where no employer gave way, and [`EventError::Arithmetic`] when the
/// ordinals run out.
pub fn pay_fight_events(
    outcomes: &PayFightOutcomes,
    call: EventId,
    period: u64,
    ordinal: u32,
) -> Result<Vec<CausalEvent>, EventError> {
    let next_period = period.checked_add(1).ok_or(EventError::Arithmetic)?;
    let mut events: Vec<CausalEvent> = Vec::new();
    let mut gave_way_events = BTreeMap::new();
    let mut gave_way: Vec<_> = outcomes.gave_way.iter().collect();
    gave_way.sort_by_key(|row| (row.site_id, row.unit_id));
    for row in gave_way {
        if row.period != period {
            return Err(EventError::InputMismatch);
        }
        let place = place_name(row.site_id, row.unit_id);
        let employer = match row.employer {
            Employer::Company(company) => format!("Company/{}", hex(company.as_bytes())),
            Employer::Owners(_) => "Owners".to_owned(),
        };
        let event = outcome(
            vec![EventCause::Event(call)],
            vec![
                format!("pay-fight/GaveWay/{place}/{employer}"),
                format!("pay-fight/RateOrder/{place}/{}", row.rate.micro_units()),
            ],
            period,
            following(ordinal, events.len())?,
        );
        gave_way_events.insert((row.site_id, row.unit_id), event.event_id());
        events.push(event);
    }
    if let Some(ended) = outcomes.ended {
        let won = gave_way_events
            .get(&(ended.site_id, ended.unit_id))
            .ok_or(EventError::InputMismatch)?;
        events.push(outcome(
            vec![EventCause::Event(call), EventCause::Event(*won)],
            vec![format!(
                "pay-fight/CallEnded/{}",
                place_name(ended.site_id, ended.unit_id)
            )],
            period,
            following(ordinal, events.len())?,
        ));
    }
    let mut decisions: Vec<_> = outcomes.decisions.iter().collect();
    decisions.sort_by_key(|row| (row.site_id, row.unit_id, row.household));
    for row in decisions {
        if row.period != next_period {
            return Err(EventError::InputMismatch);
        }
        let decided = match row.stoppage {
            Stoppage::Stops => "Stops",
            Stoppage::Works => "Works",
        };
        events.push(outcome(
            vec![EventCause::Event(call)],
            vec![format!(
                "pay-fight/{decided}/{}/{}",
                place_name(row.site_id, row.unit_id),
                hex(row.household.as_bytes())
            )],
            period,
            following(ordinal, events.len())?,
        ));
    }
    Ok(events)
}

/// What the engine wrote, with no actor, cost or act field.
fn outcome(causes: Vec<EventCause>, writes: Vec<String>, period: u64, ordinal: u32) -> CausalEvent {
    CausalEvent {
        kind: EventKind::Outcome,
        actor: None,
        cell: None,
        practice: None,
        target: None,
        site: None,
        causes,
        draws: vec![],
        writes,
        cost: EventCost::default(),
        period,
        ordinal,
    }
}

/// The ordinal `count` places after `first`.
fn following(first: u32, count: usize) -> Result<u32, EventError> {
    u32::try_from(count)
        .ok()
        .and_then(|count| first.checked_add(count))
        .ok_or(EventError::Arithmetic)
}

fn place_name(site: SiteId, unit: UnitId) -> String {
    format!("{}/{}", hex(site.as_bytes()), hex(unit.as_bytes()))
}

fn hex(bytes: [u8; 32]) -> String {
    let mut out = String::with_capacity(64);
    for byte in bytes {
        // Writing to a `String` never fails.
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Each organizer receipt of `period` with its act and outcome, in journal
/// order from ordinal zero: the organizer's events lead every period, so the
/// same journal gives the same events in whichever period it is read.
fn organizer_acts(
    journal: Option<&OrganizerPeriodJournal>,
    period: u64,
) -> Result<Vec<(&OrganizerReceipt, ActEvents)>, EventError> {
    let receipts = journal
        .and_then(|journal| journal.periods.iter().find(|entry| entry.period == period))
        .map_or(&[][..], |entry| entry.receipts.as_slice());
    let mut acts = Vec::with_capacity(receipts.len());
    let mut ordinal = 0_u32;
    for receipt in receipts {
        let digest = receipt.commitment_id.unwrap_or(receipt.receipt_id);
        let act = babylon_practice_contract::organizer_receipt_events(receipt, digest, ordinal)?;
        let last = act.outcome.as_ref().map_or(ordinal, |event| event.ordinal);
        ordinal = last.checked_add(1).ok_or(EventError::Arithmetic)?;
        acts.push((receipt, act));
    }
    Ok(acts)
}

/// The event of the act that put the organization's call in `called`, if the
/// journal holds it.
/// How many events the organizer's receipts of `period` are: the ordinal of
/// the first event that follows them.
pub(crate) fn organizer_event_count(
    journal: Option<&OrganizerPeriodJournal>,
    period: u64,
) -> Result<u32, EventError> {
    match organizer_acts(journal, period)?.last() {
        Some((_, act)) => act
            .outcome
            .as_ref()
            .map_or(act.act.ordinal, |event| event.ordinal)
            .checked_add(1)
            .ok_or(EventError::Arithmetic),
        None => Ok(0),
    }
}

fn strike_called_act(
    journal: Option<&OrganizerPeriodJournal>,
    called: u64,
) -> Result<Option<EventId>, EventError> {
    Ok(organizer_acts(journal, called)?
        .into_iter()
        .find(|(receipt, _)| receipt.outcome == OrganizerOutcome::StrikeCalled)
        .map(|(_, act)| act.act.event_id()))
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
