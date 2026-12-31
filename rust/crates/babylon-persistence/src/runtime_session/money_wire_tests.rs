use super::organizer_status::PackedStatus;
use super::{
    CompanyThere, PeopleThere, RuntimeSessionResponse, RuntimeSessionScope, StrikeEnd, Walkout,
    WorkplaceWalkout,
};
use crate::organizer_runtime::{HoldingCount, HoldingPage};
use crate::organizer_runtime::{
    OrganizerAidFunding, OrganizerAidOrdinaryOffer, OrganizerAidTransportPreview,
    OrganizerBodyDisclosure, OrganizerBodyScope, OrganizerCollectionPreview,
    OrganizerMaterialAidPreview, OrganizerSnapshot,
};
use babylon_kernel::clock::CampaignDuration;
use babylon_practice_contract::{
    OrganizerAidKind, OrganizerGiftConsent, OrganizerLandlord, OrganizerStandingWork,
    OrganizerStrikeTerms, OrganizerView,
};
use serde_json::Value;
use uuid::Uuid;

/// Open the actual frame so the tests can inspect and edit the inner JSON.
fn expanded(mut wire: Value) -> Value {
    let frame: PackedStatus =
        serde_json::from_value(wire["snapshot"].take()).expect("packed snapshot");
    wire["snapshot"] =
        serde_json::from_slice(&frame.unpack().expect("intact frame")).expect("snapshot JSON");
    wire
}

/// Repack the edited bytes with a correct length and digest. A refusal must
/// come from the snapshot's schema, not from a damaged compression frame.
fn packed(mut wire: Value) -> Value {
    let json = serde_json::to_vec(&wire["snapshot"]).expect("edited snapshot");
    let frame = PackedStatus::pack(&json).expect("small snapshot");
    wire["snapshot"] = serde_json::to_value(frame).expect("wire frame");
    wire
}

/// The aid preview of the reply: the amounts under test in its money fields.
fn aid_preview(payer: i128, gift: i128, price: i128) -> OrganizerMaterialAidPreview {
    OrganizerMaterialAidPreview {
        initial_food_quantity: 1,
        initial_cash_micros: 0,
        cash_receiving_consent: OrganizerGiftConsent::Accept,
        kind: OrganizerAidKind::Local,
        mandate_id: [1; 32],
        period: 0,
        donor_id: [2; 32],
        recipient_actor_id: 3,
        good_id: [4; 32],
        unit_id: [5; 32],
        food: Some(crate::runtime_session::OrganizerAidFoodPreview {
            donor_stock: 10,
            own_need: 2,
            grams_per_unit: 100,
            ordinary_offer: Some(OrganizerAidOrdinaryOffer {
                seller_id: [6; 32],
                unit_price: price,
            }),
            labor_unit_id: [7; 32],
            fulfillment_hours_per_unit: 1,
            time: None,
            transport: OrganizerAidTransportPreview::Local,
        }),
        funding: OrganizerAidFunding::Organization { cash_micros: payer },
        maximum_quantity: 3,
        maximum_cash_micros: gift,
        coordination_hours: 1,
        receiving_consent: OrganizerGiftConsent::Accept,
    }
}

/// A holding whose money exceeds the range of a signed 64-bit integer.
fn holding_page() -> HoldingPage {
    HoldingPage {
        period: 0,
        all_hours: None,
        county: "26163".into(),
        hours: HoldingCount {
            order: 564_640,
            movement: 8,
        },
        food: None,
        care: None,
        short_of_care: None,
        money: Some(HoldingCount {
            order: i128::from(i64::MAX) * 4,
            movement: 7,
        }),
    }
}

fn body_scope() -> OrganizerBodyScope {
    OrganizerBodyScope {
        campaign_id: *Uuid::from_u128(1).as_bytes(),
        actor_id: 1,
        period: 0,
        content_digest: [2; 32],
        source: None,
    }
}

const fn standing_work() -> OrganizerStandingWork {
    OrganizerStandingWork {
        partner_actor_id: 3,
        authorized: true,
        paused_reason: None,
    }
}

