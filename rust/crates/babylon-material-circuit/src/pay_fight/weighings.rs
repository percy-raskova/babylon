//! The weighings themselves, on amounts a caller reads from one side's own accounts: PF7's count of a workplace's
//! lost profit and PF5's three conditions of a household. No rule compares an amount with a constant that sets
//! where the answer turns: each side compares its own losses with a year of what is asked.

use crate::{MaterialCatalog, MaterialCircuitTransition, SiteId};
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

/// The finished goods a workplace holds against what it sends in a period, in [`Self::PERIOD`]ths of a period.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct StockCover(pub u64);

impl StockCover {
    /// One period's sales.
    pub const PERIOD: u64 = 10_000;

    /// What `held` covers of the periods that each send `sent`: nothing where none was sent, as no sale is lost.
    #[must_use]
    pub fn of(held: u64, sent: u64) -> Self {
        let parts = u128::from(held) * u128::from(Self::PERIOD);
        Self(
            parts
                .checked_div(u128::from(sent))
                .map_or(0, |cover| u64::try_from(cover).unwrap_or(u64::MAX)),
        )
    }
}

/// What each maker of `transition` sold from goods made before the period, against what it meant to make in it.
///
/// # Errors
/// `Wire` for a plan of a process the catalog does not hold or no production receipt answers.
pub fn sold_from_stock(
    catalog: &MaterialCatalog,
    transition: &MaterialCircuitTransition,
) -> Result<Vec<(SiteId, StockCover)>, PayFightError> {
    transition
        .production_plans
        .iter()
        .map(|plan| {
            let output = catalog
                .process_outputs
                .iter()
                .find(|row| row.process_id == plan.process_id)
                .ok_or(PayFightError::Wire)?;
            let (planned, produced) = transition
                .production
                .iter()
                .find(|row| row.process_id == plan.process_id)
                .map_or((0, 0), |row| (row.planned_batches, row.produced_batches));
            let goods = |batches: u64| {
                batches
                    .checked_mul(output.quantity_per_batch)
                    .ok_or(PayFightError::Arithmetic)
            };
            let sold = plan.dispatched_quantity.saturating_sub(goods(produced)?);
            Ok((plan.site_id, StockCover::of(sold, goods(planned)?)))
        })
        .collect()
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
/// read the way the struck close will count it (ADR349 premise 3 and R13; the Director, 2026-12-24: a strike costs
/// its employer what the walkout stops). The close counts the fall of that profit below the mean of `unstruck`
/// ([`struck_period_cost`]). A stopped workplace sells nothing it
/// makes, and its machines still age (ADR371): their wear of a period, `wear`, which its product no longer carries,
/// is a cost of the period (ADR406). So where every hour on the rolls is waged, or none is, L is the mean and the
/// wear. Where owners or unpaid family have hours on the rolls too they keep working, and their hours keep making
/// their part of the product: L is the part the waged hours make of the profit and the wear, by hours on the rolls
/// ([`waged_part_of_cost`]), applied once. Derived: the profits are the book's, the wear is the receipts' and the
/// hours the state's; no number is written.
///
/// # Errors
/// `Arithmetic` on overflow.
pub fn full_stoppage_cost(
    unstruck: &[Currency],
    wear: Currency,
    waged_hours: u64,
    all_hours: u64,
) -> Result<Currency, PayFightError> {
    struck_period_cost(
        unstruck,
        full_stoppage_profit(unstruck, wear, waged_hours, all_hours)?,
    )
}

/// The profit the forecast expects of a period with every waged hour at a workplace withheld, which the struck
/// close's own count ([`struck_period_cost`]) turns into [`full_stoppage_cost`]: the usual profit less the part the
/// waged hours make, by hours on the rolls ([`waged_part_of_cost`], ADR363 R3.3), of that profit and of the `wear`
/// it is made over (ADR406). Where every hour on the rolls is waged, or none is, that is a loss of the wear. A
/// workplace whose usual loss is more than its wear loses nothing more by a stoppage.
///
/// # Errors
/// `Arithmetic` on overflow.
pub fn full_stoppage_profit(
    unstruck: &[Currency],
    wear: Currency,
    waged_hours: u64,
    all_hours: u64,
) -> Result<Currency, PayFightError> {
    let usual = usual_profit(unstruck)?;
    let made = usual
        .checked_add(wear)
        .map_err(|_| PayFightError::Arithmetic)?
        .max(Currency::from_micro_units(0));
    let stopped = waged_part_of_cost(made, waged_hours, all_hours)?;
    usual
        .checked_sub(stopped)
        .map_err(|_| PayFightError::Arithmetic)
}

/// The part of a workplace's product its waged hours make, by hours on the rolls, in [`StockCover::PERIOD`]ths:
/// all of it where every hour on the rolls is waged, or none is ([`waged_part_of_cost`]).
///
/// # Errors
/// `Arithmetic` on overflow.
pub fn waged_product(waged_hours: u64, all_hours: u64) -> Result<u64, PayFightError> {
    let period = Currency::from_micro_units(i128::from(StockCover::PERIOD));
    let part = waged_part_of_cost(period, waged_hours, all_hours)?;
    u64::try_from(part.micro_units()).map_err(|_| PayFightError::Arithmetic)
}

/// The profit of a struck period that sells `covered` of a usual period's sales, in [`StockCover::PERIOD`]ths, from
/// finished goods made before it: a full stoppage's, `stopped`, and that part of the `usual` profit (ADR406 R3).
/// The goods carry the wear they were made with, so the wear of the machines now idle stays a cost. A workplace
/// with a usual loss gains nothing by selling.
///
/// # Errors
/// `Arithmetic` on overflow.
pub fn profit_from_stock(
    stopped: Currency,
    usual: Currency,
    covered: u64,
) -> Result<Currency, PayFightError> {
    let kept = usual
        .micro_units()
        .max(0)
        .checked_mul(i128::from(covered))
        .map(|scaled| scaled / i128::from(StockCover::PERIOD));
    amount(kept.and_then(|kept| stopped.micro_units().checked_add(kept)))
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
