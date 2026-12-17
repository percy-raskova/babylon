//! The odds a keyed draw was taken from, as a decision body records them (ADR340 D4, PER-403).
//!
//! Amendment AJ keys every draw by the session name and the seed, so a replay draws the same
//! value. A decision whose resolution drew one records here the distribution the draw was
//! taken from, each outcome with its chance as an exact fraction, and the outcome drawn. God
//! mode shows it; the organizer's own view never does.
//!
//! Everything here is a pure value: no graph mutation and no I/O.

use std::fmt::{Display, Formatter, Result as FormatResult};

use serde::{Deserialize, Serialize};

/// Why recorded odds are not a whole distribution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawOddsError {
    /// The draw has no slot name.
    NoSlot,
    /// No outcome is listed.
    NoOutcome,
    /// A chance is not a fraction above zero and at most one.
    Fraction,
    /// The outcomes are not listed once each in rising order.
    OutcomeOrder,
    /// The chances do not sum to exactly one.
    NotWhole,
    /// The outcome drawn is not one of those listed.
    DrawnNotListed,
    /// The exact sum does not fit the arithmetic.
    Arithmetic,
}

impl Display for DrawOddsError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        write!(f, "draw odds: {self:?}")
    }
}

impl std::error::Error for DrawOddsError {}

/// One outcome of a draw and its chance, the exact fraction `numerator / denominator`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrawOutcomeOdds {
    pub outcome: u64,
    pub numerator: u64,
    pub denominator: u64,
}

/// The distribution one keyed draw was taken from and the outcome it drew.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrawOdds {
    /// The draw's Amendment AN slot, as the outcome event's draw names it.
    pub slot: String,
    /// Every outcome the draw could give, once each in rising order.
    pub outcomes: Vec<DrawOutcomeOdds>,
    /// The outcome drawn, one of `outcomes`.
    pub drawn: u64,
}

const fn greatest_common_divisor(mut left: u128, mut right: u128) -> u128 {
    while right != 0 {
        let rest = left % right;
        left = right;
        right = rest;
    }
    left
}

impl DrawOdds {
    /// Check that the odds are a whole distribution: a slot, at least one outcome, each listed
    /// once in rising order with a chance above zero and at most one, the chances summing to
    /// exactly one, and the drawn outcome among them.
    ///
    /// # Errors
    ///
    /// Returns the first [`DrawOddsError`] the odds give.
    pub fn validate(&self) -> Result<(), DrawOddsError> {
        if self.slot.is_empty() {
            return Err(DrawOddsError::NoSlot);
        }
        if self.outcomes.is_empty() {
            return Err(DrawOddsError::NoOutcome);
        }
        // The running sum as a fraction in lowest terms.
        let (mut sum, mut over) = (0_u128, 1_u128);
        let mut last = None;
        for row in &self.outcomes {
            if row.numerator == 0 || row.numerator > row.denominator {
                return Err(DrawOddsError::Fraction);
            }
            if last.is_some_and(|last| last >= row.outcome) {
                return Err(DrawOddsError::OutcomeOrder);
            }
            last = Some(row.outcome);
            let denominator = u128::from(row.denominator);
            let common = over / greatest_common_divisor(over, denominator);
            let scaled = common
                .checked_mul(denominator)
                .ok_or(DrawOddsError::Arithmetic)?;
            let total = sum
                .checked_mul(scaled / over)
                .zip(u128::from(row.numerator).checked_mul(common))
                .and_then(|(left, right)| left.checked_add(right))
                .ok_or(DrawOddsError::Arithmetic)?;
            let shared = greatest_common_divisor(total, scaled);
            (sum, over) = (total / shared, scaled / shared);
        }
        if (sum, over) != (1, 1) {
            return Err(DrawOddsError::NotWhole);
        }
        if !self.outcomes.iter().any(|row| row.outcome == self.drawn) {
            return Err(DrawOddsError::DrawnNotListed);
        }
        Ok(())
    }
}
