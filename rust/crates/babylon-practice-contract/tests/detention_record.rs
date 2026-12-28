//! Behavior contract for City PD's detention decision on the wire (schema v3)
//! and for its saved detention record (ADR344 R1 and R2, PER-385).

use std::collections::{BTreeMap, BTreeSet};

use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    CityPdDecision, CityPdDecisionReceipt, CityPdDetentionIntent, CityPdDetentionRecord,
    CityPdError, Detention, DetentionDecision, DetentionRecordError, DetentionTerms,
    DetentionWatch, DocumentableLead, DocumentedLead, DocumentedRecord, EventCost, EventId,
    ForceKind, HeldDetention, LiberalActKind, OrganizationMemberId, ParticipantStanding,
    PendingDetention, RankedParticipant, CITY_PD_DETENTION_SCHEMA_VERSION, CITY_PD_SCHEMA_VERSION,
    DETENTION_WATCH_PERIODS,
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
        support_hourly_micros: 5_000_000,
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
            recent_records: 0,
            new_ties: 0,
            new_acts: 1,
            former_member: false,
        },
        RankedParticipant {
            participant_id: member(3),
            organization_id: ORGANIZATION,
            documented_ties: 1,
            recent_records: 0,
            new_ties: 0,
            new_acts: 1,
            former_member: false,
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
        roll: None,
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
        records: vec![],
        watch: None,
        pending: Some(pending()),
        held: vec![HeldDetention {
            detention: Detention {
                participant_id: member(3),
                organization_id: ORGANIZATION,
                from_period: 3,
                periods: 3,
                supported_at: Some(4),
                force: None,
            },
            drawn: drawn(3),
            outcome_event: Some(EventId([8; 32])),
        }],
        forces: vec![],
        captured: vec![],
        first_detentions: BTreeMap::new(),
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
fn the_record_keeps_each_forces_first_detention_and_says_who_detained_before_a_period() {
    let plain = record();
    let bytes = practice_contract::encode_city_pd_detention_record(&plain).expect("it encodes");
    assert!(
        !String::from_utf8_lossy(&bytes).contains("first_detentions"),
        "a record no force has detained in keeps its bytes"
    );
    assert!(plain.detained_before(9).is_empty());
    let detained = CityPdDetentionRecord {
        first_detentions: BTreeMap::from([(ForceKind::CityPd, 3), (ForceKind::StatePolice, 6)]),
        ..record()
    };
    let bytes = practice_contract::encode_city_pd_detention_record(&detained).expect("it encodes");
    assert_eq!(
        practice_contract::decode_city_pd_detention_record(&bytes).expect("it decodes"),
        detained
    );
    assert!(
        detained.detained_before(3).is_empty(),
        "the organization has not yet outlasted a detention that begins in the period"
    );
    assert_eq!(
        detained.detained_before(4),
        BTreeSet::from([ForceKind::CityPd])
    );
    assert_eq!(
        detained.detained_before(7),
        BTreeSet::from([ForceKind::CityPd, ForceKind::StatePolice])
    );
}

#[test]
fn the_record_refuses_bad_terms_a_misordered_file_and_a_held_row_that_is_not_its_draw() {
    let mut negative = record();
    negative.terms.support_hourly_micros = -1;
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
        practice_contract::documented_participants(&file, &[], Some(member(3)), None, 4)
            .expect("the counts fit");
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
        practice_contract::documented_participants(&[], &[], None, None, 4)
            .expect("an empty file")
            .is_empty(),
        "a member no lead names is not in the file"
    );
}

const fn named(tail: u8, record: u8, acquired_period: u64) -> DocumentedRecord {
    DocumentedRecord {
        member: OrganizationMemberId::from_bytes(member(tail)),
        record: [record; 32],
        organization_id: ORGANIZATION,
        acquired_period,
    }
}

