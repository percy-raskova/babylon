//! The count (ADR364 R3 to R6; design B.1 to B.5).
//!
//! A seat is counted household by household. A household compares what its own books would hold
//! from the county over the next year under each slate it knows about, and it votes when the
//! difference is worth more than the hour a vote takes and its household group has the hour. The
//! count is a function of the roster, the reach tables, the programmes and the facts of the
//! period that closed. It has no dice, no fraction and no clock, and no rule reads the average
//! of a group.
//!
//! Where the design leaves a choice open, this module takes the narrowest reading:
//!
//! - **Who votes when offered nothing** (design Section H, question 1) is decided in
//!   `worth_of_an_unknown_slate` and nowhere else.
//! - **The shape of a district** (question 2) is decided in [`district_share`] and nowhere else.
//! - **Whose is the payroll's standing vote** (design Section H, question 5, ruled by the owner on
//!   17 December 2026) is decided in [`payroll_standing_vote`] and nowhere else: the organization
//!   that holds the body, wherever it stands on the household's ballot.
//! - **Slates a household knows.** Reach is a count of households for each slate, district and
//!   position. Two such counts cannot say which households know both programmes, so where two
//!   slates on the ballots of one seat have both reached one position in its district the count
//!   is refused. Any number of slates may stand for a seat otherwise.
//! - **What a slate is worth.** To a household that knows its programme, what the county paid
//!   changed by the programme; to any other household, what the county paid where the slate is the
//!   payroll's standing slate, and nothing otherwise.
//! - **A pledge is weighed as it would first stand.** A bill is weighed in its own first period:
//!   its status under the register there, and the rate of its floor there, for the whole year. A
//!   later step of a floor and the end of a row are not read.
//! - **Relief is the units a household holds**, at the unit price. Units the county left unpaid in
//!   the period that closed are not taken off, so a promise of relief wins votes once the county has
//!   stopped paying (the Director's ruling of 23 December 2026: "Yes, promises count"). A
//!   programme's county relief pays the same units at its own price where that is higher (the
//!   Director's ruling of 19 December 2026: a county race is winnable through county relief). A
//!   household that holds no unit gains nothing from it.
//! - **The order of the count** is the seats by number, and in a seat the roster's rows in their
//!   order. Where a group's hours run out inside one row of one district, the households nobody
//!   reached and the households reached are admitted in proportion, an exact tie going to those
//!   nobody reached, as the roster takes households from a row.
//! - **A household's county pay** is its people's shares of what the county paid their crew: the
//!   crew's whole hours shared among its people by exact division, the hours left over, and then
//!   the millionths of a dollar left over, going one each to its people in the roster's order
//!   (`pay_share`). A district's part of a row lists the households nobody reached first.
//! - **People working away.** The roster holds them by crew and not by household. Their county
//!   pay is placed with their home crew's rows, as the County Review's session places away wages:
//!   a crew's pay goes to its own people present and to each home crew's people away there, in
//!   proportion, by largest remainder. The crew's own part is shared among the people its rows hold
//!   at work, and each home crew's part among as many of its people as are away there, its first
//!   in the roster's order, host by host: a person away is one household's earner. A household
//!   paid from two crews is read once, with both.

use std::collections::{BTreeMap, BTreeSet};

use babylon_kernel::clock::TICKS_PER_YEAR;
use serde::{Deserialize, Serialize};

use super::ballot::{Ballot, Elected, Nominee};
use super::body::{Body, Seat};
use super::law;
use super::law::{GovernmentError, LawJurisdiction, LawRegister, LawRow, LawStatus, Lever};
use super::party::{Candidacy, Filing, PartyLine, Road};
use super::pay_share::{Paid, Shares};
use crate::county_review;
use crate::{CountyReviewConfig, HourCharge, PayMode, PositionKey, Roster, Ties};

/// The hours of its household group's free time that one vote takes.
///
/// Designed, under Amendment AO (design Section J): 1 hour of a household group's free hours for
/// each household that votes. Gameplay: a household with a small stake stays home, so a pledge
/// must be worth more than an hour to move anyone, and a programme's reach shows in the count.
/// Realism: a vote costs time and not money, and an hour is the smallest cost the time book
/// holds; no source for the time a vote takes was read, so this is the designer's claim. Effort:
/// a principled figure needs each household's distance to its polling place and its way of
/// voting, which the roster does not hold.
///
/// It is the cost of an act, which Amendment AM allows as a Designed quantity. It sets no point
/// where an answer turns: that point is each household's own stake against the going wage.
pub const VOTE_HOURS: u64 = 1;

/// The periods a household reckons ahead when it compares slates.
///
/// An existing number, not a new one: the Director's year of 13 four-week periods (ADR344 Q3),
/// as the pay fight's comparisons use it.
pub const COMPARISON_PERIODS: u64 = TICKS_PER_YEAR;

/// What one crew at a workplace the county's account funds was paid in the period that closed.
///
/// The County Review's configuration names a crew's workplace. It holds neither the crew's rate,
/// nor its wages, nor who funds the workplace. The engine holds all three, so the caller reads
/// them there: this crate cannot. The count shares the wages among the crew's people
/// ([`crate::county_pay_shares`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CountyCrewPay {
    /// Index of the crew in the configuration.
    pub crew: u32,
    /// The hourly rate the period paid the crew at, in millionths of a dollar.
    pub hourly_micros: i128,
    /// The wages the crew accrued in the period, in millionths of a dollar: its hours at the
    /// rate.
    pub wages_micros: i128,
}

