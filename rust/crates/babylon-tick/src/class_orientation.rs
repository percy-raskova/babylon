//! The class orientation (ledger 1.2, "how classes orient"): each period, where each household of
//! the class hypergraph survives, going along with the order or with the movement.
//!
//! A household goes along when going along clears: this period it went without no need and no
//! service. Revolution would strip what the order pays it beyond its own labour (its rent share:
//! the share of its wages that commands hours beyond the hours it gave, ADR322 H1 and H4, and its
//! ownership distributions) and what the State pays it (public programs and transfers, so a reform
//! the State delivers counts for going along). Revolution clears only for a household with an edge
//! to the movement (a member on the organization's roster), only once the organization has come
//! through a City PD action (its first engagement the State failed and the county did not read the
//! State's way), and only where the movement's provision, discounted by the share of the movement
//! that survives repression (q = min(1, O ÷ R): the hours its members gave last period over the
//! paid hours the forces spent against it then, the Director's "Keep O÷R"), covers what the household would lose and what it went
//! without. Every amount is the period's own exact money; there is no rate, no curve and no draw.
//!
//! A household is a pool of persons. Its persons who went without are the largest share of any one
//! need or service that went unmet, of its persons in each relation: the fewest it could be, if the
//! same persons went without everything. They land where going without leaves them, and the rest
//! where going along does. Each part lands on one corner: revolutionary where revolution clears
//! and going along does not, or where both clear and the provision is more than what it would lose
//! (ties go liberal);
//! stranded where nothing clears (the Warsaw case: it revolts with no proven way out); fascist
//! where it goes along and its rent share fell this period, or it was fascist and its rent share
//! still covers it (it spends less beyond its needs than its rent share, so it goes along only with
//! its rent); liberal otherwise. A fascist household turns revolutionary only once its rent share
//! no longer covers it (the old f to r gate). A class's shares are its persons by corner,
//! which the class reading already writes; the spread across households is the S-curve.
//!
//! A raise an organization's strike won (the Director's ruling of 2026-12-17 on trade-union
//! strikes) is a concession: a trade-union win raises the winners' odds of surviving by going along,
//! so the rise on every hour paid at the won workplace, member or not (PF11), counts on the order's
//! side while the contract covers the period, and is taken out of what the household bought beyond
//! its needs, since the comforts it buys are the order's. The part of it the rent share already
//! counts is not counted twice. Where the line's raise counts is one switch, [`credit_of`].
//! Members' struck hours under an anti-imperialist call count in O as hours given to the
//! organization; a trade-union call's do not. The orientation moves only through these amounts:
//! no corner is written by a strike.
//!
//! The step runs after the class reading, only where the graph carries the class layer, and writes
//! the corner and the rent share alike on each of a household's memberships through the observed
//! write log.

use crate::class_reading::{self, ClassReadingError, HouseholdStake};
use crate::material_staffing::{
    self, MaterialStaffingError, StaffingComposition, StaffingEffectContext,
};
use crate::material_world::CityPdRegister;
use babylon_bsl::causal_contract::{
    self, AuditReceipt, ContractError, EvidenceClass, RuleContract, RuleRole,
};
use babylon_bsl::evaluator::{EvalCode, EvalError};
use babylon_bsl::structural_verbs::{
    EffectExecutor, PendingWrite, UpdateOp, WriteOperand, WriteTarget,
};
use babylon_bsl::write_log::CollectingWriteLog;
use babylon_graph::substrate::{GraphError, GraphSubstrate, HyperedgeId, NodeId};
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    CommonHarvestReceipt, FinalDemandPrincipal, FinalDemandPrincipalId, GoodId,
    HouseholdConsumptionReceipt, HouseholdDemandReceipt, HouseholdServiceReceipt,
    HouseholdTierReceipt, LaborCompensation, MarketClearingReceipt, MarketMoment,
    MemberLaborUseReceipt, PublicProgramReceipt, SiteId, UnitId, WithheldReceipt,
};
use babylon_practice_contract::{
    CityPdOutcome, EngagementInformant, EngagementSanctuary, ForceKind, OrganizationBook,
    OrganizationMemberId, OrganizerPeriodJournal, OrganizerState, StateForces, StrikeLine,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;

/// The native composition's governed rule identity.
pub const CLASS_ORIENTATION_ID: &str = "class/orientation";

const CLASS: &str = "CLASS";
const CORNER: &str = "class/corner";
const CORNER_WITHOUT: &str = "class/corner-without";
const WITHOUT: &str = "class/without";
const PERSONS: &str = "class/persons";
const RENT_SHARE: &str = "class/rent-share";

/// The sums each class body carries of what its households weighed this period, in micro-units
/// (the class screen's survival panel), each beside the field that keeps the period before's.
/// The before-field is written only where the period before wrote its own.
const BODY_MONEY: [(&str, Option<&str>); 6] = [
    (
        "class-body/rent-share",
        Some("class-body/rent-share-before"),
    ),
    (
        "class-body/social-wage",
        Some("class-body/social-wage-before"),
    ),
    ("class-body/won-raise", Some("class-body/won-raise-before")),
    ("class-body/won-raise-in-rent", None),
    ("class-body/comforts", Some("class-body/comforts-before")),
    (
        "class-body/strike-pay",
        Some("class-body/strike-pay-before"),
    ),
];
/// The movement as the period opened, the same on every body: whether there is one and its
/// provision is proven, and O and R in hours.
const BODY_MOVEMENT: &str = "class-body/movement";
const BODY_HOURS: [(&str, &str); 2] = [
    (
        "class-body/movement-hours",
        "class-body/movement-hours-before",
    ),
    (
        "class-body/repression-hours",
        "class-body/repression-hours-before",
    ),
];

/// Where a household survives this period.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Corner {
    /// The step has not yet read the household.
    Unread,
    /// It goes along and its rent is not threatened.
    Liberal,
    /// It survives with the movement.
    Revolutionary,
    /// It goes along and its rent is threatened.
    Fascist,
    /// It went without and no proven provision covers it.
    Stranded,
}

impl Corner {
    /// The code `class/corner` stores.
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::Unread => 0,
            Self::Liberal => 1,
            Self::Revolutionary => 2,
            Self::Fascist => 3,
            Self::Stranded => 4,
        }
    }

    /// The corner a stored code names, if any.
    #[must_use]
    pub const fn from_code(code: u8) -> Option<Self> {
        Some(match code {
            0 => Self::Unread,
            1 => Self::Liberal,
            2 => Self::Revolutionary,
            3 => Self::Fascist,
            4 => Self::Stranded,
            _ => return None,
        })
    }
}

