//! A case City PD opens from a stoppage (ADR344 R3, watch-the-workplace).

use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    CityPdCase, CityPdCaseSource, CityPdCaseStatus, CityPdError, DocumentedRecord, EventActor,
    EventCause, EventId, EventKind, EventPractice, ObservedStoppage, OrganizationMemberId,
    PerceivedThreat, StoppageCaseBasis, TreeHolding, TreeNodeId, DETAIN_KNOWN_ORGANIZERS,
    STRIKE_MEMORY_PERIODS, WATCH_THE_WORKPLACE,
};

const PD_ACTOR: u64 = 9;
const CAMPAIGN: [u8; 16] = [7; 16];
const ORGANIZATION: u64 = 41;
const WORKPLACE: u64 = 77;
const VENUE: [u8; 32] = [1; 32];
const RECORD: [u8; 32] = [2; 32];

fn id(slug: &str) -> TreeNodeId {
    TreeNodeId::new(slug).expect("the fixture slug is valid")
}

fn plenty() -> practice_contract::EventCost {
    practice_contract::EventCost {
        hours: 100_000,
        money_micros: 1_000_000_000_000,
    }
}

/// The holding with the first `nodes` nodes of the line after the root.
fn holding(nodes: usize) -> TreeHolding {
    let catalog = practice_contract::state_tree_catalog();
    let mut holding = practice_contract::state_tree_opening_holding(&catalog);
    for slug in [DETAIN_KNOWN_ORGANIZERS, WATCH_THE_WORKPLACE]
        .iter()
        .take(nodes)
    {
        holding = practice_contract::adopt(&catalog, &holding, &id(slug), plenty())
            .expect("the line adopts in order");
    }
    holding
}

fn captured(subject_id: u64) -> CityPdCase {
    let mut case = CityPdCase {
        case_id: [0; 32],
        actor_id: PD_ACTOR,
        subject_id,
        county: *b"26163",
        public_venue_id: VENUE,
        source_id: RECORD,
        source_kind: CityPdCaseSource::CapturedPublicRecord,
        source_receipt_id: None,
        case_source_witness_id: None,
        observed_period: 0,
        acquired_period: 0,
        status: CityPdCaseStatus::Closed,
    };
    case.case_id = practice_contract::city_pd_case_id(&case).expect("a valid case");
    case
}

fn member() -> OrganizationMemberId {
    OrganizationMemberId::derive(ORGANIZATION, [5; 32])
}

fn filed(organization_id: u64, record: [u8; 32]) -> DocumentedRecord {
    DocumentedRecord {
        member: member(),
        record,
        organization_id,
        acquired_period: 1,
    }
}

fn stoppage() -> ObservedStoppage {
    ObservedStoppage {
        site_id: [3; 32],
        unit_id: [4; 32],
        called_period: 5,
    }
}

fn basis<'a>(
    holding: &'a TreeHolding,
    cases: &'a [CityPdCase],
    records: &'a [DocumentedRecord],
) -> StoppageCaseBasis<'a> {
    StoppageCaseBasis {
        campaign_id: CAMPAIGN,
        holding,
        cases,
        records,
        organization_id: ORGANIZATION,
        workplace_id: WORKPLACE,
    }
}

