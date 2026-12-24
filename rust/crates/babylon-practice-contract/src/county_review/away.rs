//! People working away from their home crew: the table's rules and the roll of a period with moves.
//!
//! A household keeps its row under its home crew. When some of its people leave the people looking
//! for work there and are taken on by another crew, the engine counts them with the host from then
//! on. The away table holds them by home and host, so each crew's rows, less its people away, plus
//! its guests, are the engine's count. A move changes one household row (a person looking for work
//! is now at work) and one away row, and nothing else: the people of the pair are conserved.
use std::collections::BTreeMap;

use super::roster;
use super::roster::{Move, Placement, Table};
use super::split;
use super::split::Ties;
use super::types::{
    AwayRow, CountyPeriodFacts, CountyReviewConfig, CountyReviewError, CrewMove, CrewPeriodFacts,
    PositionKey, Roster, COUNTY_REVIEW_MAX_ROWS,
};

/// The people away by (home, host): at work and looking for work at the host.
type Away = BTreeMap<(u32, u32), (u64, u64)>;

/// Which of a crew's two counts a step takes from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pool {
    AtWork,
    Seeking,
}

impl Pool {
    fn of(step: Move) -> Self {
        match step {
            Move::LeftAtWork | Move::Separation => Pool::AtWork,
            Move::CameHome | Move::LeftSeeking | Move::Hire => Pool::Seeking,
        }
    }

    fn figure(self, key: &PositionKey) -> u16 {
        match self {
            Pool::AtWork => key.at_work,
            Pool::Seeking => key.seeking,
        }
    }

    fn held(self, entry: (u64, u64)) -> u64 {
        match self {
            Pool::AtWork => entry.0,
            Pool::Seeking => entry.1,
        }
    }
}

fn crew_known(config: &CountyReviewConfig, crew: u32) -> bool {
    usize::try_from(crew).is_ok_and(|c| c < config.crews.len())
}

/// Checks the away table: sorted and unique by home and host, two different configured crews, somebody
/// in every row, and no crew with more people away than its rows hold.
pub(super) fn validate_away(
    config: &CountyReviewConfig,
    roster: &Roster,
) -> Result<(), CountyReviewError> {
    if roster.away.len() > COUNTY_REVIEW_MAX_ROWS {
        return Err(CountyReviewError::SizeLimit);
    }
    let sorted = roster
        .away
        .windows(2)
        .all(|pair| (pair[0].home, pair[0].host) < (pair[1].home, pair[1].host));
    let filled = roster
        .away
        .iter()
        .all(|row| row.home != row.host && (row.at_work > 0 || row.seeking > 0));
    if !sorted || !filled {
        return Err(CountyReviewError::AwayNotCanonical);
    }
    let mut out: BTreeMap<u32, (u64, u64)> = BTreeMap::new();
    for row in &roster.away {
        if !crew_known(config, row.home) || !crew_known(config, row.host) {
            return Err(CountyReviewError::UnknownCrew);
        }
        let sum = out.entry(row.home).or_default();
        sum.0 = roster::checked_add(sum.0, row.at_work)?;
        sum.1 = roster::checked_add(sum.1, row.seeking)?;
    }
    for (home, (at_work, seeking)) in out {
        if at_work > roster.crew_at_work(home) || seeking > roster.crew_seeking(home) {
            return Err(CountyReviewError::RosterEngineMismatch);
        }
    }
    Ok(())
}

/// Checks a close's moves: sorted and unique by the crew left and the host, two different configured
/// crews, and somebody in every move.
pub(super) fn check_moves(
    config: &CountyReviewConfig,
    moves: &[CrewMove],
) -> Result<(), CountyReviewError> {
    if moves.len() > COUNTY_REVIEW_MAX_ROWS {
        return Err(CountyReviewError::SizeLimit);
    }
    let sorted = moves
        .windows(2)
        .all(|pair| (pair[0].from, pair[0].host) < (pair[1].from, pair[1].host));
    let filled = moves.iter().all(|m| m.from != m.host && m.persons > 0);
    if !sorted || !filled {
        return Err(CountyReviewError::MovesNotCanonical);
    }
    if moves
        .iter()
        .all(|m| crew_known(config, m.from) && crew_known(config, m.host))
    {
        Ok(())
    } else {
        Err(CountyReviewError::UnknownCrew)
    }
}