fn wire_scope() -> RuntimeSessionScope {
    RuntimeSessionScope {
        epoch: 1,
        campaign_id: Some(Uuid::from_u128(1).to_string()),
    }
}

fn reply(payer: i128, gift: i128, price: i128) -> RuntimeSessionResponse {
    RuntimeSessionResponse::OrganizerStatus {
        request_id: 2,
        scope: wire_scope(),
        snapshot: Box::new(OrganizerSnapshot {
            continued: false,
            county_review: None,
            government: None,
            abroad: None,
            land: None,
            prisons: None,
            holding: Some(holding_page()),
            contradictions: None,
            locals: Vec::new(),
            allies: Vec::new(),
            people_there: Vec::new(),
            companies_there: Vec::new(),
            walkouts: Vec::new(),
            standing_asks: Vec::new(),
            meeting_done: None,
            paid_strikers: Vec::new(),
            nations: None,
            engagement: None,
            body: OrganizerBodyDisclosure::Unavailable,
            body_scope: body_scope(),
            city_pd_encounters: Vec::new(),
            view: OrganizerView {
                doctrine: None,
                meeting: None,
                agitation: None,
                agitation_readiness: Vec::new(),
                state_nodes_used: Vec::new(),
                hearing: None,
                hearing_receipt: None,
                hearing_review: None,
                strike: None,
                period: 0,
                actor_id: 1,
                authority_id: [1; 16],
                organization_label: "Aid circle".into(),
                workplace_id: 2,
                workplace_label: "Works".into(),
                workplace_partner_id: 3,
                workplace_partner_label: "Partner".into(),
                neighborhood_partner_id: 4,
                neighborhood_partner_label: "Neighbors".into(),
                available_hours: 16,
                inquiry_hours: 1,
                contact_hours: 2,
                public_workplace_contact: false,
                reports_maintenance: false,
                content_digest: [2; 32],
                resource_digest: [3; 32],
                standing: standing_work(),
                agreements: vec![],
                total_observation_count: 0,
                observations: vec![],
                total_receipt_count: 0,
                receipts: vec![],
                positions: vec![],
                aid_partners: vec![],
                aid_options: vec![],
                other_strike_workplaces: Vec::new(),
                strike_spread: Vec::new(),
                strike_help: None,
                members_hours: None,
                strike_forecast: Vec::new(),
                county_workplaces: Vec::new(),
                county_landlords: Vec::new(),
                faction: None,
                county_lender: None,
                county_doors: None,
                landlords: Vec::new(),
                street: None,
                lender: None,
                without_homes: None,
                investigated_workplaces: Vec::new(),
                organizing_demands: Vec::new(),
                won_contracts: Vec::new(),
                common_land: None,
                care: None,
                pay_cuts: None,
                county_forecast: Vec::new(),
                cadre_jobs: Vec::new(),
                prison_work: None,
            },
            pending: None,
            duration: CampaignDuration::Continuous,
            aid: vec![aid_preview(payer, gift, price)],
            pending_aid: vec![],
            aid_resolutions: vec![],
            fights: vec![],
            collection: None,
            collection_resolutions: vec![],
        }),
    }
}

#[test]
fn tagged_organizer_money_roundtrips_exact_full_i128() {
    for (payer, gift, price) in [
        (42, 3, 7),
        (0, 0, 0),
        (i128::MAX, i128::MIN, i128::from(i64::MAX) + 1),
        (i128::MIN, i128::MAX, -i128::from(u64::MAX) - 1),
    ] {
        let expected = reply(payer, gift, price);
        let encoded =
            serde_json::to_vec(&expected).expect("the value serializes to canonical JSON bytes");
        let decoded: RuntimeSessionResponse = serde_json::from_slice(&encoded)
            .expect("actual internally tagged reply preserves typed money");
        assert_eq!(decoded, expected);
        let wire: Value =
            serde_json::from_slice(&encoded).expect("the authored bytes match the declared schema");
        let wire = expanded(wire);
        let aid = &wire["snapshot"]["aid"][0];
        assert_eq!(
            aid["funding"]["organization"]["cash_micros"],
            payer.to_string()
        );
        assert_eq!(aid["maximum_cash_micros"], gift.to_string());
        assert_eq!(
            aid["food"]["ordinary_offer"]["unit_price"],
            price.to_string()
        );
    }
}

