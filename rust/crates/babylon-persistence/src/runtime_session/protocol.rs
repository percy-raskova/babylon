//! One closed, scoped protocol for the lifetime of the parent-owned pipes.

use serde::{Deserialize, Serialize};

use super::RuntimeSessionErrorCode;
use crate::identity::CampaignId;
use crate::michigan_material::MichiganDeliveryPreset;
pub use crate::organizer_runtime::{
    AbroadPage, AgentSheet, AskLevel, Barred, BreakCause, Buyers, CityPdEncounter, CompanyThere,
    ContradictionsPage, HeldMemberAnswer, Hold, HoldingCount, HoldingPage, HoldingSide,
    HomeMeasures, InvitedThere, LandPage, LandPlace, LocalAgainstPolice, MeetingDone,
    NationHomesRow, NationJailRow, NationRow, NationSidesRow, NationWorkRow, NationsPage,
    OrganizationLocal, OrganizerAidCapacity, OrganizerAidFoodPreview, OrganizerAidFunding,
    OrganizerAidOrdinaryOffer, OrganizerAidPending, OrganizerAidResolution, OrganizerAidRouteStage,
    OrganizerAidTime, OrganizerAidTransfer, OrganizerAidTransportPreview, OrganizerBodyDisclosure,
    OrganizerBodyPart, OrganizerBodyScope, OrganizerBodySource, OrganizerCollectionPreview,
    OrganizerEngagementOffer, OrganizerFight, OrganizerFoodDelivery, OrganizerMaterialAidPreview,
    OrganizerSnapshot, OwnersCouncilRow, PaidStriker, PeopleThere, PoliceAgainstOrganization,
    PrisonOrganizing, PrisonRow, PrisonStanding, PrisonsPage, RegionAbroad, RegionHolder,
    RegionLoss, RegionStanding, SettlerProgramRow, SheetAct, SheetActor, SheetOption, ShortOfCare,
    Standing, StrikeLevels, StruckWorkplace, WageWork, WorkplaceWalkout,
    CITY_PD_ENCOUNTER_SCHEMA_VERSION,
};
pub use babylon_tick::strike_reading::{StrikeEnd, Walkout};

pub use babylon_practice_contract::{
    OrganizerHearingDelegation, OrganizerHearingMandate, OrganizerHearingNotice,
    OrganizerHearingOffer, OrganizerHearingOutcome, OrganizerHearingReceipt,
    OrganizerHearingResponse, OrganizerHearingReview, OrganizerHearingSeat,
    OrganizerHearingTestimony,
};

pub use babylon_practice_contract::{
    band_label, position_name, Band, BandCount, ContactOutcome, ContactPreview,
    CountyReviewProjection, GroupKind, LedgerLine, LedgerLineKind, PayMode, PositionEarned,
    PositionKey, PositionView,
};

pub use babylon_practice_contract::{
    OrganizerAgitationNotice, OrganizerAgreement, OrganizerAidCashStatus, OrganizerAidKind,
    OrganizerAidMaterialPostings, OrganizerAidOption, OrganizerAllocation, OrganizerChoice,
    OrganizerCollectionOutcome, OrganizerCollectionResolution, OrganizerCommand,
    OrganizerCommitment, OrganizerGiftConsent, OrganizerInquiry, OrganizerKnownAidPartner,
    OrganizerMeetingNotice, OrganizerMeetingOrder, OrganizerObservation, OrganizerOutcome,
    OrganizerPartnerFacts, OrganizerPartnerResponse, OrganizerPauseReason, OrganizerPosition,
    OrganizerPreview, OrganizerReceipt, OrganizerRefusal, OrganizerReport, OrganizerReportBasis,
    OrganizerReportCommodity, OrganizerServiceReport, OrganizerStandingWork, OrganizerStrikeCall,
    OrganizerStrikeNotice, OrganizerStrikePay, OrganizerView,
};

// The organizer's screen names the meeting's items, members, kinds and answers.
pub use babylon_practice_contract::{
    AgendaItemId, LiberalActKind, MeetingChoice, OrganizationMemberId, OrganizerMeetingNoticeItem,
    ORGANIZER_MEETING_ORDER_MAX_ITEMS,
};

// The organizer's screens name a detention and its answer, the cold ties, the strike fund, each stock of
// readiness and the nodes of the State's tree used on the organization (PER-403).
pub use babylon_practice_contract::{
    DetentionAnswer, OrganizerColdContactsNotice, OrganizerDetentionNotice, OrganizerStateNodeUse,
    OrganizerStrikeFund, OrganizerStrikeFundClosed, OrganizerStrikeFundFlows, ReadinessRow,
    TreeNodeId,
};

