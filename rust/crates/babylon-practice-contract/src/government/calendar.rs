//! The calendar (ADR364; design B.7).
//!
//! The engine keeps no calendar date: a period is [`DAYS_PER_TICK`] days and a year is 13
//! periods. The government's rules have legal dates, so each date is put in the period that holds
//! it, counted from the Designed opening date. Every legal date here is Michigan's, for the Wayne
//! County Commission: filing closes, qualifying petitions close, the August primary and its
//! nominees' news, the November count, and the seating.
//!
//! Integer day arithmetic on the proleptic Gregorian calendar. No clock and no time zone is read.

use babylon_kernel::clock::DAYS_PER_TICK;

use super::law::GovernmentError;

/// A day of the civil calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CivilDate {
    year: u16,
    month: u8,
    day: u8,
}

/// The first and last years a date may name.
const FIRST_YEAR: u16 = 1;
const LAST_YEAR: u16 = 9999;

/// The days a week holds.
const DAYS_PER_WEEK: i64 = 7;

/// Designed (design Section H, question 4; the owner's ruling of 16 December 2026): the game
/// opens on 1 January 2025, the first day of period 1. The periods of the Michigan minimum wage
/// row's steps are worked from it too.
pub const GOVERNMENT_OPENING: CivilDate = CivilDate {
    year: 2025,
    month: 1,
    day: 1,
};

/// Observed (MCL 168.163, by MCL 46.411): a candidate for county commissioner files by 4 p.m. on
/// the fifteenth Tuesday before the August primary.
const FILING_TUESDAYS_BEFORE_PRIMARY: i64 = 15;

/// Observed (MCL 168.590c): a qualifying petition of a candidate without party affiliation is
/// filed by 4 p.m. on the 110th day before the general November election.
const QUALIFYING_DAYS_BEFORE_ELECTION: i64 = 110;

/// August and November.
const AUGUST: u8 = 8;
const NOVEMBER: u8 = 11;

impl CivilDate {
    /// The date, if the calendar has it.
    ///
    /// # Errors
    ///
    /// `InvalidDate` for a year outside 1 to 9999, a month outside 1 to 12, or a day the month
    /// does not hold.
    pub const fn new(year: u16, month: u8, day: u8) -> Result<Self, GovernmentError> {
        if year < FIRST_YEAR || year > LAST_YEAR || month == 0 || month > 12 || day == 0 {
            return Err(GovernmentError::InvalidDate);
        }
        if day > days_in_month(year, month) {
            return Err(GovernmentError::InvalidDate);
        }
        Ok(Self { year, month, day })
    }

    /// The year.
    #[must_use]
    pub const fn year(self) -> u16 {
        self.year
    }

    /// The month, 1 to 12.
    #[must_use]
    pub const fn month(self) -> u8 {
        self.month
    }

    /// The day of the month.
    #[must_use]
    pub const fn day(self) -> u8 {
        self.day
    }

    /// Days since 1 January 1970, negative before it (H. Hinnant's `days_from_civil`).
    fn days_from_epoch(self) -> i64 {
        let month = i64::from(self.month);
        let year = i64::from(self.year) - i64::from(month <= 2);
        let era = year.div_euclid(400);
        let year_of_era = year - era * 400;
        let shifted_month = (month + 9) % 12;
        let day_of_year = (153 * shifted_month + 2) / 5 + i64::from(self.day) - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        era * 146_097 + day_of_era - 719_468
    }

