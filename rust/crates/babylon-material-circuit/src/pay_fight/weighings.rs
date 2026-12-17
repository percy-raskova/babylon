//! The weighings themselves, on amounts a caller reads from one side's own accounts: PF7's count of a workplace's
//! lost profit and PF5's three conditions of a household. No rule compares an amount with a constant that sets
//! where the answer turns: each side compares its own losses with a year of what is asked.

use crate::SiteId;
use babylon_kernel::currency::Currency;
use std::fmt::{Display, Formatter, Result as FmtResult};

/// Designed (ADR323, the horizon approved for both sides): a year, thirteen periods of four weeks. Both counts run
/// over it, and a year of what is asked is thirteen periods of it.
pub const YEAR_PERIODS: u64 = 13;

/// Designed (ADR323, call 38): at the national figures a step of pay is 250 basis points of a wage.
pub const NATIONAL_PAY_STEP_BPS: i128 = 250;

const BPS: i128 = 10_000;

/// Why a weighing is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PayFightError {
    /// A sum or product left the range of money.
    Arithmetic,
    /// The state the weighings read holds no money.
    NotMonetary,
    /// A call names a workplace and unit that pays no wage by the hour.
    NoWage {
        /// The workplace.
        site_id: SiteId,
    },
    /// The calls of a period are not in increasing order of workplace and unit, or one asks for no step.
    Calls,
    /// The funds of a period are not in increasing order of workplace and unit, or one stands with no call or names
    /// an organization with no account.
    Funds,
    /// The dues of a period are not in increasing order of organization, or one takes a share outside 1 to
    /// `10_000` or names an organization with no account.
    Dues,
    /// The member shares of a period are not in increasing order of household, workplace and unit, or one holds
    /// no household, names an organization with no account, or holds more hours than its group has there, or its
    /// group has no one member there (ADR348).
    Shares,
    /// The state read is not the one after the period closed.
    Period,
    /// The bytes of a book are not the canonical bytes of one.
    Wire,
}

impl Display for PayFightError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Arithmetic => write!(f, "a sum or product of the pay fight overflowed"),
            Self::NotMonetary => write!(f, "the pay fight read a state that holds no money"),
            Self::NoWage { site_id } => {
                write!(f, "a call names a workplace that pays no wage: {site_id:?}")
            }
            Self::Calls => write!(
                f,
                "the calls are not in increasing order of workplace and unit, or one asks for no step"
            ),
            Self::Funds => write!(
                f,
                "the funds are not in increasing order of workplace and unit, or one has no call or no account"
            ),
            Self::Dues => write!(
                f,
                "the dues are not in increasing order of organization, or one has no share or no account"
            ),
            Self::Shares => write!(
                f,
                "the member shares are out of order, or one is empty, has no account or passes its group's hours"
            ),
            Self::Period => write!(f, "the pay fight read a state of another period"),
            Self::Wire => write!(f, "the bytes are not the canonical bytes of a pay fight book"),
        }
    }
}

impl std::error::Error for PayFightError {}

/// Whether a household's pay at full work no longer covers its needs (PF5, condition 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoesWithout {
    /// Its pay at full work does not cover its needs: it goes without already.
    Yes,
    /// Its pay covers its needs, or nothing has shown that it does not.
    No,
}

/// What a household does with its people at one workplace in the next period.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stoppage {
    /// They withhold all their hours there.
    Stops,
    /// They work.
    Works,
}

/// One household's own accounts at one workplace, and what is asked there: all PF5 reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HouseholdWeighing {
    /// What is asked an hour above the rate; nothing when there is no call.
    pub rise: Currency,
    /// The money it holds.
    pub cash: Currency,
    /// What funds pay it this period.
    pub fund_pay: Currency,
    /// Whether it goes without already at full work.
    pub goes_without: GoesWithout,
    /// Its people's hours there a period.
    pub hours: u64,
    /// The rate of an hour there.
    pub rate: Currency,
    /// What stoppages there have cost it within the last year, its own periods out each its pay given up less what
    /// funds paid it.
    pub cost_within_year: Currency,
}

fn amount(micro: Option<i128>) -> Result<Currency, PayFightError> {
    micro
        .map(Currency::from_micro_units)
        .ok_or(PayFightError::Arithmetic)
}

