//! The county's government as a reader shows it (ADR364; elections and government design F.3 steps
//! 6 and 14, G.3): the Commission seat by seat on its lines, the cycle's calendar, candidacies,
//! nominees and counts, the law over the county with each row's status, the motion, roll call and
//! lapses of the county's body, Michigan's election law, the roads that are closed, and the
//! county's ledger. Nothing here is stored, hashed or read by the tick.
//!
//! One page has two readings:
//!
//! - **Known only** ([`GovernmentReader::Organization`]): what the organization knows. Public
//!   records are whole: the seats and their holders, every filing, the nominees once news, a
//!   count's totals once news, the motion, the roll calls, the lapses and the law. A count's rows
//!   are its own only where it knows the position: a position it contacted, or one at a workplace
//!   it investigated or reached. Its own campaign book is its own. The county's ledger opens with a
//!   seat.
//! - **Full** ([`GovernmentReader::Full`]): god mode. Every count whole, before it is news, with
//!   every household row; the nominees before their news; the county's ledger.
//!
//! A value a reading does not hold is not left out silently and never shown as a zero (UI-07): it
//! is [`Known::NotHeld`], naming the value and why ([`NotHeld`]).
//!
//! The counts are those the county's state keeps: the primary from its count (47 in 2028) to its
//! news (48), and the general count from its count (51) to its seating (53), news at 52. The
//! counts as they stand in a period with no count are not here (F.3 step 9 measures them).

use std::fmt::{Display, Formatter, Result as FmtResult};

use babylon_material_circuit::MaterialCatalog;
use babylon_practice_contract::{
    Body, Candidacy, CountyCount, CountyDebtLedger, CountyGovernment, CountyGovernmentTerms,
    CountyLapsedMotion, CountyMotion, CountyPrimary, CountyReviewCrew, CountyRollCall, Elected,
    GovernmentError, LawJurisdiction, LawRow, LawRowId, LawStatus, LedgerLine, Lever, Nominee,
    OrganizerElectionBook, OrganizerStrikeTerms, PartyLine, PositionKey, RowCount, SeatCount,
    SlateVotes, MICHIGAN,
};
use babylon_tick::material_world::MaterialWorldRegister;
use serde::{Deserialize, Serialize};

use crate::organizer_runtime::decimal_i128;

/// Which reading a page is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GovernmentKnowledge {
    /// What the organization knows.
    KnownOnly,
    /// God mode: everything the county's state holds.
    Full,
}

/// A value a page names and does not hold, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotHeld {
    /// The county's ledger: a seat opens it.
    CountyLedger,
    /// A count's totals and its winner, before they are news.
    CountTotals {
        /// The period the count is news.
        news_period: u64,
    },
    /// A primary's nominees, before they are news.
    Nominees {
        /// The period they are news.
        news_period: u64,
    },
    /// The seats a general election gave without a count, before they are news.
    Unopposed {
        /// The period they are news.
        news_period: u64,
    },
    /// A row of a count at a position the organization has not contacted, nor reached or
    /// investigated at its workplace.
    RowFigures {
        /// The position.
        key: PositionKey,
    },
}

impl NotHeld {
    /// The value's name, as the page says it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::CountyLedger => "the county's ledger",
            Self::CountTotals { .. } => "the count's totals",
            Self::Nominees { .. } => "the primary's nominees",
            Self::Unopposed { .. } => "the seats taken without a count",
            Self::RowFigures { .. } => "a row of the count",
        }
    }
}

impl Display for NotHeld {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        write!(formatter, "{} is not held: ", self.name())?;
        match self {
            Self::CountyLedger => {
                formatter.write_str("the organization holds no seat; a seat opens it")
            }
            Self::CountTotals { news_period }
            | Self::Nominees { news_period }
            | Self::Unopposed { news_period } => write!(formatter, "news at period {news_period}"),
            Self::RowFigures { .. } => formatter.write_str(
                "the organization has not contacted this position, nor reached or investigated it \
                 at its workplace",
            ),
        }
    }
}

impl std::error::Error for NotHeld {}

/// A value a page holds, or names as not held.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Known<T> {
    /// The value.
    Held(T),
    /// The value is not held, by name.
    NotHeld(NotHeld),
}