// At the Wayne count one public record could name 188 different members.
// Dense identities put even 18 such records over one MiB in canonical JSON.
fn election_file(periods: u8) -> CityPdDetentionRecord {
    let mut file = CityPdDetentionRecord::opening(terms());
    for member_id in 1..=188 {
        let mut id = [255; 32];
        id[31] = member_id;
        for event in 1..=periods {
            let mut digest = [255; 32];
            digest[31] = event;
            file.records.push(DocumentedRecord {
                member: OrganizationMemberId::from_bytes(id),
                record: digest,
                organization_id: ORGANIZATION,
                acquired_period: 34 + u64::from(event),
            });
        }
    }
    file
}

#[test]
fn the_election_file_keeps_every_name_past_the_count_and_the_vote() {
    for periods in [18, 24] {
        let file = election_file(periods);
        let bytes = practice_contract::encode_city_pd_detention_record(&file)
            .expect("every public record fits alongside the current decisions");
        assert!(bytes.len() > 1024 * 1024);
        let reopened = practice_contract::decode_city_pd_detention_record(&bytes)
            .expect("read all names after restart");
        assert_eq!(reopened, file);
        let members = practice_contract::documented_participants(
            &[],
            &reopened.records,
            None,
            None,
            34 + u64::from(periods),
        )
        .expect("weigh the full history");
        assert_eq!(members.len(), 188);
        for row in members {
            assert_eq!(row.public_activities, u64::from(periods));
            assert_eq!(row.recent_records, DETENTION_WATCH_PERIODS);
            assert_eq!(row.new_ties, 0, "old ties do not become new again");
        }
    }
}

#[test]
fn the_history_allowance_does_not_expand_one_public_record() {
    let mut file = CityPdDetentionRecord::opening(terms());
    for i in 1..=practice_contract::CITY_PD_MAX_ROWS + 1 {
        let mut id = [255; 32];
        id[..size_of::<usize>()].copy_from_slice(&i.to_be_bytes());
        file.records.push(DocumentedRecord {
            member: OrganizationMemberId::from_bytes(id),
            ..named(1, 21, 4)
        });
    }
    assert_eq!(
        practice_contract::encode_city_pd_detention_record(&file),
        Err(DetentionRecordError::SizeLimit)
    );
}

#[test]
fn the_extra_space_for_names_cannot_be_spent_on_meeting_leads() {
    let mut file = election_file(18);
    for i in 1..=practice_contract::CITY_PD_MAX_ROWS {
        let mut row = lead(1, LiberalActKind::LooseTalk, 255);
        row.lead.evidence[..size_of::<usize>()].copy_from_slice(&i.to_be_bytes());
        file.file.push(row);
    }
    assert_eq!(
        practice_contract::encode_city_pd_detention_record(&file),
        Err(DetentionRecordError::SizeLimit)
    );
}

