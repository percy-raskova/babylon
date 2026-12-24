//! City PD's causal events of one material period (ADR340, ADR344).
//!
//! City PD decides at the close of one period and the act resolves in the
//! next. Its act and outcome are filed in the period they resolve in, and the
//! act's cause is the digest of the decision of the period before. The State's
//! tree adoption is decided and takes effect at one close, so it is filed in
//! that period.
//!
//! The body of a detention's decision is the pending detention as City PD
//! decided it, then the odds of the length its resolution drew and the length
//! drawn (ADR340 D4), for god mode to show.
//!
//! Once the state force and the federal force weigh members (ADR347 C.4), each
//! detention they decided is filed after City PD's, in force order, with the
//! force as the act's actor, the node that opened its act as its practice and
//! a `force_decision` body: City PD's body with the force (C.8). Each
//! detention that began keeps the identity of its own outcome.
//!
//! A case City PD opens from a stoppage is filed in the period it opens, after
//! the detention and before the adoption: its act and its outcome. The act's
//! causes are the organization's act that put the call, an earlier event when
//! the call was put in an earlier period, and City PD's decision.
//!
//! The organization's support act is filed in the period of the meeting that
//! paid it, before City PD's own events. Its cause is the detention's outcome,
//! an event of the period before, which the period's record cites as an
//! earlier event. City PD keeps that outcome's identity on the detention it
//! holds, written when the detention began.

use babylon_practice_contract::{
    CausalEvent, CityPdCaseSource, CityPdDecision, DecisionKind, DetentionAnswer,
    DetentionDecisionBody, DetentionDraw, DetentionPayment, EarlierEvent, EventCost, EventDecision,
    EventError, EventId, EventTarget, ForceDecisionBody, ForceKind, HeldDetention, OrganizerConfig,
    OrganizerError, OrganizerMeetingReceipt, OrganizerPeriodJournal, PendingDetention,
    PeriodEventsError, StateAdoptionDecision, StateForces, StateTreeDecisionBasis, TreeNodeId,
};

use crate::material_world::city_pd_detention;
use crate::material_world::state_tree_turn;
use crate::material_world::{CityPdRegister, MaterialWorldRegister};

/// City PD's events of one period and the bodies of the decisions they name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CityPdPeriodEvents {
    /// The events, with consecutive ordinals from the one given.
    pub events: Vec<CausalEvent>,
    pub decisions: Vec<EventDecision>,
    /// The events of earlier periods the events name as their causes: the act that put a
    /// call City PD opened a case from in a later period.
    pub earlier: Vec<EarlierEvent>,
}

fn next_ordinal(first: u32, events: &[CausalEvent]) -> Result<u32, EventError> {
    u32::try_from(events.len())
        .ok()
        .and_then(|count| first.checked_add(count))
        .ok_or(EventError::Arithmetic)
}

/// The organization's support acts of one period and the earlier events they cite.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SupportEvents {
    /// The acts, with consecutive ordinals from the one given.
    pub events: Vec<CausalEvent>,
    /// The detention outcomes of earlier periods the acts name as their causes.
    pub earlier: Vec<EarlierEvent>,
}

/// The organization's meeting receipt of `period`, if it met.
fn meeting_of(
    journal: Option<&OrganizerPeriodJournal>,
    period: u64,
) -> Option<&OrganizerMeetingReceipt> {
    journal?
        .periods
        .iter()
        .find(|entry| entry.period == period)?
        .meeting
        .as_ref()
}

/// The support acts of the meeting of `period`, in the receipt's member order
/// with ordinals from `ordinal`.
///
/// `held` are the detentions City PD held as the period opened. Each act's
/// cause is the outcome event of the detention it answers, an event of the
/// period the detention began in.
///
/// # Errors
///
/// Returns [`EventError::InputMismatch`] when the meeting paid support for a
/// detention City PD does not hold or at another period, and
/// [`EventError::OutcomeWithoutEventCause`] when the detention's outcome was
/// never filed.
pub fn support_events(
    held: &[HeldDetention],
    meeting: Option<&OrganizerMeetingReceipt>,
    period: u64,
    ordinal: u32,
) -> Result<SupportEvents, EventError> {
    let mut filed = SupportEvents::default();
    for row in meeting.map_or(&[][..], |meeting| meeting.detentions.as_slice()) {
        if row.answer != DetentionAnswer::PaySupport {
            continue;
        }
        let answered = &row.item.detention;
        let outcome = held
            .iter()
            .find(|held| {
                held.detention.participant_id == answered.participant_id
                    && held.detention.from_period == answered.from_period
            })
            .ok_or(EventError::InputMismatch)?
            .outcome_event
            .ok_or(EventError::OutcomeWithoutEventCause)?;
        if row.item.meeting_period != period {
            return Err(EventError::InputMismatch);
        }
        let event = babylon_practice_contract::support_event(
            &row.item,
            row.answer,
            outcome,
            next_ordinal(ordinal, &filed.events)?,
        )
        .ok_or(EventError::InputMismatch)?;
        filed.events.push(event);
        filed.earlier.push(EarlierEvent {
            id: outcome,
            period: answered.from_period,
        });
    }
    Ok(filed)
}

