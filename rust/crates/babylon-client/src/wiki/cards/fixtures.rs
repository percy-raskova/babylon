//! Fixtures the live-kind cards share: a request of each kind, what the organization knows of an
//! agency, and one full-view period seeded with what play must never show (ADR354).

use babylon_persistence::identity::CampaignId;
use babylon_persistence::observer_reader::ObserverVisibility;
use babylon_persistence::{
    ArchivePageRef, ArchiveSubjectKind, CampaignActor, CampaignNames, CampaignWorkplace,
};
use babylon_practice_contract::{
    CausalEvent, DecisionKind, EventActor, EventCause, EventCost, EventDecision, EventKind,
    EventPractice, EventTarget, OrganizerStrikeTerms, PracticeId, COUNTY_DEBT_ORDER,
};
use uuid::Uuid;

use super::access::PeriodEventsRead;
use crate::ui::dossier_compose::DossierSegment;
use crate::wiki::card::{
    AgencyFacts, AgencyVisit, CardRequest, ClassReading, MethodUse, OrganizerKnowledge,
};

/// The identity of a case of City PD's file, as the outcome that opened it writes it.
pub(crate) const CASE_HEX: &str =
    "ca5eca5eca5eca5eca5eca5eca5eca5eca5eca5eca5eca5eca5eca5eca5eca5e";

/// The identity of a member City PD's file knows and detained, as the outcome writes it. The
/// organization's view names its members otherwise, so this spelling is the file's alone.
pub(crate) const FILE_MEMBER_HEX: &str =
    "f11ef11ef11ef11ef11ef11ef11ef11ef11ef11ef11ef11ef11ef11ef11ef11e";

/// The case that City PD opened, as a full-view page tells it: its identity stays in god mode.
pub(crate) const CASE_OPENED: &str = "case-opened-from-stoppage";

/// What a full-view page of the fixture shows and a known-only page must not: the case, the
/// member detained, and that City PD took up a method it has not used on the organization.
pub(crate) const HIDDEN_FROM_PLAY: [&str; 3] = [
    CASE_OPENED,
    "city-pd/detained/3-periods",
    "adopts a line of doctrine",
];

/// A value that only a decision's stored body holds. No card shows a body.
pub(crate) const FILE_BODY_MARK: &str = "file-member-in-body-0bad";

/// The method City PD has used on the organization, which the known view does name.
pub(crate) const USED_METHOD: &str = "Observe public activity";

pub(crate) fn subject(kind: ArchiveSubjectKind, id: &str) -> ArchivePageRef {
    ArchivePageRef::try_new(kind, id.to_owned())
        .expect("the authored fixture satisfies the constructor invariants")
}

fn request(subject: ArchivePageRef, known: OrganizerKnowledge) -> CardRequest {
    CardRequest {
        campaign: CampaignId::from_uuid(Uuid::nil()),
        subject,
        tick: 3,
        foundation: [0xab; 32],
        tick_hash: Some([0xcd; 32]),
        visibility: ObserverVisibility::KnownPreview,
        workplace_site: None,
        workplace_company: None,
        known,
        class_reading: ClassReading::NotAsked,
    }
}

/// The known-only page request of City PD, agency 94, at period 3.
pub(crate) fn agency_request(known: OrganizerKnowledge) -> CardRequest {
    request(subject(ArchiveSubjectKind::Agency, "94"), known)
}

/// The known-only page request of the stoppage organization 90 called in period 3.
pub(crate) fn stoppage_request(known: OrganizerKnowledge) -> CardRequest {
    request(subject(ArchiveSubjectKind::Stoppage, "90-3"), known)
}

/// The known-only page request of the labour aristocracy of Wayne County.
pub(crate) fn class_request() -> CardRequest {
    request(
        subject(ArchiveSubjectKind::Class, "26163-labour-aristocracy"),
        OrganizerKnowledge::NotAsked,
    )
}

/// What the organization knows of City PD: one method used, one visit, one member detained.
pub(crate) fn known_agency() -> OrganizerKnowledge {
    OrganizerKnowledge::Agency(AgencyFacts {
        methods: vec![MethodUse {
            name: USED_METHOD.into(),
            first_period: 2,
        }],
        visits: vec![AgencyVisit {
            period: 2,
            place: "Fixture workplace".into(),
        }],
        detentions: Some(vec![
            "Dale Brook \u{b7} taken in period 3 \u{b7} held for 2 more periods, counting this one \u{b7} free again in period 5".into(),
        ]),
    })
}

