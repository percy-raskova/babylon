//! Behavior contract for City PD's detention decision on the wire (schema v3)
//! and for its saved detention record (ADR344 R1 and R2, PER-385).

use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    CityPdDecision, CityPdDecisionReceipt, CityPdDetentionIntent, CityPdDetentionRecord,
    CityPdError, Detention, DetentionDecision, DetentionRecordError, DetentionTerms,
    DocumentableLead, DocumentedLead, EventCost, HeldDetention, LiberalActKind,
    OrganizationMemberId, ParticipantStanding, PendingDetention, RankedParticipant,
    CITY_PD_DETENTION_SCHEMA_VERSION, CITY_PD_SCHEMA_VERSION,
};

const ORGANIZATION: u64 = 41;
const PRICE: EventCost = EventCost {
    hours: 24,
    money_micros: 576_000_000,
};
const AVAILABLE: EventCost = EventCost {
    hours: 100,
    money_micros: 2_400_000_000,
};

const fn terms() -> DetentionTerms {
    DetentionTerms {
        price: PRICE,
        support_micros: 40_000_000,
    }
}

const fn member(tail: u8) -> [u8; 32] {
    let mut identity = [0; 32];
    identity[31] = tail;
    identity
}

const fn lead(tail: u8, kind: LiberalActKind, evidence: u8) -> DocumentedLead {
    DocumentedLead {
        lead: DocumentableLead {
            member: OrganizationMemberId::from_bytes(member(tail)),
            kind,
            evidence: [evidence; 32],
        },
        organization_id: ORGANIZATION,
        acquired_period: 2,
    }
}

fn ranking() -> Vec<RankedParticipant> {
    vec![
        RankedParticipant {
            participant_id: member(5),
            organization_id: ORGANIZATION,
            documented_ties: 2,
        },
        RankedParticipant {
            participant_id: member(3),
            organization_id: ORGANIZATION,
            documented_ties: 1,
        },
    ]
}

/// A detention decision of period 4 for the best-documented of [`ranking`].
fn pending() -> PendingDetention {
    let ranking = ranking();
    let decision = DetentionDecision::Detain {
        target: ranking[0],
        ranking: ranking.clone(),
    };
    let ranking_digest = practice_contract::detention_decision_digest(&decision, AVAILABLE, PRICE);
    let mut intent = CityPdDetentionIntent {
        intent_id: [0; 32],
        schema_version: CITY_PD_DETENTION_SCHEMA_VERSION,
        campaign_id: [1; 16],
        actor_id: 7,
        authority_id: [2; 16],
        config_digest: [3; 32],
        target_member_id: member(5),
        organization_id: ORGANIZATION,
        ranking_digest,
        source_period: 4,
        resolve_period: 5,
        price_hours: PRICE.hours,
        price_micros: PRICE.money_micros,
    };
    intent.intent_id =
        practice_contract::city_pd_detention_intent_id(&intent).expect("the intent has an id");
    let mut receipt = CityPdDecisionReceipt {
        decision_id: [0; 32],
        campaign_id: [1; 16],
        actor_id: 7,
        period: 4,
        decision_basis_digest: ranking_digest,
        decision: CityPdDecision::Detain(intent),
    };
    receipt.decision_id =
        practice_contract::city_pd_decision_id(&receipt).expect("the decision has an id");
    PendingDetention {
        decision: receipt,
        ranking,
        available: AVAILABLE,
    }
}

/// A draw whose length is `periods`.
const fn drawn(periods: u64) -> u64 {
    periods - 1
}

fn record() -> CityPdDetentionRecord {
    CityPdDetentionRecord {
        terms: terms(),
        file: vec![
            lead(3, LiberalActKind::LooseTalk, 1),
            lead(5, LiberalActKind::LooseTalk, 2),
            lead(5, LiberalActKind::ActedWithoutDecision, 3),
        ],
        pending: Some(pending()),
        held: vec![HeldDetention {
            detention: Detention {
                participant_id: member(3),
                organization_id: ORGANIZATION,
                from_period: 3,
                periods: 3,
                supported_at: Some(4),
            },
            drawn: drawn(3),
        }],
    }
}

fn redigest(mut pending: PendingDetention) -> PendingDetention {
    pending.decision.decision_id =
        practice_contract::city_pd_decision_id(&pending.decision).expect("the decision has an id");
    pending
}

#[test]
fn a_detention_decision_is_schema_three_and_reads_back_from_its_canonical_bytes() {
    let decision = pending().decision;
    assert_eq!(CITY_PD_DETENTION_SCHEMA_VERSION, 3);
    assert_eq!(
        CITY_PD_SCHEMA_VERSION, 2,
        "the config and the visit keep their schema, so a world with no detention keeps its bytes"
    );
    let bytes = practice_contract::encode_city_pd_decision(&decision).expect("it encodes");
    let text = String::from_utf8(bytes.clone()).expect("the wire form is text");
    assert!(text.contains("\"kind\":\"detain\""));
    assert!(text.contains("\"schema_version\":3"));
    assert!(text.contains("\"price_hours\":24"));
    assert!(text.contains("\"price_micros\":\"576000000\""));
    assert_eq!(
        practice_contract::decode_city_pd_decision(&bytes).expect("it decodes"),
        decision
    );
}

/// One way to spoil a detention intent, and the refusal it earns.
type SpoiledIntent = (fn(&mut CityPdDetentionIntent), CityPdError);

