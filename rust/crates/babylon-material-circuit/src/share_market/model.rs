//! What the share market keeps from one close to the next, and its terms.

use crate::financial;
use crate::{CompanyId, CorridorId, MaterialCircuitError, SiteId, MAX_MATERIAL_CIRCUIT_ROWS};
use babylon_kernel::currency::Currency;

/// The periods of a year, over which buyers average what a line earned and what its price was.
pub const MARKET_YEAR_PERIODS: u64 = 13;

/// The index at the market's opening, in millionths of a point: 10,000 points.
pub const INDEX_AT_OPENING: u64 = 10_000_000_000;

/// The whole, in parts per million.
pub(super) const WHOLE_PPM: i128 = 1_000_000;

/// The most that the limit over what profit bears may be: a hundred times it.
const MOST_OVER_PROFIT_PPM: u32 = 100_000_000;

/// The most years of profit a share may open at.
const MOST_OPENING_YEARS: u32 = 1_000;

/// The terms of the share market in a market policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareMarketTerms {
    /// What a loan costs a year, in parts per million. Nothing moves it yet.
    pub loan_rate_ppm: u32,
    /// The years of its profit that a share costs while no price has risen or fallen. One over it is what buyers
    /// ask of their money a year: the loan rate and, for the rest, their risk.
    pub opening_years: u32,
    /// The part of a price's rise or fall over the last year that buyers count on to go on, in parts per million.
    pub trust_in_rise_ppm: u32,
    /// The most that counting on a rise makes of what profit bears, in parts per million, and one over it is the
    /// least that counting on a fall leaves of it.
    pub most_over_profit_ppm: u32,
    /// The least a line costs, whatever it earns, as a part of its books in parts per million: what its plants
    /// would fetch sold off.
    pub least_of_books_ppm: u32,
    /// The period at whose close the market opens. Until then a line has a record and no price.
    pub opens_at: u64,
    /// The number of companies in the index, the dearest first.
    pub index_members: u32,
    /// The plants abroad that owners in this country hold themselves and not through a company, by the lane their
    /// region's goods leave by, in lane order.
    pub plants_abroad: Vec<PlantsAbroad>,
}

impl ShareMarketTerms {
    /// What buyers ask of their money a year, in parts per million.
    pub(super) fn ask_ppm(&self) -> i128 {
        WHOLE_PPM / i128::from(self.opening_years.max(1))
    }
}

/// The plants of one region abroad that owners in this country hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlantsAbroad {
    /// The lane every shipment from the region passes. A rule that holds it at nothing has cut the region off, and
    /// owners elsewhere have nothing there to sell.
    pub lane: CorridorId,
    /// The plants, in site order.
    pub plants: Vec<PlantHeldAbroad>,
}

/// The part of one plant abroad that owners in this country hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlantHeldAbroad {
    pub site: SiteId,
    /// Their shares.
    pub shares: u64,
    /// The plant's shares in all.
    pub of: u64,
}

/// What one line of the market stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ShareLineId {
    Company(CompanyId),
    /// The plants of one region that owners in this country hold, by the region's lane.
    PlantsAbroad(CorridorId),
}

/// What a line earned, as a pace a year averaged over the last year.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YearlyPace {
    /// What it sold.
    pub sales: Currency,
    /// What it cost to make, handle and keep up, with the crews and machines that stood idle.
    pub costs: Currency,
    /// Every other gain less every other loss: taxes, bills written off, grants.
    pub other: Currency,
}

impl YearlyPace {
    pub(super) fn none() -> Self {
        Self {
            sales: financial::zero(),
            costs: financial::zero(),
            other: financial::zero(),
        }
    }

    /// The profit a year that buyers expect, below zero for a loss.
    ///
    /// # Errors
    /// `Arithmetic` for a sum that does not fit.
    pub fn profit(&self) -> Result<Currency, MaterialCircuitError> {
        financial::add(financial::sub(self.sales, self.costs)?, self.other)
    }
}

/// One line of the market as a close left it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareLine {
    pub id: ShareLineId,
    /// What it owns less what it owes.
    pub books: Currency,
    pub pace: YearlyPace,
    /// What all its shares together cost. Nothing before the market opens, and nothing for a region cut off.
    pub price: Currency,
    /// Its price averaged over the last year, against which buyers read a rise.
    pub remembered: Currency,
}

/// The share market as a close left it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareMarket {
    /// The index in millionths of a point, 0 before the market opens. The companies of the index are the dearest of
    /// the close before, and it moves as the price of all of them together.
    pub index: u64,
    /// The lines in the order of their ids.
    pub lines: Vec<ShareLine>,
}

impl ShareMarket {
    /// The line of `id`, or `None` when the market has no such line.
    #[must_use]
    pub fn line(&self, id: ShareLineId) -> Option<&ShareLine> {
        self.lines
            .binary_search_by_key(&id, |line| line.id)
            .ok()
            .map(|at| &self.lines[at])
    }
}

/// Refuse terms the rule cannot read.
pub(crate) fn validate_terms(terms: &ShareMarketTerms) -> Result<(), MaterialCircuitError> {
    let whole = u32::try_from(WHOLE_PPM).map_err(|_| MaterialCircuitError::Arithmetic)?;
    let in_order = terms
        .plants_abroad
        .windows(2)
        .all(|w| w[0].lane < w[1].lane);
    let plants_stand = terms.plants_abroad.iter().all(|region| {
        !region.plants.is_empty()
            && region.plants.len() <= MAX_MATERIAL_CIRCUIT_ROWS
            && region.plants.windows(2).all(|w| w[0].site < w[1].site)
            && region
                .plants
                .iter()
                .all(|plant| plant.shares > 0 && plant.shares <= plant.of)
    });
    let years = terms.opening_years;
    if years == 0
        || years > MOST_OPENING_YEARS
        || i128::from(terms.loan_rate_ppm) >= terms.ask_ppm()
        || terms.trust_in_rise_ppm > whole
        || !(whole..=MOST_OVER_PROFIT_PPM).contains(&terms.most_over_profit_ppm)
        || terms.least_of_books_ppm > whole
        || terms.opens_at == 0
        || terms.index_members == 0
        || terms.plants_abroad.len() > MAX_MATERIAL_CIRCUIT_ROWS
        || !in_order
        || !plants_stand
    {
        return Err(MaterialCircuitError::ShareMarketInvariant);
    }
    Ok(())
}

/// Refuse a market that no close of these terms could have left at the opening of `period`.
pub(crate) fn validate(
    terms: Option<&ShareMarketTerms>,
    market: Option<&ShareMarket>,
    period: u64,
) -> Result<(), MaterialCircuitError> {
    let (terms, market) = match (terms, market) {
        (None, None) => return Ok(()),
        // The first close writes the first record.
        (Some(_), None) if period <= 1 => return Ok(()),
        (Some(terms), Some(market)) => (terms, market),
        _ => return Err(MaterialCircuitError::ShareMarketInvariant),
    };
    let open = period > terms.opens_at;
    let sound = market.lines.iter().all(|line| {
        line.price >= financial::zero()
            && line.remembered >= financial::zero()
            && (open || line.price == financial::zero())
    });
    if period <= 1
        || !sound
        || (market.index > 0) != open
        || market.lines.len() > MAX_MATERIAL_CIRCUIT_ROWS
        || !market.lines.windows(2).all(|w| w[0].id < w[1].id)
    {
        return Err(MaterialCircuitError::ShareMarketInvariant);
    }
    Ok(())
}
