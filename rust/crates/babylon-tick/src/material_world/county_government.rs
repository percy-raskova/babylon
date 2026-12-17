//! The county's period holds the government (ADR364; elections and government design, F.3 step
//! 4, G.2): after the session, at the period of the calendar's general count the Commission's
//! challenged seats are counted household by household on the roster as it stood, and at the
//! seating period the winners take their seats. The roster is read, never written.
//!
//! The Commission's terms come from the campaign (`[county_government]`), which holds them beside
//! the county's state. The state keeps a government only once a count is taken, so a play in which
//! nobody files keeps every byte of the county's frame: nothing is counted, the county's pay is
//! never read and no event is filed.
//!
//! Step 3 builds the organization's campaign acts. Until then no organization files for a seat:
//! [`campaign_slates`] is the seam where its campaign will feed the count.

use babylon_kernel::content_digest;
use babylon_material_circuit::{
    AccountId, CircuitAccounting, FinalDemandPrincipalId, HouseholdContributionUse,
    LaborCompensation, MaterialCircuitState, PublicAccountId, StaffingMemberId,
};
use babylon_practice_contract::{
    Body, CausalEvent, CountyCount, CountyCrewPay, CountyGovernment, CountyGovernmentTerms,
    CountyPeriodFacts, CountyReviewConfig, CountyReviewState, DecisionKind, Electorate,
    EventDecision, EventError, GovernmentError, HourCharge, LawRegister, PayMode,
    PeriodEventsError, Seat, Slate,
};

use super::county_review::CountyReviewRegisterError;
use super::MaterialWorldError;

/// What the government step leaves: the government to keep, and the hours the votes took from
/// each group, to be charged as a session's are.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct HeldGovernment {
    pub(super) government: Option<CountyGovernment>,
    pub(super) votes: Vec<HourCharge>,
}

impl From<GovernmentError> for MaterialWorldError {
    fn from(_: GovernmentError) -> Self {
        Self::CountyReview(CountyReviewRegisterError::Government)
    }
}

/// The slates of the organizations that filed for a seat of the Commission, each with its
/// programme and its reach.
///
/// No organization can file yet: the campaign acts are step 3 of the design, built after PR #1231
/// merges because City PD reads the campaign's public records. Step 3 replaces this with the
/// campaigns of the organizer's state (declared programme, seats filed for, members, contacts and
/// canvass reach since the declaration), read from the register the period closed in.
#[must_use]
pub(super) const fn campaign_slates() -> Vec<Slate> {
    Vec::new()
}

/// The Commission as it stands at `period` when no count has been taken: the incumbents hold every
/// seat, for the term of the last seating at or before `period`.
///
/// # Errors
///
/// The refusals of the calendar and of the body.
pub(super) fn standing_body(
    terms: &CountyGovernmentTerms,
    period: u64,
) -> Result<Body, GovernmentError> {
    let mut body = terms.opening_body()?;
    let seated = terms
        .calendar
        .cycles_through(period)?
        .into_iter()
        .rev()
        .find(|cycle| cycle.seated <= period);
    if let Some(cycle) = seated {
        let term_ends_period = terms.term_after(cycle)?;
        for seat in &mut body.seats {
            seat.seated_period = cycle.seated;
            seat.term_ends_period = term_ends_period;
        }
        body.validate()?;
    }
    Ok(body)
}

/// The Observed rows of law above the county that a pledge is weighed under: Michigan's minimum
/// wage, its local labour preemption and its public strike ban, and the federal minimum wage. A
/// row the Commission enacts joins them at step 5.
fn law_in_force() -> Result<LawRegister, GovernmentError> {
    LawRegister::new(vec![
        babylon_practice_contract::michigan_minimum_wage_row(),
        babylon_practice_contract::michigan_local_labour_preemption_row(),
        babylon_practice_contract::michigan_public_strike_ban_row(),
        babylon_practice_contract::federal_minimum_wage_row(),
    ])
}

/// The hours each group still has after the session: its free hours of the period, less what the
/// session charged it.
fn free_after_session(
    facts: &CountyPeriodFacts,
    session: &[HourCharge],
) -> Result<Vec<u64>, MaterialWorldError> {
    let mut free: Vec<u64> = facts.groups.iter().map(|group| group.free_hours).collect();
    for charge in session {
        let hours = usize::try_from(charge.group)
            .ok()
            .and_then(|group| free.get_mut(group))
            .ok_or(CountyReviewRegisterError::Government)?;
        *hours = hours
            .checked_sub(charge.hours)
            .ok_or(CountyReviewRegisterError::Arithmetic)?;
    }
    Ok(free)
}

