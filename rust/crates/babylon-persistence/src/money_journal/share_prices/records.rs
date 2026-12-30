//! The rows of one close, worked out from its world.
use crate::economic_flows::FlowAccount;
use crate::money_journal::{ClosedWorld, JournalError, MoneyLocationKind};
use crate::site_financial_statements::SiteStatementSummary;
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    CircuitAccounting, LinePlant, ShareLine, ShareLineId, ShareMarketTerms, ShareMoveCause,
    ShareMoveParts, SiteId, MARKET_YEAR_PERIODS,
};
use babylon_tick::material_world::MaterialTickReceipts;
use std::collections::BTreeMap;

/// What moved the price of a line over a close.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShareReason {
    /// It sold less, and the hours that its crews withheld are the larger part of that.
    Strike,
    SoldMore,
    SoldLess,
    CostsDown,
    CostsUp,
    /// Taxes, written-off bills and grants, for the better.
    OtherGains,
    /// Taxes, written-off bills and grants, for the worse.
    OtherLosses,
    /// Buyers count on the last year's rise.
    PriceRising,
    /// Buyers count on the last year's fall, or on less of a rise.
    PriceFalling,
    /// The region broke away.
    BrokeAway,
    /// The region's plants can be sold again.
    CameBack,
}

impl ShareReason {
    pub const ALL: [Self; 11] = [
        Self::Strike,
        Self::SoldMore,
        Self::SoldLess,
        Self::CostsDown,
        Self::CostsUp,
        Self::OtherGains,
        Self::OtherLosses,
        Self::PriceRising,
        Self::PriceFalling,
        Self::BrokeAway,
        Self::CameBack,
    ];

    /// The word the record keeps for it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Strike => "strike",
            Self::SoldMore => "sold_more",
            Self::SoldLess => "sold_less",
            Self::CostsDown => "costs_down",
            Self::CostsUp => "costs_up",
            Self::OtherGains => "other_gains",
            Self::OtherLosses => "other_losses",
            Self::PriceRising => "price_rising",
            Self::PriceFalling => "price_falling",
            Self::BrokeAway => "broke_away",
            Self::CameBack => "came_back",
        }
    }

    pub(super) fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|reason| reason.as_str() == word)
    }

    const fn of(cause: ShareMoveCause) -> Self {
        match cause {
            ShareMoveCause::SoldMore => Self::SoldMore,
            ShareMoveCause::SoldLess => Self::SoldLess,
            ShareMoveCause::CostsDown => Self::CostsDown,
            ShareMoveCause::CostsUp => Self::CostsUp,
            ShareMoveCause::OtherGains => Self::OtherGains,
            ShareMoveCause::OtherLosses => Self::OtherLosses,
            ShareMoveCause::PriceRising => Self::PriceRising,
            ShareMoveCause::PriceFalling => Self::PriceFalling,
            ShareMoveCause::BrokeAway => Self::BrokeAway,
            ShareMoveCause::CameBack => Self::CameBack,
        }
    }
}

/// The hours of a line's crews in one period.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Crews {
    /// What they worked and what they withheld.
    pub(super) hours: u64,
    pub(super) withheld: u64,
    /// The workplaces where any hours were withheld.
    pub(super) walkouts: u64,
    /// The place where the most were.
    pub(super) at: Option<String>,
}

/// One line at one close.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LineRecord {
    pub(super) line: ShareLine,
    /// What its plants made in the period, each by the line's shares in it: the profit that its price reads.
    pub(super) profit: Currency,
    pub(super) price_before: Currency,
    /// What moved the price, part by part; `None` for a first price.
    pub(super) moved: Option<ShareMoveParts>,
    /// What a company of the index gave it, in millionths of a point; `None` for a line the index does not count.
    pub(super) points: Option<i64>,
    pub(super) reason: Option<ShareReason>,
    pub(super) crews: Crews,
}

/// What stands in one place of all the lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PlaceRecord {
    /// What the lines' plants own there less what they owe.
    pub(super) books: Currency,
    /// What the shares in them cost.
    pub(super) price: Currency,
}

/// The share market of one close.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::money_journal) struct ShareRecords {
    pub(super) index: u64,
    pub(super) loan_rate_ppm: u32,
    pub(super) index_members: u32,
    pub(super) lines: Vec<LineRecord>,
    pub(super) places: BTreeMap<String, PlaceRecord>,
}

