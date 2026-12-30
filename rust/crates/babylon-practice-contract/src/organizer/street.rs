//! What the organization can see of its county's street economy (ADR490).
//!
//! The record holds the period's sums and never a name: how much people who went short lacked, what selling and taking
//! brought them, whose hands the rest of the buyers' money ended in, and beside it what employers kept by paying under
//! the legal minimum. Money made on the street counts for neither the order nor the organization, so nothing here is
//! a measure of support.

use super::{OrganizerError, OrganizerState};
use serde::{Deserialize, Serialize};

/// The county's street economy over the period that closed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerStreet {
    /// What people who went short lacked once wages, relief and rent were counted.
    #[serde(with = "crate::state_opponent_decimal")]
    pub short_micros: i128,
    /// What selling brought them.
    #[serde(with = "crate::state_opponent_decimal")]
    pub earned_micros: i128,
    /// What they took, and the part of it that shops lost; the rest came from homes.
    #[serde(with = "crate::state_opponent_decimal")]
    pub taken_micros: i128,
    #[serde(with = "crate::state_opponent_decimal")]
    pub from_shops_micros: i128,
    /// What the owners who run the trade kept, and what left for its supplier abroad.
    #[serde(with = "crate::state_opponent_decimal")]
    pub runners_micros: i128,
    #[serde(with = "crate::state_opponent_decimal")]
    pub supplier_micros: i128,
    /// The hours people put into the street.
    pub hours: u64,
    /// What employers kept by paying under the legal minimum, an estimate.
    #[serde(with = "crate::state_opponent_decimal")]
    pub stolen_pay_micros: i128,
    /// The county's people with a felony record, at home or in jail or prison, an estimate (ADR495).
    pub records: u64,
}

impl OrganizerStreet {
    /// What people who went short still went without.
    #[must_use]
    pub const fn gone_without_micros(&self) -> i128 {
        self.short_micros - self.earned_micros - self.taken_micros
    }

    fn is_sound(&self) -> bool {
        let sums = [
            self.short_micros,
            self.earned_micros,
            self.taken_micros,
            self.from_shops_micros,
            self.runners_micros,
            self.supplier_micros,
            self.stolen_pay_micros,
        ];
        sums.into_iter()
            .all(|sum| (0..=i128::from(u64::MAX)).contains(&sum))
            && self.gone_without_micros() >= 0
            && self.from_shops_micros <= self.taken_micros
    }
}

/// The street a state holds adds up.
///
/// # Errors
/// `InvalidState` where people got more than they lacked, shops lost more than was taken, or a sum is out of range.
pub(super) fn validate(state: &OrganizerState) -> Result<(), OrganizerError> {
    state
        .street
        .as_ref()
        .is_none_or(OrganizerStreet::is_sound)
        .then_some(())
        .ok_or(OrganizerError::InvalidState)
}

#[cfg(test)]
mod tests {
    use super::OrganizerStreet;

    fn street() -> OrganizerStreet {
        OrganizerStreet {
            short_micros: 50,
            earned_micros: 20,
            taken_micros: 7,
            from_shops_micros: 1,
            runners_micros: 10,
            supplier_micros: 10,
            hours: 4,
            stolen_pay_micros: 6,
            records: 9,
        }
    }

    #[test]
    fn a_street_adds_up() {
        assert!(street().is_sound());
        assert_eq!(street().gone_without_micros(), 23);
        for broken in [
            OrganizerStreet {
                earned_micros: 44,
                ..street()
            },
            OrganizerStreet {
                from_shops_micros: 8,
                ..street()
            },
            OrganizerStreet {
                stolen_pay_micros: -1,
                ..street()
            },
        ] {
            assert!(!broken.is_sound(), "{broken:?}");
        }
    }

    #[test]
    fn a_street_survives_its_wire() {
        let bytes = serde_json::to_vec(&street()).expect("a street serializes");
        assert!(String::from_utf8_lossy(&bytes).contains("\"short_micros\":\"50\""));
        let read: OrganizerStreet = serde_json::from_slice(&bytes).expect("a street is read");
        assert_eq!(read, street());
    }
}
