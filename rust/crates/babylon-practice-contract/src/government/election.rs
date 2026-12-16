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
//! - **One challenger a seat.** Reach is a count of households for each slate, district and
//!   position. Two such counts cannot say which households know both programmes, so a seat that
//!   two slates challenge is refused.
//! - **The holder's slate is the period that closed.** Whoever holds the seat, its slate is worth
//!   what the county's rows paid. The holder's own programme, if it has one, is not read.
//! - **A pledge is weighed as it would first stand.** A bill is weighed in its own first period:
//!   its status under the register there, and the rate of its floor there, for the whole year. A
//!   later step of a floor and the end of a row are not read.
//! - **Relief is the units a household holds**, at the unit price. Units the county left unpaid in
//!   the period that closed are not taken off.
//! - **The order of the count** is the seats by number, and in a seat the roster's rows in their
//!   order. Where a group's hours run out inside one row of one district, the households nobody
//!   reached and the households reached are admitted in proportion, an exact tie going to those
//!   nobody reached, as the roster takes households from a row.
//! - **People working away.** The roster holds them by crew and not by household. Where any are
//!   at work away from, or at, a crew the county funds, the roster cannot give those households'
//!   county income, and the count is refused.

use std::collections::{BTreeMap, BTreeSet};

use babylon_kernel::clock::TICKS_PER_YEAR;
use serde::{Deserialize, Serialize};

use super::body::{Body, Seat};
use super::law::{GovernmentError, LawJurisdiction, LawRegister, LawRow, LawStatus, Lever};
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
/// nor its hours, nor who funds the workplace. The engine holds all three, so the caller reads
/// them there: this crate cannot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CountyCrewPay {
    /// Index of the crew in the configuration.
    pub crew: u32,
    /// The crew's hourly rate, in millionths of a dollar.
    pub hourly_micros: i128,
    /// The hours one person at work in the crew was paid for in the period.
    pub hours_per_person: u64,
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
        match LawRegister::new(bills) {
            Ok(register) => Ok(Self {
                bills: register.rows,
            }),
            Err(GovernmentError::RegisterNotCanonical) => {
                Err(GovernmentError::ProgrammeNotCanonical)
            }
            Err(refusal) => Err(refusal),
        }
    }

    /// Checks every bill, and the bills' order.
    ///
    /// # Errors
    ///
    /// The refusals of [`LawRow::validate`], and `ProgrammeNotCanonical` for bills out of order
    /// or a bill that stands twice.
    pub fn validate(&self) -> Result<(), GovernmentError> {
        if Self::new(self.bills.clone())?.bills == self.bills {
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

/// The count of one position in one district.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RowCount {
    /// The position.
    pub key: PositionKey,
    /// The district's households there.
    pub households: u64,
    /// Of those, the households that know the challenger's programme.
    pub reached: u64,
    /// Households that voted for the holder.
    pub kept: u64,
    /// Households that voted for the challenger.
    pub switched: u64,
    /// Households that would have voted, and whose group had no hour left.
    pub without_hours: u64,
}

/// The count of one seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeatCount {
    /// The seat's number.
    pub seat: u16,
    /// The organization that held the seat at the count.
    pub holder: u64,
    /// The organization that challenged it.
    pub challenger: u64,
    /// One row for each position the district holds a household of, in the roster's order.
    pub rows: Vec<RowCount>,
    /// The votes for the holder.
    pub holder_votes: u64,
    /// The votes for the challenger.
    pub challenger_votes: u64,
    /// The organization that takes the seat: the one with the most votes, and the holder on a
    /// tie.
    pub winner: u64,
}

/// The count of a body: the seats that were challenged, and the hours the votes cost.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BodyCount {
    /// The body: the legislature of this jurisdiction.
    pub body: LawJurisdiction,
    /// One count for each seat a slate filed for, in order of number. A seat nobody challenges is
    /// not counted, and its holder keeps it.
    pub seats: Vec<SeatCount>,
    /// The hours to charge each group for its households' votes, in group order, omitted when
    /// zero: charged to the group's time book as the hours of a session are.
    pub hour_charges: Vec<HourCharge>,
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
    Ok((lead > vote_cost_micros).then_some(slate))
}