/// A landlord's rents cross the wire as exact decimal text, like all money there (ADR430).
#[test]
fn a_landlords_money_survives_the_tagged_reply() {
    let mut expected = reply(42, 3, 7);
    let RuntimeSessionResponse::OrganizerStatus { snapshot, .. } = &mut expected else {
        unreachable!()
    };
    snapshot.view.landlords = vec![OrganizerLandlord {
        landlord: 9,
        homes: 48,
        let_homes: 45,
        behind: 3,
        filed: 2,
        ordered: 1,
        evicted: 1,
        stopped: 0,
        closed_to_a_record: 23,
        organized: 36,
        striking: 34,
        strike_periods: 2,
        strike_end: None,
        sitting_rent_micros: 780_000_000,
        asking_rent_micros: i128::MAX,
        mortgage_due_micros: 28_080_000_000,
        homes_to_win: None,
        withheld_micros: 53_040_000_000,
        receiver: false,
    }];
    let bytes = serde_json::to_vec(&expected).expect("the reply serializes");
    let value: Value = serde_json::from_slice(&bytes).expect("the reply is JSON");
    let value = expanded(value);
    assert_eq!(
        value["snapshot"]["view"]["landlords"][0]["sitting_rent_micros"],
        "780000000"
    );
    let read: RuntimeSessionResponse = serde_json::from_slice(&bytes).expect("the reply is read");
    assert_eq!(read, expected);
}

#[test]
fn workplace_counts_travel_with_coalition_partners_and_stay_absent_before_the_first_close() {
    let mut expected = reply(42, 3, 7);
    let opening = expanded(serde_json::to_value(&expected).expect("the opening serializes"));
    assert!(opening["snapshot"].get("people_there").is_none());
    assert!(opening["snapshot"].get("walkouts").is_none());
    let RuntimeSessionResponse::OrganizerStatus { snapshot, .. } = &mut expected else {
        unreachable!()
    };
    snapshot.view.period = 1;
    snapshot.body_scope.period = 1;
    snapshot.allies = vec![4, 9];
    snapshot.walkouts.push(WorkplaceWalkout {
        workplace: None,
        walkout: Walkout {
            began: 1,
            turns: 1,
            hours: 1200,
            end: StrikeEnd::Standing,
        },
    });
    assert_eq!(
        serde_json::to_value(snapshot.walkouts[0]).expect("the workplace report serializes"),
        serde_json::json!({"workplace": null, "walkout": {
            "began": 1, "turns": 1, "hours": 1200, "end": "STANDING"
        }})
    );
    snapshot.people_there.push(PeopleThere {
        workplace: OrganizerStrikeTerms {
            site_id: [3; 32],
            unit_id: [12; 32],
        },
        at_work: 1_000,
        left_out: 220,
        met: 50,
        came_over: 8,
    });
    snapshot.companies_there.push(CompanyThere {
        workplace: snapshot.people_there[0].workplace,
        company: [4; 32],
    });
    let bytes = serde_json::to_vec(&expected).expect("the reply serializes");
    let read: RuntimeSessionResponse = serde_json::from_slice(&bytes).expect("the reply is read");
    assert_eq!(read, expected);
}

