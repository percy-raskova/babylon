//! A law is a row (ADR364 R9 to R11; design D.1 to D.4).
//!
//! A row names its jurisdiction, a lever from a closed list, whom it covers, the lever's own
//! value, the band the value may move in, the periods it is effective, and the act that enacted
//! it. A row holds no status. Its status at a period is worked out from the rows above it: a row
//! is void while a row of a jurisdiction above it, itself in force, preempts its lever.
//!
//! The bytes of a row and of a register are the domain, a zero byte and canonical JSON, as the
//! County Review's and City PD's are. Money is a decimal string of millionths of a dollar.

use std::fmt::{Display, Formatter, Result as FormatResult};
use std::str::FromStr;

use babylon_kernel::content_digest;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::{CountyDebtOrder, CountyReviewError, EventId};

/// Current wire schema of the government's values.
pub const GOVERNMENT_SCHEMA_VERSION: u32 = 1;
/// Michigan's two-digit Census state code.
pub const MICHIGAN: [u8; 2] = *b"26";
/// Wayne County's five-digit Census code.
pub const WAYNE_COUNTY: [u8; 5] = *b"26163";

/// Largest encoding, in bytes.
const MAX_BYTES: usize = 1024 * 1024;
const ROW_DOMAIN: &[u8] = b"babylon.government-law-row.v1";
const REGISTER_DOMAIN: &[u8] = b"babylon.government-law-register.v1";

/// The game's first period. A row older than the game is effective from it.
const OPENING_PERIOD: u64 = 1;

/// Observed (2025 PA 1, Senate Bill 8): Michigan's hourly minimum wage is $12.48 from 21
/// February 2025, $13.73 from 1 January 2026 and $15.00 from 1 January 2027, here in millionths
/// of a dollar. The act indexes the rate after that; no indexed rate is captured, so the last
/// step stands.
///
/// Derived: each step starts in the 28-day period that holds its legal date, counted from the
/// Designed opening date of 1 January 2025 (design Section H, question 4): periods 2, 14 and 27.
const MICHIGAN_MINIMUM_WAGE_STEPS: [FloorStep; 3] = [
    FloorStep {
        from_period: 2,
        hourly_micros: 12_480_000,
    },
    FloorStep {
        from_period: 14,
        hourly_micros: 13_730_000,
    },
    FloorStep {
        from_period: 27,
        hourly_micros: 15_000_000,
    },
];

/// Observed (29 U.S.C. 206(a)(1)(C)): the federal hourly minimum wage of $7.25 since 24 July
/// 2009, in millionths of a dollar, from the game's first period.
const FEDERAL_MINIMUM_WAGE_STEP: FloorStep = FloorStep {
    from_period: OPENING_PERIOD,
    hourly_micros: 7_250_000,
};

/// A refusal of the government's values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GovernmentError {
    /// The wire schema is not the current one.
    UnsupportedSchema,
    /// A state or county code is not ASCII digits.
    InvalidJurisdiction,
    /// The name is of no lever on the closed list.
    LeverNotListed,
    /// The lever is not one a jurisdiction of this level writes.
    LeverOutsideJurisdiction,
    /// The scope is not the one the lever covers.
    ScopeNotOfLever,
    /// The value is not of the lever's own type.
    ValueNotOfLever,
    /// The row ends before it starts.
    InvalidEffective,
    /// A floor has no step, its first step is not at the row's first period, its steps are not
    /// in order of period and unique, or a step starts after the row ends.
    FloorNotCanonical,
    /// A rate is not above zero.
    InvalidRate,
    /// A band is on a row with no rate, is not above zero, or its lowest rate exceeds its highest.
    InvalidBand,
    /// A rate is outside the row's band.
    RateOutsideBand,
    /// A preemption names no lever, or its levers are not in the list's order and unique.
    PreemptionNotCanonical,
    /// An Observed row names no source.
    InvalidSource,
    /// The register's rows are not in order and unique.
    RegisterNotCanonical,
    /// A body has no seat, or its share of votes is no share: nothing of something, or more than
    /// all.
    InvalidTerms,
    /// More votes than the body has seats.
    VotesExceedSeats,
    /// A body's seats are not one for each of its terms' seats, numbered from 1 in order.
    SeatsNotCanonical,
    /// A seat names another body than the one that holds it.
    SeatOutsideBody,
    /// A seat names no organization.
    SeatWithoutHolder,
    /// A seat's term ends before it starts.
    InvalidSeatTerm,
    /// A seat's number is not one of the body's.
    NoSuchSeat,
    /// A bill is moved by an organization that holds no seat of the body.
    MoverHoldsNoSeat,
    /// An exact sum, difference or product left its range.
    Arithmetic,
    /// A day the civil calendar does not hold, or a year outside 1 to 9999.
    InvalidDate,
    /// A legal date falls before the game opens.
    DateBeforeOpening,
    /// A body's elections have a term of no years, or a year holds no election of the body in
    /// the game.
    InvalidElectionTerms,
    /// The County Review refuses the electorate's configuration or roster, for its own reason.
    Electorate(CountyReviewError),
    /// The electorate is of another place than the body's.
    ElectorateOutsideBody,
    /// The free hours are not one figure for each configured group.
    FreeHoursShape,
    /// The county's pay rows are not in order of crew and unique, or a row names a crew the
    /// configuration does not hold, a crew that is paid no wage, no wages, or a crew the engine
    /// counts nobody at work in.
    CountyPayNotCanonical,
    /// A programme's bills are not in the register's order and unique.
    ProgrammeNotCanonical,
    /// A bill is a row of another jurisdiction than the body's.
    BillOutsideBody,
    /// Reach rows are not in order of district and position and unique, or a row is empty.
    ReachNotCanonical,
    /// Reach names a position the roster does not hold.
    ReachOutsideRoster,
    /// More households know a programme than the district holds at the position.
    ReachExceedsHouseholds,
    /// A slate names no organization, or its seats are not in order and unique.
    SlateNotCanonical,
    /// A slate challenges a seat its own organization holds.
    SlateHoldsSeat,
    /// An organization has two slates in one count.
    SlateGivenTwice,
    /// Two slates on the ballots of one seat have reached households of one position in its
    /// district. Reach is counted slate by slate, so the count cannot say which households know
    /// both programmes.
    ReachOfTwoSlates,
    /// A slate's seats are not the seats its organization stands for on the ballot, or its
    /// organization stands for none.
    SlateNotOnBallot,
    /// The name is of no party line on the closed list, or of a party the game does not hold.
    LineNotListed,
    /// The name is of no way a party nominates.
    NominationNotListed,
    /// A game's parties are none, or not in the list's order and each once.
    PartiesNotCanonical,
    /// The lines a body opens on are not one for each of its seats.
    OpeningLinesShape,
    /// A qualifying petition needs no signature.
    InvalidPetition,
    /// A candidacy names no organization, a filing in no period, or a holder standing again that
    /// is not the incumbents.
    CandidacyNotCanonical,
    /// An organization stands twice for one seat in a cycle (MCL 168.695, applied to the
    /// organization that names the person).
    CandidacyTwice,
    /// A filing in the primary of a party that nominates by caucus or convention (MCL 168.532).
    NoPrimaryOnLine,
    /// The nominees are not one for each primary of the ballot, each a slate of that primary.
    NomineesNotOfBallot,
    /// A value could not be written or read as canonical JSON.
    Codec,
    /// A value exceeds its size bound.
    SizeLimit,
    /// Bytes decode but are not the canonical encoding.
    NonCanonical,
}