#[test]
fn a_stoppage_at_a_linked_workplace_opens_one_case_once_the_state_holds_the_node() {
    let cases = [captured(WORKPLACE)];
    let records = [filed(ORGANIZATION, RECORD)];
    let held = holding(2);
    let opened = practice_contract::stoppage_case(&basis(&held, &cases, &records), &stoppage(), 6)
        .expect("the case forms")
        .expect("the State holds watch-the-workplace and the file links the workplace");
    assert_eq!(opened.source_kind, CityPdCaseSource::ObservedStoppage);
    assert_eq!(opened.status, CityPdCaseStatus::Open);
    assert_eq!(
        (opened.actor_id, opened.subject_id, opened.county),
        (PD_ACTOR, WORKPLACE, *b"26163"),
        "the case is City PD's own, on the workplace its file already names"
    );
    assert_eq!(opened.public_venue_id, VENUE);
    assert_eq!(
        (opened.observed_period, opened.acquired_period),
        (5, 6),
        "observed when the call was put, opened in City PD's period"
    );
    assert_eq!(
        opened.source_id,
        practice_contract::stoppage_source_id(CAMPAIGN, &stoppage())
    );
    assert_eq!(
        (opened.source_receipt_id, opened.case_source_witness_id),
        (None, None),
        "no venue record and no visit stands behind it"
    );
    practice_contract::validate_city_pd_case(&opened).expect("the case is valid");
    let bytes = practice_contract::encode_city_pd_case(&opened).expect("the case encodes");
    assert_eq!(
        practice_contract::decode_city_pd_case(&bytes).expect("the case decodes"),
        opened
    );

    // The same call opens no second case.
    let mut with_case = cases.to_vec();
    with_case.push(opened);
    assert_eq!(
        practice_contract::stoppage_case(&basis(&held, &with_case, &records), &stoppage(), 7),
        Ok(None)
    );
    // A later call at the same workplace is another stoppage.
    let later = ObservedStoppage {
        called_period: 9,
        ..stoppage()
    };
    assert!(
        practice_contract::stoppage_case(&basis(&held, &with_case, &records), &later, 9)
            .expect("the case forms")
            .is_some()
    );
}

#[test]
fn no_case_opens_without_the_node_or_without_the_link() {
    let cases = [captured(WORKPLACE)];
    let records = [filed(ORGANIZATION, RECORD)];
    for nodes in [0, 1] {
        assert_eq!(
            practice_contract::stoppage_case(
                &basis(&holding(nodes), &cases, &records),
                &stoppage(),
                6
            ),
            Ok(None),
            "a State that does not hold watch-the-workplace opens no case from a stoppage"
        );
    }
    let held = holding(2);
    assert_eq!(
        practice_contract::stoppage_case(&basis(&held, &cases, &[]), &stoppage(), 6),
        Ok(None),
        "a file that names no member of the organization links nothing"
    );
    assert_eq!(
        practice_contract::stoppage_case(
            &basis(&held, &cases, &[filed(ORGANIZATION + 1, RECORD)]),
            &stoppage(),
            6
        ),
        Ok(None),
        "a record of another organization does not link this one"
    );
    assert_eq!(
        practice_contract::stoppage_case(
            &basis(&held, &cases, &[filed(ORGANIZATION, [8; 32])]),
            &stoppage(),
            6
        ),
        Ok(None),
        "a record that is no case of City PD links no workplace"
    );
    assert_eq!(
        practice_contract::stoppage_case(
            &basis(&held, &[captured(WORKPLACE + 1)], &records),
            &stoppage(),
            6
        ),
        Ok(None),
        "a case on another workplace does not link the one that stopped"
    );
    assert_eq!(
        practice_contract::stoppage_case(&basis(&held, &cases, &records), &stoppage(), 4),
        Err(CityPdError::InvalidTiming),
        "City PD cannot open a case before the call was put"
    );
}

#[test]
fn a_stoppage_case_carries_no_receipt_and_no_witness() {
    let cases = [captured(WORKPLACE)];
    let records = [filed(ORGANIZATION, RECORD)];
    let held = holding(2);
    let opened = practice_contract::stoppage_case(&basis(&held, &cases, &records), &stoppage(), 6)
        .expect("the case forms")
        .expect("the case opens");
    for (receipt, witness) in [(Some([9; 32]), None), (None, Some([9; 32]))] {
        let mut forged = opened.clone();
        forged.source_receipt_id = receipt;
        forged.case_source_witness_id = witness;
        forged.case_id = practice_contract::city_pd_case_id(&forged).expect("an identity");
        assert_eq!(
            practice_contract::validate_city_pd_case(&forged),
            Err(CityPdError::InvalidProvenance)
        );
    }
}