pub use crate::material_runtime::MaterialAdvanceStage as RuntimeAdvanceStage;
use babylon_kernel::clock::CampaignDuration;
use uuid::Uuid;

#[path = "organizer_status.rs"]
mod organizer_status;

pub const RUNTIME_SESSION_PROTOCOL_VERSION: u16 = 30;
pub const RUNTIME_SESSION_MAX_LINE_BYTES: usize = 1_048_576;

/// A lifecycle incarnation, distinct even when the same campaign is reopened.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuntimeSessionScope {
    pub epoch: u64,
    pub campaign_id: Option<String>,
}

/// Exact acknowledged durable tail; foundation has no committed tick hash.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuntimeSessionTail {
    pub resolve_tick: u64,
    pub tick_content_hash: Option<String>,
    /// The committed nominal world identity; the foundation has no tick hash.
    #[serde(deserialize_with = "required_nullable_world_hash")]
    pub world_hash: Option<String>,
}

fn required_nullable_world_hash<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    Option::<String>::deserialize(deserializer)
}

/// Closed wire selection of captured campaigns and explicit Michigan controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeSessionPreset {
    #[serde(rename = "national-world")]
    NationalWorld,
    #[serde(rename = "national-economy")]
    NationalEconomy,
    /// The national game with the class hypergraph of ADR342 switched on. An experiment: its
    /// foundation is refused until the class layer fits the stable graph state's byte limit.
    #[serde(rename = "national-world-classes")]
    NationalWorldClasses,
    #[serde(rename = "organize-in-wayne")]
    OrganizeInWayne,
    Standard,
    Delayed,
    #[serde(rename = "shared-freight-ample")]
    SharedFreightAmple,
    #[serde(rename = "shared-freight-constrained")]
    SharedFreightConstrained,
    #[serde(rename = "statewide-baseline")]
    StatewideBaseline,
    #[serde(rename = "statewide-freight-constraint")]
    StatewideFreightConstraint,
    #[serde(rename = "statewide-packaging-shortage")]
    StatewidePackagingShortage,
    #[serde(rename = "statewide-both")]
    StatewideBoth,
    #[serde(rename = "statewide-maintenance-baseline")]
    StatewideMaintenanceBaseline,
    #[serde(rename = "statewide-maintenance-labor-shortage")]
    StatewideMaintenanceLaborShortage,
    #[serde(rename = "statewide-maintenance-parts-shortage")]
    StatewideMaintenancePartsShortage,
    #[serde(rename = "statewide-maintenance-both")]
    StatewideMaintenanceBoth,
}
impl RuntimeSessionPreset {
    pub(super) const fn delivery(self) -> Option<MichiganDeliveryPreset> {
        Some(match self {
            Self::NationalWorld | Self::NationalEconomy | Self::NationalWorldClasses => {
                return None;
            }
            Self::OrganizeInWayne => MichiganDeliveryPreset::OrganizeInWayne,
            Self::Standard => MichiganDeliveryPreset::Standard,
            Self::Delayed => MichiganDeliveryPreset::Delayed,
            Self::SharedFreightAmple => MichiganDeliveryPreset::SharedFreightAmple,
            Self::SharedFreightConstrained => MichiganDeliveryPreset::SharedFreightConstrained,
            Self::StatewideBaseline => MichiganDeliveryPreset::StatewideBaseline,
            Self::StatewideFreightConstraint => MichiganDeliveryPreset::StatewideFreightConstraint,
            Self::StatewidePackagingShortage => MichiganDeliveryPreset::StatewidePackagingShortage,
            Self::StatewideBoth => MichiganDeliveryPreset::StatewideBoth,
            Self::StatewideMaintenanceBaseline => {
                MichiganDeliveryPreset::StatewideMaintenanceBaseline
            }
            Self::StatewideMaintenanceLaborShortage => {
                MichiganDeliveryPreset::StatewideMaintenanceLaborShortage
            }
            Self::StatewideMaintenancePartsShortage => {
                MichiganDeliveryPreset::StatewideMaintenancePartsShortage
            }
            Self::StatewideMaintenanceBoth => MichiganDeliveryPreset::StatewideMaintenanceBoth,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum RuntimeSessionTarget {
    New {
        campaign_id: String,
        preset: RuntimeSessionPreset,
        /// The number the game's dice are rolled from. Without one the game rolls
        /// [`crate::michigan_content::FIXED_SEED`], so runs that are compared play the same dice.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seed: Option<i64>,
    },
    Open {
        campaign_id: String,
    },
}
impl RuntimeSessionTarget {
    pub(super) fn campaign(&self) -> Result<CampaignId, RuntimeSessionErrorCode> {
        let (Self::New { campaign_id, .. } | Self::Open { campaign_id }) = self;
        let id =
            Uuid::parse_str(campaign_id).map_err(|_| RuntimeSessionErrorCode::InvalidRequest)?;
        if id.is_nil() || id.to_string() != *campaign_id {
            return Err(RuntimeSessionErrorCode::InvalidRequest);
        }
        Ok(CampaignId::from_uuid(id))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum RuntimeSessionRequest {
    Switch {
        protocol_version: u16,
        request_id: u64,
        scope: RuntimeSessionScope,
        target: RuntimeSessionTarget,
    },
    PreviewOrganizer {
        protocol_version: u16,
        request_id: u64,
        scope: RuntimeSessionScope,
        command: OrganizerCommand,
    },
    SubmitOrganizer {
        protocol_version: u16,
        request_id: u64,
        scope: RuntimeSessionScope,
        command: OrganizerCommand,
    },
    ConfigureOrganizerStanding {
        protocol_version: u16,
        request_id: u64,
        scope: RuntimeSessionScope,
        command: OrganizerCommand,
    },
    /// Withdraw the accepted ruling that waits for the next period, named by its commitment, so
    /// that another may be submitted in its place. A ruling its period consumed stays.
    WithdrawOrganizer {
        protocol_version: u16,
        request_id: u64,
        scope: RuntimeSessionScope,
        commitment_id: [u8; 32],
    },
    OrganizerStatus {
        protocol_version: u16,
        request_id: u64,
        scope: RuntimeSessionScope,
    },
    Advance {
        protocol_version: u16,
        request_id: u64,
        scope: RuntimeSessionScope,
        expected_tail: RuntimeSessionTail,
    },
    /// Keep playing past the completed campaign's final period, which stays its verdict period
    /// (ADR370). The choice is durable; the expected tail is the final period.
    ContinueCampaign {
        protocol_version: u16,
        request_id: u64,
        scope: RuntimeSessionScope,
        expected_tail: RuntimeSessionTail,
    },
    RefreshArchive {
        protocol_version: u16,
        request_id: u64,
        scope: RuntimeSessionScope,
    },
    Stop {
        protocol_version: u16,
        request_id: u64,
        scope: RuntimeSessionScope,
    },
}
impl RuntimeSessionRequest {
    pub(super) const fn header(&self) -> (u16, u64, &RuntimeSessionScope) {
        match self {
            Self::PreviewOrganizer {
                protocol_version,
                request_id,
                scope,
                ..
            }
            | Self::SubmitOrganizer {
                protocol_version,
                request_id,
                scope,
                ..
            }
            | Self::ConfigureOrganizerStanding {
                protocol_version,
                request_id,
                scope,
                ..
            }
            | Self::WithdrawOrganizer {
                protocol_version,
                request_id,
                scope,
                ..
            }
            | Self::OrganizerStatus {
                protocol_version,
                request_id,
                scope,
            }
            | Self::Switch {
                protocol_version,
                request_id,
                scope,
                ..
            }
            | Self::Advance {
                protocol_version,
                request_id,
                scope,
                ..
            }
            | Self::ContinueCampaign {
                protocol_version,
                request_id,
                scope,
                ..
            }
            | Self::RefreshArchive {
                protocol_version,
                request_id,
                scope,
            }
            | Self::Stop {
                protocol_version,
                request_id,
                scope,
            } => (*protocol_version, *request_id, scope),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum RuntimeSessionResponse {
    Hello {
        protocol_version: u16,
        scope: RuntimeSessionScope,
    },
    Switching {
        request_id: u64,
        previous_scope: RuntimeSessionScope,
        scope: RuntimeSessionScope,
    },
    Ready {
        request_id: u64,
        scope: RuntimeSessionScope,
        foundation_digest: String,
        duration: CampaignDuration,
        /// The player chose to keep playing past the finite duration's final period, which
        /// stays its verdict period (ADR370).
        continued: bool,
        organizer: bool,
        /// The number the game's dice are rolled from. A new game founded with it rolls the same dice.
        seed: i64,
        tail: RuntimeSessionTail,
    },
    OrganizerPreview {
        request_id: u64,
        scope: RuntimeSessionScope,
        preview: OrganizerPreview,
    },
    OrganizerAccepted {
        request_id: u64,
        scope: RuntimeSessionScope,
        commitment: OrganizerCommitment,
    },
    /// The ruling a withdrawal removed; the next period has none until another is accepted.
    OrganizerWithdrawn {
        request_id: u64,
        scope: RuntimeSessionScope,
        commitment: OrganizerCommitment,
    },
    OrganizerStatus {
        request_id: u64,
        scope: RuntimeSessionScope,
        #[serde(with = "organizer_status")]
        snapshot: Box<OrganizerSnapshot>,
    },
    AdvanceProgress {
        request_id: u64,
        scope: RuntimeSessionScope,
        resolve_tick: u64,
        stage: RuntimeAdvanceStage,
    },
    Committed {
        request_id: u64,
        scope: RuntimeSessionScope,
        tail: RuntimeSessionTail,
    },
    /// The choice to keep playing past the final period is durable; play goes on from `tail`.
    Continued {
        request_id: u64,
        scope: RuntimeSessionScope,
        tail: RuntimeSessionTail,
    },
    ArchiveProgress {
        request_id: Option<u64>,
        scope: RuntimeSessionScope,
        durable_tick: u64,
        verified_tick: u64,
    },
    Error {
        request_id: Option<u64>,
        scope: RuntimeSessionScope,
        code: RuntimeSessionErrorCode,
        tail: Option<RuntimeSessionTail>,
    },
    Stopped {
        request_id: u64,
        scope: RuntimeSessionScope,
    },
}

#[cfg(test)]
mod selection_tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn national_selection_has_no_michigan_fallback_or_open_override() {
        for (name, preset) in [
            ("national-world", RuntimeSessionPreset::NationalWorld),
            ("national-economy", RuntimeSessionPreset::NationalEconomy),
            (
                "national-world-classes",
                RuntimeSessionPreset::NationalWorldClasses,
            ),
        ] {
            let wire = serde_json::json!(name);
            assert_eq!(
                serde_json::to_value(preset).expect("preset wire name"),
                wire
            );
            assert_eq!(
                serde_json::from_value::<RuntimeSessionPreset>(wire).expect("national preset"),
                preset
            );
            assert_eq!(preset.delivery(), None);
            assert!(
                serde_json::from_value::<RuntimeSessionTarget>(serde_json::json!({
                    "type": "open", "campaign_id": Uuid::from_u128(7).to_string(), "preset": name
                }))
                .is_err()
            );
        }
        assert_eq!(
            RuntimeSessionPreset::Standard.delivery(),
            Some(MichiganDeliveryPreset::Standard)
        );
        for selection in [
            "national",
            "National-world",
            "national_world",
            "national-world ",
            "national_economy",
            "national-world-class",
            "national_world_classes",
        ] {
            assert!(
                serde_json::from_value::<RuntimeSessionPreset>(serde_json::json!(selection))
                    .is_err()
            );
        }
    }
}

#[test]
fn advance_progress_current_wire_is_closed_and_versioned() {
    assert_eq!(RUNTIME_SESSION_PROTOCOL_VERSION, 30);
    assert!(
        serde_json::from_value::<RuntimeSessionTail>(serde_json::json!({
            "resolve_tick": 0, "tick_content_hash": null
        }))
        .is_err(),
        "the current tail requires its explicit nullable world identity"
    );
    let valid = r#"{"type":"advance_progress","request_id":2,"scope":{"epoch":1,"campaign_id":"00000000-0000-0000-0000-000000000001"},"resolve_tick":1,"stage":"preparing_commitments"}"#;
    let response: RuntimeSessionResponse =
        serde_json::from_str(valid).expect("current actual progress wire");
    assert_eq!(
        serde_json::to_value(response).expect("the value serializes to JSON"),
        serde_json::from_str::<serde_json::Value>(valid)
            .expect("the fixture world holds the addressed component")
    );
    assert!(serde_json::from_str::<RuntimeSessionResponse>(
        &valid.replace("preparing_commitments", "invented_stage")
    )
    .is_err());
    assert!(serde_json::from_str::<RuntimeSessionResponse>(
        &valid.replace(r#""resolve_tick":1"#, r#""resolve_tick":1,"percent":50"#)
    )
    .is_err());
}

#[test]
fn the_withdrawal_wire_names_the_ruling_and_is_closed() {
    let request = r#"{"type":"withdraw_organizer","protocol_version":30,"request_id":4,"scope":{"epoch":1,"campaign_id":"00000000-0000-0000-0000-000000000001"},"commitment_id":[7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7]}"#;
    let parsed: RuntimeSessionRequest =
        serde_json::from_str(request).expect("the current withdrawal wire");
    assert!(matches!(
        &parsed,
        RuntimeSessionRequest::WithdrawOrganizer {
            request_id: 4,
            commitment_id,
            ..
        } if *commitment_id == [7; 32]
    ));
    assert_eq!(parsed.header().0, RUNTIME_SESSION_PROTOCOL_VERSION);
    assert_eq!(
        serde_json::to_value(&parsed).expect("the request serializes to JSON"),
        serde_json::from_str::<serde_json::Value>(request).expect("the fixture is JSON")
    );
    assert!(
        serde_json::from_str::<RuntimeSessionRequest>(
            &request.replace(r#""request_id":4"#, r#""request_id":4,"command":null"#)
        )
        .is_err(),
        "a withdrawal carries no command"
    );
    assert!(serde_json::from_str::<RuntimeSessionRequest>(
        &request.replace("[7,7,7,7,", "[7,7,7,")
    )
    .is_err());
    assert_eq!(
        serde_json::to_value(RuntimeSessionErrorCode::OrganizerNotPending)
            .expect("the code serializes to JSON"),
        serde_json::json!("organizer_not_pending")
    );
}

#[test]
fn the_continuation_wire_names_the_final_tail_and_is_closed() {
    let request = r#"{"type":"continue_campaign","protocol_version":30,"request_id":5,"scope":{"epoch":1,"campaign_id":"00000000-0000-0000-0000-000000000001"},"expected_tail":{"resolve_tick":260,"tick_content_hash":null,"world_hash":null}}"#;
    let parsed: RuntimeSessionRequest =
        serde_json::from_str(request).expect("the current continuation wire");
    assert!(matches!(
        &parsed,
        RuntimeSessionRequest::ContinueCampaign {
            request_id: 5,
            expected_tail,
            ..
        } if expected_tail.resolve_tick == 260
    ));
    assert_eq!(parsed.header().0, RUNTIME_SESSION_PROTOCOL_VERSION);
    assert_eq!(
        serde_json::to_value(&parsed).expect("the request serializes to JSON"),
        serde_json::from_str::<serde_json::Value>(request).expect("the fixture is JSON")
    );
    assert!(serde_json::from_str::<RuntimeSessionRequest>(
        &request.replace(r#""request_id":5"#, r#""request_id":5,"final_period":260"#)
    )
    .is_err());
    let response = r#"{"type":"continued","request_id":5,"scope":{"epoch":1,"campaign_id":"00000000-0000-0000-0000-000000000001"},"tail":{"resolve_tick":260,"tick_content_hash":null,"world_hash":null}}"#;
    let parsed: RuntimeSessionResponse =
        serde_json::from_str(response).expect("the current continued wire");
    assert_eq!(
        serde_json::to_value(&parsed).expect("the response serializes to JSON"),
        serde_json::from_str::<serde_json::Value>(response).expect("the fixture is JSON")
    );
    let ready = r#"{"type":"ready","request_id":1,"scope":{"epoch":1,"campaign_id":"00000000-0000-0000-0000-000000000001"},"foundation_digest":"00","duration":{"kind":"finite","final_period":260},"organizer":true,"tail":{"resolve_tick":260,"tick_content_hash":null,"world_hash":null}}"#;
    assert!(
        serde_json::from_str::<RuntimeSessionResponse>(ready).is_err(),
        "Ready names whether play continued"
    );
    assert!(
        serde_json::from_str::<RuntimeSessionResponse>(&ready.replace(
            r#""organizer":true"#,
            r#""continued":true,"organizer":true"#
        ))
        .is_err(),
        "Ready names the number the campaign's dice are rolled from"
    );
    assert!(
        serde_json::from_str::<RuntimeSessionResponse>(&ready.replace(
            r#""organizer":true"#,
            r#""continued":true,"organizer":true,"seed":319"#
        ))
        .is_ok()
    );
}

#[test]
fn a_new_campaign_names_its_seed_or_leaves_it_out() {
    let named = r#"{"type":"new","campaign_id":"00000000-0000-0000-0000-000000000001","preset":"national-world","seed":482913}"#;
    for (wire, expected) in [
        (named.to_owned(), Some(482_913)),
        (named.replace(r#","seed":482913"#, ""), None),
    ] {
        let target: RuntimeSessionTarget =
            serde_json::from_str(&wire).expect("the current new-campaign wire");
        assert!(matches!(
            &target,
            RuntimeSessionTarget::New { seed, .. } if *seed == expected
        ));
        assert_eq!(
            serde_json::to_string(&target).expect("the target serializes to JSON"),
            wire,
            "a campaign without a named seed says nothing of one"
        );
    }
}

#[cfg(test)]
#[path = "money_wire_tests.rs"]
mod money_wire_tests;