impl Display for GovernmentError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        write!(f, "Government: {self:?}")
    }
}

impl std::error::Error for GovernmentError {}

/// A government that owns law: the nation, a state or a place. Declared from the nation down, so
/// rows sort that way.
///
/// It mirrors the three tiers of the law register's `Jurisdiction` in `babylon-persistence`,
/// which this crate cannot name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LawJurisdiction {
    /// The national government.
    Nation,
    /// A state, by its two-digit Census code.
    State([u8; 2]),
    /// A place of the economy: a county, by its five-digit Census code.
    Place([u8; 5]),
}

impl LawJurisdiction {
    /// The jurisdiction directly above this one: a place's state, a state's nation.
    #[must_use]
    pub const fn parent(self) -> Option<Self> {
        match self {
            Self::Place(county) => Some(Self::State([county[0], county[1]])),
            Self::State(_) => Some(Self::Nation),
            Self::Nation => None,
        }
    }

    /// Whether this jurisdiction stands above `other` in the tree. No jurisdiction is above
    /// itself.
    #[must_use]
    pub fn is_above(self, other: Self) -> bool {
        let mut above = other.parent();
        while let Some(jurisdiction) = above {
            if jurisdiction == self {
                return true;
            }
            above = jurisdiction.parent();
        }
        false
    }

    pub(super) fn validate(self) -> Result<(), GovernmentError> {
        let digits = match &self {
            Self::Nation => return Ok(()),
            Self::State(code) => code.as_slice(),
            Self::Place(code) => code.as_slice(),
        };
        if digits.iter().all(u8::is_ascii_digit) {
            Ok(())
        } else {
            Err(GovernmentError::InvalidJurisdiction)
        }
    }
}

/// How a county's police go after the street (ADR492): a policy with a name, one at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreetPolicing {
    /// Street sweeps: people are jailed for selling and for taking, as at the opening.
    Sweeps,
    /// The police answer reported thefts, and nobody is jailed for selling.
    ReportedThefts,
    /// Nobody is jailed for selling or for taking.
    NoJail,
}

/// What a row of law moves. The list is closed: a lever that is not here cannot be written
/// (design D.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Lever {
    /// A place's pay floor for the workers at workplaces its own account funds.
    CountyPayFloor,
    /// Which claim a short place pays first.
    OrderWhenShort,
    /// A place's pay floor for the employers in it.
    PrivatePayFloor,
    /// The nation's or a state's minimum wage.
    MinimumWage,
    /// A state's ban on local rules over labour.
    LocalLabourPreemption,
    /// A state's ban on strikes by public employees.
    PublicStrikeBan,
    /// What a place's own account pays for one unit of relief a period: the relief the County
    /// Review's session pays the households on its relief roll (the Director's ruling of 19
    /// December 2026, that a county race is winnable through county relief).
    CountyRelief,
    /// How a place's police go after the street (ADR492).
    StreetPolicing,
}

