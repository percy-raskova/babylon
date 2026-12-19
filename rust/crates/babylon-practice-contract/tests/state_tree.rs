use babylon_practice_contract as practice_contract;
use std::collections::{BTreeMap, BTreeSet};

use babylon_practice_contract::{
    AdoptionRefusal, CityPdCase, CityPdCaseSource, CityPdCaseStatus, EventActor, EventCause,
    EventCost, EventKind, EventPractice, ForceKind, NodeGrant, NodeTag, PerceivedThreat,
    StateAdoptionDecision, StateHoldReason, StateTreeDecisionBasis, StateTreeMemory,
    StateTreeRecord, StateTreeRecordError, TreeCatalog, TreeHolding, TreeKind, TreeNodeId,
    DETAIN_KNOWN_ORGANIZERS, FEDERAL_CHARGES, FEDERAL_CHARGES_TAG, FUSION_CENTER,
    FUSION_CENTER_TAG, INFORMANT, INFORMANT_TAG, OBSERVE_PUBLIC_ACTIVITY, WATCH_THE_WORKPLACE,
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
    practice_contract::decide_state_adoption(
        &catalog,
        &holding,
        memory,
        now,
        &BTreeSet::new(),
        available,
        HORIZON,
    )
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
    assert_eq!(
        catalog.len(),
        6,
        "nodes 1 to 3 (ADR344 R3), node 4 (ADR369) and nodes 5 and 6 (ADR347 C) may be adopted"
    );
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
    let informant = catalog
        .get(&id(INFORMANT))
        .expect("the informant is in the catalog since the Director's ruling (ADR369)");
    assert_eq!(
        informant.requires.iter().collect::<Vec<_>>(),
        vec![&id(WATCH_THE_WORKPLACE)],
        "the informant hangs from node 3"
    );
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

/// The holding after adopting each of `slugs` in turn from the opening.
fn holding_through(slugs: &[&str]) -> TreeHolding {
    let (catalog, mut holding) = opening();
    for slug in slugs {
        holding = practice_contract::adopt(&catalog, &holding, &id(slug), plenty())
            .unwrap_or_else(|refusal| panic!("{slug} is open in line: {refusal}"));
    }
    holding
}

#[test]
fn the_fusion_center_then_federal_charges_follow_the_three_nodes() {
    let (catalog, holding) = opening();
    assert!(
        practice_contract::adopt(&catalog, &holding, &id(WATCH_THE_WORKPLACE), plenty()).is_err(),
        "watch-the-workplace waits for node 2"
    );
    let three = holding_through(&[DETAIN_KNOWN_ORGANIZERS, WATCH_THE_WORKPLACE]);
    assert_eq!(
        practice_contract::state_tree_next_in_line(&catalog, &three).map(|node| &node.id),
        Some(&id(INFORMANT)),
        "the informant is next after node 3"
    );
    let four = holding_through(&[DETAIN_KNOWN_ORGANIZERS, WATCH_THE_WORKPLACE, INFORMANT]);
    assert_eq!(
        practice_contract::state_tree_next_in_line(&catalog, &four).map(|node| &node.id),
        Some(&id(FUSION_CENTER)),
        "the fusion center is next after the informant"
    );
    assert_eq!(
        practice_contract::check_adoption(&catalog, &three, &id(FEDERAL_CHARGES), plenty()),
        Err(AdoptionRefusal::MissingRequirement(id(FUSION_CENTER))),
        "federal charges wait for the fusion center"
    );
    let five = holding_through(&[
        DETAIN_KNOWN_ORGANIZERS,
        WATCH_THE_WORKPLACE,
        INFORMANT,
        FUSION_CENTER,
    ]);
    assert_eq!(
        practice_contract::state_tree_next_in_line(&catalog, &five).map(|node| &node.id),
        Some(&id(FEDERAL_CHARGES)),
        "federal charges are next after the fusion center"
    );
    let all = holding_through(&[
        DETAIN_KNOWN_ORGANIZERS,
        WATCH_THE_WORKPLACE,
        INFORMANT,
        FUSION_CENTER,
        FEDERAL_CHARGES,
    ]);
    let decision = practice_contract::decide_state_adoption(
        &catalog,
        &all,
        &StateTreeMemory::default(),
        &threat(5, 5, 5),
        &BTreeSet::from([ForceKind::CityPd, ForceKind::StatePolice]),
        plenty(),
        HORIZON,
    );
    assert_eq!(
        decision,
        StateAdoptionDecision::Hold(StateHoldReason::NothingLeft),
        "all six held leaves nothing to adopt"
    );
}

/// The State's decision on `holding` with every count grown and money enough, when the forces
/// of `detained` have detained in an earlier period.
fn decide_after(holding: &TreeHolding, detained: &[ForceKind]) -> StateAdoptionDecision {
    let (catalog, _) = opening();
    practice_contract::decide_state_adoption(
        &catalog,
        holding,
        &StateTreeMemory::default(),
        &threat(5, 5, 5),
        &detained.iter().copied().collect(),
        plenty(),
        HORIZON,
    )
}

#[test]
fn a_higher_tier_joins_only_after_the_tier_below_has_detained() {
    let waiting = StateAdoptionDecision::Hold(StateHoldReason::TierBelowHasNotDetained);
    // City PD's own nodes wait for no detention.
    let (_, root) = opening();
    assert_eq!(
        decide_after(&root, &[]),
        StateAdoptionDecision::Adopt(id(DETAIN_KNOWN_ORGANIZERS))
    );
    let three = holding_through(&[DETAIN_KNOWN_ORGANIZERS, WATCH_THE_WORKPLACE]);
    assert_eq!(
        decide_after(&three, &[]),
        StateAdoptionDecision::Adopt(id(INFORMANT)),
        "City PD's informant waits for no detention"
    );
    let four = holding_through(&[DETAIN_KNOWN_ORGANIZERS, WATCH_THE_WORKPLACE, INFORMANT]);
    assert_eq!(
        decide_after(&four, &[]),
        waiting,
        "the fusion center waits for City PD to detain, however the threat grew"
    );
    assert_eq!(
        decide_after(&four, &[ForceKind::StatePolice, ForceKind::Federal]),
        waiting,
        "only City PD's detention opens the state force's node"
    );
    assert_eq!(
        decide_after(&four, &[ForceKind::CityPd]),
        StateAdoptionDecision::Adopt(id(FUSION_CENTER))
    );
    let five = holding_through(&[
        DETAIN_KNOWN_ORGANIZERS,
        WATCH_THE_WORKPLACE,
        INFORMANT,
        FUSION_CENTER,
    ]);
    assert_eq!(
        decide_after(&five, &[ForceKind::CityPd]),
        waiting,
        "federal charges wait for the state force to detain"
    );
    assert_eq!(
        decide_after(&five, &[ForceKind::CityPd, ForceKind::StatePolice]),
        StateAdoptionDecision::Adopt(id(FEDERAL_CHARGES))
    );
    // The gate comes before the threat: with the tier below silent the State says so, whatever
    // the threat did.
    let (catalog, _) = opening();
    assert_eq!(
        practice_contract::decide_state_adoption(
            &catalog,
            &four,
            &StateTreeMemory::after_adoption(threat(5, 5, 5), 2),
            &threat(5, 5, 5),
            &BTreeSet::new(),
            plenty(),
            HORIZON,
        ),
        waiting
    );
    for (slug, opened) in [
        (OBSERVE_PUBLIC_ACTIVITY, true),
        (DETAIN_KNOWN_ORGANIZERS, true),
        (WATCH_THE_WORKPLACE, true),
        (INFORMANT, true),
        (FUSION_CENTER, false),
        (FEDERAL_CHARGES, false),
    ] {
        assert_eq!(
            practice_contract::tier_below_has_detained(&id(slug), &BTreeSet::new()),
            opened,
            "{slug} with no detention"
        );
    }
    assert_eq!(ForceKind::CityPd.tier_below(), None);
    assert_eq!(ForceKind::StatePolice.tier_below(), Some(ForceKind::CityPd));
    assert_eq!(
        ForceKind::Federal.tier_below(),
        Some(ForceKind::StatePolice)
    );
}

#[test]
fn nodes_four_to_six_cost_what_node_three_costs_and_only_set_tags() {
    let (catalog, _) = opening();
    let watch = catalog
        .get(&id(WATCH_THE_WORKPLACE))
        .expect("node 3 is in the catalog");
    for (slug, parent, tag, payer) in [
        (
            INFORMANT,
            WATCH_THE_WORKPLACE,
            INFORMANT_TAG,
            ForceKind::CityPd,
        ),
        (
            FUSION_CENTER,
            INFORMANT,
            FUSION_CENTER_TAG,
            ForceKind::StatePolice,
        ),
        (
            FEDERAL_CHARGES,
            FUSION_CENTER,
            FEDERAL_CHARGES_TAG,
            ForceKind::Federal,
        ),
    ] {
        let node = catalog.get(&id(slug)).expect("the node is in the catalog");
        assert_eq!(node.tree, TreeKind::State);
        assert_eq!(node.parent, Some(id(parent)), "{slug} hangs from {parent}");
        assert_eq!(
            node.requires,
            BTreeSet::from([id(parent)]),
            "{slug} requires"
        );
        assert!(node.excludes.is_empty(), "{slug} excludes nothing");
        assert_eq!(
            node.cost,
            EventCost {
                hours: 40,
                money_micros: 960_000_000
            },
            "{slug} costs 40 hours, $960"
        );
        assert_eq!(
            node.upkeep,
            EventCost {
                hours: 8,
                money_micros: 192_000_000
            },
            "{slug} keeps for 8 hours, $192, a period"
        );
        assert_eq!((node.cost, node.upkeep), (watch.cost, watch.upkeep));
        assert_eq!(
            node.grants,
            vec![NodeGrant::SetsTag(NodeTag::new(tag).expect("valid tag"))],
            "{slug} sets its tag and nothing else"
        );
        assert_eq!(practice_contract::state_tree_payer(&id(slug)), Some(payer));
    }
    for slug in [
        OBSERVE_PUBLIC_ACTIVITY,
        DETAIN_KNOWN_ORGANIZERS,
        WATCH_THE_WORKPLACE,
        INFORMANT,
    ] {
        assert_eq!(
            practice_contract::state_tree_payer(&id(slug)),
            Some(ForceKind::CityPd),
            "City PD pays for {slug}"
        );
    }
}

fn budgets(
    city: EventCost,
    state: EventCost,
    federal: EventCost,
) -> BTreeMap<ForceKind, EventCost> {
    BTreeMap::from([
        (ForceKind::CityPd, city),
        (ForceKind::StatePolice, state),
        (ForceKind::Federal, federal),
    ])
}

const UPKEEP: EventCost = EventCost {
    hours: 8,
    money_micros: 192_000_000,
};

#[test]
fn each_node_is_kept_from_its_own_payers_time() {
    let (catalog, _) = opening();
    let all = holding_through(&[
        DETAIN_KNOWN_ORGANIZERS,
        WATCH_THE_WORKPLACE,
        INFORMANT,
        FUSION_CENTER,
        FEDERAL_CHARGES,
    ]);
    let settled = practice_contract::settle_upkeep_by_payer(
        &catalog,
        &all,
        practice_contract::state_tree_payer,
        &budgets(plenty(), UPKEEP, UPKEEP),
    );
    assert!(settled.lapsed.is_empty(), "every payer keeps its node");
    assert_eq!(settled.holding, all);
    assert_eq!(
        settled.paid.get(&ForceKind::CityPd),
        Some(&EventCost {
            hours: 4 + 8 + 8 + 8,
            money_micros: 96_000_000 + 3 * 192_000_000
        }),
        "City PD pays nodes 1 to 4"
    );
    assert_eq!(settled.paid.get(&ForceKind::StatePolice), Some(&UPKEEP));
    assert_eq!(settled.paid.get(&ForceKind::Federal), Some(&UPKEEP));
    assert_eq!(
        settled.remaining.get(&ForceKind::StatePolice),
        Some(&EventCost::default()),
        "the state force spent exactly its time"
    );
}

#[test]
fn a_lapse_cascades_across_payers() {
    let (catalog, _) = opening();
    let all = holding_through(&[
        DETAIN_KNOWN_ORGANIZERS,
        WATCH_THE_WORKPLACE,
        INFORMANT,
        FUSION_CENTER,
        FEDERAL_CHARGES,
    ]);
    let short = EventCost { hours: 7, ..UPKEEP };
    let state_short = practice_contract::settle_upkeep_by_payer(
        &catalog,
        &all,
        practice_contract::state_tree_payer,
        &budgets(plenty(), short, plenty()),
    );
    assert_eq!(
        state_short.lapsed,
        vec![id(FUSION_CENTER), id(FEDERAL_CHARGES)],
        "node 5 lapses, and node 6 with it though the federal force could pay"
    );
    assert_eq!(
        state_short.holding,
        holding_through(&[DETAIN_KNOWN_ORGANIZERS, WATCH_THE_WORKPLACE, INFORMANT]),
        "the State decays to node 4"
    );
    assert_eq!(
        state_short.remaining.get(&ForceKind::Federal),
        Some(&plenty()),
        "the federal force pays for nothing that lapsed"
    );
    let federal_short = practice_contract::settle_upkeep_by_payer(
        &catalog,
        &all,
        practice_contract::state_tree_payer,
        &budgets(plenty(), plenty(), short),
    );
    assert_eq!(federal_short.lapsed, vec![id(FEDERAL_CHARGES)]);
    let absent = practice_contract::settle_upkeep_by_payer(
        &catalog,
        &all,
        practice_contract::state_tree_payer,
        &BTreeMap::from([(ForceKind::CityPd, plenty())]),
    );
    assert_eq!(
        absent.lapsed,
        vec![id(FUSION_CENTER), id(FEDERAL_CHARGES)],
        "a node whose force the campaign does not carry cannot be kept"
    );
    let city_short = practice_contract::settle_upkeep_by_payer(
        &catalog,
        &all,
        practice_contract::state_tree_payer,
        &budgets(
            EventCost {
                hours: 4 + 8,
                money_micros: plenty().money_micros,
            },
            plenty(),
            plenty(),
        ),
    );
    assert_eq!(
        city_short.lapsed,
        vec![
            id(WATCH_THE_WORKPLACE),
            id(INFORMANT),
            id(FUSION_CENTER),
            id(FEDERAL_CHARGES)
        ],
        "City PD dropping node 3 takes the nodes above it, whoever pays"
    );
}

#[test]
fn settling_with_one_payer_is_the_one_payer_settlement() {
    let (catalog, _) = opening();
    let all = holding_through(&[
        DETAIN_KNOWN_ORGANIZERS,
        WATCH_THE_WORKPLACE,
        INFORMANT,
        FUSION_CENTER,
        FEDERAL_CHARGES,
    ]);
    for hours in [0, 4, 11, 20, 27, 28, 36, 100] {
        let available = EventCost {
            hours,
            money_micros: plenty().money_micros,
        };
        let one = practice_contract::settle_upkeep(&catalog, &all, available);
        let by_payer = practice_contract::settle_upkeep_by_payer(
            &catalog,
            &all,
            |_| Some(()),
            &BTreeMap::from([((), available)]),
        );
        assert_eq!(one.holding, by_payer.holding, "{hours} hours");
        assert_eq!(one.lapsed, by_payer.lapsed, "{hours} hours");
        assert_eq!(
            one.paid,
            by_payer.paid.get(&()).copied().unwrap_or_default(),
            "{hours} hours"
        );
    }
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
        payer: ForceKind::CityPd,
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
    let digest =
        practice_contract::state_tree_decision_digest(&now, &memory, ForceKind::CityPd, available);
    assert_eq!(
        event.causes,
        vec![EventCause::Decision(digest)],
        "the one cause is the digest of what the State decided from"
    );
    let other = practice_contract::state_tree_decision_digest(
        &threat(1, 4, 0),
        &memory,
        ForceKind::CityPd,
        available,
    );
    assert_ne!(digest, other, "the digest covers the threat");
    assert_eq!(
        serde_json::to_value(basis.body()).expect("the body serializes")["payer"],
        serde_json::Value::Null,
        "a decision City PD pays for names no payer"
    );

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

#[test]
fn a_decision_the_state_force_pays_for_names_it() {
    let memory = StateTreeMemory::after_adoption(threat(1, 1, 0), 5);
    let now = threat(2, 1, 0);
    let city =
        practice_contract::state_tree_decision_digest(&now, &memory, ForceKind::CityPd, plenty());
    let state = practice_contract::state_tree_decision_digest(
        &now,
        &memory,
        ForceKind::StatePolice,
        plenty(),
    );
    let federal =
        practice_contract::state_tree_decision_digest(&now, &memory, ForceKind::Federal, plenty());
    assert!(
        city != state && state != federal && city != federal,
        "the payer is in the digest"
    );
    let basis = StateTreeDecisionBasis {
        threat_now: &now,
        memory: &memory,
        payer: ForceKind::StatePolice,
        available: plenty(),
    };
    assert_eq!(basis.digest(), state);
    assert_eq!(
        serde_json::to_value(basis.body()).expect("the body serializes")["payer"],
        serde_json::json!("state_police")
    );
    let (catalog, _) = opening();
    let event = practice_contract::state_adoption_events(
        &catalog,
        &StateAdoptionDecision::Adopt(id(FUSION_CENTER)),
        77,
        basis,
        12,
        0,
    )
    .expect("the adoption act is well formed")
    .expect("an adoption records an act");
    assert_eq!(
        event.actor,
        Some(EventActor::StateApparatus(77)),
        "the paying force adopts"
    );
    assert_eq!(event.causes, vec![EventCause::Decision(state)]);
}
