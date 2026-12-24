//! The county's law in the county's period (ADR364 R9; elections and government design D.1 to
//! D.6, F.3 step 5): the bill a seat moved, waiting for the body's vote, the last roll call, and
//! the rows the body enacted; and the events of a motion, a roll call and a law in force.
//!
//! A bill moved in period N is voted at the close of N+1, where its roll call is news for all,
//! and a bill enacted is in force in N+2 (ADR331 G15). A bill whose mover holds no seat when its
//! roll call comes lapses: the body takes no roll call, nothing is enacted, and the county says so
//! (design D.3). A county keeps no law until a bill is moved, so a play in which no seat moves one
//! keeps every byte of the county's state.

use babylon_kernel::content_digest;
use serde::{Deserialize, Serialize};

use crate::{
    CausalEvent, EventActor, EventCause, EventCost, EventError, EventId, EventKind, EventTarget,
    LawJurisdiction, LawRow, LawStatus, RollCall, SeatVote,
};

/// What a motion received by the county writes.
pub const COUNTY_MOTION: &str = "county_motion";
/// What the body's roll call writes.
pub const COUNTY_ROLL_CALL: &str = "county_roll_call";
/// What one seat's vote writes.
pub const COUNTY_ROLL_CALL_VOTE: &str = "county_roll_call_vote";
/// What a bill the ayes pass writes.
pub const COUNTY_BILL_PASSED: &str = "county_bill_passed";
/// What a bill the ayes do not pass writes.
pub const COUNTY_BILL_FAILED: &str = "county_bill_failed";
/// What the Executive's veto writes.
pub const COUNTY_VETO: &str = "county_veto";
/// What the body's override of the veto writes.
pub const COUNTY_VETO_OVERRIDDEN: &str = "county_veto_overridden";
/// What a bill enacted writes, with its status as the vote leaves it.
pub const COUNTY_LAW_ENACTED: &str = "county_law_enacted";
/// What a row in force from its first period writes.
pub const COUNTY_LAW_IN_FORCE: &str = "county_law_in_force";
/// What a row void from its first period writes, naming the row above that voids it.
pub const COUNTY_LAW_PREEMPTED: &str = "county_law_preempted";
/// What a motion that lapsed without a roll call writes, with its lever and the reason.
pub const COUNTY_MOTION_LAPSED: &str = "county_motion_lapsed";

/// A bill moved from a seat and waiting for the body's vote: the period it was moved in, the
/// organization that moved it, the receipt of the motion and the row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountyMotion {
    /// The period the bill was moved in.
    pub moved_period: u64,
    /// The organization that moved it, by its actor identity.
    pub mover: u64,
    /// The organizer receipt of the motion.
    pub receipt_id: [u8; 32],
    /// The row the body votes on, in force two periods after the motion.
    pub bill: LawRow,
}

/// A roll call the body took: the period of the vote, the motion it voted on, and how each seat
/// voted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountyRollCall {
    /// The period the body voted in.
    pub voted_period: u64,
    /// The motion it voted on.
    pub motion: CountyMotion,
    /// The vote.
    pub roll_call: RollCall,
}

impl CountyRollCall {
    /// The digest of the roll call as a decision (the body's): its JSON under its domain.
    #[must_use]
    pub fn digest(&self) -> [u8; 32] {
        digest_of(b"babylon.county-roll-call.v1\0", self)
    }
}

fn digest_of<T: Serialize>(domain: &[u8], body: &T) -> [u8; 32] {
    let mut preimage = domain.to_vec();
    preimage.extend_from_slice(
        &serde_json::to_vec(body).expect("a roll call has no map key and no fallible field"),
    );
    content_digest::sha256_of(&preimage)
}

/// Why a motion lapsed without a roll call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LapseReason {
    /// The organization that moved the bill holds no seat on the body when its roll call comes:
    /// it lost every seat at a seating before the vote, or in the period it moved the bill.
    MoverHoldsNoSeat,
}

impl LapseReason {
    /// The reason as an event writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MoverHoldsNoSeat => "mover_holds_no_seat",
        }
    }
}