/// Which side of the comparison a won raise counts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Credit {
    /// The order pays it: it raises the household's odds of surviving by going along.
    Order,
    /// The movement's own organs won and keep it: it counts with what the movement provides.
    Movement,
}

/// Where a raise won on `line` counts (the Director's ruling of 2026-12-17 on trade-union strikes).
/// Every raise counts with the order, whichever line called the strike: imperial rent pays it either
/// way. The anti-imperialist line earns organization hours instead (`struck_hours_count`), not a
/// different raise. The Director, 2026-12-18, on a raise won by an anti-imperialist strike: "Yes,
/// acquiescence".
#[must_use]
pub const fn credit_of(line: StrikeLine) -> Option<Credit> {
    match line {
        StrikeLine::TradeUnion | StrikeLine::AntiImperialist => Some(Credit::Order),
    }
}

/// Whether members' struck hours under a call put on `line` count in O as hours given to the
/// organization (Q8 b): an anti-imperialist strike pays in organization hours, a trade-union
/// strike does not. A call under no line counts none.
#[must_use]
pub const fn struck_hours_count(line: Option<StrikeLine>) -> bool {
    matches!(line, Some(StrikeLine::AntiImperialist))
}

/// A raise an organization won (PF11): the rise of an hour at a workplace and unit, from the
/// contract's first period to its last, and the side it counts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Concession {
    pub site_id: SiteId,
    pub unit_id: UnitId,
    pub from_period: u64,
    pub last_period: u64,
    /// The rise of an hour, in micro-units.
    pub rise_micros_per_hour: u128,
    pub credit: Credit,
}

impl Concession {
    /// The concessions of `book`'s contracts, in its order: each contract won on a line that
    /// counts somewhere. A contract won under no line counts on neither side.
    #[must_use]
    pub fn of_book(book: &OrganizationBook) -> Vec<Self> {
        book.contracts
            .iter()
            .filter_map(|contract| {
                let credit = credit_of(contract.line?)?;
                let rise = u128::try_from(contract.rise_micros_per_hour).ok()?;
                Some(Self {
                    site_id: SiteId::from_bytes(contract.site_id),
                    unit_id: UnitId::from_bytes(contract.unit_id),
                    from_period: contract.from_period,
                    last_period: contract.last_period,
                    rise_micros_per_hour: rise,
                    credit,
                })
            })
            .collect()
    }

    /// Whether the won rate is paid in `period`: the contract covers it, so the employer may not
    /// cut (PF11). A renewed contract covers its new term.
    #[must_use]
    pub const fn covers(&self, period: u64) -> bool {
        self.from_period <= period && period <= self.last_period
    }
}

/// The hours of one workplace's part in the movement's fight with the forces, in one period.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorkplaceHours {
    /// What the members who work there gave: their contacts there and their struck hours.
    pub given: u64,
    /// What a force spent on detaining them.
    pub against: u64,
}

/// The movement as the period opened: who is on its roster, whether its provision is proven, the
/// hours its members gave and the paid hours the forces spent against it last period, and what
/// its fund brought each household then.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Movement {
    /// The households with a member on the roster.
    pub members: BTreeSet<FinalDemandPrincipalId>,
    /// Whether the organization has come through a City PD action.
    pub proven: bool,
    /// O: the hours the organization's members gave last period, their assigned work delivered
    /// and their contacts at their own workplaces.
    pub organization_hours: u64,
    /// R: the paid hours City PD and the forces above it spent against the organization last
    /// period, its completed visits and each detention begun then at its force's hours.
    pub repression_hours: u64,
    /// The part of both that belongs to one workplace, by workplace (ADR423). The organizer's own hours, those of a
    /// group on the roster whole and City PD's visits belong to the organization alone, so the parts add up to no
    /// more than the whole.
    pub workplaces: BTreeMap<SiteId, WorkplaceHours>,
    /// What the organization's fund paid each household's members last period, in micro-units.
    pub provision: BTreeMap<FinalDemandPrincipalId, u128>,
    /// The raises its strikes won, from its book's contracts.
    pub concessions: Vec<Concession>,
}

impl Movement {
    /// The share of the movement that survives repression, q = min(1, O ÷ R) (the Director's
    /// "Keep O÷R"), as an exact part over a whole: the whole of it where nothing was spent
    /// against it.
    #[must_use]
    pub fn survival(&self) -> (u64, u64) {
        if self.repression_hours == 0 {
            (1, 1)
        } else {
            (
                self.organization_hours.min(self.repression_hours),
                self.repression_hours,
            )
        }
    }

    /// The movement as `state` and its journal open the period, with the paid hours `city_pd`
    /// and `forces` spent against it; none without an organization book. `withheld` is the
    /// period's hours withheld by order: under a call standing as the period opened on the
    /// anti-imperialist line, its members' struck hours count in O (Q8 b).
    #[must_use]
    pub fn read(
        state: &OrganizerState,
        journal: Option<&OrganizerPeriodJournal>,
        city_pd: Option<&CityPdRegister>,
        forces: &StateForces,
        withheld: &[WithheldReceipt],
    ) -> Option<Self> {
        let book = state.organization.as_ref()?;
        let household = |id: OrganizationMemberId| {
            book.roster
                .member(id)
                .map(|member| FinalDemandPrincipalId::from_bytes(member.household))
        };
        let mut movement = Self {
            proven: state
                .engagement
                .as_ref()
                .is_some_and(|engagement| engagement.proven.is_some()),
            concessions: Concession::of_book(book),
            ..Self::default()
        };
        for member in book.roster.members() {
            movement
                .members
                .insert(FinalDemandPrincipalId::from_bytes(member.household));
        }
        if struck_hours_count(state.strike_call.and_then(|call| call.line)) {
            for row in withheld {
                if movement.members.contains(&row.payee) {
                    movement.organization_hours = movement
                        .organization_hours
                        .saturating_add(row.withheld_hours);
                    let there = movement.workplaces.entry(row.site_id).or_default();
                    there.given = there.given.saturating_add(row.withheld_hours);
                }
            }
        }
        if let Some(last) = journal.and_then(OrganizerPeriodJournal::latest) {
            if let Some(meeting) = &last.meeting {
                for row in &meeting.assigned_work {
                    movement.organization_hours = movement
                        .organization_hours
                        .saturating_add(row.delivered_hours);
                }
                for contacts in &meeting.member_contacts {
                    let given = contacts.hours_given().unwrap_or(u64::MAX);
                    movement.organization_hours = movement.organization_hours.saturating_add(given);
                    let site = SiteId::from_bytes(contacts.workplace.site_id);
                    let there = movement.workplaces.entry(site).or_default();
                    there.given = there.given.saturating_add(given);
                }
            }
            if let Some(pd) = city_pd {
                movement.repression_hours = visit_hours(pd, last.period);
                for (participant, hours) in detention_hours(pd, forces, last.period) {
                    movement.repression_hours = movement.repression_hours.saturating_add(hours);
                    let slice = book
                        .roster
                        .member(OrganizationMemberId::from_bytes(participant))
                        .and_then(|member| member.slice);
                    if let Some(slice) = slice {
                        let site = SiteId::from_bytes(slice.site_id);
                        let there = movement.workplaces.entry(site).or_default();
                        there.against = there.against.saturating_add(hours);
                    }
                }
            }
        }
        for row in &book.brought {
            if row.benefit.period != state.period || row.benefit.money_micros <= 0 {
                continue;
            }
            if let Some(principal) = household(row.member) {
                let paid = movement.provision.entry(principal).or_default();
                *paid = paid.saturating_add(row.benefit.money_micros.unsigned_abs());
            }
        }
        Some(movement)
    }
}

