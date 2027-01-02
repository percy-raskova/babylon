use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{PublicVenueHistory, PublicVenuePolicy};

#[test]
fn authored_notice_is_stable_and_bound_to_policy_terms() {
    let policy = PublicVenuePolicy::new([1; 16], 2, 3, 4, [5; 16], 6, 3, [7; 32], [8; 32])
        .expect("public venue fixture supplies valid evidence");
    let first = practice_contract::initial_public_venue_notice(&policy)
        .expect("public venue fixture supplies valid evidence");
    let second = practice_contract::initial_public_venue_notice(&policy)
        .expect("public venue fixture supplies valid evidence");
    assert_eq!(first, second);
    assert_eq!(first.period, 0);
    assert_eq!(first.venue_id, policy.venue_id);
    assert_ne!(first.source_id, [0; 32]);
    let different = PublicVenuePolicy::new([1; 16], 2, 3, 4, [5; 16], 6, 3, [7; 32], [9; 32])
        .expect("public venue fixture supplies valid evidence");
    assert_ne!(
        first.source_id,
        practice_contract::initial_public_venue_notice(&different)
            .expect("public venue fixture supplies valid evidence")
            .source_id
    );
}

#[test]
fn history_refuses_duplicate_records_and_noncanonical_bytes() {
    let policy = PublicVenuePolicy::new([1; 16], 2, 3, 4, [5; 16], 6, 3, [7; 32], [8; 32])
        .expect("public venue fixture supplies valid evidence");
    let notice = practice_contract::initial_public_venue_notice(&policy)
        .expect("public venue fixture supplies valid evidence");
    let duplicated = PublicVenueHistory {
        policy: policy.clone(),
        records: vec![notice.clone(), notice.clone()],
    };
    assert!(practice_contract::encode_public_venue_history(&duplicated).is_err());
    let history = PublicVenueHistory {
        policy,
        records: vec![notice],
    };
    let bytes = practice_contract::encode_public_venue_history(&history)
        .expect("public venue fixture supplies valid evidence");
    assert_eq!(
        practice_contract::decode_public_venue_history(&bytes)
            .expect("public venue fixture supplies valid evidence"),
        history
    );
    let mut trailing = bytes;
    trailing.push(b' ');
    assert!(practice_contract::decode_public_venue_history(&trailing).is_err());
}

#[test]
fn individual_record_has_a_versioned_domain_and_rejects_foreign_bytes() {
    let policy = PublicVenuePolicy::new([1; 16], 2, 3, 4, [5; 16], 6, 3, [7; 32], [8; 32])
        .expect("public venue fixture supplies valid evidence");
    let notice = practice_contract::initial_public_venue_notice(&policy)
        .expect("public venue fixture supplies valid evidence");
    let bytes = practice_contract::encode_public_venue_record(&policy, &notice)
        .expect("public venue fixture supplies valid evidence");
    assert!(bytes.starts_with(b"babylon.public-venue.record.v1\0"));
    assert_eq!(
        practice_contract::decode_public_venue_record(&policy, &bytes)
            .expect("public venue fixture supplies valid evidence"),
        notice
    );
    let mut old = bytes.clone();
    old["babylon.public-venue.record.v".len()] = b'0';
    assert!(practice_contract::decode_public_venue_record(&policy, &old).is_err());
    let mut changed = notice.clone();
    changed.period = 1;
    assert!(practice_contract::encode_public_venue_record(&policy, &changed).is_err());
    let mut trailing = bytes;
    trailing.push(b' ');
    assert!(practice_contract::decode_public_venue_record(&policy, &trailing).is_err());
}

#[test]
fn organizer_identity_helpers_preserve_existing_receipt_and_product_bytes() {
    let commitment = [
        103, 153, 56, 40, 70, 167, 1, 91, 168, 253, 143, 189, 133, 58, 180, 99, 206, 153, 255, 167,
        99, 83, 159, 102, 246, 104, 73, 112, 210, 22, 208, 136,
    ];
    let expected_receipt = [
        150, 51, 167, 26, 122, 161, 207, 221, 116, 101, 187, 83, 81, 199, 254, 16, 36, 221, 42, 28,
        42, 22, 138, 101, 14, 183, 167, 211, 6, 119, 110, 243,
    ];
    let expected_product = [
        167, 204, 80, 255, 59, 205, 98, 13, 247, 123, 11, 141, 35, 197, 116, 100, 215, 99, 150, 76,
        208, 173, 88, 110, 236, 208, 62, 222, 112, 232, 152, 48,
    ];
    assert_eq!(
        practice_contract::organizer_receipt_id([1; 16], 101, 1, commitment)
            .expect("public venue fixture supplies valid evidence"),
        expected_receipt
    );
    assert_eq!(
        practice_contract::organizer_contact_product_id(expected_receipt, 101, 102, 1)
            .expect("public venue fixture supplies valid evidence"),
        expected_product
    );
}

