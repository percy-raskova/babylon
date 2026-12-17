//! The calendar (ADR364; design B.7, F.3 step 0): the legal dates of a Wayne County Commission
//! election, each put in the 28-day period that holds it, counted from the Designed opening of
//! 1 January 2025.
//!
//! Every date below is worked by hand from a printed calendar; none is read from the code.
use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    CivilDate, CountyElectionCalendar, ElectionCycle, GovernmentError, GOVERNMENT_OPENING,
};

fn date(year: u16, month: u8, day: u8) -> CivilDate {
    CivilDate::new(year, month, day).expect("a day of the calendar")
}

fn period(day: CivilDate) -> u64 {
    practice_contract::period_holding(GOVERNMENT_OPENING, day).expect("a day after the opening")
}

#[test]
fn a_day_is_one_of_the_calendar() {
    assert_eq!(GOVERNMENT_OPENING, date(2025, 1, 1));
    assert!(CivilDate::new(2028, 2, 29).is_ok(), "2028 is a leap year");
    assert!(CivilDate::new(2000, 2, 29).is_ok(), "2000 is a leap year");
    for (year, month, day) in [
        (2027, 2, 29),
        (2100, 2, 29),
        (2025, 4, 31),
        (2025, 13, 1),
        (2025, 0, 1),
        (2025, 1, 0),
        (2025, 1, 32),
        (0, 1, 1),
    ] {
        assert_eq!(
            CivilDate::new(year, month, day),
            Err(GovernmentError::InvalidDate),
            "{year}-{month}-{day}"
        );
    }
}

#[test]
fn a_period_is_28_days_from_the_opening() {
    assert_eq!(period(date(2025, 1, 1)), 1);
    assert_eq!(
        period(date(2025, 1, 28)),
        1,
        "day 27 is the first period's last"
    );
    assert_eq!(period(date(2025, 1, 29)), 2, "day 28 opens the second");
    assert_eq!(period(date(2025, 12, 31)), 14, "13 periods are 364 days");
    assert_eq!(
        practice_contract::period_holding(GOVERNMENT_OPENING, date(2024, 12, 31)),
        Err(GovernmentError::DateBeforeOpening)
    );
}

/// The Michigan minimum wage row's periods (step 1) were worked from the same opening; this holds
/// them to the calendar's own arithmetic.
#[test]
fn the_michigan_minimum_wage_steps_stand_in_the_periods_of_their_legal_dates() {
    let row = practice_contract::michigan_minimum_wage_row();
    for (legal_date, hourly_micros) in [
        (date(2025, 2, 21), 12_480_000),
        (date(2026, 1, 1), 13_730_000),
        (date(2027, 1, 1), 15_000_000),
    ] {
        let from = period(legal_date);
        assert_eq!(row.floor_at(from), Some(hourly_micros), "{legal_date:?}");
        assert_ne!(
            row.floor_at(from - 1),
            Some(hourly_micros),
            "the step opens in the period of {legal_date:?} and not before"
        );
    }
}

/// MCL 168.534 and MCL 168.641(1)(c): the Tuesday after the first Monday of August and of
/// November. Where a month opens on a Tuesday its first Monday is the 7th, so election day is the
/// 8th, never the 1st.
#[test]
fn election_days_are_the_tuesday_after_the_first_monday() {
    for (year, august, november) in [
        (2026, date(2026, 8, 4), date(2026, 11, 3)),
        (2028, date(2028, 8, 8), date(2028, 11, 7)),
        (2032, date(2032, 8, 3), date(2032, 11, 2)),
        (2036, date(2036, 8, 5), date(2036, 11, 4)),
        (2040, date(2040, 8, 7), date(2040, 11, 6)),
        (2044, date(2044, 8, 2), date(2044, 11, 8)),
    ] {
        assert_eq!(practice_contract::michigan_august_primary(year), Ok(august));
        assert_eq!(
            practice_contract::michigan_november_election(year),
            Ok(november)
        );
    }
}

