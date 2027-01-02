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
    /// An event given as an earlier period's is given this period or a later
    /// one, so a cause that names it would not point back.
    EarlierCauseNotEarlier(EventId),
    /// An event given as an earlier period's is one of this period's own.
    EarlierCauseInPeriod(EventId),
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
    /// A City PD decision: the receipt of a visit decision, or a detention decision with the
    /// ranking it decided from.
    CityPdDecision,
    /// What City PD's State decided a tree adoption from: the threat, its memory and its budget.
    StateTreeDecision,
    /// What the county decided from: its choice of order when short, or its payment in that order (ADR362).
    CountyDebtDecision,
    /// A detention decision of the state force or the federal force, with the ranking it decided
    /// from (ADR347 C.8): City PD's detention body with the force.
    ForceDecision,
    /// The count of a county election (ADR364): the households' votes, seat by seat, which the
    /// county's count and its seating of the winners both cite.
    CountyElection,
    /// The incumbents' filing against the seats another organization holds (ADR364 R21): the
    /// candidacies they filed in the period, which each of their filing acts cites.
    CountyFiling,
    /// A roll call of the county's body (ADR364): each seat's vote on a bill and the Executive's
    /// veto, which the roll call's events cite.
    CountyRollCall,
    /// A row of the county's law in its first period, in force or void, which its event cites.
    CountyLaw,
    /// A motion of the county's body that lapsed without a roll call, its mover holding no seat
    /// (ADR364, design D.3), which the lapse's event cites.
    CountyMotionLapsed,
    /// The county's yearly vote of its budget (ADR331 G8): each first-class row, as it was and as it is set.
    CountyBudgetVote,
    /// What a landlord did about its tenants in the period, with its books (ADR430): whom it filed on, whom the
    /// court's officers put out for it, and how a rent strike against it ended.
    LandlordDecision,
}

impl DecisionKind {
    /// Every kind, in stored-word order.
    pub const ALL: [Self; 14] = [
        Self::CityPdDecision,
        Self::CountyBudgetVote,
        Self::CountyDebtDecision,
        Self::CountyElection,
        Self::CountyFiling,
        Self::CountyLaw,
        Self::CountyMotionLapsed,
        Self::CountyRollCall,
        Self::ForceDecision,
        Self::LandlordDecision,
        Self::OrganizationMembership,
        Self::OrganizerCommitment,
        Self::OrganizerStandingWork,
        Self::StateTreeDecision,
    ];

    /// The kind's stored word.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OrganizationMembership => "organization_membership",
            Self::OrganizerCommitment => "organizer_commitment",
            Self::OrganizerStandingWork => "organizer_standing_work",
            Self::CityPdDecision => "city_pd_decision",
            Self::StateTreeDecision => "state_tree_decision",
            Self::CountyDebtDecision => "county_debt_decision",
            Self::ForceDecision => "force_decision",
            Self::CountyElection => "county_election",
            Self::CountyFiling => "county_filing",
            Self::CountyRollCall => "county_roll_call",
            Self::CountyLaw => "county_law",
            Self::CountyMotionLapsed => "county_motion_lapsed",
            Self::CountyBudgetVote => "county_budget_vote",
            Self::LandlordDecision => "landlord_decision",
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

/// An event that an earlier period recorded, as a later period names it to
/// cite it as a cause.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EarlierEvent {
    pub id: EventId,
    /// The period the event closed in.
    pub period: u64,
}

/// One period's events in append order, checked by [`EventLog::append`], and
/// the bodies of the decisions their causes name, ordered by digest.
///
/// A cause may name an event of an earlier period, such as the liberal act a
/// meeting answers one period later; [`PeriodEvents::try_new_citing`] admits it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeriodEvents {
    period: u64,
    events: Vec<CausalEvent>,
    decisions: Vec<EventDecision>,
    /// The events of earlier periods the causes name, in identity order.
    earlier_causes: Vec<EventId>,
}

impl PeriodEvents {
    /// A period that closed with no event.
    #[must_use]
    pub const fn empty(period: u64) -> Self {
        Self {
            period,
            events: Vec::new(),
            decisions: Vec::new(),
            earlier_causes: Vec::new(),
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
        Self::try_new_citing(period, [], events, decisions)
    }

    /// Check one period's events and decision bodies, where a cause may also
    /// name one of `earlier`: events that earlier periods recorded, such as
    /// the act whose outcome this period closes. The caller answers for their
    /// being recorded; [`PeriodEvents::earlier_causes`] names the ones cited.
    ///
    /// # Errors
    ///
    /// As [`PeriodEvents::try_new`]. A cause that names an event neither of
    /// this period nor in `earlier` is refused as
    /// [`EventError::UnknownCause`]. An event in `earlier`, cited or not, is
    /// refused as [`PeriodEventsError::EarlierCauseNotEarlier`] when its
    /// period is not before `period`, and as
    /// [`PeriodEventsError::EarlierCauseInPeriod`] when it is one of `events`,
    /// so a cause can reach this period's events only in their own order.
    pub fn try_new_citing(
        period: u64,
        earlier: impl IntoIterator<Item = EarlierEvent>,
        events: Vec<CausalEvent>,
        mut decisions: Vec<EventDecision>,
    ) -> Result<Self, PeriodEventsError> {
        let mut earlier_ids = BTreeSet::new();
        for cited in earlier {
            if cited.period >= period {
                return Err(PeriodEventsError::EarlierCauseNotEarlier(cited.id));
            }
            earlier_ids.insert(cited.id);
        }
        let earlier = earlier_ids;
        if !earlier.is_empty() {
            // The log would admit a cause that names a later event of this
            // period, were that event also given as an earlier one.
            for event in &events {
                let id = event.event_id();
                if earlier.contains(&id) {
                    return Err(PeriodEventsError::EarlierCauseInPeriod(id));
                }
            }
        }
        let mut log = EventLog::continuing(earlier.iter().copied());
        let mut named = BTreeSet::new();
        let mut earlier_causes = BTreeSet::new();
        for event in &events {
            if event.period != period {
                return Err(PeriodEventsError::PeriodMismatch);
            }
            for cause in &event.causes {
                match cause {
                    EventCause::Decision(digest) => {
                        named.insert(*digest);
                    }
                    EventCause::Event(id) => {
                        if earlier.contains(id) {
                            earlier_causes.insert(*id);
                        }
                    }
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
            earlier_causes: earlier_causes.into_iter().collect(),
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

    /// The events of earlier periods this period's causes name, in identity
    /// order. A commit must find each one stored before it stores this period.
    #[must_use]
    pub fn earlier_causes(&self) -> &[EventId] {
        &self.earlier_causes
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
