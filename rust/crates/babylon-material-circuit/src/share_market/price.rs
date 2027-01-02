//! What a line costs: the profit buyers expect of it, over what they ask of their money.

use super::model::{
    ShareLine, ShareMarket, ShareMarketTerms, YearlyPace, INDEX_AT_OPENING, MARKET_YEAR_PERIODS,
    WHOLE_PPM,
};
use super::ShareLineId;
use crate::financial::{self, Result};
use crate::MaterialCircuitError;
use babylon_kernel::currency::Currency;

/// What a line's plants did in one period, in money of the period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Takings {
    pub(super) sales: Currency,
    pub(super) costs: Currency,
    pub(super) other: Currency,
    /// What the line owns less what it owes at the close.
    pub(super) books: Currency,
}

/// `value * by / over`, the fraction dropped.
fn scaled(value: Currency, by: i128, over: i128) -> Result<Currency> {
    value
        .micro_units()
        .checked_mul(by)
        .and_then(|product| product.checked_div(over))
        .map(Currency::from_micro_units)
        .ok_or(MaterialCircuitError::Arithmetic)
}

/// The average of the last year with one more value in it: each value counts one part in thirteen, and while the
/// first year runs all of them count alike. `counted` is how many values there are with this one.
fn averaged(held: Currency, value: Currency, counted: u64) -> Result<Currency> {
    let weight = i128::from(counted.clamp(1, MARKET_YEAR_PERIODS));
    financial::add(held, scaled(financial::sub(value, held)?, 1, weight)?)
}

/// The yearly pace once the takings of close `counted` are in it.
pub(super) fn pace_after(
    held: Option<&YearlyPace>,
    takings: &Takings,
    counted: u64,
) -> Result<YearlyPace> {
    let year = i128::from(MARKET_YEAR_PERIODS);
    let held = held.copied().unwrap_or_else(YearlyPace::none);
    let after = |held, value| averaged(held, scaled(value, year, 1)?, counted);
    Ok(YearlyPace {
        sales: after(held.sales, takings.sales)?,
        costs: after(held.costs, takings.costs)?,
        other: after(held.other, takings.other)?,
    })
}

/// What a line would cost if no price had moved: its expected profit over what buyers ask, and never less than its
/// plants would fetch sold off.
pub(super) fn plain(
    terms: &ShareMarketTerms,
    pace: &YearlyPace,
    books: Currency,
) -> Result<Currency> {
    let by_profit = scaled(pace.profit()?, WHOLE_PPM, terms.ask_ppm())?;
    let by_books = scaled(books, i128::from(terms.least_of_books_ppm), WHOLE_PPM)?;
    Ok(by_profit.max(by_books).max(financial::zero()))
}

/// What buyers pay for each dollar of the plain price, in parts per million: a dollar, and the part they count on
/// of what the last price stood over its year's average, and never past the limit either way. A line without a
/// price yet costs its plain price.
pub(super) fn hope_ppm(terms: &ShareMarketTerms, before: Option<&ShareLine>) -> Result<i128> {
    let Some(line) =
        before.filter(|line| line.price > financial::zero() && line.remembered > financial::zero())
    else {
        return Ok(WHOLE_PPM);
    };
    let stands = scaled(line.price, WHOLE_PPM, line.remembered.micro_units())?.micro_units();
    let trust = i128::from(terms.trust_in_rise_ppm);
    let most = i128::from(terms.most_over_profit_ppm);
    (stands - WHOLE_PPM)
        .checked_mul(trust)
        .map(|rise| (WHOLE_PPM + rise / WHOLE_PPM).clamp(WHOLE_PPM * WHOLE_PPM / most, most))
        .ok_or(MaterialCircuitError::Arithmetic)
}

/// Whether a line's shares can be sold at a close.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sale {
    /// The market has not opened yet.
    NotOpen,
    /// A region cut off: nobody pays for what they could not collect on.
    CutOff,
    /// Open, for the `n`th close with a price, the opening being the first.
    Open(u64),
}