#[test]
fn a_captured_record_documents_the_member_it_names_and_counts_as_yield_for_three_periods() {
    let records = [named(5, 21, 4), named(5, 22, 6), named(9, 23, 6)];
    let yields = |period| {
        practice_contract::documented_participants(&[], &records, None, None, period)
            .expect("the counts fit")
            .iter()
            .map(|row| {
                (
                    row.participant_id,
                    row.public_activities,
                    row.recent_records,
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        yields(6),
        vec![(member(5), 2, 2), (member(9), 1, 1)],
        "each record that names a member is one public activity of theirs"
    );
    assert_eq!(
        yields(4 + DETENTION_WATCH_PERIODS - 1)[0].2,
        2,
        "a record still counts in the last period of the window"
    );
    assert_eq!(
        yields(4 + DETENTION_WATCH_PERIODS)[0],
        (member(5), 2, 1),
        "a record three periods old documents the member but is no longer yield"
    );
    assert_eq!(yields(6 + DETENTION_WATCH_PERIODS)[0], (member(5), 2, 0));
    let with_lead = practice_contract::documented_participants(
        &[lead(5, LiberalActKind::LooseTalk, 2)],
        &records,
        Some(member(9)),
        None,
        6,
    )
    .expect("the counts fit");
    assert_eq!(
        (with_lead[0].contacts, with_lead[0].public_activities),
        (1, 2),
        "leads and records document one member together"
    );
    assert_eq!(with_lead[1].standing, ParticipantStanding::Organizer);
}

/// ADR361 R1.1: the two sides City PD weighs, from its own file.
#[test]
fn a_member_s_new_ties_are_the_people_first_named_beside_them_and_new_acts_are_theirs() {
    // Record 21 names members 5, 7 and 9 in period 4; record 22 names 5 and 7 again in period 6, and record 23
    // names 5 alone.
    let records = [
        named(5, 21, 4),
        named(5, 22, 6),
        named(5, 23, 6),
        named(7, 21, 4),
        named(7, 22, 6),
        named(9, 21, 4),
    ];
    let leads = [
        lead(5, LiberalActKind::LooseTalk, 2),
        lead(9, LiberalActKind::ActedWithoutDecision, 3),
    ];
    let sides = |leads: &[DocumentedLead], period| {
        practice_contract::documented_participants(leads, &records, None, None, period)
            .expect("the counts fit")
            .iter()
            .map(|row| (row.participant_id, row.new_ties, row.new_acts))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        sides(&[], 6),
        [(member(5), 2, 3), (member(7), 2, 2), (member(9), 2, 1)],
        "a person met twice is one tie"
    );
    assert_eq!(
        sides(&[], 4 + DETENTION_WATCH_PERIODS),
        [(member(5), 0, 2), (member(7), 0, 1), (member(9), 0, 0)],
        "a tie first linked before the window is no longer yield, though a later record repeats it"
    );
    let first_leads = leads[0].acquired_period;
    let with_leads =
        practice_contract::documented_participants(&leads, &[], None, None, first_leads)
            .expect("the counts fit");
    assert_eq!(
        with_leads
            .iter()
            .map(|row| (row.participant_id, row.new_ties, row.new_acts))
            .collect::<Vec<_>>(),
        [(member(5), 1, 0), (member(9), 0, 1)],
        "loose talk is a contact, and an act nobody decided is a public activity"
    );
}

#[test]
fn the_record_keeps_named_records_and_a_watch_and_refuses_a_watch_it_cannot_have() {
    let mut watching = record();
    watching.pending = None;
    watching.records = vec![named(5, 21, 4), named(5, 22, 4), named(9, 23, 3)];
    let mut ranking = ranking();
    for row in &mut ranking {
        row.new_ties = 1;
    }
    watching.watch = Some(DetentionWatch { period: 4, ranking });
    let bytes = practice_contract::encode_city_pd_detention_record(&watching).expect("it encodes");
    assert_eq!(
        practice_contract::decode_city_pd_detention_record(&bytes).expect("it decodes"),
        watching
    );
    assert_eq!(
        watching.known_members(),
        3,
        "a member only a record names is known too"
    );

    let mut both = watching.clone();
    both.pending = Some(pending());
    assert_eq!(
        practice_contract::validate_city_pd_detention_record(&both),
        Err(DetentionRecordError::Watch),
        "City PD watches or detains at one close, never both"
    );
    let mut dry = watching.clone();
    dry.watch.as_mut().expect("the watch").ranking[1].new_ties = 0;
    assert_eq!(
        practice_contract::validate_city_pd_detention_record(&dry),
        Err(DetentionRecordError::Watch),
        "City PD does not watch a member whose acts outrun the yield"
    );
    let mut misordered = watching.clone();
    misordered.records.swap(0, 1);
    assert_eq!(
        practice_contract::validate_city_pd_detention_record(&misordered),
        Err(DetentionRecordError::File)
    );
    let mut yielding = record();
    let mut pending_row = pending();
    pending_row.ranking[0].new_ties = 1;
    yielding.pending = Some(pending_row);
    assert_eq!(
        practice_contract::validate_city_pd_detention_record(&yielding),
        Err(DetentionRecordError::Pending),
        "City PD does not detain a member who still leads it to somebody new"
    );
}
