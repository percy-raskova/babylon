//! The stored form of a period's causal events and the marker-transaction write.

use std::collections::BTreeSet;
use std::fmt::{Display, Formatter, Result as FormatResult};

use babylon_practice_contract::{CausalEvent, EventId, PeriodEvents, PeriodEventsError};
use postgres::{Error as PostgresError, Transaction};

use crate::identity::CampaignId;
use crate::observer_reader::ObserverEconomyError;

/// The full observer's views of stored events, decision bodies and the names of what
/// events name.
pub const VIEWS: [&str; 4] = [
    "public.v_observer_causal_event_v1",
    "public.v_observer_event_decision_v1",
    crate::campaign_names::ACTOR_VIEW,
    crate::campaign_names::WORKPLACE_VIEW,
];

/// The column bound on one event's stored JSON.
pub const MAX_EVENT_JSON_BYTES: usize = 65_536;
/// The column bound on one decision body.
pub const MAX_DECISION_BODY_BYTES: usize = 1_048_576;

/// The cited events that earlier periods of the campaign stored, in one read.
pub const STORED_EARLIER_CAUSES_SQL: &str = "SELECT event_id FROM babylon_state.causal_event_v1 \
     WHERE campaign_id=$1::uuid AND resolve_tick<$2 AND event_id=ANY($3)";

/// Why stored events or a decision body are refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CausalEventError {
    /// The reader is not the full observer, or its credential holds more.
    Authority,
    /// The observer's own refusal.
    Observer(ObserverEconomyError),
    Database,
    /// A period, ordinal or row size is outside its stored range.
    Bounds,
    /// The campaign has no committed period of that number.
    PeriodAbsent,
    /// No committed period stored a body for that digest.
    DecisionAbsent,
    /// A stored name's id or kind is not one an event can carry.
    Name,
    /// A row is out of its period or append order.
    Order,
    /// A row is not bound to its period's marker.
    MarkerMismatch,
    /// A stored event or decision body fails its own check.
    Stored(PeriodEventsError),
    /// A decision body already stored under the digest differs.
    DecisionConflict,
    /// A cause names this event as an earlier period's, and no earlier
    /// period of the campaign stored it.
    EarlierCauseAbsent(EventId),
}

impl Display for CausalEventError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        write!(f, "causal events refused: {self:?}")
    }
}

impl std::error::Error for CausalEventError {}

impl From<PostgresError> for CausalEventError {
    fn from(_: PostgresError) -> Self {
        Self::Database
    }
}

/// One stored event: its place in the period, its identity and its exact JSON.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredEventRow {
    pub ordinal: u32,
    pub event_id: [u8; 32],
    pub event_json: Vec<u8>,
}

/// The rows a period's events are stored as, in append order.
///
/// # Errors
///
/// Returns [`CausalEventError::Bounds`] for an event whose JSON is longer
/// than the column bound.
pub fn encode_event_rows(events: &PeriodEvents) -> Result<Vec<StoredEventRow>, CausalEventError> {
    events
        .events()
        .iter()
        .map(|event| {
            let event_json = event.canonical_json();
            if event_json.len() > MAX_EVENT_JSON_BYTES {
                return Err(CausalEventError::Bounds);
            }
            Ok(StoredEventRow {
                ordinal: event.ordinal,
                event_id: EventId::of_canonical_json(&event_json).as_bytes(),
                event_json,
            })
        })
        .collect()
}

/// Read stored rows of `period` back as events, re-verifying each identity.
///
/// # Errors
///
/// Returns [`CausalEventError::Stored`] for a row whose JSON does not digest
/// to its identity or is not a canonical event, and
/// [`CausalEventError::Order`] for a row of another period, a row whose
/// ordinal is not its event's, or rows out of append order.
pub fn decode_event_rows(
    period: u64,
    rows: &[StoredEventRow],
) -> Result<Vec<CausalEvent>, CausalEventError> {
    let mut events: Vec<CausalEvent> = Vec::with_capacity(rows.len());
    for row in rows {
        let event =
            babylon_practice_contract::decode_stored_event(EventId(row.event_id), &row.event_json)
                .map_err(CausalEventError::Stored)?;
        if event.period != period
            || event.ordinal != row.ordinal
            || events
                .last()
                .is_some_and(|previous| previous.ordinal >= event.ordinal)
        {
            return Err(CausalEventError::Order);
        }
        events.push(event);
    }
    Ok(events)
}