/// The electorate of a county, and what a count reads of the period that closed (design B.1,
/// B.3).
#[derive(Debug, Clone, Copy)]
pub struct Electorate<'period> {
    /// The county's captured configuration: its groups, its crews, the unit price of relief and
    /// the going wage.
    pub config: &'period CountyReviewConfig,
    /// The households by position, as they stood in the period that closed.
    pub roster: &'period Roster,
    /// One row for each crew at a workplace the county's account funds, in order of crew. A crew
    /// with no row is paid nothing by the county.
    pub county_pay: &'period [CountyCrewPay],
    /// The hours each group's households still have free, one figure for each configured group
    /// in order.
    pub free_hours: &'period [u64],
}

/// A slate's programme: the bills it pledges, in the register's order, each once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Programme {
    /// The bills, each a row of law as it would be enacted.
    pub bills: Vec<LawRow>,
}

impl Programme {
    /// The programme of `bills`, put in the register's order.
    ///
    /// # Errors
    ///
    /// The refusals of [`LawRow::validate`], and `ProgrammeNotCanonical` for a bill given twice.
    pub fn new(bills: Vec<LawRow>) -> Result<Self, GovernmentError> {
        let bills = law::in_register_order(bills)?.ok_or(GovernmentError::ProgrammeNotCanonical)?;
        Ok(Self { bills })
    }

    /// Checks every bill, and the bills' order.
    ///
    /// # Errors
    ///
    /// The refusals of [`LawRow::validate`], and `ProgrammeNotCanonical` for bills out of order
    /// or a bill that stands twice.
    pub fn validate(&self) -> Result<(), GovernmentError> {
        if law::stand_in_register_order(&self.bills)? {
            Ok(())
        } else {
            Err(GovernmentError::ProgrammeNotCanonical)
        }
    }
}

/// Households of one position, in one district, that know a slate's programme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReachRow {
    /// The district: the number of its seat.
    pub seat: u16,
    /// The position.
    pub key: PositionKey,
    /// The households there that know the programme.
    pub households: u64,
}

/// What a slate's organization has reached since its campaign was declared (design B.2): rows in
/// order of district and position, each once, none empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reach {
    /// The rows.
    pub rows: Vec<ReachRow>,
}

impl Reach {
    /// The reach of `rows`, put in order. Rows of one district and position add up, and a row of
    /// no household is left out.
    ///
    /// # Errors
    ///
    /// `Arithmetic` for a sum that leaves its range.
    pub fn new(rows: Vec<ReachRow>) -> Result<Self, GovernmentError> {
        let mut known: BTreeMap<(u16, PositionKey), u64> = BTreeMap::new();
        for row in rows {
            let households = known.entry((row.seat, row.key)).or_default();
            *households = sum(*households, row.households)?;
        }
        Ok(Self {
            rows: known
                .into_iter()
                .filter(|(_, households)| *households > 0)
                .map(|((seat, key), households)| ReachRow {
                    seat,
                    key,
                    households,
                })
                .collect(),
        })
    }

    /// A reach that did not land at a door: member households, and contacts at a workplace. The
    /// people of a workplace live anywhere in the county, so each `(position, households)` falls
    /// in the body's districts as the position's own households do ([`district_share`]).
    ///
    /// # Errors
    ///
    /// `InvalidTerms` for a body with no seat, and `Arithmetic`.
    pub fn county_wide(seats: u16, rows: &[(PositionKey, u64)]) -> Result<Self, GovernmentError> {
        if seats == 0 {
            return Err(GovernmentError::InvalidTerms);
        }
        let mut split = Vec::new();
        for (key, households) in rows {
            for seat in 1..=seats {
                split.push(ReachRow {
                    seat,
                    key: *key,
                    households: district_share(*households, seats, seat)?,
                });
            }
        }
        Self::new(split)
    }

    /// Checks the rows' order, and that none is empty.
    ///
    /// # Errors
    ///
    /// `ReachNotCanonical`.
    pub fn validate(&self) -> Result<(), GovernmentError> {
        let in_order = self
            .rows
            .windows(2)
            .all(|pair| (pair[0].seat, pair[0].key) < (pair[1].seat, pair[1].key));
        if in_order && self.rows.iter().all(|row| row.households > 0) {
            Ok(())
        } else {
            Err(GovernmentError::ReachNotCanonical)
        }
    }
}

/// An organization's slate: its programme, the seats it filed for, and whom it has reached.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slate {
    /// The organization, by the actor identity the organizer uses.
    pub organization: u64,
    /// The bills it pledges.
    pub programme: Programme,
    /// The numbers of the seats it filed for, in order, each once. A campaign that has filed for
    /// none contests none.
    pub seats: Vec<u16>,
    /// The households that know its programme.
    pub reach: Reach,
}

impl Slate {
    /// The slate, with its seats put in order.
    ///
    /// # Errors
    ///
    /// The refusals of [`Slate::validate`].
    pub fn new(
        organization: u64,
        programme: Programme,
        mut seats: Vec<u16>,
        reach: Reach,
    ) -> Result<Self, GovernmentError> {
        seats.sort_unstable();
        let slate = Self {
            organization,
            programme,
            seats,
            reach,
        };
        slate.validate()?;
        Ok(slate)
    }