impl Lever {
    /// Every lever, in the list's order.
    pub const ALL: [Self; 8] = [
        Self::CountyPayFloor,
        Self::OrderWhenShort,
        Self::PrivatePayFloor,
        Self::MinimumWage,
        Self::LocalLabourPreemption,
        Self::PublicStrikeBan,
        Self::CountyRelief,
        Self::StreetPolicing,
    ];

    /// The lever's one name in bytes.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::CountyPayFloor => "county_pay_floor",
            Self::OrderWhenShort => "order_when_short",
            Self::PrivatePayFloor => "private_pay_floor",
            Self::MinimumWage => "minimum_wage",
            Self::LocalLabourPreemption => "local_labour_preemption",
            Self::PublicStrikeBan => "public_strike_ban",
            Self::CountyRelief => "county_relief",
            Self::StreetPolicing => "street_policing",
        }
    }

    /// Whom or what a row of this lever covers.
    #[must_use]
    pub const fn scope(self) -> LawScope {
        match self {
            Self::CountyPayFloor => LawScope::CountyFundedWorkplaces,
            Self::OrderWhenShort => LawScope::CountyDebtBook,
            Self::PrivatePayFloor | Self::MinimumWage => LawScope::Employers,
            Self::LocalLabourPreemption => LawScope::LocalGovernmentalBodies,
            Self::PublicStrikeBan => LawScope::PublicEmployees,
            Self::CountyRelief => LawScope::ReliefRoll,
            Self::StreetPolicing => LawScope::PlacePolice,
        }
    }

    /// Whether a jurisdiction of `jurisdiction`'s level writes this lever.
    #[must_use]
    pub const fn is_written_by(self, jurisdiction: LawJurisdiction) -> bool {
        match self {
            Self::CountyPayFloor
            | Self::OrderWhenShort
            | Self::PrivatePayFloor
            | Self::CountyRelief
            | Self::StreetPolicing => matches!(jurisdiction, LawJurisdiction::Place(_)),
            Self::MinimumWage => matches!(
                jurisdiction,
                LawJurisdiction::Nation | LawJurisdiction::State(_)
            ),
            Self::LocalLabourPreemption | Self::PublicStrikeBan => {
                matches!(jurisdiction, LawJurisdiction::State(_))
            }
        }
    }

    /// Whether a row of this lever pays the households that receive ownership income: what an
    /// owners' seat and the owners' Executive vote for (design A.3). None does. A county pay floor
    /// pays the county's own workers; county relief pays the households on the relief roll; an
    /// order when short changes no household's row directly; the others are not rows of the
    /// county's own account (design D.2).
    #[must_use]
    pub const fn pays_ownership_income(self) -> bool {
        match self {
            Self::CountyPayFloor
            | Self::OrderWhenShort
            | Self::PrivatePayFloor
            | Self::MinimumWage
            | Self::LocalLabourPreemption
            | Self::PublicStrikeBan
            | Self::CountyRelief
            | Self::StreetPolicing => false,
        }
    }

    /// Whether `value` is of this lever's own type.
    const fn takes(self, value: &LawValue) -> bool {
        match self {
            Self::CountyPayFloor | Self::PrivatePayFloor | Self::MinimumWage => {
                matches!(value, LawValue::Floor(_))
            }
            Self::OrderWhenShort => matches!(value, LawValue::DebtOrder(_)),
            Self::LocalLabourPreemption => matches!(value, LawValue::Preempts(_)),
            Self::PublicStrikeBan => matches!(value, LawValue::Prohibition),
            Self::CountyRelief => matches!(value, LawValue::ReliefUnit(_)),
            Self::StreetPolicing => matches!(value, LawValue::Policing(_)),
        }
    }
}

impl Display for Lever {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        f.write_str(self.slug())
    }
}

impl FromStr for Lever {
    type Err = GovernmentError;

    fn from_str(slug: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|lever| lever.slug() == slug)
            .ok_or(GovernmentError::LeverNotListed)
    }
}

impl TryFrom<String> for Lever {
    type Error = GovernmentError;

    fn try_from(slug: String) -> Result<Self, Self::Error> {
        slug.parse()
    }
}

impl From<Lever> for String {
    fn from(lever: Lever) -> Self {
        lever.slug().to_owned()
    }
}

/// Whom or what a row covers, inside its jurisdiction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LawScope {
    /// The employers in the jurisdiction.
    Employers,
    /// The (site, unit) rows at workplaces the jurisdiction's own account funds.
    CountyFundedWorkplaces,
    /// The jurisdiction's debt book.
    CountyDebtBook,
    /// The local governmental bodies in the jurisdiction.
    LocalGovernmentalBodies,
    /// The public employees in the jurisdiction.
    PublicEmployees,
    /// The households on the relief roll of the jurisdiction's own account.
    ReliefRoll,
    /// The police in the jurisdiction.
    PlacePolice,
}

/// One step of a pay floor: the hourly rate from a period on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FloorStep {
    /// The first period of the rate.
    pub from_period: u64,
    /// The hourly rate, in millionths of a dollar.
    #[serde(with = "crate::state_opponent_decimal")]
    pub hourly_micros: i128,
}

