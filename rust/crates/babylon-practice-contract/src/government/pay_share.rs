//! A crew's county pay shared among its people (ADR364; design B.3).
//!
//! The engine pays a crew its hours at one rate, and the roster holds the crew's people by
//! position, not by person. So the count reads a household's county pay as its people's shares of
//! the crew's pay: the crew's whole hours shared among its people by exact division, the hours
//! left over going one each to its people in the roster's order, and the millionths of a dollar
//! left over after the whole hours shared the same way. This is the largest-remainder rule
//! [`super::district_share`] draws districts by, and it adds no number: every share is the crew's
//! own pay, and the shares add up to it exactly.
//!
//! The roster's order of a crew's people is its rows in order; in a row, the households of each
//! district in the order of its seat's number ([`super::district_share`]); in a district, the
//! households nobody reached before those reached; and in a household, its people at work.

use std::collections::BTreeMap;

use super::election::{district_share, CountyCrewPay};
use super::law::GovernmentError;
use crate::{PositionKey, Roster};

/// What the county paid the households of one run of a roster row: households in the roster's
/// order whose people were paid alike.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HouseholdPay {
    /// The roster row.
    pub key: PositionKey,
    /// The run's households.
    pub households: u64,
    /// The hours each household's people at work were paid for, together.
    pub hours: u64,
    /// What each household's people at work were paid, together, in millionths of a dollar: its
    /// hours at the crew's rate, and its share of what the crew was paid above its whole hours.
    pub wages_micros: i128,
}

/// What the county paid every household of a crew, row by row in the roster's order, each row in
/// runs of households paid alike (design B.3): the crew's pay shared exactly among the people the
/// roster holds at work in it. Rows with nobody at work are left out.
///
/// # Errors
///
/// `InvalidRate` for a rate of zero or less; `CountyPayNotCanonical` for wages of zero or less, or
/// a crew the roster holds nobody at work in; and `Arithmetic`.
pub fn county_pay_shares(
    roster: &Roster,
    pay: &CountyCrewPay,
) -> Result<Vec<HouseholdPay>, GovernmentError> {
    let share = CrewShare::new(pay, people_at_work(roster, pay.crew)?)?;
    let mut first = 0_u64;
    let mut paid = Vec::new();
    for row in &roster.rows {
        if row.key.crew != Some(pay.crew) || row.key.at_work == 0 {
            continue;
        }
        for (households, household) in share.runs(first, row.key.at_work, row.households)? {
            paid.push(HouseholdPay {
                key: row.key,
                households,
                hours: household.hours,
                wages_micros: household.wages_micros()?,
            });
        }
        first = add(first, people(row.households, row.key.at_work)?)?;
    }
    Ok(paid)
}

/// The people the roster holds at work in `crew`.
fn people_at_work(roster: &Roster, crew: u32) -> Result<u64, GovernmentError> {
    roster
        .rows
        .iter()
        .filter(|row| row.key.crew == Some(crew))
        .try_fold(0_u64, |total, row| {
            add(total, people(row.households, row.key.at_work)?)
        })
}

fn people(households: u64, at_work: u16) -> Result<u64, GovernmentError> {
    households
        .checked_mul(u64::from(at_work))
        .ok_or(GovernmentError::Arithmetic)
}

fn add(a: u64, b: u64) -> Result<u64, GovernmentError> {
    a.checked_add(b).ok_or(GovernmentError::Arithmetic)
}

/// One unit shared among a crew's people: what each was given, and how many, first in the
/// roster's order, were given one more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Shared {
    each: u64,
    one_more: u64,
}

impl Shared {
    /// `total` shared among `people`: the leftover goes one each to the first in order.
    const fn new(total: u64, people: u64) -> Self {
        Self {
            each: total / people,
            one_more: total % people,
        }
    }

    /// What the `at_work` people of a household were given together, where the first of them is
    /// `first` in the crew's order.
    fn household(self, first: u64, at_work: u64) -> Result<u64, GovernmentError> {
        let more = self.one_more.saturating_sub(first).min(at_work);
        add(
            self.each
                .checked_mul(at_work)
                .ok_or(GovernmentError::Arithmetic)?,
            more,
        )
    }

    /// The households, counted from the run's first, at which what a household was given
    /// changes: the first with fewer than all of its people given one more, and, where some of its
    /// people were, the one after it.
    fn cuts(self, first: u64, at_work: u64) -> [Option<u64>; 2] {
        let Some(ahead) = self.one_more.checked_sub(first).filter(|ahead| *ahead > 0) else {
            return [None, None];
        };
        let whole = ahead / at_work;
        let partly = (ahead % at_work > 0)
            .then(|| whole.checked_add(1))
            .flatten();
        [Some(whole), partly]
    }
}

/// A crew's pay, shared among its people (design B.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CrewShare {
    /// The rate the period paid the crew.
    rate: i128,
    /// Its whole hours at that rate.
    hours: Shared,
    /// What it was paid above its whole hours, in millionths of a dollar.
    micros: Shared,
}

/// What the county paid the people at work of one household at their crew.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Paid {
    /// The crew's rate; zero where the county pays them nothing.
    pub(super) rate: i128,
    /// Their whole hours at the rate, together.
    pub(super) hours: u64,
    /// What they were paid above those hours, in millionths of a dollar, together.
    pub(super) micros: u64,
}