    /// Checks that the slate is an organization's, its seats' order, its programme and its reach.
    ///
    /// # Errors
    ///
    /// `SlateNotCanonical` for a slate of no organization or seats that are not in order and
    /// unique, and the refusals of [`Programme::validate`] and [`Reach::validate`].
    pub fn validate(&self) -> Result<(), GovernmentError> {
        let in_order = self.seats.windows(2).all(|pair| pair[0] < pair[1]);
        if self.organization == 0 || !in_order {
            return Err(GovernmentError::SlateNotCanonical);
        }
        self.programme.validate()?;
        self.reach.validate()
    }
}

/// The count of one position in one district, in one contest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RowCount {
    /// The position.
    pub key: PositionKey,
    /// The district's households there.
    pub households: u64,
    /// Of those, the households that know the programme of a slate in this contest.
    pub reached: u64,
    /// Households that voted for the payroll's standing slate.
    pub kept: u64,
    /// Households that voted for another slate: the one that reached them.
    pub switched: u64,
    /// Households that would have voted in this contest, and whose group had no hour left.
    pub without_hours: u64,
}

/// One slate's votes in a contest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlateVotes {
    /// The slate's organization.
    pub organization: u64,
    /// The line it stands on, or none.
    pub line: Option<PartyLine>,
    /// Its votes.
    pub votes: u64,
}

/// The count of one contest for a seat: a party's primary, or the general election.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeatCount {
    /// The seat's number.
    pub seat: u16,
    /// The line whose primary this is, or none for the general election.
    pub primary: Option<PartyLine>,
    /// The organization that held the seat at the count.
    pub holder: u64,
    /// The payroll's standing slate: the organization that holds the body, where it stands in
    /// this contest ([`payroll_standing_vote`]).
    pub standing: Option<u64>,
    /// Every slate of the contest, in the order a tie is decided: the seat's holder, then by
    /// filing, then by organization number.
    pub slates: Vec<SlateVotes>,
    /// One row for each position the district holds a household of, in the roster's order.
    pub rows: Vec<RowCount>,
    /// The organization that takes the seat, or the line's nomination: the slate with the most
    /// votes, and the first in the slates' order on a tie.
    pub winner: u64,
}

impl SeatCount {
    /// The votes for `organization`'s slate, nothing where it did not stand.
    #[must_use]
    pub fn votes_for(&self, organization: u64) -> u64 {
        self.slates
            .iter()
            .find(|slate| slate.organization == organization)
            .map_or(0, |slate| slate.votes)
    }
}

/// The count of a body: the contests that were counted, and the hours the votes cost.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BodyCount {
    /// The body: the legislature of this jurisdiction.
    pub body: LawJurisdiction,
    /// One count for each contest with two slates or more, in order of seat and of line. A seat
    /// nobody challenges is not counted, and its holder keeps it.
    pub seats: Vec<SeatCount>,
    /// The hours to charge each group for its households' votes, in group order, omitted when
    /// zero: charged to the group's time book as the hours of a session are.
    pub hour_charges: Vec<HourCharge>,
}

/// The general election of a body (design B.9.4): the seats counted, and the seats whose ballot
/// had one slate, which take them without a count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GeneralCount {
    /// The seats counted.
    pub count: BodyCount,
    /// The seats whose ballot had one slate, in order of seat.
    pub unopposed: Vec<Elected>,
}

fn sum(a: u64, b: u64) -> Result<u64, GovernmentError> {
    a.checked_add(b).ok_or(GovernmentError::Arithmetic)
}

fn difference(a: u64, b: u64) -> Result<u64, GovernmentError> {
    a.checked_sub(b).ok_or(GovernmentError::Arithmetic)
}

fn times_micros(a: i128, b: i128) -> Result<i128, GovernmentError> {
    a.checked_mul(b).ok_or(GovernmentError::Arithmetic)
}

/// The households of a row that live in the district of seat `seat`, of a body of `seats` seats
/// (design B.1).
///
/// Derived: the districts are equal in population (Charter 2.111), and the economy places no
/// household in a district. So a district holds one part in `seats` of each row, by exact
/// division, and the households left over go one each to the seats of the lowest numbers. This
/// function is the whole shape of a district: design Section H, question 2 is decided here and
/// nowhere else.
///
/// # Errors
///
/// `InvalidTerms` for a body with no seat, and `NoSuchSeat` for a number the body does not have.
pub fn district_share(households: u64, seats: u16, seat: u16) -> Result<u64, GovernmentError> {
    if seats == 0 {
        return Err(GovernmentError::InvalidTerms);
    }
    if seat == 0 || seat > seats {
        return Err(GovernmentError::NoSuchSeat);
    }
    let districts = u64::from(seats);
    let left_over = households % districts;
    sum(
        households / districts,
        u64::from(u64::from(seat) <= left_over),
    )
}

/// The slate with the largest worth and its lead over the next, by its place in `worths_micros`;
/// none with one slate or none.
fn leading(worths_micros: &[i128]) -> Result<Option<(usize, i128)>, GovernmentError> {
    let mut largest: Option<(usize, i128)> = None;
    let mut next: Option<i128> = None;
    for (slate, worth) in worths_micros.iter().copied().enumerate() {
        match largest {
            Some((_, held)) if worth <= held => {
                next = Some(next.map_or(worth, |next| next.max(worth)));
            }
            Some((_, held)) => {
                next = Some(held);
                largest = Some((slate, worth));
            }
            None => largest = Some((slate, worth)),
        }
    }
    let (Some((slate, largest)), Some(next)) = (largest, next) else {
        return Ok(None);
    };
    let lead = largest
        .checked_sub(next)
        .ok_or(GovernmentError::Arithmetic)?;
    Ok(Some((slate, lead)))
}