/// One step of county relief: what one unit of relief pays a period, from a period on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReliefStep {
    /// The first period of the price.
    pub from_period: u64,
    /// What one unit of relief pays a period, in millionths of a dollar.
    #[serde(with = "crate::state_opponent_decimal")]
    pub unit_micros: i128,
}

/// A lever's own value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LawValue {
    /// An hourly pay floor: its steps in order of period, the first at the row's first period.
    Floor(Vec<FloorStep>),
    /// The claim a short place pays first (ADR362).
    DebtOrder(CountyDebtOrder),
    /// The levers a row of a jurisdiction below may not use, in the list's order.
    Preempts(Vec<Lever>),
    /// The covered act is unlawful. A tag, never a number (design C.3).
    Prohibition,
    /// What one unit of relief pays a period: its steps in order of period, the first at the row's
    /// first period.
    ReliefUnit(Vec<ReliefStep>),
    /// How the police go after the street.
    Policing(StreetPolicing),
}

/// The range a body may move a rate in, set by a row above it (ADR331 G5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RateBand {
    /// The lowest hourly rate, in millionths of a dollar.
    #[serde(with = "crate::state_opponent_decimal")]
    pub lowest_micros: i128,
    /// The highest hourly rate, in millionths of a dollar.
    #[serde(with = "crate::state_opponent_decimal")]
    pub highest_micros: i128,
}

/// The periods a row is effective.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LawEffective {
    /// The first period.
    pub from: u64,
    /// The last period, if the row ends.
    pub until: Option<u64>,
}

impl LawEffective {
    const fn has_begun(self, period: u64) -> bool {
        self.from <= period
    }

    const fn has_ended(self, period: u64) -> bool {
        matches!(self.until, Some(until) if until < period)
    }
}

/// What enacted a row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnactingAct {
    /// The event of the game that enacted it: a body's vote.
    Event(EventId),
    /// The source of an Observed row: the act it is read from.
    Observed(String),
}

impl EnactingAct {
    fn validate(&self) -> Result<(), GovernmentError> {
        match self {
            Self::Observed(source) if source.is_empty() => Err(GovernmentError::InvalidSource),
            Self::Observed(_) | Self::Event(_) => Ok(()),
        }
    }
}

/// A row's name: the content digest of its canonical bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LawRowId(pub [u8; 32]);

/// One row of law.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LawRow {
    /// The government that owns the row.
    pub jurisdiction: LawJurisdiction,
    /// What the row moves.
    pub lever: Lever,
    /// Whom or what the row covers: the lever's own scope.
    pub scope: LawScope,
    /// The lever's own value.
    pub value: LawValue,
    /// The range a body may move a rate in, or none where no row above sets one.
    pub band: Option<RateBand>,
    /// The periods the row is effective.
    pub effective: LawEffective,
    /// What enacted the row.
    pub enacting_act: EnactingAct,
}

impl LawRow {
    /// Checks the row: its jurisdiction, that the lever is one its level writes, and the lever's
    /// own scope and value.
    ///
    /// # Errors
    ///
    /// `InvalidJurisdiction`, `LeverOutsideJurisdiction`, `ScopeNotOfLever`, `ValueNotOfLever`,
    /// `InvalidEffective`, `FloorNotCanonical`, `InvalidRate`, `InvalidBand`, `RateOutsideBand`,
    /// `PreemptionNotCanonical` and `InvalidSource`.
    pub fn validate(&self) -> Result<(), GovernmentError> {
        self.jurisdiction.validate()?;
        if !self.lever.is_written_by(self.jurisdiction) {
            return Err(GovernmentError::LeverOutsideJurisdiction);
        }
        if self.scope != self.lever.scope() {
            return Err(GovernmentError::ScopeNotOfLever);
        }
        if !self.lever.takes(&self.value) {
            return Err(GovernmentError::ValueNotOfLever);
        }
        if self.effective.has_ended(self.effective.from) {
            return Err(GovernmentError::InvalidEffective);
        }
        match &self.value {
            LawValue::Floor(steps) => self.validate_steps(
                steps
                    .iter()
                    .map(|step| (step.from_period, step.hourly_micros)),
            )?,
            LawValue::ReliefUnit(steps) => self.validate_steps(
                steps
                    .iter()
                    .map(|step| (step.from_period, step.unit_micros)),
            )?,
            LawValue::Preempts(levers) => validate_preempted(levers)?,
            LawValue::DebtOrder(_) | LawValue::Prohibition | LawValue::Policing(_) => {}
        }
        self.validate_band()?;
        self.enacting_act.validate()
    }

    /// Checks the steps of a floor or of county relief, each a first period and an amount.
    fn validate_steps(
        &self,
        steps: impl Iterator<Item = (u64, i128)>,
    ) -> Result<(), GovernmentError> {
        let steps: Vec<(u64, i128)> = steps.collect();
        let starts_with_the_row = steps
            .first()
            .is_some_and(|(from, _)| *from == self.effective.from);
        let in_order = steps.windows(2).all(|pair| pair[0].0 < pair[1].0);
        let before_the_end = steps
            .last()
            .is_some_and(|(from, _)| !self.effective.has_ended(*from));
        if !(starts_with_the_row && in_order && before_the_end) {
            return Err(GovernmentError::FloorNotCanonical);
        }
        if steps.iter().all(|(_, amount)| *amount > 0) {
            Ok(())
        } else {
            Err(GovernmentError::InvalidRate)
        }
    }

