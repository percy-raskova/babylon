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
//! People at work away from their home crew are paid at the host as the host's people are, and the
//! pay is their households', under the home crew's rows, as the County Review's session places away
//! wages: the crew's whole hours, and then its millionths left over, are placed with its people's
//! home crews in proportion to the people the engine counts at work with it, by largest remainder
//! (`county_review::place_with_homes`). The crew's own part is shared among the people its rows
//! hold at work as above. A home crew's part is shared the same way among as many of its people at
//! work as are away there, and no others: a person away is one household's earner. A home crew's
//! people away are its first people at work in the roster's order, host by host in order of crew.
//! A crew whose people are all away has no row of its own: its pay is all its home crews'. A
//! household paid from two crews holds a part from each.
//!
//! The roster's order of a crew's people is its rows in order; in a row, the households of each
//! district in the order of its seat's number ([`super::district_share`]); in a district, the
//! households nobody reached before those reached; and in a household, its people at work.

use std::collections::BTreeMap;

use super::election::{self, CountyCrewPay};
use super::law::GovernmentError;
use crate::county_review;
use crate::{CountyReviewError, PositionKey, Roster};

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

/// What the county paid of one crew's wages to every household, row by row in the roster's order,
/// each row in runs of households paid alike (design B.3): the crew's pay placed with the rows of its
/// people's home crews, its own among them; its own part shared exactly among the people the roster
/// holds at work in its rows, and each home crew's part among as many of that crew's people as are
/// away at it. Households paid nothing of it are left out.
///
/// # Errors
///
/// `InvalidRate` for a rate of zero or less; `CountyPayNotCanonical` for wages of zero or less, or
/// a crew the engine counts nobody at work in; `Electorate` for a roster whose people away its rows
/// do not hold; and `Arithmetic`.
pub fn county_pay_shares(
    roster: &Roster,
    pay: &CountyCrewPay,
) -> Result<Vec<HouseholdPay>, GovernmentError> {
    let shares = Shares::new(roster, &BTreeMap::from([(pay.crew, *pay)]))?;
    let mut paid = Vec::new();
    for (index, row) in roster.rows.iter().enumerate() {
        for (households, household) in shares.runs(index, &row.key, 0, row.households)? {
            // One crew's pay is one part, or none for a row it does not reach.
            let Some(part) = household.parts.first() else {
                continue;
            };
            if part.hours == 0 && part.micros == 0 {
                continue;
            }
            paid.push(HouseholdPay {
                key: row.key,
                households,
                hours: part.hours,
                wages_micros: part.at(None)?,
            });
        }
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

/// One unit shared among people of a crew who stand together in the roster's order, from its
/// `start`th person: what each was given, and how many, first in order, were given one more. The
/// crew's people outside them were given none of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Shared {
    /// The place of the first of them in the crew's order.
    start: u64,
    /// The place after the last given one more.
    more_end: u64,
    /// The place after the last of them.
    end: u64,
    /// What each was given.
    each: u64,
}

impl Shared {
    /// `total` shared among `people` of a crew from its `start`th person: the leftover goes one
    /// each to the first in order.
    fn new(total: u64, start: u64, people: u64) -> Result<Self, GovernmentError> {
        if people == 0 {
            return Err(GovernmentError::Arithmetic);
        }
        Ok(Self {
            start,
            more_end: add(start, total % people)?,
            end: add(start, people)?,
            each: total / people,
        })
    }

    /// What the `at_work` people of a household were given together, where the first of them is
    /// `first` in the crew's order.
    fn household(self, first: u64, at_work: u64) -> Result<u64, GovernmentError> {
        let last = add(first, at_work)?;
        // How many of the household's people stand in the crew's order from `start` to `end`.
        let among = |end: u64| end.min(last).saturating_sub(self.start.max(first));
        add(
            self.each
                .checked_mul(among(self.end))
                .ok_or(GovernmentError::Arithmetic)?,
            among(self.more_end),
        )
    }

    /// The households, counted from the run's first, at which what a household was given
    /// changes: at each place where the people given it, or given one more, begin or end, the
    /// household holding that place's person, and, where the household also holds the person
    /// before it, the one after it.
    fn cuts(self, first: u64, at_work: u64) -> [[Option<u64>; 2]; 3] {
        [self.start, self.more_end, self.end].map(|place| {
            let Some(ahead) = place.checked_sub(first).filter(|ahead| *ahead > 0) else {
                return [None, None];
            };
            let whole = ahead / at_work;
            let partly = (ahead % at_work > 0)
                .then(|| whole.checked_add(1))
                .flatten();
            [Some(whole), partly]
        })
    }
}

/// A part of one crew's pay, shared among the people a home crew's rows hold at work (design B.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CrewShare {
    /// The rate the period paid the crew.
    rate: i128,
    /// The part's whole hours at that rate.
    hours: Shared,
    /// What the part holds above its whole hours, in millionths of a dollar.
    micros: Shared,
}

