//! A case City PD opens from a stoppage (ADR344 R3, PER-403).
//!
//! The State's node watch-the-workplace sets the tag
//! [`CASES_FROM_STRIKES_TAG`]: a case may open from a strike at a workplace
//! that City PD's file links to the organization. City PD's file links a
//! workplace to an organization when it holds a case on that workplace whose
//! public record its file shows to name a member of the organization. While
//! the State holds the node, a call standing at such a workplace opens one
//! case, once for each call.
//!
//! The case has no price of its own: the node's upkeep pays for the
//! workplace file. No venue record and no visit stands behind it, so it
//! carries no receipt and no witness, and it documents no member. It is a
//! case like any other after that: City PD may visit on it, and it counts as
//! an open case on the organization.
//!
//! Everything here is a pure value: no graph mutation and no I/O.

use babylon_kernel::content_digest;
use serde::Serialize;

use crate::{
    ActEvents, CausalEvent, CityPdCase, CityPdCaseSource, CityPdCaseStatus, CityPdError,
    DecisionKind, DocumentedRecord, EventActor, EventCause, EventCost, EventDecision, EventError,
    EventId, EventKind, EventPractice, TreeHolding, TreeKind, TreeNodeId, CASES_FROM_STRIKES_TAG,
    WATCH_THE_WORKPLACE,
};

/// Domain of the content digest that names a stoppage as the source of a case.
pub const STOPPAGE_SOURCE_DOMAIN_BYTES: &[u8] = b"babylon.city-pd-stoppage-source.v1";
/// Domain of the content digest that names City PD's decision to open a case from a stoppage.
pub const STOPPAGE_CASE_DECISION_DOMAIN_BYTES: &[u8] = b"babylon.city-pd-stoppage-case-decision.v1";
/// How many periods back the State counts the strikes City PD has documented: the 13 turns of
/// the Director's ruling of 2026-12-08 (Q3), the period it decides in and the 12 before it.
pub const STRIKE_MEMORY_PERIODS: u64 = 13;

/// A call of a stoppage standing at a workplace, as City PD observes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObservedStoppage {
    /// The site of the workplace where the call stands.
    pub site_id: [u8; 32],
    /// The unit of hours the call stops.
    pub unit_id: [u8; 32],
    /// The period the call was put.
    pub called_period: u64,
}

/// The identity of `stoppage` as the source of a case in `campaign_id`: the content digest of
/// the domain, a zero byte, the campaign, the site, the unit and the big-endian period of the
/// call. One call gives one source, so it opens one case.
#[must_use]
pub fn stoppage_source_id(campaign_id: [u8; 16], stoppage: &ObservedStoppage) -> [u8; 32] {
    let mut bytes = Vec::from(STOPPAGE_SOURCE_DOMAIN_BYTES);
    bytes.push(0);
    bytes.extend_from_slice(&campaign_id);
    bytes.extend_from_slice(&stoppage.site_id);
    bytes.extend_from_slice(&stoppage.unit_id);
    bytes.extend_from_slice(&stoppage.called_period.to_be_bytes());
    content_digest::sha256_of(&bytes)
}

/// What City PD reads when a call stands: the State's holding, its own cases and file, and the
/// organization and workplace of the call.
#[derive(Debug, Clone, Copy)]
pub struct StoppageCaseBasis<'basis> {
    pub campaign_id: [u8; 16],
    /// The State's holding as City PD's period opened.
    pub holding: &'basis TreeHolding,
    pub cases: &'basis [CityPdCase],
    /// The captured public records of City PD's file, each naming a member.
    pub records: &'basis [DocumentedRecord],
    /// The organization that put the call.
    pub organization_id: u64,
    /// The workplace the call stands at, as City PD's cases name their subject.
    pub workplace_id: u64,
}

/// The case of City PD that links the workplace to the organization: one on the workplace
/// whose record the file shows to name a member of the organization. The lowest case
/// identity, so the choice does not depend on the order of the file.
fn linking_case<'basis>(basis: &StoppageCaseBasis<'basis>) -> Option<&'basis CityPdCase> {
    basis
        .cases
        .iter()
        .filter(|case| {
            case.subject_id == basis.workplace_id
                && basis.records.iter().any(|row| {
                    row.organization_id == basis.organization_id && row.record == case.source_id
                })
        })
        .min_by_key(|case| case.case_id)
}

/// The case City PD opens in `period` from `stoppage`, or None when it opens none: the State
/// does not hold the node that sets [`CASES_FROM_STRIKES_TAG`], City PD's file does not link
/// the workplace to the organization, or the call already has its case.
///
/// The case is City PD's own, on the workplace, under the venue and county of the case that
/// links it. It is observed in the period the call was put and acquired in `period`.
///
/// # Errors
///
/// Returns [`CityPdError::InvalidTiming`] when the call was put after `period`, and the
/// [`CityPdError`] of the case's identity when it cannot be encoded.
pub fn stoppage_case(
    basis: &StoppageCaseBasis<'_>,
    stoppage: &ObservedStoppage,
    period: u64,
) -> Result<Option<CityPdCase>, CityPdError> {
    let catalog = crate::state_tree_catalog();
    if !crate::tags(&catalog, basis.holding)
        .iter()
        .any(|tag| tag.as_str() == CASES_FROM_STRIKES_TAG)
    {
        return Ok(None);
    }
    let Some(link) = linking_case(basis) else {
        return Ok(None);
    };
    if stoppage.called_period > period {
        return Err(CityPdError::InvalidTiming);
    }
    let source_id = stoppage_source_id(basis.campaign_id, stoppage);
    if basis.cases.iter().any(|case| case.source_id == source_id) {
        return Ok(None);
    }
    let mut case = CityPdCase {
        case_id: [0; 32],
        actor_id: link.actor_id,
        subject_id: basis.workplace_id,
        county: link.county,
        public_venue_id: link.public_venue_id,
        source_id,
        source_kind: CityPdCaseSource::ObservedStoppage,
        source_receipt_id: None,
        case_source_witness_id: None,
        observed_period: stoppage.called_period,
        acquired_period: period,
        status: CityPdCaseStatus::Open,
    };
    case.case_id = crate::city_pd_case_id(&case)?;
    Ok(Some(case))
}

