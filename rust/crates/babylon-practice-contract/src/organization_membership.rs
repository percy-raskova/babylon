//! Recruitment and leaving by PF8 (PER-401): membership is each household's own decision.
//!
//! A household joins an organization that has invited it when what membership would bring it
//! within a year is more than a year of its dues. It leaves when a year of its dues is more than
//! what the organization has brought it within the last year, or when it takes work the
//! organization's people have stopped. What an organization brings a household is counted from
//! receipts only. A household with no pay owes no dues. No rule here writes a membership for a
//! household: [`apply_decisions`] only carries out the decisions the households made.
//!
//! This module is a pure value. The organizer's period resolution weighs each invitation and each
//! membership with these rules.
use std::collections::BTreeSet;
use std::fmt::{Display, Formatter, Result as FmtResult};

use babylon_kernel::clock::TICKS_PER_YEAR;
use serde::{Deserialize, Serialize};

use crate::{
    CausalEvent, EventCause, EventCost, EventId, EventKind, MemberRole, MemberSlice,
    OrganizationMember, OrganizationMemberId, OrganizationRoster, OrganizationRosterError,
};

/// The effect an outcome writes when a household joins.
pub const ORGANIZATION_MEMBER_JOINED: &str = "organization_member_joined";

/// The effect an outcome writes when a household leaves.
pub const ORGANIZATION_MEMBER_LEFT: &str = "organization_member_left";

/// Why a weighing or an application of decisions is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MembershipError {
    /// Dues, pay or a benefit is negative.
    NegativeMoney,
    /// The dues' share of pay is past `10_000` basis points.
    InvalidShare,
    /// A sum of money, a window bound or an ordinal overflowed.
    Overflow,
    /// A receipt or decision digest is zero.
    ZeroReceipt,
    /// One receipt is counted twice in one weighing.
    DuplicateReceipt,
    /// A household identity is zero.
    ZeroHousehold,
    /// Two decisions name one household, or one slice of it.
    DuplicateHousehold,
    /// A joining household is already a member.
    AlreadyMember,
    /// A leaving household is not a member.
    NotMember,
    /// The decision would remove the organizer, whose standing time is the organization's own.
    OrganizerCannotLeave,
    /// The roster refused the change.
    Roster(OrganizationRosterError),
}

impl Display for MembershipError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        write!(formatter, "organization membership: {self:?}")
    }
}

impl std::error::Error for MembershipError {}

/// The organization's dues (PF3; ADR348 R5): its share, in basis points, of a member household's
/// pay of a period net of the wage tax to come, as the close takes it when wages are paid.
///
/// Only a household with pay owes them (PF8: a household with no pay owes no dues).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u16", into = "u16")]
pub struct OrganizationDues(u16);

impl OrganizationDues {
    /// Capture the share; zero is an organization that takes no dues.
    ///
    /// # Errors
    ///
    /// `InvalidShare` for a share past `10_000` basis points.
    pub const fn try_new(share_bps: u16) -> Result<Self, MembershipError> {
        if share_bps > 10_000 {
            return Err(MembershipError::InvalidShare);
        }
        Ok(Self(share_bps))
    }

    /// The share of pay, in basis points.
    #[must_use]
    pub const fn share_bps(self) -> u16 {
        self.0
    }

    /// The dues `net_pay_micros` of one period owes: `floor(pay * share / 10_000)`, the close's
    /// own arithmetic, so the figure weighed is the figure taken.
    ///
    /// # Errors
    ///
    /// `NegativeMoney` for negative pay; `Overflow` past `i128`.
    pub fn owed_on(self, net_pay_micros: i128) -> Result<i128, MembershipError> {
        if net_pay_micros < 0 {
            return Err(MembershipError::NegativeMoney);
        }
        let share = i128::from(self.0);
        let whole = (net_pay_micros / 10_000)
            .checked_mul(share)
            .ok_or(MembershipError::Overflow)?;
        let tail = (net_pay_micros % 10_000)
            .checked_mul(share)
            .ok_or(MembershipError::Overflow)?
            / 10_000;
        whole.checked_add(tail).ok_or(MembershipError::Overflow)
    }

