//! What the accounts of one place paid and were paid in one period, with what each payment was for.
use super::flow_query::{self, Bounds};
use super::{
    storage, FlowGroup, FlowQuery, JournalError, MoneyPurpose, MoneyReferenceKind, PeriodWindow,
};
use crate::identity::CampaignId;
use crate::observer_reader::ObserverEconomyReader;
use babylon_kernel::economic_location::EconomicLocation;
use postgres::Row;
use serde_json::Value;

const PAYMENTS_SQL: &str = include_str!("place_payments.sql");

/// Which way money went, as the place sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PaymentSide {
    /// Between two accounts of the place.
    Inside,
    Out,
    In,
}

/// The payments of one kind between the place and one other end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacePayment {
    pub side: PaymentSide,
    /// Where the other end's account stands; `None` inside the place, and for an account that stands in no one
    /// place.
    pub end: Option<EconomicLocation>,
    pub purpose: MoneyPurpose,
    /// What a sale delivered; `None` for a payment that is no sale.
    pub reference: Option<MoneyReferenceKind>,
    /// The industry that did a service.
    pub trade: Option<String>,
    pub amount_micros: u128,
}

fn payment(row: &Row) -> Result<PlacePayment, JournalError> {
    let refused = |_| JournalError::Projection;
    if !row.try_get::<_, bool>("valid").map_err(refused)? {
        return Err(JournalError::Projection);
    }
    let text = |column: &str| row.try_get::<_, Option<&str>>(column).map_err(refused);
    let named = |column: &str| text(column)?.ok_or(JournalError::Projection);
    Ok(PlacePayment {
        side: match named("side")? {
            "inside" => PaymentSide::Inside,
            "out" => PaymentSide::Out,
            "in" => PaymentSide::In,
            _ => return Err(JournalError::Projection),
        },
        end: text("far_end")?
            .map(|key| key.parse().map_err(|_| JournalError::Projection))
            .transpose()?,
        purpose: serde_json::from_value(Value::from(named("purpose")?))
            .map_err(|_| JournalError::Projection)?,
        reference: text("reference_kind")?
            .map(MoneyReferenceKind::parse)
            .transpose()?,
        trade: text("trade")?.map(str::to_owned),
        amount_micros: named("amount")?
            .parse()
            .map_err(|_| JournalError::Projection)?,
    })
}

impl ObserverEconomyReader {
    /// What the accounts at `place` paid and were paid in a closed period, if it still is the installed
    /// frame's. The rows and the frame's identity share one database snapshot.
    /// # Errors
    /// Refuses non-observer credentials, a period not written down yet (`CoverageAbsent`), one whose
    /// payments are no longer kept (`DetailExpired`), and a stale frame (`SourceChanged`).
    pub fn place_payments_for_frame(
        &self,
        campaign: CampaignId,
        period: u64,
        place: EconomicLocation,
        foundation_sha256: &str,
        tick_content_hash: &str,
    ) -> Result<Vec<PlacePayment>, JournalError> {
        let bounds = Bounds::new(&FlowQuery {
            window: PeriodWindow {
                first: period,
                last: period,
            },
            comparison: None,
            group: FlowGroup::Location,
            peer: None,
            focus_group: None,
            focus: None,
            offset: 0,
            viewport_4269: None,
        })?;
        let mut client = storage::open_observer(self)?;
        let mut tx = flow_query::snapshot(&mut client)?;
        if !flow_query::coverage(&mut tx, campaign, &bounds)?.is_empty() {
            return Err(JournalError::DetailExpired);
        }
        flow_query::check_frame(
            &mut tx,
            campaign,
            bounds.last,
            (foundation_sha256, tick_content_hash),
        )?;
        let rows = tx
            .query(
                PAYMENTS_SQL,
                &[campaign.as_uuid(), &bounds.last, &place.to_string()],
            )
            .map_err(|_| JournalError::Database)?;
        let payments = rows.iter().map(payment).collect::<Result<_, _>>()?;
        tx.commit().map_err(|_| JournalError::Database)?;
        Ok(payments)
    }
}
