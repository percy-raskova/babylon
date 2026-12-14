use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    CityPdCase, CityPdCaseSource, CityPdCaseStatus, EventActor, EventCause, EventCost, EventKind,
    EventPractice, NodeTag, PerceivedThreat, StateAdoptionDecision, StateHoldReason,
    StateTreeDecisionBasis, StateTreeMemory, StateTreeRecord, StateTreeRecordError, TreeCatalog,
    TreeHolding, TreeKind, TreeNodeId, DETAIN_KNOWN_ORGANIZERS, OBSERVE_PUBLIC_ACTIVITY,
    STATE_TREE_AWAITING_RULING, WATCH_THE_WORKPLACE,
};

const PD_ACTOR: u64 = 9;
const HORIZON: u64 = 13;

fn id(slug: &str) -> TreeNodeId {
    TreeNodeId::new(slug).expect("the fixture slug is valid")
}

fn threat(open_cases: u64, known_members: u64, public_acts_last_13: u64) -> PerceivedThreat {
    PerceivedThreat {
        open_cases,
        known_members,
        public_acts_last_13,
    }
}

fn plenty() -> EventCost {
    EventCost {
        hours: 100_000,
        money_micros: 1_000_000_000_000,
    }
}

fn opening() -> (TreeCatalog, TreeHolding) {
    let catalog = practice_contract::state_tree_catalog();
    let holding = practice_contract::state_tree_opening_holding(&catalog);
    (catalog, holding)
}

fn decide(
    memory: &StateTreeMemory,
    now: &PerceivedThreat,
    available: EventCost,
) -> StateAdoptionDecision {
    let (catalog, holding) = opening();
    practice_contract::decide_state_adoption(&catalog, &holding, memory, now, available, HORIZON)
}

fn case(subject_id: u64, status: CityPdCaseStatus) -> CityPdCase {
    let mut case = CityPdCase {
        case_id: [0; 32],
        actor_id: PD_ACTOR,
        subject_id,
        county: *b"26163",
        public_venue_id: [1; 32],
        source_id: [2; 32],
        source_kind: CityPdCaseSource::CapturedPublicRecord,
        source_receipt_id: None,
        case_source_witness_id: None,
        observed_period: 0,
        acquired_period: 0,
        status,
    };
    case.case_id = practice_contract::city_pd_case_id(&case).expect("valid City PD test fixture");
    case
}

#[test]
fn the_catalog_validates_and_the_root_is_held_at_the_opening() {
    let (catalog, holding) = opening();
    assert_eq!(catalog.len(), 3, "nodes 1 to 3 may be adopted (ADR344 R3)");
    assert!(
        catalog.nodes().all(|node| node.tree == TreeKind::State),
        "every node is a State node"
    );
    assert_eq!(
        holding.iter().collect::<Vec<_>>(),
        vec![&id(OBSERVE_PUBLIC_ACTIVITY)],
        "the State holds the root alone at the opening"
    );
    let watch = catalog
        .get(&id(WATCH_THE_WORKPLACE))
        .expect("watch-the-workplace is in the catalog");
    assert_eq!(
        watch.requires.iter().collect::<Vec<_>>(),
        vec![&id(DETAIN_KNOWN_ORGANIZERS)],
        "watch-the-workplace hangs from node 2"
    );
    for slug in STATE_TREE_AWAITING_RULING {
        assert!(
            catalog.get(&id(slug)).is_none(),
            "{slug} waits for a ruling and is not in the catalog"
        );
    }
    let tags = practice_contract::tags(&catalog, &holding);
    assert_eq!(
        tags.into_iter().collect::<Vec<_>>(),
        vec![NodeTag::new("state-observe-public-activity").expect("valid tag")],
        "the opening holding sets the observe tag"
    );
}

#[test]
fn the_state_adopts_when_threat_grew_and_money_suffices() {
    let decision = decide(&StateTreeMemory::default(), &threat(1, 0, 0), plenty());
    assert_eq!(
        decision,
        StateAdoptionDecision::Adopt(id(DETAIN_KNOWN_ORGANIZERS)),
        "one more open case with money in hand adopts the next node"
    );
}

#[test]
fn the_state_holds_when_threat_did_not_grow() {
    let memory = StateTreeMemory::after_adoption(threat(2, 10, 1), 4);
    for (now, why) in [
        (threat(2, 10, 1), "an equal threat"),
        (threat(3, 9, 1), "one count up and another down"),
        (threat(1, 10, 1), "a lower threat"),
    ] {
        assert_eq!(
            decide(&memory, &now, plenty()),
            StateAdoptionDecision::Hold(StateHoldReason::ThreatNotGrown),
            "{why} has not grown"
        );
    }
    assert!(
        threat(3, 9, 1).partial_cmp(&threat(2, 10, 1)).is_none(),
        "a mixed change does not compare"
    );
}