/// The paid hours of City PD's visits completed in `period`, at their attendance.
fn visit_hours(pd: &CityPdRegister, period: u64) -> u64 {
    pd.attempts
        .iter()
        .filter(|attempt| {
            attempt.receipt.resolve_period == period
                && attempt.receipt.outcome == CityPdOutcome::Completed
        })
        .fold(0_u64, |hours, attempt| {
            hours.saturating_add(attempt.receipt.attendance_hours)
        })
}

/// The paid hours that the forces above City PD spent in `period` on holding the organization's members: the State
/// Police's, and the federal force's.
#[must_use]
pub fn wider_force_hours(pd: &CityPdRegister, forces: &StateForces, period: u64) -> (u64, u64) {
    let mut hours = (0_u64, 0_u64);
    for (force, _, spent) in holdings(pd, forces, period) {
        match force {
            ForceKind::CityPd => {}
            ForceKind::StatePolice => hours.0 = hours.0.saturating_add(spent),
            ForceKind::Federal => hours.1 = hours.1.saturating_add(spent),
        }
    }
    hours
}

/// Each member a force began to hold in `period`, with the paid hours its force's detention act costs.
fn detention_hours<'a>(
    pd: &'a CityPdRegister,
    forces: &'a StateForces,
    period: u64,
) -> impl Iterator<Item = ([u8; 32], u64)> + 'a {
    holdings(pd, forces, period).map(|(_, participant, hours)| (participant, hours))
}

/// The same with the force that holds each.
fn holdings<'a>(
    pd: &'a CityPdRegister,
    forces: &'a StateForces,
    period: u64,
) -> impl Iterator<Item = (ForceKind, [u8; 32], u64)> + 'a {
    pd.detention.iter().flat_map(move |record| {
        record
            .held
            .iter()
            .filter(move |row| row.detention.from_period == period)
            .map(move |row| {
                let force = row.detention.force.unwrap_or(ForceKind::CityPd);
                let price = match force {
                    ForceKind::CityPd => Some(record.terms.price.hours),
                    ForceKind::StatePolice => forces
                        .state_police
                        .as_ref()
                        .and_then(|force| force.detention)
                        .map(|detention| detention.price.hours),
                    ForceKind::Federal => forces
                        .federal
                        .as_ref()
                        .and_then(|force| force.detention)
                        .map(|detention| detention.price.hours),
                };
                (
                    force,
                    row.detention.participant_id,
                    price.unwrap_or_default(),
                )
            })
    })
}

/// The receipt rows and readings the orientation needs, borrowed from one closed period.
#[derive(Clone, Copy, Debug)]
pub struct OrientationReceipts<'a> {
    /// Each household's stake in the order, from the period's class reading.
    pub stakes: &'a BTreeMap<NodeId, HouseholdStake>,
    pub consumption: &'a [HouseholdConsumptionReceipt],
    pub services: &'a [HouseholdServiceReceipt],
    pub demand: &'a [HouseholdDemandReceipt],
    /// The period's short markets: what each seller asked for a good before the shortage bid it up.
    pub markets: &'a [MarketClearingReceipt],
    pub tiers: &'a [HouseholdTierReceipt],
    pub programs: &'a [PublicProgramReceipt],
    /// What each household took of the food grown on common land.
    pub harvests: &'a [CommonHarvestReceipt],
    /// Each member's waged hours at each workplace, which a won raise is paid on.
    pub labor_use: &'a [MemberLaborUseReceipt],
    /// The movement as the period opened; none in a campaign without an organization.
    pub movement: Option<&'a Movement>,
    /// Where each final-demand principal lives: a household pool's county, which its Contact
    /// cards are dealt in (ADR368 and ADR369 as amended 2026-12-18).
    pub residents: &'a [FinalDemandPrincipal],
    /// Each group's households with no home, out of all its households, where the graph holds a place's homes
    /// (ADR430).
    pub unhoused: &'a BTreeMap<FinalDemandPrincipalId, (u64, u64)>,
}

/// Closed refusals of the class orientation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClassOrientationError {
    /// A field the orientation writes is undeclared.
    FieldDeclaration(&'static str),
    /// A household node did not resolve.
    Node(MaterialStaffingError),
    /// A class's body did not resolve.
    Body(ClassReadingError),
    Graph(GraphError),
    /// A `CLASS` hyperedge has a member that is not a household.
    Shape,
    /// A class member no household binding owns.
    UnknownHousehold(NodeId),
    /// A stored corner is no corner.
    Corner,
    /// A sum or product leaves its exact range, or a money amount is negative.
    Arithmetic,
    Effect {
        code: Option<EvalCode>,
        message: String,
    },
    Audit(ContractError),
}

impl std::fmt::Display for ClassOrientationError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "class orientation refused: {self:?}")
    }
}

impl std::error::Error for ClassOrientationError {}

impl From<EvalError> for ClassOrientationError {
    fn from(error: EvalError) -> Self {
        Self::Effect {
            code: error.code,
            message: error.message,
        }
    }
}

/// What one household shows this period, in micro-units.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Standing {
    /// It went without no need and no service.
    pub clears: bool,
    /// It went without a service, which no provision of money covers yet.
    pub short_of_service: bool,
    /// What it bought beyond its needs: comforts and luxuries.
    pub margin: u128,
    /// What its shortfall of goods costs to supply: each good at the least price a seller it faced
    /// posts, not at what a shortage bid it up to (ADR408); none where a good it went without has no
    /// price it faced.
    pub shortfall: Option<u128>,
    /// What the order pays it beyond its own labour.
    pub rent_share: u128,
    /// What the State pays it.
    pub social_wage: u128,
    /// The largest share of any one need or service that went unmet: unmet over required.
    pub without: Share,
    /// What a won raise the order pays it brought it this period, beyond what its rent share
    /// already counts.
    pub won_order: u128,
    /// What a won raise counted with the movement brought it this period.
    pub won_movement: u128,
    /// What the food it took from common land (ADR441) would have cost it at the least price a seller it faced posts.
    pub grown: u128,
}

