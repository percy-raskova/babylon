//! The county's government in the county's period (ADR364; elections and government design, F.3
//! step 4): the Commission's terms the campaign captured, the government the county's state keeps
//! between periods, and the events of a count and of a seating.
//!
//! The state keeps a government only once a count has been taken. Until then the Commission stands
//! as it opened, which its terms give, so a play in which nobody challenges a seat keeps every byte
//! of the county's state.

use babylon_kernel::content_digest;
use serde::{Deserialize, Serialize};

use super::law::CountyLaw;
use super::types::{CountyReviewConfig, CountyReviewError};
use crate::{
    Body, BodyCount, BodyTerms, CausalEvent, CountyElectionCalendar, ElectionCycle, EventActor,
    EventCause, EventCost, EventError, EventKind, GovernmentError, LawJurisdiction,
};

/// What the county's count writes.
pub const COUNTY_COUNT: &str = "county_count";
/// What the count of one seat writes.
pub const COUNTY_SEAT_COUNTED: &str = "county_seat_counted";
/// What the county's seating writes.
pub const COUNTY_SEATING: &str = "county_seating";
/// What the seating of one counted seat writes.
pub const COUNTY_SEAT_TAKEN: &str = "county_seat_taken";

/// The period the members elected before the game sit from: 1 January 2025, the first day of
/// period 1 (MCL 46.410(2): the term begins on 1 January after the election; design B.7).
const OPENING_SEATED_PERIOD: u64 = 1;

/// The county's legislature as the campaign captured it (`[county_government]`): the county, the
/// body's Observed terms, its calendar, and the organization that holds every seat as the game
/// opens. The campaign holds these beside the county's state, which never carries them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CountyGovernmentTerms {
    /// The county: the county review's, whose roster is counted.
    pub county: [u8; 5],
    /// The body's seats and the share that overrides the executive's veto.
    pub terms: BodyTerms,
    /// When the body is elected.
    pub calendar: CountyElectionCalendar,
    /// The organization that holds every seat as the game opens, "Wayne County incumbents" (design
    /// A.2), by its actor identity.
    pub incumbents: u64,
}

impl CountyGovernmentTerms {
    /// The body these terms govern: the county's legislature.
    #[must_use]
    pub const fn jurisdiction(&self) -> LawJurisdiction {
        LawJurisdiction::Place(self.county)
    }

    /// The Commission as the game opens: the incumbents hold every seat, seated on 1 January
    /// 2025, the first day of period 1, until the seating of the first election in the game.
    ///
    /// # Errors
    ///
    /// The refusals of the calendar and of [`Body::opening`].
    pub fn opening_body(&self) -> Result<Body, GovernmentError> {
        let first = self.first_cycle()?;
        Body::opening(
            self.jurisdiction(),
            self.terms,
            self.incumbents,
            OPENING_SEATED_PERIOD,
            first.seated,
        )
    }

    /// The election whose general count falls in `period`, if one does.
    ///
    /// # Errors
    ///
    /// The refusals of the calendar.
    pub fn counted_in(&self, period: u64) -> Result<Option<ElectionCycle>, GovernmentError> {
        Ok(self
            .calendar
            .cycles_through(period)?
            .into_iter()
            .find(|cycle| cycle.count == period))
    }

    /// The period a member seated by the election `cycle` sits until: the seating of the next
    /// election.
    ///
    /// # Errors
    ///
    /// The refusals of the calendar.
    pub fn term_after(&self, cycle: ElectionCycle) -> Result<u64, GovernmentError> {
        let next = cycle
            .election_year
            .checked_add(self.calendar.term_years())
            .ok_or(GovernmentError::InvalidDate)?;
        Ok(self.calendar.cycle(next)?.seated)
    }

    fn first_cycle(&self) -> Result<ElectionCycle, GovernmentError> {
        let first = self
            .calendar
            .last_election_year()
            .checked_add(self.calendar.term_years())
            .ok_or(GovernmentError::InvalidDate)?;
        self.calendar.cycle(first)
    }
}

/// A count taken and not yet seated: the election, the period it was taken in, the period its
/// winners sit from, and the count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountyCount {
    /// The year of the November election.
    pub election_year: u16,
    /// The period the count was taken in.
    pub counted_period: u64,
    /// The period its winners take their seats.
    pub seated_period: u64,
    /// The count of every seat a slate filed for.
    pub count: BodyCount,
}

impl CountyCount {
    /// The digest of the count as a decision (the electorate's): its JSON under its domain.
    #[must_use]
    pub fn digest(&self) -> [u8; 32] {
        digest_of(b"babylon.county-count.v1\0", self)
    }
}

fn digest_of<T: Serialize>(domain: &[u8], body: &T) -> [u8; 32] {
    let mut preimage = domain.to_vec();
    preimage.extend_from_slice(
        &serde_json::to_vec(body).expect("a county count has no map key and no fallible field"),
    );
    content_digest::sha256_of(&preimage)
}

