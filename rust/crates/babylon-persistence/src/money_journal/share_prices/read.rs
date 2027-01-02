//! Read the share market of a closed period: by line, by place, and over the game.
use super::ShareReason;
use crate::identity::CampaignId;
use crate::money_journal::{flow_query, storage, JournalError};
use crate::observer_reader::ObserverEconomyReader;
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_tick::labour_access;
use postgres::{Client, Row, Transaction};

const PERIOD: &str = "
    SELECT index_micropoints, loan_rate_ppm, index_members,
        encode(foundation_sha256,'hex')=$3 AND encode(tick_content_hash,'hex')=$4 AS framed
    FROM public.v_share_market_period_v1 WHERE campaign_id=$1 AND resolve_tick=$2";

const HISTORY: &str = "
    SELECT resolve_tick, index_micropoints FROM public.v_share_market_period_v1
    WHERE campaign_id=$1 AND resolve_tick<=$2 AND index_micropoints>0 ORDER BY resolve_tick";

const LINES: &str = "
    SELECT kind, line_id, moved_by, crew_hours, withheld_hours, walkouts, walkout_location, label,
        books_micros::text AS books, yearly_sales_micros::text AS yearly_sales,
        yearly_costs_micros::text AS yearly_costs, yearly_other_micros::text AS yearly_other,
        price_micros::text AS price, price_before_micros::text AS price_before, profit_micros::text AS profit,
        in_index, index_points_micros,
        moved_sales_micros::text AS moved_sales, moved_costs_micros::text AS moved_costs,
        moved_other_micros::text AS moved_other, moved_sold_off_micros::text AS moved_sold_off,
        moved_hope_micros::text AS moved_hope, moved_region_micros::text AS moved_region,
        sales_micros::text AS sales, outside_profit_micros::text AS outside_profit,
        inside_profit_micros::text AS inside_profit, own_profit_micros::text AS own_profit,
        distributions_micros::text AS paid_out
    FROM public.v_share_line_v1
    WHERE campaign_id=$1 AND resolve_tick=$2 ORDER BY price_micros DESC, kind, line_id";

const PRICES: &str = "
    SELECT resolve_tick, price_micros::text AS price FROM public.v_share_line_v1
    WHERE campaign_id=$1 AND resolve_tick<=$2 AND kind=$3 AND line_id=$4 AND price_micros>0 ORDER BY resolve_tick";

const PLACES: &str = "
    SELECT location_key, books_micros::text AS books, price_micros::text AS price
    FROM public.v_observer_share_place_v1 WHERE campaign_id=$1 AND resolve_tick=$2 ORDER BY location_key";

/// What a line of the market stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ShareLineKind {
    /// A company, by its identity.
    Company([u8; 32]),
    /// The plants in a region abroad that owners in this country hold themselves.
    PlantsAbroad(ForeignCounterpart),
}

/// The hours that a line's crews withheld in the period, in whole hours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Walkout {
    pub hours: u64,
    /// The hours they worked and withheld together.
    pub of: u64,
    /// The workplaces where any were withheld.
    pub workplaces: u64,
    /// The place where the most were.
    pub place: EconomicLocation,
}

/// What a company took in and paid out in the period, all its workplaces and its own cash together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompanyTurn {
    pub sales: i128,
    /// What it made on its dealings with others: the profit of its plants, less `inside`, and `own`.
    pub profit: i128,
    /// The profit its plants made on goods that they sold to one another and that have not left the company yet, over
    /// what left it of the goods of earlier periods.
    pub inside: i128,
    /// What the company took in itself and none of its plants did: what landlords pay on the loans it made them. Its
    /// price does not count it.
    pub own: i128,
    /// What it paid its owners.
    pub paid_out: i128,
}

/// What moved a line's price over a period, in millionths of a dollar of the price. The parts sum to the change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShareMoved {
    /// It sold more, or below zero less.
    pub sales: i128,
    /// It spent less, or below zero more.
    pub costs: i128,
    /// Taxes, written-off bills and grants.
    pub other: i128,
    /// What its plants would fetch sold off, where the price stood or stands on that.
    pub sold_off: i128,
    /// What buyers count on of the last year's move.
    pub hope: i128,
    /// The region broke away or can be sold again.
    pub region: i128,
}

impl ShareMoved {
    /// The change of the price.
    #[must_use]
    pub const fn change(&self) -> i128 {
        self.sales + self.costs + self.other + self.sold_off + self.hope + self.region
    }
}