    /// A year of what membership takes from `standing`: [`TICKS_PER_YEAR`] periods of the dues its pay of the
    /// period owes and of the hours it gives, at its own pay (R261231); zero for a household with no pay.
    ///
    /// # Errors
    ///
    /// `NegativeMoney` for negative pay; `Overflow` when a year of dues passes `i128`.
    pub fn year_owed_by(self, standing: &HouseholdStanding) -> Result<i128, MembershipError> {
        self.owed_on(standing.pay_per_period_micros)?
            .checked_add(standing.hours_given_micros)
            .ok_or(MembershipError::Overflow)?
            .checked_mul(i128::from(TICKS_PER_YEAR))
            .ok_or(MembershipError::Overflow)
    }
}

impl TryFrom<u16> for OrganizationDues {
    type Error = MembershipError;

    fn try_from(value: u16) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl From<OrganizationDues> for u16 {
    fn from(dues: OrganizationDues) -> Self {
        dues.0
    }
}

/// What kind of receipt shows that the organization brought a household money.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BenefitKind {
    /// What the organization's fund or aid paid the household.
    AidPaid,
    /// What the organization's fund paid the household for its hours out on the organization's
    /// call (ADR348 R5).
    StrikePay,
    /// The rise of a contract the organization negotiated, on the household's own hours.
    ContractRise,
    /// The pay of a place the organization's open demand names for the household.
    NamedPlace,
    /// The rise a call standing at the household's workplace asks, on its own hours, for each period
    /// of the coming year: what membership would bring it while the fight is live (the Director's
    /// ruling of 2026-12-13, ADR348 R10).
    AskedRise,
    /// The rise of one step of pay an organizing demand standing at the household's workplace asks,
    /// on its own hours, for each period of the coming year: what membership would bring it before
    /// any call, at a workplace the organization has investigated and is organizing at (the
    /// Director's ruling of 2026-12-15, ADR363 R1).
    DemandedRise,
    /// The care the organization's program gave it, or stands to give it, at a paid provider's price (ADR190).
    CareGiven,
}

/// One receipt's amount of what the organization brought, or offers to bring, a household.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MembershipBenefit {
    /// The digest of the receipt that shows the amount; each receipt counts once.
    pub source_receipt: [u8; 32],
    /// The period the receipt is dated, or, for an offer, the period it would pay.
    pub period: u64,
    pub kind: BenefitKind,
    /// The amount in micros; never negative.
    pub money_micros: i128,
}

/// What the receipts show of one household when it weighs membership.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HouseholdStanding {
    /// The household's principal identity (`FinalDemandPrincipalId` bytes).
    pub household: [u8; 32],
    /// The household's own pay of the period, net of the wage tax to come, in micros, as its
    /// receipts show it; never negative.
    pub pay_per_period_micros: i128,
    /// What the hours it gives the organization a period come to at its own pay after tax, in micros; never negative.
    pub hours_given_micros: i128,
    /// The receipt digest of work the organization's people have stopped that the household
    /// took, if it took any.
    pub struck_work_taken: Option<[u8; 32]>,
}

/// A household's decision on an invitation or on its membership.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MembershipDecision {
    /// An invited household joins.
    Join,
    /// An invited household declines.
    Decline,
    /// A member stays.
    Stay,
    /// A member leaves.
    Leave,
}

/// One household's decision, as [`apply_decisions`] carries it out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MembershipChange {
    pub household: [u8; 32],
    /// The slice of the household's group that decides, where a slice was invited (ADR348).
    pub slice: Option<MemberSlice>,
    pub decision: MembershipDecision,
    /// The digest of the household's own decision receipt: the root of the outcome's chain.
    pub decision_receipt: [u8; 32],
    /// The earlier event that put the weighing to the household: the organization's invitation
    /// act for a join; for a leave, the event that closed the receipts it weighed or the act
    /// whose stopped work it took. An outcome must name an earlier event as a cause.
    pub prompted_by: EventId,
}