/// The organization's support acts of the period `next` closed, with ordinals
/// from `ordinal`: those its meeting paid, each citing the detention's outcome.
///
/// # Errors
///
/// As [`support_events`].
pub fn organization_support_events(
    opening: &MaterialWorldRegister,
    next: &MaterialWorldRegister,
    ordinal: u32,
) -> Result<SupportEvents, EventError> {
    let held = opening
        .city_pd()
        .and_then(|pd| pd.detention.as_ref())
        .map_or(&[][..], |record| record.held.as_slice());
    let period = next.completed_tick();
    support_events(
        held,
        meeting_of(next.organizer_journal(), period),
        period,
        ordinal,
    )
}

/// The ordinal of City PD's first event of `period`: the events of the
/// organizer's receipts come first, then its organization's meeting, then the
/// support acts of that meeting (as `causal_events` files them).
fn first_ordinal(
    journal: Option<&OrganizerPeriodJournal>,
    config: Option<&OrganizerConfig>,
    period: u64,
) -> Result<u32, EventError> {
    let meeting = meeting_of(journal, period);
    let paid = meeting.map_or(0, |meeting| {
        meeting
            .detentions
            .iter()
            .filter(|row| row.answer == DetentionAnswer::PaySupport)
            .count()
    });
    let sitting = match meeting {
        Some(meeting) => {
            let config = config.ok_or(EventError::InputMismatch)?;
            babylon_practice_contract::organization_meeting_events(config, meeting)
                .map_err(|error| match error {
                    OrganizerError::Arithmetic => EventError::Arithmetic,
                    _ => EventError::InputMismatch,
                })?
                .len()
        }
        None => 0,
    };
    let organizer = crate::causal_events::organizer_event_count(journal, period)?;
    sitting
        .checked_add(paid)
        .and_then(|count| u32::try_from(count).ok())
        .and_then(|count| organizer.checked_add(count))
        .ok_or(EventError::Arithmetic)
}

/// The member and the identity of the outcome event that the record of `period` files for
/// each detention that began in it, in the order they are filed.
///
/// `before` is City PD's register as the period opened and `after` its
/// register once the period's visit and detention resolved; `journal` holds
/// the organizer's receipts and meeting of the period, and `config` the
/// organizer's terms its meeting's events are read with.
///
/// # Errors
///
/// As [`city_pd_period_events`].
pub(crate) fn detention_outcome_events(
    before: &CityPdRegister,
    after: &CityPdRegister,
    journal: Option<&OrganizerPeriodJournal>,
    config: Option<&OrganizerConfig>,
    period: u64,
) -> Result<Vec<([u8; 32], EventId)>, PeriodEventsError> {
    let ordinal = first_ordinal(journal, config, period)?;
    let mut filed = CityPdPeriodEvents::default();
    visit_events(before, after, config, period, ordinal, &mut filed)?;
    detention_events(before, after, period, ordinal, &mut filed)
}

