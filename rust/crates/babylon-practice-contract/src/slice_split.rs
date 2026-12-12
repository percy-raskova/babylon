//! The exact split of a household group's figures at a workplace over its slices (ADR348 R2).
//!
//! A group at a workplace and unit carries its workers there, their hours on the rolls, the pay
//! they earned in a period and that pay net of the wage tax to come, and the group carries its
//! households and its cash. A slice of k households is k of those workers (one worker a
//! household, Designed under Amendment AO). Each figure is split over the slices, in the order
//! given, by cumulative floors (`babylon_kernel::shares`): the workplace's figures over the
//! group's workers there, the household figures over its households. The slices and the rest of
//! the group sum to the group in every field, the remainder of each floor falls after it and last
//! to the rest, and the same input always gives the same parts.
//!
//! The split reads a period in which every part of the group did alike. Where a member share
//! stopped while the rest worked, its pay is the close's own figure for it, not a split.

use std::fmt::{Display, Formatter, Result as FmtResult};

use babylon_kernel::shares::cumulative_floor_shares;

/// What a household group holds at one workplace and unit, and of its own, that its slices share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PoolFigures {
    /// Its workers at the workplace.
    pub workers: u64,
    /// Its households.
    pub households: u64,
    /// Its workers' hours on the rolls there a period.
    pub hours: u64,
    /// The pay its workers there earned in the period, in micros.
    pub pay_micros: i128,
    /// That pay net of the wage tax to come, in micros.
    pub net_pay_micros: i128,
    /// The cash of its account, in micros.
    pub cash_micros: i128,
}

/// A group's figures split over its slices: each slice's, in the order given, and the rest's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolSplit {
    pub slices: Vec<PoolFigures>,
    pub rest: PoolFigures,
}

/// Why a split is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliceSplitError {
    /// An amount of money is negative.
    NegativeMoney,
    /// A sum or a product left its range.
    Overflow,
}

impl Display for SliceSplitError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        write!(formatter, "slice split: {self:?}")
    }
}

impl std::error::Error for SliceSplitError {}

fn whole(total: u128, slices: &[u64], base: u64) -> Result<(Vec<u128>, u128), SliceSplitError> {
    let shares = cumulative_floor_shares(total, slices, base).ok_or(SliceSplitError::Overflow)?;
    Ok((shares.parts, shares.rest))
}

fn hours(total: u64, slices: &[u64], base: u64) -> Result<(Vec<u64>, u64), SliceSplitError> {
    let (parts, rest) = whole(u128::from(total), slices, base)?;
    let narrow = |value: u128| u64::try_from(value).map_err(|_| SliceSplitError::Overflow);
    Ok((
        parts.into_iter().map(narrow).collect::<Result<_, _>>()?,
        narrow(rest)?,
    ))
}

fn money(total: i128, slices: &[u64], base: u64) -> Result<(Vec<i128>, i128), SliceSplitError> {
    let total = u128::try_from(total).map_err(|_| SliceSplitError::NegativeMoney)?;
    let (parts, rest) = whole(total, slices, base)?;
    let narrow = |value: u128| i128::try_from(value).map_err(|_| SliceSplitError::Overflow);
    Ok((
        parts.into_iter().map(narrow).collect::<Result<_, _>>()?,
        narrow(rest)?,
    ))
}

/// Split `pool` over slices of `slices[i]` households each, in order (ADR348 R2).
///
/// Workers, hours and pay are split over the group's workers at the workplace; households and
/// cash over its households. Where the slices hold more households than a base, the base is
/// theirs. A slice's workers and households are its own count while the group has them.
///
/// # Errors
///
/// `NegativeMoney` for a negative amount; `Overflow` when a sum or product leaves its range.
pub fn split_pool(pool: &PoolFigures, slices: &[u64]) -> Result<PoolSplit, SliceSplitError> {
    let (workers, rest_workers) = hours(pool.workers, slices, pool.workers)?;
    let (households, rest_households) = hours(pool.households, slices, pool.households)?;
    let (on_rolls, rest_hours) = hours(pool.hours, slices, pool.workers)?;
    let (pay, rest_pay) = money(pool.pay_micros, slices, pool.workers)?;
    let (net, rest_net) = money(pool.net_pay_micros, slices, pool.workers)?;
    let (cash, rest_cash) = money(pool.cash_micros, slices, pool.households)?;
    let parts = (0..slices.len())
        .map(|index| PoolFigures {
            workers: workers[index],
            households: households[index],
            hours: on_rolls[index],
            pay_micros: pay[index],
            net_pay_micros: net[index],
            cash_micros: cash[index],
        })
        .collect();
    Ok(PoolSplit {
        slices: parts,
        rest: PoolFigures {
            workers: rest_workers,
            households: rest_households,
            hours: rest_hours,
            pay_micros: rest_pay,
            net_pay_micros: rest_net,
            cash_micros: rest_cash,
        },
    })
}
