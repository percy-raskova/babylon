//! What a landlord did about its tenants in one period, as an act of the record (ADR430, ADR340).
//!
//! The act is the landlord's: it files on tenants behind on rent, it has the court's officers put households out
//! of their homes, it gives way to a rent strike or holds out. Its body is the landlord's own figures at the
//! close, so the page of an eviction shows who did it, to how many, and for how much.

use crate::{
    CausalEvent, EventActor, EventCause, EventCost, EventError, EventKind, EventTarget,
    OrganizerLandlord, OrganizerLender, OrganizerRentStrikeEnd,
};
use serde::{Deserialize, Serialize};

/// What a landlord's act wrote, each followed by the number of homes.
pub const HOMES_FILED: &str = "homes/Filed/";
pub const HOMES_EVICTED: &str = "homes/Evicted/";
/// The same of the county's home lenders (ADR431): homes given notice of a sale, and homes sold.
pub const HOMES_NOTICED: &str = "homes/Noticed/";
pub const HOMES_FORECLOSED: &str = "homes/Foreclosed/";
/// Homes the officers left because people stood at the doors.
pub const HOMES_DOORS_HELD: &str = "homes/DoorsHeld/";
/// How a rent strike against it ended, or that its lender took its rents.
pub const HOMES_STRIKE_WON: &str = "homes/RentStrikeWon";
pub const HOMES_STRIKE_LOST: &str = "homes/RentStrikeLost";
pub const HOMES_STRIKE_ENDED: &str = "homes/RentStrikeEnded";
pub const HOMES_RECEIVER: &str = "homes/Receiver";

/// A landlord's period: its name and its figures as the period closed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LandlordPeriodBody {
    pub period: u64,
    pub label: String,
    pub landlord: OrganizerLandlord,
    /// Whether its lender took the rents in this period.
    pub taken_by_lender: bool,
}

impl LandlordPeriodBody {
    /// What the landlord did in the period, by name; empty where it did nothing the record keeps.
    #[must_use]
    pub fn writes(&self) -> Vec<String> {
        let row = &self.landlord;
        let mut writes = Vec::new();
        for (name, homes) in [
            (HOMES_FILED, row.filed),
            (HOMES_EVICTED, row.evicted),
            (HOMES_DOORS_HELD, row.stopped),
        ] {
            if homes > 0 {
                writes.push(format!("{name}{homes}"));
            }
        }
        if let Some(end) = row.strike_end {
            let name = match end {
                OrganizerRentStrikeEnd::Won => HOMES_STRIKE_WON,
                OrganizerRentStrikeEnd::Lost => HOMES_STRIKE_LOST,
                OrganizerRentStrikeEnd::Ended => HOMES_STRIKE_ENDED,
            };
            writes.push(name.to_owned());
        }
        if self.taken_by_lender {
            writes.push(HOMES_RECEIVER.to_owned());
        }
        writes
    }

    /// The decision's digest: the body's JSON under its domain.
    ///
    /// # Panics
    /// Never: a landlord's body has no map key and no field that can fail to be written.
    #[must_use]
    pub fn digest(&self) -> [u8; 32] {
        digest(b"babylon.landlord-period.v1\0", self)
    }

    /// The landlord's act of the period at `ordinal`, or none where it did nothing the record keeps.
    ///
    /// # Errors
    /// The event schema's refusal.
    pub fn event(&self, ordinal: u32) -> Result<Option<CausalEvent>, EventError> {
        let act = HomesAct {
            actor: self.landlord.landlord,
            digest: self.digest(),
            writes: self.writes(),
            period: self.period,
        };
        act.event(ordinal)
    }
}

/// The digest of a body: its JSON under `domain`.
fn digest(domain: &[u8], body: &impl Serialize) -> [u8; 32] {
    let mut preimage = domain.to_vec();
    preimage.extend_from_slice(
        &serde_json::to_vec(body).expect("a homes body has no map key and no fallible field"),
    );
    babylon_kernel::content_digest::sha256_of(&preimage)
}

/// An act about households' homes: whose it is, the body it rests on and what it wrote.
struct HomesAct {
    actor: u64,
    digest: [u8; 32],
    writes: Vec<String>,
    period: u64,
}

impl HomesAct {
    fn event(self, ordinal: u32) -> Result<Option<CausalEvent>, EventError> {
        if self.writes.is_empty() {
            return Ok(None);
        }
        let event = CausalEvent {
            kind: EventKind::Act,
            actor: Some(EventActor::Organization(self.actor)),
            cell: None,
            practice: None,
            target: Some(EventTarget::Households),
            site: None,
            causes: vec![EventCause::Decision(self.digest)],
            draws: vec![],
            writes: self.writes,
            cost: EventCost::default(),
            period: self.period,
            ordinal,
        };
        crate::event::validate_shape(&event)?;
        Ok(Some(event))
    }
}

/// The period of the county's home lenders: their name and the figures of their loans as it closed (ADR431).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LenderPeriodBody {
    pub period: u64,
    pub label: String,
    pub lender: OrganizerLender,
}

impl LenderPeriodBody {
    /// What the lenders did in the period, by name; empty where they did nothing the record keeps.
    #[must_use]
    pub fn writes(&self) -> Vec<String> {
        let row = &self.lender;
        [
            (HOMES_NOTICED, row.noticed),
            (HOMES_FORECLOSED, row.foreclosed),
            (HOMES_EVICTED, row.put_out),
            (HOMES_DOORS_HELD, row.stopped),
        ]
        .into_iter()
        .filter(|(_, homes)| *homes > 0)
        .map(|(name, homes)| format!("{name}{homes}"))
        .collect()
    }

    /// The decision's digest: the body's JSON under its domain.
    ///
    /// # Panics
    /// Never: the lenders' body has no map key and no field that can fail to be written.
    #[must_use]
    pub fn digest(&self) -> [u8; 32] {
        digest(b"babylon.lender-period.v1\0", self)
    }

    /// The lenders' act of the period at `ordinal`, or none where they did nothing the record keeps.
    ///
    /// # Errors
    /// The event schema's refusal.
    pub fn event(&self, ordinal: u32) -> Result<Option<CausalEvent>, EventError> {
        let act = HomesAct {
            actor: self.lender.lender,
            digest: self.digest(),
            writes: self.writes(),
            period: self.period,
        };
        act.event(ordinal)
    }
}