/// One line of the market as a period left it. Money is in millionths of a dollar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShareQuote {
    pub kind: ShareLineKind,
    /// The company's name, or the region's.
    pub name: String,
    /// What it owns less what it owes.
    pub books: i128,
    /// What it sold, what that cost and its other gains less its other losses, as a pace a year.
    pub yearly_sales: i128,
    pub yearly_costs: i128,
    pub yearly_other: i128,
    /// What all its shares together cost.
    pub price: i128,
    /// What they cost a period before; `None` before the second price.
    pub price_before: Option<i128>,
    /// What its plants made in the period, each by the line's shares in it: the profit that the price reads.
    pub profit: i128,
    /// The hours that its crews worked and withheld in the period, in whole hours.
    pub crew_hours: u64,
    /// What moved the price; all nothing for a first price.
    pub moved: ShareMoved,
    /// What it gave the index, in millionths of a point; `None` for a line the index does not count.
    pub points: Option<i64>,
    /// What moved the price most; `None` where it stood still or is the first.
    pub reason: Option<ShareReason>,
    pub walkout: Option<Walkout>,
    /// `None` for plants abroad, whose own books this country does not keep.
    pub turn: Option<CompanyTurn>,
}

/// The index at the close of a period, in millionths of a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShareIndex {
    pub period: u64,
    pub index: u64,
}

/// The share market as a period left it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShareMarketReading {
    /// What a loan costs a year, in parts per million.
    pub loan_rate_ppm: u32,
    /// How many companies the index counts, the dearest of the close before.
    pub index_members: usize,
    /// Every index since the market opened, the period's last; empty before it opens.
    pub history: Vec<ShareIndex>,
    /// Every line, the dearest first.
    pub lines: Vec<ShareQuote>,
}

/// What stands in one place of all the lines, in millionths of a dollar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaceShares {
    pub place: EconomicLocation,
    /// What the workplaces own less what they owe.
    pub books: i128,
    /// What the shares in them cost: each company's price over its workplaces, by what each has on its books.
    pub price: i128,
}

pub(super) fn cell<'a, T: postgres::types::FromSql<'a>>(
    row: &'a Row,
    column: &str,
) -> Result<T, JournalError> {
    row.try_get(column).map_err(|_| JournalError::Projection)
}

pub(super) fn amount(row: &Row, column: &str) -> Result<i128, JournalError> {
    cell::<&str>(row, column)?
        .parse()
        .map_err(|_| JournalError::Projection)
}

pub(super) fn count(row: &Row, column: &str) -> Result<u64, JournalError> {
    u64::try_from(cell::<i64>(row, column)?).map_err(|_| JournalError::Projection)
}

pub(super) fn place(key: &str) -> Result<EconomicLocation, JournalError> {
    key.parse().map_err(|_| JournalError::Projection)
}

fn quote(row: &Row) -> Result<ShareQuote, JournalError> {
    let id: [u8; 32] = cell::<&[u8]>(row, "line_id")?
        .try_into()
        .map_err(|_| JournalError::Projection)?;
    let (kind, name) = if cell::<&str>(row, "kind")? == "company" {
        (
            ShareLineKind::Company(id),
            cell::<Option<String>>(row, "label")?.ok_or(JournalError::Projection)?,
        )
    } else {
        let region = ForeignCounterpart::ALL
            .into_iter()
            .find(|region| labour_access::region_lane(*region).as_bytes() == id)
            .ok_or(JournalError::Projection)?;
        (
            ShareLineKind::PlantsAbroad(region),
            region.as_str().to_owned(),
        )
    };
    let hours = count(row, "withheld_hours")?;
    let walkout = (hours > 0)
        .then(|| {
            Ok(Walkout {
                hours,
                of: count(row, "crew_hours")?,
                workplaces: count(row, "walkouts")?,
                place: place(cell(row, "walkout_location")?)?,
            })
        })
        .transpose()?;
    let turn = cell::<Option<&str>>(row, "sales")?
        .map(|_| {
            Ok(CompanyTurn {
                sales: amount(row, "sales")?,
                profit: amount(row, "outside_profit")?,
                inside: amount(row, "inside_profit")?,
                own: amount(row, "own_profit")?,
                paid_out: amount(row, "paid_out")?,
            })
        })
        .transpose()?;
    Ok(ShareQuote {
        kind,
        name,
        books: amount(row, "books")?,
        yearly_sales: amount(row, "yearly_sales")?,
        yearly_costs: amount(row, "yearly_costs")?,
        yearly_other: amount(row, "yearly_other")?,
        price: amount(row, "price")?,
        price_before: Some(amount(row, "price_before")?).filter(|before| *before > 0),
        profit: amount(row, "profit")?,
        crew_hours: count(row, "crew_hours")?,
        moved: ShareMoved {
            sales: amount(row, "moved_sales")?,
            costs: amount(row, "moved_costs")?,
            other: amount(row, "moved_other")?,
            sold_off: amount(row, "moved_sold_off")?,
            hope: amount(row, "moved_hope")?,
            region: amount(row, "moved_region")?,
        },
        points: cell::<bool>(row, "in_index")?
            .then(|| cell(row, "index_points_micros"))
            .transpose()?,
        reason: cell::<Option<&str>>(row, "moved_by")?
            .map(|word| ShareReason::parse(word).ok_or(JournalError::Projection))
            .transpose()?,
        walkout,
        turn,
    })
}

/// The one snapshot that a reading takes of the frame's period.
pub(super) struct Snapshot<'a> {
    pub(super) tx: Transaction<'a>,
    pub(super) campaign: CampaignId,
    pub(super) period: i64,
}