/// The Commission at a seating `period`: every seat whose term ends then starts the next term,
/// its holder keeping a seat nobody challenged (design B.4), and each seat of the count waiting for
/// `period` goes to its winner. A period that seats nobody leaves the government as it was.
fn seat(
    terms: &CountyGovernmentTerms,
    government: CountyGovernment,
    period: u64,
) -> Result<CountyGovernment, MaterialWorldError> {
    if let Some(waiting) = &government.waiting {
        if waiting.seated_period < period {
            return Err(CountyReviewRegisterError::Government.into());
        }
    }
    let seating = terms
        .calendar
        .cycles_through(period)?
        .into_iter()
        .find(|cycle| cycle.seated == period);
    let Some(cycle) = seating else {
        return Ok(government);
    };
    let term_ends_period = terms.term_after(cycle)?;
    let seated = government
        .waiting
        .as_ref()
        .filter(|waiting| waiting.seated_period == period);
    let mut body = government.body.clone();
    for held in government
        .body
        .seats
        .iter()
        .filter(|held| held.term_ends_period <= period)
    {
        let counted = seated.and_then(|waiting| {
            waiting
                .count
                .seats
                .iter()
                .find(|counted| counted.seat == held.number)
        });
        let (organization, seated_by) = match counted {
            // The event that seats a winner is filed after the period's tick, at an ordinal the
            // period's record gives, so the seat cannot name it: the seating's events cite the
            // count instead.
            Some(counted) => (counted.winner, None),
            None => (held.organization, held.seated_by),
        };
        body = body.with_seat(Seat {
            organization,
            seated_period: period,
            term_ends_period,
            seated_by,
            ..*held
        })?;
    }
    let waiting = match seated {
        Some(_) => None,
        None => government.waiting,
    };
    Ok(CountyGovernment { body, waiting })
}

/// The county's government in the period `facts` closed.
///
/// `opening` is the county's state as the period opened: its government and the roster as it
/// stood, which the count reads. `session` is what the period's session charged each group,
/// `slates` the organizations that filed, and `read_pay` reads what the county paid its crews in
/// the period; it is called only when a count is taken.
///
/// A count waiting for this period is seated first. At the calendar's general count, where any
/// slate filed for a seat, the Commission as it stands is counted and the count waits for its
/// seating. A play with no slate keeps no government.
///
/// # Errors
///
/// `Government` for a government in a game without the Commission's terms, a count that missed its
/// seating, a count taken while another waits, or a count the rules refuse; the refusals of
/// `read_pay`.
pub(super) fn hold_government(
    terms: Option<&CountyGovernmentTerms>,
    config: &CountyReviewConfig,
    opening: &CountyReviewState,
    facts: &CountyPeriodFacts,
    session: &[HourCharge],
    slates: &[Slate],
    read_pay: impl FnOnce() -> Result<Vec<CountyCrewPay>, MaterialWorldError>,
) -> Result<HeldGovernment, MaterialWorldError> {
    let Some(terms) = terms else {
        return match opening.government {
            None => Ok(HeldGovernment {
                government: None,
                votes: Vec::new(),
            }),
            Some(_) => Err(CountyReviewRegisterError::Government.into()),
        };
    };
    if terms.county != config.county {
        return Err(CountyReviewRegisterError::Government.into());
    }
    let period = facts.period;
    let government = opening
        .government
        .clone()
        .map(|government| seat(terms, government, period))
        .transpose()?;
    let counted = match terms.counted_in(period)? {
        Some(cycle) if !slates.is_empty() => Some(cycle),
        _ => None,
    };
    let Some(cycle) = counted else {
        return Ok(HeldGovernment {
            government,
            votes: Vec::new(),
        });
    };
    if government
        .as_ref()
        .is_some_and(|government| government.waiting.is_some())
    {
        return Err(CountyReviewRegisterError::Government.into());
    }
    let body = match &government {
        Some(government) => government.body.clone(),
        None => standing_body(terms, period)?,
    };
    let pay = read_pay()?;
    let free_hours = free_after_session(facts, session)?;
    let electorate = Electorate {
        config,
        roster: &opening.roster,
        county_pay: &pay,
        free_hours: &free_hours,
    };
    let count =
        babylon_practice_contract::count_body(&electorate, &body, &law_in_force()?, slates)?;
    if count.seats.is_empty() {
        return Ok(HeldGovernment {
            government,
            votes: Vec::new(),
        });
    }
    let votes = count.hour_charges.clone();
    Ok(HeldGovernment {
        government: Some(CountyGovernment {
            body,
            waiting: Some(CountyCount {
                election_year: cycle.election_year,
                counted_period: period,
                seated_period: cycle.seated,
                count,
            }),
        }),
        votes,
    })
}

