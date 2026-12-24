//! What a landlord did about its tenants in one period, as an act of the record (ADR430, ADR340).
//!
//! The act is the landlord's: it files on tenants behind on rent, it has the court's officers put households out
//! of their homes, it gives way to a rent strike or holds out. Its body is the landlord's own figures at the
//! close, so the page of an eviction shows who did it, to how many, and for how much.

use crate::{
    CausalEvent, EventActor, EventCause, EventCost, EventError, EventKind, EventTarget,
    OrganizerLandlord, OrganizerRentStrikeEnd,
};
use serde::{Deserialize, Serialize};

/// What a landlord's act wrote, each followed by the number of homes.
pub const HOMES_FILED: &str = "homes/Filed/";
pub const HOMES_EVICTED: &str = "homes/Evicted/";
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
        for (name, homes) in [(HOMES_FILED, row.filed), (HOMES_EVICTED, row.evicted)] {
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
        let mut preimage = Vec::from(&b"babylon.landlord-period.v1\0"[..]);
        preimage.extend_from_slice(
            &serde_json::to_vec(self)
                .expect("a landlord's body has no map key and no fallible field"),
        );
        babylon_kernel::content_digest::sha256_of(&preimage)
    }

    /// The landlord's act of the period at `ordinal`, or none where it did nothing the record keeps.
    ///
    /// # Errors
    /// The event schema's refusal.
    pub fn event(&self, ordinal: u32) -> Result<Option<CausalEvent>, EventError> {
        let writes = self.writes();
        if writes.is_empty() {
            return Ok(None);
        }
        let event = CausalEvent {
            kind: EventKind::Act,
            actor: Some(EventActor::Organization(self.landlord.landlord)),
            cell: None,
            practice: None,
            target: Some(EventTarget::Households),
            site: None,
            causes: vec![EventCause::Decision(self.digest())],
            draws: vec![],
            writes,
            cost: EventCost::default(),
            period: self.period,
            ordinal,
        };
        crate::event::validate_shape(&event)?;
        Ok(Some(event))
    }
}
