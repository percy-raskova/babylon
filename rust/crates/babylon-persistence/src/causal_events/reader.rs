//! The full observer's reads of stored causal events and decision bodies.

use babylon_practice_contract::{CausalEvent, DecisionKind, EventDecision, PeriodEventsError};
use postgres::{Client, IsolationLevel, NoTls, Row};
use serde::de::IgnoredAny;

use super::rows;
use super::rows::{CausalEventError, StoredEventRow};
use crate::campaign_names::{self, CampaignNames};
use crate::identity::CampaignId;
use crate::observer_reader::{ObserverEconomyReader, ObserverVisibility};

/// One committed period's events, read back with every identity re-verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommittedPeriodEvents {
    pub campaign_id: CampaignId,
    pub period: u64,
    /// The period marker's content hash every row was bound to.
    pub tick_content_hash: [u8; 32],
    pub events: Vec<CausalEvent>,
}

/// One decision body, read back by the digest an event's cause names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommittedEventDecision {
    pub campaign_id: CampaignId,
    /// The first committed period whose event named the decision.
    pub first_period: u64,
    pub decision: EventDecision,
}

impl ObserverEconomyReader {
    /// The causal events of one committed period, in append order, with every
    /// identity recomputed from its stored JSON.
    ///
    /// # Errors
    ///
    /// Refuses the known-preview reader, a period the campaign has not
    /// committed, a row not bound to the period marker's content hash, and
    /// any row [`rows::decode_event_rows`] refuses.
    pub fn committed_period_events(
        &self,
        campaign: CampaignId,
        period: u64,
    ) -> Result<CommittedPeriodEvents, CausalEventError> {
        let tick = i64::try_from(period).map_err(|_| CausalEventError::Bounds)?;
        if tick < 1 {
            return Err(CausalEventError::Bounds);
        }
        let mut client = self.open_full_observer()?;
        let mut tx = client
            .build_transaction()
            .isolation_level(IsolationLevel::RepeatableRead)
            .read_only(true)
            .start()?;
        let marker = tx
            .query_opt(
                "SELECT tick_content_hash FROM public.v_committed_tick_status_v1 \
                 WHERE campaign_id=$1 AND resolve_tick=$2",
                &[campaign.as_uuid(), &tick],
            )?
            .ok_or(CausalEventError::PeriodAbsent)?;
        let tick_content_hash = digest(&marker, 0)?;
        let mut rows = Vec::new();
        for row in tx.query(
            "SELECT ordinal,event_id,tick_content_hash,event_json \
             FROM public.v_observer_causal_event_v1 \
             WHERE campaign_id=$1 AND resolve_tick=$2 ORDER BY ordinal",
            &[campaign.as_uuid(), &tick],
        )? {
            if digest(&row, 2)? != tick_content_hash {
                return Err(CausalEventError::MarkerMismatch);
            }
            rows.push(StoredEventRow {
                ordinal: u32::try_from(row.try_get::<_, i64>(0)?)
                    .map_err(|_| CausalEventError::Bounds)?,
                event_id: digest(&row, 1)?,
                event_json: row.try_get(3)?,
            });
        }
        let events = rows::decode_event_rows(period, &rows)?;
        tx.commit()?;
        Ok(CommittedPeriodEvents {
            campaign_id: campaign,
            period,
            tick_content_hash,
            events,
        })
    }

    /// The campaign's names: its actors, and the workplaces its acts can be done to.
    ///
    /// # Errors
    ///
    /// Refuses the known-preview reader and a row that is not canonical.
    pub fn campaign_names(&self, campaign: CampaignId) -> Result<CampaignNames, CausalEventError> {
        let mut client = self.open_full_observer()?;
        let actors = client.query(
            "SELECT actor_id,actor_kind,name FROM public.v_observer_actor_v1 WHERE campaign_id=$1",
            &[campaign.as_uuid()],
        )?;
        let workplaces = client.query(
            "SELECT site_id,unit_id,name FROM public.v_observer_workplace_v1 WHERE campaign_id=$1",
            &[campaign.as_uuid()],
        )?;
        campaign_names::decode(&actors, &workplaces)?.ok_or(CausalEventError::Name)
    }

    /// The body of the decision `decision_digest` names, as a committed period
    /// stored it.
    ///
    /// # Errors
    ///
    /// Refuses the known-preview reader, a digest no committed period stored,
    /// an unknown kind word and a body that is not JSON.
    pub fn committed_event_decision(
        &self,
        campaign: CampaignId,
        decision_digest: [u8; 32],
    ) -> Result<CommittedEventDecision, CausalEventError> {
        let mut client = self.open_full_observer()?;
        let mut tx = client
            .build_transaction()
            .isolation_level(IsolationLevel::RepeatableRead)
            .read_only(true)
            .start()?;
        let row = tx
            .query_opt(
                "SELECT decision_digest,resolve_tick,decision_kind,body_json \
                 FROM public.v_observer_event_decision_v1 \
                 WHERE campaign_id=$1 AND decision_digest=$2",
                &[campaign.as_uuid(), &&decision_digest[..]],
            )?
            .ok_or(CausalEventError::DecisionAbsent)?;
        if digest(&row, 0)? != decision_digest {
            return Err(CausalEventError::DecisionAbsent);
        }
        let first_period =
            u64::try_from(row.try_get::<_, i64>(1)?).map_err(|_| CausalEventError::Bounds)?;
        let kind: DecisionKind = row
            .try_get::<_, &str>(2)?
            .parse()
            .map_err(CausalEventError::Stored)?;
        let body_json: Vec<u8> = row.try_get(3)?;
        serde_json::from_slice::<IgnoredAny>(&body_json)
            .map_err(|_| CausalEventError::Stored(PeriodEventsError::DecisionBody))?;
        tx.commit()?;
        Ok(CommittedEventDecision {
            campaign_id: campaign,
            first_period,
            decision: EventDecision {
                digest: decision_digest,
                kind,
                body_json,
            },
        })
    }

    fn open_full_observer(&self) -> Result<Client, CausalEventError> {
        if self.visibility != ObserverVisibility::FullObserver {
            return Err(CausalEventError::Authority);
        }
        let mut client = crate::current_schema::bounded_config(&self.config)
            .connect(NoTls)
            .map_err(|_| CausalEventError::Database)?;
        crate::observer_reader::confine_authority(&mut client, ObserverVisibility::FullObserver)
            .map_err(CausalEventError::Observer)?;
        Ok(client)
    }
}

fn digest(row: &Row, index: usize) -> Result<[u8; 32], CausalEventError> {
    row.try_get::<_, &[u8]>(index)?
        .try_into()
        .map_err(|_| CausalEventError::Bounds)
}
