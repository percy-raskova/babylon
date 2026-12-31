//! The county's period holds the government (ADR364; elections and government design, F.3 steps
//! 4 and 13): after the session the cycle's filings are kept, the incumbents file at the filing
//! period, the August primary is counted at its period and its nominees are news the period
//! after, the general count reads the ballot of nominees and slates without party affiliation, and
//! at the seating period the winners take their seats. Every count is household by household on
//! the roster as it stood. The roster is read, never written.
//!
//! The Commission's terms come from the campaign (`[county_government]`), which holds them beside
//! the county's state. The state keeps a government only once a candidacy is filed, so a play in
//! which nobody files keeps every byte of the county's frame: nothing is counted, the county's pay
//! is never read and no event is filed. The incumbents file only against a seat another
//! organization holds, so they keep that too.
//!
//! The organization's campaign (step 3) feeds the cycle through [`campaign_filings`] and
//! [`campaign_slates`]: each filing is kept in the period it resolves, and a campaign that filed
//! for a seat is a slate at the primary and the general count of its election. The seats the
//! organization holds after a seating are written into its election book ([`held_seats`]), so it
//! can move a bill from them.

use babylon_kernel::content_digest;
use babylon_material_circuit::{
    AccountId, CircuitAccounting, FinalDemandPrincipalId, HouseholdContributionUse,
    LaborCompensation, MaterialCircuitState, PublicAccountId,
};
use babylon_practice_contract::{
    Ballot, Body, Candidacy, CausalEvent, CountyCount, CountyCrewPay, CountyGovernment,
    CountyGovernmentTerms, CountyPeriodFacts, CountyPrimary, CountyReviewConfig, CountyReviewState,
    DecisionKind, Elected, ElectionCycle, Electorate, EventDecision, EventError, EventId, Filing,
    GovernmentError, HourCharge, IncumbentsFiling, LawRegister, OrganizationRoster,
    OrganizerCampaign, OrganizerConfig, OrganizerElectionTerms, OrganizerState, PayMode,
    PeriodEventsError, PositionKey, Reach, ReachRow, Roster, RosterRow, Seat, Slate,
};

use super::county_review::{CountyLaborFacts, CountyReviewRegisterError};
use super::MaterialWorldError;
use std::cmp::Ordering;
use std::collections::BTreeSet;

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

/// Periods from the seating to the period a pledge is in force: the seated body votes on the
/// programme in the period after its seating, and the rows it enacts take effect in the next.
const PLEDGE_AFTER_SEATING: u64 = 2;

/// What one organization's campaign reached, and who runs it.
pub(super) struct CampaignReach<'a> {
    /// The organization, by the actor identity the organizer uses.
    pub(super) organization: u64,
    /// The district of its neighbourhood, where its doors land.
    pub(super) home_seat: u16,
    pub(super) campaign: &'a OrganizerCampaign,
    /// Its member households, where it keeps a roster.
    pub(super) members: Option<&'a OrganizationRoster>,
}

/// The organizer's election terms and its state, where it campaigns for the county `government`
/// governs.
fn campaigning<'a>(
    government: &CountyGovernmentTerms,
    organizer: Option<(&'a OrganizerConfig, &'a OrganizerState)>,
) -> Option<(
    &'a OrganizerConfig,
    &'a OrganizerElectionTerms,
    &'a OrganizerState,
)> {
    let (organizer, state) = organizer?;
    let terms = organizer.election.as_ref()?;
    state.election.as_ref()?;
    (terms.county() == Some(government.county)).then_some((organizer, terms, state))
}

