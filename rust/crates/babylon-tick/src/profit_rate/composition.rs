//! The hours of one site's period, or of a group of sites summed, and the rates read from them.
//!
//! Every figure is micro-hours (`u128`), never money. Surplus value is signed: living labour can be less
//! than the hours that came back to the workers through their wages. Each rate is parts per million (`i128`),
//! `None` when its denominator is zero.

/// Parts in a million: the scale of every rate.
pub const PARTS_PER_MILLION: i128 = 1_000_000;

/// What a site is to the reading: a workplace of a process, a merchant that only hands goods on, or neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SiteKind {
    /// A site the catalog gives at least one process.
    Producing,
    /// A merchant site with no process: its hours are commercial labour (Capital III ch. 17).
    Merchant,
    /// Any other site: it holds stock or pays wages, and runs no process.
    Other,
}

/// The hours of one period: living labour, the constant capital it used up and advanced, the variable
/// capital that came back to the workers, and the capacity behind them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HoursComposition {
    /// L: hours worked in production, maintenance and installation.
    pub living: u128,
    /// Hours merchants added handing goods on: commercial labour, apart from L.
    pub handling: u128,
    /// c: the hours of inputs, equipment wear and maintenance that production used up.
    pub constant_used: u128,
    /// c as the pure recorded ledger reads it, without the opening estimate.
    pub constant_used_recorded: u128,
    /// v: the hours in what reached households paid for with wages, shared out by the wages each site accrued.
    pub variable: u128,
    /// K: the hours held at the close in equipment, installations, maintenance service and the sites' stock.
    pub capital_advanced: u128,
    /// K as the pure recorded ledger reads it, without the opening estimate.
    pub capital_advanced_recorded: u128,
    /// Batches produced.
    pub produced_batches: u128,
    /// Batches a period of the capacity usable at the period's opening, where the catalog states it.
    pub capacity_batches: u128,
    /// Batches produced by processes whose capacity is stated.
    pub produced_within_capacity: u128,
}

/// `numerator / denominator` in parts per million, truncated toward zero; `None` for a zero denominator or
/// a figure beyond `i128`.
fn ppm(numerator: i128, denominator: u128) -> Option<i128> {
    if denominator == 0 {
        return None;
    }
    numerator
        .checked_mul(PARTS_PER_MILLION)?
        .checked_div(i128::try_from(denominator).ok()?)
}

fn signed(hours: u128) -> Option<i128> {
    i128::try_from(hours).ok()
}

impl HoursComposition {
    /// The sum of two compositions; `None` when a figure overflows.
    #[must_use]
    pub fn checked_add(self, other: Self) -> Option<Self> {
        Some(Self {
            living: self.living.checked_add(other.living)?,
            handling: self.handling.checked_add(other.handling)?,
            constant_used: self.constant_used.checked_add(other.constant_used)?,
            constant_used_recorded: self
                .constant_used_recorded
                .checked_add(other.constant_used_recorded)?,
            variable: self.variable.checked_add(other.variable)?,
            capital_advanced: self.capital_advanced.checked_add(other.capital_advanced)?,
            capital_advanced_recorded: self
                .capital_advanced_recorded
                .checked_add(other.capital_advanced_recorded)?,
            produced_batches: self.produced_batches.checked_add(other.produced_batches)?,
            capacity_batches: self.capacity_batches.checked_add(other.capacity_batches)?,
            produced_within_capacity: self
                .produced_within_capacity
                .checked_add(other.produced_within_capacity)?,
        })
    }

    /// s = L − v.
    #[must_use]
    pub fn surplus(&self) -> Option<i128> {
        signed(self.living)?.checked_sub(signed(self.variable)?)
    }

    /// s / v.
    #[must_use]
    pub fn rate_of_surplus_value(&self) -> Option<i128> {
        ppm(self.surplus()?, self.variable)
    }

    /// c / v: the organic composition of the period's flow.
    #[must_use]
    pub fn organic_composition(&self) -> Option<i128> {
        ppm(signed(self.constant_used)?, self.variable)
    }

    /// K / v.
    #[must_use]
    pub fn capital_to_variable(&self) -> Option<i128> {
        ppm(signed(self.capital_advanced)?, self.variable)
    }

    /// K / L: the composition in hours, of the stock advanced to the hours worked.
    #[must_use]
    pub fn capital_to_living(&self) -> Option<i128> {
        ppm(signed(self.capital_advanced)?, self.living)
    }

    /// s / (c + v): the rate of profit on cost price.
    #[must_use]
    pub fn profit_rate_on_cost(&self) -> Option<i128> {
        ppm(
            self.surplus()?,
            self.constant_used.checked_add(self.variable)?,
        )
    }

    /// s / (K + v): the rate of profit on capital advanced.
    #[must_use]
    pub fn profit_rate_on_capital(&self) -> Option<i128> {
        ppm(
            self.surplus()?,
            self.capital_advanced.checked_add(self.variable)?,
        )
    }

    /// Produced batches over capacity, of the processes whose capacity is stated.
    #[must_use]
    pub fn utilisation(&self) -> Option<i128> {
        ppm(
            signed(self.produced_within_capacity)?,
            self.capacity_batches,
        )
    }

    /// The part of K that still rests on the opening estimate.
    #[must_use]
    pub fn estimate_share_of_capital(&self) -> Option<i128> {
        let rest = self
            .capital_advanced
            .checked_sub(self.capital_advanced_recorded)?;
        ppm(signed(rest)?, self.capital_advanced)
    }

    /// The part of c that still rests on the opening estimate.
    #[must_use]
    pub fn estimate_share_of_constant(&self) -> Option<i128> {
        let rest = self
            .constant_used
            .checked_sub(self.constant_used_recorded)?;
        ppm(signed(rest)?, self.constant_used)
    }
}

#[cfg(test)]
#[path = "composition_tests.rs"]
mod tests;