impl Paid {
    /// What they were paid, at the rate or at `floor` where it is higher: a floor lifts the rate
    /// of the hours, and not what was paid above them.
    pub(super) fn at(self, floor: Option<i128>) -> Result<i128, GovernmentError> {
        let rate = floor.map_or(self.rate, |floor| floor.max(self.rate));
        rate.checked_mul(i128::from(self.hours))
            .and_then(|wages| wages.checked_add(i128::from(self.micros)))
            .ok_or(GovernmentError::Arithmetic)
    }

    fn wages_micros(self) -> Result<i128, GovernmentError> {
        self.at(None)
    }
}

impl CrewShare {
    /// `pay` shared among the crew's `people` at work.
    ///
    /// # Errors
    ///
    /// `InvalidRate` for a rate of zero or less; `CountyPayNotCanonical` for wages of zero or
    /// less, or no people.
    pub(super) fn new(pay: &CountyCrewPay, people: u64) -> Result<Self, GovernmentError> {
        if pay.hourly_micros <= 0 {
            return Err(GovernmentError::InvalidRate);
        }
        if pay.wages_micros <= 0 || people == 0 {
            return Err(GovernmentError::CountyPayNotCanonical);
        }
        let hours = u64::try_from(pay.wages_micros / pay.hourly_micros)
            .map_err(|_| GovernmentError::Arithmetic)?;
        let micros = u64::try_from(pay.wages_micros % pay.hourly_micros)
            .map_err(|_| GovernmentError::Arithmetic)?;
        Ok(Self {
            rate: pay.hourly_micros,
            hours: Shared::new(hours, people),
            micros: Shared::new(micros, people),
        })
    }

    /// What one household whose first person at work is `first` in the crew's order was paid.
    fn household(&self, first: u64, at_work: u64) -> Result<Paid, GovernmentError> {
        Ok(Paid {
            rate: self.rate,
            hours: self.hours.household(first, at_work)?,
            micros: self.micros.household(first, at_work)?,
        })
    }

    /// `households` households of `at_work` people each, the first of whose people is `first` in
    /// the crew's order, in runs of households paid alike: each run's households and what each
    /// was paid.
    pub(super) fn runs(
        &self,
        first: u64,
        at_work: u16,
        households: u64,
    ) -> Result<Vec<(u64, Paid)>, GovernmentError> {
        let at_work = u64::from(at_work);
        if households == 0 {
            return Ok(Vec::new());
        }
        if at_work == 0 {
            return Ok(vec![(households, Paid::default())]);
        }
        let mut cuts = vec![0, households];
        for shared in [self.hours, self.micros] {
            cuts.extend(
                shared
                    .cuts(first, at_work)
                    .into_iter()
                    .flatten()
                    .filter(|cut| *cut < households),
            );
        }
        cuts.sort_unstable();
        cuts.dedup();
        cuts.windows(2)
            .map(|pair| {
                let start = pair[0]
                    .checked_mul(at_work)
                    .and_then(|people| people.checked_add(first))
                    .ok_or(GovernmentError::Arithmetic)?;
                Ok((pair[1] - pair[0], self.household(start, at_work)?))
            })
            .collect()
    }
}

/// Each crew's pay shared among its people, and where each roster row's people start in its
/// crew's order.
pub(super) struct Shares {
    crews: BTreeMap<u32, CrewShare>,
    /// For each row of the roster, in order, the place of its first person at work in its crew.
    first: Vec<u64>,
}

impl Shares {
    /// The shares of every crew of `pay` among the people `roster` holds at work in it.
    pub(super) fn new(
        roster: &Roster,
        pay: &BTreeMap<u32, CountyCrewPay>,
    ) -> Result<Self, GovernmentError> {
        let mut crews = BTreeMap::new();
        for (crew, row) in pay {
            crews.insert(*crew, CrewShare::new(row, people_at_work(roster, *crew)?)?);
        }
        let mut placed: BTreeMap<u32, u64> = BTreeMap::new();
        let mut first = Vec::with_capacity(roster.rows.len());
        for row in &roster.rows {
            let Some(crew) = row.key.crew else {
                first.push(0);
                continue;
            };
            let place = placed.entry(crew).or_default();
            first.push(*place);
            *place = add(*place, people(row.households, row.key.at_work)?)?;
        }
        Ok(Self { crews, first })
    }

    /// What the county paid the households of row `index` of the roster, `key`, in the district
    /// of `seat` of a body of `seats` seats, from household `from` of the district's households
    /// there, `households` of them: runs of households paid alike, in the roster's order.
    pub(super) fn district_runs(
        &self,
        index: usize,
        key: &PositionKey,
        row_households: u64,
        (seats, seat): (u16, u16),
        (from, households): (u64, u64),
    ) -> Result<Vec<(u64, Paid)>, GovernmentError> {
        let share = key.crew.and_then(|crew| self.crews.get(&crew));
        let Some(share) = share else {
            return Ok(if households == 0 {
                Vec::new()
            } else {
                vec![(households, Paid::default())]
            });
        };
        let mut before = from;
        for lower in 1..seat {
            before = add(before, district_share(row_households, seats, lower)?)?;
        }
        let row_first = self
            .first
            .get(index)
            .copied()
            .ok_or(GovernmentError::Arithmetic)?;
        let first = add(row_first, people(before, key.at_work)?)?;
        share.runs(first, key.at_work, households)
    }
}