impl Roster {
    /// People the engine counts at work with a crew: its rows' people at work, less those away, plus
    /// its guests at work. Equals `crew_at_work` when nobody is away.
    ///
    /// Exact for a roster that passed `validate_roster`; saturates otherwise.
    #[must_use]
    pub fn engine_at_work(&self, crew: u32) -> u64 {
        self.engine_count(crew, self.crew_at_work(crew), |row| row.at_work)
    }

    /// People the engine counts looking for work with a crew. Equals `crew_seeking` when nobody is
    /// away.
    ///
    /// Exact for a roster that passed `validate_roster`; saturates otherwise.
    #[must_use]
    pub fn engine_seeking(&self, crew: u32) -> u64 {
        self.engine_count(crew, self.crew_seeking(crew), |row| row.seeking)
    }

    fn engine_count(&self, crew: u32, rows: u64, figure: impl Fn(&AwayRow) -> u64) -> u64 {
        self.away.iter().fold(rows, |count, row| {
            if row.home == crew {
                count.saturating_sub(figure(row))
            } else if row.host == crew {
                count.saturating_add(figure(row))
            } else {
                count
            }
        })
    }
}

/// The roll of a period over every crew at once, for a roster with people away or a close with moves.
struct Roll<'a> {
    tables: &'a mut [Table],
    away: Away,
    placement: Placement,
}

impl Roll<'_> {
    fn table(&mut self, crew: u32) -> Result<&mut Table, CountyReviewError> {
        usize::try_from(crew)
            .ok()
            .and_then(|c| self.tables.get_mut(c))
            .ok_or(CountyReviewError::UnknownCrew)
    }

    /// The people the engine counts in one pool of a crew: first its own people who are not away, then
    /// its guests by home crew.
    fn holders(&mut self, crew: u32, pool: Pool) -> Result<Vec<(u32, u64)>, CountyReviewError> {
        let rows = roster::table_sum(self.table(crew)?, |k| pool.figure(k))?;
        let mut out_of_crew = 0_u64;
        let mut holders = vec![(crew, 0_u64)];
        for (&(home, host), &entry) in &self.away {
            if home == crew {
                out_of_crew = roster::checked_add(out_of_crew, pool.held(entry))?;
            } else if host == crew && pool.held(entry) > 0 {
                holders.push((home, pool.held(entry)));
            }
        }
        holders[0].1 = rows
            .checked_sub(out_of_crew)
            .ok_or(CountyReviewError::RosterEngineMismatch)?;
        Ok(holders)
    }

    fn count(&mut self, crew: u32, pool: Pool) -> Result<u64, CountyReviewError> {
        self.holders(crew, pool)?
            .iter()
            .try_fold(0_u64, |sum, holder| roster::checked_add(sum, holder.1))
    }

    /// Splits `people` of one pool of a crew between its own people and its guests, in proportion.
    fn shares(
        &mut self,
        crew: u32,
        pool: Pool,
        people: u64,
    ) -> Result<Vec<(u32, u64)>, CountyReviewError> {
        let holders = self.holders(crew, pool)?;
        let weights: Vec<u64> = holders.iter().map(|holder| holder.1).collect();
        let split = split::apportion(people, &weights, Ties::InOrder).map_err(|e| match e {
            CountyReviewError::SplitExceedsWeights => CountyReviewError::RosterEngineMismatch,
            other => other,
        })?;
        Ok(holders
            .iter()
            .zip(split.shares)
            .map(|(holder, share)| (holder.0, share))
            .filter(|(_, share)| *share > 0)
            .collect())
    }

    fn change_away(
        &mut self,
        home: u32,
        host: u32,
        change: impl Fn((u64, u64)) -> Result<(u64, u64), CountyReviewError>,
    ) -> Result<(), CountyReviewError> {
        let entry = self.away.entry((home, host)).or_default();
        *entry = change(*entry)?;
        if *entry == (0, 0) {
            self.away.remove(&(home, host));
        }
        Ok(())
    }

    /// One of the engine's steps at a crew. Each share falls on the households of its people's home
    /// crew, and a guest's share changes the away row as well.
    fn step(&mut self, crew: u32, people: u64, step: Move) -> Result<(), CountyReviewError> {
        let placement = self.placement;
        for (home, share) in self.shares(crew, Pool::of(step), people)? {
            roster::apply_step(self.table(home)?, share, step, placement)?;
            if home == crew {
                continue;
            }
            self.change_away(home, crew, |(at_work, seeking)| {
                Ok(match step {
                    Move::CameHome => (at_work, roster::checked_add(seeking, share)?),
                    Move::LeftAtWork => (roster::checked_sub(at_work, share)?, seeking),
                    Move::LeftSeeking => (at_work, roster::checked_sub(seeking, share)?),
                    Move::Hire => (
                        roster::checked_add(at_work, share)?,
                        roster::checked_sub(seeking, share)?,
                    ),
                    Move::Separation => (
                        roster::checked_sub(at_work, share)?,
                        roster::checked_add(seeking, share)?,
                    ),
                })
            })?;
        }
        Ok(())
    }

    /// People who come home from jail or prison look for work at their crew, as its own people; where every household it
    /// has is another crew's, they are of the first of those.
    fn come_home(&mut self, crew: u32, people: u64) -> Result<(), CountyReviewError> {
        if people == 0 {
            return Ok(());
        }
        let home = if self.table(crew)?.is_empty() {
            self.away
                .keys()
                .find(|(_, host)| *host == crew)
                .map(|(home, _)| *home)
                .ok_or(CountyReviewError::RosterEngineMismatch)?
        } else {
            crew
        };
        let placement = self.placement;
        roster::apply_step(self.table(home)?, people, Move::CameHome, placement)?;
        if home != crew {
            self.change_away(home, crew, |(at_work, seeking)| {
                Ok((at_work, roster::checked_add(seeking, people)?))
            })?;
        }
        Ok(())
    }

    /// A move: people leave the people looking for work with one crew and are at work with the host.
    /// Their households, under their home crews, have one person fewer looking and one more at work.
    /// A person whose home is the host is away no longer.
    fn transfer(&mut self, m: &CrewMove) -> Result<(), CountyReviewError> {
        let placement = self.placement;
        for (home, share) in self.shares(m.from, Pool::Seeking, m.persons)? {
            roster::apply_step(self.table(home)?, share, Move::Hire, placement)?;
            if home != m.from {
                self.change_away(home, m.from, |(at_work, seeking)| {
                    Ok((at_work, roster::checked_sub(seeking, share)?))
                })?;
            }
            if home != m.host {
                self.change_away(home, m.host, |(at_work, seeking)| {
                    Ok((roster::checked_add(at_work, share)?, seeking))
                })?;
            }
        }
        Ok(())
    }

    fn follows(&mut self, crew: u32, at_work: u64, seeking: u64) -> Result<(), CountyReviewError> {
        if self.count(crew, Pool::AtWork)? == at_work && self.count(crew, Pool::Seeking)? == seeking
        {
            Ok(())
        } else {
            Err(CountyReviewError::RosterEngineMismatch)
        }
    }
}

