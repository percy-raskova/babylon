//! What moved between the things of the game in one closed turn, as one graph (ADR571).
//!
//! A vertex is a thing: a workplace, a household group, a company, a government, a place. An arrow carries a whole
//! amount of one kind from one thing to another. A screen is a map out of the vertices: it stands several things in
//! one spot and forgets which was which. [`Flows::along`] is what the graph becomes on that screen.
//!
//! Amounts are extensive in Lawvere's sense ("Categories of Space and of Quantity"): they go forward along a map, by
//! adding. A price or a rate is intensive: it comes back along a map, and it is never added. So a rate on a screen is
//! one sum over another, and never the mean of the rates under it.

mod flows;
#[cfg(test)]
mod played_tests;
#[cfg(test)]
mod tests;

pub use flows::{BothWays, Flows, TooLarge};