/// City PD's events of the period `next` closed, with ordinals from `ordinal`.
///
/// In order: the visit decided the period before, as its act and outcome; each
/// detention a force decided the period before, City PD's first, as its act and
/// the outcome that records the drawn length; the cases opened from a stoppage;
/// then the tree node the State adopted at this close. `opening` is the
/// register the period opened from.
///
/// # Errors
///
/// Returns the [`PeriodEventsError`] of the first adapter that refuses its
/// inputs, and [`EventError::InputMismatch`] when the two registers do not
/// describe one City PD period.
pub fn city_pd_period_events(
    opening: &MaterialWorldRegister,
    next: &MaterialWorldRegister,
    forces: &StateForces,
    ordinal: u32,
) -> Result<CityPdPeriodEvents, PeriodEventsError> {
    let (Some(before), Some(after)) = (opening.city_pd(), next.city_pd()) else {
        return Ok(CityPdPeriodEvents::default());
    };
    let period = next.completed_tick();
    let mut filed = CityPdPeriodEvents::default();
    let config = next.organizer_config();
    visit_events(before, after, config, period, ordinal, &mut filed)?;
    let mut began = detention_events(before, after, period, ordinal, &mut filed)?;
    // Each detention the record holds names the outcome filed here, for the support act to cite.
    let mut kept: Vec<_> = after
        .detention
        .iter()
        .flat_map(|record| &record.held)
        .filter(|row| row.detention.from_period == period)
        .map(|row| (row.detention.participant_id, row.outcome_event))
        .collect();
    began.sort_unstable();
    kept.sort_unstable();
    if began
        .into_iter()
        .map(|(member, outcome)| (member, Some(outcome)))
        .ne(kept)
    {
        return Err(EventError::InputMismatch.into());
    }
    stoppage_case_events(before, after, next, ordinal, &mut filed)?;
    let paid = state_tree_turn::force_share(&after.config, next.state());
    adoption_events(before, after, paid, forces, period, ordinal, &mut filed)?;
    Ok(filed)
}

/// The cases City PD opened from a stoppage in the period `after` closed, in case order: each
/// as its act and its outcome, with the decision the act names.
///
/// # Errors
///
/// Returns [`EventError::OutcomeWithoutEventCause`] when the journal does not hold the act
/// that put the call, and the [`EventError`] of the contract's adapter.
fn stoppage_case_events(
    before: &CityPdRegister,
    after: &CityPdRegister,
    register: &MaterialWorldRegister,
    ordinal: u32,
    filed: &mut CityPdPeriodEvents,
) -> Result<(), PeriodEventsError> {
    let records = after
        .detention
        .as_ref()
        .map_or(&[][..], |record| record.records.as_slice());
    for case in &after.state.cases {
        if case.source_kind != CityPdCaseSource::ObservedStoppage
            || before
                .state
                .cases
                .iter()
                .any(|known| known.case_id == case.case_id)
        {
            continue;
        }
        let call = crate::causal_events::strike_called_act(register, case.observed_period)?
            .ok_or(EventError::OutcomeWithoutEventCause)?;
        let opened = babylon_practice_contract::stoppage_case_events(
            case,
            &babylon_practice_contract::stoppage_case_links(&after.state.cases, records, case),
            watched_workplace(register.organizer_config(), case.subject_id)?,
            call,
            next_ordinal(ordinal, &filed.events)?,
        )?;
        if case.observed_period != case.acquired_period {
            filed.earlier.push(EarlierEvent {
                id: call,
                period: case.observed_period,
            });
        }
        filed.decisions.push(opened.decision);
        filed.events.push(opened.events.act);
        filed.events.extend(opened.events.outcome);
    }
    Ok(())
}