/// A share of two measured quantities, kept as its parts; zero over one when nothing is unmet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Share {
    pub part: u128,
    pub whole: u128,
}

impl Default for Share {
    fn default() -> Self {
        Self { part: 0, whole: 1 }
    }
}

impl Share {
    /// The larger of two shares, compared exactly.
    fn max(self, other: Self) -> Result<Self, ClassOrientationError> {
        let mine = self
            .part
            .checked_mul(other.whole)
            .ok_or(ClassOrientationError::Arithmetic)?;
        let theirs = other
            .part
            .checked_mul(self.whole)
            .ok_or(ClassOrientationError::Arithmetic)?;
        Ok(if theirs > mine { other } else { self })
    }

    /// The whole persons of `persons` the share covers, rounded down.
    ///
    /// # Errors
    /// `Arithmetic` when the product leaves its exact range.
    pub fn of(self, persons: u64) -> Result<u64, ClassOrientationError> {
        let covered = u128::from(persons)
            .checked_mul(self.part)
            .ok_or(ClassOrientationError::Arithmetic)?
            / self.whole;
        u64::try_from(covered).map_err(|_| ClassOrientationError::Arithmetic)
    }
}

/// What one household weighed this period, in micro-units: the figures its class body sums for
/// the class screen, as [`orient`] compares them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Weighed {
    /// What the order pays it beyond its own labour.
    pub rent_share: u128,
    /// What the State paid it.
    pub social_wage: u128,
    /// The raise a won strike brought it that the order pays, whole.
    pub won_raise: u128,
    /// The part of that raise its rent share already counts: the share that commands hours
    /// beyond those it gave, paid out of imperial rent.
    pub won_in_rent: u128,
    /// What it bought beyond its needs.
    pub comforts: u128,
    /// What the movement gave it: what its fund paid its members, a raise counted with the movement, and the food
    /// its members grew on common land.
    pub strike_pay: u128,
}

impl Weighed {
    fn add(&mut self, other: &Self) -> Result<(), ClassOrientationError> {
        for (total, value) in [
            (&mut self.rent_share, other.rent_share),
            (&mut self.social_wage, other.social_wage),
            (&mut self.won_raise, other.won_raise),
            (&mut self.won_in_rent, other.won_in_rent),
            (&mut self.comforts, other.comforts),
            (&mut self.strike_pay, other.strike_pay),
        ] {
            *total = total
                .checked_add(value)
                .ok_or(ClassOrientationError::Arithmetic)?;
        }
        Ok(())
    }

    const fn money(&self) -> [u128; 6] {
        [
            self.rent_share,
            self.social_wage,
            self.won_raise,
            self.won_in_rent,
            self.comforts,
            self.strike_pay,
        ]
    }
}

/// The code `class-body/movement` stores: 0 with no organization, 1 while its provision is not
/// proven, 2 once it is.
#[must_use]
pub fn movement_code(movement: Option<&Movement>) -> u8 {
    match movement {
        None => 0,
        Some(movement) if !movement.proven => 1,
        Some(_) => 2,
    }
}

/// Where one household lands, from what it shows, whether it has an edge to the movement, the
/// movement as the period opened, and where it stood and what its rent share was last period.
///
/// # Errors
/// `Arithmetic` when a product leaves its exact range.
pub fn orient(
    standing: &Standing,
    principal: FinalDemandPrincipalId,
    movement: Option<&Movement>,
    before: Corner,
    rent_before: u128,
) -> Result<Corner, ClassOrientationError> {
    let mul = |a: u128, b: u64| {
        a.checked_mul(u128::from(b))
            .ok_or(ClassOrientationError::Arithmetic)
    };
    let add = |a: u128, b: u128| a.checked_add(b).ok_or(ClassOrientationError::Arithmetic);
    // The movement reaches its members, and whoever it feeds.
    let reach = movement.filter(|movement| {
        movement.proven && (movement.members.contains(&principal) || standing.grown > 0)
    });
    // What the movement's provision is worth, scaled by the share of it that survives repression:
    // the provision times O over R, kept exact by multiplying the other side by R.
    let revolution = match reach {
        None => None,
        Some(movement) => {
            let (survived, whole) = movement.survival();
            let provision = add(
                movement
                    .provision
                    .get(&principal)
                    .copied()
                    .unwrap_or_default(),
                add(standing.won_movement, standing.grown)?,
            )?;
            let offered = mul(provision, survived)?;
            let order = add(
                add(standing.rent_share, standing.social_wage)?,
                standing.won_order,
            )?;
            let clears = if standing.clears {
                add(mul(standing.margin, whole)?, offered)? >= mul(order, whole)?
            } else {
                match standing.shortfall.filter(|_| !standing.short_of_service) {
                    Some(shortfall) => offered >= mul(add(order, shortfall)?, whole)?,
                    None => false,
                }
            };
            Some((clears, offered > mul(order, whole)?))
        }
    };
    // Its rent share still covers it while going along clears only with its rent: it spends less
    // beyond its needs than its rent share, so losing the rent would cut into its needs.
    let held =
        before == Corner::Fascist && standing.clears && standing.margin < standing.rent_share;
    Ok(match revolution {
        Some((true, better)) if !held && (!standing.clears || better) => Corner::Revolutionary,
        _ if !standing.clears => Corner::Stranded,
        _ if standing.rent_share < rent_before || held => Corner::Fascist,
        _ => Corner::Liberal,
    })
}

/// The recorded writes and their audit receipts; both empty when the graph has no class layer.
#[derive(Debug, Default)]
pub struct ClassOrientationEffects {
    audit_receipts: Vec<AuditReceipt>,
    corners: BTreeMap<NodeId, (Corner, Corner)>,
    sanctuary: Vec<EngagementSanctuary>,
    informants: Vec<EngagementInformant>,
}

