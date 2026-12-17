//! Serde forms for event fields whose contract types carry no serde derive.

use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::{PracticeId, PracticeTargetIdentity, PracticeTargetTag, TaggedPracticeTarget};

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

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TargetWire {
    tag: u8,
    identity: [u8; 32],
}

/// An optional typed target as its closed tag code and identity bytes.
pub(super) mod optional_target {
    use super::{
        Deserialize, Deserializer, Error, PracticeTargetIdentity, PracticeTargetTag, Serialize,
        Serializer, TaggedPracticeTarget, TargetWire,
    };

    #[allow(
        clippy::ref_option,
        reason = "serde's `with` form passes the field by reference"
    )]
    pub fn serialize<S: Serializer>(
        value: &Option<TaggedPracticeTarget>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        value
            .map(|target| TargetWire {
                tag: target.tag as u8,
                identity: target.identity.as_bytes(),
            })
            .serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<TaggedPracticeTarget>, D::Error> {
        let Some(wire) = Option::<TargetWire>::deserialize(deserializer)? else {
            return Ok(None);
        };
        let tag = PracticeTargetTag::try_from(wire.tag)
            .map_err(|_| D::Error::custom("unknown practice target tag"))?;
        Ok(Some(TaggedPracticeTarget {
            tag,
            identity: PracticeTargetIdentity::from_bytes(wire.identity),
        }))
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