/// A motion that lapsed: the period it lapsed in, the motion, and why. The body took no roll call
/// on it and nothing of it was enacted (design D.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountyLapsedMotion {
    /// The period the motion lapsed in: the period of its roll call, or the period it was moved
    /// in where its mover lost every seat at that period's seating.
    pub lapsed_period: u64,
    /// The motion that lapsed.
    pub motion: CountyMotion,
    /// Why it lapsed.
    pub reason: LapseReason,
}

impl CountyLapsedMotion {
    /// The digest of the lapse as a decision (the county administration's): its JSON under its
    /// domain.
    #[must_use]
    pub fn digest(&self) -> [u8; 32] {
        digest_of(b"babylon.county-motion-lapsed.v1\0", self)
    }
}

/// The county's law: a motion waiting for its vote, the last roll call, the motions that lapsed
/// in the last period one did, and the rows the body enacted, in the register's order. Each is
/// absent from the bytes while empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountyLaw {
    /// A bill moved and not yet voted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<CountyMotion>,
    /// The body's last roll call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roll_call: Option<CountyRollCall>,
    /// The motions that lapsed in the last period one lapsed in, in the order they lapsed: the
    /// motion waiting from an earlier period, then the period's own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lapsed: Vec<CountyLapsedMotion>,
    /// The rows the body enacted, in the register's order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub enacted: Vec<LawRow>,
}

impl CountyLaw {
    /// Whether the county keeps no law: no motion, no roll call, no lapse and no row.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.motion.is_none()
            && self.roll_call.is_none()
            && self.lapsed.is_empty()
            && self.enacted.is_empty()
    }

    /// Checks the law against the county `jurisdiction`: every row is the county's and valid, the
    /// enacted rows stand in the register's order, each once, a roll call is of a motion moved
    /// before its vote, and the lapses are of one period, each of a motion moved by then.
    pub(super) fn is_of(&self, jurisdiction: LawJurisdiction) -> bool {
        let of_county = |row: &LawRow| row.jurisdiction == jurisdiction && row.validate().is_ok();
        let motion = self
            .motion
            .as_ref()
            .is_none_or(|motion| of_county(&motion.bill));
        let roll_call = self.roll_call.as_ref().is_none_or(|record| {
            of_county(&record.motion.bill)
                && record.roll_call.bill == record.motion.bill
                && record.roll_call.mover == record.motion.mover
                && record.motion.moved_period < record.voted_period
        });
        let lapsed = self.lapsed.iter().all(|lapse| {
            of_county(&lapse.motion.bill)
                && lapse.motion.moved_period <= lapse.lapsed_period
                && lapse.lapsed_period == self.lapsed[0].lapsed_period
        });
        let enacted = self.enacted.iter().all(of_county)
            && crate::government_rows_in_register_order(&self.enacted).unwrap_or(false);
        motion && roll_call && lapsed && enacted
    }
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

fn outcome(cause: EventId, write: String, period: u64, ordinal: u32) -> CausalEvent {
    CausalEvent {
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
    }
}

/// The event of a motion the county received, at `ordinal` in the period it was moved: an outcome
/// of the organizer's act `moved` that moved it, naming the lever and the mover.
///
/// # Errors
///
/// The event schema's refusal.
pub fn county_motion_events(
    motion: &CountyMotion,
    moved: EventId,
    ordinal: u32,
) -> Result<Vec<CausalEvent>, EventError> {
    let event = outcome(
        moved,
        format!("{COUNTY_MOTION}/{}/{}", motion.bill.lever, motion.mover),
        motion.moved_period,
        ordinal,
    );
    crate::event::validate_shape(&event)?;
    Ok(vec![event])
}

/// The event of a motion that lapsed, at `ordinal` in the period it lapsed in: the county
/// administration `actor` records it, its decision being the lapse, which holds the motion, and
/// it writes the lever and the reason. No roll call follows.
///
/// # Errors
///
/// The event schema's refusal.
pub fn county_motion_lapsed_events(
    record: &CountyLapsedMotion,
    actor: u64,
    ordinal: u32,
) -> Result<Vec<CausalEvent>, EventError> {
    let act = county_act(
        actor,
        record.lapsed_period,
        ordinal,
        record.digest(),
        format!(
            "{COUNTY_MOTION_LAPSED}/{}/{}",
            record.motion.bill.lever,
            record.reason.as_str()
        ),
    );
    crate::event::validate_shape(&act)?;
    Ok(vec![act])
}