/// The one rule (design B.3): the slate a household votes for, by its place in `worths_micros`,
/// or none when it does not vote.
///
/// `worths_micros` holds, for each slate on the ballot for the household's seat, what the
/// household's own books would hold from the county over the next year under that slate, as far
/// as the household knows. It votes for the slate with the largest when the largest exceeds the
/// next by more than `vote_cost_micros`. With one slate, or none, there is no choice.
///
/// # Errors
///
/// `Arithmetic` for a difference that leaves its range.
pub fn household_vote(
    worths_micros: &[i128],
    vote_cost_micros: i128,
) -> Result<Option<usize>, GovernmentError> {
    Ok(
        leading(worths_micros)?
            .and_then(|(slate, lead)| (lead > vote_cost_micros).then_some(slate)),
    )
}

/// What a slate whose programme a household does not know is worth to it: nothing. It cannot
/// count on anything from it (design B.3).
///
/// This is why a household the county pays, and that no slate reached, votes for the payroll's
/// standing slate. Design Section H, question 1 is decided here and nowhere else. Under its first
/// alternative, where a household that was offered nothing does not vote, an unknown slate would
/// be worth what the standing slate's is, which is why that worth is passed.
fn worth_of_an_unknown_slate(_under_the_standing_slate_micros: i128) -> i128 {
    0
}

/// The payroll's standing vote: the slate that a household the county pays, and that no slate on
/// its ballot has reached, votes for (design B.3, B.9.5; ADR364 R19).
///
/// RULED by the owner on 17 December 2026 (design Section H, question 5): it is the organization
/// that holds the body, `body_holder`, wherever it stands on the household's ballot, because what
/// the household is paid is set by the appropriation the body's majority passes, not by its
/// district's seat. Where that organization is not among `on_the_ballot`, or no organization holds
/// the body, the standing vote goes to nobody: no slate on the ballot is one the household can
/// count on, and it does not vote. The standing vote never passes to a line.
#[must_use]
pub fn payroll_standing_vote(body_holder: Option<u64>, on_the_ballot: &[u64]) -> Option<u64> {
    body_holder.filter(|holder| on_the_ballot.contains(holder))
}

/// What every comparison of a count reads.
pub(super) struct Books {
    /// One unit of relief, in millionths of a dollar.
    unit_price_micros: i128,
    /// What a vote costs: its hours at the county's going wage.
    vote_cost_micros: i128,
    /// The pay of each crew the county's account funds, placed with its people's home crews and
    /// shared among their people.
    shares: Shares,
}

impl Books {
    /// Checks the electorate against the body, and reads it.
    fn read(electorate: &Electorate<'_>, body: &Body) -> Result<Self, GovernmentError> {
        let config = electorate.config;
        county_review::validate_county_review_config(config)
            .map_err(GovernmentError::Electorate)?;
        county_review::validate_roster(config, electorate.roster)
            .map_err(GovernmentError::Electorate)?;
        if body.jurisdiction != LawJurisdiction::Place(config.county) {
            return Err(GovernmentError::ElectorateOutsideBody);
        }
        if electorate.free_hours.len() != config.groups.len() {
            return Err(GovernmentError::FreeHoursShape);
        }
        let pay = county_pay(config, electorate.county_pay)?;
        Ok(Self {
            unit_price_micros: config.unit_price_micros,
            vote_cost_micros: times_micros(i128::from(VOTE_HOURS), config.going_wage_micros)?,
            shares: Shares::new(electorate.roster, &pay)?,
        })
    }

    /// What the books of one household at `key` would hold from the county over the next year:
    /// `paid`, its people's shares of the pay of each crew the county funds that pays them, at home
    /// or away, and its relief units at the unit price. With no pledge that is what the county's
    /// rows paid it in the period that closed, times the year. A floor lifts a rate under it, by a
    /// pay floor's own arithmetic, and county relief pays each unit at its price where that is
    /// above the unit price (design D.2).
    fn worth(
        &self,
        key: &PositionKey,
        paid: &Paid,
        pledge: Pledge,
    ) -> Result<i128, GovernmentError> {
        let pay = paid.at(pledge.floor)?;
        let unit = pledge
            .relief_unit
            .map_or(self.unit_price_micros, |pledged| {
                pledged.max(self.unit_price_micros)
            });
        let relief = times_micros(i128::from(key.units), unit)?;
        let a_period = pay.checked_add(relief).ok_or(GovernmentError::Arithmetic)?;
        times_micros(a_period, i128::from(COMPARISON_PERIODS))
    }
}

/// The county's pay rows by crew: in order of crew and unique, each of a configured crew that is
/// paid a wage, with a rate and wages.
fn county_pay(
    config: &CountyReviewConfig,
    rows: &[CountyCrewPay],
) -> Result<BTreeMap<u32, CountyCrewPay>, GovernmentError> {
    if !rows.windows(2).all(|pair| pair[0].crew < pair[1].crew) {
        return Err(GovernmentError::CountyPayNotCanonical);
    }
    let mut pay = BTreeMap::new();
    for row in rows {
        let waged = usize::try_from(row.crew)
            .ok()
            .and_then(|crew| config.crews.get(crew))
            .is_some_and(|crew| crew.pay_mode == PayMode::Wage);
        if !waged || row.wages_micros <= 0 {
            return Err(GovernmentError::CountyPayNotCanonical);
        }
        if row.hourly_micros <= 0 {
            return Err(GovernmentError::InvalidRate);
        }
        pay.insert(row.crew, *row);
    }
    Ok(pay)
}