#[test]
fn the_state_holds_when_it_cannot_pay() {
    let (catalog, _) = opening();
    let detain = catalog
        .get(&id(DETAIN_KNOWN_ORGANIZERS))
        .expect("detain-known-organizers is in the catalog");
    let exact = EventCost {
        hours: detain.cost.hours + detain.upkeep.hours * HORIZON,
        money_micros: detain.cost.money_micros + detain.upkeep.money_micros * i128::from(HORIZON),
    };
    let grown = threat(1, 0, 0);
    assert_eq!(
        decide(&StateTreeMemory::default(), &grown, exact),
        StateAdoptionDecision::Adopt(id(DETAIN_KNOWN_ORGANIZERS)),
        "cost plus the horizon's upkeep exactly is enough"
    );
    let short_money = EventCost {
        money_micros: exact.money_micros - 1,
        ..exact
    };
    let short_hours = EventCost {
        hours: exact.hours - 1,
        ..exact
    };
    for (available, why) in [
        (short_money, "one micro short"),
        (short_hours, "one hour short"),
        (EventCost::default(), "nothing available"),
    ] {
        assert_eq!(
            decide(&StateTreeMemory::default(), &grown, available),
            StateAdoptionDecision::Hold(StateHoldReason::CannotPay),
            "{why} cannot pay"
        );
    }
}

#[test]
fn nothing_is_left_after_the_three_nodes() {
    let (catalog, holding) = opening();
    assert!(
        practice_contract::adopt(&catalog, &holding, &id(WATCH_THE_WORKPLACE), plenty()).is_err(),
        "watch-the-workplace waits for node 2"
    );
    let holding =
        practice_contract::adopt(&catalog, &holding, &id(DETAIN_KNOWN_ORGANIZERS), plenty())
            .expect("detain-known-organizers is open after the root");
    let holding = practice_contract::adopt(&catalog, &holding, &id(WATCH_THE_WORKPLACE), plenty())
        .expect("watch-the-workplace is open after node 2");
    let decision = practice_contract::decide_state_adoption(
        &catalog,
        &holding,
        &StateTreeMemory::default(),
        &threat(5, 5, 5),
        plenty(),
        HORIZON,
    );
    assert_eq!(
        decision,
        StateAdoptionDecision::Hold(StateHoldReason::NothingLeft),
        "all three held leaves nothing to adopt"
    );
}

#[test]
fn the_adoption_event_has_no_cell_and_a_decision_cause() {
    let (catalog, _) = opening();
    let memory = StateTreeMemory::default();
    let now = threat(1, 3, 0);
    let available = plenty();
    let decision = decide(&memory, &now, available);
    let basis = StateTreeDecisionBasis {
        threat_now: &now,
        memory: &memory,
        available,
    };
    let event =
        practice_contract::state_adoption_events(&catalog, &decision, PD_ACTOR, basis, 7, 2)
            .expect("the adoption act is well formed")
            .expect("an adoption records an act");
    let detain = catalog
        .get(&id(DETAIN_KNOWN_ORGANIZERS))
        .expect("detain-known-organizers is in the catalog");
    assert_eq!(event.kind, EventKind::Act, "an adoption is an act");
    assert_eq!(event.cell, None, "the State acts outside the player's grid");
    assert_eq!(
        event.actor,
        Some(EventActor::StateApparatus(PD_ACTOR)),
        "City PD's apparatus adopts"
    );
    assert_eq!(
        event.practice,
        Some(EventPractice::TreeNode(detain.identity())),
        "the act names the node"
    );
    assert_eq!(event.cost, detain.cost, "the act spends the node's cost");
    let digest = practice_contract::state_tree_decision_digest(&now, &memory, available);
    assert_eq!(
        event.causes,
        vec![EventCause::Decision(digest)],
        "the one cause is the digest of what the State decided from"
    );
    let other = practice_contract::state_tree_decision_digest(&threat(1, 4, 0), &memory, available);
    assert_ne!(digest, other, "the digest covers the threat");

    let hold = StateAdoptionDecision::Hold(StateHoldReason::ThreatNotGrown);
    assert_eq!(
        practice_contract::state_adoption_events(&catalog, &hold, PD_ACTOR, basis, 7, 2),
        Ok(None),
        "a hold records no act"
    );
}

