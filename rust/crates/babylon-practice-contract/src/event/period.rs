//! One period's events and the decision bodies their causes name, in the form
//! the period commit stores.
//!
//! A stored event keeps its canonical JSON exactly, so its identity reproduces
//! on read: [`decode_stored_event`] recomputes the identity from the stored
//! bytes and refuses any mismatch.

use std::collections::BTreeSet;
use std::fmt::{Display, Formatter, Result as FormatResult};
use std::str::FromStr;

use serde::de::IgnoredAny;
use serde::Serialize;

use super::{CausalEvent, EventCause, EventError, EventId, EventLog};

/// Why a period's events, a stored event or a decision body are refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeriodEventsError {
    /// The event log refuses an event.
    Event(EventError),
    /// An event closed in another period than the record's.
    PeriodMismatch,
    /// A decision body names a digest no event's cause names.
    UnnamedDecision([u8; 32]),
    /// Two decision bodies name the same digest.
    DuplicateDecision([u8; 32]),
    /// A decision body is not JSON.
    DecisionBody,
    /// A stored decision kind word is not one this build knows.
    UnknownDecisionKind,
    /// The stored bytes do not digest to the stored identity.
    IdMismatch,
    /// The stored bytes are not an event.
    Malformed,
    /// The stored bytes are an event, but not in its one canonical spelling.
    Noncanonical,
    /// A receipt names an accepted order the period cannot find: neither the
    /// period's own order nor an aid gift pending at the opening.
    UnrecordedDecision([u8; 32]),
}

impl Display for PeriodEventsError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        write!(f, "period events: {self:?}")
    }
}

impl std::error::Error for PeriodEventsError {}

impl From<EventError> for PeriodEventsError {
    fn from(error: EventError) -> Self {
        Self::Event(error)
    }
}

/// What record a decision body is. Each kind has one stored word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DecisionKind {
    /// A household's decision on its invitation to an organization or on its
    /// membership, as the meeting receipt's `OrganizerMembershipRow`.
    OrganizationMembership,
    /// An organizer command the engine accepted, as its `OrganizerCommitment`.
    OrganizerCommitment,
    /// An organizer receipt of standing work that no command of the period
    /// ordered; the receipt's own identity is the decision's digest.
    OrganizerStandingWork,
}

impl DecisionKind {
    /// Every kind, in stored-word order.
    pub const ALL: [Self; 3] = [
        Self::OrganizationMembership,
        Self::OrganizerCommitment,
        Self::OrganizerStandingWork,
    ];

    /// The kind's stored word.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OrganizationMembership => "organization_membership",
            Self::OrganizerCommitment => "organizer_commitment",
            Self::OrganizerStandingWork => "organizer_standing_work",
        }
    }
}

impl Display for DecisionKind {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        f.write_str(self.as_str())
    }
}

impl FromStr for DecisionKind {
    type Err = PeriodEventsError;

    fn from_str(word: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str() == word)
            .ok_or(PeriodEventsError::UnknownDecisionKind)
    }
}

/// The body of the decision an event's [`EventCause::Decision`] digest names,
/// kept so a full view can show what the actor decided from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventDecision {
    pub digest: [u8; 32],
    pub kind: DecisionKind,
    /// The decision as JSON bytes, stored as given.
    pub body_json: Vec<u8>,
}

impl EventDecision {
    /// The decision whose body is the JSON of `record`.
    ///
    /// # Errors
    ///
    /// Returns [`PeriodEventsError::DecisionBody`] when `record` does not
    /// serialize, such as a map with non-string keys.
    pub fn from_body<T: Serialize>(
        digest: [u8; 32],
        kind: DecisionKind,
        record: &T,
    ) -> Result<Self, PeriodEventsError> {
        Ok(Self {
            digest,
            kind,
            body_json: serde_json::to_vec(record).map_err(|_| PeriodEventsError::DecisionBody)?,
        })
    }
}

