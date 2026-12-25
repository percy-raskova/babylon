//! An opposition measured from its two sides, exactly (ADR361 O1, O2 and O5; ADR420 K3 and K6).
//!
//! An opposition has two poles, A and B, and the members it reads. Each member gives a pair of
//! amounts in one unit, zero or more. From the pairs come two readings. The balance,
//! `(B - A) / (A + B)`, says which pole leads and how far. The gap, the sum of every member's
//! `|b - a|` over `A + B`, says how much of what is engaged is out of balance member by member, so
//! members that lean opposite ways in equal measure balance at zero and keep their gap.
//!
//! The parts of a whole read the same way: a whole's pair is the sum of its members' pairs. The
//! balance is then the same however the members are gathered into parts, and the gap never grows as
//! parts are added into wholes. What it loses is the contradiction inside the parts.
//!
//! Every amount is a whole number and every reading an exact fraction. A sum past 128 bits is
//! refused. A display may round a reading; a rule never does.

use std::fmt::{Display, Formatter, Result as FormatResult};

/// One side of an opposition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pole {
    A,
    B,
}

/// Why an opposition gives no reading that can be trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OppositionError {
    /// The engaged amount passes 128 bits.
    Overflow,
}

impl Display for OppositionError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        match self {
            Self::Overflow => write!(f, "an opposition's engaged amount passes 128 bits"),
        }
    }
}

impl std::error::Error for OppositionError {}

/// The two amounts one member gives, in one unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sides {
    pub a: u128,
    pub b: u128,
}

impl Sides {
    /// The pole whose amount is larger, or none where they are equal.
    #[must_use]
    pub const fn leading(self) -> Option<Pole> {
        if self.a > self.b {
            Some(Pole::A)
        } else if self.b > self.a {
            Some(Pole::B)
        } else {
            None
        }
    }
}

/// A part of a whole, from none of it to all of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Share {
    part: u128,
    /// Never zero, and never under `part`.
    whole: u128,
}

impl Share {
    #[must_use]
    pub const fn part(self) -> u128 {
        self.part
    }

    #[must_use]
    pub const fn whole(self) -> u128 {
        self.whole
    }
}

/// What an opposition's members measured in a period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    /// The members' amounts added side by side. Never zero on both.
    sides: Sides,
    /// Every member's distance between its two amounts, added.
    apart: u128,
}

impl Reading {
    /// The reading over `members`, or none where nobody gives anything on either side.
    ///
    /// # Errors
    ///
    /// Refuses members whose engaged amount passes 128 bits.
    pub fn of(members: impl IntoIterator<Item = Sides>) -> Result<Option<Self>, OppositionError> {
        let mut sides = Sides::default();
        let mut apart = 0_u128;
        for member in members {
            sides.a = add(sides.a, member.a)?;
            sides.b = add(sides.b, member.b)?;
            // Never more than A + B, which is checked below.
            apart = add(apart, member.a.abs_diff(member.b))?;
        }
        let engaged = add(sides.a, sides.b)?;
        Ok((engaged > 0).then_some(Self { sides, apart }))
    }

    /// The members' amounts added side by side: the pair this whole gives as a part of a larger one.
    #[must_use]
    pub const fn sides(self) -> Sides {
        self.sides
    }

    /// The pole that leads, or none where the two are exactly equal.
    #[must_use]
    pub const fn leading(self) -> Option<Pole> {
        self.sides.leading()
    }

    /// How far the leading pole leads, as a share of what is engaged.
    #[must_use]
    pub const fn balance(self) -> Share {
        Share {
            part: self.sides.a.abs_diff(self.sides.b),
            whole: self.sides.a + self.sides.b,
        }
    }

    /// The share of what is engaged that is out of balance member by member.
    #[must_use]
    pub const fn gap(self) -> Share {
        Share {
            part: self.apart,
            whole: self.sides.a + self.sides.b,
        }
    }
}

fn add(a: u128, b: u128) -> Result<u128, OppositionError> {
    a.checked_add(b).ok_or(OppositionError::Overflow)
}

#[cfg(test)]
#[path = "opposition_tests.rs"]
mod tests;
