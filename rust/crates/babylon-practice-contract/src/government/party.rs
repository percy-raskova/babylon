//! Parties, lines and candidacies (ADR364 R16, R17; design B.9.1, B.9.2).
//!
//! A party is a line on the ballot and nothing more: a row with a number, a name and a standing in
//! Michigan law. It has no fund, no members, no hours and no acts, and it is not an organization:
//! only concrete organizations act (PER-269). The seats held on its line are read from the body
//! ([`super::Body::seats_on_line`]), never stored.
//!
//! The game names a party by kind and never by its real name (ADR334 V5): the larger party and the
//! smaller party, by their seats on the Commission as the game opens. The names do not follow later
//! counts.

use std::fmt::{Display, Formatter, Result as FormatResult};
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use super::law::GovernmentError;

/// Observed (MCL 168.544f): a qualifying petition for an office whose district holds 100,000 to
/// 199,999 people needs 900 to 1,500 signatures. MCL 168.590b reads 2 per cent of the district's
/// vote for governor instead; which governs a county commissioner was not settled (design B.9.2),
/// so the statute's minimum is captured.
pub const MICHIGAN_QUALIFYING_PETITION_MINIMUM: u64 = 900;

/// Observed (Wikipedia's table of the Wayne County Commission, read 16 December 2026): district 9
/// (Plymouth Township, Northville, Livonia) is held on the smaller party's line, and the other 14 on
/// the larger party's.
const WAYNE_SMALLER_PARTY_DISTRICT: u16 = 9;

/// A party's line on the ballot. The list is closed: a line that is not here cannot be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum PartyLine {
    /// The party that holds 14 of the Commission's 15 seats as the game opens.
    LargerParty,
    /// The party that holds one seat of the Commission as the game opens.
    SmallerParty,
}

impl PartyLine {
    /// Every line, in the list's order.
    pub const ALL: [Self; 2] = [Self::LargerParty, Self::SmallerParty];

    /// The party's number.
    #[must_use]
    pub const fn number(self) -> u16 {
        match self {
            Self::LargerParty => 1,
            Self::SmallerParty => 2,
        }
    }

    /// The line's one name in bytes.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::LargerParty => "larger_party",
            Self::SmallerParty => "smaller_party",
        }
    }

    /// The party's name, by kind.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::LargerParty => "the larger party",
            Self::SmallerParty => "the smaller party",
        }
    }
}

impl Display for PartyLine {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        f.write_str(self.slug())
    }
}

impl FromStr for PartyLine {
    type Err = GovernmentError;

    fn from_str(slug: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|line| line.slug() == slug)
            .ok_or(GovernmentError::LineNotListed)
    }
}

impl TryFrom<String> for PartyLine {
    type Error = GovernmentError;

    fn try_from(slug: String) -> Result<Self, Self::Error> {
        slug.parse()
    }
}

impl From<PartyLine> for String {
    fn from(line: PartyLine) -> Self {
        line.slug().to_owned()
    }
}

/// How a party nominates, by its standing in Michigan law (MCL 168.532).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Nomination {
    /// Its principal candidate took 5 per cent or more of the vote for Secretary of State, so it
    /// nominates at the August primary.
    Primary,
    /// A smaller party nominates by caucus or convention. The slice does not play a convention
    /// (design B.9.9), so its line holds no primary.
    CaucusOrConvention,
}

impl FromStr for Nomination {
    type Err = GovernmentError;

    fn from_str(slug: &str) -> Result<Self, Self::Err> {
        match slug {
            "primary" => Ok(Self::Primary),
            "caucus_or_convention" => Ok(Self::CaucusOrConvention),
            _ => Err(GovernmentError::NominationNotListed),
        }
    }
}

/// A party: its line, which gives its number and name, and how it nominates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Party {
    /// Its line.
    pub line: PartyLine,
    /// How it nominates.
    pub nominates: Nomination,
}

/// Michigan's two parties of the Commission. Observed (MCL 168.532): the principal candidate of
/// each took 5 per cent or more of the vote for Secretary of State, so both nominate at the August
/// primary.
#[must_use]
pub fn michigan_parties() -> Vec<Party> {
    PartyLine::ALL
        .into_iter()
        .map(|line| Party {
            line,
            nominates: Nomination::Primary,
        })
        .collect()
}