/// A step of pay at the national figures: `NATIONAL_PAY_STEP_BPS` of `wage`, rounded down to the micro-unit.
///
/// # Errors
/// `Arithmetic` on overflow.
pub fn national_pay_step(wage: Currency) -> Result<Currency, PayFightError> {
    amount(
        wage.micro_units()
            .checked_mul(NATIONAL_PAY_STEP_BPS)
            .map(|product| product.div_euclid(BPS)),
    )
}

/// PF7: what one struck period cost a workplace's employer: the mean of the workplace's own profit over the last
/// thirteen periods in which no hours were withheld there (`unstruck`, oldest first; the periods there are, when
/// fewer), rounded down, less its profit in the struck period, and never less than nothing. A profit may be below
/// nothing, a loss; with no unstruck period the mean is nothing.
///
/// # Errors
/// `Arithmetic` on overflow.
pub fn struck_period_cost(
    unstruck: &[Currency],
    profit: Currency,
) -> Result<Currency, PayFightError> {
    let cost = usual_profit(unstruck)?
        .checked_sub(profit)
        .map_err(|_| PayFightError::Arithmetic)?;
    Ok(cost.max(Currency::from_micro_units(0)))
}

/// PF7's usual profit of a workplace: the mean of its own profit over the last thirteen periods in which no hours
/// were withheld there (`unstruck`, oldest first; the periods there are, when fewer), rounded down; nothing with no
/// unstruck period. A struck period that makes it costs the employer nothing.
///
/// # Errors
/// `Arithmetic` on overflow.
pub fn usual_profit(unstruck: &[Currency]) -> Result<Currency, PayFightError> {
    let year = usize::try_from(YEAR_PERIODS).map_err(|_| PayFightError::Arithmetic)?;
    mean(&unstruck[unstruck.len().saturating_sub(year)..])
}

/// The part of a workplace's usual profit its waged people's hours make (ADR363 R3, the Director's ruling of
/// 2026-12-15): an owner who works in the business, and the family who work it unpaid, cannot be struck, so where
/// they have hours on the rolls beside the waged people's the forecast expects a stoppage to stop the profit parted
/// by hours on the rolls, `waged_hours` of `all_hours`, rounded down to the micro-unit. Derived: both are hours the
/// state holds; no number is written. Where every hour there is waged, or none is on the rolls, the cost is
/// unchanged.
///
/// # Errors
/// `Arithmetic` on overflow.
pub fn waged_part_of_cost(
    cost: Currency,
    waged_hours: u64,
    all_hours: u64,
) -> Result<Currency, PayFightError> {
    if waged_hours >= all_hours {
        return Ok(cost);
    }
    amount(
        cost.micro_units()
            .checked_mul(i128::from(waged_hours))
            .map(|product| product.div_euclid(i128::from(all_hours))),
    )
}

/// The forecast's L: what a period with every waged hour withheld at a workplace is expected to cost its employer,
/// read the way the struck close will count it (ADR349 premise 3; the Director's card of 2026-12-15 18:27Z, "Count
/// the actual profit drop"; ADR363 director question R3.3, settled 2026-12-17). The close counts the actual fall of
/// the period's profit below the mean of `unstruck` ([`struck_period_cost`]). Where every hour on the rolls is
/// waged, or none is, the forecast expects no profit while struck, and L is the mean. Where owners or unpaid
/// family have hours on the rolls too they keep working, and their hours keep making their part of the profit: it
/// expects the profit to fall by the part the waged hours make of it, by hours on the rolls ([`waged_part_of_cost`]),
/// and L is that fall, applied once. Derived: the profits are the book's and the hours the state's; no number is
/// written.
///
/// # Errors
/// `Arithmetic` on overflow.
pub fn full_stoppage_cost(
    unstruck: &[Currency],
    waged_hours: u64,
    all_hours: u64,
) -> Result<Currency, PayFightError> {
    struck_period_cost(
        unstruck,
        full_stoppage_profit(unstruck, waged_hours, all_hours)?,
    )
}

