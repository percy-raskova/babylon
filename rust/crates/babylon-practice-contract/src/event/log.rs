//! The ordered event record and the checks that keep it a causal DAG.

use std::collections::BTreeSet;
use std::fmt::{Display, Formatter, Result as FormatResult};

use super::{CausalEvent, EventCause, EventId, EventKind};

/// Why an event cannot join the record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventError {
    /// An act names no cause.
    ActWithoutCause,
    /// An outcome names no earlier event as a cause.
    OutcomeWithoutEventCause,
    /// A cause names an event not already in the record.
    UnknownCause(EventId),
    /// An event names the same cause twice.
    DuplicateCause(EventCause),
    /// The event's identity is already in the record. The identity covers the
    /// (period, ordinal) place, so an exact repeat is first refused as
    /// [`EventError::OutOfOrder`]; this guards the record against a digest
    /// collision.
    DuplicateEvent(EventId),
    /// The event's (period, ordinal) does not follow the previous event's.
    OutOfOrder,
    /// An act names no actor.
    ActWithoutActor,
    /// An act does not say to whom or what it is done.
    ActWithoutTarget,
    /// An outcome names an actor.
    OutcomeWithActor,
    /// An outcome carries a grid cell, a practice or a target, which only acts carry.
    OutcomeWithActFields,
    /// A grid cell's row or column is outside the 3x3.
    GridCellOutOfRange,
    /// A cost spends negative money.
    NegativeCost,
    /// An ordinal or other count overflowed.
    Arithmetic,
    /// An adapter's inputs do not describe the same act.
    InputMismatch,
}

impl Display for EventError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        write!(f, "causal event: {self:?}")
    }
}

impl std::error::Error for EventError {}

/// An ordered record of events in which every cause is strictly earlier.
///
/// Because [`EventLog::append`] admits an event only when each of its event
/// causes is already recorded, the record is acyclic by construction.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventLog {
    events: Vec<CausalEvent>,
    ids: BTreeSet<EventId>,
}

impl EventLog {
    /// An empty record.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            events: Vec::new(),
            ids: BTreeSet::new(),
        }
    }

    /// An empty continuation of a record that already holds `earlier`: its
    /// events may name those identities as causes. The caller answers for
    /// their being recorded before the first event appended here.
    #[must_use]
    pub fn continuing(earlier: impl IntoIterator<Item = EventId>) -> Self {
        Self {
            events: Vec::new(),
            ids: earlier.into_iter().collect(),
        }
    }

    /// Check one event against the record and append it.
    ///
    /// # Errors
    ///
    /// Returns the [`EventError`] for the first broken rule: a missing cause,
    /// an unknown or repeated cause, a repeated event, an order that does not
    /// strictly increase, an actor on the wrong kind, act fields on an
    /// outcome, a cell outside the 3x3 or a negative cost.
    pub fn append(&mut self, event: CausalEvent) -> Result<EventId, EventError> {
        validate_shape(&event)?;
        if let Some(previous) = self.events.last() {
            if (event.period, event.ordinal) <= (previous.period, previous.ordinal) {
                return Err(EventError::OutOfOrder);
            }
        }
        for cause in &event.causes {
            if let EventCause::Event(id) = cause {
                if !self.ids.contains(id) {
                    return Err(EventError::UnknownCause(*id));
                }
            }
        }
        let id = event.event_id();
        if !self.ids.insert(id) {
            return Err(EventError::DuplicateEvent(id));
        }
        self.events.push(event);
        Ok(id)
    }

    /// The recorded events in order.
    #[must_use]
    pub fn events(&self) -> &[CausalEvent] {
        &self.events
    }

    /// Whether the record holds the event or was told of it as an earlier
    /// period's.
    #[must_use]
    pub fn contains(&self, id: EventId) -> bool {
        self.ids.contains(&id)
    }

    /// The number of recorded events.
    #[must_use]
    pub fn len(&self) -> usize {
        self.events.len()
    }

    /// Whether the record is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }
}

/// Check a whole recorded sequence by the rules of [`EventLog::append`].
///
/// Every cause resolves to an earlier event, so the sequence has no cycle, and
/// every act names at least one cause (acceptance test T5).
///
/// # Errors
///
/// Returns the [`EventError`] for the first event that breaks a rule.
pub fn validate_event_dag(events: &[CausalEvent]) -> Result<(), EventError> {
    let mut log = EventLog::new();
    for event in events {
        log.append(event.clone())?;
    }
    Ok(())
}

/// Rules one event must meet whatever the record holds.
pub(crate) fn validate_shape(event: &CausalEvent) -> Result<(), EventError> {
    match event.kind {
        EventKind::Act => {
            if event.actor.is_none() {
                return Err(EventError::ActWithoutActor);
            }
            if event.target.is_none() {
                return Err(EventError::ActWithoutTarget);
            }
            if event.causes.is_empty() {
                return Err(EventError::ActWithoutCause);
            }
        }
        EventKind::Outcome => {
            if event.actor.is_some() {
                return Err(EventError::OutcomeWithActor);
            }
            if event.cell.is_some() || event.practice.is_some() || event.target.is_some() {
                return Err(EventError::OutcomeWithActFields);
            }
            if !event
                .causes
                .iter()
                .any(|cause| matches!(cause, EventCause::Event(_)))
            {
                return Err(EventError::OutcomeWithoutEventCause);
            }
        }
    }
    if event.cell.is_some_and(|cell| !cell.is_in_range()) {
        return Err(EventError::GridCellOutOfRange);
    }
    if event.cost.money_micros < 0 {
        return Err(EventError::NegativeCost);
    }
    let mut seen = BTreeSet::new();
    for cause in &event.causes {
        if !seen.insert(*cause) {
            return Err(EventError::DuplicateCause(*cause));
        }
    }
    Ok(())
}
