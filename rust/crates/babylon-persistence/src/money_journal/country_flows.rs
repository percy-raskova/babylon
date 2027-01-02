//! What moved between every two places in one period, and what the businesses of each place held.
use super::flow_query::{self, Bounds};
use super::{
    storage, FlowGroup, FlowQuery, JournalError, MoneyPurpose, MoneyReferenceKind, PeriodWindow,
};
use crate::identity::CampaignId;
use crate::observer_reader::ObserverEconomyReader;
use babylon_kernel::economic_location::EconomicLocation;
use postgres::Row;
use serde_json::Value;

const FLOWS_SQL: &str = include_str!("country_flows.sql");
const BOOKS_SQL: &str = include_str!("country_books.sql");

/// The payments of one kind from one place to another, or inside one place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CountryFlow {
    /// Where the payer's account stands; `None` for an account that stands in no one place.
    pub from: Option<EconomicLocation>,
    pub to: Option<EconomicLocation>,
    pub purpose: MoneyPurpose,
    /// What a sale delivered; `None` for a payment that is no sale.
    pub reference: Option<MoneyReferenceKind>,
    /// The industry that did a service.
    pub trade: Option<String>,
    pub amount_micros: u128,
}

/// A sum at the two ends of a period, in millionths of a dollar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Held {
    pub opening: u128,
    pub closing: u128,
}

/// What the businesses of one place held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaceBooks {
    pub place: EconomicLocation,
    /// The cash on hand, with what is set aside for wages and purchases.
    pub cash: Held,
    /// The goods in stock, at what they cost.
    pub stock: Held,
    /// What the goods sold in the period had cost.
    pub sold: u128,
}

/// The money of a whole period, everywhere.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CountryMoney {
    pub flows: Vec<CountryFlow>,
    /// Every place with a business, in the order of its key.
    pub books: Vec<PlaceBooks>,
}

fn sum(row: &Row, column: &str) -> Result<u128, JournalError> {
    row.try_get::<_, Option<&str>>(column)
        .ok()
        .flatten()
        .and_then(|sum| sum.parse().ok())
        .ok_or(JournalError::Projection)
}

fn place(row: &Row, column: &str) -> Result<Option<EconomicLocation>, JournalError> {
    row.try_get::<_, Option<&str>>(column)
        .map_err(|_| JournalError::Projection)?
        .map(|key| key.parse().map_err(|_| JournalError::Projection))
        .transpose()
}

fn valid(row: &Row) -> Result<(), JournalError> {
    match row.try_get::<_, Option<bool>>("valid") {
        Ok(Some(true)) => Ok(()),
        _ => Err(JournalError::Projection),
    }
}

fn flow(row: &Row) -> Result<CountryFlow, JournalError> {
    valid(row)?;
    let purpose: &str = row
        .try_get("purpose")
        .map_err(|_| JournalError::Projection)?;
    Ok(CountryFlow {
        from: place(row, "payer")?,
        to: place(row, "recipient")?,
        purpose: serde_json::from_value(Value::from(purpose))
            .map_err(|_| JournalError::Projection)?,
        reference: row
            .try_get::<_, Option<&str>>("reference_kind")
            .map_err(|_| JournalError::Projection)?
            .map(MoneyReferenceKind::parse)
            .transpose()?,
        trade: row
            .try_get::<_, Option<&str>>("trade")
            .map_err(|_| JournalError::Projection)?
            .map(str::to_owned),
        amount_micros: sum(row, "amount")?,
    })
}

fn books(row: &Row) -> Result<PlaceBooks, JournalError> {
    valid(row)?;
    let held = |opening, closing| {
        Ok::<_, JournalError>(Held {
            opening: sum(row, opening)?,
            closing: sum(row, closing)?,
        })
    };
    Ok(PlaceBooks {
        place: place(row, "place")?.ok_or(JournalError::Projection)?,
        cash: held("cash_opening", "cash_closing")?,
        stock: held("stock_opening", "stock_closing")?,
        sold: sum(row, "sold")?,
    })
}

impl ObserverEconomyReader {
    /// What moved between every two places in a closed period, and what the businesses of each place held at
    /// its two ends, if it still is the installed frame's. Both and the frame's identity share one database
    /// snapshot.
    /// # Errors
    /// Refuses non-observer credentials, a period not written down yet (`CoverageAbsent`), one whose
    /// payments are no longer kept (`DetailExpired`), a stale frame (`SourceChanged`), and a period whose
    /// businesses keep no books of money (`Projection`).
    pub fn country_money_for_frame(
        &self,
        campaign: CampaignId,
        period: u64,
        foundation_sha256: &str,
        tick_content_hash: &str,
    ) -> Result<CountryMoney, JournalError> {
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
        let mut rows = |sql: &str| {
            tx.query(sql, &[campaign.as_uuid(), &bounds.last])
                .map_err(|_| JournalError::Database)
        };
        let money = CountryMoney {
            flows: rows(FLOWS_SQL)?
                .iter()
                .map(flow)
                .collect::<Result<_, _>>()?,
            books: rows(BOOKS_SQL)?
                .iter()
                .map(books)
                .collect::<Result<_, _>>()?,
        };
        tx.commit().map_err(|_| JournalError::Database)?;
        Ok(money)
    }
}