/// What the county paid the people at work of one household from one crew.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PaidPart {
    /// The crew's rate.
    rate: i128,
    /// Their whole hours at the rate, together.
    hours: u64,
    /// What they were paid above those hours, in millionths of a dollar, together.
    micros: u64,
}

impl PaidPart {
    /// What they were paid, at the rate or at `floor` where it is higher: a floor lifts the rate
    /// of the hours, and not what was paid above them.
    fn at(self, floor: Option<i128>) -> Result<i128, GovernmentError> {
        let rate = floor.map_or(self.rate, |floor| floor.max(self.rate));
        rate.checked_mul(i128::from(self.hours))
            .and_then(|wages| wages.checked_add(i128::from(self.micros)))
            .ok_or(GovernmentError::Arithmetic)
    }
}

/// What the county paid the people at work of one household: a part from each crew it pays them
/// from, in order of crew; none where it pays them nothing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct Paid {
    parts: Vec<PaidPart>,
}

impl Paid {
    /// What they were paid, each part at its rate or at `floor` where it is higher.
    pub(super) fn at(&self, floor: Option<i128>) -> Result<i128, GovernmentError> {
        self.parts.iter().try_fold(0_i128, |paid, part| {
            paid.checked_add(part.at(floor)?)
                .ok_or(GovernmentError::Arithmetic)
        })
    }
}

impl CrewShare {
    /// `hours` and `micros` of a crew's pay at `rate`, shared among `people` of a home crew from
    /// its `start`th person in the roster's order.
    fn new(
        rate: i128,
        (hours, micros): (u64, u64),
        start: u64,
        people: u64,
    ) -> Result<Self, GovernmentError> {
        Ok(Self {
            rate,
            hours: Shared::new(hours, start, people)?,
            micros: Shared::new(micros, start, people)?,
        })
    }

    /// What one household whose first person at work is `first` in the crew's order was paid.
    fn household(&self, first: u64, at_work: u64) -> Result<PaidPart, GovernmentError> {
        Ok(PaidPart {
            rate: self.rate,
            hours: self.hours.household(first, at_work)?,
            micros: self.micros.household(first, at_work)?,
        })
    }
}

/// The people of `home` at work away at `host`: the place of the first of them among the people
/// `home`'s rows hold at work, in the roster's order, and how many they are. A home crew's people
/// away are its first people at work, host by host in order of crew.
///
/// # Errors
///
/// `Electorate` where the rows of `home` hold fewer people at work than are away from it.
fn away_at(roster: &Roster, home: u32, host: u32) -> Result<(u64, u64), GovernmentError> {
    let mut start = 0_u64;
    let mut found = None;
    for row in roster.away.iter().filter(|row| row.home == home) {
        if row.host == host {
            found = Some((start, row.at_work));
        }
        start = add(start, row.at_work)?;
    }
    let held = people_at_work(roster, home)?;
    match found {
        Some(window) if start <= held => Ok(window),
        _ => Err(GovernmentError::Electorate(
            CountyReviewError::RosterEngineMismatch,
        )),
    }
}

/// One crew's pay placed with its people's home crews (design B.3): each home crew whose rows hold a
/// part of it, and the part shared among the people they hold at work: all of them for the crew's
/// own part, and for a home crew's part as many as are away at the crew.
fn placed(roster: &Roster, pay: &CountyCrewPay) -> Result<Vec<(u32, CrewShare)>, GovernmentError> {
    if pay.hourly_micros <= 0 {
        return Err(GovernmentError::InvalidRate);
    }
    if pay.wages_micros <= 0 || roster.engine_at_work(pay.crew) == 0 {
        return Err(GovernmentError::CountyPayNotCanonical);
    }
    let whole = |amount: i128| u128::try_from(amount).map_err(|_| GovernmentError::Arithmetic);
    let place = |total: u128| {
        county_review::place_with_homes(roster, pay.crew, total).map_err(|refusal| match refusal {
            CountyReviewError::Arithmetic => GovernmentError::Arithmetic,
            other => GovernmentError::Electorate(other),
        })
    };
    let hours = place(whole(pay.wages_micros / pay.hourly_micros)?)?;
    let micros = place(whole(pay.wages_micros % pay.hourly_micros)?)?;
    let mut parts = Vec::with_capacity(hours.len());
    for ((home, hours), (_, micros)) in hours.into_iter().zip(micros) {
        if hours == 0 && micros == 0 {
            continue;
        }
        let narrow = |part: u128| u64::try_from(part).map_err(|_| GovernmentError::Arithmetic);
        let (start, people) = if home == pay.crew {
            (0, people_at_work(roster, home)?)
        } else {
            away_at(roster, home, pay.crew)?
        };
        let share = CrewShare::new(
            pay.hourly_micros,
            (narrow(hours)?, narrow(micros)?),
            start,
            people,
        )?;
        parts.push((home, share));
    }
    Ok(parts)
}

