//! Who stood with whom (PER-210): what two sides gave to the same act, together and against each other.
//!
//! This is the one place that says it. The graph keeps, for each act, what each group gave to it and what it worked
//! through it (`crate::strike_reading`). Nothing keeps the answer, so nothing can be set to it.
//!
//! An hour given to an act stands with the part of the other side that was in the act too, and against the part that worked
//! through it. So for sides that gave `a` and `b` hours and worked `x` and `y` through it, the hours together are
//! `a * b / (b + y) + b * a / (a + x)`, each part in whole hours, and those against are the rest of `a + b`. The two always
//! add up to what was given, neither side's name matters, and a side that gave nothing has no hours together with anybody.

/// What one side gave to an act and what it worked while the act stood, in hours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stood {
    /// The hours it withheld for the act or gave to it.
    pub given: u64,
    /// The hours it worked where the act stood.
    pub through: u64,
}

/// The hours two sides gave to the same acts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Common {
    pub together: u64,
    pub against: u64,
}

/// What the hours of a year make of a tie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turned {
    /// More hours together than against.
    Together,
    /// More hours against than together.
    Against,
    /// As many of one as of the other, or none at all.
    Neither,
}

impl Common {
    /// What two sides gave to one act; none on overflow.
    #[must_use]
    pub fn of(one: Stood, other: Stood) -> Option<Self> {
        let all = one.given.checked_add(other.given)?;
        let met = |mine: Stood, theirs: Stood| {
            let there = u128::from(theirs.given) + u128::from(theirs.through);
            (u128::from(mine.given) * u128::from(theirs.given))
                .checked_div(there)
                .unwrap_or(0)
        };
        let together = u64::try_from(met(one, other) + met(other, one)).ok()?;
        Some(Self {
            together,
            against: all.checked_sub(together)?,
        })
    }

    /// The hours of two acts; none on overflow.
    #[must_use]
    pub fn plus(self, other: Self) -> Option<Self> {
        Some(Self {
            together: self.together.checked_add(other.together)?,
            against: self.against.checked_add(other.against)?,
        })
    }

    #[must_use]
    pub const fn turned(self) -> Turned {
        if self.together > self.against {
            Turned::Together
        } else if self.against > self.together {
            Turned::Against
        } else {
            Turned::Neither
        }
    }
}

/// Whether an act whose last period was `last` still counts once `period` has closed: for a year (the Director's plan of
/// 24 December 2026).
#[must_use]
pub const fn counts(last: u64, period: u64) -> bool {
    last <= period && period - last < babylon_kernel::clock::TICKS_PER_YEAR
}

#[cfg(test)]
mod tests {
    use super::{counts, Common, Stood, Turned};

    fn of(one: (u64, u64), other: (u64, u64)) -> Common {
        let side = |(given, through)| Stood { given, through };
        let common = Common::of(side(one), side(other)).expect("small hours");
        assert_eq!(
            Common::of(side(other), side(one)),
            Some(common),
            "either way round"
        );
        assert_eq!(common.together + common.against, one.0 + other.0);
        common
    }

    #[test]
    fn everybody_out_is_together_and_one_side_alone_is_against() {
        assert_eq!(of((100, 0), (60, 0)).together, 160);
        assert_eq!(of((100, 0), (0, 60)).against, 100);
        assert_eq!(of((0, 100), (0, 60)), Common::default());
        assert_eq!(of((0, 0), (0, 0)), Common::default());
    }

    #[test]
    fn a_tie_turns_where_the_two_sides_come_out_by_halves() {
        assert_eq!(of((8_000, 8_000), (5_000, 5_000)).turned(), Turned::Neither);
        assert_eq!(
            of((8_100, 8_000), (5_000, 5_000)).turned(),
            Turned::Together
        );
        assert_eq!(of((8_000, 8_100), (5_000, 5_000)).turned(), Turned::Against);
    }

    /// Every case of two sides with up to seven hours of each kind.
    #[test]
    fn an_hour_more_in_the_act_never_takes_from_the_hours_together() {
        let some = 0..8_u64;
        for a in some.clone() {
            for x in some.clone() {
                for b in some.clone() {
                    for y in some.clone() {
                        let now = of((a, x), (b, y)).together;
                        assert!(of((a + 1, x), (b, y)).together >= now, "{a} {x} {b} {y}");
                        assert!(of((a, x + 1), (b, y)).together <= now, "{a} {x} {b} {y}");
                    }
                }
            }
        }
    }

    #[test]
    fn an_act_counts_for_a_year_after_its_last_period() {
        assert!(counts(20, 20) && counts(20, 32) && !counts(20, 33));
        assert!(!counts(21, 20), "it hasn't happened yet");
    }
}