    /// The date `days` days since 1 January 1970 (H. Hinnant's `civil_from_days`).
    fn from_days_from_epoch(days: i64) -> Result<Self, GovernmentError> {
        let shifted = days + 719_468;
        let era = shifted.div_euclid(146_097);
        let day_of_era = shifted - era * 146_097;
        let year_of_era =
            (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let shifted_month = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
        let month = if shifted_month < 10 {
            shifted_month + 3
        } else {
            shifted_month - 9
        };
        let year = year_of_era + era * 400 + i64::from(month <= 2);
        let narrow = |value: i64| u8::try_from(value).map_err(|_| GovernmentError::InvalidDate);
        Self::new(
            u16::try_from(year).map_err(|_| GovernmentError::InvalidDate)?,
            narrow(month)?,
            narrow(day)?,
        )
    }

    /// The day of the week, Monday 0 to Sunday 6. 1 January 1970 was a Thursday.
    fn weekday_from_monday(self) -> i64 {
        (self.days_from_epoch() + 3).rem_euclid(DAYS_PER_WEEK)
    }

    /// The date `days` days later, or earlier where `days` is negative.
    fn plus_days(self, days: i64) -> Result<Self, GovernmentError> {
        let moved = self
            .days_from_epoch()
            .checked_add(days)
            .ok_or(GovernmentError::Arithmetic)?;
        Self::from_days_from_epoch(moved)
    }
}

const fn is_leap_year(year: u16) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

const fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        2 if is_leap_year(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The period that holds `date`: period 1 is the [`DAYS_PER_TICK`] days from `opening`.
///
/// # Errors
///
/// `DateBeforeOpening` for a date before `opening`.
pub fn period_holding(opening: CivilDate, date: CivilDate) -> Result<u64, GovernmentError> {
    let days = u64::try_from(date.days_from_epoch() - opening.days_from_epoch())
        .map_err(|_| GovernmentError::DateBeforeOpening)?;
    Ok(days / DAYS_PER_TICK + 1)
}

/// The Tuesday after the first Monday of `month` in `year`.
fn tuesday_after_first_monday(year: u16, month: u8) -> Result<CivilDate, GovernmentError> {
    let first = CivilDate::new(year, month, 1)?;
    let to_monday = (DAYS_PER_WEEK - first.weekday_from_monday()) % DAYS_PER_WEEK;
    first.plus_days(to_monday + 1)
}

/// Observed (MCL 168.534): Michigan's general primary is held "on the Tuesday after the first
/// Monday in August before every general November election".
///
/// # Errors
///
/// `InvalidDate` for a year outside the calendar's.
pub fn michigan_august_primary(year: u16) -> Result<CivilDate, GovernmentError> {
    tuesday_after_first_monday(year, AUGUST)
}

/// Observed (MCL 168.641(1)(c)): "The November regular election date, which is the first Tuesday
/// after the first Monday in November."
///
/// # Errors
///
/// `InvalidDate` for a year outside the calendar's.
pub fn michigan_november_election(year: u16) -> Result<CivilDate, GovernmentError> {
    tuesday_after_first_monday(year, NOVEMBER)
}

/// Observed (MCL 168.163, by MCL 46.411): filing for county commissioner closes at 4 p.m. on the
/// fifteenth Tuesday before the August primary, 105 days before it.
///
/// # Errors
///
/// `InvalidDate` for a year outside the calendar's.
pub fn michigan_filing_deadline(year: u16) -> Result<CivilDate, GovernmentError> {
    michigan_august_primary(year)?.plus_days(-FILING_TUESDAYS_BEFORE_PRIMARY * DAYS_PER_WEEK)
}

/// Observed (MCL 168.590c): a qualifying petition without party affiliation closes at 4 p.m. on the
/// 110th day before the general November election.
///
/// # Errors
///
/// `InvalidDate` for a year outside the calendar's.
pub fn michigan_qualifying_deadline(year: u16) -> Result<CivilDate, GovernmentError> {
    michigan_november_election(year)?.plus_days(-QUALIFYING_DAYS_BEFORE_ELECTION)
}

/// Observed (MCL 46.410(2), applied to a charter county's commissioners by MCL 45.514 as 2021 PA
/// 121 amended it): "The term of office begins on January 1 following the election."
///
/// # Errors
///
/// `InvalidDate` for a year outside the calendar's.
pub fn county_term_begins(election_year: u16) -> Result<CivilDate, GovernmentError> {
    let year = election_year
        .checked_add(1)
        .ok_or(GovernmentError::InvalidDate)?;
    CivilDate::new(year, 1, 1)
}

/// One county election, each legal date in the period that holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ElectionCycle {
    /// The year of the November election.
    pub election_year: u16,
    /// The period in which filing in a party's primary closes.
    pub filing_closes: u64,
    /// The period in which a qualifying petition without party affiliation closes. Where it shares
    /// a period with the primary, petitions are checked before the primary is counted.
    pub qualifying_closes: u64,
    /// The period of the August primary.
    pub primary: u64,
    /// The period in which the primary's nominees are news: the primary's N+1.
    pub nominees_news: u64,
    /// The period of the November general election, when the count is taken.
    pub count: u64,
    /// The period in which the members elected take their seats.
    pub seated: u64,
}

/// The county's elections: every `term_years` years after the last election before the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CountyElectionCalendar {
    opening: CivilDate,
    last_election_year: u16,
    term_years: u16,
}