/// What a slate whose programme a household does not know is worth to it: nothing. It cannot
/// count on anything from it (design B.3).
///
/// This is why a household the county pays, and that no challenger reached, votes to keep the
/// holder. Design Section H, question 1 is decided here and nowhere else. Under its first
/// alternative, where a household that was offered nothing does not vote, an unknown slate would
/// be worth what the holder's is, which is why the holder's worth is passed.
fn worth_of_an_unknown_slate(_under_the_holder_micros: i128) -> i128 {
    0
}

/// Whom the households of one position vote for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    Holder,
    Challenger,
    Nobody,
}

/// The one rule between the holder's slate and the challenger's.
fn choice(
    under_the_holder_micros: i128,
    under_the_challenger_micros: i128,
    vote_cost_micros: i128,
) -> Result<Choice, GovernmentError> {
    let ballot = [under_the_holder_micros, under_the_challenger_micros];
    Ok(match household_vote(&ballot, vote_cost_micros)? {
        Some(0) => Choice::Holder,
        Some(_) => Choice::Challenger,
        None => Choice::Nobody,
    })
}

/// What every comparison of a count reads.
struct Books {
    /// One unit of relief, in millionths of a dollar.
    unit_price_micros: i128,
    /// What a vote costs: its hours at the county's going wage.
    vote_cost_micros: i128,
    /// The pay of each crew the county's account funds, by crew.
    pay: BTreeMap<u32, CountyCrewPay>,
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
        let paid_away = electorate.roster.away.iter().any(|row| {
            row.at_work > 0 && (pay.contains_key(&row.home) || pay.contains_key(&row.host))
        });
        if paid_away {
            return Err(GovernmentError::AwayAtCountyCrew);
        }
        Ok(Self {
            unit_price_micros: config.unit_price_micros,
            vote_cost_micros: times_micros(i128::from(VOTE_HOURS), config.going_wage_micros)?,
            pay,
        })
    }

    /// What the books of one household at `key` would hold from the county over the next year:
    /// the pay of its people at work at a crew the county funds, and its relief units at the unit
    /// price. With no floor that is what the county's rows paid it in the period that closed,
    /// times the year. A floor lifts a rate under it, by a pay floor's own arithmetic (design
    /// D.2).
    fn worth(&self, key: &PositionKey, floor: Option<i128>) -> Result<i128, GovernmentError> {
        let pay = match key.crew.and_then(|crew| self.pay.get(&crew)) {
            Some(crew) => {
                let rate = floor.map_or(crew.hourly_micros, |floor| floor.max(crew.hourly_micros));
                times_micros(
                    times_micros(i128::from(key.at_work), rate)?,
                    i128::from(crew.hours_per_person),
                )?
            }
            None => 0,
        };
        let relief = times_micros(i128::from(key.units), self.unit_price_micros)?;
        let a_period = pay.checked_add(relief).ok_or(GovernmentError::Arithmetic)?;
        times_micros(a_period, i128::from(COMPARISON_PERIODS))
    }
}

/// The county's pay rows by crew: in order of crew and unique, each of a configured crew that is
/// paid a wage, with a rate and hours.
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
        if !waged || row.hours_per_person == 0 {
            return Err(GovernmentError::CountyPayNotCanonical);
        }
        if row.hourly_micros <= 0 {
            return Err(GovernmentError::InvalidRate);
        }
        pay.insert(row.crew, *row);
    }
    Ok(pay)
}

/// The floor a programme would set under the pay of the county's own workers: the highest of its
/// county pay floors that would be in force, each weighed in its own first period. A pledge that
/// a row above forbids is void, and lifts nobody.
///
/// Of the levers on the list only this one changes what the county pays a household (design
/// D.2): the order when short changes no household's row directly, and the others are not rows
/// of the county's own account.
fn pledged_county_floor(
    programme: &Programme,
    register: &LawRegister,
) -> Result<Option<i128>, GovernmentError> {
    let mut floor: Option<i128> = None;
    for bill in &programme.bills {
        match bill.lever {
            Lever::CountyPayFloor => {
                let first = bill.effective.from;
                if register.status_at(bill, first)? == Some(LawStatus::InForce) {
                    floor = floor.max(bill.floor_at(first));
                }
            }
            Lever::OrderWhenShort
            | Lever::PrivatePayFloor
            | Lever::MinimumWage
            | Lever::LocalLabourPreemption
            | Lever::PublicStrikeBan => {}
        }
    }
    Ok(floor)
}