/// Rolls every crew's rows through a period whose roster has people away or whose close moved some:
/// the departures, then the hires and layoffs, then the moves. Returns the away table after the close.
///
/// # Errors
///
/// `RosterEngineMismatch` when the roster and the engine disagree, and the refusals of the steps.
pub(super) fn roll_with_moves(
    tables: &mut [Table],
    roster: &Roster,
    facts: &CountyPeriodFacts,
    placement: Placement,
) -> Result<Vec<AwayRow>, CountyReviewError> {
    let mut roll = Roll {
        tables,
        away: roster
            .away
            .iter()
            .map(|row| ((row.home, row.host), (row.at_work, row.seeking)))
            .collect(),
        placement,
    };
    let crews: &[CrewPeriodFacts] = &facts.crews;
    for crew in crews {
        roll.follows(crew.crew, crew.opening_at_work, crew.opening_seeking)?;
    }
    for crew in crews {
        roll.come_home(crew.crew, crew.came_home)?;
        roll.step(crew.crew, crew.left_at_work, Move::LeftAtWork)?;
        roll.step(crew.crew, crew.left_seeking, Move::LeftSeeking)?;
    }
    for crew in crews {
        roll.step(crew.crew, crew.hires, Move::Hire)?;
        roll.step(crew.crew, crew.separations, Move::Separation)?;
    }
    for m in &facts.moves {
        roll.transfer(m)?;
    }
    for crew in crews {
        roll.follows(crew.crew, crew.closing_at_work, crew.closing_seeking)?;
    }
    Ok(roll
        .away
        .into_iter()
        .map(|((home, host), (at_work, seeking))| AwayRow {
            home,
            host,
            at_work,
            seeking,
        })
        .collect())
}

