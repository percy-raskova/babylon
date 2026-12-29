//! Wayne's living population by household group (ADR480 N1 through N3).
//! This count has no accounts, political choices, graph writes or program payments.

use babylon_practice_contract as practice;
use std::fmt::{Display, Formatter, Result as FormatResult};

const WHOLE: u64 = 10_000;

/// The shares of one household group's people, in basis points. The first six
/// are shares of the group. The last is a share of the migrant membership.
/// Mexican origin is included in Chicano. The Arab community is counted separately.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WayneNationShares {
    pub settler_bps: u64,
    pub black_bps: u64,
    pub chicano_bps: u64,
    pub indigenous_bps: u64,
    pub arab_bps: u64,
    pub migrants_bps: u64,
    pub migrants_also_black_bps: u64,
}

/// Whole persons. Black and migrant counts both include the disclosed overlap.
/// Subtract it once when counting living people across all seven memberships.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WayneNationCounts {
    pub settler: u64,
    pub black: u64,
    pub chicano: u64,
    pub indigenous: u64,
    pub arab: u64,
    pub migrants: u64,
    pub unnamed: u64,
    pub migrants_also_black: u64,
}

/// A household group's shares cannot describe its population.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NationCountError {
    InvalidShare,
    ExcessPopulation,
    ImpossibleOverlap,
    Arithmetic,
}

impl Display for NationCountError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        write!(f, "Wayne nation count refused: {self:?}")
    }
}

impl std::error::Error for NationCountError {}

impl WayneNationCounts {
    /// Count a group using its selected opening table. Without a table the
    /// group has no nation reading, distinct from everyone being unnamed.
    ///
    /// # Errors
    /// Refuses invalid shares, over-allocation, overlap exceeding the Black
    /// membership, or a count outside the whole-person range.
    pub fn opening(
        persons: u64,
        shares: Option<WayneNationShares>,
    ) -> Result<Option<Self>, NationCountError> {
        let Some(row) = shares else {
            return Ok(None);
        };
        let overlap = row.migrants_also_black_bps;
        let named = [
            row.settler_bps,
            row.black_bps,
            row.chicano_bps,
            row.indigenous_bps,
            row.arab_bps,
            row.migrants_bps,
        ];
        if overlap >= WHOLE || named.iter().any(|share| *share > WHOLE) {
            return Err(NationCountError::InvalidShare);
        }
        // Keep the full precision of the two rates before rounding to people.
        // Count the overlap with the Black membership first. The split includes
        // only the remaining migrants and leaves the remainder unnamed.
        let overlap_weight = row.migrants_bps * overlap;
        if overlap_weight > row.black_bps * WHOLE {
            return Err(NationCountError::ImpossibleOverlap);
        }
        let mut weights = named.map(|share| share * WHOLE);
        weights[5] -= overlap_weight;
        let unnamed = (WHOLE * WHOLE)
            .checked_sub(weights.iter().sum())
            .ok_or(NationCountError::ExcessPopulation)?;
        // The table's order breaks ties, with unnamed last.
        let mut weights = weights.to_vec();
        weights.push(unnamed);
        Self::allocate(persons, &weights, overlap, WHOLE - overlap).map(Some)
    }

    fn unique(self) -> Result<[u64; 7], NationCountError> {
        let also = self.migrants_also_black;
        if also > self.black || also > self.migrants {
            return Err(NationCountError::ImpossibleOverlap);
        }
        Ok([
            self.settler,
            self.black,
            self.chicano,
            self.indigenous,
            self.arab,
            self.migrants - also,
            self.unnamed,
        ])
    }

    /// Count each living person once across the seven memberships.
    ///
    /// # Errors
    /// Refuses a forged overlap or a total outside the whole-person range.
    pub fn persons(self) -> Result<u64, NationCountError> {
        self.unique()?.into_iter().try_fold(0u64, |sum, n| {
            sum.checked_add(n).ok_or(NationCountError::Arithmetic)
        })
    }