/// One slate as the count reads it.
struct Challenge<'ballot> {
    slate: &'ballot Slate,
    /// The floor its programme would set under the county's own workers' pay.
    floor: Option<i128>,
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
            floor: pledged_county_floor(&slate.programme, register)?,
            known,
        })
    }
}

/// The seats that are challenged, each with its holder's row and its one challenger, in order of
/// number.
fn ballot<'ballot>(
    body: &'ballot Body,
    challenges: &'ballot [Challenge<'ballot>],
) -> Result<BTreeMap<u16, (&'ballot Seat, &'ballot Challenge<'ballot>)>, GovernmentError> {
    let mut organizations = BTreeSet::new();
    let mut contested = BTreeMap::new();
    for challenge in challenges {
        if !organizations.insert(challenge.slate.organization) {
            return Err(GovernmentError::SeatContestedTwice);
        }
        for number in &challenge.slate.seats {
            let seat = body
                .seats
                .iter()
                .find(|seat| seat.number == *number)
                .ok_or(GovernmentError::NoSuchSeat)?;
            if seat.organization == challenge.slate.organization {
                return Err(GovernmentError::SlateHoldsSeat);
            }
            if contested.insert(*number, (seat, challenge)).is_some() {
                return Err(GovernmentError::SeatContestedTwice);
            }
        }
    }
    Ok(contested)
}

/// Admits the votes of one position in one district while its group has hours. `wanted` is the
/// households nobody reached that would vote, then the reached that would. Returns the two
/// admitted, and takes their hours from `hours`.
fn admit(wanted: [u64; 2], hours: &mut u64) -> Result<[u64; 2], GovernmentError> {
    let all = sum(wanted[0], wanted[1])?;
    // Hours that cost nothing set no limit.
    let room = hours.checked_div(VOTE_HOURS).unwrap_or(u64::MAX);
    if all <= room {
        *hours = difference(*hours, times_hours(all)?)?;
        return Ok(wanted);
    }
    let split = county_review::apportion(room, &wanted, Ties::InOrder)
        .map_err(|_| GovernmentError::Arithmetic)?;
    let [unreached, reached] = split.shares[..] else {
        return Err(GovernmentError::Arithmetic);
    };
    *hours = difference(*hours, times_hours(room)?)?;
    Ok([unreached, reached])
}

fn times_hours(votes: u64) -> Result<u64, GovernmentError> {
    votes
        .checked_mul(VOTE_HOURS)
        .ok_or(GovernmentError::Arithmetic)
}

/// Counts one position in one district: `households` of it, of which `reached` know the
/// challenger's programme.
fn count_row(
    books: &Books,
    floor: Option<i128>,
    (key, households, reached): (PositionKey, u64, u64),
    hours: &mut u64,
) -> Result<RowCount, GovernmentError> {
    let under_the_holder = books.worth(&key, None)?;
    let cost = books.vote_cost_micros;
    let choices = [
        choice(
            under_the_holder,
            worth_of_an_unknown_slate(under_the_holder),
            cost,
        )?,
        choice(under_the_holder, books.worth(&key, floor)?, cost)?,
    ];
    let of_each = [difference(households, reached)?, reached];
    let mut wanted = [0_u64; 2];
    for ((wanted, choice), households) in wanted.iter_mut().zip(choices).zip(of_each) {
        if choice != Choice::Nobody {
            *wanted = households;
        }
    }
    let admitted = admit(wanted, hours)?;
    let mut counted = RowCount {
        key,
        households,
        reached,
        kept: 0,
        switched: 0,
        without_hours: 0,
    };
    for ((choice, wanted), admitted) in choices.into_iter().zip(wanted).zip(admitted) {
        let votes = match choice {
            Choice::Holder => &mut counted.kept,
            Choice::Challenger => &mut counted.switched,
            Choice::Nobody => continue,
        };
        *votes = sum(*votes, admitted)?;
        counted.without_hours = sum(counted.without_hours, difference(wanted, admitted)?)?;
    }
    Ok(counted)
}