impl<T> Known<T> {
    /// The value, or its refusal by name.
    ///
    /// # Errors
    ///
    /// The [`NotHeld`] that names it.
    pub const fn get(&self) -> Result<&T, NotHeld> {
        match self {
            Self::Held(value) => Ok(value),
            Self::NotHeld(refusal) => Err(*refusal),
        }
    }

    /// Whether the page holds the value.
    #[must_use]
    pub const fn is_held(&self) -> bool {
        matches!(self, Self::Held(_))
    }

    fn held_if(held: bool, value: T, refusal: NotHeld) -> Self {
        if held {
            Self::Held(value)
        } else {
            Self::NotHeld(refusal)
        }
    }
}

/// The election the period is in or that comes next, each legal date in the period that holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CyclePage {
    /// The year of the November election.
    pub election_year: u16,
    /// Filing in a party's primary closes.
    pub filing_closes: u64,
    /// A qualifying petition without party affiliation closes.
    pub qualifying_closes: u64,
    /// The August primary is counted.
    pub primary: u64,
    /// The primary's nominees are news.
    pub nominees_news: u64,
    /// The general election is counted.
    pub count: u64,
    /// The general count is news.
    pub count_news: u64,
    /// The members elected take their seats.
    pub seated: u64,
}

/// A contest's totals: each slate's votes, in the order a tie is decided, and its winner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContestTotals {
    /// Each slate's votes.
    pub slates: Vec<SlateVotes>,
    /// The organization that takes the seat, or the line's nomination.
    pub winner: u64,
}

/// One contest of a count: a party's primary for a seat, or a seat's general election.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContestPage {
    /// The seat's number.
    pub seat: u16,
    /// The line whose primary this is, or none for the general election.
    pub primary: Option<PartyLine>,
    /// The organization that held the seat at the count.
    pub holder: u64,
    /// The payroll's standing slate: the body's holder where it stands in this contest.
    pub standing: Option<u64>,
    /// The votes and the winner.
    pub totals: Known<ContestTotals>,
    /// One row for each position the district holds a household of, in the roster's order.
    pub rows: Vec<Known<RowCount>>,
}

/// The cycle's primary, counted and not yet news, or news in this period.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrimaryPage {
    /// The year of the November election.
    pub election_year: u16,
    /// The period it was counted in.
    pub counted_period: u64,
    /// The period its nominees are news.
    pub news_period: u64,
    /// Each contested primary, in order of seat and line.
    pub contests: Vec<ContestPage>,
    /// Each line's nominee for each seat, in order of seat and line.
    pub nominees: Known<Vec<Nominee>>,
}

/// The general election, counted and waiting to seat its winners.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GeneralPage {
    /// The year of the November election.
    pub election_year: u16,
    /// The period it was counted in.
    pub counted_period: u64,
    /// The period its count is news: the count's N+1.
    pub news_period: u64,
    /// The period its winners take their seats.
    pub seated_period: u64,
    /// Each seat counted, in order of seat.
    pub contests: Vec<ContestPage>,
    /// The seats taken without a count where that changes the seat's holder or its line.
    pub unopposed: Known<Vec<Elected>>,
}

/// One row of law over the county, with where it stands in the page's period.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LawLine {
    /// The row: its jurisdiction, lever, value, effective periods and enacting act (an Observed
    /// row's source, or the event of the county's vote).
    pub row: LawRow,
    /// The row's name.
    pub id: LawRowId,
    /// Its status: pending, in force, or preempted naming the row above that voids it. None for a
    /// row whose term has ended.
    pub status: Option<LawStatus>,
    /// Whether the game reads the row: the county's step applies a county pay floor and an order
    /// when short, and Michigan's preemption voids a private floor. The minimum wage rows, the
    /// public strike ban and a private floor are read by nothing yet (design D.2, UI-07).
    pub read_by_economy: bool,
}

/// One Observed rule of Michigan's election law: no body of the game can write it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ElectionLawLine {
    /// The government that owns the rule.
    pub jurisdiction: LawJurisdiction,
    /// The rule's name.
    pub rule: String,
    /// The act it is read from.
    pub source: String,
}

/// A road the organization cannot take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClosedRoadKind {
    /// The legislature of a jurisdiction above the county: its seats are held, and no count of
    /// the game reaches them.
    Legislature(LawJurisdiction),
    /// A new party of the organization's own.
    NewParty,
    /// A statewide ballot initiative, closed until the campaign counts the state's electorate.
    StatewideBallotInitiative,
}