    fn validate_band(&self) -> Result<(), GovernmentError> {
        let Some(band) = self.band else {
            return Ok(());
        };
        let LawValue::Floor(steps) = &self.value else {
            return Err(GovernmentError::InvalidBand);
        };
        if band.lowest_micros <= 0 || band.lowest_micros > band.highest_micros {
            return Err(GovernmentError::InvalidBand);
        }
        let inside = steps.iter().all(|step| {
            band.lowest_micros <= step.hourly_micros && step.hourly_micros <= band.highest_micros
        });
        if inside {
            Ok(())
        } else {
            Err(GovernmentError::RateOutsideBand)
        }
    }

    /// The row's name.
    ///
    /// # Errors
    ///
    /// The refusals of [`encode_law_row`].
    pub fn id(&self) -> Result<LawRowId, GovernmentError> {
        Ok(LawRowId(content_digest::sha256_of(&encode_law_row(self)?)))
    }

    /// The hourly rate the row's floor sets in `period`, in millionths of a dollar: the last step
    /// that has started. None for a row that is no floor, and outside the row's periods.
    #[must_use]
    pub fn floor_at(&self, period: u64) -> Option<i128> {
        let LawValue::Floor(steps) = &self.value else {
            return None;
        };
        if self.effective.has_ended(period) {
            return None;
        }
        steps
            .iter()
            .rev()
            .find(|step| step.from_period <= period)
            .map(|step| step.hourly_micros)
    }

    /// What one unit of relief pays a period under the row in `period`, in millionths of a
    /// dollar: the last step that has started. None for a row that is not county relief, and
    /// outside the row's periods.
    #[must_use]
    pub fn relief_unit_at(&self, period: u64) -> Option<i128> {
        let LawValue::ReliefUnit(steps) = &self.value else {
            return None;
        };
        if self.effective.has_ended(period) {
            return None;
        }
        steps
            .iter()
            .rev()
            .find(|step| step.from_period <= period)
            .map(|step| step.unit_micros)
    }

    /// Whether this row forbids `lower` its lever: it stands above `lower`, and `lower` is the
    /// row of a local governmental body (a place) that uses a lever this row names.
    fn preempts(&self, lower: &Self) -> bool {
        let LawValue::Preempts(levers) = &self.value else {
            return false;
        };
        self.scope == LawScope::LocalGovernmentalBodies
            && matches!(lower.jurisdiction, LawJurisdiction::Place(_))
            && self.jurisdiction.is_above(lower.jurisdiction)
            && levers.contains(&lower.lever)
    }
}

fn validate_preempted(levers: &[Lever]) -> Result<(), GovernmentError> {
    if !levers.is_empty() && levers.windows(2).all(|pair| pair[0] < pair[1]) {
        Ok(())
    } else {
        Err(GovernmentError::PreemptionNotCanonical)
    }
}

/// Where a row stands in a period (design D.1). `Enjoined` and `Struck` are the stub for courts:
/// nothing sets them yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LawStatus {
    /// Enacted, and not yet effective.
    Pending,
    /// Effective, with nothing above it that forbids it.
    InForce,
    /// Void: a row of a jurisdiction above it preempts its lever.
    Preempted {
        /// The row that preempts it.
        by: LawRowId,
    },
    /// A court has stayed it.
    Enjoined,
    /// A court has struck it.
    Struck,
}

/// The floor in force on a scope in a period, and the row that sets it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FloorInForce {
    /// The hourly rate, in millionths of a dollar.
    #[serde(with = "crate::state_opponent_decimal")]
    pub hourly_micros: i128,
    /// The row with the highest rate.
    pub row: LawRowId,
}

/// The rows of law, in one order: by jurisdiction from the nation down, then by lever, first
/// period and name. No row stands twice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LawRegister {
    /// Wire schema.
    pub schema_version: u32,
    /// The rows, in the register's order.
    pub rows: Vec<LawRow>,
}

/// What orders a register's rows.
type RowKey = (LawJurisdiction, Lever, u64, LawRowId);

fn row_key(row: &LawRow) -> Result<RowKey, GovernmentError> {
    Ok((row.jurisdiction, row.lever, row.effective.from, row.id()?))
}

/// `rows` put in the register's order, or none where a row is given twice. A register and a
/// slate's programme keep their rows this way.
///
/// # Errors
///
/// The refusals of [`LawRow::validate`].
pub(super) fn in_register_order(rows: Vec<LawRow>) -> Result<Option<Vec<LawRow>>, GovernmentError> {
    let mut keyed = Vec::with_capacity(rows.len());
    for row in rows {
        keyed.push((row_key(&row)?, row));
    }
    keyed.sort_by_key(|(key, _)| *key);
    if !keyed.windows(2).all(|pair| pair[0].0 < pair[1].0) {
        return Ok(None);
    }
    Ok(Some(keyed.into_iter().map(|(_, row)| row).collect()))
}

/// Whether `rows` stand in the register's order, each once.
///
/// # Errors
///
/// The refusals of [`LawRow::validate`].
pub(super) fn stand_in_register_order(rows: &[LawRow]) -> Result<bool, GovernmentError> {
    let mut last: Option<RowKey> = None;
    for row in rows {
        let key = row_key(row)?;
        if last.is_some_and(|last| last >= key) {
            return Ok(false);
        }
        last = Some(key);
    }
    Ok(true)
}

