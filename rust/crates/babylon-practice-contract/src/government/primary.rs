//! The primary count (ADR364 R18; design B.9.3, B.9.8).
//!
//! A primary is counted for each seat and each party whose primary for that seat has two slates
//! or more; a primary with one slate is not counted, and that slate is the party's nominee.
//! Michigan's primary is open, and a voter votes on one party's ticket only (MCL 168.576), so every
//! household of the district may vote in one primary at most: the one whose contest moves it most,
//! by the one rule of the general count. Nothing else decides which ballot it takes: no
//! registration, no habit and no label. A line carries no votes of its own (design B.9.5), so
//! giving every slate another line leaves the count as it was.
//!
//! The most votes nominate (MCL 168.581, as Ballotpedia gives it). A tie keeps the seat's holder
//! where it stands in the primary; otherwise it goes to the slate that filed first, then to the
//! lower organization number (a Designed rule: no source for Michigan's rule on a tied primary was
//! read, and the count has no lot).

use serde::{Deserialize, Serialize};

use super::ballot::{Ballot, Nominee};
use super::body::Body;
use super::election::{self, BodyCount, Contest, Electorate, Reading, Slate};
use super::law::{GovernmentError, LawRegister};

/// The primaries of a cycle: the contested ones counted, and each line's nominee for each seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrimaryCount {
    /// One count for each primary with two slates or more, in order of seat and line, and the
    /// hours its votes take, charged in the primary's period.
    pub count: BodyCount,
    /// Each primary's nominee, in order of seat and line: its one slate, or the winner of its
    /// count.
    pub nominees: Vec<Nominee>,
}

/// Counts a cycle's primaries (design B.9.3): every primary of `ballot` with two slates or more,
/// on the roster as it stood. A household of a seat's district votes in the contested primary of
/// that seat that moves it most, by the one rule, while its group has hours; the payroll's
/// standing slate in a primary is the body's holder where it stands there
/// ([`election::payroll_standing_vote`]). `slates` are the campaigns of the organizations that
/// stand, each for the seats it stands for on the ballot; an organization that gave none reached
/// nobody.
///
/// The count is a function of its arguments and nothing else: the same state gives the same
/// count, in whatever order the filings and slates are given.
///
/// # Errors
///
/// The refusals of [`election::count_general`] but `NomineesNotOfBallot`.
pub fn count_primaries(
    electorate: &Electorate<'_>,
    body: &Body,
    register: &LawRegister,
    ballot: &Ballot,
    slates: &[Slate],
) -> Result<PrimaryCount, GovernmentError> {
    let reading = Reading::of_ballot(electorate, body, register, ballot, slates)?;
    let body_holder = body.held_by()?;
    let primaries = ballot.primaries();
    let mut contests = Vec::new();
    for primary in primaries.iter().filter(|primary| primary.is_contested()) {
        contests.push(Contest::new(
            election::seat_of(body, primary.seat)?,
            Some(primary.line),
            &primary.candidacies,
            body_holder,
            &reading.campaigns,
        ));
    }
    let count = election::count_contests(electorate, &reading.books, body, &contests)?;
    let mut nominees = Vec::with_capacity(primaries.len());
    for primary in &primaries {
        let organization = if primary.is_contested() {
            count
                .seats
                .iter()
                .find(|counted| {
                    counted.seat == primary.seat && counted.primary == Some(primary.line)
                })
                .map(|counted| counted.winner)
        } else {
            primary
                .candidacies
                .first()
                .map(|candidacy| candidacy.organization)
        };
        nominees.push(Nominee {
            seat: primary.seat,
            line: primary.line,
            organization: organization.ok_or(GovernmentError::Arithmetic)?,
        });
    }
    Ok(PrimaryCount { count, nominees })
}
