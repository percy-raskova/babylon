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
use babylon_kernel::clock::TICKS_PER_YEAR;

use crate::{
    Body, BodyCount, BodyTerms, Candidacy, CausalEvent, CountyElectionCalendar, DecisionKind,
    Elected, ElectionCycle, EventActor, EventCause, EventCost, EventDecision, EventError,
    EventKind, EventTarget, Filing, GovernmentError, GridCell, LawJurisdiction, Nominee,
    PartyTerms, PeriodEventsError, PrimaryCount, Road,
};
use std::collections::BTreeSet;

/// What the county's count writes.
pub const COUNTY_COUNT: &str = "county_count";
/// What the count of one seat writes.
pub const COUNTY_SEAT_COUNTED: &str = "county_seat_counted";
/// What the county's seating writes.
pub const COUNTY_SEATING: &str = "county_seating";
/// What the seating of one counted seat writes.
pub const COUNTY_SEAT_TAKEN: &str = "county_seat_taken";
/// What a filing of the incumbents writes.
pub const COUNTY_CANDIDACY_FILED: &str = "county_candidacy_filed";
/// What the general count writes of a seat whose ballot had one slate.
pub const COUNTY_SEAT_UNOPPOSED: &str = "county_seat_unopposed";
/// What the county's primary writes.
pub const COUNTY_PRIMARY: &str = "county_primary";
/// What the count of one party's primary for one seat writes.
pub const COUNTY_PRIMARY_COUNTED: &str = "county_primary_counted";
/// What the news of the primary's nominees writes.
pub const COUNTY_NOMINEES: &str = "county_nominees";
/// What the news of one nominee writes.
pub const COUNTY_NOMINEE: &str = "county_nominee";

/// The hours a filing takes, which the incumbents' filing names and does not spend (design B.9.7):
/// the hours the design's table gives a filing (C.1), as the national game's contact costs them.
/// The incumbents keep no books in the engine, so nothing is taken from anyone's time.
pub const INCUMBENTS_FILING_HOURS: u64 = 2;

/// The period the members elected before the game sit from: 1 January 2025, the first day of
/// period 1 (MCL 46.410(2): the term begins on 1 January after the election; design B.7).
const OPENING_SEATED_PERIOD: u64 = 1;

/// The county's legislature as the campaign captured it (`[county_government]`): the county, the
/// body's Observed terms, its calendar, its parties, and the organization that holds every seat as
/// the game opens. The campaign holds these beside the county's state, which never carries them.
#[derive(Debug, Clone, PartialEq, Eq)]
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
    /// Observed: the fee a candidate pays with the filing (MCL 46.411), in micros. The incumbents'
    /// filing names it and does not move it (design B.9.7).
    pub filing_fee_micros: i128,
    /// The body's parties, the line of each seat as the game opens and the signatures a qualifying
    /// petition needs (design B.9.1). `None` in a game without parties: then no seat has a line and
    /// no primary is held.
    pub parties: Option<PartyTerms>,
}

impl CountyGovernmentTerms {
    /// The body these terms govern: the county's legislature.
    #[must_use]
    pub const fn jurisdiction(&self) -> LawJurisdiction {
        LawJurisdiction::Place(self.county)
    }