/// The candidacies the organizer's campaign filed in `period` (design B.9.2): each filing, on its
/// road, in the period it resolves. A game without the Commission's terms, an organizer or a
/// campaign in this county files nothing.
pub(super) fn campaign_filings(
    government: Option<&CountyGovernmentTerms>,
    organizer: Option<(&OrganizerConfig, &OrganizerState)>,
    period: u64,
) -> Vec<Candidacy> {
    let Some((organizer, _, state)) = government.and_then(|terms| campaigning(terms, organizer))
    else {
        return Vec::new();
    };
    state
        .election
        .as_ref()
        .and_then(|book| book.campaign.as_ref())
        .map(|campaign| {
            campaign
                .candidacies
                .iter()
                .filter(|row| row.filed_period == period)
                .map(|row| Candidacy {
                    organization: organizer.controlled_actor_id,
                    seat: row.seat,
                    road: row.road,
                    filing: Filing::Filed {
                        period: row.filed_period,
                    },
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The slates of the organizations that filed for a seat of the Commission, each with its
/// programme and its reach: the organizer's campaign, where it filed for a seat in the election
/// whose primary or general count falls in `period` (elections and government design B.2, F.3
/// steps 3 and 13). The county's roster `roster` is the one the count reads. A game without the
/// Commission's terms, an organizer or a campaign in this county files nothing.
///
/// # Errors
///
/// The refusals of [`campaign_slate`].
pub(super) fn campaign_slates(
    government: Option<&CountyGovernmentTerms>,
    config: &CountyReviewConfig,
    roster: &Roster,
    organizer: Option<(&OrganizerConfig, &OrganizerState)>,
    period: u64,
) -> Result<Vec<Slate>, MaterialWorldError> {
    let Some(government) = government else {
        return Ok(Vec::new());
    };
    let Some((organizer, terms, state)) = campaigning(government, organizer) else {
        return Ok(Vec::new());
    };
    let Some(campaign) = state
        .election
        .as_ref()
        .and_then(|book| book.campaign.as_ref())
    else {
        return Ok(Vec::new());
    };
    let reach = CampaignReach {
        organization: organizer.controlled_actor_id,
        home_seat: terms.home_seat,
        campaign,
        members: state.organization.as_ref().map(|book| &book.roster),
    };
    Ok(campaign_slate(government, config, roster, &reach, period)?
        .into_iter()
        .collect())
}

/// The campaign's slate at the primary or the general count of `period`, if it filed for a seat in
/// the election counted then: its programme in force two periods after the seating, enacted by its
/// declaration; the seats it filed for; and the households that know the programme (design B.2).
///
/// - Its doors land in its home district: they are spread over the positions there by cumulative
///   floors over each position's households in the district, up to every household of it.
/// - Its members' contacts at a workplace reached the households of the crews there; the people of
///   a workplace live anywhere in the county, so that reach falls in every district
///   ([`Reach::county_wide`]), spread over the crews' positions the same way.
/// - Its member households know the programme: a group that is a member whole, on every position
///   of the group; a slice, on the group's positions at the slice's workplace.
///
/// No position of a district is reached more than it holds.
///
/// # Errors
///
/// The refusals of the calendar, the programme, the reach and the slate.
pub(super) fn campaign_slate(
    government: &CountyGovernmentTerms,
    config: &CountyReviewConfig,
    roster: &Roster,
    reach: &CampaignReach<'_>,
    period: u64,
) -> Result<Option<Slate>, MaterialWorldError> {
    let campaign = reach.campaign;
    let Some(cycle) = counted_cycle(government, period)? else {
        return Ok(None);
    };
    if cycle.election_year != campaign.election_year || campaign.candidacies.is_empty() {
        return Ok(None);
    }
    let seats = government.terms.seats;
    let from = cycle
        .seated
        .checked_add(PLEDGE_AFTER_SEATING)
        .ok_or(GovernmentError::Arithmetic)?;
    let programme =
        campaign
            .programme
            .programme(government.county, from, EventId(campaign.declared_by))?;
    let in_district = |row: &RosterRow| district_share(row.households, seats, reach.home_seat);
    let mut rows: Vec<ReachRow> = spread(campaign.doors, &roster.rows, |_| true, in_district)?
        .into_iter()
        .map(|(key, households)| ReachRow {
            seat: reach.home_seat,
            key,
            households,
        })
        .collect();
    let mut wide = Vec::new();
    for workplace in &campaign.workplaces {
        let crews = crews_at(
            config,
            workplace.workplace.site_id,
            workplace.workplace.unit_id,
        );
        wide.extend(spread(
            workplace.households,
            &roster.rows,
            |row| row.key.crew.is_some_and(|crew| crews.contains(&crew)),
            |row| Ok(row.households),
        )?);
    }
    if let Some(members) = reach.members {
        wide.extend(member_reach(config, roster, members)?);
    }
    rows.extend(Reach::county_wide(seats, &wide)?.rows);
    let reach_rows = capped(Reach::new(rows)?, roster, seats)?;
    let seats_filed = campaign.candidacies.iter().map(|row| row.seat).collect();
    Ok(Some(Slate::new(
        reach.organization,
        programme,
        seats_filed,
        reach_rows,
    )?))
}

/// The households of the positions of `rows` that `holds`, as `households_of` counts them, given
/// `reached` households by cumulative floors over them, and never more than they hold.
fn spread(
    reached: u64,
    rows: &[RosterRow],
    holds: impl Fn(&RosterRow) -> bool,
    households_of: impl Fn(&RosterRow) -> Result<u64, GovernmentError>,
) -> Result<Vec<(PositionKey, u64)>, MaterialWorldError> {
    let mut keys = Vec::new();
    let mut parts = Vec::new();
    for row in rows.iter().filter(|row| holds(row)) {
        keys.push(row.key);
        parts.push(households_of(row)?);
    }
    let total = parts
        .iter()
        .try_fold(0_u64, |sum, part| sum.checked_add(*part));
    let total = total.ok_or(GovernmentError::Arithmetic)?;
    let split = babylon_kernel::shares::cumulative_floor_shares(
        u128::from(reached.min(total)),
        &parts,
        total,
    )
    .ok_or(GovernmentError::Arithmetic)?;
    keys.into_iter()
        .zip(split.parts)
        .map(|(key, households)| {
            u64::try_from(households)
                .map(|households| (key, households))
                .map_err(|_| GovernmentError::Arithmetic.into())
        })
        .collect()
}

/// The crews of the county at the workplace `(site_id, unit_id)`, by index.
fn crews_at(config: &CountyReviewConfig, site_id: [u8; 32], unit_id: [u8; 32]) -> Vec<u32> {
    config
        .crews
        .iter()
        .enumerate()
        .filter(|(_, crew)| crew.site_id == site_id && crew.unit_id == unit_id)
        .filter_map(|(index, _)| u32::try_from(index).ok())
        .collect()
}

/// The positions the organization's member households hold: every position of a group that is a
/// member whole, and a slice's households spread over its group's positions at its workplace. A
/// member whose household is no group of the county's review is not in the county.
fn member_reach(
    config: &CountyReviewConfig,
    roster: &Roster,
    members: &OrganizationRoster,
) -> Result<Vec<(PositionKey, u64)>, MaterialWorldError> {
    let mut reach = Vec::new();
    for member in members.members() {
        let Some(group) = config
            .groups
            .iter()
            .position(|group| group.group_id == member.household)
            .and_then(|index| u32::try_from(index).ok())
        else {
            continue;
        };
        let of_group = |row: &RosterRow| row.key.group == group;
        match member.slice {
            None => reach.extend(
                roster
                    .rows
                    .iter()
                    .filter(|row| of_group(row))
                    .map(|row| (row.key, row.households)),
            ),
            Some(slice) => {
                let crews = crews_at(config, slice.site_id, slice.unit_id);
                // Homes where nobody is paid are among the group's people with no crew (ADR190).
                let at_home = slice.is_at_home();
                reach.extend(spread(
                    slice.households,
                    &roster.rows,
                    |row| {
                        of_group(row) && row.key.crew.map_or(at_home, |crew| crews.contains(&crew))
                    },
                    |row| Ok(row.households),
                )?);
            }
        }
    }
    Ok(reach)
}

/// `reach` with no row reaching more households than its position holds in its district.
fn capped(reach: Reach, roster: &Roster, seats: u16) -> Result<Reach, MaterialWorldError> {
    let mut rows = Vec::with_capacity(reach.rows.len());
    for row in reach.rows {
        let holds = roster
            .rows
            .iter()
            .find(|position| position.key == row.key)
            .map_or(Ok(0), |position| {
                district_share(position.households, seats, row.seat)
            })?;
        rows.push(ReachRow {
            households: row.households.min(holds),
            ..row
        });
    }
    Ok(Reach::new(rows)?)
}

fn district_share(households: u64, seats: u16, seat: u16) -> Result<u64, GovernmentError> {
    babylon_practice_contract::district_share(households, seats, seat)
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

/// The Commission as it stands at `period`, as a reader shows it: the body the county's
/// `government` keeps, else the incumbents in every seat for the term of the last seating at or
/// before `period` (`standing_body`), as the county's step would open it.
///
/// # Errors
///
/// The refusals of the calendar and of the body.
pub fn county_body_as_it_stands(
    terms: &CountyGovernmentTerms,
    government: Option<&CountyGovernment>,
    period: u64,
) -> Result<Body, GovernmentError> {
    match government {
        Some(government) => Ok(government.body.clone()),
        None => standing_body(terms, period),
    }
}

/// The election whose primary or general count falls in `period`, if one does.
fn counted_cycle(
    terms: &CountyGovernmentTerms,
    period: u64,
) -> Result<Option<ElectionCycle>, GovernmentError> {
    Ok(terms.primary_in(period)?.or(terms.counted_in(period)?))
}

/// The Observed rows of law above the county that a pledge is weighed under: Michigan's minimum
/// wage, its local labour preemption and its public strike ban, and the federal minimum wage. The
/// rows the Commission enacts are weighed with them (`county_law::register_of`); none preempts a
/// pledge, so the count reads these alone.
pub(super) fn law_in_force() -> Result<LawRegister, GovernmentError> {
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
/// `period` goes to its winner on the line it won on, as does each seat whose ballot had one slate
/// (design B.9.4). A period that seats nobody leaves the government as it was. A seating changes
/// seats, not rows: the county's law stands through it, as do the cycle's filings.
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
        let elected = seated.and_then(|waiting| {
            waiting
                .unopposed
                .iter()
                .find(|elected| elected.seat == held.number)
        });
        // The event that seats a winner is filed after the period's tick, at an ordinal the
        // period's record gives, so the seat cannot name it: the seating's events cite the count
        // instead.
        let (organization, line, seated_by) = match (counted, elected) {
            (Some(counted), _) => (
                counted.winner,
                counted
                    .slates
                    .iter()
                    .find(|slate| slate.organization == counted.winner)
                    .and_then(|slate| slate.line),
                None,
            ),
            (None, Some(elected)) => (elected.organization, elected.line, None),
            (None, None) => (held.organization, held.line, held.seated_by),
        };
        body = body.with_seat(Seat {
            organization,
            seated_period: period,
            term_ends_period,
            seated_by,
            line,
            ..*held
        })?;
    }
    let waiting = match seated {
        Some(_) => None,
        None => government.waiting,
    };
    Ok(CountyGovernment {
        body,
        waiting,
        ..government
    })
}

/// The primary's nominees, where the primary waiting is news in `period`: from then they stand on
/// their lines (design B.9.3). The count itself stays through its news period, which reads it out (G.3), and goes with
/// the next.
fn nominees_news(government: &mut CountyGovernment, period: u64) -> Result<(), MaterialWorldError> {
    let Some(primary) = &government.primary else {
        return Ok(());
    };
    match period.cmp(&primary.news_period) {
        Ordering::Less => {}
        Ordering::Equal => government.nominees = primary.count.nominees.clone(),
        // The nominees stand from the news on, so none standing now is a primary that missed its period.
        Ordering::Greater if government.nominees.is_empty() => {
            return Err(CountyReviewRegisterError::Government.into());
        }
        Ordering::Greater => government.primary = None,
    }
    Ok(())
}

/// The cycle's filings kept, in the ballot's order, each organization once for a seat.
fn file_candidacies(
    government: &mut CountyGovernment,
    filed: impl IntoIterator<Item = Candidacy>,
) -> Result<(), MaterialWorldError> {
    government.candidacies.extend(filed);
    government.candidacies.sort_by_key(|candidacy| {
        (
            candidacy.seat,
            candidacy.road,
            candidacy.filing,
            candidacy.organization,
        )
    });
    let mut standing = BTreeSet::new();
    if government
        .candidacies
        .iter()
        .all(|candidacy| standing.insert((candidacy.organization, candidacy.seat)))
    {
        Ok(())
    } else {
        Err(CountyReviewRegisterError::Government.into())
    }
}

/// The seats whose general election had one slate and that change hands or lines by it: the
/// others stay with their holder, as a seat nobody challenged does.
fn changed(body: &Body, unopposed: Vec<Elected>) -> Vec<Elected> {
    unopposed
        .into_iter()
        .filter(|elected| {
            body.seats
                .iter()
                .find(|seat| seat.number == elected.seat)
                .is_none_or(|seat| {
                    seat.organization != elected.organization || seat.line != elected.line
                })
        })
        .collect()
}

/// The county's government in the period `facts` closed.
///
/// `opening` is the county's state as the period opened: its government and the roster as it
/// stood, which the counts read. `session` is what the period's session charged each group,
/// `filed` the candidacies the organizations filed in the period, `slates` the campaigns of those
/// that stand, and `read_pay` reads what the county paid its crews in the period; it is called only
/// when a count is taken.
///
/// In order: a count waiting for this period is seated; a primary waiting for this period is
/// news, and its nominees stand on their lines; the period's filings are kept, with the
/// incumbents' at the filing period, against every seat another organization holds (design
/// B.9.7); at the August primary the cycle's primaries are counted, and at the general count the
/// ballot of nominees and slates without party affiliation is counted and waits for its seating,
/// and the cycle's candidacies and nominees are cleared. A play in which nobody files keeps no
/// government.
///
/// # Errors
///
/// `Government` for a government in a game without the Commission's terms, a count or a primary
/// that missed its period, a count taken while another waits, an organization filed twice for a
/// seat, or a count the rules refuse; the refusals of `read_pay`.
#[allow(
    clippy::too_many_arguments,
    reason = "the county's period hands the government each of its readings once"
)]
pub(super) fn hold_government(
    terms: Option<&CountyGovernmentTerms>,
    config: &CountyReviewConfig,
    opening: &CountyReviewState,
    facts: &CountyPeriodFacts,
    session: &[HourCharge],
    filed: &[Candidacy],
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
    let government = file_period(terms, opening.government.clone(), filed, facts.period)?;
    match government {
        Some(government) if !government.candidacies.is_empty() => count_cycle(
            terms,
            government,
            &Counting {
                config,
                roster: &opening.roster,
                facts,
                session,
                slates,
            },
            read_pay,
        ),
        government => Ok(HeldGovernment {
            government,
            votes: Vec::new(),
        }),
    }
}

/// What a count of the period reads: the county's configuration, the roster as it stood, the
/// period's facts, what its session charged each group, and the campaigns of those that stand.
struct Counting<'a> {
    config: &'a CountyReviewConfig,
    roster: &'a Roster,
    facts: &'a CountyPeriodFacts,
    session: &'a [HourCharge],
    slates: &'a [Slate],
}

/// The government of `period` before any count: the count waiting for it seated, the primary
/// waiting for it news, and the period's filings kept, with the incumbents' at the filing period.
fn file_period(
    terms: &CountyGovernmentTerms,
    government: Option<CountyGovernment>,
    filed: &[Candidacy],
    period: u64,
) -> Result<Option<CountyGovernment>, MaterialWorldError> {
    let mut government = government
        .map(|government| seat(terms, government, period))
        .transpose()?;
    if let Some(government) = government.as_mut() {
        nominees_news(government, period)?;
    }
    let mut filings = filed.to_vec();
    if terms.filing_closes_in(period)?.is_some() {
        let body = match &government {
            Some(government) => government.body.clone(),
            None => standing_body(terms, period)?,
        };
        filings.extend(babylon_practice_contract::incumbents_filings(
            &body,
            terms.parties.as_ref(),
            terms.incumbents,
            period,
        )?);
    }
    if !filings.is_empty() {
        let government = match government.as_mut() {
            Some(government) => government,
            None => government.insert(CountyGovernment::standing(standing_body(terms, period)?)),
        };
        file_candidacies(government, filings)?;
    }
    Ok(government)
}

/// The cycle's count in the period `reading` closed, where one falls in it: the primary, which
/// waits for its news, or the general count, which waits for its seating and ends the cycle's
/// candidacies and nominees. A game without parties holds no primary.
fn count_cycle(
    terms: &CountyGovernmentTerms,
    mut government: CountyGovernment,
    reading: &Counting<'_>,
    read_pay: impl FnOnce() -> Result<Vec<CountyCrewPay>, MaterialWorldError>,
) -> Result<HeldGovernment, MaterialWorldError> {
    let period = reading.facts.period;
    let primary = terms.primary_in(period)?;
    let general = terms.counted_in(period)?;
    let held = |government| HeldGovernment {
        government: Some(government),
        votes: Vec::new(),
    };
    if primary.is_none() && general.is_none() {
        return Ok(held(government));
    }
    let ballot = Ballot::new(
        &government.body,
        terms.parties.as_ref(),
        terms.incumbents,
        government.candidacies.clone(),
    )?;
    if primary.is_some() && ballot.primaries().is_empty() {
        return Ok(held(government));
    }
    let pay = read_pay()?;
    let free_hours = free_after_session(reading.facts, reading.session)?;
    let electorate = Electorate {
        config: reading.config,
        roster: reading.roster,
        county_pay: &pay,
        free_hours: &free_hours,
    };
    let law = law_in_force()?;
    let body = government.body.clone();
    let votes = if let Some(cycle) = primary {
        if government.primary.is_some() || !government.nominees.is_empty() {
            return Err(CountyReviewRegisterError::Government.into());
        }
        let count = babylon_practice_contract::count_primaries(
            &electorate,
            &body,
            &law,
            &ballot,
            reading.slates,
        )?;
        let votes = count.count.hour_charges.clone();
        government.primary = Some(CountyPrimary {
            election_year: cycle.election_year,
            counted_period: period,
            news_period: cycle.nominees_news,
            count,
        });
        votes
    } else {
        let cycle = general.ok_or(CountyReviewRegisterError::Government)?;
        if government.waiting.is_some() || government.primary.is_some() {
            return Err(CountyReviewRegisterError::Government.into());
        }
        let counted = babylon_practice_contract::count_general(
            &electorate,
            &body,
            &law,
            &ballot,
            &government.nominees,
            reading.slates,
        )?;
        let votes = counted.count.hour_charges.clone();
        let unopposed = changed(&body, counted.unopposed);
        if !counted.count.seats.is_empty() || !unopposed.is_empty() {
            government.waiting = Some(CountyCount {
                election_year: cycle.election_year,
                counted_period: period,
                seated_period: cycle.seated,
                count: counted.count,
                unopposed,
            });
        }
        government.candidacies.clear();
        government.nominees.clear();
        votes
    };
    Ok(HeldGovernment {
        government: Some(government),
        votes,
    })
}

/// What the county paid each crew at a workplace its account funds, in the period `labor` closed:
/// one row for each wage crew it paid wages to, at the rate they accrued at, which its labor-use
/// receipt holds, and not the one the close set for the next period. The count shares a crew's
/// wages among its people (`babylon_practice_contract::county_pay_shares`).
///
/// # Errors
///
/// `CountyPay` where a funded crew is not paid a wage by the hour, so the count cannot read each
/// household's pay from the county.
pub(super) fn county_pay(
    config: &CountyReviewConfig,
    labor: &CountyLaborFacts,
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
        let crew_facts = labor.crews.get(crew).ok_or(E::Government)?;
        if configured.pay_mode != PayMode::Wage || !funded(configured.site_id) {
            continue;
        }
        // The rate its wages accrued at in the period: the close may set another for the next.
        let Some(paid) = labor.paid.get(crew).ok_or(E::Government)? else {
            continue;
        };
        let LaborCompensation::Wage(rate) = paid else {
            return Err(E::CountyPay.into());
        };
        let rate = rate.micro_units();
        if rate <= 0 {
            return Err(E::CountyPay.into());
        }
        if crew_facts.accrued_wages_micros > 0 {
            pay.push(CountyCrewPay {
                crew: index,
                hourly_micros: rate,
                wages_micros: crew_facts.accrued_wages_micros,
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
/// (`before`) and as it closed (`after`), under the Commission's `terms`: the seating where the
/// count waiting at the opening was seated; the nominees' news where the primary waiting at the
/// opening became news; the incumbents' filing acts, as an organization's (design B.9.7); the
/// primary where one was counted; and the general count where one was taken. The county
/// administration `actor` takes each count, names the nominees and seats the winners, each citing
/// the count as the electorate's decision. Nothing otherwise.
///
/// # Errors
///
/// The event schema's refusal.
pub(crate) fn government_events(
    before: Option<&CountyGovernment>,
    after: Option<&CountyGovernment>,
    terms: Option<&CountyGovernmentTerms>,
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
        file(
            &mut filed,
            EventDecision::from_body(count.digest(), DecisionKind::CountyElection, count)?,
            events,
        );
    }
    let news = before
        .and_then(|government| government.primary.as_ref())
        .filter(|primary| primary.news_period == period);
    if let Some(primary) = news {
        let events = babylon_practice_contract::county_nominee_events(
            primary,
            actor,
            next_ordinal(&filed, ordinal)?,
        )?;
        file(
            &mut filed,
            EventDecision::from_body(primary.digest(), DecisionKind::CountyElection, primary)?,
            events,
        );
    }
    if let (Some(terms), Some(after)) = (terms, after) {
        let candidacies: Vec<Candidacy> = after
            .candidacies
            .iter()
            .filter(|candidacy| {
                candidacy.organization == terms.incumbents
                    && candidacy.filing == Filing::Filed { period }
            })
            .copied()
            .collect();
        if !candidacies.is_empty() {
            let filing = IncumbentsFiling {
                period,
                candidacies,
            };
            filed
                .events
                .extend(babylon_practice_contract::incumbents_filing_events(
                    &filing,
                    terms.incumbents,
                    actor,
                    terms.filing_fee_micros,
                    next_ordinal(&filed, ordinal)?,
                )?);
            filed.decisions.push(filing.decision()?);
        }
    }
    let primary = after
        .and_then(|government| government.primary.as_ref())
        .filter(|primary| primary.counted_period == period);
    if let Some(primary) = primary {
        let events = babylon_practice_contract::county_primary_events(
            primary,
            actor,
            next_ordinal(&filed, ordinal)?,
        )?;
        file(
            &mut filed,
            EventDecision::from_body(primary.digest(), DecisionKind::CountyElection, primary)?,
            events,
        );
    }
    let counted = after
        .and_then(|government| government.waiting.as_ref())
        .filter(|waiting| waiting.counted_period == period);
    if let Some(count) = counted {
        let events = babylon_practice_contract::county_count_events(
            count,
            actor,
            next_ordinal(&filed, ordinal)?,
        )?;
        file(
            &mut filed,
            EventDecision::from_body(count.digest(), DecisionKind::CountyElection, count)?,
            events,
        );
    }
    Ok(filed)
}

fn file(filed: &mut GovernmentEvents, decision: EventDecision, events: Vec<CausalEvent>) {
    filed.events.extend(events);
    if !filed
        .decisions
        .iter()
        .any(|held| held.digest == decision.digest)
    {
        filed.decisions.push(decision);
    }
}

/// The ordinal after the events filed so far, from `ordinal`.
fn next_ordinal(filed: &GovernmentEvents, ordinal: u32) -> Result<u32, EventError> {
    u32::try_from(filed.events.len())
        .ok()
        .and_then(|filed| ordinal.checked_add(filed))
        .ok_or(EventError::Arithmetic)
}

/// The seats `organization` holds in the county's government as it stands, in order: none where
/// no government is kept, for the incumbents then hold every seat.
fn seats_of(government: Option<&CountyGovernment>, organization: u64) -> Vec<u16> {
    government.map_or_else(Vec::new, |government| {
        government
            .body
            .seats
            .iter()
            .filter(|seat| seat.organization == organization)
            .map(|seat| seat.number)
            .collect()
    })
}

/// The organizer's state with its election book holding the seats its organization holds in
/// `government`, where they differ from those it keeps (step 3's book, F.3 step 13): a seat won at
/// a seating is the organization's to move a bill from, and a seat lost is not. `None` where
/// nothing changes or the organizer campaigns for no election of this county.
pub(super) fn held_seats(
    terms: Option<&CountyGovernmentTerms>,
    government: Option<&CountyGovernment>,
    organizer: Option<(&OrganizerConfig, &OrganizerState)>,
) -> Option<OrganizerState> {
    let (config, _, state) = campaigning(terms?, organizer)?;
    let seats = seats_of(government, config.controlled_actor_id);
    let book = state.election.as_ref()?;
    if book.seats == seats {
        return None;
    }
    let mut next = state.clone();
    next.election.as_mut()?.seats = seats;
    Some(next)
}
