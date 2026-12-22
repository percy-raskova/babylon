//! Who stands where (ADR364 R17, R18; design B.9.2 to B.9.4, B.9.7).
//!
//! A cycle's ballot is every candidacy for a seat of the body: the incumbents standing again,
//! without an act, for every seat they hold, in the primary of the line they hold it on; and every
//! filing, in a party's primary or without party affiliation. From it come the primaries, each a
//! seat and a line, and, once the primaries have named their nominees, the general election's
//! slates for each seat.
//!
//! The ballot is worked out from the body, the parties and the filings, and keeps nothing else, so
//! a caller keeps the filings and builds the ballot again.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::body::Body;
use super::law::GovernmentError;
use super::party::{Candidacy, Filing, PartyLine, PartyTerms, Road};

/// A cycle's candidacies, in order of seat, road, filing and organization, each organization once
/// for a seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ballot {
    candidacies: Vec<Candidacy>,
}

/// One party's primary for one seat: the line and the candidacies that stand in it, in the
/// ballot's order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Primary {
    /// The seat's number.
    pub seat: u16,
    /// The party's line.
    pub line: PartyLine,
    /// The candidacies in the primary.
    pub candidacies: Vec<Candidacy>,
}

impl Primary {
    /// Whether the primary is counted: it has two slates or more (design B.9.3).
    #[must_use]
    pub fn is_contested(&self) -> bool {
        self.candidacies.len() > 1
    }
}

/// A line's nominee for a seat: the slate of its primary that the count named, or its one slate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Nominee {
    /// The seat's number.
    pub seat: u16,
    /// The party's line.
    pub line: PartyLine,
    /// The nominee's organization.
    pub organization: u64,
}

/// A seat whose general election had one slate: it takes the seat without a count (design B.9.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Elected {
    /// The seat's number.
    pub seat: u16,
    /// The organization that takes it.
    pub organization: u64,
    /// The line it is won on, or none.
    pub line: Option<PartyLine>,
}

/// The road the incumbents stand again on for a seat they hold: the primary of its line, or the
/// general election where the seat has no line.
fn standing_again_road(
    line: Option<PartyLine>,
    parties: Option<&PartyTerms>,
) -> Result<Road, GovernmentError> {
    let Some(line) = line else {
        return Ok(Road::WithoutAffiliation);
    };
    // A seat held on a line needs the game's party of that line. A party that nominates by
    // convention takes its holder as its nominee: the slice plays no convention (design B.9.9).
    match parties.and_then(|parties| parties.party(line)) {
        Some(_) => Ok(Road::Primary(line)),
        None => Err(GovernmentError::LineNotListed),
    }
}

/// Checks a filing's road against the game's parties.
fn check_road(road: Road, parties: Option<&PartyTerms>) -> Result<(), GovernmentError> {
    let Road::Primary(line) = road else {
        return Ok(());
    };
    let parties = parties.ok_or(GovernmentError::LineNotListed)?;
    if parties.party(line).is_none() {
        Err(GovernmentError::LineNotListed)
    } else if parties.holds_a_primary(line) {
        Ok(())
    } else {
        Err(GovernmentError::NoPrimaryOnLine)
    }
}

impl Ballot {
    /// The ballot of `body` for a cycle: `incumbents` stand again for every seat they hold, on that
    /// seat's line (design B.9.2), and every filing of `filed` stands on its road.
    ///
    /// # Errors
    ///
    /// The refusals of [`Body::validate`]; `CandidacyNotCanonical` for a filing of no organization,
    /// in no period, or standing again, and for no incumbents; `NoSuchSeat`; `LineNotListed` for a
    /// road or a seat's line of a party the game does not hold, or a line in a game without
    /// parties; `NoPrimaryOnLine` for a filing in the primary of a party that nominates by
    /// convention; and `CandidacyTwice` for an organization that stands twice for a seat.
    pub fn new(
        body: &Body,
        parties: Option<&PartyTerms>,
        incumbents: u64,
        filed: Vec<Candidacy>,
    ) -> Result<Self, GovernmentError> {
        body.validate()?;
        if incumbents == 0 {
            return Err(GovernmentError::CandidacyNotCanonical);
        }
        let mut candidacies = Vec::with_capacity(body.seats.len() + filed.len());
        for seat in body
            .seats
            .iter()
            .filter(|seat| seat.organization == incumbents)
        {
            candidacies.push(Candidacy {
                organization: incumbents,
                seat: seat.number,
                road: standing_again_road(seat.line, parties)?,
                filing: Filing::StandsAgain,
            });
        }
        for filing in filed {
            let in_a_period = matches!(filing.filing, Filing::Filed { period } if period > 0);
            if filing.organization == 0 || !in_a_period {
                return Err(GovernmentError::CandidacyNotCanonical);
            }
            if !body.seats.iter().any(|seat| seat.number == filing.seat) {
                return Err(GovernmentError::NoSuchSeat);
            }
            check_road(filing.road, parties)?;
            candidacies.push(filing);
        }
        let mut standing = BTreeSet::new();
        if !candidacies
            .iter()
            .all(|candidacy| standing.insert((candidacy.organization, candidacy.seat)))
        {
            return Err(GovernmentError::CandidacyTwice);
        }
        candidacies.sort_by_key(|candidacy| {
            (
                candidacy.seat,
                candidacy.road,
                candidacy.filing,
                candidacy.organization,
            )
        });
        Ok(Self { candidacies })
    }

