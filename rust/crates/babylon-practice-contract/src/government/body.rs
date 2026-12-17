//! A body and its seats (ADR364 R1, R2; design A.2, A.3).
//!
//! A seat is a row held by an organization, never by a person. A body is held by the organization
//! that can pass a bill alone. What passes a bill and what overrides a veto are worked out from
//! the body's terms; neither count is stored.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::law;
use super::law::{GovernmentError, LawJurisdiction, LawRow, GOVERNMENT_SCHEMA_VERSION};
use super::party::{PartyLine, PartyTerms};
use crate::EventId;

const BODY_DOMAIN: &[u8] = b"babylon.government-body.v1";

/// Observed (Wayne County Charter 3.111): the County Commission has 15 seats.
pub const WAYNE_COUNTY_COMMISSION_SEATS: u16 = 15;
/// Observed (Wayne County Charter 3.115(5)): the Commission overrides the County Executive's veto
/// with two thirds of the commissioners serving.
pub const WAYNE_COUNTY_VETO_OVERRIDE_SHARE: VoteShare = VoteShare {
    numerator: 2,
    denominator: 3,
};

/// A share of a body's votes, as an exact fraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoteShare {
    /// The parts needed.
    pub numerator: u16,
    /// The parts of the whole.
    pub denominator: u16,
}

/// A body's own rules: its seats and what overrides its executive's veto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BodyTerms {
    /// The body's seats.
    pub seats: u16,
    /// The share of the members serving that overrides a veto.
    pub veto_override: VoteShare,
}

impl BodyTerms {
    /// Checks the terms: a body has a seat, and its override is a share of the body.
    ///
    /// # Errors
    ///
    /// `InvalidTerms`.
    pub const fn validate(self) -> Result<(), GovernmentError> {
        let share = self.veto_override;
        if self.seats == 0 || share.numerator == 0 || share.numerator > share.denominator {
            Err(GovernmentError::InvalidTerms)
        } else {
            Ok(())
        }
    }

    /// The votes that pass a bill. Derived: a majority of the seats. For the Commission's 15
    /// seats that is 8; the Charter's own vote rule was not read.
    ///
    /// # Errors
    ///
    /// `InvalidTerms`.
    pub const fn votes_to_pass(self) -> Result<u16, GovernmentError> {
        if let Err(error) = self.validate() {
            return Err(error);
        }
        Ok(self.seats / 2 + 1)
    }

    /// The votes that override a veto. Derived from the Observed share: that share of the members
    /// serving, where a part of a vote is a whole vote. Every seat of a body is held, since no
    /// rule vacates one, so the members serving are the seats. For the Commission that is 10.
    ///
    /// # Errors
    ///
    /// `InvalidTerms`.
    pub fn votes_to_override(self) -> Result<u16, GovernmentError> {
        self.validate()?;
        // The product of two 16-bit counts fits in 64 bits.
        let parts = u64::from(self.seats) * u64::from(self.veto_override.numerator);
        let votes = parts.div_ceil(u64::from(self.veto_override.denominator));
        u16::try_from(votes).map_err(|_| GovernmentError::InvalidTerms)
    }

    /// Whether `ayes` votes pass a bill.
    ///
    /// # Errors
    ///
    /// `InvalidTerms`, and `VotesExceedSeats` for more votes than seats.
    pub fn passes(self, ayes: usize) -> Result<bool, GovernmentError> {
        self.carries(ayes, self.votes_to_pass()?)
    }

    /// Whether `ayes` votes override a veto.
    ///
    /// # Errors
    ///
    /// `InvalidTerms`, and `VotesExceedSeats` for more votes than seats.
    pub fn overrides(self, ayes: usize) -> Result<bool, GovernmentError> {
        self.carries(ayes, self.votes_to_override()?)
    }

    fn carries(self, ayes: usize, needed: u16) -> Result<bool, GovernmentError> {
        if ayes > usize::from(self.seats) {
            return Err(GovernmentError::VotesExceedSeats);
        }
        Ok(ayes >= usize::from(needed))
    }
}

/// The terms of the Wayne County Commission: 15 seats (Observed, Charter 3.111) and an override
/// by two thirds of the commissioners serving (Observed, Charter 3.115(5)).
#[must_use]
pub fn wayne_county_commission_terms() -> BodyTerms {
    BodyTerms {
        seats: WAYNE_COUNTY_COMMISSION_SEATS,
        veto_override: WAYNE_COUNTY_VETO_OVERRIDE_SHARE,
    }
}

/// One seat of a body, and the organization that holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seat {
    /// The body: the legislature of this jurisdiction. Each jurisdiction has one.
    pub body: LawJurisdiction,
    /// The seat's number, from 1.
    pub number: u16,
    /// The organization that holds the seat, by the actor identity the organizer uses. Never a
    /// person.
    pub organization: u64,
    /// The period the holder was seated.
    pub seated_period: u64,
    /// The period the holder's term ends.
    pub term_ends_period: u64,
    /// The event that seated the holder, or none for a seat held as the game opens.
    pub seated_by: Option<EventId>,
    /// The party line the seat was won on, or none: won without party affiliation, or held in a
    /// game without parties (design B.9.1). Absent from the bytes when none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<PartyLine>,
}