/// The profit the forecast expects of a period with every waged hour at a workplace withheld, which the struck
/// close's own count ([`struck_period_cost`]) turns into [`full_stoppage_cost`]: nothing where every hour on the
/// rolls is waged, or none is; where owners or unpaid family work there too, the usual profit, never less than
/// nothing, less the part the waged hours make of it by hours on the rolls ([`waged_part_of_cost`], ADR363 R3.3).
///
/// # Errors
/// `Arithmetic` on overflow.
pub fn full_stoppage_profit(
    unstruck: &[Currency],
    waged_hours: u64,
    all_hours: u64,
) -> Result<Currency, PayFightError> {
    let usual = usual_profit(unstruck)?.max(Currency::from_micro_units(0));
    let stopped = waged_part_of_cost(usual, waged_hours, all_hours)?;
    usual
        .checked_sub(stopped)
        .map_err(|_| PayFightError::Arithmetic)
}

/// The mean of `amounts`, rounded down; nothing for none.
///
/// # Errors
/// `Arithmetic` on overflow.
fn mean(amounts: &[Currency]) -> Result<Currency, PayFightError> {
    if amounts.is_empty() {
        return Ok(Currency::from_micro_units(0));
    }
    let mut total = Currency::from_micro_units(0);
    for one in amounts {
        total = total
            .checked_add(*one)
            .map_err(|_| PayFightError::Arithmetic)?;
    }
    let count = i128::try_from(amounts.len()).map_err(|_| PayFightError::Arithmetic)?;
    Ok(Currency::from_micro_units(
        total.micro_units().div_euclid(count),
    ))
}

/// The hours a call's ask is priced on (PF7 as ADR349 R11 amends it, the Director's ruling of 2026-12-14): the mean
/// of `worked`, the waged hours worked in each of a workplace's last unstruck periods, the same periods L is the
/// mean of, rounded up to the whole hour, so a workplace that worked any hours asks on at least one. None where
/// there is no period or no hour worked in any: nothing to price an ask on. Exact integer arithmetic.
///
/// # Errors
/// `Arithmetic` on overflow.
pub fn mean_hours(worked: &[u64]) -> Result<Option<u64>, PayFightError> {
    let mut total = 0_u128;
    for hours in worked {
        total = total
            .checked_add(u128::from(*hours))
            .ok_or(PayFightError::Arithmetic)?;
    }
    if total == 0 {
        return Ok(None);
    }
    let periods = u128::try_from(worked.len()).map_err(|_| PayFightError::Arithmetic)?;
    let mean = total.div_ceil(periods);
    u64::try_from(mean)
        .map(Some)
        .map_err(|_| PayFightError::Arithmetic)
}

/// A year of what is asked: the rise of an hour on `hours` a period, for `YEAR_PERIODS` periods.
///
/// # Errors
/// `Arithmetic` on overflow.
pub fn year_of_ask(rise: Currency, hours: u64) -> Result<Currency, PayFightError> {
    let periods = i128::from(YEAR_PERIODS);
    amount(
        rise.micro_units()
            .checked_mul(i128::from(hours))
            .and_then(|period| period.checked_mul(periods)),
    )
}

/// PF7: the employer gives way when what stoppages at the workplace have cost it within the last year, the
/// workplace's own lost profit, is more than a year of what is asked.
#[must_use]
pub fn employer_gives_way(count: Currency, year_of_ask: Currency) -> bool {
    count > year_of_ask
}

/// PF5: a household's people at a workplace stop, or stay out, while all three hold: something is asked there; it
/// has money of its own, or a fund pays it, or it goes without already at full work; and what stoppages there have
/// cost it within the last year, with what this period would cost it (its pay there less what funds pay it, never
/// less than nothing), is less than a year of what is asked on its own hours.
///
/// # Errors
/// `Arithmetic` on overflow.
pub fn household_stops(weighing: &HouseholdWeighing) -> Result<Stoppage, PayFightError> {
    let nothing = Currency::from_micro_units(0);
    let asked = weighing.rise > nothing;
    let can_go_without = weighing.cash > nothing
        || weighing.fund_pay > nothing
        || weighing.goes_without == GoesWithout::Yes;
    let pay = amount(
        weighing
            .rate
            .micro_units()
            .checked_mul(i128::from(weighing.hours)),
    )?;
    let this_period = pay
        .checked_sub(weighing.fund_pay)
        .map_err(|_| PayFightError::Arithmetic)?
        .max(nothing);
    let cost = weighing
        .cost_within_year
        .checked_add(this_period)
        .map_err(|_| PayFightError::Arithmetic)?;
    let worth_it = cost < year_of_ask(weighing.rise, weighing.hours)?;
    Ok(if asked && can_go_without && worth_it {
        Stoppage::Stops
    } else {
        Stoppage::Works
    })
}