/// A valid H3 cell index at resolution 7, the game's hex.
const HEX: u64 = 0x0872_8308_28ff_ffff;

#[test]
fn an_agitation_record_names_the_organizer_receipt_and_the_hex() {
    use babylon_practice_contract::{PublicVenueRecord, PublicVenueRecordKind};
    let policy = PublicVenuePolicy::new([1; 16], 2, 3, 4, [5; 16], 6, 3, [7; 32], [8; 32])
        .expect("public venue fixture supplies valid evidence");
    let kind = PublicVenueRecordKind::AgitationHeld {
        organizer_receipt_id: [9; 32],
        site: HEX,
    };
    let record = PublicVenueRecord::from_policy(&policy, 2, kind.clone())
        .expect("an agitation of period 2 is a record");
    let bytes = practice_contract::encode_public_venue_record(&policy, &record)
        .expect("the record encodes");
    assert!(std::str::from_utf8(&bytes)
        .expect("JSON after the domain")
        .contains("\"kind\":\"agitation_held\""));
    assert_eq!(
        practice_contract::decode_public_venue_record(&policy, &bytes).expect("it reads back"),
        record
    );
    // The record is of an act, so it has a period, a receipt and a real hex.
    assert!(PublicVenueRecord::from_policy(&policy, 0, kind).is_err());
    for (organizer_receipt_id, site) in [([0; 32], HEX), ([9; 32], 0), ([9; 32], 1)] {
        assert!(PublicVenueRecord::from_policy(
            &policy,
            2,
            PublicVenueRecordKind::AgitationHeld {
                organizer_receipt_id,
                site,
            },
        )
        .is_err());
    }
    // A contact of the same receipt is another record: the kind is part of the identity.
    let contact = PublicVenueRecord::from_policy(
        &policy,
        2,
        PublicVenueRecordKind::ContactCompleted {
            organizer_receipt_id: [9; 32],
            contact_product_id: [10; 32],
        },
    )
    .expect("a contact record");
    assert_ne!(contact.source_id, record.source_id);
    let history = PublicVenueHistory {
        policy: policy.clone(),
        records: {
            let mut records = vec![contact, record];
            records.sort_by_key(|row| (row.period, row.source_id));
            records.insert(
                0,
                practice_contract::initial_public_venue_notice(&policy).expect("a notice"),
            );
            records
        },
    };
    let bytes = practice_contract::encode_public_venue_history(&history).expect("a history");
    assert_eq!(
        practice_contract::decode_public_venue_history(&bytes).expect("it reads back"),
        history
    );
}

#[test]
fn a_strike_call_record_names_the_organizer_receipt_alone() {
    use babylon_practice_contract::{PublicVenueRecord, PublicVenueRecordKind};
    let policy = PublicVenuePolicy::new([1; 16], 2, 3, 4, [5; 16], 6, 3, [7; 32], [8; 32])
        .expect("public venue fixture supplies valid evidence");
    let kind = PublicVenueRecordKind::StrikeCalled {
        organizer_receipt_id: [9; 32],
    };
    let record = PublicVenueRecord::from_policy(&policy, 3, kind.clone())
        .expect("a call of period 3 is a record");
    let bytes = practice_contract::encode_public_venue_record(&policy, &record)
        .expect("the record encodes");
    assert!(std::str::from_utf8(&bytes)
        .expect("JSON after the domain")
        .contains("\"kind\":\"strike_called\",\"organizer_receipt_id\""));
    assert_eq!(
        practice_contract::decode_public_venue_record(&policy, &bytes).expect("it reads back"),
        record
    );
    assert_eq!(kind.organizer_receipt_id(), Some([9; 32]));
    // The record is of an act, so it has a period and a receipt.
    assert!(PublicVenueRecord::from_policy(&policy, 0, kind).is_err());
    assert!(PublicVenueRecord::from_policy(
        &policy,
        3,
        PublicVenueRecordKind::StrikeCalled {
            organizer_receipt_id: [0; 32],
        },
    )
    .is_err());
    // An agitation of the same receipt is another record: the kind is part of the identity.
    let agitation = PublicVenueRecord::from_policy(
        &policy,
        3,
        PublicVenueRecordKind::AgitationHeld {
            organizer_receipt_id: [9; 32],
            site: HEX,
        },
    )
    .expect("an agitation record");
    assert_ne!(agitation.source_id, record.source_id);
    assert_eq!(
        PublicVenueRecordKind::AuthoredInitialNotice.organizer_receipt_id(),
        None
    );
    assert_eq!(
        PublicVenueRecordKind::PaidVisit {
            visit_core_id: [4; 32]
        }
        .organizer_receipt_id(),
        None
    );
}