/// A legislature: its rules and its seats, one row for each seat in order of number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Body {
    /// Wire schema.
    pub schema_version: u32,
    /// The jurisdiction whose legislature this is.
    pub jurisdiction: LawJurisdiction,
    /// The body's own rules.
    pub terms: BodyTerms,
    /// The seats, numbered from 1 in order.
    pub seats: Vec<Seat>,
}

impl Body {
    /// The body as the game opens: `organization` holds every seat, from `seated_period` to
    /// `term_ends_period`, and no event seated it.
    ///
    /// # Errors
    ///
    /// The refusals of [`Body::validate`].
    pub fn opening(
        jurisdiction: LawJurisdiction,
        terms: BodyTerms,
        organization: u64,
        seated_period: u64,
        term_ends_period: u64,
    ) -> Result<Self, GovernmentError> {
        let seats = (1..=terms.seats)
            .map(|number| Seat {
                body: jurisdiction,
                number,
                organization,
                seated_period,
                term_ends_period,
                seated_by: None,
                line: None,
            })
            .collect();
        let body = Self {
            schema_version: GOVERNMENT_SCHEMA_VERSION,
            jurisdiction,
            terms,
            seats,
        };
        body.validate()?;
        Ok(body)
    }

    /// The body as the game opens on its party lines: as [`Body::opening`], each seat on the line
    /// `parties` gives it (design B.9.1).
    ///
    /// # Errors
    ///
    /// `OpeningLinesShape` where `parties` does not give one line for each seat, and the refusals
    /// of [`Body::opening`].
    pub fn opening_on_lines(
        jurisdiction: LawJurisdiction,
        terms: BodyTerms,
        organization: u64,
        seated_period: u64,
        term_ends_period: u64,
        parties: &PartyTerms,
    ) -> Result<Self, GovernmentError> {
        let mut body = Self::opening(
            jurisdiction,
            terms,
            organization,
            seated_period,
            term_ends_period,
        )?;
        let lines = parties.opening_lines();
        if lines.len() != body.seats.len() {
            return Err(GovernmentError::OpeningLinesShape);
        }
        for (seat, line) in body.seats.iter_mut().zip(lines) {
            seat.line = Some(*line);
        }
        Ok(body)
    }

    /// Checks the schema, the jurisdiction, the terms and every seat.
    ///
    /// # Errors
    ///
    /// `UnsupportedSchema`, `InvalidJurisdiction`, `InvalidTerms`, `SeatsNotCanonical`,
    /// `SeatOutsideBody`, `SeatWithoutHolder` and `InvalidSeatTerm`.
    pub fn validate(&self) -> Result<(), GovernmentError> {
        if self.schema_version != GOVERNMENT_SCHEMA_VERSION {
            return Err(GovernmentError::UnsupportedSchema);
        }
        self.jurisdiction.validate()?;
        self.terms.validate()?;
        let numbered = self.seats.len() == usize::from(self.terms.seats)
            && self
                .seats
                .iter()
                .zip(1..=self.terms.seats)
                .all(|(seat, number)| seat.number == number);
        if !numbered {
            return Err(GovernmentError::SeatsNotCanonical);
        }
        for seat in &self.seats {
            if seat.body != self.jurisdiction {
                return Err(GovernmentError::SeatOutsideBody);
            }
            if seat.organization == 0 {
                return Err(GovernmentError::SeatWithoutHolder);
            }
            if seat.term_ends_period < seat.seated_period {
                return Err(GovernmentError::InvalidSeatTerm);
            }
        }
        Ok(())
    }

    /// The body with one seat changed: `seat` stands in place of the seat of its number, and every
    /// other seat stands as it was. This is how the winner of a count is seated.
    ///
    /// # Errors
    ///
    /// `NoSuchSeat` for a number the body does not have, and the refusals of [`Body::validate`].
    pub fn with_seat(mut self, seat: Seat) -> Result<Self, GovernmentError> {
        let held = self
            .seats
            .iter_mut()
            .find(|held| held.number == seat.number)
            .ok_or(GovernmentError::NoSuchSeat)?;
        *held = seat;
        self.validate()?;
        Ok(self)
    }

    /// The seats `organization` holds.
    #[must_use]
    pub fn seats_held_by(&self, organization: u64) -> usize {
        self.seats
            .iter()
            .filter(|seat| seat.organization == organization)
            .count()
    }

    /// The seats held on `line`: the seats a party's line carries (design B.9.1).
    #[must_use]
    pub fn seats_on_line(&self, line: PartyLine) -> usize {
        self.seats
            .iter()
            .filter(|seat| seat.line == Some(line))
            .count()
    }