/// A closed road and its reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClosedRoad {
    /// The road.
    pub road: ClosedRoadKind,
    /// Why it is closed.
    pub reason: String,
}

/// The county's ledger: its cash, its spending limit, its lines in pay order and its debt book.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountyLedgerPage {
    /// The county's cash.
    #[serde(with = "decimal_i128")]
    pub cash_micros: i128,
    /// Its spending limit.
    #[serde(with = "decimal_i128")]
    pub spending_limit_micros: i128,
    /// What this period actually paid. The opening has no closed period.
    pub spending: Option<CountySpending>,
    /// Standing amounts in pay order for the next opening.
    pub lines: Vec<LedgerLine>,
    /// Its debt: what it owes, its rate, its skips and which claim it protects (ADR362 R8).
    pub debt: Option<CountyDebtLedger>,
}

/// The requests made against this county at one committed close (ADR364 G.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountySpending {
    /// The period these payments settled.
    pub period: u64,
    /// One line per request, in receipt order. An empty list means no requests.
    pub rows: Vec<CountyPaymentLine>,
}

/// A recipient's request and the part the county could meet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountyPaymentLine {
    /// The workplace, office, agency purpose or household group.
    pub label: String,
    /// The request after any cap on a grant.
    #[serde(with = "decimal_i128")]
    pub asked_micros: i128,
    /// What reached the recipient.
    #[serde(with = "decimal_i128")]
    pub paid_micros: i128,
    /// The part of this request that went unfunded.
    #[serde(with = "decimal_i128")]
    pub cut_micros: i128,
}

/// The county's government page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountyGovernmentPage {
    /// Which reading this is.
    pub knowledge: GovernmentKnowledge,
    /// The organization whose reading this is; none in the full view.
    pub organization: Option<u64>,
    /// The period the page reads: the last that closed.
    pub period: u64,
    /// The county.
    pub county: [u8; 5],
    /// The Commission, seat by seat, each with its holder, its term and its line.
    pub body: Body,
    /// The organization that holds the body's majority, if one does.
    pub held_by: Option<u64>,
    /// The ayes that pass a bill.
    pub votes_to_pass: u16,
    /// The ayes that override the Executive's veto.
    pub votes_to_override: u16,
    /// The election the period is in or that comes next; none after the game's last.
    pub cycle: Option<CyclePage>,
    /// The cycle's filings: public records.
    pub candidacies: Vec<Candidacy>,
    /// Each line's nominee for each seat, once news.
    pub nominees: Vec<Nominee>,
    /// The primary, from its count to its news.
    pub primary: Option<PrimaryPage>,
    /// The general count, from its count to its seating.
    pub general: Option<GeneralPage>,
    /// The law over the county, from the nation down, then by lever and first period.
    pub law: Vec<LawLine>,
    /// The bill moved and waiting for its vote.
    pub motion: Option<CountyMotion>,
    /// The body's last roll call.
    pub roll_call: Option<CountyRollCall>,
    /// The motions that lapsed in the last period one did (design D.3).
    pub lapsed: Vec<CountyLapsedMotion>,
    /// Michigan's election law, Observed.
    pub election_law: Vec<ElectionLawLine>,
    /// The roads that are closed, each with its reason.
    pub closed_roads: Vec<ClosedRoad>,
    /// The organization's own election book: its campaign, its candidacies, its reach and its
    /// seats. None where the game has no organizer campaigning in the county.
    pub campaign: Option<OrganizerElectionBook>,
    /// The seat of the district the organization's neighbourhood votes in, where its doors land. None where the game
    /// has no organizer campaigning in the county.
    pub home_seat: Option<u16>,
    /// The county's ledger.
    pub ledger: Known<CountyLedgerPage>,
}

/// What the organization knows, for its reading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrganizationKnowledge {
    /// The organization, by the actor identity the organizer uses.
    pub organization: u64,
    /// The positions it contacted.
    pub contacted: Vec<PositionKey>,
    /// The workplaces it investigated or reached in its campaign.
    pub workplaces: Vec<OrganizerStrikeTerms>,
}

/// Who reads the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GovernmentReader {
    /// God mode.
    Full,
    /// The organization, from what it knows.
    Organization(OrganizationKnowledge),
}