/// The events of a roll call from `ordinal`, in the period of the vote: the county's body,
/// `actor`, votes, its decision being the roll call itself, with the ayes and the nays; each seat's
/// vote is an outcome of it in seat order; then whether the bill passed, the Executive's veto and
/// the body's override where there were any, and, for a bill enacted, its `status` as the vote
/// leaves it: pending, or void, naming the row above that voids it.
///
/// # Errors
///
/// The event schema's refusal; `InputMismatch` for a status given for a bill not enacted, or none
/// for one enacted; `Arithmetic` when the ordinals run out.
pub fn county_roll_call_events(
    record: &CountyRollCall,
    status: Option<LawStatus>,
    actor: u64,
    ordinal: u32,
) -> Result<Vec<CausalEvent>, EventError> {
    let call = &record.roll_call;
    if call.enacted() != status.is_some() {
        return Err(EventError::InputMismatch);
    }
    let lever = call.bill.lever;
    let act = county_act(
        actor,
        record.voted_period,
        ordinal,
        record.digest(),
        format!(
            "{COUNTY_ROLL_CALL}/{lever}/ayes/{}/nays/{}",
            call.ayes, call.nays
        ),
    );
    crate::event::validate_shape(&act)?;
    let mut writes: Vec<String> = call
        .seats
        .iter()
        .map(|seat| {
            let vote = match seat.vote {
                SeatVote::Aye => "aye",
                SeatVote::Nay => "nay",
            };
            format!(
                "{COUNTY_ROLL_CALL_VOTE}/{}/{}/{vote}",
                seat.seat, seat.organization
            )
        })
        .collect();
    writes.push(if call.passed {
        format!("{COUNTY_BILL_PASSED}/{lever}")
    } else {
        format!("{COUNTY_BILL_FAILED}/{lever}")
    });
    if call.vetoed {
        writes.push(format!("{COUNTY_VETO}/{lever}"));
    }
    if call.overridden {
        writes.push(format!("{COUNTY_VETO_OVERRIDDEN}/{lever}"));
    }
    if let Some(status) = status {
        writes.push(format!(
            "{COUNTY_LAW_ENACTED}/{lever}/{}",
            status_word(status)
        ));
    }
    let cause = act.event_id();
    let (period, mut next) = (act.period, act.ordinal);
    let mut events = vec![act];
    for write in writes {
        next = next.checked_add(1).ok_or(EventError::Arithmetic)?;
        let event = outcome(cause, write, period, next);
        crate::event::validate_shape(&event)?;
        events.push(event);
    }
    Ok(events)
}

/// The event of a row of the county's law in its first period, at `ordinal`: the county
/// administration `actor` applies it, its decision being the row itself, in force or void under
/// `status`.
///
/// # Errors
///
/// The event schema's refusal; `InputMismatch` for a status that is neither in force nor void, or
/// a row that has no name.
pub fn county_law_events(
    row: &LawRow,
    status: LawStatus,
    actor: u64,
    period: u64,
    ordinal: u32,
) -> Result<Vec<CausalEvent>, EventError> {
    let lever = row.lever;
    let writes = match status {
        LawStatus::InForce => format!("{COUNTY_LAW_IN_FORCE}/{lever}"),
        LawStatus::Preempted { by } => format!("{COUNTY_LAW_PREEMPTED}/{lever}/{}", hex(&by.0)),
        LawStatus::Pending | LawStatus::Enjoined | LawStatus::Struck => {
            return Err(EventError::InputMismatch)
        }
    };
    let digest = row.id().map_err(|_| EventError::InputMismatch)?.0;
    let act = county_act(actor, period, ordinal, digest, writes);
    crate::event::validate_shape(&act)?;
    Ok(vec![act])
}

/// A status as an event writes it.
fn status_word(status: LawStatus) -> String {
    match status {
        LawStatus::Pending => "pending".to_owned(),
        LawStatus::InForce => "in_force".to_owned(),
        LawStatus::Preempted { by } => format!("preempted/{}", hex(&by.0)),
        LawStatus::Enjoined => "enjoined".to_owned(),
        LawStatus::Struck => "struck".to_owned(),
    }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}