/// What a programme would change in a household's books from the county: the floor under the pay
/// of the county's own workers, and what one unit of relief would pay a period.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Pledge {
    /// The highest of its county pay floors.
    floor: Option<i128>,
    /// The highest of its county relief prices.
    relief_unit: Option<i128>,
}

/// What a programme would change in the county's rows: the highest of its county pay floors and
/// of its county relief prices that would be in force, each weighed in its own first period. A
/// pledge that a row above forbids is void, and lifts nobody.
///
/// Of the levers on the list only these two change what the county pays a household (design
/// D.2): the order when short changes no household's row directly, and the others are not rows
/// of the county's own account.
fn pledged(programme: &Programme, register: &LawRegister) -> Result<Pledge, GovernmentError> {
    let mut pledge = Pledge::default();
    for bill in &programme.bills {
        let first = bill.effective.from;
        let in_force = || -> Result<bool, GovernmentError> {
            Ok(register.status_at(bill, first)? == Some(LawStatus::InForce))
        };
        match bill.lever {
            Lever::CountyPayFloor => {
                if in_force()? {
                    pledge.floor = pledge.floor.max(bill.floor_at(first));
                }
            }
            Lever::CountyRelief => {
                if in_force()? {
                    pledge.relief_unit = pledge.relief_unit.max(bill.relief_unit_at(first));
                }
            }
            Lever::OrderWhenShort
            | Lever::PrivatePayFloor
            | Lever::MinimumWage
            | Lever::LocalLabourPreemption
            | Lever::PublicStrikeBan
            | Lever::StreetPolicing => {}
        }
    }
    Ok(pledge)
}

/// One slate as the count reads it.
pub(super) struct Challenge<'ballot> {
    slate: &'ballot Slate,
    /// What its programme would change in the county's rows.
    pledge: Pledge,
    /// The households that know its programme, by district and position.
    known: BTreeMap<(u16, PositionKey), u64>,
}

impl<'ballot> Challenge<'ballot> {
    /// Checks a slate against the body and the roster, and reads it.
    fn read(
        slate: &'ballot Slate,
        body: &Body,
        register: &LawRegister,
        roster: &Roster,
    ) -> Result<Self, GovernmentError> {
        slate.validate()?;
        let of_the_body = |bill: &LawRow| bill.jurisdiction == body.jurisdiction;
        if !slate.programme.bills.iter().all(of_the_body) {
            return Err(GovernmentError::BillOutsideBody);
        }
        let mut known = BTreeMap::new();
        for row in &slate.reach.rows {
            let position = roster
                .rows
                .binary_search_by_key(&row.key, |held| held.key)
                .ok()
                .and_then(|index| roster.rows.get(index))
                .ok_or(GovernmentError::ReachOutsideRoster);
            let district = district_share(position?.households, body.terms.seats, row.seat)?;
            if row.households > district {
                return Err(GovernmentError::ReachExceedsHouseholds);
            }
            known.insert((row.seat, row.key), row.households);
        }
        Ok(Self {
            slate,
            pledge: pledged(&slate.programme, register)?,
            known,
        })
    }
}

/// Admits the votes of one position in one district while its group has hours. `wanted` is, for
/// each run of its households in order, those that would vote: the households nobody reached,
/// then the reached. Returns those admitted of each run, and takes their hours from `hours`.
/// Where the hours run out, the runs are admitted in proportion, an exact tie going to the
/// earlier run.
fn admit(wanted: &[u64], hours: &mut u64) -> Result<Vec<u64>, GovernmentError> {
    let all = wanted
        .iter()
        .try_fold(0_u64, |total, households| sum(total, *households))?;
    // Hours that cost nothing set no limit.
    let room = hours.checked_div(VOTE_HOURS).unwrap_or(u64::MAX);
    if all <= room {
        *hours = difference(*hours, times_hours(all)?)?;
        return Ok(wanted.to_vec());
    }
    let split = county_review::apportion(room, wanted, Ties::InOrder)
        .map_err(|_| GovernmentError::Arithmetic)?;
    *hours = difference(*hours, times_hours(room)?)?;
    Ok(split.shares)
}

fn times_hours(votes: u64) -> Result<u64, GovernmentError> {
    votes
        .checked_mul(VOTE_HOURS)
        .ok_or(GovernmentError::Arithmetic)
}

/// One slate in a contest: its candidacy, and its campaign where it gave one.
struct Entrant<'campaign> {
    candidacy: Candidacy,
    campaign: Option<&'campaign Challenge<'campaign>>,
}

/// One contest for a seat: a party's primary or the general election, its slates in the order a
/// tie is decided, and the payroll's standing slate where it stands in it.
pub(super) struct Contest<'campaign> {
    seat: &'campaign Seat,
    primary: Option<PartyLine>,
    entrants: Vec<Entrant<'campaign>>,
    standing: Option<u64>,
}