/// A line after a close whose takings are `takings`, the `counted`th of the market's record.
pub(super) fn after(
    terms: &ShareMarketTerms,
    (id, before): (ShareLineId, Option<&ShareLine>),
    takings: &Takings,
    (counted, sale): (u64, Sale),
) -> Result<ShareLine> {
    let pace = pace_after(before.map(|line| &line.pace), takings, counted)?;
    let remembered = before.map_or_else(financial::zero, |line| line.remembered);
    let (price, remembered) = match sale {
        Sale::NotOpen => (financial::zero(), financial::zero()),
        Sale::CutOff => (
            financial::zero(),
            averaged(remembered, financial::zero(), MARKET_YEAR_PERIODS)?,
        ),
        Sale::Open(closes) => {
            let price = scaled(
                plain(terms, &pace, takings.books)?,
                hope_ppm(terms, before)?,
                WHOLE_PPM,
            )?;
            (price, averaged(remembered, price, closes)?)
        }
    };
    Ok(ShareLine {
        id,
        books: takings.books,
        pace,
        price,
        remembered,
    })
}

/// The companies that the index counts over the close after `before`: the dearest of `before`, the first by id among
/// equals. None before the market opens.
///
/// # Errors
/// `Arithmetic` for more members than a list can hold.
pub fn index_members<'a>(
    terms: &ShareMarketTerms,
    before: Option<&'a ShareMarket>,
) -> Result<Vec<&'a ShareLine>> {
    let Some(before) = before.filter(|market| market.index > 0) else {
        return Ok(Vec::new());
    };
    let mut members: Vec<&ShareLine> = before
        .lines
        .iter()
        .filter(|line| matches!(line.id, ShareLineId::Company(_)))
        .collect();
    members.sort_by(|a, b| b.price.cmp(&a.price).then(a.id.cmp(&b.id)));
    members.truncate(
        usize::try_from(terms.index_members).map_err(|_| MaterialCircuitError::Arithmetic)?,
    );
    Ok(members)
}

/// What each company of the index gave it over the close from `before` to `lines`, in millionths of a point and in the
/// order of [`index_members`]: the index before, by the company's rise over the price of all of them together. The
/// fractions fall on the next in order, so the parts sum to the whole move of the index.
///
/// # Errors
/// `Arithmetic` for a figure that does not fit.
pub fn index_points(
    terms: &ShareMarketTerms,
    before: Option<&ShareMarket>,
    lines: &[ShareLine],
) -> Result<Vec<(ShareLineId, i64)>> {
    let members = index_members(terms, before)?;
    let index = i128::from(before.map_or(0, |market| market.index));
    let was = members
        .iter()
        .try_fold(0_i128, |sum, member| {
            sum.checked_add(member.price.micro_units())
        })
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let (mut upto, mut given) = (0_i128, 0_i128);
    members
        .into_iter()
        .map(|member| {
            let now = lines
                .binary_search_by_key(&member.id, |line| line.id)
                .map_or(0, |at| lines[at].price.micro_units());
            upto += now - member.price.micro_units();
            let reached = if was == 0 {
                0
            } else {
                index
                    .checked_mul(upto)
                    .map(|product| product.div_euclid(was))
                    .ok_or(MaterialCircuitError::Arithmetic)?
            };
            let part = reached - given;
            given = reached;
            i64::try_from(part)
                .map(|part| (member.id, part))
                .map_err(|_| MaterialCircuitError::Arithmetic)
        })
        .collect()
}

/// The index after a close: it moves as the price of the companies in it does, taken together.
pub(super) fn index_after(
    terms: &ShareMarketTerms,
    before: Option<&ShareMarket>,
    lines: &[ShareLine],
) -> Result<u64> {
    let Some(index) = before.map(|market| market.index).filter(|index| *index > 0) else {
        return Ok(INDEX_AT_OPENING);
    };
    let moved: i128 = index_points(terms, before, lines)?
        .into_iter()
        .map(|(_, part)| i128::from(part))
        .sum();
    // An index is never nothing: every company has plants that would fetch something.
    u64::try_from((i128::from(index) + moved).max(1)).map_err(|_| MaterialCircuitError::Arithmetic)
}

/// Why a line's price moved over a close, by what moved it most in the direction it went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShareMoveCause {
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

/// What moved a line's price over a close, each in money of the price. They sum to the change, to the last millionth
/// of a dollar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShareMoveParts {
    /// It sold more, or below zero less.
    pub sales: Currency,
    /// It spent less, or below zero more.
    pub costs: Currency,
    /// Taxes, written-off bills and grants.
    pub other: Currency,
    /// What its plants would fetch sold off, where its price stood or stands on that and not on its profit, and what
    /// the division drops.
    pub sold_off: Currency,
    /// What buyers count on of the last year's move.
    pub hope: Currency,
    /// The region broke away or can be sold again: the whole price.
    pub region: Currency,
}