    /// Reapportion this principal's living people after births and deaths (ADR480 N3).
    /// The last close supplies the weights. No birth or death rate depends on a nation.
    ///
    /// # Errors
    /// Refuses an invalid opening, growth without a living population to weight
    /// it, or a rounded overlap that exceeds its other membership.
    pub fn with_population(self, persons: u64) -> Result<Self, NationCountError> {
        let prior = self.persons()?;
        if prior == persons {
            return Ok(self);
        }
        if prior == 0 {
            return Err(NationCountError::ExcessPopulation);
        }
        let weights = self.unique()?;
        Self::allocate(persons, &weights, self.migrants_also_black, weights[5])
    }

    fn allocate(
        persons: u64,
        weights: &[u64],
        overlap: u64,
        other: u64,
    ) -> Result<Self, NationCountError> {
        let counts = practice::split_by_largest_remainder(u128::from(persons), weights)
            .map_err(|_| NationCountError::Arithmetic)?;
        let [settler, black, chicano, indigenous, arab, other_migrants, unnamed] =
            <[u128; 7]>::try_from(counts).map_err(|_| NationCountError::Arithmetic)?;
        // Scale the shared count by the migrant membership that is not
        // already in the Black count. No such people leaves no weight.
        let also = (other_migrants * u128::from(overlap))
            .checked_div(u128::from(other))
            .unwrap_or(0);
        if also > black {
            return Err(NationCountError::ImpossibleOverlap);
        }
        let whole = |n| u64::try_from(n).map_err(|_| NationCountError::Arithmetic);
        Ok(Self {
            settler: whole(settler)?,
            black: whole(black)?,
            chicano: whole(chicano)?,
            indigenous: whole(indigenous)?,
            arab: whole(arab)?,
            migrants: whole(other_migrants + also)?,
            unnamed: whole(unnamed)?,
            migrants_also_black: whole(also)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{NationCountError, WayneNationCounts, WayneNationShares};

    fn shares(
        [settler, black, chicano, indigenous, arab, migrants]: [u64; 6],
    ) -> WayneNationShares {
        WayneNationShares {
            settler_bps: settler,
            black_bps: black,
            chicano_bps: chicano,
            indigenous_bps: indigenous,
            arab_bps: arab,
            migrants_bps: migrants,
            migrants_also_black_bps: 1_471,
        }
    }

    fn count(persons: u64, row: WayneNationShares) -> WayneNationCounts {
        WayneNationCounts::opening(persons, Some(row))
            .expect("admitted shares")
            .expect("selected table")
    }

    #[test]
    fn absent_table_and_unnamed_people_are_distinct() {
        assert_eq!(WayneNationCounts::opening(100, None), Ok(None));
        let unnamed = count(100, shares([0; 6]));
        assert_eq!((unnamed.unnamed, unnamed.settler), (100, 0));
    }

    #[test]
    fn a_person_in_two_memberships_occupies_one_place() {
        let mut row = shares([3_000, 4_000, 500, 0, 500, 2_000]);
        row.migrants_also_black_bps = 5_000;
        assert_eq!(
            count(100, row),
            WayneNationCounts {
                settler: 30,
                black: 40,
                chicano: 5,
                indigenous: 0,
                arab: 5,
                migrants: 20,
                unnamed: 10,
                migrants_also_black: 10,
            }
        );
        // The gross shares can exceed 100% when the excess is overlap.
        row.black_bps = 5_000;
        let all_named = count(100, row);
        assert_eq!(
            (all_named.black, all_named.migrants, all_named.unnamed),
            (50, 20, 0)
        );
    }

    #[test]
    fn each_wayne_budget_group_counts_every_living_person_once() {
        // ADR480 household shares in authored order. The final pair pins the
        // overlapping and unnamed people in a group of ten thousand.
        let groups = [
            (
                "no-earner-nonowner",
                [2_453, 5_447, 421, 31, 762, 277],
                (40, 650),
            ),
            (
                "earning-lower-paid-half",
                [3_854, 3_993, 527, 41, 698, 289],
                (42, 641),
            ),
            (
                "earning-better-paid-forty",
                [5_156, 2_538, 491, 21, 627, 421],
                (61, 808),
            ),
            (
                "earning-owner",
                [6_115, 1_466, 335, 15, 574, 746],
                (109, 859),
            ),
            (
                "no-earner-owner",
                [6_115, 1_466, 335, 15, 574, 746],
                (109, 859),
            ),
            (
                "collective-residence",
                [4_109, 3_680, 471, 30, 681, 370],
                (54, 713),
            ),
        ];
        for (group, source, expected) in groups {
            let row = shares(source);
            let at_scale = count(10_000, row);
            assert_eq!(
                (at_scale.migrants_also_black, at_scale.unnamed),
                expected,
                "{group}"
            );
            for persons in [0, 1, 2, 13, 101, 10_000, 1_772_259, u64::MAX] {
                let n = count(persons, row);
                assert!(n.migrants_also_black <= n.black);
                let unique_migrants = n.migrants - n.migrants_also_black;
                assert_eq!(
                    n.settler
                        + n.black
                        + n.chicano
                        + n.indigenous
                        + n.arab
                        + unique_migrants
                        + n.unnamed,
                    persons,
                    "{group}"
                );
            }
        }
    }

    #[test]
    fn a_rounding_tie_follows_the_authored_order() {
        let tie = count(1, shares([5_000, 5_000, 0, 0, 0, 0]));
        assert_eq!((tie.settler, tie.black), (1, 0));
        // Two Black residents cannot account for four overlapping migrants,
        // even when the unrounded shares would admit the group.
        let mut row = shares([0, 4_000, 0, 0, 0, 5_000]);
        row.migrants_also_black_bps = 8_000;
        assert_eq!(
            WayneNationCounts::opening(5, Some(row)),
            Err(NationCountError::ImpossibleOverlap)
        );
    }

    #[test]
    fn invalid_shares_and_impossible_overlap_are_refused_before_any_count_is_used() {
        let read = |row| WayneNationCounts::opening(100, Some(row));
        assert_eq!(
            read(shares([10_001, 0, 0, 0, 0, 0])),
            Err(NationCountError::InvalidShare)
        );
        assert_eq!(
            read(shares([5_001, 5_000, 0, 0, 0, 0])),
            Err(NationCountError::ExcessPopulation)
        );
        assert_eq!(
            read(shares([0, 0, 0, 0, 0, 100])),
            Err(NationCountError::ImpossibleOverlap)
        );
        let mut row = shares([0; 6]);
        row.migrants_also_black_bps = 10_000;
        assert_eq!(read(row), Err(NationCountError::InvalidShare));
    }

    #[test]
    fn every_close_reuses_the_last_whole_counts() {
        let counts = WayneNationCounts {
            settler: 1,
            black: 4,
            chicano: 1,
            indigenous: 0,
            arab: 1,
            migrants: 3,
            unnamed: 1,
            migrants_also_black: 1,
        };
        assert_eq!(counts.persons(), Ok(10));
        let doubled = counts.with_population(20).expect("twice as many");
        assert_eq!(
            (doubled.black, doubled.migrants, doubled.migrants_also_black),
            (8, 6, 2)
        );
        assert_eq!(doubled.with_population(10), Ok(counts));
        let last = counts.with_population(1).expect("one person");
        assert_eq!(last.black, 1);
        assert_eq!(last.with_population(5).expect("growth").black, 5);
        let empty = last.with_population(0).expect("last death");
        assert_eq!(empty.persons(), Ok(0));
        assert_eq!(empty.with_population(0), Ok(empty));
        assert_eq!(
            empty.with_population(1),
            Err(NationCountError::ExcessPopulation)
        );
        for n in [1, 2, 3, 120, 1_772_259, u64::MAX] {
            let reading = counts.with_population(n).expect("weights");
            assert_eq!(reading.persons(), Ok(n));
            assert_eq!(
                reading.migrants_also_black,
                (reading.migrants - reading.migrants_also_black) / 2
            );
        }
    }

    #[test]
    fn impossible_closes_and_overflow_cannot_be_replayed() {
        let counts = WayneNationCounts {
            settler: 0,
            black: 2,
            chicano: 0,
            indigenous: 0,
            arab: 0,
            migrants: 3,
            unnamed: 0,
            migrants_also_black: 2,
        };
        assert_eq!(
            counts.with_population(2),
            Err(NationCountError::ImpossibleOverlap)
        );
        let forged = WayneNationCounts {
            migrants: 1,
            ..counts
        };
        assert_eq!(forged.persons(), Err(NationCountError::ImpossibleOverlap));
        let too_many = WayneNationCounts {
            black: u64::MAX,
            ..counts
        };
        assert_eq!(
            too_many.with_population(1),
            Err(NationCountError::Arithmetic)
        );
    }
}