/// Whether `rows` stand in the register's order, each once: how the county keeps the rows its
/// body enacted.
///
/// # Errors
///
/// The refusals of [`LawRow::validate`].
pub(crate) fn government_rows_in_register_order(rows: &[LawRow]) -> Result<bool, GovernmentError> {
    stand_in_register_order(rows)
}

impl LawRegister {
    /// The register of `rows`, put in its order.
    ///
    /// # Errors
    ///
    /// The refusals of [`LawRow::validate`], and `RegisterNotCanonical` for a row given twice.
    pub fn new(rows: Vec<LawRow>) -> Result<Self, GovernmentError> {
        let rows = in_register_order(rows)?.ok_or(GovernmentError::RegisterNotCanonical)?;
        Ok(Self {
            schema_version: GOVERNMENT_SCHEMA_VERSION,
            rows,
        })
    }

    /// Checks the schema, every row, and the rows' order.
    ///
    /// # Errors
    ///
    /// `UnsupportedSchema`, the refusals of [`LawRow::validate`], and `RegisterNotCanonical` for
    /// rows out of order or a row that stands twice.
    pub fn validate(&self) -> Result<(), GovernmentError> {
        if self.schema_version != GOVERNMENT_SCHEMA_VERSION {
            return Err(GovernmentError::UnsupportedSchema);
        }
        if stand_in_register_order(&self.rows)? {
            Ok(())
        } else {
            Err(GovernmentError::RegisterNotCanonical)
        }
    }

    /// Where `row` stands in `period` under this register's rows (design D.4). `row` need not be
    /// in the register: a bill's row is weighed the same way.
    ///
    /// A row whose term has ended is no longer law and has no status. A row is `Preempted` from
    /// the day it is enacted while a row of a jurisdiction above it, itself in force in `period`,
    /// preempts its lever; the row named is the first such row in the register's order. Otherwise
    /// the row is `Pending` before its first period and `InForce` from it.
    ///
    /// # Errors
    ///
    /// The refusals of [`LawRow::validate`], for `row` and for a row of the register.
    pub fn status_at(
        &self,
        row: &LawRow,
        period: u64,
    ) -> Result<Option<LawStatus>, GovernmentError> {
        row.validate()?;
        if row.effective.has_ended(period) {
            return Ok(None);
        }
        for above in &self.rows {
            // A row is preempted only from above, so this climb ends at the nation.
            if above.preempts(row) && self.status_at(above, period)? == Some(LawStatus::InForce) {
                return Ok(Some(LawStatus::Preempted { by: above.id()? }));
            }
        }
        Ok(Some(if row.effective.has_begun(period) {
            LawStatus::InForce
        } else {
            LawStatus::Pending
        }))
    }

    /// The floor on `scope` in `jurisdiction` in `period`: floors on one scope compose by the
    /// higher (design D.4). It reads the register's rows of that scope that are in force in the
    /// jurisdiction or a jurisdiction above it. Of two equal floors the first in the register's
    /// order is named. None where no floor is in force.
    ///
    /// # Errors
    ///
    /// `InvalidJurisdiction`, and the refusals of [`LawRow::validate`] for a row of the register.
    pub fn floor_at(
        &self,
        scope: LawScope,
        jurisdiction: LawJurisdiction,
        period: u64,
    ) -> Result<Option<FloorInForce>, GovernmentError> {
        jurisdiction.validate()?;
        let mut highest: Option<(i128, &LawRow)> = None;
        for row in &self.rows {
            let reaches =
                row.jurisdiction == jurisdiction || row.jurisdiction.is_above(jurisdiction);
            if row.scope != scope || !reaches {
                continue;
            }
            let Some(rate) = row.floor_at(period) else {
                continue;
            };
            if self.status_at(row, period)? != Some(LawStatus::InForce) {
                continue;
            }
            if highest.is_none_or(|(standing, _)| rate > standing) {
                highest = Some((rate, row));
            }
        }
        let Some((hourly_micros, row)) = highest else {
            return Ok(None);
        };
        Ok(Some(FloorInForce {
            hourly_micros,
            row: row.id()?,
        }))
    }

    /// What one unit of relief pays a period in `jurisdiction` in `period`: the highest of the
    /// register's county relief rows of that jurisdiction in force then, as two floors on one
    /// scope compose (design D.4). None where no row of county relief is in force.
    ///
    /// # Errors
    ///
    /// `InvalidJurisdiction`, and the refusals of [`LawRow::validate`] for a row of the register.
    pub fn relief_unit_at(
        &self,
        jurisdiction: LawJurisdiction,
        period: u64,
    ) -> Result<Option<i128>, GovernmentError> {
        jurisdiction.validate()?;
        let mut highest: Option<i128> = None;
        for row in &self.rows {
            if row.jurisdiction != jurisdiction {
                continue;
            }
            let Some(price) = row.relief_unit_at(period) else {
                continue;
            };
            if self.status_at(row, period)? == Some(LawStatus::InForce) {
                highest = highest.max(Some(price));
            }
        }
        Ok(highest)
    }
}