impl Snapshot<'_> {
    fn rows(&mut self, sql: &str) -> Result<Vec<Row>, JournalError> {
        self.tx
            .query(sql, &[self.campaign.as_uuid(), &self.period])
            .map_err(|_| JournalError::Database)
    }
}

impl ObserverEconomyReader {
    /// Read under one snapshot, with the period's own row: `read` runs only where the period has a market.
    pub(super) fn in_share_market<T>(
        client: Result<Client, JournalError>,
        (campaign, period): (CampaignId, u64),
        (foundation, tick_hash): (&str, &str),
        read: impl FnOnce(&mut Snapshot<'_>, &Row) -> Result<T, JournalError>,
    ) -> Result<Option<T>, JournalError> {
        let period = i64::try_from(period).map_err(|_| JournalError::Range)?;
        let mut client = client?;
        let mut tx = flow_query::snapshot(&mut client)?;
        let row = tx
            .query_opt(
                PERIOD,
                &[campaign.as_uuid(), &period, &foundation, &tick_hash],
            )
            .map_err(|_| JournalError::Database)?
            .ok_or(JournalError::CoverageAbsent)?;
        if !cell::<bool>(&row, "framed")? {
            return Err(JournalError::SourceChanged);
        }
        if cell::<Option<i64>>(&row, "index_micropoints")?.is_none() {
            return Ok(None);
        }
        let mut snapshot = Snapshot {
            tx,
            campaign,
            period,
        };
        let read = read(&mut snapshot, &row)?;
        snapshot.tx.commit().map_err(|_| JournalError::Database)?;
        Ok(Some(read))
    }

    /// The share market as a closed period left it, if it still is the installed frame's; `None` in a world without
    /// one. The papers print it, so the organization's view reads it as well as the full one.
    /// # Errors
    /// Refuses a period not written down yet (`CoverageAbsent`) and a stale frame (`SourceChanged`).
    pub fn share_market_for_frame(
        &self,
        campaign: CampaignId,
        period: u64,
        frame: (&str, &str),
    ) -> Result<Option<ShareMarketReading>, JournalError> {
        let client = storage::open_reader(self);
        Self::in_share_market(client, (campaign, period), frame, |snapshot, row| {
            Ok(ShareMarketReading {
                loan_rate_ppm: u32::try_from(cell::<i32>(row, "loan_rate_ppm")?)
                    .map_err(|_| JournalError::Projection)?,
                index_members: usize::try_from(cell::<i64>(row, "index_members")?)
                    .map_err(|_| JournalError::Projection)?,
                history: snapshot
                    .rows(HISTORY)?
                    .iter()
                    .map(|row| {
                        Ok(ShareIndex {
                            period: count(row, "resolve_tick")?,
                            index: count(row, "index_micropoints")?,
                        })
                    })
                    .collect::<Result<_, JournalError>>()?,
                lines: snapshot
                    .rows(LINES)?
                    .iter()
                    .map(quote)
                    .collect::<Result<_, _>>()?,
            })
        })
    }

    /// What the shares of one line cost at every close since the market opened, up to a closed period; empty in a
    /// world without a share market.
    /// # Errors
    /// Refuses what [`Self::share_market_for_frame`] refuses.
    pub fn share_prices_for_frame(
        &self,
        campaign: CampaignId,
        period: u64,
        frame: (&str, &str),
        line: ShareLineKind,
    ) -> Result<Vec<(u64, i128)>, JournalError> {
        let (kind, id) = match line {
            ShareLineKind::Company(id) => ("company", id),
            ShareLineKind::PlantsAbroad(region) => (
                "plants_abroad",
                labour_access::region_lane(region).as_bytes(),
            ),
        };
        let client = storage::open_reader(self);
        Self::in_share_market(client, (campaign, period), frame, |snapshot, _| {
            snapshot
                .tx
                .query(
                    PRICES,
                    &[campaign.as_uuid(), &snapshot.period, &kind, &id.as_slice()],
                )
                .map_err(|_| JournalError::Database)?
                .iter()
                .map(|row| Ok((count(row, "resolve_tick")?, amount(row, "price")?)))
                .collect()
        })
        .map(Option::unwrap_or_default)
    }

    /// What the workplaces of each place are worth on the books and what the shares in them cost, if the period still
    /// is the installed frame's; empty in a world without a share market.
    /// # Errors
    /// Refuses non-observer credentials, and what [`Self::share_market_for_frame`] refuses.
    pub fn share_places_for_frame(
        &self,
        campaign: CampaignId,
        period: u64,
        frame: (&str, &str),
    ) -> Result<Vec<PlaceShares>, JournalError> {
        let client = storage::open_observer(self);
        Self::in_share_market(client, (campaign, period), frame, |snapshot, _| {
            snapshot
                .rows(PLACES)?
                .iter()
                .map(|row| {
                    Ok(PlaceShares {
                        place: place(cell(row, "location_key")?)?,
                        books: amount(row, "books")?,
                        price: amount(row, "price")?,
                    })
                })
                .collect()
        })
        .map(Option::unwrap_or_default)
    }
}