#[test]
fn organizer_body_fields_are_required_in_current_wire_and_fixtures() {
    let valid = expanded(serde_json::to_value(reply(42, 3, 7)).expect("wire value"));
    for field in ["body", "body_scope"] {
        let mut missing = valid.clone();
        missing["snapshot"]
            .as_object_mut()
            .expect("snapshot object")
            .remove(field);
        assert!(
            serde_json::from_value::<RuntimeSessionResponse>(packed(missing)).is_err(),
            "missing {field} is refused"
        );
    }
    for bytes in [
        include_str!("../../tests/fixtures/national_organizer_opening_v20.json"),
        include_str!("../../tests/fixtures/national_organizer_pending_v20.json"),
    ] {
        let snapshot: OrganizerSnapshot =
            serde_json::from_str(bytes).expect("current fixture is complete");
        assert_eq!(snapshot.body, OrganizerBodyDisclosure::Unavailable);
        assert_eq!(snapshot.body_scope.period, snapshot.view.period);
        assert_eq!(snapshot.body_scope.actor_id, snapshot.view.actor_id);
        assert_eq!(
            snapshot.body_scope.content_digest,
            snapshot.view.content_digest
        );
        let mut known =
            serde_json::to_value(&snapshot.view.aid_partners[0]).expect("known partner wire");
        let object = known.as_object_mut().expect("partner object");
        assert!(object.remove("location").is_some());
        assert!(
            serde_json::from_value::<super::OrganizerKnownAidPartner>(known.clone()).is_err(),
            "current wire must disclose location or explicit absence"
        );
        known["location"] = Value::Null;
        assert!(
            serde_json::from_value::<super::OrganizerKnownAidPartner>(known.clone())
                .expect("unknown county")
                .location
                .is_none()
        );
        known["location"] = serde_json::json!("foreign:canada");
        assert!(
            serde_json::from_value::<super::OrganizerKnownAidPartner>(known).is_err(),
            "a market cannot be used as a county"
        );
    }
}

#[test]
fn tagged_organizer_money_refuses_noncanonical_numeric_and_overflow_values() {
    let valid =
        expanded(serde_json::to_value(reply(42, 3, 7)).expect("the value serializes to JSON"));
    let bad = [
        serde_json::json!(42),
        serde_json::json!(1.5),
        serde_json::json!(true),
        Value::Null,
        serde_json::json!(""),
        serde_json::json!("+1"),
        serde_json::json!("01"),
        serde_json::json!("-0"),
        serde_json::json!("-01"),
        serde_json::json!(" 1"),
        serde_json::json!("1 "),
        serde_json::json!("1e3"),
        serde_json::json!("1.0"),
        serde_json::json!("170141183460469231731687303715884105728"),
        serde_json::json!("-170141183460469231731687303715884105729"),
        serde_json::json!("99999999999999999999999999999999999999999"),
    ];
    for field in ["cash_micros", "maximum_cash_micros", "unit_price"] {
        for value in &bad {
            let mut changed = valid.clone();
            let aid = &mut changed["snapshot"]["aid"][0];
            if field == "unit_price" {
                aid["food"]["ordinary_offer"][field] = value.clone();
            } else if field == "cash_micros" {
                aid["funding"]["organization"][field] = value.clone();
            } else {
                aid[field] = value.clone();
            }
            assert!(
                serde_json::from_slice::<RuntimeSessionResponse>(
                    &serde_json::to_vec(&packed(changed))
                        .expect("the value serializes to canonical JSON bytes")
                )
                .is_err(),
                "refuse {field}={value}"
            );
        }
    }
}

#[test]
fn collection_snapshot_requires_evidence_and_exact_cash_strings() {
    let mut expected = reply(42, 3, 7);
    let RuntimeSessionResponse::OrganizerStatus { snapshot, .. } = &mut expected else {
        unreachable!()
    };
    snapshot.collection = Some(OrganizerCollectionPreview {
        period: 0,
        mandate_id: [8; 32],
        actor_id: snapshot.view.actor_id,
        contributor_id: 1,
        contributor_label: "Fixture contributor".into(),
        source_hash: [16; 32],
        cash_consent: OrganizerGiftConsent::Accept,
        initial_cash_micros: i128::MAX,
        maximum_cash_micros: i128::MAX,
        protected_cash_floor_micros: 0,
        collection_hours: 2,
        organization_cash_micros: i128::MAX,
    });
    let wire = expanded(serde_json::to_value(&expected).expect("the value serializes to JSON"));
    assert_eq!(
        wire["snapshot"]["collection"]["maximum_cash_micros"],
        i128::MAX.to_string()
    );
    let decoded: RuntimeSessionResponse = serde_json::from_value(packed(wire.clone()))
        .expect("the JSON value matches the declared type");
    assert_eq!(decoded, expected);
    for bad in [
        serde_json::json!(400_000),
        serde_json::json!("-1"),
        serde_json::json!("0400000"),
        serde_json::json!("+400000"),
        serde_json::json!("170141183460469231731687303715884105728"),
    ] {
        let mut altered = wire.clone();
        altered["snapshot"]["collection"]["maximum_cash_micros"] = bad;
        assert!(serde_json::from_value::<RuntimeSessionResponse>(packed(altered)).is_err());
    }
    for field in ["collection", "collection_resolutions"] {
        let mut missing = wire.clone();
        missing["snapshot"]
            .as_object_mut()
            .expect("the JSON fixture field is an object")
            .remove(field);
        assert!(
            serde_json::from_value::<RuntimeSessionResponse>(packed(missing)).is_err(),
            "{field}"
        );
    }
    for field in [
        "initial_cash_micros",
        "actor_id",
        "contributor_id",
        "contributor_label",
        "source_hash",
    ] {
        let mut missing = wire.clone();
        missing["snapshot"]["collection"]
            .as_object_mut()
            .expect("the JSON fixture field is an object")
            .remove(field);
        assert!(
            serde_json::from_value::<RuntimeSessionResponse>(packed(missing)).is_err(),
            "collection attribution: {field}"
        );
    }
    let mut absent = wire;
    absent["snapshot"]["collection"] = Value::Null;
    assert!(serde_json::from_value::<RuntimeSessionResponse>(packed(absent)).is_ok());
}