impl ClassOrientationEffects {
    #[must_use]
    pub fn audit_receipts(&self) -> &[AuditReceipt] {
        &self.audit_receipts
    }
    /// Move the audit receipts out for the tick's audit stream.
    #[must_use]
    pub fn into_audit_receipts(self) -> Vec<AuditReceipt> {
        self.audit_receipts
    }
    /// Each household's corners this period, by household node: where its persons who went along
    /// land, and where its persons who went without land.
    #[must_use]
    pub fn corners(&self) -> &BTreeMap<NodeId, (Corner, Corner)> {
        &self.corners
    }
    /// The household pools with persons at the revolutionary corner this period, each with the
    /// county it lives in, in household node order: the sanctuary the next period's Contact
    /// fights in that county deal (ADR368). A pool that lives in no county is not listed.
    #[must_use]
    pub fn sanctuary(&self) -> &[EngagementSanctuary] {
        &self.sanctuary
    }
    /// The household pools with persons who would inform for City PD this period, each with the
    /// county it lives in, in household node order: every person at the fascist corner and half
    /// of those at the liberal corner (ADR369 R3). The State deals them in that county's fights,
    /// only while it holds the informant. A pool that lives in no county is not listed.
    #[must_use]
    pub fn informants(&self) -> &[EngagementInformant] {
        &self.informants
    }
}

/// Every class household's demand principal, and its memberships in hyperedge order.
#[allow(
    clippy::type_complexity,
    reason = "two maps read in one pass over the class layer"
)]
fn households(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    composition: &StaffingComposition,
) -> Result<
    (
        BTreeMap<NodeId, FinalDemandPrincipalId>,
        BTreeMap<NodeId, Vec<HyperedgeId>>,
    ),
    ClassOrientationError,
> {
    let mut principals = BTreeMap::new();
    for row in composition.households() {
        let node = material_staffing::resolve_node(graph, context, row.subject(), "HOUSEHOLD")
            .map_err(ClassOrientationError::Node)?;
        principals.insert(node, row.principal());
    }
    let mut memberships: BTreeMap<NodeId, Vec<HyperedgeId>> = BTreeMap::new();
    for hyperedge in graph.hyperedges(CLASS) {
        for member in graph
            .members_of(hyperedge)
            .map_err(ClassOrientationError::Graph)?
        {
            if graph
                .node_type_of(member)
                .map_err(ClassOrientationError::Graph)?
                != "HOUSEHOLD"
            {
                return Err(ClassOrientationError::Shape);
            }
            memberships.entry(member).or_default().push(hyperedge);
        }
    }
    Ok((principals, memberships))
}

/// A membership's persons at `at`: those who went along where going along lands there, and those
/// who went without where going without does.
pub(crate) fn persons_at(
    at: Corner,
    persons: u64,
    went_without: u64,
    (along, without): (Corner, Corner),
) -> Result<u64, ClassOrientationError> {
    let went_along = persons
        .checked_sub(went_without)
        .ok_or(ClassOrientationError::Arithmetic)?;
    let mut count = 0_u64;
    for (corner, part) in [(along, went_along), (without, went_without)] {
        if corner == at {
            count = count
                .checked_add(part)
                .ok_or(ClassOrientationError::Arithmetic)?;
        }
    }
    Ok(count)
}

/// A membership's persons at the revolutionary corner (ADR368 R1).
pub(crate) fn standing_with_the_movement(
    persons: u64,
    went_without: u64,
    corners: (Corner, Corner),
) -> Result<u64, ClassOrientationError> {
    persons_at(Corner::Revolutionary, persons, went_without, corners)
}

/// A pool's persons who would inform for City PD (ADR369 R3): all of its persons at the fascist
/// corner and [`ENGAGEMENT_LIBERAL_INFORMANT_SHARE`] of those at the liberal corner, rounded down.
///
/// [`ENGAGEMENT_LIBERAL_INFORMANT_SHARE`]: babylon_practice_contract::ENGAGEMENT_LIBERAL_INFORMANT_SHARE
pub(crate) fn informing(fascist: u64, liberal: u64) -> Result<u64, ClassOrientationError> {
    let (numerator, denominator) = babylon_practice_contract::ENGAGEMENT_LIBERAL_INFORMANT_SHARE;
    let liberal = liberal
        .checked_mul(numerator)
        .and_then(|share| share.checked_div(denominator))
        .ok_or(ClassOrientationError::Arithmetic)?;
    fascist
        .checked_add(liberal)
        .ok_or(ClassOrientationError::Arithmetic)
}

/// One household pool's persons, counted across its memberships: all of them, and those at the
/// revolutionary, fascist and liberal corners.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct PoolCount {
    pub(crate) all: u64,
    pub(crate) revolutionary: u64,
    pub(crate) fascist: u64,
    pub(crate) liberal: u64,
}

impl PoolCount {
    /// Add one membership's `persons`, of whom `went_without` went without, landing at `corners`.
    pub(crate) fn add(
        &mut self,
        persons: u64,
        went_without: u64,
        corners: (Corner, Corner),
    ) -> Result<(), ClassOrientationError> {
        let add = |total: u64, part: u64| {
            total
                .checked_add(part)
                .ok_or(ClassOrientationError::Arithmetic)
        };
        self.all = add(self.all, persons)?;
        self.revolutionary = add(
            self.revolutionary,
            standing_with_the_movement(persons, went_without, corners)?,
        )?;
        self.fascist = add(
            self.fascist,
            persons_at(Corner::Fascist, persons, went_without, corners)?,
        )?;
        self.liberal = add(
            self.liberal,
            persons_at(Corner::Liberal, persons, went_without, corners)?,
        )?;
        Ok(())
    }

    /// The Contact cards of `principal`'s pool, dealt in the fights of the county it lives in, as
    /// `counties` records it: its sanctuary where some of it stands with the movement (ADR368),
    /// and its informants where some of it would inform (ADR369). A pool that lives in no county
    /// is at no fight's table, so it deals no card.
    fn deal(
        self,
        principal: FinalDemandPrincipalId,
        counties: &BTreeMap<FinalDemandPrincipalId, [u8; 5]>,
        sanctuary: &mut Vec<EngagementSanctuary>,
        informants: &mut Vec<EngagementInformant>,
    ) -> Result<(), ClassOrientationError> {
        let Some(county) = counties.get(&principal).copied() else {
            return Ok(());
        };
        let household = principal.as_bytes();
        if self.revolutionary > 0 {
            sanctuary.push(EngagementSanctuary {
                household,
                persons: self.revolutionary,
                of: self.all,
                county,
            });
        }
        let informers = informing(self.fascist, self.liberal)?;
        if informers > 0 {
            informants.push(EngagementInformant {
                household,
                persons: informers,
                of: self.all,
                county,
            });
        }
        Ok(())
    }
}

