//! The book of the fight between periods, and its three steps: `open` at the world's opening, `decide` before a
//! period's close, `close` after it. Part One's first task gives no order yet.

use crate::doubled::world::World;
use crate::fight::organization::{Line, Organization, OrganizationId, OrganizationStanding};
use crate::fight::payments::PaymentRecord;
use crate::fight::world::{self, Employers, Fight};
use crate::ids::OrganizationSlot;
use crate::runner::result::PeriodResult;
use crate::{Household, WorldError};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    self as engine, AccountId, AdjustmentRule, MaterialCircuitState, PeriodOrderError,
    PeriodOrders, PoolMembers,
};
use std::error::Error;
use std::fmt::{Display, Formatter, Result as FmtResult};

/// What the fight did in one period. Part One's later tasks add, in this order of fields: `decisions` after
/// `orders_digest` (Task 8), `employers`, `offered`, `stoppages` after `payments` (Task 8), `measures`, `news`
/// before `organizations` (Task 6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeriodFight {
    /// The orders the period closed with.
    pub orders: PeriodOrders,
    /// `period_orders_digest` of `orders`.
    pub orders_digest: [u8; 32],
    /// The payments to and from funds, each with its kind.
    pub payments: Vec<PaymentRecord>,
    /// Every organization account the world opened, with its cash at the close.
    pub organizations: Vec<(Organization, Currency)>,
}

/// What the runner keeps of the fight between periods; it is not engine state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FightBook {
    organizations: Vec<Organization>,
    rule: Employers,
}

/// A refusal of the fight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FightError {
    /// A sum or product overflowed.
    Arithmetic,
    /// A household the world does not hold.
    UnknownHousehold(Household),
    /// A receipt that should be there is not.
    NoReceipt(String),
    /// Every account kept for founding is in use.
    AccountsFull,
    /// The engine refused the orders.
    Order(PeriodOrderError),
}

impl Display for FightError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Arithmetic => write!(f, "a sum or product of the pay fight overflowed"),
            Self::UnknownHousehold(household) => write!(
                f,
                "the pay fight met a household the world does not hold: {}",
                household.label()
            ),
            Self::NoReceipt(what) => write!(f, "the pay fight found no receipt of {what}"),
            Self::AccountsFull => write!(f, "every account kept for founding is in use"),
            Self::Order(error) => write!(f, "{error}"),
        }
    }
}

impl Error for FightError {}

impl From<PeriodOrderError> for FightError {
    fn from(error: PeriodOrderError) -> Self {
        Self::Order(error)
    }
}

/// What `decide` reads of the runner.
#[expect(dead_code, reason = "Task 8's weighings read these fields")]
pub(crate) struct DecideView<'a> {
    pub(crate) world: &'a World,
    pub(crate) period: u64,
    pub(crate) state: &'a MaterialCircuitState,
    pub(crate) members: &'a [PoolMembers],
    pub(crate) last: Option<&'a PeriodResult>,
    pub(crate) history: &'a [PeriodResult],
}

/// What `close` reads: `result` is the closed period's, built before step 1 with `fight: None`; `history` the
/// periods before it; `state` the next state.
#[expect(dead_code, reason = "Task 8's weighings read these fields")]
pub(crate) struct ClosedView<'a> {
    pub(crate) period: u64,
    pub(crate) result: &'a PeriodResult,
    pub(crate) history: &'a [PeriodResult],
    pub(crate) state: &'a MaterialCircuitState,
}

/// What `decide` hands the close. Task 8 adds `decisions: Vec<HouseholdDecision>` after `orders`.
pub(crate) struct Decided {
    pub(crate) book: FightBook,
    pub(crate) orders: PeriodOrders,
    pub(crate) payments: Vec<PaymentRecord>,
}

/// The book of a world at its opening: `None` for a world that does not ask.
///
/// # Errors
/// `WorldError::FightNeedsSeekers` unless the world's rules hold `SeekingInPlace`; `TooManyOrganizations`.
pub(crate) fn open(world: &World) -> Result<Option<FightBook>, WorldError> {
    let Fight::Asked(asked) = &world.fight else {
        return Ok(None);
    };
    if !world.rules.contains(&AdjustmentRule::SeekingInPlace) {
        return Err(WorldError::FightNeedsSeekers);
    }
    let mut organizations = Vec::new();
    for (index, (account, _)) in world::organization_accounts(world)?.into_iter().enumerate() {
        let slot = OrganizationSlot::new(index)?;
        let id = OrganizationId(
            u8::try_from(slot.index()).map_err(|_| WorldError::TooManyOrganizations)?,
        );
        organizations.push(match asked.organizations.get(index) {
            Some(opening) => Organization {
                id,
                account,
                line: opening.line,
                members: opening.members.clone(),
                standing: OrganizationStanding::Alive { since: 1 },
            },
            None => Organization {
                id,
                account,
                line: Line::Founded,
                members: Vec::new(),
                standing: OrganizationStanding::Kept,
            },
        });
    }
    Ok(Some(FightBook {
        organizations,
        rule: asked.employers,
    }))
}

/// The orders of a period. Part One's first task gives none.
#[expect(
    clippy::unnecessary_wraps,
    reason = "Task 8's weighings refuse with FightError; the runner's call keeps its shape"
)]
pub(crate) fn decide(book: &FightBook, view: &DecideView<'_>) -> Result<Decided, FightError> {
    Ok(Decided {
        book: book.clone(),
        orders: PeriodOrders::none(view.period),
        payments: Vec::new(),
    })
}

/// The record of a closed period and the book after it.
///
/// # Errors
/// `FightError::Order` when the digest of the orders is refused; `NoReceipt` for an account missing from the
/// closing cash.
pub(crate) fn close(
    decided: Decided,
    closed: &ClosedView<'_>,
) -> Result<(FightBook, PeriodFight), FightError> {
    let orders_digest = engine::period_orders_digest(&decided.orders)?;
    let mut organizations = Vec::new();
    for organization in &decided.book.organizations {
        let cash = closed
            .result
            .closing
            .cash
            .iter()
            .find(|(id, _)| *id == AccountId::Organization(organization.account))
            .map(|(_, cash)| *cash)
            .ok_or_else(|| FightError::NoReceipt("an organization's cash".to_owned()))?;
        organizations.push((organization.clone(), cash));
    }
    let fought = PeriodFight {
        orders: decided.orders,
        orders_digest,
        payments: decided.payments,
        organizations,
    };
    Ok((decided.book, fought))
}