/// What a page is read from.
#[derive(Debug, Clone)]
pub struct GovernmentSources<'a> {
    /// The terms the campaign captured.
    pub terms: &'a CountyGovernmentTerms,
    /// The government the county's state keeps; none until a candidacy is filed.
    pub government: Option<&'a CountyGovernment>,
    /// The county's crews, by index, so a row's workplace is known.
    pub crews: &'a [CountyReviewCrew],
    /// The period that closed.
    pub period: u64,
    /// The county's ledger as its account stands.
    pub ledger: CountyLedgerPage,
    /// The organizer's election book, where it campaigns in the county.
    pub book: Option<OrganizerElectionBook>,
    /// The seat of its home district, where it campaigns in the county.
    pub home_seat: Option<u16>,
}

/// Why a page cannot be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GovernmentPageError {
    /// The terms, the calendar or the body refused.
    Government(GovernmentError),
    /// The county's law does not form a register.
    Register,
    /// A period or a year left its range.
    Overflow,
    /// The county's ledger cannot be read from the register.
    Ledger,
}

impl Display for GovernmentPageError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        write!(formatter, "government page refused: {self:?}")
    }
}

impl std::error::Error for GovernmentPageError {}

impl From<GovernmentError> for GovernmentPageError {
    fn from(error: GovernmentError) -> Self {
        Self::Government(error)
    }
}

/// Why the legislatures above the county are closed roads (design D.4).
const LEGISLATURE_CLOSED: &str = "Its seats are held, and no electorate the game can count \
                                  reaches them: the game holds no roster outside Wayne.";

/// The county's government page for `reader`.
///
/// # Errors
///
/// `Government` for terms, a calendar or a body that refuse; `Register` for law that does not form
/// a register; `Overflow` for a period past the range.
pub fn county_government_page(
    sources: &GovernmentSources<'_>,
    reader: &GovernmentReader,
) -> Result<CountyGovernmentPage, GovernmentPageError> {
    let period = sources.period;
    let body = babylon_tick::material_world::county_body_as_it_stands(
        sources.terms,
        sources.government,
        period,
    )?;
    let (knowledge, organization, known) = match reader {
        GovernmentReader::Full => (GovernmentKnowledge::Full, None, None),
        GovernmentReader::Organization(known) => (
            GovernmentKnowledge::KnownOnly,
            Some(known.organization),
            Some(Knows {
                known,
                crews: sources.crews,
            }),
        ),
    };
    let seated = organization.is_some_and(|organization| body.seats_held_by(organization) > 0);
    let government = sources.government;
    let law = government.map(|government| &government.law);
    Ok(CountyGovernmentPage {
        knowledge,
        organization,
        period,
        county: sources.terms.county,
        held_by: body.held_by()?,
        votes_to_pass: body.terms.votes_to_pass()?,
        votes_to_override: body.terms.votes_to_override()?,
        body,
        cycle: cycle_page(sources.terms, period)?,
        candidacies: government.map_or_else(Vec::new, |government| government.candidacies.clone()),
        nominees: government.map_or_else(Vec::new, |government| government.nominees.clone()),
        primary: government
            .and_then(|government| government.primary.as_ref())
            .map(|primary| primary_page(primary, period, known.as_ref())),
        general: government
            .and_then(|government| government.waiting.as_ref())
            .map(|count| general_page(count, period, known.as_ref()))
            .transpose()?,
        law: law_lines(government, period)?,
        motion: law.and_then(|law| law.motion.clone()),
        roll_call: law.and_then(|law| law.roll_call.clone()),
        lapsed: law.map_or_else(Vec::new, |law| law.lapsed.clone()),
        election_law: babylon_practice_contract::michigan_election_law_rows()
            .into_iter()
            .map(|row| ElectionLawLine {
                jurisdiction: row.jurisdiction(),
                rule: row.rule().slug().to_owned(),
                source: row.source().to_owned(),
            })
            .collect(),
        closed_roads: closed_roads(),
        campaign: sources.book.clone(),
        home_seat: sources.home_seat,
        ledger: Known::held_if(
            known.is_none() || seated,
            sources.ledger.clone(),
            NotHeld::CountyLedger,
        ),
    })
}