/// What the county paid each crew at a workplace its account funds, in the period `facts` closed:
/// one row for each wage crew with people at work, at its rate, for the hours one person was paid,
/// which are the crew's accrued wages at that rate shared among its people.
///
/// # Errors
///
/// `CountyPay` where a funded crew is not paid a wage by the hour, or its hours do not divide
/// among its people, so the roster cannot give each household its pay.
pub(super) fn county_pay(
    config: &CountyReviewConfig,
    facts: &CountyPeriodFacts,
    closed: &MaterialCircuitState,
) -> Result<Vec<CountyCrewPay>, MaterialWorldError> {
    use CountyReviewRegisterError as E;
    let CircuitAccounting::Monetary(economy) = &closed.accounting else {
        return Err(E::Economy.into());
    };
    let account = PublicAccountId::from_bytes(config.public_account_id);
    let funded = |site: [u8; 32]| {
        economy.financial.public_allocations.iter().any(|row| {
            row.public_account == account
                && matches!(row.recipient, AccountId::Site(paid) if paid.as_bytes() == site)
        })
    };
    let mut pay = Vec::new();
    for (crew, configured) in config.crews.iter().enumerate() {
        let index = u32::try_from(crew).map_err(|_| E::Arithmetic)?;
        let crew_facts = facts.crews.get(crew).ok_or(E::Government)?;
        let at_work = crew_facts.opening_at_work;
        if configured.pay_mode != PayMode::Wage || at_work == 0 || !funded(configured.site_id) {
            continue;
        }
        let terms = economy
            .employment
            .iter()
            .find(|terms| terms.member_id == StaffingMemberId::from_bytes(configured.crew_id))
            .ok_or(E::Employment)?;
        let LaborCompensation::Wage(rate) = terms.compensation else {
            return Err(E::CountyPay.into());
        };
        let rate = rate.micro_units();
        let per_person = i128::from(at_work).checked_mul(rate).ok_or(E::Arithmetic)?;
        if rate <= 0 || crew_facts.accrued_wages_micros % per_person != 0 {
            return Err(E::CountyPay.into());
        }
        let hours = u64::try_from(crew_facts.accrued_wages_micros / per_person)
            .map_err(|_| E::CountyPay)?;
        if hours > 0 {
            pay.push(CountyCrewPay {
                crew: index,
                hourly_micros: rate,
                hours_per_person: hours,
            });
        }
    }
    Ok(pay)
}

/// The use of one group's hours its votes take: the SHA-256 of the campaign, the period and the
/// group, under the votes' own domain, so it never meets the session's use of the same period.
pub(super) fn vote_hours_use_id(
    config: &CountyReviewConfig,
    period: u64,
    group_id: [u8; 32],
) -> [u8; 32] {
    let mut identity = b"babylon.county-vote-hours.v1\0".to_vec();
    identity.extend_from_slice(&config.campaign_id);
    identity.extend_from_slice(&period.to_be_bytes());
    identity.extend_from_slice(&group_id);
    content_digest::sha256_of(&identity)
}

/// The uses of household time the votes of `period` take: one for each group charged, under the
/// county's actor, as the session's hours are.
pub(super) fn vote_uses(
    config: &CountyReviewConfig,
    period: u64,
    votes: &[HourCharge],
) -> Result<Vec<HouseholdContributionUse>, MaterialWorldError> {
    votes
        .iter()
        .map(|charge| {
            let group = usize::try_from(charge.group)
                .ok()
                .and_then(|group| config.groups.get(group))
                .ok_or(CountyReviewRegisterError::Government)?;
            Ok(HouseholdContributionUse {
                use_id: vote_hours_use_id(config, period, group.group_id),
                principal_id: FinalDemandPrincipalId::from_bytes(group.group_id),
                actor_id: config.actor_id,
                contributor_id: u64::from(charge.group)
                    .checked_add(1)
                    .ok_or(CountyReviewRegisterError::Arithmetic)?,
                hours: charge.hours,
            })
        })
        .collect()
}

/// The county government's events of one period and the decision bodies they cite.
#[derive(Debug, Default)]
pub(crate) struct GovernmentEvents {
    pub(crate) events: Vec<CausalEvent>,
    pub(crate) decisions: Vec<EventDecision>,
}

/// The events of `period` from `ordinal`, read from the county's government as the period opened
/// (`before`) and as it closed (`after`): the count where one was taken in the period, the seating
/// where the count waiting at the opening was seated. The county administration `actor` takes the
/// count and seats it; both cite the count as the electorate's decision. Nothing otherwise.
///
/// # Errors
///
/// The event schema's refusal.
pub(crate) fn government_events(
    before: Option<&CountyGovernment>,
    after: Option<&CountyGovernment>,
    period: u64,
    actor: u64,
    ordinal: u32,
) -> Result<GovernmentEvents, PeriodEventsError> {
    let mut filed = GovernmentEvents::default();
    let seated = before
        .and_then(|government| government.waiting.as_ref())
        .filter(|waiting| waiting.seated_period == period);
    if let Some(count) = seated {
        let events = babylon_practice_contract::county_seating_events(count, actor, ordinal)?;
        file(&mut filed, count, events)?;
    }
    let counted = after
        .and_then(|government| government.waiting.as_ref())
        .filter(|waiting| waiting.counted_period == period);
    if let Some(count) = counted {
        let first = u32::try_from(filed.events.len())
            .ok()
            .and_then(|filed| ordinal.checked_add(filed))
            .ok_or(EventError::Arithmetic)?;
        let events = babylon_practice_contract::county_count_events(count, actor, first)?;
        file(&mut filed, count, events)?;
    }
    Ok(filed)
}

fn file(
    filed: &mut GovernmentEvents,
    count: &CountyCount,
    events: Vec<CausalEvent>,
) -> Result<(), PeriodEventsError> {
    filed.events.extend(events);
    filed.decisions.push(EventDecision::from_body(
        count.digest(),
        DecisionKind::CountyElection,
        count,
    )?);
    Ok(())
}
