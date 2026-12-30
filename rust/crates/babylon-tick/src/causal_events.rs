//! The causal events of one material period (ADR340), written from the
//! receipts the period's actors left in the successor register.
//!
//! The organizer is wired: each receipt of the period is an act and its
//! outcome, and the organization's monthly meeting follows them with its
//! sitting, its answers, the membership changes, the liberal acts it
//! recognized and the split pressures it named. The pay fight is wired: what
//! the weighings of the close decided are outcomes of the organization's call,
//! whichever period it was put in. City PD is wired in `city_pd_period_events`:
//! its visit and its detention are filed in the period they resolve in, caused
//! by the decision of the period before, and the State's tree adoption in the
//! period it is decided. The county's government is wired: its count and its seating of the
//! winners follow the county's debt, each citing the count. The employers' steps of pay are wired
//! (`pay_step_events`): each cut or raise at a workplace of the organization's county is the
//! business's own act, and they close the period.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use babylon_material_circuit::{
    CircuitAccounting, Employer, Employers, PayStepReceipt, PublicDebtTerms, SiteId, Stoppage,
    UnitId,
};
use babylon_practice_contract::{
    ActEvents, CausalEvent, CountyGovernmentTerms, DecisionKind, EarlierEvent, EventActor,
    EventCause, EventCost, EventDecision, EventError, EventId, EventKind, EventTarget,
    OrganizerActParties, OrganizerChoice, OrganizerCommitment, OrganizerConfig, OrganizerError,
    OrganizerMeetingReceipt, OrganizerOutcome, OrganizerPeriodJournal,
    OrganizerPeriodJournalEntries, OrganizerReceipt, OrganizerStrikeTerms, PeriodEvents,
    PeriodEventsError, StateForces, EMPLOYER_GAVE_WAY, EMPLOYER_REFUSED,
};

use crate::company_graph;
use crate::material_world::{MaterialWorldRegister, PayFightOutcomes};
use crate::pay_step_events;
use crate::workplace_events::WorkplaceChanges;

/// What a close decided about pay, and about which workplaces run.
#[derive(Clone, Copy, Debug, Default)]
pub struct ClosedPay<'a> {
    /// What the pay fight's weighings of the close decided, where the world weighs it.
    pub fight: Option<&'a PayFightOutcomes>,
    /// Each employer's step of pay at the close.
    pub steps: &'a [PayStepReceipt],
    /// The workplaces the close closed or opened again.
    pub workplaces: Option<&'a WorkplaceChanges>,
    /// The scenario that names the companies: each one's id comes from its node there.
    pub scope: &'a str,
}

/// The events of the period `next` closed, in append order, and the bodies of
/// the decisions they name.
///
/// `opening` is the register the period opened from, `forces` the state and
/// federal forces whose paid time the State's tree reads (ADR347 C.2),
/// `commitment` the organizer order accepted for the period, if any, and
/// `pay` what the close decided about pay.
/// The organizer's events come first, then its organization's meeting, whose
/// receipt stores the ordinals that follow them, then the support that meeting
/// paid for detained members, then City PD's, then the county's debt and its
/// government's, then the pay fight's, then the steps of pay at the workplaces of the organization's
/// county and the ones closed or opened again there. A step elsewhere is no event: a close of the country moves pay at thousands of workplaces, and
/// the successor holds each one's new rate.
///
/// A meeting's answer names the liberal act the meeting before recorded, and a
/// join names the sitting that invited the household. Those events closed one
/// period earlier, so the record is told of the events of the meeting receipt
/// `opening` holds for the period before, beside the pay fight's earlier call.
///
/// # Errors
///
/// Returns the [`PeriodEventsError`] of the first event or decision body the
/// record refuses, [`PeriodEventsError::UnrecordedDecision`] when a
/// receipt names an order that is neither `commitment` nor an aid gift
/// pending at the opening, or a meeting event names a decision the period
/// does not hold, so that no event cites a decision with no body, and
/// [`EventError::OutcomeWithoutEventCause`] when the pay fight decided
/// something and the journal holds no act that put a call. A meeting
/// receipt that does not follow the organizer receipts' events is refused as
/// [`EventError::OutOfOrder`], and one its register's config cannot turn into
/// events as [`EventError::InputMismatch`].
pub fn material_period_events(
    opening: &MaterialWorldRegister,
    next: &MaterialWorldRegister,
    forces: &StateForces,
    commitment: Option<&OrganizerCommitment>,
    pay: ClosedPay<'_>,
) -> Result<PeriodEvents, PeriodEventsError> {
    material_period_events_with_debt(opening, next, forces, commitment, pay, None, None)
}