fn nothing() -> Currency {
    Currency::from_micro_units(0)
}

fn sum(a: Currency, b: Currency) -> Result<Currency, JournalError> {
    a.micro_units()
        .checked_add(b.micro_units())
        .map(Currency::from_micro_units)
        .ok_or(JournalError::Range)
}

/// What the records read of every workplace.
struct Workplaces<'a> {
    places: BTreeMap<SiteId, &'a str>,
    books: BTreeMap<SiteId, Currency>,
    profits: BTreeMap<SiteId, Currency>,
    worked: BTreeMap<SiteId, u64>,
    withheld: BTreeMap<SiteId, u64>,
}

impl<'a> Workplaces<'a> {
    fn of(
        accounts: &'a [FlowAccount],
        statements: &[SiteStatementSummary],
        receipts: &MaterialTickReceipts,
    ) -> Self {
        let mut worked = BTreeMap::<SiteId, u64>::new();
        for row in &receipts.labor_use {
            let hours = worked.entry(row.site_id).or_default();
            *hours = hours.saturating_add(row.available_hours);
        }
        let mut withheld = BTreeMap::<SiteId, u64>::new();
        for row in receipts
            .withheld
            .iter()
            .filter(|row| row.withheld_hours > 0)
        {
            let hours = withheld.entry(row.site_id).or_default();
            *hours = hours.saturating_add(row.withheld_hours);
        }
        Self {
            places: accounts
                .iter()
                .filter(|row| row.account.kind == MoneyLocationKind::SiteCash)
                .filter_map(|row| {
                    Some((SiteId::from_bytes(row.account.id), row.location.as_deref()?))
                })
                .collect(),
            books: statements
                .iter()
                .map(|row| (row.site_id, row.closing.total_equity))
                .collect(),
            profits: statements
                .iter()
                .map(|row| (row.site_id, row.income.net_income))
                .collect(),
            worked,
            withheld,
        }
    }

    fn place(&self, site: SiteId) -> Result<&'a str, JournalError> {
        self.places
            .get(&site)
            .copied()
            .ok_or(JournalError::Projection)
    }

    fn crews(&self, plants: &[LinePlant]) -> Result<Crews, JournalError> {
        let mut crews = Crews::default();
        let mut by_place = BTreeMap::<&str, u64>::new();
        for plant in plants {
            let withheld = self.withheld.get(&plant.site).copied().unwrap_or(0);
            let worked = self.worked.get(&plant.site).copied().unwrap_or(0);
            crews.hours = crews.hours.saturating_add(worked).saturating_add(withheld);
            if withheld > 0 {
                crews.withheld = crews.withheld.saturating_add(withheld);
                crews.walkouts += 1;
                *by_place.entry(self.place(plant.site)?).or_default() += withheld;
            }
        }
        // Of places with the same hours, the first in the order of their keys.
        crews.at = by_place
            .into_iter()
            .rev()
            .max_by_key(|(_, hours)| *hours)
            .map(|(place, _)| place.to_owned());
        Ok(crews)
    }

    /// The line's part of the books of each of its plants.
    fn books(&self, plants: &[LinePlant]) -> Result<Vec<Currency>, JournalError> {
        parts(&self.books, plants)
    }

    /// What the line's plants made in the period, each by the line's shares in it.
    fn profit(&self, plants: &[LinePlant]) -> Result<Currency, JournalError> {
        parts(&self.profits, plants)?
            .into_iter()
            .try_fold(nothing(), sum)
    }
}

/// The line's part of an amount of each of its plants.
fn parts(
    amounts: &BTreeMap<SiteId, Currency>,
    plants: &[LinePlant],
) -> Result<Vec<Currency>, JournalError> {
    plants
        .iter()
        .map(|plant| {
            let amount = amounts.get(&plant.site).ok_or(JournalError::Projection)?;
            plant.of_amount(*amount).map_err(|_| JournalError::Range)
        })
        .collect()
}

