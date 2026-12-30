//! What moved between the things of the game in one closed turn, as one graph (ADR571).
//!
//! A vertex is a thing: a workplace, a household group, a company, a government, a place. An arrow carries a whole
//! amount of one kind from one thing to another. A screen is a map out of the vertices: it stands several things in
//! one spot and forgets which was which. [`Flows::along`] is what the graph becomes on that screen.
//!
//! Amounts are extensive in Lawvere's sense ("Categories of Space and of Quantity"): they go forward along a map, by
//! adding. A price or a rate is intensive: it comes back along a map, and it is never added. So a rate on a screen is
//! one sum over another, and never the mean of the rates under it.

use std::collections::BTreeMap;

/// A sum that no longer fits the number that holds it. No amount is ever cut down to fit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooLarge;

impl std::fmt::Display for TooLarge {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a sum of a turn's flows is larger than the game can count")
    }
}

impl std::error::Error for TooLarge {}

/// What came into a thing and what left it. An arrow from a thing to itself counts in both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BothWays {
    pub into: u128,
    pub out: u128,
}

/// Whole amounts from one thing to another, by kind. A pair with nothing between it is absent, so two graphs are
/// equal when every amount is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flows<V, K>(BTreeMap<(V, V, K), u128>);

impl<V, K> Default for Flows<V, K> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<V: Clone + Ord, K: Clone + Ord> Flows<V, K> {
    /// Adds the arrows up.
    /// # Errors
    /// Refuses a sum that does not fit.
    pub fn gather(arrows: impl IntoIterator<Item = (V, V, K, u128)>) -> Result<Self, TooLarge> {
        let mut flows = Self::default();
        for (from, to, kind, amount) in arrows {
            flows.add(from, to, kind, amount)?;
        }
        Ok(flows)
    }

    /// Adds one arrow.
    /// # Errors
    /// Refuses a sum that does not fit.
    pub fn add(&mut self, from: V, to: V, kind: K, amount: u128) -> Result<(), TooLarge> {
        if amount > 0 {
            let sum = self.0.entry((from, to, kind)).or_default();
            *sum = sum.checked_add(amount).ok_or(TooLarge)?;
        }
        Ok(())
    }

    /// Every arrow, by where it leaves, where it arrives and what it carries.
    pub fn arrows(&self) -> impl Iterator<Item = (&V, &V, &K, u128)> {
        self.0
            .iter()
            .map(|((from, to, kind), amount)| (from, to, kind, *amount))
    }

    /// What the graph becomes where `spot` stands its things and `word` names its kinds: every arrow goes along, and
    /// arrows that fall together add up. Nothing is lost: what stays inside one spot is an arrow from it to itself.
    /// # Errors
    /// Refuses a sum that does not fit.
    pub fn along<W: Clone + Ord, L: Clone + Ord>(
        &self,
        spot: impl Fn(&V) -> W,
        word: impl Fn(&K) -> L,
    ) -> Result<Flows<W, L>, TooLarge> {
        Flows::gather(
            self.arrows()
                .map(|(from, to, kind, amount)| (spot(from), spot(to), word(kind), amount)),
        )
    }

    /// What came into each thing and what left it, of every kind together.
    /// # Errors
    /// Refuses a sum that does not fit.
    pub fn both_ways(&self) -> Result<BTreeMap<V, BothWays>, TooLarge> {
        let mut ends = BTreeMap::<V, BothWays>::new();
        for (from, to, _, amount) in self.arrows() {
            let left = &mut ends.entry(from.clone()).or_default().out;
            *left = left.checked_add(amount).ok_or(TooLarge)?;
            let came = &mut ends.entry(to.clone()).or_default().into;
            *came = came.checked_add(amount).ok_or(TooLarge)?;
        }
        Ok(ends)
    }

    /// The arrows with an end at `thing`.
    #[must_use]
    pub fn touching(&self, thing: &V) -> Self {
        Self(
            self.0
                .iter()
                .filter(|((from, to, _), _)| from == thing || to == thing)
                .map(|(arrow, amount)| (arrow.clone(), *amount))
                .collect(),
        )
    }

    /// The whole of what moved.
    /// # Errors
    /// Refuses a sum that does not fit.
    pub fn all(&self) -> Result<u128, TooLarge> {
        self.0
            .values()
            .try_fold(0_u128, |sum, amount| sum.checked_add(*amount))
            .ok_or(TooLarge)
    }
}

#[cfg(test)]
mod played_tests;
#[cfg(test)]
mod tests;