#[test]
fn perceived_threat_counts_only_open_cases() {
    let cases = [
        case(20, CityPdCaseStatus::Open),
        case(21, CityPdCaseStatus::Closed),
        case(22, CityPdCaseStatus::Open),
    ];
    assert_eq!(
        PerceivedThreat::from_city_pd(&cases, 12, 1),
        threat(2, 12, 0),
        "two open cases, the closed one left out, with the caller's member count; the desk's \
         notices are no act of the organization's"
    );
}

/// A case City PD opened on the public record of the organization's act of `observed`, read by
/// the visit of `acquired`.
fn documented(source: u8, observed: u64, acquired: u64, status: CityPdCaseStatus) -> CityPdCase {
    let mut case = CityPdCase {
        source_id: [source; 32],
        source_kind: CityPdCaseSource::ObservedOrganizerReceipt,
        source_receipt_id: Some([source.wrapping_add(100); 32]),
        case_source_witness_id: Some([source.wrapping_add(200); 32]),
        observed_period: observed,
        acquired_period: acquired,
        ..case(20, status)
    };
    case.case_id = practice_contract::city_pd_case_id(&case).expect("valid City PD test fixture");
    case
}

#[test]
fn the_threat_counts_the_documented_public_acts_of_the_last_thirteen_periods() {
    assert_eq!(
        practice_contract::PUBLIC_ACT_MEMORY_PERIODS,
        13,
        "the Director's 13 turns (2026-12-08 Q3, 2026-12-12)"
    );
    let mut stoppage = case(20, CityPdCaseStatus::Open);
    stoppage.source_kind = CityPdCaseSource::ObservedStoppage;
    stoppage.source_id = [90; 32];
    stoppage.observed_period = 5;
    stoppage.acquired_period = 5;
    stoppage.case_id =
        practice_contract::city_pd_case_id(&stoppage).expect("valid City PD test fixture");
    let cases = [
        case(20, CityPdCaseStatus::Closed),
        documented(1, 1, 2, CityPdCaseStatus::Closed),
        documented(2, 2, 3, CityPdCaseStatus::Closed),
        documented(5, 5, 7, CityPdCaseStatus::Open),
        stoppage,
    ];
    let count = |period| practice_contract::public_acts_documented(&cases, period);
    assert_eq!(
        count(7),
        3,
        "open or closed, each documented act counts once"
    );
    assert_eq!(
        count(13),
        3,
        "the act of period 1 is within the 13 periods that end with period 13"
    );
    assert_eq!(count(14), 2, "and leaves the count in period 14");
    assert_eq!(count(17), 1);
    assert_eq!(count(18), 0, "quiet periods let the count fall to nothing");
    assert_eq!(
        PerceivedThreat::from_city_pd(&cases, 1, 7),
        threat(2, 1, 3),
        "the documented act's case and the stoppage case are the open ones"
    );
}

#[test]
fn threat_grows_only_when_no_count_falls_and_one_rises() {
    let base = threat(2, 10, 1);
    assert!(threat(2, 10, 2).has_grown_since(&base), "one count up");
    assert!(threat(3, 11, 2).has_grown_since(&base), "all counts up");
    assert!(!base.has_grown_since(&base), "equal is not growth");
    assert!(
        !threat(9, 9, 9).has_grown_since(&base),
        "a fall blocks growth"
    );
}

#[test]
fn the_state_tree_record_reads_back_exactly() {
    let (catalog, opening_holding) = opening();
    let holding = practice_contract::adopt(
        &catalog,
        &opening_holding,
        &id(DETAIN_KNOWN_ORGANIZERS),
        plenty(),
    )
    .expect("node 2 is open after the root");
    for record in [
        StateTreeRecord {
            holding: opening_holding,
            memory: StateTreeMemory::default(),
        },
        StateTreeRecord {
            holding,
            memory: StateTreeMemory::after_adoption(threat(2, 5, 1), 9),
        },
    ] {
        let bytes = practice_contract::encode_state_tree_record(&catalog, &record)
            .expect("a catalog holding encodes");
        assert_eq!(
            practice_contract::decode_state_tree_record(&catalog, &bytes),
            Ok(record),
            "the record reads back"
        );
        let mut longer = bytes.clone();
        longer.push(0);
        assert_eq!(
            practice_contract::decode_state_tree_record(&catalog, &longer),
            Err(StateTreeRecordError::Framing),
            "trailing bytes are refused"
        );
    }
}