/// `households` households of `at_work` people each, the first of whose people is `first` in their
/// crew's order, in runs of households paid alike by every part of `parts`: each run's households
/// and what each was paid.
fn runs(
    parts: &[CrewShare],
    first: u64,
    at_work: u16,
    households: u64,
) -> Result<Vec<(u64, Paid)>, GovernmentError> {
    let at_work = u64::from(at_work);
    if households == 0 {
        return Ok(Vec::new());
    }
    if at_work == 0 || parts.is_empty() {
        return Ok(vec![(households, Paid::default())]);
    }
    let mut cuts = vec![0, households];
    for shared in parts.iter().flat_map(|part| [part.hours, part.micros]) {
        cuts.extend(
            shared
                .cuts(first, at_work)
                .into_iter()
                .flatten()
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
            let parts = parts
                .iter()
                .map(|part| part.household(start, at_work))
                .collect::<Result<Vec<PaidPart>, GovernmentError>>()?;
            Ok((pair[1] - pair[0], Paid { parts }))
        })
        .collect()
}

/// The county's pay placed with the rows of each home crew, and where each roster row's people start
/// in its crew's order.
pub(super) struct Shares {
    /// For each home crew, the parts of the county's pay its rows' people share, in order of the
    /// crew that was paid.
    homes: BTreeMap<u32, Vec<CrewShare>>,
    /// For each row of the roster, in order, the place of its first person at work in its crew.
    first: Vec<u64>,
}

impl Shares {
    /// The pay of every crew of `pay`, placed with the people `roster` holds at work in its people's
    /// home crews.
    pub(super) fn new(
        roster: &Roster,
        pay: &BTreeMap<u32, CountyCrewPay>,
    ) -> Result<Self, GovernmentError> {
        let mut homes: BTreeMap<u32, Vec<CrewShare>> = BTreeMap::new();
        for row in pay.values() {
            for (home, share) in placed(roster, row)? {
                homes.entry(home).or_default().push(share);
            }
        }
        let mut counted: BTreeMap<u32, u64> = BTreeMap::new();
        let mut first = Vec::with_capacity(roster.rows.len());
        for row in &roster.rows {
            let Some(crew) = row.key.crew else {
                first.push(0);
                continue;
            };
            let place = counted.entry(crew).or_default();
            first.push(*place);
            *place = add(*place, people(row.households, row.key.at_work)?)?;
        }
        Ok(Self { homes, first })
    }

    /// The parts of the county's pay the households at `key` share.
    fn parts(&self, key: &PositionKey) -> &[CrewShare] {
        key.crew
            .and_then(|crew| self.homes.get(&crew))
            .map_or(&[], Vec::as_slice)
    }

    /// What the county paid the households of row `index` of the roster, `key`, from household
    /// `from` of the row, `households` of them: runs of households paid alike, in the roster's
    /// order.
    fn runs(
        &self,
        index: usize,
        key: &PositionKey,
        from: u64,
        households: u64,
    ) -> Result<Vec<(u64, Paid)>, GovernmentError> {
        let row_first = self
            .first
            .get(index)
            .copied()
            .ok_or(GovernmentError::Arithmetic)?;
        let first = add(row_first, people(from, key.at_work)?)?;
        runs(self.parts(key), first, key.at_work, households)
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
        if self.parts(key).is_empty() {
            return Ok(if households == 0 {
                Vec::new()
            } else {
                vec![(households, Paid::default())]
            });
        }
        let mut before = from;
        for lower in 1..seat {
            before = add(
                before,
                election::district_share(row_households, seats, lower)?,
            )?;
        }
        self.runs(index, key, before, households)
    }
}