/// How many strikes City PD's cases document in the [`STRIKE_MEMORY_PERIODS`] periods that end
/// with `period`: its cases opened from a stoppage in those periods, open or closed.
#[must_use]
pub fn stoppages_documented(cases: &[CityPdCase], period: u64) -> u64 {
    let mut count = 0_u64;
    for case in cases {
        if case.source_kind == CityPdCaseSource::ObservedStoppage
            && case.acquired_period <= period
            && period - case.acquired_period < STRIKE_MEMORY_PERIODS
        {
            count = count.saturating_add(1);
        }
    }
    count
}

/// The rows of City PD's file that link the workplace of `opened`: each row on a record that
/// is the source of a case on that workplace, in the file's order.
#[must_use]
pub fn stoppage_case_links(
    cases: &[CityPdCase],
    records: &[DocumentedRecord],
    opened: &CityPdCase,
) -> Vec<DocumentedRecord> {
    records
        .iter()
        .filter(|row| {
            cases
                .iter()
                .any(|case| case.subject_id == opened.subject_id && case.source_id == row.record)
        })
        .copied()
        .collect()
}

/// What City PD opened a case from a stoppage on, as the body of the decision its act names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct StoppageCaseDecisionBody<'body> {
    /// The slug of the State's node that opens the act.
    pub node: &'static str,
    /// The case as City PD opened it.
    pub case: &'body CityPdCase,
    /// The rows of City PD's file that link the workplace to an organization.
    pub linked_by: &'body [DocumentedRecord],
}

/// City PD's act of opening a case from a stoppage, its outcome and the decision the act names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoppageCaseEvents {
    pub events: ActEvents,
    pub decision: EventDecision,
}

/// City PD's act of opening `case` from a stoppage, and its outcome.
///
/// The act's actor is City PD's State apparatus; it files in the tree node
/// watch-the-workplace, which opens it, and it spends nothing: the node's upkeep pays for the
/// workplace file. Its causes are `call`, the event of the organization's act that put the
/// call, and the digest of the decision's body under
/// [`STOPPAGE_CASE_DECISION_DOMAIN_BYTES`]: the case as opened and `linked_by`, the rows of the
/// file that link the workplace. The act takes `ordinal` in the period the case was acquired
/// and the outcome the next; the outcome names the case by its identity in lowercase hex.
///
/// # Errors
///
/// Returns [`EventError::InputMismatch`] when `case` was not opened from a stoppage or its
/// body does not serialize, and [`EventError::Arithmetic`] when `ordinal` is the last one.
pub fn stoppage_case_events(
    case: &CityPdCase,
    linked_by: &[DocumentedRecord],
    call: EventId,
    ordinal: u32,
) -> Result<StoppageCaseEvents, EventError> {
    if case.source_kind != CityPdCaseSource::ObservedStoppage {
        return Err(EventError::InputMismatch);
    }
    let opened = CityPdCase {
        status: CityPdCaseStatus::Open,
        ..case.clone()
    };
    let body = serde_json::to_vec(&StoppageCaseDecisionBody {
        node: WATCH_THE_WORKPLACE,
        case: &opened,
        linked_by,
    })
    .map_err(|_| EventError::InputMismatch)?;
    let mut bytes = Vec::from(STOPPAGE_CASE_DECISION_DOMAIN_BYTES);
    bytes.push(0);
    bytes.extend_from_slice(&body);
    let digest = content_digest::sha256_of(&bytes);
    let node = TreeNodeId::new(WATCH_THE_WORKPLACE)
        .map_err(|_| EventError::InputMismatch)?
        .identity(TreeKind::State);
    let act = CausalEvent {
        kind: EventKind::Act,
        actor: Some(EventActor::StateApparatus(case.actor_id)),
        cell: None,
        practice: Some(EventPractice::TreeNode(node)),
        target: None,
        site: None,
        causes: vec![EventCause::Event(call), EventCause::Decision(digest)],
        draws: vec![],
        writes: vec![],
        cost: EventCost::default(),
        period: case.acquired_period,
        ordinal,
    };
    let outcome = CausalEvent {
        kind: EventKind::Outcome,
        actor: None,
        cell: None,
        practice: None,
        target: None,
        site: None,
        causes: vec![EventCause::Event(act.event_id())],
        draws: vec![],
        writes: vec![format!(
            "city-pd/case-opened-from-stoppage/{}",
            case_hex(&case.case_id)
        )],
        cost: EventCost::default(),
        period: case.acquired_period,
        ordinal: ordinal.checked_add(1).ok_or(EventError::Arithmetic)?,
    };
    Ok(StoppageCaseEvents {
        events: ActEvents {
            act,
            outcome: Some(outcome),
        },
        decision: EventDecision {
            digest,
            kind: DecisionKind::CityPdDecision,
            body_json: body,
        },
    })
}

/// A case's identity as 64 lowercase hex digits.
fn case_hex(case_id: &[u8; 32]) -> String {
    use std::fmt::Write;

    let mut hex = String::with_capacity(case_id.len() * 2);
    for byte in case_id {
        // Writing to a String cannot fail.
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}
