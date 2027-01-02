//! To whom or what each choice of the organizer is done (ADR420 K4).

use babylon_practice_contract::{
    EventActor, EventTarget, OrganizationMemberId, OrganizerActParties, OrganizerChoice,
    OrganizerConfig, OrganizerEngagement, OrganizerHearingMandate, OrganizerHearingOffer,
    OrganizerInquiry, OrganizerMemberHours, OrganizerOutcome, OrganizerPartnerResponse,
    OrganizerReceipt, OrganizerStrikeTerms, Road, ENGAGEMENT_HAND_MAX, ENGAGEMENT_PLAY_MAX,
};

use super::{aid, hearing, support};

const CITY_PD: u64 = 94;
const COUNTY: u64 = 77;
const OWN: OrganizerStrikeTerms = OrganizerStrikeTerms {
    site_id: [0x51; 32],
    unit_id: [0x52; 32],
};
const ANOTHER: OrganizerStrikeTerms = OrganizerStrikeTerms {
    site_id: [0x61; 32],
    unit_id: [0x52; 32],
};
const CELL: u64 = 0x0872_8308_28ff_ffff;

fn config() -> OrganizerConfig {
    let mut config = aid::captured();
    config.strike = Some(OWN);
    config.hearing = hearing::config(
        OrganizerHearingMandate::EitherProceduralOffer,
        OrganizerHearingMandate::EitherProceduralOffer,
    )
    .hearing;
    config
}

fn receipt(choice: OrganizerChoice) -> OrganizerReceipt {
    OrganizerReceipt {
        receipt_id: [1; 32],
        commitment_id: Some([2; 32]),
        actor_id: support::config().controlled_actor_id,
        period: 6,
        choice,
        standing_work: false,
        outcome: OrganizerOutcome::InsufficientTime,
        hours_spent: 0,
        partner_actor_id: None,
        partner_response: OrganizerPartnerResponse::NotRequested,
        observation_ids: vec![],
        contact_product_id: None,
        time_use: vec![],
    }
}

fn organization(id: u64) -> EventTarget {
    EventTarget::Actor(EventActor::Organization(id))
}

fn agency(id: u64) -> EventTarget {
    EventTarget::Actor(EventActor::StateApparatus(id))
}

fn engagement() -> OrganizerChoice {
    OrganizerChoice::Engage(OrganizerEngagement {
        site: CELL,
        deck: [3; 32],
        hand: [0; ENGAGEMENT_HAND_MAX],
        plays: [0; ENGAGEMENT_PLAY_MAX],
        auto: true,
        seeks_faction: false,
    })
}

fn candidacy() -> OrganizerChoice {
    OrganizerChoice::FileCandidacy {
        seat: 1,
        member: OrganizationMemberId::derive(101, [1; 32]),
        road: Road::WithoutAffiliation,
    }
}

/// A refused or short order names the same target as a paid one: the receipt here paid nothing.
#[test]
fn each_choice_names_whom_or_what_it_is_done_to() {
    let config = config();
    let parties = OrganizerActParties {
        standing_call: Some(ANOTHER),
        city_pd: Some(CITY_PD),
        county_administration: Some(COUNTY),
        ..OrganizerActParties::of(&config)
    };
    let itself = organization(config.controlled_actor_id);
    let call = |workplace| OrganizerChoice::CallStrike {
        asked_steps: 1,
        workplace,
    };
    let cases = [
        (
            OrganizerChoice::Inquiry(OrganizerInquiry::WorkLost),
            OWN.into(),
        ),
        (
            OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(ANOTHER)),
            ANOTHER.into(),
        ),
        (
            OrganizerChoice::OrganizeAt { workplace: ANOTHER },
            ANOTHER.into(),
        ),
        (call(None), OWN.into()),
        (call(Some(ANOTHER)), ANOTHER.into()),
        (OrganizerChoice::WithdrawStrike, ANOTHER.into()),
        (OrganizerChoice::LocalAid, organization(105)),
        (OrganizerChoice::RemoteAid, organization(106)),
        (OrganizerChoice::Reinforce, organization(102)),
        (OrganizerChoice::Hold, organization(103)),
        (OrganizerChoice::ResumeStanding, organization(103)),
        (
            OrganizerChoice::InviteToHearing(OrganizerHearingOffer::ClaimantOnly),
            organization(hearing::CLAIMANT),
        ),
        (
            OrganizerChoice::Agitate { site: CELL },
            EventTarget::Households,
        ),
        (
            OrganizerChoice::Canvass { site: CELL },
            EventTarget::Households,
        ),
        (
            OrganizerChoice::MeetTenants { landlord: 211 },
            EventTarget::Households,
        ),
        (
            OrganizerChoice::CallRentStrike { landlord: 211 },
            organization(211),
        ),
        (
            OrganizerChoice::EndRentStrike { landlord: 211 },
            organization(211),
        ),
        (engagement(), agency(CITY_PD)),
        (candidacy(), agency(COUNTY)),
        (OrganizerChoice::Collect, itself),
        (OrganizerChoice::PauseStanding, itself),
        (OrganizerChoice::DeclareDoctrine { node: [4; 32] }, itself),
        (
            OrganizerChoice::SendMembers {
                to: OrganizerMemberHours::Doors,
            },
            itself,
        ),
    ];
    for (choice, target) in cases {
        assert_eq!(parties.target(&receipt(choice)), target, "{choice:?}");
    }
}

#[test]
fn an_act_whose_other_side_the_campaign_does_not_keep_is_on_the_organization_itself() {
    let config = support::config();
    let parties = OrganizerActParties::of(&config);
    let itself = organization(config.controlled_actor_id);
    for choice in [
        OrganizerChoice::Inquiry(OrganizerInquiry::WorkLost),
        OrganizerChoice::WithdrawStrike,
        OrganizerChoice::LocalAid,
        OrganizerChoice::InviteToHearing(OrganizerHearingOffer::ClaimantOnly),
        engagement(),
        candidacy(),
    ] {
        assert_eq!(parties.target(&receipt(choice)), itself, "{choice:?}");
    }
    assert_eq!(
        babylon_practice_contract::own_workplace_target(&config),
        itself
    );
}