/// ADR504 R3 (the Director's yes of 2026-12-25): a street fight goes on the public record as every act in the open does,
/// and only a fight and a called strike bring officers from outside the city.
#[test]
fn a_street_fight_is_on_the_record_and_only_fights_and_strikes_bring_officers() {
    use babylon_practice_contract::{PublicVenueRecord, PublicVenueRecordKind as Kind};
    let policy = PublicVenuePolicy::new([1; 16], 2, 3, 4, [5; 16], 6, 3, [7; 32], [8; 32])
        .expect("public venue fixture supplies valid evidence");
    let organizer_receipt_id = [9; 32];
    let fight = Kind::StreetFight {
        organizer_receipt_id,
    };
    let record = PublicVenueRecord::from_policy(&policy, 3, fight.clone())
        .expect("a fight of period 3 is a record");
    let bytes = practice_contract::encode_public_venue_record(&policy, &record)
        .expect("the record encodes");
    assert!(std::str::from_utf8(&bytes)
        .expect("JSON after the domain")
        .contains("\"kind\":\"street_fight\",\"organizer_receipt_id\""));
    assert_eq!(
        practice_contract::decode_public_venue_record(&policy, &bytes).expect("it reads back"),
        record
    );
    assert_eq!(fight.organizer_receipt_id(), Some(organizer_receipt_id));
    assert!(PublicVenueRecord::from_policy(&policy, 0, fight.clone()).is_err());
    let unnamed = Kind::StreetFight {
        organizer_receipt_id: [0; 32],
    };
    assert!(PublicVenueRecord::from_policy(&policy, 3, unnamed).is_err());
    let strike = Kind::StrikeCalled {
        organizer_receipt_id,
    };
    assert_eq!(
        [fight, strike].map(|kind| kind.brings_officers()),
        [true; 2]
    );
    let known_but_unanswered = [
        Kind::AuthoredInitialNotice,
        Kind::ContactCompleted {
            organizer_receipt_id,
            contact_product_id: [4; 32],
        },
        Kind::PaidVisit {
            visit_core_id: [4; 32],
        },
        Kind::AgitationHeld {
            organizer_receipt_id,
            site: HEX,
        },
        Kind::WorkplaceContactMade {
            organizer_receipt_id,
        },
        Kind::MemberContactsMade {
            organizer_receipt_id,
        },
        Kind::CandidacyFiled {
            organizer_receipt_id,
        },
        Kind::CanvassMade {
            organizer_receipt_id,
        },
    ];
    for kind in known_but_unanswered {
        assert!(!kind.brings_officers(), "{kind:?}");
    }
}

/// ADR363 R2 (the Director's ruling of 2026-12-15): the contacts the organization's members make at their own
/// workplaces are public organizing, so the venue keeps one record of them a period that names the meeting's
/// receipt and nothing else, a record of another kind than the organizer's own contact.
#[test]
fn a_member_contacts_record_names_the_meeting_receipt_alone() {
    use babylon_practice_contract::{PublicVenueRecord, PublicVenueRecordKind};
    let policy = PublicVenuePolicy::new([1; 16], 2, 3, 4, [5; 16], 6, 3, [7; 32], [8; 32])
        .expect("public venue fixture supplies valid evidence");
    let kind = PublicVenueRecordKind::MemberContactsMade {
        organizer_receipt_id: [9; 32],
    };
    let record = PublicVenueRecord::from_policy(&policy, 3, kind.clone())
        .expect("the members' contacts of period 3 are a record");
    let bytes = practice_contract::encode_public_venue_record(&policy, &record)
        .expect("the record encodes");
    assert!(std::str::from_utf8(&bytes)
        .expect("JSON after the domain")
        .contains("\"kind\":\"member_contacts_made\",\"organizer_receipt_id\""));
    assert_eq!(
        practice_contract::decode_public_venue_record(&policy, &bytes).expect("it reads back"),
        record
    );
    assert_eq!(kind.organizer_receipt_id(), Some([9; 32]));
    assert!(PublicVenueRecord::from_policy(&policy, 0, kind).is_err());
    assert!(PublicVenueRecord::from_policy(
        &policy,
        3,
        PublicVenueRecordKind::MemberContactsMade {
            organizer_receipt_id: [0; 32],
        },
    )
    .is_err());
    let contact = PublicVenueRecord::from_policy(
        &policy,
        3,
        PublicVenueRecordKind::WorkplaceContactMade {
            organizer_receipt_id: [9; 32],
        },
    )
    .expect("a workplace contact record");
    assert_ne!(contact.source_id, record.source_id);
}