/// The page of the county's government at `register`'s close for `reader`, under the captured
/// `terms`: none where the world has no county section.
///
/// # Errors
///
/// `Ledger` for a county account the register's books cannot give; the refusals of
/// [`county_government_page`].
pub(crate) fn read_page(
    catalog: &MaterialCatalog,
    register: &MaterialWorldRegister,
    terms: &CountyGovernmentTerms,
    reader: &GovernmentReader,
) -> Result<Option<CountyGovernmentPage>, GovernmentPageError> {
    let Some(county) = register.county_review() else {
        return Ok(None);
    };
    let input = crate::organizer_runtime::county_review::ledger_input(register, county)
        .map_err(|_| GovernmentPageError::Ledger)?;
    let named = babylon_practice_contract::project(county.config(), county.state(), &input, &[])
        .map_err(|_| GovernmentPageError::Ledger)?;
    let ledger = CountyLedgerPage {
        cash_micros: named.cash_micros,
        spending_limit_micros: named.spending_limit_micros,
        spending: None,
        lines: named.ledger,
        debt: crate::organizer_runtime::county_debt::ledger(catalog, register, county.config())
            .map_err(|_| GovernmentPageError::Ledger)?,
    };
    county_government_page(
        &GovernmentSources {
            terms,
            government: county.state().government.as_ref(),
            crews: &county.config().crews,
            period: register.completed_tick(),
            ledger,
            book: register
                .organizer_state()
                .and_then(|state| state.election.clone()),
            home_seat: register
                .organizer_config()
                .and_then(|config| config.election.as_ref())
                .map(|election| election.home_seat),
        },
        reader,
    )
    .map(Some)
}

/// What the organizer's organization knows at `register`'s close: the positions it contacted,
/// and the workplaces it investigated or its campaign reached. None without an organizer.
#[must_use]
pub(crate) fn organization_reader(register: &MaterialWorldRegister) -> Option<GovernmentReader> {
    let config = register.organizer_config()?;
    let state = register.organizer_state()?;
    let contacted = register
        .organizer_journal()
        .map_or_else(Vec::new, crate::organizer_runtime::county_review::contacted);
    let investigated = state
        .organization
        .iter()
        .flat_map(|book| &book.investigated_workplaces)
        .map(|row| row.workplace);
    let reached = state
        .election
        .iter()
        .filter_map(|book| book.campaign.as_ref())
        .flat_map(|campaign| &campaign.workplaces)
        .map(|row| row.workplace);
    let mut workplaces: Vec<OrganizerStrikeTerms> = investigated.chain(reached).collect();
    workplaces.sort_by_key(|workplace| (workplace.site_id, workplace.unit_id));
    workplaces.dedup();
    Some(GovernmentReader::Organization(OrganizationKnowledge {
        organization: config.controlled_actor_id,
        contacted,
        workplaces,
    }))
}

/// What the organization's reading knows of a count's rows.
struct Knows<'a> {
    known: &'a OrganizationKnowledge,
    crews: &'a [CountyReviewCrew],
}

impl Knows<'_> {
    /// Whether the organization knows the position: it contacted it, or it reached or
    /// investigated the workplace of its crew.
    fn position(&self, key: PositionKey) -> bool {
        if self.known.contacted.contains(&key) {
            return true;
        }
        let crew = key
            .crew
            .and_then(|crew| usize::try_from(crew).ok())
            .and_then(|crew| self.crews.get(crew));
        crew.is_some_and(|crew| {
            self.known.workplaces.iter().any(|workplace| {
                (workplace.site_id, workplace.unit_id) == (crew.site_id, crew.unit_id)
            })
        })
    }
}

fn cycle_page(
    terms: &CountyGovernmentTerms,
    period: u64,
) -> Result<Option<CyclePage>, GovernmentPageError> {
    let calendar = terms.calendar;
    let mut year = calendar.last_election_year();
    loop {
        let Some(next) = year.checked_add(calendar.term_years()) else {
            return Ok(None);
        };
        year = next;
        let cycle = calendar.cycle(year)?;
        if cycle.seated > period {
            return Ok(Some(CyclePage {
                election_year: cycle.election_year,
                filing_closes: cycle.filing_closes,
                qualifying_closes: cycle.qualifying_closes,
                primary: cycle.primary,
                nominees_news: cycle.nominees_news,
                count: cycle.count,
                count_news: cycle
                    .count
                    .checked_add(1)
                    .ok_or(GovernmentPageError::Overflow)?,
                seated: cycle.seated,
            }));
        }
    }
}