fn act(
    ordinal: u32,
    actor: EventActor,
    practice: Option<EventPractice>,
    target: EventTarget,
    causes: Vec<EventCause>,
) -> CausalEvent {
    CausalEvent {
        kind: EventKind::Act,
        actor: Some(actor),
        cell: None,
        practice,
        target: Some(target),
        site: None,
        causes,
        draws: vec![],
        writes: vec![],
        cost: EventCost::default(),
        period: 3,
        ordinal,
    }
}

fn outcome(ordinal: u32, after: &CausalEvent, written: String) -> CausalEvent {
    CausalEvent {
        kind: EventKind::Outcome,
        actor: None,
        cell: None,
        practice: None,
        target: None,
        site: None,
        causes: vec![EventCause::Event(after.event_id())],
        draws: vec![],
        writes: vec![written],
        cost: EventCost::default(),
        period: 3,
        ordinal,
    }
}

/// Period 3 as the full observer reads it. City PD, agency 94, adopts a method it has not
/// used on the organization, detains a member its file knows, and opens a case from the
/// stoppage organization 90 called. The county's administration, apparatus 77, acts too, and
/// the campaign holds no name for it.
pub(crate) fn full_period() -> PeriodEventsRead {
    let city_pd = EventActor::StateApparatus(94);
    let county_administration = EventActor::StateApparatus(77);
    let struck = OrganizerStrikeTerms {
        site_id: [0x51; 32],
        unit_id: [0x52; 32],
    };
    let workplace = EventTarget::from(struck);
    let adoption = act(
        0,
        city_pd,
        Some(EventPractice::TreeNode([0x7e; 32])),
        EventTarget::Actor(city_pd),
        vec![EventCause::Decision([0xd1; 32])],
    );
    let detention = act(
        1,
        city_pd,
        Some(EventPractice::TreeNode([0x5d; 32])),
        EventTarget::Member {
            organization: 90,
            member: [0x0a; 32],
        },
        vec![EventCause::Decision([0xd2; 32])],
    );
    let detained = outcome(
        2,
        &detention,
        format!("city-pd/detained/{FILE_MEMBER_HEX}/3-periods"),
    );
    let call = act(
        3,
        EventActor::Organization(90),
        Some(EventPractice::Practice(PracticeId::Strike)),
        workplace,
        vec![EventCause::Decision([0xd3; 32])],
    );
    let called = outcome(4, &call, "organizer/strike-call".to_owned());
    let case = act(
        5,
        city_pd,
        Some(EventPractice::TreeNode([0x7e; 32])),
        workplace,
        vec![
            EventCause::Event(call.event_id()),
            EventCause::Decision([0xd4; 32]),
        ],
    );
    let opened = outcome(6, &case, format!("city-pd/{CASE_OPENED}/{CASE_HEX}"));
    let mut county = act(
        7,
        county_administration,
        None,
        EventTarget::Actor(county_administration),
        vec![EventCause::Decision([0xd5; 32])],
    );
    county.writes = vec![COUNTY_DEBT_ORDER.to_owned()];
    PeriodEventsRead {
        period: 3,
        events: vec![
            adoption, detention, detained, call, called, case, opened, county,
        ],
        decisions: vec![EventDecision {
            digest: [0xd2; 32],
            kind: DecisionKind::CityPdDecision,
            body_json: format!(r#"{{"ranking":["{FILE_BODY_MARK}"]}}"#).into_bytes(),
        }],
        names: CampaignNames {
            actors: [
                (city_pd, "City PD"),
                (EventActor::Organization(90), "Workers' Collective"),
            ]
            .map(|(actor, name)| CampaignActor {
                actor,
                name: name.to_owned(),
            })
            .to_vec(),
            workplaces: vec![CampaignWorkplace {
                workplace: struck,
                name: "Harbor Foods".to_owned(),
            }],
        },
    }
}

/// Each row as one line of text.
pub(crate) fn lines(rows: &[Vec<DossierSegment>]) -> Vec<String> {
    rows.iter()
        .map(|row| row.iter().map(|segment| segment.text.as_str()).collect())
        .collect()
}

/// Every row, one line each.
pub(crate) fn text(rows: &[Vec<DossierSegment>]) -> String {
    lines(rows).join("\n")
}