    /// The candidacies, in the ballot's order.
    #[must_use]
    pub fn candidacies(&self) -> &[Candidacy] {
        &self.candidacies
    }

    /// The seats `organization` stands for, in order.
    #[must_use]
    pub fn seats_of(&self, organization: u64) -> Vec<u16> {
        self.candidacies
            .iter()
            .filter(|candidacy| candidacy.organization == organization)
            .map(|candidacy| candidacy.seat)
            .collect()
    }

    /// Every primary with a slate, in order of seat and line. A game without parties holds none.
    #[must_use]
    pub fn primaries(&self) -> Vec<Primary> {
        let mut primaries: BTreeMap<(u16, PartyLine), Vec<Candidacy>> = BTreeMap::new();
        for candidacy in &self.candidacies {
            if let Road::Primary(line) = candidacy.road {
                primaries
                    .entry((candidacy.seat, line))
                    .or_default()
                    .push(*candidacy);
            }
        }
        primaries
            .into_iter()
            .map(|((seat, line), candidacies)| Primary {
                seat,
                line,
                candidacies,
            })
            .collect()
    }

    /// The general election's slates for each seat that has one, in order of seat: each line's
    /// nominee and each candidacy without party affiliation (design B.9.4). A line has a nominee
    /// only where an organization stands on it.
    ///
    /// # Errors
    ///
    /// `NomineesNotOfBallot` where `nominees` are not one for each primary of the ballot, each an
    /// organization that stood in that primary.
    pub fn general(&self, nominees: &[Nominee]) -> Result<Vec<Vec<Candidacy>>, GovernmentError> {
        let primaries = self.primaries();
        let mut named: BTreeMap<(u16, PartyLine), u64> = BTreeMap::new();
        for nominee in nominees {
            if named
                .insert((nominee.seat, nominee.line), nominee.organization)
                .is_some()
            {
                return Err(GovernmentError::NomineesNotOfBallot);
            }
        }
        if named.len() != primaries.len() {
            return Err(GovernmentError::NomineesNotOfBallot);
        }
        let mut seats: BTreeMap<u16, Vec<Candidacy>> = BTreeMap::new();
        for primary in &primaries {
            let organization = named
                .get(&(primary.seat, primary.line))
                .ok_or(GovernmentError::NomineesNotOfBallot)?;
            let candidacy = primary
                .candidacies
                .iter()
                .find(|candidacy| candidacy.organization == *organization)
                .ok_or(GovernmentError::NomineesNotOfBallot)?;
            seats.entry(primary.seat).or_default().push(*candidacy);
        }
        for candidacy in &self.candidacies {
            if candidacy.road == Road::WithoutAffiliation {
                seats.entry(candidacy.seat).or_default().push(*candidacy);
            }
        }
        Ok(seats.into_values().collect())
    }
}

/// The incumbents' filings in `period` (design B.9.7, ADR364 R21): against every seat of `body`
/// another organization holds, in the primary of the line the incumbents held that seat on as the
/// game opened, which `parties` gives; without party affiliation in a game without parties. While
/// the incumbents hold every seat they file nothing.
///
/// The filing is the top act of the incumbents' ranking under Amendment AN: it costs the owners
/// almost nothing and can only win seats.
///
/// # Errors
///
/// The refusals of [`Body::validate`]; `CandidacyNotCanonical` for no incumbents or a filing in no
/// period; `OpeningLinesShape` where `parties` gives no line for a seat; and `NoPrimaryOnLine` for
/// an opening line whose party nominates by convention.
pub fn incumbents_filings(
    body: &Body,
    parties: Option<&PartyTerms>,
    incumbents: u64,
    period: u64,
) -> Result<Vec<Candidacy>, GovernmentError> {
    body.validate()?;
    if incumbents == 0 || period == 0 {
        return Err(GovernmentError::CandidacyNotCanonical);
    }
    let mut filed = Vec::new();
    for seat in body
        .seats
        .iter()
        .filter(|seat| seat.organization != incumbents)
    {
        let road = match parties {
            None => Road::WithoutAffiliation,
            Some(parties) => {
                let line = parties
                    .opening_lines()
                    .get(usize::from(seat.number) - 1)
                    .copied()
                    .ok_or(GovernmentError::OpeningLinesShape)?;
                let road = Road::Primary(line);
                check_road(road, Some(parties))?;
                road
            }
        };
        filed.push(Candidacy {
            organization: incumbents,
            seat: seat.number,
            road,
            filing: Filing::Filed { period },
        });
    }
    Ok(filed)
}