/// The wages of the households of each crew that has people away or guests, and the people at work in its
/// rows. A person away is paid at the host as the host's people are, and the pay is the household's, under
/// its home crew: a crew's households have their share of its own wages, by its people present among all
/// the engine counts at work with it, and the share of each host's wages that their people away earned
/// there. Each share is rounded down. A crew with nobody away and no guest has no entry: its households'
/// wages are the crew's. The count places the county's pay with the home crews by the same rule, the
/// remainder handed out by largest remainder ([`place_with_homes`]), and gives a home crew's part
/// only to as many of its people as are away there.
///
/// # Errors
///
/// `UnknownCrew` for a crew outside the facts, `Arithmetic` for negative wages or a sum out of range.
pub(super) fn home_wages(
    roster: &Roster,
    facts: &CountyPeriodFacts,
) -> Result<BTreeMap<u32, (i128, u64)>, CountyReviewError> {
    let mut homes = BTreeMap::new();
    if roster.away.is_empty() {
        return Ok(homes);
    }
    let wages_of = |crew: u32| {
        let wages = usize::try_from(crew)
            .ok()
            .and_then(|c| facts.crews.get(c))
            .ok_or(CountyReviewError::UnknownCrew)?
            .accrued_wages_micros;
        u128::try_from(wages).map_err(|_| CountyReviewError::Arithmetic)
    };
    // What `people` of those the engine counts at work with `crew` were paid of its wages.
    let share = |crew: u32, people: u64| -> Result<i128, CountyReviewError> {
        let at_work = roster.engine_at_work(crew);
        if at_work == 0 {
            return Ok(0);
        }
        let paid = wages_of(crew)?
            .checked_mul(u128::from(people))
            .ok_or(CountyReviewError::Arithmetic)?
            / u128::from(at_work);
        i128::try_from(paid).map_err(|_| CountyReviewError::Arithmetic)
    };
    let mut away_from: BTreeMap<u32, u64> = BTreeMap::new();
    for row in &roster.away {
        homes.entry(row.host).or_insert((0_i128, 0_u64));
        let sum = away_from.entry(row.home).or_default();
        *sum = roster::checked_add(*sum, row.at_work)?;
        let home = homes.entry(row.home).or_insert((0, 0));
        home.0 = home
            .0
            .checked_add(share(row.host, row.at_work)?)
            .ok_or(CountyReviewError::Arithmetic)?;
    }
    for (crew, entry) in &mut homes {
        let rows = roster.crew_at_work(*crew);
        let present = rows
            .checked_sub(away_from.get(crew).copied().unwrap_or(0))
            .ok_or(CountyReviewError::RosterEngineMismatch)?;
        entry.0 = entry
            .0
            .checked_add(share(*crew, present)?)
            .ok_or(CountyReviewError::Arithmetic)?;
        entry.1 = rows;
    }
    Ok(homes)
}

/// The people the engine counts at work with `crew`, by home crew: its own people present first (its
/// rows' people at work, less those away), then its guests, by home crew in order. Their sum is
/// `engine_at_work`, and they are the people [`home_wages`] shares the crew's wages among.
fn at_work_by_home(roster: &Roster, crew: u32) -> Result<Vec<(u32, u64)>, CountyReviewError> {
    let mut away_from = 0_u64;
    let mut holders = vec![(crew, 0_u64)];
    for row in &roster.away {
        if row.home == crew {
            away_from = roster::checked_add(away_from, row.at_work)?;
        } else if row.host == crew && row.at_work > 0 {
            holders.push((row.home, row.at_work));
        }
    }
    holders[0].1 = roster
        .crew_at_work(crew)
        .checked_sub(away_from)
        .ok_or(CountyReviewError::RosterEngineMismatch)?;
    Ok(holders)
}

/// `total` of what `crew` was paid, placed with the rows of its people's home crews by [`home_wages`]'
/// rule: in proportion to the people the engine counts at work with it, its own people present and each
/// home crew's people away there. The units left over go by largest remainder, so that the parts add up
/// to `total` exactly; the crew's own people come first, then its guests by home crew, and an exact tie
/// goes to the earlier. Returns each home crew and its part, in that order, the crew's own included.
///
/// # Errors
///
/// `RosterEngineMismatch` where more of the crew's people are away than its rows hold, and `Arithmetic`
/// where the engine counts nobody at work with the crew and `total` is not zero, or a product leaves its
/// range.
pub(crate) fn place_with_homes(
    roster: &Roster,
    crew: u32,
    total: u128,
) -> Result<Vec<(u32, u128)>, CountyReviewError> {
    let holders = at_work_by_home(roster, crew)?;
    let weights: Vec<u64> = holders.iter().map(|holder| holder.1).collect();
    let parts = split::split_by_largest_remainder(total, &weights)?;
    Ok(holders
        .iter()
        .zip(parts)
        .map(|(holder, part)| (holder.0, part))
        .collect())
}