/// Counts one seat: its district's part of each row of the roster, in the roster's order.
fn count_seat(
    electorate: &Electorate<'_>,
    books: &Books,
    seats: u16,
    (seat, challenge): (&Seat, &Challenge<'_>),
    hours: &mut [u64],
) -> Result<SeatCount, GovernmentError> {
    let mut rows = Vec::new();
    let (mut holder_votes, mut challenger_votes) = (0_u64, 0_u64);
    for row in &electorate.roster.rows {
        let households = district_share(row.households, seats, seat.number)?;
        if households == 0 {
            continue;
        }
        let reached = challenge
            .known
            .get(&(seat.number, row.key))
            .copied()
            .unwrap_or(0);
        let group_hours = usize::try_from(row.key.group)
            .ok()
            .and_then(|group| hours.get_mut(group))
            .ok_or(GovernmentError::FreeHoursShape)?;
        let counted = count_row(
            books,
            challenge.floor,
            (row.key, households, reached),
            group_hours,
        )?;
        holder_votes = sum(holder_votes, counted.kept)?;
        challenger_votes = sum(challenger_votes, counted.switched)?;
        rows.push(counted);
    }
    // The slate with the most votes takes the seat. A tie keeps the holder.
    let winner = if challenger_votes > holder_votes {
        challenge.slate.organization
    } else {
        seat.organization
    };
    Ok(SeatCount {
        seat: seat.number,
        holder: seat.organization,
        challenger: challenge.slate.organization,
        rows,
        holder_votes,
        challenger_votes,
        winner,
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

/// Counts a body's election (design B.4): every seat a slate filed for, in order of number.
///
/// A seat is counted from its district's part of each row of the roster. Each household follows
/// the one rule ([`household_vote`]) between the holder's slate, which is worth what the
/// county's rows paid it in the period that closed, and the challenger's, which is worth that
/// changed by its programme where the household knows the programme and nothing where it does
/// not. A vote takes [`VOTE_HOURS`] of the household group's free hours, and votes are admitted
/// in the order of the count while the group has hours. The slate with the most votes takes the
/// seat, and a tie keeps the holder. A seat nobody challenges is not counted.
///
/// The count is a function of its arguments and nothing else: the same state gives the same
/// count, in whatever order the slates are given.
///
/// # Errors
///
/// The refusals of [`Body::validate`], [`LawRegister::validate`] and [`Slate::validate`];
/// `Electorate` with the County Review's own refusal of the configuration or the roster;
/// `ElectorateOutsideBody`, `FreeHoursShape`, `CountyPayNotCanonical`, `InvalidRate` and
/// `AwayAtCountyCrew` for an electorate the count cannot read; `BillOutsideBody`,
/// `ReachOutsideRoster`, `ReachExceedsHouseholds`, `NoSuchSeat`, `SlateHoldsSeat` and
/// `SeatContestedTwice` for a ballot it cannot read; and `Arithmetic`.
pub fn count_body(
    electorate: &Electorate<'_>,
    body: &Body,
    register: &LawRegister,
    slates: &[Slate],
) -> Result<BodyCount, GovernmentError> {
    body.validate()?;
    register.validate()?;
    let books = Books::read(electorate, body)?;
    let mut challenges = Vec::with_capacity(slates.len());
    for slate in slates {
        challenges.push(Challenge::read(slate, body, register, electorate.roster)?);
    }
    let contested = ballot(body, &challenges)?;
    let mut hours = electorate.free_hours.to_vec();
    let mut seats = Vec::with_capacity(contested.len());
    for contest in contested.into_values() {
        seats.push(count_seat(
            electorate,
            &books,
            body.terms.seats,
            contest,
            &mut hours,
        )?);
    }
    Ok(BodyCount {
        body: body.jurisdiction,
        seats,
        hour_charges: hour_charges(electorate.free_hours, &hours)?,
    })
}