/// The first of `cited`, in the order given, that `stored` does not hold.
#[must_use]
pub fn first_absent_cause(cited: &[EventId], stored: &BTreeSet<EventId>) -> Option<EventId> {
    cited.iter().copied().find(|id| !stored.contains(id))
}

/// Refuse a period one of whose earlier causes no earlier period stored.
fn refuse_absent_earlier_causes(
    tx: &mut Transaction<'_>,
    campaign: CampaignId,
    tick: i64,
    cited: &[EventId],
) -> Result<(), CausalEventError> {
    if cited.is_empty() {
        return Ok(());
    }
    let ids: Vec<&[u8]> = cited.iter().map(|id| &id.0[..]).collect();
    let mut stored = BTreeSet::new();
    for row in tx.query(
        STORED_EARLIER_CAUSES_SQL,
        &[campaign.as_uuid(), &tick, &ids],
    )? {
        let id = <[u8; 32]>::try_from(row.try_get::<_, &[u8]>(0)?)
            .map_err(|_| CausalEventError::Database)?;
        stored.insert(EventId(id));
    }
    first_absent_cause(cited, &stored)
        .map_or(Ok(()), |id| Err(CausalEventError::EarlierCauseAbsent(id)))
}

/// Write a period's events and decision bodies in the marker transaction.
///
/// Every event of an earlier period that a cause names must already be stored
/// for the campaign at an earlier period; the check comes before any row.
/// A decision body already stored by an earlier period must be byte-equal.
///
/// # Errors
///
/// Returns [`CausalEventError::Order`] when `tick` is not the events' period,
/// [`CausalEventError::EarlierCauseAbsent`] naming the first cited earlier
/// event that is not stored, [`CausalEventError::Bounds`] for a row over its
/// column bound, [`CausalEventError::DecisionConflict`] for a differing
/// stored body, and [`CausalEventError::Database`] when a statement fails.
pub fn insert_period_events(
    tx: &mut Transaction<'_>,
    campaign: CampaignId,
    tick: i64,
    tick_content_hash: &[u8; 32],
    events: &PeriodEvents,
) -> Result<(), CausalEventError> {
    if i64::try_from(events.period()).map_err(|_| CausalEventError::Bounds)? != tick {
        return Err(CausalEventError::Order);
    }
    refuse_absent_earlier_causes(tx, campaign, tick, events.earlier_causes())?;
    for row in encode_event_rows(events)? {
        tx.execute(
            "INSERT INTO babylon_state.causal_event_v1 \
             (campaign_id,resolve_tick,ordinal,event_id,tick_content_hash,event_json) \
             VALUES ($1::uuid,$2,$3,$4,$5,$6)",
            &[
                campaign.as_uuid(),
                &tick,
                &i64::from(row.ordinal),
                &&row.event_id[..],
                &&tick_content_hash[..],
                &row.event_json,
            ],
        )?;
    }
    for decision in events.decisions() {
        if decision.body_json.len() > MAX_DECISION_BODY_BYTES {
            return Err(CausalEventError::Bounds);
        }
        let inserted = tx.execute(
            "INSERT INTO babylon_state.event_decision_v1 \
             (campaign_id,decision_digest,resolve_tick,decision_kind,body_json) \
             VALUES ($1::uuid,$2,$3,$4,$5) ON CONFLICT (campaign_id,decision_digest) DO NOTHING",
            &[
                campaign.as_uuid(),
                &&decision.digest[..],
                &tick,
                &decision.kind.as_str(),
                &decision.body_json,
            ],
        )?;
        if inserted == 0 {
            let stored = tx.query_one(
                "SELECT decision_kind,body_json FROM babylon_state.event_decision_v1 \
                 WHERE campaign_id=$1::uuid AND decision_digest=$2",
                &[campaign.as_uuid(), &&decision.digest[..]],
            )?;
            if stored.try_get::<_, &str>(0)? != decision.kind.as_str()
                || stored.try_get::<_, &[u8]>(1)? != decision.body_json.as_slice()
            {
                return Err(CausalEventError::DecisionConflict);
            }
        }
    }
    Ok(())
}
