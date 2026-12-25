//! Read the share market of a closed period: by line, by place, and over the game.
use super::ShareReason;
use crate::identity::CampaignId;
use crate::money_journal::{flow_query, storage, JournalError};
use crate::observer_reader::ObserverEconomyReader;
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_tick::labour_access::region_lane;
use postgres::{Row, Transaction};

const PERIOD: &str = "
    SELECT index_micropoints, loan_rate_ppm, index_members
    FROM public.v_observer_share_market_period_v1 WHERE campaign_id=$1 AND resolve_tick=$2";

const HISTORY: &str = "
    SELECT resolve_tick, index_micropoints FROM public.v_observer_share_market_period_v1
    WHERE campaign_id=$1 AND resolve_tick<=$2 AND index_micropoints>0 ORDER BY resolve_tick";

const LINES: &str = "
    SELECT l.kind, l.line_id, l.moved_by, l.crew_hours, l.withheld_hours, l.walkouts, l.walkout_location, c.label,
        l.books_micros::text AS books, l.yearly_sales_micros::text AS yearly_sales,
        l.yearly_costs_micros::text AS yearly_costs, l.yearly_other_micros::text AS yearly_other,
        l.price_micros::text AS price, l.price_before_micros::text AS price_before,
        i.sales_micros::text AS sales, i.profit_micros::text AS profit,
        i.distributions_micros::text AS paid_out
    FROM public.v_observer_share_line_v1 l
    LEFT JOIN public.v_observer_economic_company_v1 c
        ON l.kind='company' AND (c.campaign_id,c.company_id)=(l.campaign_id,l.line_id)
    LEFT JOIN public.v_observer_company_statement_income_v1 i
        ON l.kind='company' AND i.scope='consolidated'
        AND (i.campaign_id,i.resolve_tick,i.company_id)=(l.campaign_id,l.resolve_tick,l.line_id)
    WHERE l.campaign_id=$1 AND l.resolve_tick=$2 ORDER BY l.price_micros DESC, l.kind, l.line_id";

const PRICES: &str = "
    SELECT resolve_tick, price_micros::text AS price FROM public.v_observer_share_line_v1
    WHERE campaign_id=$1 AND resolve_tick<=$2 AND kind=$3 AND line_id=$4 ORDER BY resolve_tick";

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

/// The hours that a line's crews withheld in the period.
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
    pub profit: i128,
    /// What it paid its owners.
    pub paid_out: i128,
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

fn cell<'a, T: postgres::types::FromSql<'a>>(
    row: &'a Row,
    column: &str,
) -> Result<T, JournalError> {
    row.try_get(column).map_err(|_| JournalError::Projection)
}

fn amount(row: &Row, column: &str) -> Result<i128, JournalError> {
    cell::<&str>(row, column)?
        .parse()
        .map_err(|_| JournalError::Projection)
}

fn count(row: &Row, column: &str) -> Result<u64, JournalError> {
    u64::try_from(cell::<i64>(row, column)?).map_err(|_| JournalError::Projection)
}

fn place(key: &str) -> Result<EconomicLocation, JournalError> {
    key.parse().map_err(|_| JournalError::Projection)
}

fn quote(row: &Row) -> Result<ShareQuote, JournalError> {
    let id: [u8; 32] = cell::<&[u8]>(row, "line_id")?
        .try_into()
        .map_err(|_| JournalError::Projection)?;
    let (kind, name) = match cell::<&str>(row, "kind")? {
        "company" => (
            ShareLineKind::Company(id),
            cell::<Option<String>>(row, "label")?.ok_or(JournalError::Projection)?,
        ),
        _ => {
            let region = ForeignCounterpart::ALL
                .into_iter()
                .find(|region| region_lane(*region).as_bytes() == id)
                .ok_or(JournalError::Projection)?;
            (
                ShareLineKind::PlantsAbroad(region),
                region.as_str().to_owned(),
            )
        }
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
                profit: amount(row, "profit")?,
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
        reason: cell::<Option<&str>>(row, "moved_by")?
            .map(|word| ShareReason::parse(word).ok_or(JournalError::Projection))
            .transpose()?,
        walkout,
        turn,
    })
}

/// The one snapshot that a reading takes of the frame's period.
struct Snapshot<'a> {
    tx: Transaction<'a>,
    campaign: CampaignId,
    period: i64,
}

impl Snapshot<'_> {
    fn rows(&mut self, sql: &str) -> Result<Vec<Row>, JournalError> {
        self.tx
            .query(sql, &[self.campaign.as_uuid(), &self.period])
            .map_err(|_| JournalError::Database)
    }
}

impl ObserverEconomyReader {
    fn share_snapshot<T>(
        &self,
        campaign: CampaignId,
        period: u64,
        frame: (&str, &str),
        read: impl FnOnce(&mut Snapshot<'_>) -> Result<T, JournalError>,
    ) -> Result<T, JournalError> {
        let period = i64::try_from(period).map_err(|_| JournalError::Range)?;
        let mut client = storage::open_observer(self)?;
        let mut tx = flow_query::snapshot(&mut client)?;
        let recorded = tx
            .query_opt(
                "SELECT 1 FROM public.v_observer_money_journal_period_v1 WHERE campaign_id=$1 AND resolve_tick=$2",
                &[campaign.as_uuid(), &period],
            )
            .map_err(|_| JournalError::Database)?;
        recorded.ok_or(JournalError::CoverageAbsent)?;
        flow_query::check_frame(&mut tx, campaign, period, frame)?;
        let mut snapshot = Snapshot {
            tx,
            campaign,
            period,
        };
        let read = read(&mut snapshot)?;
        snapshot.tx.commit().map_err(|_| JournalError::Database)?;
        Ok(read)
    }

    /// The share market as a closed period left it, if it still is the installed frame's; `None` in a world without
    /// one.
    /// # Errors
    /// Refuses non-observer credentials, a period not written down yet (`CoverageAbsent`) and a stale frame
    /// (`SourceChanged`).
    pub fn share_market_for_frame(
        &self,
        campaign: CampaignId,
        period: u64,
        foundation_sha256: &str,
        tick_content_hash: &str,
    ) -> Result<Option<ShareMarketReading>, JournalError> {
        self.share_snapshot(
            campaign,
            period,
            (foundation_sha256, tick_content_hash),
            |snapshot| {
                let Some(row) = snapshot.rows(PERIOD)?.pop() else {
                    return Ok(None);
                };
                Ok(Some(ShareMarketReading {
                    loan_rate_ppm: u32::try_from(cell::<i32>(&row, "loan_rate_ppm")?)
                        .map_err(|_| JournalError::Projection)?,
                    index_members: usize::try_from(cell::<i64>(&row, "index_members")?)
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
                }))
            },
        )
    }

    /// What the workplaces of each place are worth on the books and what the shares in them cost, if the period still
    /// is the installed frame's; empty in a world without a share market.
    /// # Errors
    /// Refuses what [`Self::share_market_for_frame`] refuses.
    pub fn share_places_for_frame(
        &self,
        campaign: CampaignId,
        period: u64,
        foundation_sha256: &str,
        tick_content_hash: &str,
    ) -> Result<Vec<PlaceShares>, JournalError> {
        self.share_snapshot(
            campaign,
            period,
            (foundation_sha256, tick_content_hash),
            |snapshot| {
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
            },
        )
    }

    /// What the shares of one line cost at every close since the market opened, up to a closed period.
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
            ShareLineKind::PlantsAbroad(region) => {
                ("plants_abroad", region_lane(region).as_bytes())
            }
        };
        self.share_snapshot(campaign, period, frame, |snapshot| {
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
    }
}