#[test]
fn unavailable_preview_legs_have_required_explicit_representations() {
    let valid = expanded(serde_json::to_value(reply(42, 3, 7)).expect("wire value"));
    let mut legacy = valid.clone();
    let offer = legacy["snapshot"]["aid"][0].as_object_mut().expect("offer");
    offer.remove("funding");
    offer.insert("payer_cash".into(), Value::from("42"));
    assert!(serde_json::from_value::<RuntimeSessionResponse>(packed(legacy)).is_err());
    for bad in [
        Value::Null,
        serde_json::json!({"mandated": {"cash_micros": "7"}}),
        serde_json::json!({"organization": {}}),
    ] {
        let mut changed = valid.clone();
        changed["snapshot"]["aid"][0]["funding"] = bad;
        assert!(serde_json::from_value::<RuntimeSessionResponse>(packed(changed)).is_err());
    }
    for (field, absent) in [
        ("food", Value::Null),
        ("funding", Value::from("unavailable")),
    ] {
        let mut unavailable = valid.clone();
        unavailable["snapshot"]["aid"][0][field] = absent;
        let decoded: RuntimeSessionResponse =
            serde_json::from_value(packed(unavailable.clone())).expect("explicit unavailable leg");
        assert_eq!(
            expanded(serde_json::to_value(decoded).expect("wire")),
            unavailable
        );
        unavailable["snapshot"]["aid"][0]
            .as_object_mut()
            .expect("offer")
            .remove(field);
        assert!(
            serde_json::from_value::<RuntimeSessionResponse>(packed(unavailable)).is_err(),
            "missing {field} is not unavailable"
        );
    }
}

/// A seated Wayne organizer's complete status crossed the pipe limit on turn 57.
/// Grow a typed projection in memory so the regression needs no national data.
#[test]
fn a_large_organizer_status_fits_one_line_without_losing_any_disclosures() {
    let mut expected = reply(i128::MAX, 3, 7);
    let RuntimeSessionResponse::OrganizerStatus { snapshot, .. } = &mut expected else {
        unreachable!()
    };
    let offer = snapshot.aid[0].clone();
    let row_size = serde_json::to_vec(&offer).expect("aid row").len();
    snapshot
        .aid
        .resize(super::RUNTIME_SESSION_MAX_LINE_BYTES / row_size + 1, offer);
    assert!(
        serde_json::to_vec(&snapshot)
            .expect("unpacked status")
            .len()
            > super::RUNTIME_SESSION_MAX_LINE_BYTES
    );
    let mut line = Vec::new();
    crate::runtime_session::emit(&mut line, &expected)
        .expect("deliver one complete organizer status");
    assert!(line.len() <= super::RUNTIME_SESSION_MAX_LINE_BYTES);
    assert_eq!(line.last(), Some(&b'\n'));
    let read: RuntimeSessionResponse =
        serde_json::from_slice(&line).expect("client reads the status");
    assert_eq!(read, expected);
}