#[test]
fn a_detention_decision_is_refused_for_a_wrong_schema_target_or_digest() {
    let cases: [SpoiledIntent; 5] = [
        (
            |intent| intent.schema_version = CITY_PD_SCHEMA_VERSION,
            CityPdError::UnsupportedSchema,
        ),
        (
            |intent| intent.target_member_id = [0; 32],
            CityPdError::InvalidId,
        ),
        (|intent| intent.price_micros = -1, CityPdError::InvalidPrice),
        (
            |intent| intent.resolve_period = 4,
            CityPdError::InvalidTiming,
        ),
        (
            |intent| intent.ranking_digest = [9; 32],
            CityPdError::InvalidIdentity,
        ),
    ];
    for (change, refusal) in cases {
        let mut decision = pending().decision;
        let CityPdDecision::Detain(intent) = &mut decision.decision else {
            panic!("the fixture decides a detention");
        };
        change(intent);
        if refusal != CityPdError::InvalidPrice {
            // A negative price does not serialize, so it has no identity to restate.
            intent.intent_id = practice_contract::city_pd_detention_intent_id(intent)
                .expect("the changed intent has an id");
        }
        if let Ok(id) = practice_contract::city_pd_decision_id(&decision) {
            decision.decision_id = id;
        }
        let refused = practice_contract::validate_city_pd_decision(&decision);
        assert_eq!(refused, Err(refusal));
    }
}

#[test]
fn the_record_reads_back_from_its_canonical_bytes_and_refuses_another_spelling() {
    let record = record();
    let bytes = practice_contract::encode_city_pd_detention_record(&record).expect("it encodes");
    assert_eq!(
        practice_contract::decode_city_pd_detention_record(&bytes).expect("it decodes"),
        record
    );
    let mut spaced = bytes.clone();
    spaced.push(b' ');
    assert_eq!(
        practice_contract::decode_city_pd_detention_record(&spaced),
        Err(DetentionRecordError::NonCanonical)
    );
    assert_eq!(
        practice_contract::decode_city_pd_detention_record(&bytes[1..]),
        Err(DetentionRecordError::Codec)
    );
    let opening = CityPdDetentionRecord::opening(terms());
    let bytes = practice_contract::encode_city_pd_detention_record(&opening).expect("it encodes");
    assert_eq!(
        practice_contract::decode_city_pd_detention_record(&bytes).expect("it decodes"),
        opening
    );
    assert_eq!(opening.known_members(), 0);
    assert_eq!(record.known_members(), 2);
}

#[test]
fn the_record_refuses_bad_terms_a_misordered_file_and_a_held_row_that_is_not_its_draw() {
    let mut negative = record();
    negative.terms.support_micros = -1;
    assert_eq!(
        practice_contract::validate_city_pd_detention_record(&negative),
        Err(DetentionRecordError::Terms)
    );
    let mut misordered = record();
    misordered.file.swap(0, 1);
    assert_eq!(
        practice_contract::validate_city_pd_detention_record(&misordered),
        Err(DetentionRecordError::File)
    );
    let mut repeated = record();
    repeated
        .file
        .push(lead(5, LiberalActKind::ActedWithoutDecision, 3));
    assert_eq!(
        practice_contract::validate_city_pd_detention_record(&repeated),
        Err(DetentionRecordError::File)
    );
    let mut longer = record();
    longer.held[0].detention.periods = 2;
    assert_eq!(
        practice_contract::validate_city_pd_detention_record(&longer),
        Err(DetentionRecordError::Held)
    );
    let mut early = record();
    early.held[0].detention.supported_at = Some(3);
    assert_eq!(
        practice_contract::validate_city_pd_detention_record(&early),
        Err(DetentionRecordError::Held)
    );
}

#[test]
fn the_record_refuses_a_decision_that_is_not_its_ranking_or_its_price() {
    let mut second_best = record();
    let mut pending_row = pending();
    pending_row.ranking.swap(0, 1);
    second_best.pending = Some(pending_row);
    assert_eq!(
        practice_contract::validate_city_pd_detention_record(&second_best),
        Err(DetentionRecordError::Pending)
    );
    let mut cheaper = record();
    cheaper.terms.price.hours = 23;
    assert_eq!(
        practice_contract::validate_city_pd_detention_record(&cheaper),
        Err(DetentionRecordError::Pending)
    );
    let mut poorer = record();
    let mut pending_row = pending();
    pending_row.available.hours = PRICE.hours - 1;
    poorer.pending = Some(redigest(pending_row));
    assert_eq!(
        practice_contract::validate_city_pd_detention_record(&poorer),
        Err(DetentionRecordError::Pending)
    );
    let mut visit = record();
    let mut pending_row = pending();
    pending_row.decision.decision = CityPdDecision::NoCases;
    visit.pending = Some(redigest(pending_row));
    assert_eq!(
        practice_contract::validate_city_pd_detention_record(&visit),
        Err(DetentionRecordError::Pending)
    );
}

#[test]
fn a_member_is_documented_by_the_leads_that_name_them_and_the_organizer_is_marked() {
    let file = record().file;
    let documented =
        practice_contract::documented_participants(&file, Some(member(3))).expect("the counts fit");
    assert_eq!(documented.len(), 2);
    assert_eq!(documented[0].participant_id, member(3));
    assert_eq!(documented[0].standing, ParticipantStanding::Organizer);
    assert_eq!(
        (
            documented[0].contacts,
            documented[0].commitments,
            documented[0].public_activities
        ),
        (1, 0, 0)
    );
    assert_eq!(documented[1].participant_id, member(5));
    assert_eq!(documented[1].standing, ParticipantStanding::Member);
    assert_eq!(documented[1].organization_id, ORGANIZATION);
    assert_eq!(
        (
            documented[1].contacts,
            documented[1].commitments,
            documented[1].public_activities
        ),
        (1, 0, 1)
    );
    assert!(
        practice_contract::documented_participants(&[], None)
            .expect("an empty file")
            .is_empty(),
        "a member no lead names is not in the file"
    );
}