    /// The Commission as the game opens: the incumbents hold every seat, seated on 1 January
    /// 2025, the first day of period 1, until the seating of the first election in the game, each
    /// seat on the line the parties give it where the game has parties.
    ///
    /// # Errors
    ///
    /// The refusals of the calendar, of [`Body::opening`] and of [`Body::opening_on_lines`].
    pub fn opening_body(&self) -> Result<Body, GovernmentError> {
        let first = self.first_cycle()?;
        match &self.parties {
            None => Body::opening(
                self.jurisdiction(),
                self.terms,
                self.incumbents,
                OPENING_SEATED_PERIOD,
                first.seated,
            ),
            Some(parties) => Body::opening_on_lines(
                self.jurisdiction(),
                self.terms,
                self.incumbents,
                OPENING_SEATED_PERIOD,
                first.seated,
                parties,
            ),
        }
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

    /// The election whose filing in a party's primary closes in `period`, if one does: when the
    /// incumbents file (design B.9.7).
    ///
    /// # Errors
    ///
    /// The refusals of the calendar.
    pub fn filing_closes_in(&self, period: u64) -> Result<Option<ElectionCycle>, GovernmentError> {
        self.cycle_where(period, |cycle| cycle.filing_closes == period)
    }

    /// The election whose August primary falls in `period`, if one does.
    ///
    /// # Errors
    ///
    /// The refusals of the calendar.
    pub fn primary_in(&self, period: u64) -> Result<Option<ElectionCycle>, GovernmentError> {
        self.cycle_where(period, |cycle| cycle.primary == period)
    }

    /// The election of the cycle that `is` picks among those whose general count falls within a
    /// year of `period`: every date of a cycle before its count falls in the same year.
    fn cycle_where(
        &self,
        period: u64,
        is: impl Fn(&ElectionCycle) -> bool,
    ) -> Result<Option<ElectionCycle>, GovernmentError> {
        let horizon = period
            .checked_add(TICKS_PER_YEAR)
            .ok_or(GovernmentError::Arithmetic)?;
        Ok(self
            .calendar
            .cycles_through(horizon)?
            .into_iter()
            .find(|cycle| is(cycle)))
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
    /// The count of every seat whose general election had two slates or more.
    pub count: BodyCount,
    /// The seats whose general election had one slate, which it takes without a count (design
    /// B.9.4), where that changes the seat's holder or its line: in order of seat, absent when
    /// none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unopposed: Vec<Elected>,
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

/// A cycle's primary counted and not yet news: the election, the period it was counted in, the
/// period its nominees are news, and the count with its nominees (design B.9.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountyPrimary {
    /// The year of the November election.
    pub election_year: u16,
    /// The period the primary was counted in.
    pub counted_period: u64,
    /// The period its nominees are news, and from which they stand on their lines: N+1.
    pub news_period: u64,
    /// The count of each contested primary and each line's nominee for each seat.
    pub count: PrimaryCount,
}

impl CountyPrimary {
    /// The digest of the primary as a decision (the electorate's): its JSON under its domain.
    #[must_use]
    pub fn digest(&self) -> [u8; 32] {
        digest_of(b"babylon.county-primary.v1\0", self)
    }
}

/// What the county's state keeps of its government once a candidacy is filed: the Commission's
/// seats as they stand, the cycle's candidacies, its primary waiting to be news, its nominees, the
/// general count waiting to be seated, and the county's law. Each of the cycle's fields and the law
/// are absent when empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountyGovernment {
    /// The county's legislature, seat by seat.
    pub body: Body,
    /// A count taken and not yet seated.
    pub waiting: Option<CountyCount>,
    /// The cycle's filings, the organizations' and the incumbents', in order of seat, road,
    /// filing and organization, each organization once for a seat. The incumbents standing again
    /// are not written: the body gives them. Cleared at the general count.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub candidacies: Vec<Candidacy>,
    /// The cycle's primary, counted and not yet news.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary: Option<CountyPrimary>,
    /// Each line's nominee for each seat, once the primary is news, in order of seat and line.
    /// Cleared at the general count.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nominees: Vec<Nominee>,
    /// The bills the body moved, voted and enacted (design F.3 step 5): absent while none. A
    /// filing, a count and a seating change seats, not rows: the law stands through each.
    #[serde(default, skip_serializing_if = "CountyLaw::is_empty")]
    pub law: CountyLaw,
}

impl CountyGovernment {
    /// The government of `body` with nothing of a cycle kept and no law.
    #[must_use]
    pub const fn standing(body: Body) -> Self {
        Self {
            body,
            waiting: None,
            candidacies: Vec::new(),
            primary: None,
            nominees: Vec::new(),
            law: CountyLaw {
                motion: None,
                roll_call: None,
                lapsed: Vec::new(),
                enacted: Vec::new(),
            },
        }
    }
}

/// Checks a government against the county's configuration: its body is the county's and valid,
/// its law is the county's, and a count waiting is of the same body, of seats the body has, and
/// seated after it was taken.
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
    let has_seat = |number: u16| body.seats.iter().any(|held| held.number == number);
    let candidacies = government.candidacies.iter().all(|candidacy| {
        candidacy.organization != 0
            && has_seat(candidacy.seat)
            && matches!(candidacy.filing, Filing::Filed { period } if period > 0)
    }) && government.candidacies.windows(2).all(|pair| {
        let key = |candidacy: &Candidacy| {
            (
                candidacy.seat,
                candidacy.road,
                candidacy.filing,
                candidacy.organization,
            )
        };
        key(&pair[0]) < key(&pair[1])
    });
    let mut standing = BTreeSet::new();
    let once = government
        .candidacies
        .iter()
        .all(|candidacy| standing.insert((candidacy.organization, candidacy.seat)));
    let nominees = nominees_of_body(&government.nominees, &has_seat);
    let primary = government.primary.as_ref().is_none_or(|primary| {
        primary.count.count.body == jurisdiction
            && primary.counted_period < primary.news_period
            && nominees_of_body(&primary.count.nominees, &has_seat)
            && primary.count.count.seats.iter().all(|seat| {
                has_seat(seat.seat)
                    && seat.primary.is_some()
                    && seat
                        .slates
                        .iter()
                        .any(|slate| slate.organization == seat.winner)
            })
    });
    if !candidacies || !once || !nominees || !primary {
        return Err(CountyReviewError::GovernmentShape);
    }
    let Some(waiting) = &government.waiting else {
        return Ok(());
    };
    let unopposed = waiting.unopposed.iter().all(|elected| {
        elected.organization != 0
            && has_seat(elected.seat)
            && !waiting
                .count
                .seats
                .iter()
                .any(|counted| counted.seat == elected.seat)
    }) && waiting
        .unopposed
        .windows(2)
        .all(|pair| pair[0].seat < pair[1].seat);
    let seats_held = unopposed
        && waiting.count.seats.iter().all(|seat| {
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

/// Whether `nominees` stand in order of seat and line, each once, for seats the body has.
fn nominees_of_body(nominees: &[Nominee], has_seat: &impl Fn(u16) -> bool) -> bool {
    nominees
        .iter()
        .all(|nominee| nominee.organization != 0 && has_seat(nominee.seat))
        && nominees
            .windows(2)
            .all(|pair| (pair[0].seat, pair[0].line) < (pair[1].seat, pair[1].line))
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
        target: Some(EventTarget::Actor(EventActor::StateApparatus(actor))),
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
        count
            .count
            .seats
            .iter()
            .map(|seat| {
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
            })
            .chain(count.unopposed.iter().map(|elected| {
                format!(
                    "{COUNTY_SEAT_UNOPPOSED}/{}/{}",
                    elected.seat, elected.organization
                )
            })),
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
            .map(|seat| (seat.seat, seat.winner))
            .chain(
                count
                    .unopposed
                    .iter()
                    .map(|elected| (elected.seat, elected.organization)),
            )
            .map(|(seat, winner)| format!("{COUNTY_SEAT_TAKEN}/{seat}/{winner}")),
    )
}

/// The events of a primary from `ordinal`, in the period it was counted: the county
/// administration `actor` counts it, whose decision is the primary itself, and each contested
/// primary of a seat is an outcome naming its line, each slate with its votes in the order a tie
/// is decided, and the nominee.
///
/// # Errors
///
/// The event schema's refusal; `Arithmetic` when the ordinals run out.
pub fn county_primary_events(
    primary: &CountyPrimary,
    actor: u64,
    ordinal: u32,
) -> Result<Vec<CausalEvent>, EventError> {
    let act = county_act(
        actor,
        primary.counted_period,
        ordinal,
        primary.digest(),
        format!("{COUNTY_PRIMARY}/{}", primary.election_year),
    );
    outcomes_of(
        act,
        primary.count.count.seats.iter().map(|seat| {
            let slates: Vec<String> = seat
                .slates
                .iter()
                .map(|slate| format!("slate/{}/{}", slate.organization, slate.votes))
                .collect();
            let line = seat.primary.map_or("", |line| line.slug());
            format!(
                "{COUNTY_PRIMARY_COUNTED}/{}/{line}/{}/winner/{}",
                seat.seat,
                slates.join("/"),
                seat.winner
            )
        }),
    )
}

/// The events of a primary's news from `ordinal`, in the period after it was counted: the county
/// administration `actor` names the nominees, citing the primary as its decision, and each
/// nominee is an outcome naming its seat, its line and its organization.
///
/// # Errors
///
/// The event schema's refusal; `Arithmetic` when the ordinals run out.
pub fn county_nominee_events(
    primary: &CountyPrimary,
    actor: u64,
    ordinal: u32,
) -> Result<Vec<CausalEvent>, EventError> {
    let act = county_act(
        actor,
        primary.news_period,
        ordinal,
        primary.digest(),
        format!("{COUNTY_NOMINEES}/{}", primary.election_year),
    );
    outcomes_of(
        act,
        primary.count.nominees.iter().map(|nominee| {
            format!(
                "{COUNTY_NOMINEE}/{}/{}/{}",
                nominee.seat,
                nominee.line.slug(),
                nominee.organization
            )
        }),
    )
}

/// The incumbents' filing of one period (design B.9.7): the candidacies they filed against the
/// seats another organization holds. It is the decision each of their filing acts cites.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IncumbentsFiling {
    /// The period of the filing: the filing period of a cycle.
    pub period: u64,
    /// The candidacies, in order of seat.
    pub candidacies: Vec<Candidacy>,
}

impl IncumbentsFiling {
    /// The digest of the filing as a decision: its JSON under its domain.
    #[must_use]
    pub fn digest(&self) -> [u8; 32] {
        digest_of(b"babylon.county-incumbents-filing.v1\0", self)
    }