impl<'campaign> Contest<'campaign> {
    /// The contest of `candidacies` for `seat`, each slate with its organization's campaign if it
    /// gave one. The slates stand in the order a tie is decided: the seat's holder first (design
    /// B.4), then the slate that filed first, then the lower organization number (design B.9.3,
    /// a Designed rule).
    pub(super) fn new(
        seat: &'campaign Seat,
        primary: Option<PartyLine>,
        candidacies: &[Candidacy],
        body_holder: Option<u64>,
        campaigns: &'campaign [Challenge<'campaign>],
    ) -> Self {
        let mut entrants: Vec<Entrant<'campaign>> = candidacies
            .iter()
            .map(|candidacy| Entrant {
                candidacy: *candidacy,
                campaign: campaigns
                    .iter()
                    .find(|campaign| campaign.slate.organization == candidacy.organization),
            })
            .collect();
        entrants.sort_by_key(|entrant| {
            let candidacy = entrant.candidacy;
            (
                candidacy.organization != seat.organization,
                candidacy.filing,
                candidacy.organization,
            )
        });
        let on_the_ballot: Vec<u64> = entrants
            .iter()
            .map(|entrant| entrant.candidacy.organization)
            .collect();
        Self {
            seat,
            primary,
            standing: payroll_standing_vote(body_holder, &on_the_ballot),
            entrants,
        }
    }
}

/// What a count reads once it has checked its arguments: the electorate's books, and each slate's
/// campaign.
pub(super) struct Reading<'campaign> {
    pub(super) books: Books,
    pub(super) campaigns: Vec<Challenge<'campaign>>,
}

impl<'campaign> Reading<'campaign> {
    /// Checks the body, the register, the electorate and every slate, each organization once.
    pub(super) fn new(
        electorate: &Electorate<'_>,
        body: &Body,
        register: &LawRegister,
        slates: &'campaign [Slate],
    ) -> Result<Self, GovernmentError> {
        body.validate()?;
        register.validate()?;
        let books = Books::read(electorate, body)?;
        let mut organizations = BTreeSet::new();
        let mut campaigns = Vec::with_capacity(slates.len());
        for slate in slates {
            if !organizations.insert(slate.organization) {
                return Err(GovernmentError::SlateGivenTwice);
            }
            campaigns.push(Challenge::read(slate, body, register, electorate.roster)?);
        }
        Ok(Self { books, campaigns })
    }

    /// As [`Reading::new`], for a ballot of candidacies: each slate's seats are the seats its
    /// organization stands for on `ballot`, and stands for at least one.
    pub(super) fn of_ballot(
        electorate: &Electorate<'_>,
        body: &Body,
        register: &LawRegister,
        ballot: &Ballot,
        slates: &'campaign [Slate],
    ) -> Result<Self, GovernmentError> {
        let reading = Self::new(electorate, body, register, slates)?;
        for slate in slates {
            let seats = ballot.seats_of(slate.organization);
            if seats.is_empty() || seats != slate.seats {
                return Err(GovernmentError::SlateNotOnBallot);
            }
        }
        Ok(reading)
    }
}

/// The seat of `number`.
pub(super) fn seat_of(body: &Body, number: u16) -> Result<&Seat, GovernmentError> {
    body.seats
        .iter()
        .find(|seat| seat.number == number)
        .ok_or(GovernmentError::NoSuchSeat)
}

/// What the households of one position in one district know: the slate of the seat's contests
/// that reached them, by contest and place in it, and how many it reached.
type Reacher = (usize, usize, u64);

/// A slate of a seat's contests, by contest and place in it.
type Entry = (usize, usize);