/// The canonical bytes of `value` under `domain`: the domain, a zero byte and JSON.
pub(super) fn canonical<T: Serialize>(
    domain: &[u8],
    value: &T,
) -> Result<Vec<u8>, GovernmentError> {
    let mut bytes = domain.to_vec();
    bytes.push(0);
    serde_json::to_writer(&mut bytes, value).map_err(|_| GovernmentError::Codec)?;
    if bytes.len() > MAX_BYTES {
        return Err(GovernmentError::SizeLimit);
    }
    Ok(bytes)
}

/// Reads a value from its canonical bytes under `domain`, and from no other bytes.
pub(super) fn decode<T: Serialize + DeserializeOwned>(
    domain: &[u8],
    bytes: &[u8],
) -> Result<T, GovernmentError> {
    if bytes.len() > MAX_BYTES {
        return Err(GovernmentError::SizeLimit);
    }
    let payload = bytes
        .strip_prefix(domain)
        .and_then(|rest| rest.strip_prefix(&[0]))
        .ok_or(GovernmentError::Codec)?;
    let value: T = serde_json::from_slice(payload).map_err(|_| GovernmentError::Codec)?;
    if canonical(domain, &value)? != bytes {
        return Err(GovernmentError::NonCanonical);
    }
    Ok(value)
}

/// The canonical bytes of a validated row.
///
/// # Errors
///
/// The refusals of [`LawRow::validate`], `Codec` and `SizeLimit`.
pub fn encode_law_row(row: &LawRow) -> Result<Vec<u8>, GovernmentError> {
    row.validate()?;
    canonical(ROW_DOMAIN, row)
}

/// Reads a row from its canonical bytes.
///
/// # Errors
///
/// `SizeLimit`, `Codec` for another domain, malformed JSON or a lever off the list,
/// `NonCanonical` for bytes that are not the canonical form, and the refusals of
/// [`LawRow::validate`].
pub fn decode_law_row(bytes: &[u8]) -> Result<LawRow, GovernmentError> {
    let row: LawRow = decode(ROW_DOMAIN, bytes)?;
    row.validate()?;
    Ok(row)
}

/// The canonical bytes of a validated register.
///
/// # Errors
///
/// The refusals of [`LawRegister::validate`], `Codec` and `SizeLimit`.
pub fn encode_law_register(register: &LawRegister) -> Result<Vec<u8>, GovernmentError> {
    register.validate()?;
    canonical(REGISTER_DOMAIN, register)
}

/// Reads a register from its canonical bytes.
///
/// # Errors
///
/// `SizeLimit`, `Codec` for another domain, malformed JSON or a lever off the list,
/// `NonCanonical` for bytes that are not the canonical form, and the refusals of
/// [`LawRegister::validate`].
pub fn decode_law_register(bytes: &[u8]) -> Result<LawRegister, GovernmentError> {
    let register: LawRegister = decode(REGISTER_DOMAIN, bytes)?;
    register.validate()?;
    Ok(register)
}

fn michigan_row(lever: Lever, value: LawValue, from: u64, source: &str) -> LawRow {
    LawRow {
        jurisdiction: LawJurisdiction::State(MICHIGAN),
        lever,
        scope: lever.scope(),
        value,
        band: None,
        effective: LawEffective { from, until: None },
        enacting_act: EnactingAct::Observed(source.to_owned()),
    }
}

/// Michigan's minimum wage row. Observed (2025 PA 1, Senate Bill 8): $12.48, $13.73 and $15.00
/// an hour from periods 2, 14 and 27. The economy does not read the row yet.
#[must_use]
pub fn michigan_minimum_wage_row() -> LawRow {
    michigan_row(
        Lever::MinimumWage,
        LawValue::Floor(MICHIGAN_MINIMUM_WAGE_STEPS.to_vec()),
        MICHIGAN_MINIMUM_WAGE_STEPS[0].from_period,
        "2025 PA 1 (Senate Bill 8)",
    )
}

/// The federal minimum wage row. Observed (29 U.S.C. 206(a)(1)(C), the Fair Minimum Wage Act of
/// 2007): $7.25 an hour, "beginning 24 months after that 60th day" after 25 May 2007, that is
/// from 24 July 2009 (U.S. Department of Labor, Wage and Hour Division). The rate is older than
/// the game, so the row is law from period 1. The economy does not read the row yet.
#[must_use]
pub fn federal_minimum_wage_row() -> LawRow {
    LawRow {
        jurisdiction: LawJurisdiction::Nation,
        lever: Lever::MinimumWage,
        scope: Lever::MinimumWage.scope(),
        value: LawValue::Floor(vec![FEDERAL_MINIMUM_WAGE_STEP]),
        band: None,
        effective: LawEffective {
            from: OPENING_PERIOD,
            until: None,
        },
        enacting_act: EnactingAct::Observed("29 U.S.C. 206(a)(1)(C)".to_owned()),
    }
}