    /// The organization that holds the body: the one whose own seats pass a bill (design A.3).
    /// None where no organization can pass a bill alone.
    ///
    /// # Errors
    ///
    /// The refusals of [`Body::validate`].
    pub fn held_by(&self) -> Result<Option<u64>, GovernmentError> {
        self.validate()?;
        let needed = usize::from(self.terms.votes_to_pass()?);
        let mut held: BTreeMap<u64, usize> = BTreeMap::new();
        for seat in &self.seats {
            *held.entry(seat.organization).or_default() += 1;
        }
        // A majority is more than half the seats, so at most one organization has one.
        Ok(held
            .into_iter()
            .find(|(_, seats)| *seats >= needed)
            .map(|(organization, _)| organization))
    }
}

/// How one seat voted on a bill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeatVote {
    /// For the bill.
    Aye,
    /// Against it.
    Nay,
}

/// One seat's vote: the seat, the organization that held it and how it voted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeatRollCall {
    /// The seat's number.
    pub seat: u16,
    /// Its holder, who decides its vote.
    pub organization: u64,
    /// The vote.
    pub vote: SeatVote,
}

/// A body's vote on a bill, seat by seat, and the Executive's veto (design A.3, D.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RollCall {
    /// The organization that moved the bill from its seat.
    pub mover: u64,
    /// The bill: the row the body enacts if it passes and survives the veto.
    pub bill: LawRow,
    /// Each seat's vote, in seat order.
    pub seats: Vec<SeatRollCall>,
    /// The votes for.
    pub ayes: u16,
    /// The votes against.
    pub nays: u16,
    /// Whether the ayes pass the bill.
    pub passed: bool,
    /// Whether the Executive vetoed the bill that passed.
    pub vetoed: bool,
    /// Whether the ayes override that veto.
    pub overridden: bool,
}

impl RollCall {
    /// Whether the bill is law: it passed, and the Executive did not veto it or the body overrode
    /// the veto.
    #[must_use]
    pub const fn enacted(&self) -> bool {
        self.passed && (!self.vetoed || self.overridden)
    }
}

impl Body {
    /// The roll call on `bill`, moved by `mover` from a seat of this body, where `owners` is the
    /// organization of the owners' class (design A.3). Each seat votes as its holder decides: the
    /// mover's seats for its own bill, the owners' seats for a bill whose row pays the households
    /// that receive ownership income, and every other seat against. No seat draws a die. The
    /// County Executive, held by the owners, vetoes a bill that passes and pays its class nothing
    /// (Charter 4.112(a)(7)); the body overrides it with the votes that override (Charter
    /// 3.115(5)).
    ///
    /// # Errors
    ///
    /// `BillOutsideBody` for a row of another jurisdiction, `MoverHoldsNoSeat`, the refusals of
    /// [`LawRow::validate`] and of [`Body::validate`].
    pub fn roll_call(
        &self,
        bill: &LawRow,
        mover: u64,
        owners: u64,
    ) -> Result<RollCall, GovernmentError> {
        self.validate()?;
        bill.validate()?;
        if bill.jurisdiction != self.jurisdiction {
            return Err(GovernmentError::BillOutsideBody);
        }
        if self.seats_held_by(mover) == 0 {
            return Err(GovernmentError::MoverHoldsNoSeat);
        }
        let pays_owners = bill.lever.pays_ownership_income();
        let seats: Vec<SeatRollCall> = self
            .seats
            .iter()
            .map(|seat| {
                let aye =
                    seat.organization == mover || (seat.organization == owners && pays_owners);
                SeatRollCall {
                    seat: seat.number,
                    organization: seat.organization,
                    vote: if aye { SeatVote::Aye } else { SeatVote::Nay },
                }
            })
            .collect();
        let ayes = seats
            .iter()
            .filter(|seat| seat.vote == SeatVote::Aye)
            .count();
        let passed = self.terms.passes(ayes)?;
        let vetoed = passed && !pays_owners;
        let overridden = vetoed && self.terms.overrides(ayes)?;
        let count = |votes: usize| u16::try_from(votes).map_err(|_| GovernmentError::Arithmetic);
        Ok(RollCall {
            mover,
            bill: bill.clone(),
            ayes: count(ayes)?,
            nays: count(seats.len() - ayes)?,
            seats,
            passed,
            vetoed,
            overridden,
        })
    }
}

/// The canonical bytes of a validated body.
///
/// # Errors
///
/// The refusals of [`Body::validate`], `Codec` and `SizeLimit`.
pub fn encode_body(body: &Body) -> Result<Vec<u8>, GovernmentError> {
    body.validate()?;
    law::canonical(BODY_DOMAIN, body)
}

/// Reads a body from its canonical bytes.
///
/// # Errors
///
/// `SizeLimit`, `Codec` for another domain or malformed JSON, `NonCanonical` for bytes that are
/// not the canonical form, and the refusals of [`Body::validate`].
pub fn decode_body(bytes: &[u8]) -> Result<Body, GovernmentError> {
    let body: Body = law::decode(BODY_DOMAIN, bytes)?;
    body.validate()?;
    Ok(body)
}