/// The one slate of a seat's contests that reached households of `key` in the seat's district.
fn reacher(contests: &[Contest<'_>], key: PositionKey) -> Result<Option<Reacher>, GovernmentError> {
    let mut found = None;
    for (contest_index, contest) in contests.iter().enumerate() {
        for (entrant_index, entrant) in contest.entrants.iter().enumerate() {
            let reached = entrant
                .campaign
                .and_then(|campaign| campaign.known.get(&(contest.seat.number, key)))
                .copied()
                .unwrap_or(0);
            if reached == 0 {
                continue;
            }
            if found.is_some() {
                return Err(GovernmentError::ReachOfTwoSlates);
            }
            found = Some((contest_index, entrant_index, reached));
        }
    }
    Ok(found)
}

/// Where the households of one position vote, by the one rule: the contest and the slate in it,
/// or none. `reached_by` is the slate that reached them, if one did.
///
/// A household votes in one contest at most (MCL 168.576: one party's ticket in a primary): the
/// one whose lead, the largest worth less the next, is largest, where that lead is worth more than
/// the vote. Of two contests that move it alike, it takes the first: the larger party's ballot
/// before the smaller's. The general election is one contest.
fn choose(
    books: &Books,
    contests: &[Contest<'_>],
    (key, county): (&PositionKey, &Paid),
    reached_by: Option<(usize, usize)>,
) -> Result<Option<(usize, usize)>, GovernmentError> {
    let paid = books.worth(key, county, Pledge::default())?;
    let mut chosen: Option<(usize, usize, i128)> = None;
    for (contest_index, contest) in contests.iter().enumerate() {
        let mut worths = Vec::with_capacity(contest.entrants.len());
        for (entrant_index, entrant) in contest.entrants.iter().enumerate() {
            let organization = entrant.candidacy.organization;
            worths.push(if reached_by == Some((contest_index, entrant_index)) {
                books.worth(
                    key,
                    county,
                    entrant
                        .campaign
                        .map_or_else(Pledge::default, |campaign| campaign.pledge),
                )?
            } else if contest.standing == Some(organization) {
                paid
            } else {
                worth_of_an_unknown_slate(paid)
            });
        }
        let Some((entrant_index, lead)) = leading(&worths)? else {
            continue;
        };
        let moves = lead > books.vote_cost_micros;
        if moves && chosen.is_none_or(|(_, _, held)| lead > held) {
            chosen = Some((contest_index, entrant_index, lead));
        }
    }
    Ok(chosen.map(|(contest_index, entrant_index, _)| (contest_index, entrant_index)))
}

/// Counts every contest of one seat: its district's part of each row of the roster, in the
/// roster's order. `contests` are the seat's, in order of line.
fn count_seat(
    electorate: &Electorate<'_>,
    books: &Books,
    seats: u16,
    contests: &[Contest<'_>],
    hours: &mut [u64],
) -> Result<Vec<SeatCount>, GovernmentError> {
    let Some(number) = contests.first().map(|contest| contest.seat.number) else {
        return Ok(Vec::new());
    };
    let mut rows: Vec<Vec<RowCount>> = vec![Vec::new(); contests.len()];
    let mut votes: Vec<Vec<u64>> = contests
        .iter()
        .map(|contest| vec![0; contest.entrants.len()])
        .collect();
    for (index, row) in electorate.roster.rows.iter().enumerate() {
        let households = district_share(row.households, seats, number)?;
        if households == 0 {
            continue;
        }
        let known_by = reacher(contests, row.key)?;
        let known = known_by.map_or(0, |(_, _, households)| households);
        let unreached = difference(households, known)?;
        // The district's households in the roster's order, nobody reached first, in runs paid
        // alike: each run with the slate that reached it, if one did.
        let mut runs: Vec<(u64, Paid, Option<Entry>)> = Vec::new();
        for (from, count, reached_by) in [
            (0, unreached, None),
            (
                unreached,
                known,
                known_by.map(|(contest, entrant, _)| (contest, entrant)),
            ),
        ] {
            for (run, paid) in books.shares.district_runs(
                index,
                &row.key,
                row.households,
                (seats, number),
                (from, count),
            )? {
                runs.push((run, paid, reached_by));
            }
        }
        let mut choices = Vec::with_capacity(runs.len());
        let mut wanted = Vec::with_capacity(runs.len());
        for (run, paid, reached_by) in &runs {
            let choice = choose(books, contests, (&row.key, paid), *reached_by)?;
            wanted.push(if choice.is_some() { *run } else { 0 });
            choices.push(choice);
        }
        let group_hours = usize::try_from(row.key.group)
            .ok()
            .and_then(|group| hours.get_mut(group))
            .ok_or(GovernmentError::FreeHoursShape)?;
        let admitted = admit(&wanted, group_hours)?;
        for (contest_index, rows) in rows.iter_mut().enumerate() {
            let reached = match known_by {
                Some((known_in, _, households)) if known_in == contest_index => households,
                _ => 0,
            };
            rows.push(RowCount {
                key: row.key,
                households,
                reached,
                kept: 0,
                switched: 0,
                without_hours: 0,
            });
        }
        for ((choice, wanted), admitted) in choices.into_iter().zip(wanted).zip(admitted) {
            let Some((contest_index, entrant_index)) = choice else {
                continue;
            };
            let contest = &contests[contest_index];
            let counted = rows[contest_index]
                .last_mut()
                .ok_or(GovernmentError::Arithmetic)?;
            let organization = contest.entrants[entrant_index].candidacy.organization;
            let votes_for = if contest.standing == Some(organization) {
                &mut counted.kept
            } else {
                &mut counted.switched
            };
            *votes_for = sum(*votes_for, admitted)?;
            counted.without_hours = sum(counted.without_hours, difference(wanted, admitted)?)?;
            let tally = &mut votes[contest_index][entrant_index];
            *tally = sum(*tally, admitted)?;
        }
    }
    contests
        .iter()
        .zip(rows)
        .zip(votes)
        .map(|((contest, rows), votes)| seat_count(contest, rows, &votes))
        .collect()
}

/// A contest's count from its rows and each slate's votes: the slate with the most votes takes the
/// seat, and on a tie the first in the tie's order.
fn seat_count(
    contest: &Contest<'_>,
    rows: Vec<RowCount>,
    votes: &[u64],
) -> Result<SeatCount, GovernmentError> {
    let mut winner = 0;
    for (index, tally) in votes.iter().enumerate() {
        if votes.get(winner).is_some_and(|most| tally > most) {
            winner = index;
        }
    }
    let slates: Vec<SlateVotes> = contest
        .entrants
        .iter()
        .zip(votes)
        .map(|(entrant, votes)| SlateVotes {
            organization: entrant.candidacy.organization,
            line: entrant.candidacy.road.line(),
            votes: *votes,
        })
        .collect();
    Ok(SeatCount {
        seat: contest.seat.number,
        primary: contest.primary,
        holder: contest.seat.organization,
        standing: contest.standing,
        winner: slates
            .get(winner)
            .map(|slate| slate.organization)
            .ok_or(GovernmentError::Arithmetic)?,
        slates,
        rows,
    })
}

/// Counts `contests`, in order of seat and of line, from the electorate's free hours, and the
/// hours its votes take.
pub(super) fn count_contests(
    electorate: &Electorate<'_>,
    books: &Books,
    body: &Body,
    contests: &[Contest<'_>],
) -> Result<BodyCount, GovernmentError> {
    let mut hours = electorate.free_hours.to_vec();
    let mut seats = Vec::with_capacity(contests.len());
    for of_a_seat in contests.chunk_by(|a, b| a.seat.number == b.seat.number) {
        seats.extend(count_seat(
            electorate,
            books,
            body.terms.seats,
            of_a_seat,
            &mut hours,
        )?);
    }
    Ok(BodyCount {
        body: body.jurisdiction,
        seats,
        hour_charges: hour_charges(electorate.free_hours, &hours)?,
    })
}

/// The hours each group spent: what it had, less what it has left. A group that spent none is
/// omitted.
fn hour_charges(had: &[u64], left: &[u64]) -> Result<Vec<HourCharge>, GovernmentError> {
    let mut charges = Vec::new();
    for (index, (had, left)) in had.iter().zip(left).enumerate() {
        let hours = difference(*had, *left)?;
        if hours > 0 {
            charges.push(HourCharge {
                group: u32::try_from(index).map_err(|_| GovernmentError::Arithmetic)?,
                hours,
            });
        }
    }
    Ok(charges)
}

/// Counts a body's election where no ballot of candidacies is kept (design B.4): every seat a
/// slate filed for, in order of number, its holder standing again on its line and each slate
/// standing without party affiliation.
///
/// A seat is counted from its district's part of each row of the roster. Each household follows
/// the one rule ([`household_vote`]) between the slates on its ballot: a slate whose programme it
/// knows is worth what the county's rows paid it in the period that closed, changed by the
/// programme; the payroll's standing slate ([`payroll_standing_vote`]) is worth what the county
/// paid; any other is worth nothing. A vote takes [`VOTE_HOURS`] of the household group's free
/// hours, and votes are admitted in the order of the count while the group has hours. The slate
/// with the most votes takes the seat, and a tie keeps the holder, then goes to the lower
/// organization number: the slates filed in no period the count knows. A seat nobody challenges
/// is not counted.
///
/// The count is a function of its arguments and nothing else: the same state gives the same
/// count, in whatever order the slates are given.
///
/// # Errors
///
/// The refusals of [`Body::validate`], [`LawRegister::validate`] and [`Slate::validate`];
/// `Electorate` with the County Review's own refusal of the configuration or the roster;
/// `ElectorateOutsideBody`, `FreeHoursShape`, `CountyPayNotCanonical` and `InvalidRate` for an
/// electorate the count cannot read; `BillOutsideBody`,
/// `ReachOutsideRoster`, `ReachExceedsHouseholds`, `NoSuchSeat`, `SlateHoldsSeat`,
/// `SlateGivenTwice` and `ReachOfTwoSlates` for a ballot it cannot read; and `Arithmetic`.
pub fn count_body(
    electorate: &Electorate<'_>,
    body: &Body,
    register: &LawRegister,
    slates: &[Slate],
) -> Result<BodyCount, GovernmentError> {
    let reading = Reading::new(electorate, body, register, slates)?;
    let mut filed: BTreeMap<u16, Vec<Candidacy>> = BTreeMap::new();
    for slate in slates {
        for number in &slate.seats {
            let seat = seat_of(body, *number)?;
            if seat.organization == slate.organization {
                return Err(GovernmentError::SlateHoldsSeat);
            }
            filed
                .entry(*number)
                .or_insert_with(|| {
                    vec![Candidacy {
                        organization: seat.organization,
                        seat: seat.number,
                        road: seat.line.map_or(Road::WithoutAffiliation, Road::Primary),
                        filing: Filing::StandsAgain,
                    }]
                })
                .push(Candidacy {
                    organization: slate.organization,
                    seat: seat.number,
                    road: Road::WithoutAffiliation,
                    filing: Filing::Filed { period: 0 },
                });
        }
    }
    let body_holder = body.held_by()?;
    let mut contests = Vec::with_capacity(filed.len());
    for (number, candidacies) in &filed {
        let seat = seat_of(body, *number)?;
        contests.push(Contest::new(
            seat,
            None,
            candidacies,
            body_holder,
            &reading.campaigns,
        ));
    }
    count_contests(electorate, &reading.books, body, &contests)
}

/// Counts a body's general election (design B.9.4): for each seat, each line's nominee of
/// `nominees` and each candidacy of `ballot` without party affiliation. A seat with one slate is
/// not counted, and that slate takes the seat. A seat with none is not counted, and its holder
/// keeps it. Otherwise the seat is counted as [`count_body`] counts one, the payroll's standing
/// slate being the body's holder where it stands. `slates` are the campaigns of the organizations
/// that stand, each for the seats it stands for on the ballot; an organization that gave none
/// reached nobody.
///
/// # Errors
///
/// The refusals of [`count_body`] but `SlateHoldsSeat`; `SlateNotOnBallot` for a slate whose
/// seats are not its organization's on the ballot; and `NomineesNotOfBallot`.
pub fn count_general(
    electorate: &Electorate<'_>,
    body: &Body,
    register: &LawRegister,
    ballot: &Ballot,
    nominees: &[Nominee],
    slates: &[Slate],
) -> Result<GeneralCount, GovernmentError> {
    let reading = Reading::of_ballot(electorate, body, register, ballot, slates)?;
    let body_holder = body.held_by()?;
    let mut contests = Vec::new();
    let mut unopposed = Vec::new();
    for candidacies in ballot.general(nominees)? {
        let [first, ..] = candidacies.as_slice() else {
            continue;
        };
        let seat = seat_of(body, first.seat)?;
        if candidacies.len() == 1 {
            unopposed.push(Elected {
                seat: seat.number,
                organization: first.organization,
                line: first.road.line(),
            });
            continue;
        }
        contests.push(Contest::new(
            seat,
            None,
            &candidacies,
            body_holder,
            &reading.campaigns,
        ));
    }
    Ok(GeneralCount {
        count: count_contests(electorate, &reading.books, body, &contests)?,
        unopposed,
    })
}