/// Queue one household's corners, persons without and rent share on each of its memberships, and
/// count its persons and those of them at each corner the Contact decks read. Returns the classes
/// the household has persons in, and that count.
fn membership_writes(
    graph: &impl GraphSubstrate,
    household: NodeId,
    hyperedges: &[HyperedgeId],
    (along, without): (Corner, Corner),
    standing: &Standing,
    rent: Currency,
    pending: &mut Vec<PendingWrite>,
) -> Result<(Vec<HyperedgeId>, PoolCount), ClassOrientationError> {
    let mut peopled = Vec::new();
    let mut count = PoolCount::default();
    for hyperedge in hyperedges {
        let persons = whole_persons(
            graph
                .membership_attribute(*hyperedge, household, PERSONS)
                .map_err(ClassOrientationError::Graph)?,
        )?;
        if persons > 0 {
            peopled.push(*hyperedge);
        }
        let without_persons = standing.without.of(persons)?;
        count.add(persons, without_persons, (along, without))?;
        #[allow(
            clippy::cast_precision_loss,
            reason = "a count of persons is far below 2^53, so it is exact as a real"
        )]
        let went_without = without_persons as f64;
        for (field, value) in [
            (CORNER, f64::from(along.code())),
            (CORNER_WITHOUT, f64::from(without.code())),
            (WITHOUT, went_without),
        ] {
            pending.push(PendingWrite {
                target: WriteTarget::Membership {
                    hyperedge: *hyperedge,
                    member: household,
                },
                field: field.to_owned(),
                op: UpdateOp::Set,
                operand: WriteOperand::Real(value),
            });
        }
        pending.push(PendingWrite {
            target: WriteTarget::Membership {
                hyperedge: *hyperedge,
                member: household,
            },
            field: RENT_SHARE.to_owned(),
            op: UpdateOp::Set,
            operand: WriteOperand::Currency(rent),
        });
    }
    Ok((peopled, count))
}

/// Queue a class body's sums of what its households weighed and the movement as the period
/// opened, each after the value the period before left there, where it left one.
fn body_writes(
    graph: &impl GraphSubstrate,
    body: NodeId,
    weighed: &Weighed,
    movement: Option<&Movement>,
    pending: &mut Vec<PendingWrite>,
) -> Result<(), ClassOrientationError> {
    let mut write = |field: &str, operand| {
        pending.push(PendingWrite {
            target: WriteTarget::Node(body),
            field: field.to_owned(),
            op: UpdateOp::Set,
            operand,
        });
    };
    for ((field, before), amount) in BODY_MONEY.into_iter().zip(weighed.money()) {
        if let (Some(before), Ok(last)) = (before, graph.node_attribute_currency(body, field)) {
            write(before, WriteOperand::Currency(last));
        }
        let amount = i128::try_from(amount).map_err(|_| ClassOrientationError::Arithmetic)?;
        write(
            field,
            WriteOperand::Currency(Currency::from_micro_units(amount)),
        );
    }
    let hours = movement.map_or([0, 0], |movement| {
        [movement.organization_hours, movement.repression_hours]
    });
    for ((field, before), hours) in BODY_HOURS.into_iter().zip(hours) {
        if let Ok(last) = graph.node_attribute(body, field) {
            write(before, WriteOperand::Real(last));
        }
        write(field, WriteOperand::Real(exact_real(hours)?));
    }
    write(
        BODY_MOVEMENT,
        WriteOperand::Real(f64::from(movement_code(movement))),
    );
    Ok(())
}

/// A count of hours as an exact real: below 2^53.
fn exact_real(value: u64) -> Result<f64, ClassOrientationError> {
    if value >= 1 << 53 {
        return Err(ClassOrientationError::Arithmetic);
    }
    #[allow(
        clippy::cast_precision_loss,
        reason = "checked above to be below 2^53, so the real holds it exactly"
    )]
    let real = value as f64;
    Ok(real)
}

/// The corner and the rent share a household's first class membership holds from the period
/// before.
fn stored_before(
    graph: &impl GraphSubstrate,
    first: HyperedgeId,
    household: NodeId,
) -> Result<(Corner, u128), ClassOrientationError> {
    let stored = graph
        .membership_attribute(first, household, CORNER)
        .map_err(ClassOrientationError::Graph)?;
    let before = whole(stored)
        .and_then(Corner::from_code)
        .ok_or(ClassOrientationError::Corner)?;
    let rent_before = u128::try_from(
        graph
            .membership_attribute_currency(first, household, RENT_SHARE)
            .map_err(ClassOrientationError::Graph)?
            .micro_units(),
    )
    .map_err(|_| ClassOrientationError::Arithmetic)?;
    Ok((before, rent_before))
}

/// Refuses a period whose types do not declare every field the orientation reads or writes.
fn declared(context: StaffingEffectContext<'_>) -> Result<(), ClassOrientationError> {
    let body_fields = BODY_MONEY
        .into_iter()
        .flat_map(|(field, before)| [Some(field), before])
        .chain(
            BODY_HOURS
                .into_iter()
                .flat_map(|(field, before)| [Some(field), Some(before)]),
        )
        .flatten()
        .chain([BODY_MOVEMENT]);
    for field in [CORNER, CORNER_WITHOUT, WITHOUT, RENT_SHARE]
        .into_iter()
        .chain(body_fields)
    {
        if !context.types.fields.contains_key(field) {
            return Err(ClassOrientationError::FieldDeclaration(field));
        }
    }
    Ok(())
}

/// What one household weighs, as its class body sums it: `standing` after its won raise was
/// cut to the part beyond the rent share, `won_raise` the whole raise it won.
fn weighed(
    standing: &Standing,
    won_raise: u128,
    movement: Option<&Movement>,
    principal: FinalDemandPrincipalId,
) -> Result<Weighed, ClassOrientationError> {
    Ok(Weighed {
        rent_share: standing.rent_share,
        social_wage: standing.social_wage,
        won_raise,
        won_in_rent: won_raise
            .checked_sub(standing.won_order)
            .ok_or(ClassOrientationError::Arithmetic)?,
        comforts: standing.margin,
        strike_pay: movement
            .and_then(|movement| movement.provision.get(&principal).copied())
            .unwrap_or_default()
            .checked_add(standing.won_movement)
            .and_then(|paid| paid.checked_add(standing.grown))
            .ok_or(ClassOrientationError::Arithmetic)?,
    })
}

/// Writes each class body: the sums over the households whose persons stand in the class, each
/// household whole, since a household weighs once for all its persons.
fn write_bodies(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    classes: &BTreeMap<HyperedgeId, Weighed>,
    movement: Option<&Movement>,
    pending: &mut Vec<PendingWrite>,
) -> Result<(), ClassOrientationError> {
    for hyperedge in graph.hyperedges(CLASS) {
        let body = class_reading::class_body(graph, context, hyperedge)
            .map_err(ClassOrientationError::Body)?;
        let weighed = classes.get(&hyperedge).copied().unwrap_or_default();
        body_writes(graph, body, &weighed, movement, pending)?;
    }
    Ok(())
}