    /// The filing as the decision its acts cite.
    ///
    /// # Errors
    ///
    /// The decision's refusal of its body.
    pub fn decision(&self) -> Result<EventDecision, PeriodEventsError> {
        EventDecision::from_body(self.digest(), DecisionKind::CountyFiling, self)
    }
}

/// The incumbents' filing acts from `ordinal` (design B.9.7, ADR364 R21): one act of
/// `EventActor::Organization(incumbents)` for each candidacy, in the one schema (ADR340), in the
/// cell of a filing (C.1), done to the county `administration` that takes it, citing the filing as its decision and writing the candidacy. Its cost
/// names the filing's hours and `fee_micros`; neither is moved, for the incumbents keep no books in
/// the engine, as ADR347 names the forces' payrolls.
///
/// # Errors
///
/// The event schema's refusal; `Arithmetic` when the ordinals run out.
pub fn incumbents_filing_events(
    filing: &IncumbentsFiling,
    incumbents: u64,
    administration: u64,
    fee_micros: i128,
    ordinal: u32,
) -> Result<Vec<CausalEvent>, EventError> {
    let digest = filing.digest();
    let mut events = Vec::with_capacity(filing.candidacies.len());
    let mut next = ordinal;
    for candidacy in &filing.candidacies {
        let road = match candidacy.road {
            Road::Primary(line) => line.slug(),
            Road::WithoutAffiliation => "without_affiliation",
        };
        let act = CausalEvent {
            kind: EventKind::Act,
            actor: Some(EventActor::Organization(incumbents)),
            cell: Some(GridCell {
                row: GridCell::ROW_BUILD_ORGANIZATION,
                column: GridCell::COLUMN_OTHER_ACTORS,
            }),
            practice: None,
            target: Some(EventTarget::Actor(EventActor::StateApparatus(
                administration,
            ))),
            site: None,
            causes: vec![EventCause::Decision(digest)],
            draws: vec![],
            writes: vec![format!(
                "{COUNTY_CANDIDACY_FILED}/{}/{road}",
                candidacy.seat
            )],
            cost: EventCost {
                hours: INCUMBENTS_FILING_HOURS,
                money_micros: fee_micros,
            },
            period: filing.period,
            ordinal: next,
        };
        crate::event::validate_shape(&act)?;
        events.push(act);
        next = next.checked_add(1).ok_or(EventError::Arithmetic)?;
    }
    Ok(events)
}