#[test]
fn the_threat_counts_the_stoppage_cases_of_the_last_thirteen_periods() {
    let cases = [captured(WORKPLACE)];
    let records = [filed(ORGANIZATION, RECORD)];
    let held = holding(2);
    let mut file = cases.to_vec();
    for called_period in [2, 5] {
        let call = ObservedStoppage {
            called_period,
            ..stoppage()
        };
        let opened =
            practice_contract::stoppage_case(&basis(&held, &file, &records), &call, called_period)
                .expect("the case forms")
                .expect("the case opens");
        file.push(opened);
    }
    assert_eq!(STRIKE_MEMORY_PERIODS, 13, "the ruling's 13 turns (Q3)");
    assert_eq!(
        practice_contract::stoppages_documented(&cases, 6),
        0,
        "a captured record is no strike"
    );
    assert_eq!(practice_contract::stoppages_documented(&file, 6), 2);
    assert_eq!(
        practice_contract::stoppages_documented(&file, 14),
        2,
        "a case opened in period 2 is within the 13 periods that end with period 14"
    );
    assert_eq!(practice_contract::stoppages_documented(&file, 15), 1);
    assert_eq!(practice_contract::stoppages_documented(&file, 18), 0);
    assert_eq!(
        PerceivedThreat::from_city_pd(&file, 0, practice_contract::stoppages_documented(&file, 6))
            .strikes_last_13,
        2
    );
}

#[test]
fn the_case_is_an_act_of_the_node_caused_by_the_call_and_its_decision() {
    let cases = [captured(WORKPLACE)];
    let records = [filed(ORGANIZATION, RECORD), filed(ORGANIZATION + 1, RECORD)];
    let held = holding(2);
    let view = basis(&held, &cases, &records);
    let opened = practice_contract::stoppage_case(&view, &stoppage(), 6)
        .expect("the case forms")
        .expect("the case opens");
    let call = EventId([6; 32]);
    let linked = practice_contract::stoppage_case_links(&view.cases, &view.records, &opened);
    assert_eq!(
        linked,
        vec![filed(ORGANIZATION, RECORD), filed(ORGANIZATION + 1, RECORD)],
        "every file row on a record of the workplace, in the file's order"
    );
    let filed_events = practice_contract::stoppage_case_events(&opened, &linked, call, 4)
        .expect("the events form");
    let act = &filed_events.events.act;
    let node = practice_contract::state_tree_catalog()
        .get(&id(WATCH_THE_WORKPLACE))
        .expect("the node")
        .identity();
    assert_eq!(act.kind, EventKind::Act);
    assert_eq!(act.actor, Some(EventActor::StateApparatus(PD_ACTOR)));
    assert_eq!(act.practice, Some(EventPractice::TreeNode(node)));
    assert_eq!(act.cell, None, "the State acts outside the player's grid");
    assert_eq!(
        act.causes,
        vec![
            EventCause::Event(call),
            EventCause::Decision(filed_events.decision.digest)
        ]
    );
    assert_eq!((act.period, act.ordinal), (6, 4));
    assert_eq!(
        act.cost,
        practice_contract::EventCost::default(),
        "the node's upkeep pays for the workplace file; the case has no price of its own"
    );
    let outcome = filed_events.events.outcome.as_ref().expect("the outcome");
    assert_eq!(outcome.causes, vec![EventCause::Event(act.event_id())]);
    assert_eq!((outcome.period, outcome.ordinal), (6, 5));
    assert_eq!(outcome.writes.len(), 1);
    assert!(outcome.writes[0].starts_with("city-pd/case-opened-from-stoppage/"));
    practice_contract::validate_event_dag(&[act.clone(), outcome.clone()])
        .expect_err("the call is an event of the record, not of these two");

    let body: serde_json::Value =
        serde_json::from_slice(&filed_events.decision.body_json).expect("the body is JSON");
    assert_eq!(body["node"], WATCH_THE_WORKPLACE);
    assert_eq!(body["case"]["source_kind"], "observed_stoppage");
    assert_eq!(body["linked_by"].as_array().map(Vec::len), Some(2));
    assert_eq!(
        filed_events.decision.kind,
        practice_contract::DecisionKind::CityPdDecision
    );
    // A closed case files the same decision: the body is the case as City PD opened it.
    let mut closed = opened.clone();
    closed.status = CityPdCaseStatus::Closed;
    assert_eq!(
        practice_contract::stoppage_case_events(&closed, &linked, call, 4)
            .expect("the events form")
            .decision,
        filed_events.decision
    );
}
