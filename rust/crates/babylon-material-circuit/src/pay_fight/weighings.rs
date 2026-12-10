//! The weighings themselves, on amounts a caller reads from one side's own accounts: PF7's count of an employer and
//! PF5's three conditions of a household. No rule compares an amount with a constant that sets where the answer
//! turns: each side compares its own losses with a year of what is asked.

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

/// PF7: what one struck period cost an employer: the mean of what its workplaces paid it over the last thirteen
/// periods in which no hours were withheld there (`unstruck`, oldest first; the periods there are, when fewer),
/// rounded down, less what they paid it in the struck period, and never less than nothing. With no unstruck
/// period the mean is nothing.
///
/// # Errors
/// `Arithmetic` on overflow.
pub fn struck_period_cost(
    unstruck: &[Currency],
    paid: Currency,
) -> Result<Currency, PayFightError> {
    let year = usize::try_from(YEAR_PERIODS).map_err(|_| PayFightError::Arithmetic)?;
    let last = &unstruck[unstruck.len().saturating_sub(year)..];
    let mean = mean(last)?;
    let cost = mean
        .checked_sub(paid)
        .map_err(|_| PayFightError::Arithmetic)?;
    Ok(cost.max(Currency::from_micro_units(0)))
}

/// The mean of `amounts`, rounded down; nothing for none.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(crate) fn mean(amounts: &[Currency]) -> Result<Currency, PayFightError> {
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

/// PF7: a struck period's cost shared among the employer's workplaces struck in it, by what each had been paying it
/// (`weights`, in workplace order). Each share is rounded down and the micro-units left go one each to the
/// workplaces in order, so the shares add up to the cost. Where none had been paying anything, or a weight is
/// below nothing, they share it equally; a workplace struck alone takes the whole.
///
/// # Errors
/// `Arithmetic` on overflow.
pub fn share_cost(
    cost: Currency,
    weights: &[(SiteId, Currency)],
) -> Result<Vec<(SiteId, Currency)>, PayFightError> {
    let mut total: u128 = 0;
    let mut parts = Vec::with_capacity(weights.len());
    for (site, weight) in weights {
        let weight = u128::try_from(weight.micro_units()).unwrap_or(0);
        total = total.checked_add(weight).ok_or(PayFightError::Arithmetic)?;
        parts.push((*site, weight));
    }
    if total == 0 {
        for part in &mut parts {
            part.1 = 1;
        }
        total = u128::try_from(parts.len()).map_err(|_| PayFightError::Arithmetic)?;
    }
    let mut shares = Vec::with_capacity(parts.len());
    let mut given: i128 = 0;
    for (site, weight) in &parts {
        let share = cost
            .floor_weighted_share(*weight, total)
            .ok_or(PayFightError::Arithmetic)?;
        given = given
            .checked_add(share.micro_units())
            .ok_or(PayFightError::Arithmetic)?;
        shares.push((*site, share));
    }
    let mut left = cost
        .micro_units()
        .checked_sub(given)
        .ok_or(PayFightError::Arithmetic)?;
    for (_, share) in &mut shares {
        if left <= 0 {
            break;
        }
        *share = amount(share.micro_units().checked_add(1))?;
        left -= 1;
    }
    Ok(shares)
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

/// PF7: the employer gives way when what stoppages there have cost it within the last year is more than a year of
/// what is asked.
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