/// What the county's state keeps of its government once a count has been taken: the Commission's
/// seats as they stand, and the count waiting to be seated, if one is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountyGovernment {
    /// The county's legislature, seat by seat.
    pub body: Body,
    /// A count taken and not yet seated.
    pub waiting: Option<CountyCount>,
    /// The bills the body moved, voted and enacted (design F.3 step 5): absent while none.
    #[serde(default, skip_serializing_if = "CountyLaw::is_empty")]
    pub law: CountyLaw,
}

/// Checks a government against the county's configuration: its body is the county's and valid,
/// and a count waiting is of the same body, of seats the body has, and seated after it was taken; its law is the county's.
///
/// # Errors
///
/// `GovernmentShape`.
pub(super) fn validate_government(
    config: &CountyReviewConfig,
    government: &CountyGovernment,
) -> Result<(), CountyReviewError> {
    let body = &government.body;
    let jurisdiction = LawJurisdiction::Place(config.county);
    if body.validate().is_err()
        || body.jurisdiction != jurisdiction
        || !government.law.is_of(jurisdiction)
    {
        return Err(CountyReviewError::GovernmentShape);
    }
    let Some(waiting) = &government.waiting else {
        return Ok(());
    };
    let seats_held = waiting.count.seats.iter().all(|seat| {
        body.seats.iter().any(|held| held.number == seat.seat)
            && seat
                .slates
                .iter()
                .any(|slate| slate.organization == seat.winner)
    });
    let in_order = waiting
        .count
        .seats
        .windows(2)
        .all(|pair| pair[0].seat < pair[1].seat);
    if waiting.count.body != jurisdiction
        || waiting.counted_period >= waiting.seated_period
        || !seats_held
        || !in_order
    {
        return Err(CountyReviewError::GovernmentShape);
    }
    Ok(())
}

fn county_act(
    actor: u64,
    period: u64,
    ordinal: u32,
    digest: [u8; 32],
    writes: String,
) -> CausalEvent {
    CausalEvent {
        kind: EventKind::Act,
        actor: Some(EventActor::StateApparatus(actor)),
        cell: None,
        practice: None,
        target: None,
        site: None,
        causes: vec![EventCause::Decision(digest)],
        draws: vec![],
        writes: vec![writes],
        cost: EventCost::default(),
        period,
        ordinal,
    }
}

/// An act's outcomes, one for each of `writes`, from the ordinal after the act's.
fn outcomes_of(
    act: CausalEvent,
    writes: impl Iterator<Item = String>,
) -> Result<Vec<CausalEvent>, EventError> {
    crate::event::validate_shape(&act)?;
    let cause = act.event_id();
    let (period, mut ordinal) = (act.period, act.ordinal);
    let mut events = vec![act];
    for write in writes {
        ordinal = ordinal.checked_add(1).ok_or(EventError::Arithmetic)?;
        let outcome = CausalEvent {
            kind: EventKind::Outcome,
            actor: None,
            cell: None,
            practice: None,
            target: None,
            site: None,
            causes: vec![EventCause::Event(cause)],
            draws: vec![],
            writes: vec![write],
            cost: EventCost::default(),
            period,
            ordinal,
        };
        crate::event::validate_shape(&outcome)?;
        events.push(outcome);
    }
    Ok(events)
}

/// The events of a count from `ordinal`, in the period it was taken: the county administration
/// `actor` takes the count, whose decision is the count itself, and each seat counted is an
/// outcome of it naming each slate on its ballot with its votes, in the order a tie is decided,
/// and the winner.
///
/// # Errors
///
/// The event schema's refusal; `Arithmetic` when the ordinals run out.
pub fn county_count_events(
    count: &CountyCount,
    actor: u64,
    ordinal: u32,
) -> Result<Vec<CausalEvent>, EventError> {
    let act = county_act(
        actor,
        count.counted_period,
        ordinal,
        count.digest(),
        format!("{COUNTY_COUNT}/{}", count.election_year),
    );
    outcomes_of(
        act,
        count.count.seats.iter().map(|seat| {
            let slates: Vec<String> = seat
                .slates
                .iter()
                .map(|slate| format!("slate/{}/{}", slate.organization, slate.votes))
                .collect();
            format!(
                "{COUNTY_SEAT_COUNTED}/{}/{}/winner/{}",
                seat.seat,
                slates.join("/"),
                seat.winner
            )
        }),
    )
}

/// The events of the seating of a count from `ordinal`, in the period its winners sit from: the
/// county administration `actor` seats them, citing the count as its decision, and each seat
/// counted is an outcome naming the organization that takes it.
///
/// # Errors
///
/// The event schema's refusal; `Arithmetic` when the ordinals run out.
pub fn county_seating_events(
    count: &CountyCount,
    actor: u64,
    ordinal: u32,
) -> Result<Vec<CausalEvent>, EventError> {
    let act = county_act(
        actor,
        count.seated_period,
        ordinal,
        count.digest(),
        format!("{COUNTY_SEATING}/{}", count.election_year),
    );
    outcomes_of(
        act,
        count
            .count
            .seats
            .iter()
            .map(|seat| format!("{COUNTY_SEAT_TAKEN}/{}/{}", seat.seat, seat.winner)),
    )
}