/// MCL 168.163, by MCL 46.411: the fifteenth Tuesday before the August primary, 105 days.
#[test]
fn filing_closes_on_the_fifteenth_tuesday_before_the_primary() {
    for (year, closes) in [
        (2028, date(2028, 4, 25)),
        (2032, date(2032, 4, 20)),
        (2036, date(2036, 4, 22)),
        (2040, date(2040, 4, 24)),
        (2044, date(2044, 4, 19)),
    ] {
        assert_eq!(
            practice_contract::michigan_filing_deadline(year),
            Ok(closes)
        );
    }
}

/// Design B.7: the state elections of 2026 fall at period 24 and are not played.
#[test]
fn the_state_elections_of_2026_fall_at_period_24() {
    let november = practice_contract::michigan_november_election(2026).expect("a day");
    assert_eq!(period(november), 24);
}

/// Design B.7 and the owner's ruling that primaries are in the build: filing closes, the August
/// primary, the November count and the seating, for the five cycles of a 260-period game.
#[test]
fn the_five_cycles_of_a_game_fall_in_their_periods() {
    let calendar = CountyElectionCalendar::new(GOVERNMENT_OPENING, 2024, 4).expect("the terms");
    let cycles = calendar.cycles_through(260).expect("the calendar");
    let expected = [
        (2028, 44, 47, 47, 51, 53),
        (2032, 96, 99, 99, 103, 105),
        (2036, 148, 151, 152, 155, 157),
        (2040, 200, 203, 204, 207, 209),
        (2044, 252, 256, 256, 259, 261),
    ]
    .map(
        |(election_year, filing_closes, qualifying_closes, primary, count, seated)| ElectionCycle {
            election_year,
            filing_closes,
            qualifying_closes,
            primary,
            nominees_news: primary + 1,
            count,
            seated,
        },
    );
    assert_eq!(cycles, expected.to_vec());
    for cycle in &cycles {
        assert_eq!(
            cycle.seated,
            cycle.count + 2,
            "1 January is also N+2 in {}",
            cycle.election_year
        );
    }
    assert!(
        cycles[4].seated > 260,
        "the members elected in 2044 are seated after the game"
    );
}

#[test]
fn the_calendar_holds_the_cycles_whose_count_falls_in_the_game() {
    let calendar = CountyElectionCalendar::new(GOVERNMENT_OPENING, 2024, 4).expect("the terms");
    let years = |final_period: u64| -> Vec<u16> {
        calendar
            .cycles_through(final_period)
            .expect("the calendar")
            .iter()
            .map(|cycle| cycle.election_year)
            .collect()
    };
    assert_eq!(years(50), Vec::<u16>::new(), "no count before period 51");
    assert_eq!(years(51), vec![2028]);
    assert_eq!(years(102), vec![2028]);
    assert_eq!(years(103), vec![2028, 2032]);
    assert_eq!(
        calendar.cycle(2028),
        Ok(ElectionCycle {
            election_year: 2028,
            filing_closes: 44,
            qualifying_closes: 47,
            primary: 47,
            nominees_news: 48,
            count: 51,
            seated: 53,
        })
    );
}

#[test]
fn terms_the_calendar_cannot_hold_are_refused() {
    assert_eq!(
        CountyElectionCalendar::new(GOVERNMENT_OPENING, 2024, 0),
        Err(GovernmentError::InvalidElectionTerms),
        "a term of no years"
    );
    assert_eq!(
        CountyElectionCalendar::new(GOVERNMENT_OPENING, 2022, 2),
        Err(GovernmentError::DateBeforeOpening),
        "the 2024 cycle's filing closed before the game opened"
    );
    assert_eq!(
        CountyElectionCalendar::new(GOVERNMENT_OPENING, 9998, 4),
        Err(GovernmentError::InvalidDate),
        "a year past the calendar's"
    );
    let calendar = CountyElectionCalendar::new(GOVERNMENT_OPENING, 2024, 4).expect("the terms");
    assert_eq!(
        calendar.cycle(2030),
        Err(GovernmentError::InvalidElectionTerms),
        "no county election in 2030"
    );
    assert_eq!(
        calendar.cycle(2024),
        Err(GovernmentError::InvalidElectionTerms),
        "the 2024 election is before the game"
    );
}