/// A household put out of its home, with none it can pay for, goes without (ADR430). No provision of money
/// houses it, so it stands as one short of a service. `unhoused` is a group's households without a home, of all
/// its households.
fn go_without_a_home(
    standing: &mut Standing,
    unhoused: Option<&(u64, u64)>,
) -> Result<(), ClassOrientationError> {
    let Some((homeless, households)) = unhoused else {
        return Ok(());
    };
    let share = unmet_share(*homeless, (*households).max(1));
    if standing.without.max(share)? != standing.without {
        standing.without = share;
        standing.clears = false;
        standing.short_of_service = true;
    }
    Ok(())
}

/// Orient every household of the class hypergraph for one closed period.
///
/// # Errors
/// Refuses undeclared fields, unresolved nodes, a class member that is not a household, a stored
/// corner that is no corner, an amount out of its exact range, or a refused effect.
pub fn apply_class_orientation(
    graph: &mut impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    composition: &StaffingComposition,
    receipts: OrientationReceipts<'_>,
) -> Result<ClassOrientationEffects, ClassOrientationError> {
    if graph.hyperedges(CLASS).is_empty() {
        return Ok(ClassOrientationEffects::default());
    }
    declared(context)?;
    let (principals, memberships) = households(graph, context, composition)?;
    let standings = standings(&receipts)?;
    let counties = counties(receipts.residents);
    let mut corners = BTreeMap::new();
    let mut sanctuary = Vec::new();
    let mut informants = Vec::new();
    let mut pending = Vec::new();
    let mut classes: BTreeMap<HyperedgeId, Weighed> = BTreeMap::new();
    for (household, hyperedges) in &memberships {
        let Some(first) = hyperedges.first() else {
            continue;
        };
        let principal = principals
            .get(household)
            .copied()
            .ok_or(ClassOrientationError::UnknownHousehold(*household))?;
        let (before, rent_before) = stored_before(graph, *first, *household)?;
        let mut standing = standings.get(&principal).copied().unwrap_or(Standing {
            clears: true,
            ..Standing::default()
        });
        go_without_a_home(&mut standing, receipts.unhoused.get(&principal))?;
        let stake = receipts.stakes.get(household).copied().unwrap_or_default();
        standing.rent_share = rent_share(&stake)?;
        let won_raise = standing.won_order;
        standing.won_order = won_beyond_rent(won_raise, &stake)?;
        standing.social_wage = standing
            .social_wage
            .checked_add(u128::from(stake.transfers))
            .ok_or(ClassOrientationError::Arithmetic)?;
        let weighed = weighed(&standing, won_raise, receipts.movement, principal)?;
        // A pooled household's persons who went without are the largest share of any one need
        // unmet: the fewest it could be, if the same persons went without everything. They land
        // where going without leaves them; the rest of its persons where going along does.
        let along = orient(
            &Standing {
                clears: true,
                ..standing
            },
            principal,
            receipts.movement,
            before,
            rent_before,
        )?;
        let without = orient(
            &Standing {
                clears: false,
                ..standing
            },
            principal,
            receipts.movement,
            before,
            rent_before,
        )?;
        corners.insert(*household, (along, without));
        let rent = Currency::from_micro_units(
            i128::try_from(standing.rent_share).map_err(|_| ClassOrientationError::Arithmetic)?,
        );
        let (peopled, count) = membership_writes(
            graph,
            *household,
            hyperedges,
            (along, without),
            &standing,
            rent,
            &mut pending,
        )?;
        for class in peopled {
            classes.entry(class).or_default().add(&weighed)?;
        }
        count.deal(principal, &counties, &mut sanctuary, &mut informants)?;
    }
    write_bodies(graph, context, &classes, receipts.movement, &mut pending)?;
    let mut log = CollectingWriteLog::new();
    log.records
        .try_reserve_exact(pending.len())
        .map_err(|_| ClassOrientationError::Arithmetic)?;
    {
        let mut executor =
            EffectExecutor::observed(context.types, context.enums, CLASS_ORIENTATION_ID, &mut log);
        for write in &pending {
            executor.apply_pending_write(write, graph)?;
        }
    }
    let contract = RuleContract {
        rule_id: CLASS_ORIENTATION_ID.to_owned(),
        role: RuleRole::Mechanic,
        evidence: EvidenceClass::Derived,
    };
    let audit_receipts = causal_contract::reduce_audit_receipts(&contract, &[], &log.records)
        .map_err(ClassOrientationError::Audit)?;
    Ok(ClassOrientationEffects {
        audit_receipts,
        corners,
        sanctuary,
        informants,
    })
}

/// Each final-demand principal that lives in a county, with its five-digit FIPS code.
fn counties(residents: &[FinalDemandPrincipal]) -> BTreeMap<FinalDemandPrincipalId, [u8; 5]> {
    residents
        .iter()
        .filter_map(|resident| match resident.location {
            EconomicLocation::County(county) => Some((resident.id, county.geoid().as_bytes())),
            EconomicLocation::Foreign(_) | EconomicLocation::Dependency(_) => None,
        })
        .collect()
}

/// A membership's persons, a whole number.
fn whole_persons(value: f64) -> Result<u64, ClassOrientationError> {
    if value.fract() != 0.0 || !(0.0..=9.0e15).contains(&value) {
        return Err(ClassOrientationError::Arithmetic);
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "checked above to be a whole number in the exact range of a real"
    )]
    let persons = value as u64;
    Ok(persons)
}

/// A stored whole number as a byte, if it is one.
fn whole(value: f64) -> Option<u8> {
    (value.fract() == 0.0 && (0.0..=f64::from(u8::MAX)).contains(&value)).then(|| {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "checked above to be a whole number in the byte's range"
        )]
        let byte = value as u8;
        byte
    })
}

/// What the order pays a household beyond its own labour: the share of its wages that commands
/// hours beyond the hours it gave, and its ownership distributions.
///
/// # Errors
/// `Arithmetic` when a product leaves its exact range.
pub fn rent_share(stake: &HouseholdStake) -> Result<u128, ClassOrientationError> {
    let wage_share = if stake.commanded > stake.given {
        u128::from(stake.wages)
            .checked_mul(stake.commanded - stake.given)
            .ok_or(ClassOrientationError::Arithmetic)?
            / stake.commanded
    } else {
        0
    };
    wage_share
        .checked_add(u128::from(stake.distributions))
        .ok_or(ClassOrientationError::Arithmetic)
}