/// One period's events in append order, checked by [`EventLog::append`], and
/// the bodies of the decisions their causes name, ordered by digest.
///
/// A cause may name an event of an earlier period, such as the liberal act a
/// meeting answers one period later; [`PeriodEvents::try_new_after`] admits it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeriodEvents {
    period: u64,
    events: Vec<CausalEvent>,
    decisions: Vec<EventDecision>,
}

impl PeriodEvents {
    /// A period that closed with no event.
    #[must_use]
    pub const fn empty(period: u64) -> Self {
        Self {
            period,
            events: Vec::new(),
            decisions: Vec::new(),
        }
    }

    /// Check one period's events and decision bodies.
    ///
    /// # Errors
    ///
    /// Returns [`PeriodEventsError::PeriodMismatch`] for an event of another
    /// period, [`PeriodEventsError::Event`] for the first event the log
    /// refuses, and a decision error for a body that is unnamed, repeated or
    /// not JSON.
    pub fn try_new(
        period: u64,
        events: Vec<CausalEvent>,
        decisions: Vec<EventDecision>,
    ) -> Result<Self, PeriodEventsError> {
        Self::try_new_after(period, &[], events, decisions)
    }

    /// Check one period's events and decision bodies, where an event may also
    /// name as a cause one of `earlier`, the identities of events earlier
    /// periods recorded. The record does not keep `earlier`.
    ///
    /// # Errors
    ///
    /// As [`PeriodEvents::try_new`]; a cause that is neither an earlier event
    /// of the period nor one of `earlier` is refused as
    /// [`EventError::UnknownCause`].
    pub fn try_new_after(
        period: u64,
        earlier: &[EventId],
        events: Vec<CausalEvent>,
        mut decisions: Vec<EventDecision>,
    ) -> Result<Self, PeriodEventsError> {
        let mut log = EventLog::after(earlier.iter().copied());
        let mut named = BTreeSet::new();
        for event in &events {
            if event.period != period {
                return Err(PeriodEventsError::PeriodMismatch);
            }
            for cause in &event.causes {
                if let EventCause::Decision(digest) = cause {
                    named.insert(*digest);
                }
            }
            log.append(event.clone())?;
        }
        decisions.sort_by_key(|decision| decision.digest);
        for pair in decisions.windows(2) {
            if pair[0].digest == pair[1].digest {
                return Err(PeriodEventsError::DuplicateDecision(pair[0].digest));
            }
        }
        for decision in &decisions {
            if !named.contains(&decision.digest) {
                return Err(PeriodEventsError::UnnamedDecision(decision.digest));
            }
            serde_json::from_slice::<IgnoredAny>(&decision.body_json)
                .map_err(|_| PeriodEventsError::DecisionBody)?;
        }
        Ok(Self {
            period,
            events,
            decisions,
        })
    }

    /// The period the events closed in.
    #[must_use]
    pub const fn period(&self) -> u64 {
        self.period
    }

    /// The events in append order.
    #[must_use]
    pub fn events(&self) -> &[CausalEvent] {
        &self.events
    }

    /// The decision bodies, ordered by digest.
    #[must_use]
    pub fn decisions(&self) -> &[EventDecision] {
        &self.decisions
    }
}

/// Read one stored event back and re-verify its identity.
///
/// # Errors
///
/// Returns [`PeriodEventsError::IdMismatch`] when `json` does not digest to
/// `id`, [`PeriodEventsError::Malformed`] when it is not an event, and
/// [`PeriodEventsError::Noncanonical`] when it is not the event's canonical
/// spelling.
pub fn decode_stored_event(id: EventId, json: &[u8]) -> Result<CausalEvent, PeriodEventsError> {
    if EventId::of_canonical_json(json) != id {
        return Err(PeriodEventsError::IdMismatch);
    }
    let event: CausalEvent =
        serde_json::from_slice(json).map_err(|_| PeriodEventsError::Malformed)?;
    if event.canonical_json() != json {
        return Err(PeriodEventsError::Noncanonical);
    }
    Ok(event)
}