impl CountyElectionCalendar {
    /// The calendar of a body last elected in `last_election_year` for terms of `term_years`.
    ///
    /// # Errors
    ///
    /// `InvalidElectionTerms` for a term of no years, `InvalidDate` where the first election's
    /// year is outside the calendar's, and `DateBeforeOpening` where its filing closes before the
    /// game opens.
    pub fn new(
        opening: CivilDate,
        last_election_year: u16,
        term_years: u16,
    ) -> Result<Self, GovernmentError> {
        if term_years == 0 {
            return Err(GovernmentError::InvalidElectionTerms);
        }
        let calendar = Self {
            opening,
            last_election_year,
            term_years,
        };
        let first = last_election_year
            .checked_add(term_years)
            .ok_or(GovernmentError::InvalidDate)?;
        calendar.dated_cycle(first)?;
        Ok(calendar)
    }

    /// The year of the last election before the game.
    #[must_use]
    pub const fn last_election_year(self) -> u16 {
        self.last_election_year
    }

    /// The years of a term.
    #[must_use]
    pub const fn term_years(self) -> u16 {
        self.term_years
    }

    /// The election of `election_year`.
    ///
    /// # Errors
    ///
    /// `InvalidElectionTerms` for a year that holds no election of the body in the game, and the
    /// refusals of the dates.
    pub fn cycle(self, election_year: u16) -> Result<ElectionCycle, GovernmentError> {
        if election_year <= self.last_election_year
            || !(election_year - self.last_election_year).is_multiple_of(self.term_years)
        {
            return Err(GovernmentError::InvalidElectionTerms);
        }
        self.dated_cycle(election_year)
    }

    fn dated_cycle(self, election_year: u16) -> Result<ElectionCycle, GovernmentError> {
        let period = |date: CivilDate| period_holding(self.opening, date);
        let primary = period(michigan_august_primary(election_year)?)?;
        Ok(ElectionCycle {
            election_year,
            filing_closes: period(michigan_filing_deadline(election_year)?)?,
            qualifying_closes: period(michigan_qualifying_deadline(election_year)?)?,
            primary,
            nominees_news: primary.checked_add(1).ok_or(GovernmentError::Arithmetic)?,
            count: period(michigan_november_election(election_year)?)?,
            seated: period(county_term_begins(election_year)?)?,
        })
    }

    /// The elections whose count falls in or before `final_period`, in order.
    ///
    /// # Errors
    ///
    /// The refusals of the dates.
    pub fn cycles_through(self, final_period: u64) -> Result<Vec<ElectionCycle>, GovernmentError> {
        let mut cycles = Vec::new();
        let mut year = self.last_election_year;
        loop {
            year = match year.checked_add(self.term_years) {
                Some(next) if next <= LAST_YEAR => next,
                _ => return Ok(cycles),
            };
            let cycle = self.dated_cycle(year)?;
            if cycle.count > final_period {
                return Ok(cycles);
            }
            cycles.push(cycle);
        }
    }
}
