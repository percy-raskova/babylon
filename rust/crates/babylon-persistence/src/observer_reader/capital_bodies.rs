//! The rate of profit of one committed period, as the graph's `CAPITAL_BODY` nodes hold it (ADR396).
//!
//! The capital reading summed the hours and `economics/rate-of-profit` worked out the rates; this module
//! only decodes them, and works out no rate of its own, so the player sees what the rule of the game says.
//! Hours, people and workplaces are the exact integers stored; a rate is given in parts per million,
//! rounded to the nearest. An amount or a rate that is not of that shape refuses the reading.

use super::class_graph::{self, Reading, REFUSED};
use std::collections::BTreeMap;

/// What every capital body's local name starts with.
pub(super) const PREFIX: &str = "capital-body-";

/// The largest rate read, in whole units: past it the parts per million would leave a `u64`'s exact range
/// of a binary64. No economy comes near it.
const LARGEST_RATE: f64 = 1.0e9;

/// The rates of one capital body for one period, in parts per million.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CapitalRates {
    /// r = s / (K + v): the surplus hours over the hours advanced as machines, stock and wages.
    pub profit_ppm: i64,
    /// K / v: the hours held as machines and stock over the hours the wages brought back.
    pub composition_ppm: i64,
    /// s / v: the surplus hours over the hours the wages brought back.
    pub exploitation_ppm: i64,
}

/// One capital body for one period: the sums over the workplaces of its scope that make goods.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CapitalBody {
    /// L: hours worked in production, maintenance and installation.
    pub hours_worked: u64,
    /// c: hours in the inputs and the machine wear used up.
    pub hours_used: u64,
    /// v: hours in what the wages brought back.
    pub hours_paid: u64,
    /// K: hours held as machines, installations in progress and stock.
    pub hours_advanced: u64,
    /// Hours on the clock, working or idle.
    pub hours_attended: u64,
    /// Hours of the period's work that machines took over since the opening.
    pub hours_replaced: u64,
    /// People employed at the close.
    pub people: u64,
    pub workplaces: u64,
    /// The workplaces that made goods past the opening's technique.
    pub workplaces_mechanized: u64,
    /// The jobs the hours machines took over would fill at the hours a job is on the clock, rounded.
    pub jobs_replaced: u64,
    pub now: CapitalRates,
    /// The rates and the jobs of the period before; `None` in the first period read.
    pub before: Option<(CapitalRates, u64)>,
    /// The rates of the first period read.
    pub first: CapitalRates,
}

impl CapitalBody {
    /// Whether any wage or capital stood behind the period, so that it has a rate at all.
    #[must_use]
    pub const fn has_rate(&self) -> bool {
        self.hours_paid > 0 || self.hours_advanced > 0
    }
}

/// The four capital bodies of one period.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CapitalReading {
    pub world: CapitalBody,
    /// The counties of the country.
    pub country: CapitalBody,
    /// Every workplace outside the country's counties.
    pub abroad: CapitalBody,
    /// The county the game is played in.
    pub home_county: CapitalBody,
}

/// The stored bits of the capital bodies' fields, by body and then by field, each without its prefix.
pub type StoredCapital = BTreeMap<String, BTreeMap<String, u64>>;

fn stored(body: &BTreeMap<String, u64>, field: &str) -> Reading<u64> {
    body.get(field).copied().ok_or(REFUSED)
}

/// `value × scale` rounded to the nearest integer, by magnitude and sign.
fn rounded(bits: u64, scale: f64) -> Reading<(u64, bool)> {
    let value = f64::from_bits(bits);
    if !value.is_finite() || value.abs() > LARGEST_RATE {
        return Err(REFUSED);
    }
    let magnitude = (value.abs() * scale).round();
    Ok((
        class_graph::exact_integer(magnitude.to_bits())?,
        value < 0.0,
    ))
}

fn parts_per_million(body: &BTreeMap<String, u64>, field: &str) -> Reading<i64> {
    let (magnitude, negative) = rounded(stored(body, field)?, 1.0e6)?;
    let magnitude = i64::try_from(magnitude).map_err(|_| REFUSED)?;
    Ok(if negative { -magnitude } else { magnitude })
}

/// A count the rule worked out by division, rounded; below zero refuses.
fn jobs(body: &BTreeMap<String, u64>, field: &str) -> Reading<u64> {
    match rounded(stored(body, field)?, 1.0)? {
        (jobs, false) | (jobs @ 0, true) => Ok(jobs),
        _ => Err(REFUSED),
    }
}

fn rates(body: &BTreeMap<String, u64>, suffix: &str) -> Reading<CapitalRates> {
    let rate = |field: &str| parts_per_million(body, &format!("{field}{suffix}"));
    Ok(CapitalRates {
        profit_ppm: rate("profit-rate")?,
        composition_ppm: rate("composition")?,
        exploitation_ppm: rate("exploitation")?,
    })
}

fn read_body(body: &BTreeMap<String, u64>) -> Reading<CapitalBody> {
    let whole = |field: &str| class_graph::exact_integer(stored(body, field)?);
    Ok(CapitalBody {
        hours_worked: whole("hours-worked")?,
        hours_used: whole("hours-used")?,
        hours_paid: whole("hours-paid")?,
        hours_advanced: whole("hours-advanced")?,
        hours_attended: whole("hours-attended")?,
        hours_replaced: whole("hours-replaced")?,
        people: whole("people")?,
        workplaces: whole("workplaces")?,
        workplaces_mechanized: whole("workplaces-mechanized")?,
        jobs_replaced: jobs(body, "jobs-replaced")?,
        now: rates(body, "")?,
        before: if whole("periods-read")? > 1 {
            Some((rates(body, "-before")?, jobs(body, "jobs-replaced-before")?))
        } else {
            None
        },
        first: rates(body, "-first")?,
    })
}

/// The four bodies of a period, or none at all for a period kept before they were seeded.
///
/// # Errors
/// `InvalidProjection` when a body or a field is missing, or an amount has another shape.
pub(super) fn read(stored: &StoredCapital) -> Reading<Option<CapitalReading>> {
    if stored.is_empty() {
        return Ok(None);
    }
    let body = |name: &str| read_body(stored.get(name).ok_or(REFUSED)?);
    Ok(Some(CapitalReading {
        world: body("world")?,
        country: body("country")?,
        abroad: body("abroad")?,
        home_county: body("county-26163")?,
    }))
}

#[cfg(test)]
#[path = "capital_bodies_tests.rs"]
mod tests;