/// Decide an invitation by PF8.
///
/// "What membership would bring within a year" is read as the offered benefits dated within the
/// coming year (`period` up to, not including, `period + TICKS_PER_YEAR`), such as the pay of a
/// place the invitation offers, plus what the organization brought the household over the last
/// year (receipts dated within the [`TICKS_PER_YEAR`] periods before `period`). The household
/// joins when that sum is strictly more than a year of its dues. A benefit dated outside its
/// window counts nothing.
///
/// # Errors
///
/// `ZeroHousehold`, `NegativeMoney`, `ZeroReceipt`, `DuplicateReceipt` (across both lists) and
/// `Overflow`.
pub fn weigh_invitation(
    dues: OrganizationDues,
    standing: &HouseholdStanding,
    offered: &[MembershipBenefit],
    received_last_year: &[MembershipBenefit],
    period: u64,
) -> Result<MembershipDecision, MembershipError> {
    validate_standing(standing)?;
    let year_of_dues = dues.year_owed_by(standing)?;
    let mut receipts = BTreeSet::new();
    let year_end = period
        .checked_add(TICKS_PER_YEAR)
        .ok_or(MembershipError::Overflow)?;
    let would_bring = sum_within(offered, period, year_end, &mut receipts)?;
    let brought = sum_within(
        received_last_year,
        last_year_start(period),
        period,
        &mut receipts,
    )?;
    let total = would_bring
        .checked_add(brought)
        .ok_or(MembershipError::Overflow)?;
    if total > year_of_dues {
        Ok(MembershipDecision::Join)
    } else {
        Ok(MembershipDecision::Decline)
    }
}

/// Decide whether a member stays by PF8.
///
/// The member leaves when a year of its dues is strictly more than what the organization brought
/// it within the [`TICKS_PER_YEAR`] periods before `period` and what membership would bring it
/// within the coming year (`offered`, read as [`weigh_invitation`] reads it: the rise a call
/// standing at its workplace asks, ADR348 R10), or, whatever it was brought, when it took work the
/// organization's people have stopped.
///
/// # Errors
///
/// `ZeroHousehold`, `NegativeMoney`, `ZeroReceipt`, `DuplicateReceipt` (across both lists) and
/// `Overflow`.
pub fn weigh_staying(
    dues: OrganizationDues,
    standing: &HouseholdStanding,
    offered: &[MembershipBenefit],
    received_last_year: &[MembershipBenefit],
    period: u64,
) -> Result<MembershipDecision, MembershipError> {
    validate_standing(standing)?;
    let year_of_dues = dues.year_owed_by(standing)?;
    let mut receipts = BTreeSet::new();
    let year_end = period
        .checked_add(TICKS_PER_YEAR)
        .ok_or(MembershipError::Overflow)?;
    let would_bring = sum_within(offered, period, year_end, &mut receipts)?;
    let brought = sum_within(
        received_last_year,
        last_year_start(period),
        period,
        &mut receipts,
    )?;
    let total = would_bring
        .checked_add(brought)
        .ok_or(MembershipError::Overflow)?;
    if standing.struck_work_taken.is_some() || year_of_dues > total {
        Ok(MembershipDecision::Leave)
    } else {
        Ok(MembershipDecision::Stay)
    }
}