/// The part of a won raise `won` the order pays a household beyond what its rent share already
/// counts: the rent share holds the share of its wages, the raise among them, that commands hours
/// beyond those it gave, so that share of the raise is not counted twice.
///
/// # Errors
/// `Arithmetic` when a product leaves its exact range.
pub fn won_beyond_rent(won: u128, stake: &HouseholdStake) -> Result<u128, ClassOrientationError> {
    if stake.commanded <= stake.given {
        return Ok(won);
    }
    let in_rent = won
        .checked_mul(stake.commanded - stake.given)
        .ok_or(ClassOrientationError::Arithmetic)?
        / stake.commanded;
    Ok(won - in_rent)
}

/// The share of a need that went unmet; a need with nothing required counts whole.
fn unmet_share(unmet: u64, required: u64) -> Share {
    Share {
        part: u128::from(unmet),
        whole: u128::from(required.max(unmet).max(1)),
    }
}

fn micros(amount: Currency) -> Result<u128, ClassOrientationError> {
    u128::try_from(amount.micro_units()).map_err(|_| ClassOrientationError::Arithmetic)
}

/// The least price a seller posts each household, by good and unit.
pub(crate) type PostedPrices = BTreeMap<(FinalDemandPrincipalId, GoodId, UnitId), u128>;

/// The least price a seller each household faced posts for each good and unit. A short market's price
/// is what its buyers could pay, not what the good costs to bring them.
pub(crate) fn posted_prices(
    markets: &[MarketClearingReceipt],
    demand: &[HouseholdDemandReceipt],
) -> Result<PostedPrices, ClassOrientationError> {
    let posted: BTreeMap<_, _> = markets
        .iter()
        .filter(|row| row.moment == MarketMoment::HouseholdGoods)
        .map(|row| ((row.site_id, row.good_id, row.unit_id), row.quote_price))
        .collect();
    let mut prices = PostedPrices::new();
    for row in demand {
        let price = micros(
            posted
                .get(&(row.retailer_site_id, row.good_id, row.unit_id))
                .copied()
                .unwrap_or(row.unit_price),
        )?;
        prices
            .entry((row.principal_id, row.good_id, row.unit_id))
            .and_modify(|least| *least = (*least).min(price))
            .or_insert(price);
    }
    Ok(prices)
}

/// What each household with a receipt shows this period, but its rent share and transfers, which
/// the class reading's stakes carry.
fn standings(
    receipts: &OrientationReceipts<'_>,
) -> Result<BTreeMap<FinalDemandPrincipalId, Standing>, ClassOrientationError> {
    let mut standings: BTreeMap<FinalDemandPrincipalId, Standing> = BTreeMap::new();
    let mut entry = |principal| {
        standings.entry(principal).or_insert(Standing {
            clears: true,
            shortfall: Some(0),
            ..Standing::default()
        });
    };
    for row in receipts.consumption {
        entry(row.principal_id);
    }
    for row in receipts.services {
        entry(row.principal_id);
    }
    for row in receipts.tiers {
        entry(row.principal_id);
    }
    for row in receipts.programs {
        entry(row.recipient);
    }
    let prices = posted_prices(receipts.markets, receipts.demand)?;
    for row in receipts.consumption {
        if row.unmet_quantity == 0 {
            continue;
        }
        let standing = standings
            .get_mut(&row.principal_id)
            .ok_or(ClassOrientationError::Arithmetic)?;
        standing.clears = false;
        standing.without = standing
            .without
            .max(unmet_share(row.unmet_quantity, row.required_quantity))?;
        standing.shortfall = match (
            standing.shortfall,
            prices.get(&(row.principal_id, row.good_id, row.unit_id)),
        ) {
            (Some(total), Some(price)) => Some(
                price
                    .checked_mul(u128::from(row.unmet_quantity))
                    .and_then(|cost| cost.checked_add(total))
                    .ok_or(ClassOrientationError::Arithmetic)?,
            ),
            _ => None,
        };
    }
    for row in receipts.harvests {
        let key = (row.household, row.good_id, row.unit_id);
        let (Some(standing), Some(price)) = (standings.get_mut(&row.household), prices.get(&key))
        else {
            continue;
        };
        standing.grown = price
            .checked_mul(u128::from(row.quantity))
            .and_then(|worth| worth.checked_add(standing.grown))
            .ok_or(ClassOrientationError::Arithmetic)?;
    }
    for row in receipts.services {
        if row.unmet_quantity > 0 {
            let standing = standings
                .get_mut(&row.principal_id)
                .ok_or(ClassOrientationError::Arithmetic)?;
            standing.clears = false;
            standing.short_of_service = true;
            standing.without = standing
                .without
                .max(unmet_share(row.unmet_quantity, row.required_quantity))?;
        }
    }
    for row in receipts.tiers {
        let standing = standings
            .get_mut(&row.principal_id)
            .ok_or(ClassOrientationError::Arithmetic)?;
        standing.margin = standing
            .margin
            .checked_add(micros(row.bought_value)?)
            .ok_or(ClassOrientationError::Arithmetic)?;
    }
    for row in receipts.programs {
        let standing = standings
            .get_mut(&row.recipient)
            .ok_or(ClassOrientationError::Arithmetic)?;
        standing.social_wage = standing
            .social_wage
            .checked_add(micros(row.paid)?)
            .ok_or(ClassOrientationError::Arithmetic)?;
    }
    won_raises(receipts, &mut standings)?;
    Ok(standings)
}

/// Credit each household the raises won at the workplaces it was paid at this period: the rise on
/// every waged hour paid there while a concession covers the period, whoever it is (PF11), on the
/// concession's side, and taken out of what it bought beyond its needs.
fn won_raises(
    receipts: &OrientationReceipts<'_>,
    standings: &mut BTreeMap<FinalDemandPrincipalId, Standing>,
) -> Result<(), ClassOrientationError> {
    let Some(movement) = receipts.movement else {
        return Ok(());
    };
    for row in receipts.labor_use {
        if !matches!(row.compensation, LaborCompensation::Wage(_)) {
            continue;
        }
        for concession in &movement.concessions {
            if (concession.site_id, concession.unit_id) != (row.site_id, row.unit_id)
                || !concession.covers(row.period)
            {
                continue;
            }
            let paid = concession
                .rise_micros_per_hour
                .checked_mul(u128::from(row.attended_hours))
                .ok_or(ClassOrientationError::Arithmetic)?;
            let standing = standings.entry(row.payee).or_insert(Standing {
                clears: true,
                shortfall: Some(0),
                ..Standing::default()
            });
            let side = match concession.credit {
                Credit::Order => &mut standing.won_order,
                Credit::Movement => &mut standing.won_movement,
            };
            *side = side
                .checked_add(paid)
                .ok_or(ClassOrientationError::Arithmetic)?;
            standing.margin = standing.margin.saturating_sub(paid);
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "class_orientation_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "class_orientation_won_tests.rs"]
mod won_tests;