/// The visit City PD decided the period before and paid for in `period`.
fn visit_events(
    before: &CityPdRegister,
    after: &CityPdRegister,
    config: Option<&OrganizerConfig>,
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
        watched_workplace(config, intent.subject_id)?,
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

/// The workplace a City PD case names by `subject_id`: the organization's own, the only one City PD
/// keeps cases on.
///
/// # Errors
///
/// Returns [`EventError::InputMismatch`] for the subject of no workplace the campaign knows.
fn watched_workplace(
    config: Option<&OrganizerConfig>,
    subject_id: u64,
) -> Result<EventTarget, EventError> {
    config
        .filter(|config| config.workplace_id == subject_id)
        .map(babylon_practice_contract::own_workplace_target)
        .ok_or(EventError::InputMismatch)
}

/// The detentions the forces decided the period before, which began in `period`: City PD's,
/// then each force's above it in force order. Returns the member and the outcome event of each.
fn detention_events(
    before: &CityPdRegister,
    after: &CityPdRegister,
    period: u64,
    ordinal: u32,
    filed: &mut CityPdPeriodEvents,
) -> Result<Vec<([u8; 32], EventId)>, PeriodEventsError> {
    let Some(record) = &before.detention else {
        return Ok(Vec::new());
    };
    let mut began = Vec::new();
    for (kind, pending) in city_pd_detention::pending_detentions(record) {
        began.push(force_detention_events(
            kind, pending, after, period, ordinal, filed,
        )?);
    }
    Ok(began)
}

/// The act and outcome of the detention `kind` decided as `pending`, which began in `period`,
/// with the body of its decision.
fn force_detention_events(
    kind: ForceKind,
    pending: &PendingDetention,
    after: &CityPdRegister,
    period: u64,
    ordinal: u32,
    filed: &mut CityPdPeriodEvents,
) -> Result<([u8; 32], EventId), PeriodEventsError> {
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
                    && row.detention.force_kind() == kind
            })
        })
        .ok_or(EventError::InputMismatch)?;
    let decision = pending
        .detention_decision()
        .map_err(|_| EventError::InputMismatch)?;
    let node = TreeNodeId::new(kind.detention_node()).map_err(|_| EventError::InputMismatch)?;
    let node = babylon_practice_contract::state_tree_catalog()
        .get(&node)
        .ok_or(EventError::InputMismatch)?
        .identity();
    // Support shortens the detention after it began; the outcome records it as it was drawn.
    let mut drawn = held.detention;
    drawn.supported_at = None;
    let length = DetentionDraw {
        periods: held.detention.periods,
        drawn: held.drawn,
    };
    let act = babylon_practice_contract::detention_events(
        &decision,
        &drawn,
        length,
        pending.decision.actor_id,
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
    // The body is the decision the force made, then the odds its resolution drew the length from.
    // The record names the decision with the period the detention began (#1223), whichever force
    // decided it.
    let odds = vec![babylon_practice_contract::force_detention_length_odds(
        kind, length,
    )];
    let named = babylon_practice_contract::detention_event_decision_digest(
        intent.ranking_digest,
        held.detention.from_period,
    );
    filed.decisions.push(match kind {
        ForceKind::CityPd => EventDecision::from_body(
            named,
            DecisionKind::CityPdDecision,
            &DetentionDecisionBody::new(pending, odds),
        )?,
        kind => EventDecision::from_body(
            named,
            DecisionKind::ForceDecision,
            &ForceDecisionBody::new(kind, pending, odds),
        )?,
    });
    let outcome = act
        .outcome
        .as_ref()
        .map(CausalEvent::event_id)
        .ok_or(EventError::InputMismatch)?;
    filed.events.push(act.act);
    filed.events.extend(act.outcome);
    Ok((held.detention.participant_id, outcome))
}

/// The tree node the State adopted at the close of `period`, if it adopted one. The act's
/// actor is the force that pays for the node, and its decision names that force when it is not
/// City PD (ADR347 C.2, E.1).
fn adoption_events(
    before: &CityPdRegister,
    after: &CityPdRegister,
    paid: Option<(i128, i128)>,
    forces: &StateForces,
    period: u64,
    ordinal: u32,
    filed: &mut CityPdPeriodEvents,
) -> Result<(), PeriodEventsError> {
    let Some(record) = &before.state_tree else {
        return Ok(());
    };
    // The turn read the cases and the file as City PD's resolution of the period left them.
    let turn = state_tree_turn::state_tree_turn_paid(
        &after.config,
        paid,
        forces,
        &after.state.cases,
        record,
        after.known_members(),
        &after.detained_before(period),
        period,
    )
    .map_err(|_| EventError::InputMismatch)?;
    let basis = StateTreeDecisionBasis {
        threat_now: &turn.threat,
        memory: &record.memory,
        payer: turn.payer,
        available: turn.available,
    };
    if matches!(turn.decision, StateAdoptionDecision::Hold(_)) {
        return Ok(());
    }
    // Only a force the campaign carries has paid time, so only a carried force adopts.
    let payer_actor = match turn.payer {
        ForceKind::CityPd => after.config.actor_id,
        payer => forces.get(payer).ok_or(EventError::InputMismatch)?.actor_id,
    };
    let Some(event) = babylon_practice_contract::state_adoption_events(
        &babylon_practice_contract::state_tree_catalog(),
        &turn.decision,
        payer_actor,
        basis,
        period,
        next_ordinal(ordinal, &filed.events)?,
    )?
    else {
        return Ok(());
    };
    filed.decisions.push(EventDecision::from_body(
        basis.digest(),
        DecisionKind::StateTreeDecision,
        &basis.body(),
    )?);
    filed.events.push(event);
    Ok(())
}
