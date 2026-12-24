//! Serde forms for event fields whose contract types carry no serde derive.

use serde::de::Error;
use serde::{Deserialize, Deserializer, Serializer};

use crate::PracticeId;

/// A practice as its closed `PracticeId` code.
pub(super) mod practice_code {
    use super::{Deserialize, Deserializer, Error, PracticeId, Serializer};

    #[allow(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's `with` form passes the field by reference"
    )]
    pub fn serialize<S: Serializer>(value: &PracticeId, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u8(*value as u8)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<PracticeId, D::Error> {
        let code = u8::deserialize(deserializer)?;
        PracticeId::try_from(code).map_err(|_| D::Error::custom("unknown practice code"))
    }
}

/// A signed money amount as its canonical decimal string.
pub(super) mod decimal_i128 {
    use super::{Deserialize, Deserializer, Error, Serializer};

    pub fn serialize<S: Serializer>(value: &i128, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&value.to_string())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i128, D::Error> {
        let value = String::deserialize(deserializer)?;
        if value.len() > 40 {
            return Err(D::Error::custom("event money decimal length exceeds bound"));
        }
        let number = value
            .parse::<i128>()
            .map_err(|_| D::Error::custom("invalid or overflowing event money decimal"))?;
        if number.to_string() != value {
            return Err(D::Error::custom("noncanonical event money decimal"));
        }
        Ok(number)
    }
}