/// The lines of the Wayne County Commission's 15 seats as the game opens, by seat number from 1.
/// Observed: district 9 on the smaller party's line, the other 14 on the larger party's.
#[must_use]
pub fn wayne_county_commission_opening_lines() -> Vec<PartyLine> {
    (1..=super::body::WAYNE_COUNTY_COMMISSION_SEATS)
        .map(|seat| {
            if seat == WAYNE_SMALLER_PARTY_DISTRICT {
                PartyLine::SmallerParty
            } else {
                PartyLine::LargerParty
            }
        })
        .collect()
}

/// A body's partisan terms: the parties of the game, the line of each seat as the game opens, and
/// the signatures a qualifying petition needs. A game without them has no lines and holds no
/// primary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyTerms {
    parties: Vec<Party>,
    opening_lines: Vec<PartyLine>,
    qualifying_petition_signatures: u64,
}

impl PartyTerms {
    /// The terms, checked.
    ///
    /// # Errors
    ///
    /// `PartiesNotCanonical` for no party, or parties not in the list's order and each once;
    /// `LineNotListed` for a seat that opens on the line of a party the game does not hold; and
    /// `InvalidPetition` for a petition of no signature.
    pub fn new(
        parties: Vec<Party>,
        opening_lines: Vec<PartyLine>,
        qualifying_petition_signatures: u64,
    ) -> Result<Self, GovernmentError> {
        let in_order = parties.windows(2).all(|pair| pair[0].line < pair[1].line);
        if parties.is_empty() || !in_order {
            return Err(GovernmentError::PartiesNotCanonical);
        }
        let terms = Self {
            parties,
            opening_lines,
            qualifying_petition_signatures,
        };
        if !terms
            .opening_lines
            .iter()
            .all(|line| terms.party(*line).is_some())
        {
            return Err(GovernmentError::LineNotListed);
        }
        if qualifying_petition_signatures == 0 {
            return Err(GovernmentError::InvalidPetition);
        }
        Ok(terms)
    }

    /// The parties, in the list's order.
    #[must_use]
    pub fn parties(&self) -> &[Party] {
        &self.parties
    }

    /// The line of each seat as the game opens, by seat number from 1.
    #[must_use]
    pub fn opening_lines(&self) -> &[PartyLine] {
        &self.opening_lines
    }

    /// The signatures a qualifying petition needs.
    #[must_use]
    pub const fn qualifying_petition_signatures(&self) -> u64 {
        self.qualifying_petition_signatures
    }

    /// The party of `line`, if the game holds it.
    #[must_use]
    pub fn party(&self, line: PartyLine) -> Option<&Party> {
        self.parties.iter().find(|party| party.line == line)
    }

    /// Whether `line` nominates at the August primary: a party of the game that nominates there.
    #[must_use]
    pub fn holds_a_primary(&self, line: PartyLine) -> bool {
        self.party(line)
            .is_some_and(|party| party.nominates == Nomination::Primary)
    }
}

/// How a slate reaches the general election for a seat (design B.9.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Road {
    /// In the primary of a party's line: by the filing period, at the filing fee (MCL 46.411).
    Primary(PartyLine),
    /// Without party affiliation: by the qualifying period, with a qualifying petition and no fee
    /// (MCL 168.590, 168.590c). In a game without parties every slate stands so.
    WithoutAffiliation,
}

impl Road {
    /// The line the road runs on, if any.
    #[must_use]
    pub const fn line(self) -> Option<PartyLine> {
        match self {
            Self::Primary(line) => Some(line),
            Self::WithoutAffiliation => None,
        }
    }
}

/// How a slate came to stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Filing {
    /// The incumbents stand again for a seat they hold, without an act (design B.9.2). They stood
    /// before any filing.
    StandsAgain,
    /// The organization filed in this period.
    Filed {
        /// The period of the filing.
        period: u64,
    },
}

/// An organization's candidacy for one seat in one cycle: the road it takes and how it came to
/// stand. The organization names one of its members, whose name is a public record (design C.3);
/// the count reads the organization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Candidacy {
    /// The organization, by the actor identity the organizer uses.
    pub organization: u64,
    /// The seat's number.
    pub seat: u16,
    /// Its road to the general election.
    pub road: Road,
    /// How it came to stand.
    pub filing: Filing,
}