/// Michigan's ban on local rules over labour. Observed (2015 PA 105, the Local Government Labor
/// Regulatory Limitation Act): a local governmental body may not require an employer to pay more
/// than the state minimum wage (MCL 123.1385). The act's "employer" excludes a local governmental
/// body (MCL 123.1383), so a county's floor for its own workers is a different lever and is not
/// named. The act also closes strikes and the means of organizing (123.1387) and hours and
/// scheduling (123.1389) to a local body; those are no levers of the list, so no such row can be
/// written and the row has nothing to name for them.
#[must_use]
pub fn michigan_local_labour_preemption_row() -> LawRow {
    michigan_row(
        Lever::LocalLabourPreemption,
        LawValue::Preempts(vec![Lever::PrivatePayFloor]),
        OPENING_PERIOD,
        "2015 PA 105, MCL 123.1385",
    )
}

/// Michigan's ban on strikes by public employees. Observed (1947 PA 336): "A public employee
/// shall not strike" (MCL 423.202). Nothing reads the row yet.
#[must_use]
pub fn michigan_public_strike_ban_row() -> LawRow {
    michigan_row(
        Lever::PublicStrikeBan,
        LawValue::Prohibition,
        OPENING_PERIOD,
        "1947 PA 336, MCL 423.202",
    )
}

/// A rule of Michigan's election law (design D.2). It is no lever: no body of the slice can write
/// it, so no bill can carry it, and the count and the filings read it as a rule. The road to change
/// one is the Legislature, closed as a road to Michigan's law is (design D.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(into = "String")]
pub enum ElectionRule {
    /// County commissioners are nominated and elected by partisan elections (MCL 46.411).
    PartisanOffice,
    /// A voter votes on one party's ticket in a primary; a ballot voted on two is void (MCL
    /// 168.576). The count gives each household one primary at most.
    OnePartysTicketInAPrimary,
    /// A person on one party's primary ballot is not another party's candidate at that election
    /// (MCL 168.695). The slice applies it to the organization that names the person: it stands
    /// once for a seat in a cycle.
    OneLineAtOneElection,
    /// A new party qualifies only statewide, by a petition of 1 per cent of the last vote for
    /// governor with 100 signers in each of half the congressional districts (MCL 168.685). An
    /// organization of one county cannot meet it, so the road of a new party is closed.
    NewPartyOnlyStatewide,
}

impl ElectionRule {
    /// Every rule, in the list's order.
    pub const ALL: [Self; 4] = [
        Self::PartisanOffice,
        Self::OnePartysTicketInAPrimary,
        Self::OneLineAtOneElection,
        Self::NewPartyOnlyStatewide,
    ];

    /// The rule's one name in bytes.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::PartisanOffice => "partisan_office",
            Self::OnePartysTicketInAPrimary => "one_partys_ticket_in_a_primary",
            Self::OneLineAtOneElection => "one_line_at_one_election",
            Self::NewPartyOnlyStatewide => "new_party_only_statewide",
        }
    }

    /// Whether a body of the game can write the rule: none can. It is read, never enacted.
    #[must_use]
    pub const fn is_written_by_a_body(self) -> bool {
        false
    }

    const fn source(self) -> &'static str {
        match self {
            Self::PartisanOffice => {
                "MCL 46.411: county commissioners are nominated and elected by partisan elections"
            }
            Self::OnePartysTicketInAPrimary => {
                "MCL 168.576: a voter votes on one party's ticket in a primary; a ballot voted on \
                 two is void"
            }
            Self::OneLineAtOneElection => {
                "MCL 168.695: a person on one party's primary ballot is not another party's \
                 candidate at that election"
            }
            Self::NewPartyOnlyStatewide => {
                "MCL 168.685: a new party qualifies statewide only, by a petition of 1 per cent of \
                 the last vote for governor with 100 signers in each of half the congressional \
                 districts"
            }
        }
    }
}

impl From<ElectionRule> for String {
    fn from(rule: ElectionRule) -> Self {
        rule.slug().to_owned()
    }
}

/// An Observed row of election law: the jurisdiction that owns it, its rule and its source. It has
/// no public constructor: the rows are [`michigan_election_law_rows`], and no act of the game
/// writes one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ElectionLawRow {
    jurisdiction: LawJurisdiction,
    rule: ElectionRule,
    source: &'static str,
}

impl ElectionLawRow {
    /// The government that owns the row.
    #[must_use]
    pub const fn jurisdiction(&self) -> LawJurisdiction {
        self.jurisdiction
    }

    /// The rule.
    #[must_use]
    pub const fn rule(&self) -> ElectionRule {
        self.rule
    }

    /// The act the row is read from.
    #[must_use]
    pub const fn source(&self) -> &'static str {
        self.source
    }
}

/// Michigan's election law as the slice reads it, Observed, in the list's order: partisan office
/// (MCL 46.411), one party's ticket in a primary (MCL 168.576), one party's line at one election
/// (MCL 168.695), and a new party only statewide (MCL 168.685).
#[must_use]
pub fn michigan_election_law_rows() -> Vec<ElectionLawRow> {
    ElectionRule::ALL
        .into_iter()
        .map(|rule| ElectionLawRow {
            jurisdiction: LawJurisdiction::State(MICHIGAN),
            rule,
            source: rule.source(),
        })
        .collect()
}

/// The road of a new party, closed, and the row that closes it (design B.9.2): an organization of
/// one county cannot meet a statewide petition.
#[must_use]
pub const fn new_party_road_closed_by() -> ElectionRule {
    ElectionRule::NewPartyOnlyStatewide
}