/// [`material_period_events`] in a world whose catalog carries public debt `terms` (ADR362): the county's
/// payment at a short opening, its skip and unpaid force, and its choice of order follow City PD's events.
/// Under the Commission's `government` terms (ADR364) the incumbents' filing acts are filed with the
/// county's government's events.
///
/// # Errors
///
/// As [`material_period_events`].
pub fn material_period_events_with_debt(
    opening: &MaterialWorldRegister,
    next: &MaterialWorldRegister,
    forces: &StateForces,
    commitment: Option<&OrganizerCommitment>,
    pay: ClosedPay<'_>,
    terms: Option<&PublicDebtTerms>,
    government: Option<&CountyGovernmentTerms>,
) -> Result<PeriodEvents, PeriodEventsError> {
    let period = next.completed_tick();
    let mut events = Vec::new();
    let mut decisions = BTreeMap::new();
    let mut ordinal = 0_u32;
    for (receipt, act) in organizer_acts(next, period)? {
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
    let mut earlier = earlier_meeting_events(opening, period)?;
    push_meeting_events(next, commitment, &mut events, &mut decisions, &mut ordinal)?;
    // The support the organization's meeting paid cites the detention's outcome (ADR344 R1).
    let support =
        crate::city_pd_period_events::organization_support_events(opening, next, ordinal)?;
    earlier.extend(support.earlier);
    for event in support.events {
        push(&mut events, &mut ordinal, event)?;
    }
    // City PD's acts of the period follow the organization's (ADR344).
    let city_pd =
        crate::city_pd_period_events::city_pd_period_events(opening, next, forces, ordinal)?;
    earlier.extend(city_pd.earlier);
    for decision in city_pd.decisions {
        decisions.insert(decision.digest, decision);
    }
    for event in city_pd.events {
        push(&mut events, &mut ordinal, event)?;
    }
    if let Some(terms) = terms {
        let county = crate::county_debt_period_events::county_debt_period_events(
            opening, next, terms, ordinal,
        )?;
        for decision in county.decisions {
            decisions.insert(decision.digest, decision);
        }
        for event in county.events {
            push(&mut events, &mut ordinal, event)?;
        }
    }
    // The year's vote of its budget follows (ADR331 G8).
    if let Some((event, decision)) =
        crate::county_budget_period_events::county_budget_period_event(opening, next, ordinal)?
    {
        decisions.insert(decision.digest, decision);
        push(&mut events, &mut ordinal, event)?;
    }
    // The county's government follows its debt (ADR364): a seating, the nominees' news, the
    // incumbents' filing, a primary or a count.
    if let Some(county) = next.county_review() {
        let government = crate::material_world::county_government::government_events(
            opening
                .county_review()
                .and_then(|county| county.state().government.as_ref()),
            county.state().government.as_ref(),
            government,
            period,
            county.config().actor_id,
            ordinal,
        )?;
        for decision in government.decisions {
            decisions.insert(decision.digest, decision);
        }
        for event in government.events {
            push(&mut events, &mut ordinal, event)?;
        }
        // The county's law follows its seats (ADR364, design D.3): the motion the period moved, the
        // roll call it took, and each row in its first period.
        let moved = organizer_acts(next, period)?
            .into_iter()
            .find(|(receipt, _)| receipt.outcome == OrganizerOutcome::BillMoved)
            .map(|(_, act)| act.act.event_id());
        let law = crate::material_world::county_law::law_events(
            county.state().government.as_ref(),
            period,
            county.config().actor_id,
            ordinal,
            moved,
        )?;
        for decision in law.decisions {
            decisions.insert(decision.digest, decision);
        }
        for event in law.events {
            push(&mut events, &mut ordinal, event)?;
        }
    }
    // The landlords' acts (ADR430): whom they filed on and put out, and how the tenants' strikes ended.
    push_homes(opening, next, &mut events, &mut decisions, &mut ordinal)?;
    earlier.extend(push_pay_events(
        opening,
        next,
        pay,
        &mut events,
        &mut ordinal,
    )?);
    PeriodEvents::try_new_citing(period, earlier, events, decisions.into_values().collect())
}

/// Appends what the close decided about pay: the pay fight's outcomes, then the steps of pay at the
/// workplaces of the organization's county, then the ones closed or opened again there. Returns the call an outcome cites, where it was put in an
/// earlier period.
fn push_pay_events(
    opening: &MaterialWorldRegister,
    next: &MaterialWorldRegister,
    pay: ClosedPay<'_>,
    events: &mut Vec<CausalEvent>,
    ordinal: &mut u32,
) -> Result<Option<EarlierEvent>, PeriodEventsError> {
    let period = next.completed_tick();
    let mut earlier = None;
    if let Some(outcomes) = pay.fight.filter(|outcomes| !outcomes.is_empty()) {
        // A call withdrawn in the period still stood when its people were out.
        let called = outcomes
            .called_period
            .or_else(|| {
                let call = opening.organizer_state()?.strike_call?;
                Some(call.called_period)
            })
            .ok_or(EventError::OutcomeWithoutEventCause)?;
        let call = strike_called_act(next, called)?.ok_or(EventError::OutcomeWithoutEventCause)?;
        if called != period {
            earlier = Some(EarlierEvent {
                id: call,
                period: called,
            });
        }
        for event in pay_fight_events(outcomes, call, pay.scope, period, *ordinal)? {
            push(events, ordinal, event)?;
        }
    }
    let county: BTreeSet<_> = next
        .organizer_config()
        .into_iter()
        .flat_map(crate::material_world::county_places)
        .collect();
    let employers = match &next.state().accounting {
        CircuitAccounting::Monetary(economy) => Employers::of(economy),
        CircuitAccounting::PhysicalControl => Employers::default(),
    };
    for step in pay
        .steps
        .iter()
        .filter(|step| county.contains(&(step.site_id, step.unit_id)))
    {
        let ActEvents { act, outcome } = pay_step_events::pay_step_events(
            step,
            employer(pay.scope, employers.at(step.site_id))?,
            *ordinal,
        )?;
        push(events, ordinal, act)?;
        if let Some(outcome) = outcome {
            push(events, ordinal, outcome)?;
        }
    }
    if let Some(changes) = pay.workplaces {
        for event in changes.events(
            &county,
            |site| employer(pay.scope, employers.at(site)),
            period,
            *ordinal,
        )? {
            push(events, ordinal, event)?;
        }
    }
    Ok(earlier)
}

/// The pay fight's outcomes of the close of `period` (ADR323), each caused by
/// `call`, the event of the act that put the organization's call.
///
/// The events take `ordinal` onward in the weighings' own order: the act of each
/// employer that gave way (PF7) with the rate order it wrote, by workplace and
/// unit; the act of each that refused, in the same order; each call that ended as won (PF11), caused also by its employer giving way;
/// then each household's decision for the next period (PF5), by workplace,
/// unit and household.
///
/// # Errors
///
/// Returns [`EventError::InputMismatch`] for an employer that answered at
/// another close or has no id in `scope`, a decision for a period other than the next, or a call
/// ended where no employer gave way, and [`EventError::Arithmetic`] when the
/// ordinals run out.
pub fn pay_fight_events(
    outcomes: &PayFightOutcomes,
    call: EventId,
    scope: &str,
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
        let event = employer_answer(
            employer(scope, row.employer)?,
            (row.site_id, row.unit_id),
            call,
            vec![
                format!("{EMPLOYER_GAVE_WAY}/{place}"),
                format!("pay-fight/RateOrder/{place}/{}", row.rate.micro_units()),
            ],
            (period, following(ordinal, events.len())?),
        );
        gave_way_events.insert((row.site_id, row.unit_id), event.event_id());
        events.push(event);
    }
    let mut refused: Vec<_> = outcomes.refused.iter().collect();
    refused.sort_by_key(|row| (row.site_id, row.unit_id));
    for row in refused {
        if row.period != period {
            return Err(EventError::InputMismatch);
        }
        events.push(employer_answer(
            employer(scope, row.employer)?,
            (row.site_id, row.unit_id),
            call,
            vec![format!(
                "{EMPLOYER_REFUSED}/{}/{}/{}",
                place_name(row.site_id, row.unit_id),
                row.count.micro_units(),
                row.year_of_ask.micro_units()
            )],
            (period, following(ordinal, events.len())?),
        ));
    }
    for ended in &outcomes.ended {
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
    decisions.sort_by_key(|row| (row.site_id, row.unit_id, row.household, row.members));
    for row in decisions {
        if row.period != next_period {
            return Err(EventError::InputMismatch);
        }
        let decided = match row.stoppage {
            Stoppage::Stops => "Stops",
            Stoppage::Works => "Works",
        };
        // A member share decides apart from the rest of its group (ADR348 R6): its write names its households.
        let share = row
            .members
            .map_or_else(String::new, |households| format!("/members/{households}"));
        events.push(outcome(
            vec![EventCause::Event(call)],
            vec![format!(
                "pay-fight/{decided}/{}/{}{share}",
                place_name(row.site_id, row.unit_id),
                hex(row.household.as_bytes())
            )],
            period,
            following(ordinal, events.len())?,
        ));
    }
    Ok(events)
}

/// The actor that answers for a workplace in `scope`.
fn employer(scope: &str, employer: Employer) -> Result<EventActor, EventError> {
    company_graph::employer_actor(scope, employer).ok_or(EventError::InputMismatch)
}

/// An employer's answer to `call`, an act done to the workplace struck, filed at the period and
/// ordinal `at`.
fn employer_answer(
    actor: EventActor,
    (site, unit): (SiteId, UnitId),
    call: EventId,
    writes: Vec<String>,
    (period, ordinal): (u64, u32),
) -> CausalEvent {
    CausalEvent {
        kind: EventKind::Act,
        actor: Some(actor),
        cell: None,
        practice: None,
        target: Some(EventTarget::Workplace {
            site_id: site.as_bytes(),
            unit_id: unit.as_bytes(),
        }),
        site: None,
        causes: vec![EventCause::Event(call)],
        draws: vec![],
        writes,
        cost: EventCost::default(),
        period,
        ordinal,
    }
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
    register: &MaterialWorldRegister,
    period: u64,
) -> Result<Vec<(&OrganizerReceipt, ActEvents)>, EventError> {
    let Some(journal) = register.organizer_journal() else {
        return Ok(Vec::new());
    };
    let config = register
        .organizer_config()
        .ok_or(EventError::InputMismatch)?;
    let entries = journal.periods.iter().find(|entry| entry.period == period);
    let receipts = entries.map_or(&[][..], |entry| entry.receipts.as_slice());
    let parties = OrganizerActParties {
        config,
        standing_call: latest_call(config, journal, period),
        city_pd: register.city_pd().map(|pd| pd.config.actor_id),
        county_administration: register
            .county_review()
            .map(|county| county.config().actor_id),
    };
    // The period's doctrine payment (PER-409) and filing fee are the money their acts cost.
    let mut acts = Vec::with_capacity(receipts.len());
    let mut ordinal = 0_u32;
    for receipt in receipts {
        let digest = receipt.commitment_id.unwrap_or(receipt.receipt_id);
        let act = babylon_practice_contract::organizer_receipt_events(
            receipt, entries, &parties, digest, ordinal,
        )?;
        let last = act.outcome.as_ref().map_or(ordinal, |event| event.ordinal);
        ordinal = last.checked_add(1).ok_or(EventError::Arithmetic)?;
        acts.push((receipt, act));
    }
    Ok(acts)
}

/// The workplace of the last call the organization put before `period`: the call a withdrawal in
/// `period` takes back, and with it every call of the same strike (ADR506).
fn latest_call(
    config: &OrganizerConfig,
    journal: &OrganizerPeriodJournal,
    period: u64,
) -> Option<OrganizerStrikeTerms> {
    journal
        .periods
        .iter()
        .rev()
        .filter(|entry| entry.period < period)
        .flat_map(|entry| &entry.receipts)
        .find_map(|receipt| match receipt.choice {
            OrganizerChoice::CallStrike { workplace, .. }
                if receipt.outcome == OrganizerOutcome::StrikeCalled =>
            {
                babylon_practice_contract::workplace_of(config, workplace)
            }
            _ => None,
        })
}

/// How many events the organizer's receipts of `period` are, an act and its outcome each: the
/// ordinal of the first event that follows them.
pub(crate) fn organizer_event_count(
    journal: Option<&OrganizerPeriodJournal>,
    period: u64,
) -> Result<u32, EventError> {
    journal
        .and_then(|journal| journal.periods.iter().find(|entry| entry.period == period))
        .map_or(0, |entry| entry.receipts.len())
        .checked_mul(2)
        .and_then(|count| u32::try_from(count).ok())
        .ok_or(EventError::Arithmetic)
}

/// The event of the act that put the organization's call in `called`, if the
/// journal holds it.
pub(crate) fn strike_called_act(
    register: &MaterialWorldRegister,
    called: u64,
) -> Result<Option<EventId>, EventError> {
    Ok(organizer_acts(register, called)?
        .into_iter()
        .find(|(receipt, _)| receipt.outcome == OrganizerOutcome::StrikeCalled)
        .map(|(_, act)| act.act.event_id()))
}

/// The landlords' acts of the period, with the decisions they name (ADR430).
fn push_homes(
    opening: &MaterialWorldRegister,
    next: &MaterialWorldRegister,
    events: &mut Vec<CausalEvent>,
    decisions: &mut BTreeMap<[u8; 32], EventDecision>,
    ordinal: &mut u32,
) -> Result<(), PeriodEventsError> {
    let homes = crate::homes_period_events::homes_period_events(opening, next, *ordinal)?;
    for decision in homes.decisions {
        decisions.insert(decision.digest, decision);
    }
    for event in homes.events {
        push(events, ordinal, event)?;
    }
    Ok(())
}

/// Append the events of the meeting `next` holds for the period it closed, if
/// any, and the bodies of the decisions they name that `decisions` lacks.
///
/// The meeting's ordinals are stored in its receipt, so its events must come
/// directly after the organizer receipts' events, at `ordinal`.
fn push_meeting_events(
    next: &MaterialWorldRegister,
    commitment: Option<&OrganizerCommitment>,
    events: &mut Vec<CausalEvent>,
    decisions: &mut BTreeMap<[u8; 32], EventDecision>,
    ordinal: &mut u32,
) -> Result<(), PeriodEventsError> {
    let period = next.completed_tick();
    let Some((entries, meeting)) = next
        .organizer_journal()
        .and_then(|journal| journal.periods.iter().find(|entry| entry.period == period))
        .and_then(|entry| entry.meeting.as_ref().map(|meeting| (entry, meeting)))
    else {
        return Ok(());
    };
    if meeting.first_ordinal != *ordinal {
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
        push(events, ordinal, event)?;
    }
    Ok(())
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

/// The events of the meeting `opening` holds for the period
/// before `period`: the only events of an earlier period a meeting's events
/// name. Empty when the opening holds no such meeting.
fn earlier_meeting_events(
    opening: &MaterialWorldRegister,
    period: u64,
) -> Result<Vec<EarlierEvent>, EventError> {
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
        .map(|event| EarlierEvent {
            id: event.event_id(),
            period: event.period,
        })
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
