//! Serde forms for grant fields whose contract types carry no serde derive.
//!
//! A grant names a practice and a target tag by word, not by code, so a
//! serialized grant holds no number at all.

use serde::de::Error;
use serde::{Deserialize, Deserializer, Serializer};

use crate::{PracticeId, PracticeTargetTag};

/// The word for a practice. The match is exhaustive, so a new practice stops
/// the build here until it has a word.
const fn practice_name(practice: PracticeId) -> &'static str {
    match practice {
        PracticeId::Organize => "organize",
        PracticeId::Agitate => "agitate",
        PracticeId::MutualAid => "mutual_aid",
        PracticeId::Strike => "strike",
        PracticeId::Blockade => "blockade",
        PracticeId::Occupation => "occupation",
        PracticeId::Damage => "damage",
        PracticeId::CapitalStrike => "capital_strike",
        PracticeId::Investigate => "investigate",
    }
}

/// The practice a word names.
fn practice_from_name(word: &str) -> Option<PracticeId> {
    Some(match word {
        "organize" => PracticeId::Organize,
        "agitate" => PracticeId::Agitate,
        "mutual_aid" => PracticeId::MutualAid,
        "strike" => PracticeId::Strike,
        "blockade" => PracticeId::Blockade,
        "occupation" => PracticeId::Occupation,
        "damage" => PracticeId::Damage,
        "capital_strike" => PracticeId::CapitalStrike,
        "investigate" => PracticeId::Investigate,
        _ => return None,
    })
}

/// The word for a target tag. The match is exhaustive, so a new tag stops the
/// build here until it has a word.
const fn target_tag_name(tag: PracticeTargetTag) -> &'static str {
    match tag {
        PracticeTargetTag::SocialClass => "social_class",
        PracticeTargetTag::LaborProcess => "labor_process",
        PracticeTargetTag::Route => "route",
        PracticeTargetTag::ShipmentClass => "shipment_class",
        PracticeTargetTag::AccessPoint => "access_point",
        PracticeTargetTag::Facility => "facility",
        PracticeTargetTag::Territory => "territory",
        PracticeTargetTag::Stock => "stock",
        PracticeTargetTag::InvestmentCommitment => "investment_commitment",
        PracticeTargetTag::CreditCommitment => "credit_commitment",
        PracticeTargetTag::ProcurementCommitment => "procurement_commitment",
        PracticeTargetTag::ProductionCommitment => "production_commitment",
        PracticeTargetTag::Organization => "organization",
    }
}

/// The target tag a word names.
fn target_tag_from_name(word: &str) -> Option<PracticeTargetTag> {
    Some(match word {
        "social_class" => PracticeTargetTag::SocialClass,
        "labor_process" => PracticeTargetTag::LaborProcess,
        "route" => PracticeTargetTag::Route,
        "shipment_class" => PracticeTargetTag::ShipmentClass,
        "access_point" => PracticeTargetTag::AccessPoint,
        "facility" => PracticeTargetTag::Facility,
        "territory" => PracticeTargetTag::Territory,
        "stock" => PracticeTargetTag::Stock,
        "investment_commitment" => PracticeTargetTag::InvestmentCommitment,
        "credit_commitment" => PracticeTargetTag::CreditCommitment,
        "procurement_commitment" => PracticeTargetTag::ProcurementCommitment,
        "production_commitment" => PracticeTargetTag::ProductionCommitment,
        "organization" => PracticeTargetTag::Organization,
        _ => return None,
    })
}

/// A practice as its word.
pub(super) mod practice_name {
    use super::{practice_name, Deserialize, Deserializer, Error, PracticeId, Serializer};

    #[allow(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's `with` form passes the field by reference"
    )]
    pub fn serialize<S: Serializer>(value: &PracticeId, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(practice_name(*value))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<PracticeId, D::Error> {
        let word = String::deserialize(deserializer)?;
        super::practice_from_name(&word).ok_or_else(|| D::Error::custom("unknown practice name"))
    }
}

/// A target tag as its word.
pub(super) mod target_tag_name {
    use super::{target_tag_name, Deserialize, Deserializer, Error, PracticeTargetTag, Serializer};

    #[allow(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's `with` form passes the field by reference"
    )]
    pub fn serialize<S: Serializer>(
        value: &PracticeTargetTag,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(target_tag_name(*value))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<PracticeTargetTag, D::Error> {
        let word = String::deserialize(deserializer)?;
        super::target_tag_from_name(&word)
            .ok_or_else(|| D::Error::custom("unknown practice target tag name"))
    }
}

#[cfg(test)]
mod tests {
    use super::{practice_from_name, practice_name, target_tag_from_name, target_tag_name};
    use crate::{PracticeId, PracticeTargetTag};

    #[test]
    fn every_practice_and_target_tag_word_round_trips() {
        for code in 1..=9_u8 {
            let practice = PracticeId::try_from(code).expect("codes 1 to 9 are practices");
            assert_eq!(
                practice_from_name(practice_name(practice)),
                Some(practice),
                "practice code {code} reads back from its word"
            );
        }
        for code in 1..=13_u8 {
            let tag = PracticeTargetTag::try_from(code).expect("codes 1 to 13 are target tags");
            assert_eq!(
                target_tag_from_name(target_tag_name(tag)),
                Some(tag),
                "target tag code {code} reads back from its word"
            );
        }
        assert!(PracticeId::try_from(10).is_err(), "nine practices exist");
        assert!(
            PracticeTargetTag::try_from(14).is_err(),
            "thirteen tags exist"
        );
    }
}