impl ShareMoveParts {
    fn none() -> Self {
        let nothing = financial::zero();
        Self {
            sales: nothing,
            costs: nothing,
            other: nothing,
            sold_off: nothing,
            hope: nothing,
            region: nothing,
        }
    }

    /// Every part, in the order of the fields.
    #[must_use]
    pub const fn all(&self) -> [Currency; 6] {
        [
            self.sales,
            self.costs,
            self.other,
            self.sold_off,
            self.hope,
            self.region,
        ]
    }
}

/// How far a line's price moved over a close, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShareMove {
    /// The change in what all its shares cost.
    pub change: Currency,
    /// The change by what made it.
    pub parts: ShareMoveParts,
    /// The change over what they cost before, in parts per million; `None` where they cost nothing before.
    pub change_ppm: Option<i64>,
    /// `None` where the price stood still.
    pub cause: Option<ShareMoveCause>,
}

/// Read a move from the two closes it lies between.
///
/// # Errors
/// `Arithmetic` for a figure that does not fit.
pub fn moved_by(
    terms: &ShareMarketTerms,
    before: &ShareLine,
    now: &ShareLine,
) -> Result<ShareMove> {
    let change = financial::sub(now.price, before.price)?;
    let change_ppm = if before.price > financial::zero() {
        let part = scaled(change, WHOLE_PPM, before.price.micro_units())?.micro_units();
        Some(i64::try_from(part).map_err(|_| MaterialCircuitError::Arithmetic)?)
    } else {
        None
    };
    let abroad = matches!(now.id, ShareLineId::PlantsAbroad(_));
    let nothing = financial::zero();
    let (parts, cause) = if abroad && (now.price == nothing) != (before.price == nothing) {
        let parts = ShareMoveParts {
            region: change,
            ..ShareMoveParts::none()
        };
        let cause = if now.price == nothing {
            ShareMoveCause::BrokeAway
        } else {
            ShareMoveCause::CameBack
        };
        (parts, Some(cause))
    } else {
        let parts = parts_of(terms, before, now, change)?;
        (parts, weightiest(&parts, change)?)
    };
    Ok(ShareMove {
        change,
        parts,
        change_ppm,
        cause,
    })
}

/// The change by what made it: each part of the profit in the price it stands for, and for the rest what buyers count
/// on of the last year's move.
fn parts_of(
    terms: &ShareMarketTerms,
    before: &ShareLine,
    now: &ShareLine,
    change: Currency,
) -> Result<ShareMoveParts> {
    let priced = |more: Currency, less: Currency| {
        scaled(financial::sub(more, less)?, WHOLE_PPM, terms.ask_ppm())
    };
    let plain_moved = financial::sub(
        plain(terms, &now.pace, now.books)?,
        plain(terms, &before.pace, before.books)?,
    )?;
    let sales = priced(now.pace.sales, before.pace.sales)?;
    let costs = priced(before.pace.costs, now.pace.costs)?;
    let other = priced(now.pace.other, before.pace.other)?;
    let by_profit = financial::add(financial::add(sales, costs)?, other)?;
    Ok(ShareMoveParts {
        sales,
        costs,
        other,
        sold_off: financial::sub(plain_moved, by_profit)?,
        hope: financial::sub(change, plain_moved)?,
        region: financial::zero(),
    })
}

/// The part that moved the price most the way it went.
fn weightiest(parts: &ShareMoveParts, change: Currency) -> Result<Option<ShareMoveCause>> {
    let parts = [
        (
            parts.sales,
            ShareMoveCause::SoldMore,
            ShareMoveCause::SoldLess,
        ),
        (
            parts.costs,
            ShareMoveCause::CostsDown,
            ShareMoveCause::CostsUp,
        ),
        (
            parts.other,
            ShareMoveCause::OtherGains,
            ShareMoveCause::OtherLosses,
        ),
        (
            parts.hope,
            ShareMoveCause::PriceRising,
            ShareMoveCause::PriceFalling,
        ),
    ];
    if change == financial::zero() {
        return Ok(None);
    }
    let up = change > financial::zero();
    let mut most = financial::zero();
    let mut cause = None;
    for (part, better, worse) in parts {
        let weight = if up {
            part
        } else {
            financial::sub(financial::zero(), part)?
        };
        if weight > most {
            most = weight;
            cause = Some(if up { better } else { worse });
        }
    }
    Ok(cause)
}