fn contest_page(
    contest: &SeatCount,
    public: bool,
    news_period: u64,
    known: Option<&Knows<'_>>,
) -> ContestPage {
    ContestPage {
        seat: contest.seat,
        primary: contest.primary,
        holder: contest.holder,
        standing: contest.standing,
        totals: Known::held_if(
            public,
            ContestTotals {
                slates: contest.slates.clone(),
                winner: contest.winner,
            },
            NotHeld::CountTotals { news_period },
        ),
        rows: contest
            .rows
            .iter()
            .map(|row| {
                Known::held_if(
                    known.is_none_or(|known| known.position(row.key)),
                    *row,
                    NotHeld::RowFigures { key: row.key },
                )
            })
            .collect(),
    }
}

fn primary_page(primary: &CountyPrimary, period: u64, known: Option<&Knows<'_>>) -> PrimaryPage {
    let news_period = primary.news_period;
    let public = known.is_none() || period >= news_period;
    PrimaryPage {
        election_year: primary.election_year,
        counted_period: primary.counted_period,
        news_period,
        contests: primary
            .count
            .count
            .seats
            .iter()
            .map(|contest| contest_page(contest, public, news_period, known))
            .collect(),
        nominees: Known::held_if(
            public,
            primary.count.nominees.clone(),
            NotHeld::Nominees { news_period },
        ),
    }
}

fn general_page(
    count: &CountyCount,
    period: u64,
    known: Option<&Knows<'_>>,
) -> Result<GeneralPage, GovernmentPageError> {
    let news_period = count
        .counted_period
        .checked_add(1)
        .ok_or(GovernmentPageError::Overflow)?;
    let public = known.is_none() || period >= news_period;
    Ok(GeneralPage {
        election_year: count.election_year,
        counted_period: count.counted_period,
        news_period,
        seated_period: count.seated_period,
        contests: count
            .count
            .seats
            .iter()
            .map(|contest| contest_page(contest, public, news_period, known))
            .collect(),
        unopposed: Known::held_if(
            public,
            count.unopposed.clone(),
            NotHeld::Unopposed { news_period },
        ),
    })
}

/// Whether the game reads a row of `lever` (design D.2).
const fn read_by_economy(lever: Lever) -> bool {
    match lever {
        Lever::CountyPayFloor
        | Lever::OrderWhenShort
        | Lever::LocalLabourPreemption
        | Lever::CountyRelief
        | Lever::StreetPolicing => true,
        Lever::PrivatePayFloor | Lever::MinimumWage | Lever::PublicStrikeBan => false,
    }
}

fn law_lines(
    government: Option<&CountyGovernment>,
    period: u64,
) -> Result<Vec<LawLine>, GovernmentPageError> {
    let register = babylon_tick::material_world::county_law_register(government)
        .map_err(|_| GovernmentPageError::Register)?;
    register
        .rows
        .iter()
        .map(|row| {
            Ok(LawLine {
                id: row.id()?,
                status: register.status_at(row, period)?,
                read_by_economy: read_by_economy(row.lever),
                row: row.clone(),
            })
        })
        .collect()
}

fn closed_roads() -> Vec<ClosedRoad> {
    let new_party = babylon_practice_contract::michigan_election_law_rows()
        .into_iter()
        .find(|row| row.rule() == babylon_practice_contract::new_party_road_closed_by())
        .map(|row| row.source().to_owned())
        .unwrap_or_default();
    vec![
        ClosedRoad {
            road: ClosedRoadKind::Legislature(LawJurisdiction::Nation),
            reason: LEGISLATURE_CLOSED.to_owned(),
        },
        ClosedRoad {
            road: ClosedRoadKind::Legislature(LawJurisdiction::State(MICHIGAN)),
            reason: LEGISLATURE_CLOSED.to_owned(),
        },
        ClosedRoad {
            road: ClosedRoadKind::NewParty,
            reason: new_party,
        },
        // The legislative route, ruling 4. Winning a county seat cannot open a statewide vote.
        ClosedRoad {
            road: ClosedRoadKind::StatewideBallotInitiative,
            reason: "The campaign counts votes only in Wayne County. An initiative needs a count across Michigan.".to_owned(),
        },
    ]
}

#[cfg(test)]
#[path = "government_tests.rs"]
mod tests;