/// Whether the hours withheld are the larger part of what a line sold less. Had its crews' part of the hours been
/// all that was missing, the year's average would have fallen by that part of itself, over the periods it counts.
pub(super) fn struck(before: &ShareLine, now: &ShareLine, crews: &Crews, period: u64) -> bool {
    let fell = before
        .pace
        .sales
        .micro_units()
        .saturating_sub(now.pace.sales.micro_units());
    let counted = period.clamp(1, MARKET_YEAR_PERIODS);
    let of = u128::from(crews.hours).saturating_mul(u128::from(counted));
    let withheld = i128::from(crews.withheld)
        .checked_mul(before.pace.sales.micro_units())
        .zip(i128::try_from(of).ok().filter(|of| *of > 0))
        .map_or(0, |(product, of)| product / of);
    crews.withheld > 0 && fell > 0 && withheld.saturating_mul(2) >= fell
}

impl ShareRecords {
    /// The rows of the period that `world` closes; none in a world without a share market.
    /// # Errors
    /// Refuses a line whose plants have no books or no place.
    pub(in crate::money_journal) fn of(
        terms: Option<&ShareMarketTerms>,
        world: &ClosedWorld<'_>,
        accounts: &[FlowAccount],
        statements: &[SiteStatementSummary],
    ) -> Result<Option<Self>, JournalError> {
        let state = world.closing.state();
        let (terms, market, economy) = match (terms, state.share_market(), &state.accounting) {
            (None, None, _) => return Ok(None),
            (Some(terms), Some(market), CircuitAccounting::Monetary(economy)) => {
                (terms, market, economy)
            }
            _ => return Err(JournalError::Projection),
        };
        let opened = world.opening.state().share_market();
        let workplaces = Workplaces::of(accounts, statements, world.receipts);
        let plants = babylon_material_circuit::line_plants(terms, &economy.financial.ownership)
            .map_err(|_| JournalError::Projection)?;
        let points: BTreeMap<_, _> =
            babylon_material_circuit::index_points(terms, opened, &market.lines)
                .map_err(|_| JournalError::Range)?
                .into_iter()
                .collect();
        let mut places = BTreeMap::<String, PlaceRecord>::new();
        let mut lines = Vec::with_capacity(market.lines.len());
        for line in &market.lines {
            let plants = plants.get(&line.id).ok_or(JournalError::Projection)?;
            let books = workplaces.books(plants)?;
            let prices = babylon_material_circuit::price_over_plants(line.price, &books)
                .map_err(|_| JournalError::Range)?;
            for ((plant, books), price) in plants.iter().zip(books).zip(prices) {
                let place = places
                    .entry(workplaces.place(plant.site)?.to_owned())
                    .or_insert(PlaceRecord {
                        books: nothing(),
                        price: nothing(),
                    });
                place.books = sum(place.books, books)?;
                place.price = sum(place.price, price)?;
            }
            let crews = workplaces.crews(plants)?;
            // The first prices of a market moved from nowhere.
            let before = opened
                .filter(|opened| opened.index > 0)
                .and_then(|opened| opened.line(line.id));
            let moved = before
                .map(|before| {
                    babylon_material_circuit::moved_by(terms, before, line)
                        .map(|moved| (before, moved))
                        .map_err(|_| JournalError::Projection)
                })
                .transpose()?;
            let reason = moved.and_then(|(before, moved)| {
                let cause = moved.cause?;
                let sold_less = cause == ShareMoveCause::SoldLess;
                Some(
                    if sold_less && struck(before, line, &crews, world.receipts.resolve_tick) {
                        ShareReason::Strike
                    } else {
                        ShareReason::of(cause)
                    },
                )
            });
            lines.push(LineRecord {
                line: line.clone(),
                profit: workplaces.profit(plants)?,
                points: points.get(&line.id).copied(),
                moved: moved.map(|(_, moved)| moved.parts),
                price_before: before.map_or(nothing(), |before| before.price),
                reason,
                crews,
            });
        }
        Ok(Some(Self {
            index: market.index,
            loan_rate_ppm: terms.loan_rate_ppm,
            index_members: terms.index_members,
            lines,
            places,
        }))
    }
}

/// The word the record keeps for the kind of a line, and its id.
pub(super) const fn key(id: ShareLineId) -> (&'static str, [u8; 32]) {
    match id {
        ShareLineId::Company(company) => ("company", company.as_bytes()),
        ShareLineId::PlantsAbroad(lane) => ("plants_abroad", lane.as_bytes()),
    }
}
