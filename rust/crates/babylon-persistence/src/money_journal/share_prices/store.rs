//! Store the rows of a close in its journal's transaction, or compare them with what is stored.
use super::records::{self, ShareRecords};
use super::ShareReason;
use crate::money_journal::payment_storage::Admission;
use crate::money_journal::statement_storage::{self, Batch, Table};
use crate::money_journal::{JournalError, RecordedPeriod};
use babylon_kernel::currency::Currency;
use postgres::types::ToSql;
use postgres::Transaction;
use serde::Serialize;

const INSERT_PERIOD: &str = "
    INSERT INTO babylon_state.share_market_period_v1
        (campaign_id, resolve_tick, index_micropoints, loan_rate_ppm, index_members, line_count, place_count)
    VALUES ($1, $2, $3, $4, $5, $6, $7)";

const VERIFY_PERIOD: &str = "
    SELECT index_micropoints = $3 AND loan_rate_ppm = $4 AND index_members = $5
        AND line_count = $6 AND place_count = $7
        AND (SELECT count(*) FROM babylon_state.share_line_v1
             WHERE campaign_id = $1 AND resolve_tick = $2) = $6
        AND (SELECT count(*) FROM babylon_state.share_place_v1
             WHERE campaign_id = $1 AND resolve_tick = $2) = $7
    FROM babylon_state.share_market_period_v1
    WHERE campaign_id = $1 AND resolve_tick = $2";

const FIND_PERIOD: &str = "
    SELECT 1 FROM babylon_state.share_market_period_v1 WHERE campaign_id = $1 AND resolve_tick = $2";

#[derive(Serialize)]
struct LineRow<'a> {
    campaign_id: &'a str,
    resolve_tick: i64,
    kind: &'static str,
    line_id: String,
    books_micros: String,
    yearly_sales_micros: String,
    yearly_costs_micros: String,
    yearly_other_micros: String,
    price_micros: String,
    price_before_micros: String,
    profit_micros: String,
    in_index: bool,
    index_points_micros: i64,
    moved_sales_micros: String,
    moved_costs_micros: String,
    moved_other_micros: String,
    moved_sold_off_micros: String,
    moved_hope_micros: String,
    moved_region_micros: String,
    moved_by: Option<&'static str>,
    crew_hours: u64,
    withheld_hours: u64,
    walkouts: u64,
    walkout_location: Option<&'a str>,
}

#[derive(Serialize)]
struct PlaceRow<'a> {
    campaign_id: &'a str,
    resolve_tick: i64,
    location_key: &'a str,
    books_micros: String,
    price_micros: String,
}

fn micros(amount: Currency) -> String {
    amount.micro_units().to_string()
}

pub(in crate::money_journal) fn publish(
    tx: &mut Transaction<'_>,
    source: &RecordedPeriod,
    records: Option<&ShareRecords>,
    mode: Admission,
) -> Result<(), JournalError> {
    let campaign = source.campaign_id.as_uuid();
    let tick = i64::try_from(source.identity.resolve_tick()).map_err(|_| JournalError::Range)?;
    let Some(records) = records else {
        let stored = mode == Admission::Verify
            && tx
                .query_opt(FIND_PERIOD, &[campaign, &tick])
                .map_err(|_| JournalError::Database)?
                .is_some();
        return if stored {
            Err(JournalError::Projection)
        } else {
            Ok(())
        };
    };
    let index = i64::try_from(records.index).map_err(|_| JournalError::Range)?;
    let loan_rate = i32::try_from(records.loan_rate_ppm).map_err(|_| JournalError::Range)?;
    let members = i64::from(records.index_members);
    let lines = i64::try_from(records.lines.len()).map_err(|_| JournalError::Range)?;
    let places = i64::try_from(records.places.len()).map_err(|_| JournalError::Range)?;
    let period: &[&(dyn ToSql + Sync)] = &[
        campaign, &tick, &index, &loan_rate, &members, &lines, &places,
    ];
    if mode == Admission::Verify {
        let stands = tx
            .query_opt(VERIFY_PERIOD, period)
            .map_err(|_| JournalError::Database)?
            .map(|row| row.try_get::<_, bool>(0))
            .transpose()
            .map_err(|_| JournalError::Projection)?;
        if stands != Some(true) {
            return Err(JournalError::Projection);
        }
    } else {
        tx.execute(INSERT_PERIOD, period)
            .map_err(|_| JournalError::Database)?;
    }
    let campaign_text = campaign.to_string();
    let mut batch = Batch {
        tx,
        admission: mode,
    };
    batch.stage(
        Table::ShareLine,
        records.lines.iter().map(|row| {
            let (kind, id) = records::key(row.line.id);
            let [sales, costs, other, sold_off, hope, region] = row.moved.map_or_else(
                || std::array::from_fn(|_| "0".to_owned()),
                |moved| moved.all().map(micros),
            );
            LineRow {
                campaign_id: &campaign_text,
                resolve_tick: tick,
                kind,
                line_id: statement_storage::bytea(&id),
                books_micros: micros(row.line.books),
                yearly_sales_micros: micros(row.line.pace.sales),
                yearly_costs_micros: micros(row.line.pace.costs),
                yearly_other_micros: micros(row.line.pace.other),
                price_micros: micros(row.line.price),
                price_before_micros: micros(row.price_before),
                profit_micros: micros(row.profit),
                in_index: row.points.is_some(),
                index_points_micros: row.points.unwrap_or(0),
                moved_sales_micros: sales,
                moved_costs_micros: costs,
                moved_other_micros: other,
                moved_sold_off_micros: sold_off,
                moved_hope_micros: hope,
                moved_region_micros: region,
                moved_by: row.reason.map(ShareReason::as_str),
                crew_hours: row.crews.hours,
                withheld_hours: row.crews.withheld,
                walkouts: row.crews.walkouts,
                walkout_location: row.crews.at.as_deref(),
            }
        }),
    )?;
    batch.stage(
        Table::SharePlace,
        records.places.iter().map(|(place, row)| PlaceRow {
            campaign_id: &campaign_text,
            resolve_tick: tick,
            location_key: place,
            books_micros: micros(row.books),
            price_micros: micros(row.price),
        }),
    )
}