/// Carry out the households' decisions on `roster` in input order.
///
/// A change names its decider by its household and, for a slice, the slice (ADR348). A joiner
/// enters as a supporter (cadre comes only by a later promotion act) with
/// `joined_period = period` and `available_hours`, or none for a slice. A leaver is removed. A decline or a stay
/// changes nothing and writes nothing. Each change writes one outcome with no actor, caused by
/// the change's `prompted_by` event and its `decision_receipt`, in `period`, with ordinals from
/// `first_ordinal` in input order. The input roster is unchanged.
///
/// # Errors
///
/// For each change in order: `ZeroHousehold`, `ZeroReceipt`, `DuplicateHousehold`,
/// `AlreadyMember`, `NotMember`, `OrganizerCannotLeave`, `Overflow` and the roster's refusals as
/// `Roster`. Nothing is applied when any change is refused.
pub fn apply_decisions(
    roster: &OrganizationRoster,
    changes: &[MembershipChange],
    period: u64,
    available_hours: u64,
    first_ordinal: u32,
) -> Result<(OrganizationRoster, Vec<CausalEvent>), MembershipError> {
    let mut next = roster.clone();
    let mut events = Vec::new();
    let mut deciders = BTreeSet::new();
    let mut ordinal = Some(first_ordinal);
    for change in changes {
        if change.household == [0; 32] {
            return Err(MembershipError::ZeroHousehold);
        }
        if change.decision_receipt == [0; 32] {
            return Err(MembershipError::ZeroReceipt);
        }
        let id = OrganizationMemberId::of(
            roster.organization(),
            change.household,
            change.slice.as_ref(),
        );
        if !deciders.insert(id) {
            return Err(MembershipError::DuplicateHousehold);
        }
        let write = match change.decision {
            MembershipDecision::Decline | MembershipDecision::Stay => continue,
            MembershipDecision::Join => {
                if next.member(id).is_some() {
                    return Err(MembershipError::AlreadyMember);
                }
                let member = match change.slice {
                    Some(slice) => OrganizationMember::slice_of(
                        roster.organization(),
                        change.household,
                        slice,
                        period,
                    ),
                    None => OrganizationMember::new(
                        roster.organization(),
                        change.household,
                        period,
                        MemberRole::Supporter,
                        available_hours,
                    ),
                };
                next = next.with_member(member).map_err(MembershipError::Roster)?;
                ORGANIZATION_MEMBER_JOINED
            }
            MembershipDecision::Leave => {
                let member = next.member(id).ok_or(MembershipError::NotMember)?;
                if member.role == MemberRole::Organizer {
                    return Err(MembershipError::OrganizerCannotLeave);
                }
                next = next.without_member(id).map_err(MembershipError::Roster)?;
                ORGANIZATION_MEMBER_LEFT
            }
        };
        let this_ordinal = ordinal.ok_or(MembershipError::Overflow)?;
        ordinal = this_ordinal.checked_add(1);
        events.push(membership_change_event(change, write, period, this_ordinal));
    }
    Ok((next, events))
}

/// The outcome of one household's join (`organization_member_joined`) or leave
/// (`organization_member_left`), as [`apply_decisions`] writes it: no actor, caused by the
/// change's `prompted_by` event and its `decision_receipt`.
#[must_use]
pub fn membership_change_event(
    change: &MembershipChange,
    write: &str,
    period: u64,
    ordinal: u32,
) -> CausalEvent {
    CausalEvent {
        kind: EventKind::Outcome,
        actor: None,
        cell: None,
        practice: None,
        target: None,
        site: None,
        causes: vec![
            EventCause::Event(change.prompted_by),
            EventCause::Decision(change.decision_receipt),
        ],
        draws: Vec::new(),
        writes: vec![write.to_owned()],
        cost: EventCost::default(),
        period,
        ordinal,
    }
}

fn validate_standing(standing: &HouseholdStanding) -> Result<(), MembershipError> {
    if standing.household == [0; 32] {
        return Err(MembershipError::ZeroHousehold);
    }
    if standing.pay_per_period_micros < 0 || standing.hours_given_micros < 0 {
        return Err(MembershipError::NegativeMoney);
    }
    if standing.struck_work_taken == Some([0; 32]) {
        return Err(MembershipError::ZeroReceipt);
    }
    Ok(())
}

/// The first period of the last year before `period`; the opening's last year starts at zero.
const fn last_year_start(period: u64) -> u64 {
    period.saturating_sub(TICKS_PER_YEAR)
}

/// Sum the benefits dated in `start..end`, after validating every benefit, in or out of the
/// window, and recording each receipt in `receipts`.
fn sum_within(
    benefits: &[MembershipBenefit],
    start: u64,
    end: u64,
    receipts: &mut BTreeSet<[u8; 32]>,
) -> Result<i128, MembershipError> {
    let mut total: i128 = 0;
    for benefit in benefits {
        if benefit.source_receipt == [0; 32] {
            return Err(MembershipError::ZeroReceipt);
        }
        if benefit.money_micros < 0 {
            return Err(MembershipError::NegativeMoney);
        }
        if !receipts.insert(benefit.source_receipt) {
            return Err(MembershipError::DuplicateReceipt);
        }
        if (start..end).contains(&benefit.period) {
            total = total
                .checked_add(benefit.money_micros)
                .ok_or(MembershipError::Overflow)?;
        }
    }
    Ok(total)
}
