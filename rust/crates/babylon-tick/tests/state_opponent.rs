use babylon_graph::dossier::Dossier;
use babylon_graph::substrate::NodeId;
use babylon_kernel::currency::Currency;
use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    CityPdActMass, CityPdCase, CityPdCaseSource, CityPdCaseStatus, CityPdConfig, CityPdDecision,
    CityPdDecisionReceipt, CityPdError, CityPdRecordedOdds, CITY_PD_MAX_COST, CITY_PD_MAX_ROWS,
    CITY_PD_WAIT_ACT,
};
use babylon_tick::state_opponent::{self, CityPdRollInput, CityPdState};
use std::collections::BTreeMap;
fn run_decision(
    config: &CityPdConfig,
    state: &CityPdState,
    available: Currency,
    period: u64,
) -> Result<CityPdDecisionReceipt, CityPdError> {
    run_decision_after_visits(config, state, &BTreeMap::new(), available, period)
}
fn run_decision_after_visits(
    config: &CityPdConfig,
    state: &CityPdState,
    last_visits: &BTreeMap<[u8; 32], u64>,
    available: Currency,
    period: u64,
) -> Result<CityPdDecisionReceipt, CityPdError> {
    run_decision_with_roll(config, state, last_visits, available, period, None)
}
fn run_decision_with_roll(
    config: &CityPdConfig,
    state: &CityPdState,
    last_visits: &BTreeMap<[u8; 32], u64>,
    available: Currency,
    period: u64,
    roll: Option<CityPdRollInput<'_>>,
) -> Result<CityPdDecisionReceipt, CityPdError> {
    use babylon_graph::memory::MemoryGraph;
    use babylon_graph::stable_element::StableElementResolver;
    use babylon_graph::substrate::GraphSubstrate;
    use std::collections::HashMap;
    let mut graph = MemoryGraph::new();
    let mut names = HashMap::new();
    for id in 0..=30 {
        let node = graph
            .add_node("actor")
            .expect("valid identity test fixture");
        let name = match id {
            20 => "a20".to_owned(),
            30 => "b30".to_owned(),
            _ => format!("node{id}"),
        };
        names.insert(node, name);
    }
    let resolver = StableElementResolver::seal(&graph, "demo/world", &names, &HashMap::new())
        .expect("valid identity test fixture");
    let bindings = (0..=30)
        .map(|id| {
            (
                id,
                resolver
                    .node_key(NodeId(id))
                    .expect("valid identity test fixture")
                    .clone(),
            )
        })
        .collect::<Vec<_>>();
    let turn = state_opponent::CityPdTurn {
        last_visits,
        available,
        period,
    };
    state_opponent::decide_city_pd_rolled(config, state, &resolver, &bindings, turn, roll)
}
fn config() -> CityPdConfig {
    CityPdConfig {
        schema_version: 2,
        campaign_id: [1; 16],
        actor_id: 9,
        authority_id: [2; 16],
        county: *b"26163",
        public_account_id: [3; 32],
        agency_account_id: [4; 32],
        investigator_household_account_id: [5; 32],
        investigator_entitlement_id: [6; 32],
        labor_unit_id: [7; 32],
        visit_hours: 2,
        hourly_wage_micros: 3,
        visit_cost_micros: 6,
        appropriation_micros: 6,
        appropriation_priority: 0,
        payroll_site_account_id: [10; 32],
        payroll_positions: 2,
        payroll_hours_per_position: 4,
        payroll_site_hours: None,
        payroll_micros: 24,
        visits_per_period: 1,
        content_digest: [8; 32],
        policy_source_digest: [9; 32],
    }
}
/// One visit hour at `wage`: the visit, the appropriation and the payroll follow the wage.
fn reprice(c: &mut CityPdConfig, wage: i128) {
    c.hourly_wage_micros = wage;
    c.visit_cost_micros = wage;
    c.appropriation_micros = wage;
    c.payroll_micros =
        i128::from(c.payroll_positions) * i128::from(c.payroll_hours_per_position) * wage;
}
fn case(subject_id: u64, source: u8) -> CityPdCase {
    let mut c = CityPdCase {
        case_id: [0; 32],
        actor_id: 9,
        subject_id,
        county: *b"26163",
        public_venue_id: [1; 32],
        source_id: [source; 32],
        source_kind: CityPdCaseSource::CapturedPublicRecord,
        source_receipt_id: None,
        case_source_witness_id: None,
        observed_period: 0,
        acquired_period: 0,
        status: CityPdCaseStatus::Open,
    };
    c.case_id = practice_contract::city_pd_case_id(&c).expect("valid City PD test fixture");
    c
}
#[test]
fn decision_distinguishes_no_cases_funds_and_selection() {
    let mut state = CityPdState {
        dossier: Dossier::new(NodeId(9)),
        cases: vec![],
        last_decision: None,
    };
    assert_eq!(
        run_decision(&config(), &state, Currency::from_micro_units(0), 0)
            .expect("valid City PD test fixture")
            .decision,
        CityPdDecision::NoCases
    );
    state.dossier.resolve_node(NodeId(20));
    state.cases.push(case(20, 2));
    assert_eq!(
        run_decision(&config(), &state, Currency::from_micro_units(0), 0)
            .expect("valid City PD test fixture")
            .decision,
        CityPdDecision::NoFunds {
            available_micros: 0,
            required_micros: 6
        }
    );
    let decision = run_decision(&config(), &state, Currency::from_micro_units(6), 1)
        .expect("valid City PD test fixture");
    let CityPdDecision::Selected(intent) = decision.decision else {
        panic!("selected")
    };
    assert_eq!(intent.resolve_period, 2);
}

#[test]
fn choices_are_order_independent_and_choose_one() {
    let mut a = Dossier::new(NodeId(9));
    a.resolve_node(NodeId(30));
    a.resolve_node(NodeId(20));
    let mut b = Dossier::new(NodeId(9));
    b.resolve_node(NodeId(20));
    b.resolve_node(NodeId(30));
    let first = case(20, 2);
    let second = case(20, 3);
    let other = case(30, 4);
    let other_id = other.case_id;
    let left = CityPdState {
        dossier: a,
        cases: vec![other.clone(), first.clone(), second.clone()],
        last_decision: None,
    };
    let right = CityPdState {
        dossier: b,
        cases: vec![second.clone(), first.clone(), other],
        last_decision: None,
    };
    let d = run_decision(&config(), &left, Currency::from_micro_units(100), 0)
        .expect("valid City PD test fixture");
    assert_eq!(
        d,
        run_decision(&config(), &right, Currency::from_micro_units(100), 0)
            .expect("valid City PD test fixture")
    );
    let mut different_tie_belief = right.clone();
    different_tie_belief
        .dossier
        .resolve_edge("believed-only", NodeId(20), NodeId(30));
    assert_eq!(
        d,
        run_decision(
            &config(),
            &different_tie_belief,
            Currency::from_micro_units(100),
            0,
        )
        .expect("private ties are not a decision input")
    );
    let CityPdDecision::Selected(intent) = &d.decision else {
        panic!("selected")
    };
    // No case has been visited, so the lowest case identity is chosen.
    let lowest = first.case_id.min(second.case_id).min(other_id);
    assert_eq!(intent.case_id, lowest);
    assert_eq!(intent.subject_id, if lowest == other_id { 30 } else { 20 });
    assert_ne!(
        d.decision_basis_digest,
        run_decision(&config(), &left, Currency::from_micro_units(99), 0)
            .expect("valid City PD test fixture")
            .decision_basis_digest
    );
    let mut different = right;
    different.dossier.forget_node(NodeId(20));
    different.cases.retain(|c| c.subject_id == 30);
    let CityPdDecision::Selected(intent) =
        run_decision(&config(), &different, Currency::from_micro_units(6), 0)
            .expect("valid City PD test fixture")
            .decision
    else {
        panic!("selected")
    };
    assert_eq!(intent.subject_id, 30);
}
#[test]
fn city_pd_visits_the_open_case_it_visited_least_recently() {
    let mut dossier = Dossier::new(NodeId(9));
    dossier.resolve_node(NodeId(20));
    let mut held = case(20, 2);
    let mut later = case(20, 3);
    let mut newest = case(20, 4);
    for (row, acquired) in [(&mut held, 1), (&mut later, 2), (&mut newest, 5)] {
        row.acquired_period = acquired;
        row.case_id = practice_contract::city_pd_case_id(row).expect("valid City PD test fixture");
    }
    let state = CityPdState {
        dossier,
        cases: vec![held.clone(), later.clone(), newest.clone()],
        last_decision: None,
    };
    let chosen = |visits: &[([u8; 32], u64)]| {
        let visits: BTreeMap<_, _> = visits.iter().copied().collect();
        let CityPdDecision::Selected(intent) =
            run_decision_after_visits(&config(), &state, &visits, Currency::from_micro_units(6), 6)
                .expect("valid City PD test fixture")
                .decision
        else {
            panic!("selected")
        };
        intent.case_id
    };
    // No visit yet: the case acquired earliest.
    let lowest = held.case_id.min(later.case_id).min(newest.case_id);
    assert_eq!(chosen(&[]), held.case_id);
    // A case that a visit cannot close stays open, but it waits behind every case not yet
    // visited, so it cannot hold City PD for good.
    assert_eq!(
        chosen(&[(held.case_id, 2), (later.case_id, 3)]),
        newest.case_id,
        "a case never visited comes before every visited case"
    );
    assert_eq!(
        chosen(&[(held.case_id, 6), (later.case_id, 3), (newest.case_id, 6)]),
        later.case_id,
        "then the case whose last visit is oldest"
    );
    assert_eq!(
        chosen(&[(held.case_id, 6), (later.case_id, 6), (newest.case_id, 6)]),
        lowest,
        "visits in one period tie, and the lowest case identity wins"
    );
}

#[test]
fn a_case_never_visited_waits_only_behind_cases_acquired_before_it() {
    // Under steady activity a new case arrives every period. A case never visited must not wait
    // behind each newer case whose identity happens to sort below its own.
    let mut dossier = Dossier::new(NodeId(9));
    dossier.resolve_node(NodeId(20));
    let acquired = |source: u8, period: u64| {
        let mut row = case(20, source);
        row.acquired_period = period;
        row.case_id = practice_contract::city_pd_case_id(&row).expect("valid City PD test fixture");
        row
    };
    let newer: Vec<CityPdCase> = (12..=18_u8)
        .map(|period| acquired(period, u64::from(period)))
        .collect();
    let highest_newer = newer
        .iter()
        .map(|row| row.case_id)
        .max()
        .expect("seven newer cases");
    // A case acquired in period 11 whose identity sorts above every newer case's.
    let early = (100..=u8::MAX)
        .map(|source| acquired(source, 11))
        .find(|row| row.case_id > highest_newer)
        .expect("a source whose case identity sorts above the newer cases'");
    let mut visits = BTreeMap::new();
    let mut order = Vec::new();
    for period in 12..=18 {
        let mut cases = vec![early.clone()];
        cases.extend(
            newer
                .iter()
                .filter(|row| row.acquired_period <= period)
                .cloned(),
        );
        let state = CityPdState {
            dossier: dossier.clone(),
            cases,
            last_decision: None,
        };
        let CityPdDecision::Selected(intent) = run_decision_after_visits(
            &config(),
            &state,
            &visits,
            Currency::from_micro_units(6),
            period,
        )
        .expect("valid City PD test fixture")
        .decision
        else {
            panic!("selected")
        };
        order.push(intent.case_id);
        // The visit completes at the next close and documents nothing new, so the case stays
        // open.
        visits.insert(intent.case_id, period + 1);
    }
    let mut expected = vec![early.case_id];
    expected.extend(newer.iter().take(6).map(|row| row.case_id));
    assert_eq!(
        order, expected,
        "each case never visited is reached in the order City PD acquired it"
    );
}

#[test]
fn a_visit_record_must_name_a_held_case_in_a_period_it_could_resolve_in() {
    let mut dossier = Dossier::new(NodeId(9));
    dossier.resolve_node(NodeId(20));
    let mut row = case(20, 2);
    row.acquired_period = 2;
    row.case_id = practice_contract::city_pd_case_id(&row).expect("valid City PD test fixture");
    let state = CityPdState {
        dossier,
        cases: vec![row.clone()],
        last_decision: None,
    };
    let run = |visits: &[([u8; 32], u64)]| {
        let visits: BTreeMap<_, _> = visits.iter().copied().collect();
        run_decision_after_visits(&config(), &state, &visits, Currency::from_micro_units(6), 4)
            .map(|receipt| receipt.decision_basis_digest)
    };
    assert_eq!(run(&[([7; 32], 3)]), Err(CityPdError::InvalidReceipt));
    assert_eq!(run(&[(row.case_id, 2)]), Err(CityPdError::InvalidTiming));
    assert_eq!(run(&[(row.case_id, 5)]), Err(CityPdError::InvalidTiming));
    let never = run(&[]).expect("a case never visited");
    let at_three = run(&[(row.case_id, 3)]).expect("a visit in period 3");
    let at_four = run(&[(row.case_id, 4)]).expect("a visit in period 4");
    assert_ne!(
        never, at_three,
        "the basis binds whether a case was visited"
    );
    assert_ne!(at_three, at_four, "and the period of its last visit");
}

#[test]
fn rejects_foreign_unknown_duplicate_and_bad_time() {
    let mut dossier = Dossier::new(NodeId(9));
    dossier.resolve_node(NodeId(20));
    let mut state = CityPdState {
        dossier,
        cases: vec![case(20, 2)],
        last_decision: None,
    };
    let run = |s: &CityPdState| run_decision(&config(), s, Currency::from_micro_units(6), 0);
    state.cases.push(state.cases[0].clone());
    assert_eq!(run(&state), Err(CityPdError::DuplicateCase));
    state.cases.pop();
    state.dossier.forget_node(NodeId(20));
    assert_eq!(run(&state), Err(CityPdError::UnknownSubject));
    state.dossier.resolve_node(NodeId(20));
    state.cases[0].actor_id = 10;
    state.cases[0].case_id =
        practice_contract::city_pd_case_id(&state.cases[0]).expect("valid City PD test fixture");
    assert_eq!(run(&state), Err(CityPdError::WrongOwner));
    state.cases[0].actor_id = 9;
    state.cases[0].county = *b"26161";
    state.cases[0].case_id =
        practice_contract::city_pd_case_id(&state.cases[0]).expect("valid City PD test fixture");
    assert_eq!(run(&state), Err(CityPdError::CountyMismatch));
    state.cases[0].county = *b"26163";
    state.cases[0].acquired_period = 1;
    state.cases[0].case_id =
        practice_contract::city_pd_case_id(&state.cases[0]).expect("valid City PD test fixture");
    assert_eq!(run(&state), Err(CityPdError::InvalidTiming));
    assert_eq!(
        run_decision(&config(), &state, Currency::from_micro_units(-1), 0),
        Err(CityPdError::NegativeBalance)
    );
    state.cases[0].acquired_period = 0;
    state.cases[0].case_id =
        practice_contract::city_pd_case_id(&state.cases[0]).expect("valid City PD test fixture");
    assert_eq!(
        run_decision(&config(), &state, Currency::from_micro_units(6), u64::MAX),
        Err(CityPdError::Arithmetic)
    );
}

#[test]
fn basis_is_independently_pinned_and_price_bound_is_inclusive() {
    let mut dossier = Dossier::new(NodeId(9));
    dossier.resolve_node(NodeId(20));
    let state = CityPdState {
        dossier,
        cases: vec![case(20, 2)],
        last_decision: None,
    };
    let d = run_decision(&config(), &state, Currency::from_micro_units(6), 1)
        .expect("valid City PD test fixture");
    // Independently framed v4 preimage: known config and case digests, actor 9,
    // period 1, balance 6, the stable node key demo/world/a20, and the one open case,
    // acquired in period 0, with no completed visit (presence byte 0, period 0).
    assert_eq!(
        d.decision_basis_digest,
        [
            0x2f, 0x05, 0x2a, 0x60, 0x29, 0xd2, 0x58, 0x3c, 0x72, 0xb5, 0x16, 0x0b, 0x7a, 0x67,
            0x52, 0x80, 0xc8, 0x7c, 0x58, 0x18, 0xec, 0xfe, 0x40, 0x61, 0xd2, 0xc0, 0x32, 0xb5,
            0x97, 0xcf, 0xe5, 0xe3,
        ]
    );
    assert_eq!(
        run_decision(&config(), &state, Currency::from_micro_units(5), 1)
            .expect("valid City PD test fixture")
            .decision,
        CityPdDecision::NoFunds {
            available_micros: 5,
            required_micros: 6
        }
    );
    let mut c = config();
    c.visit_hours = 1;
    reprice(&mut c, CITY_PD_MAX_COST);
    assert!(matches!(
        run_decision(&c, &state, Currency::from_micro_units(CITY_PD_MAX_COST), 1)
            .expect("valid City PD test fixture")
            .decision,
        CityPdDecision::Selected(_)
    ));
    reprice(&mut c, CITY_PD_MAX_COST + 1);
    assert_eq!(
        run_decision(
            &c,
            &state,
            Currency::from_micro_units(CITY_PD_MAX_COST + 1),
            1
        ),
        Err(CityPdError::InvalidPrice)
    );
    c.hourly_wage_micros = i128::MAX;
    c.visit_hours = 2;
    c.visit_cost_micros = 6;
    assert_eq!(
        run_decision(&c, &state, Currency::from_micro_units(6), 1),
        Err(CityPdError::Arithmetic)
    );
}

#[test]
fn validates_owner_provenance_closed_cases_and_case_limit() {
    let mut dossier = Dossier::new(NodeId(9));
    dossier.resolve_node(NodeId(20));
    let mut state = CityPdState {
        dossier,
        cases: vec![case(20, 2)],
        last_decision: None,
    };
    state.dossier = Dossier::new(NodeId(10));
    assert_eq!(
        run_decision(&config(), &state, Currency::from_micro_units(0), 0),
        Err(CityPdError::WrongOwner)
    );
    state.dossier = Dossier::new(NodeId(9));
    state.dossier.resolve_node(NodeId(20));
    state.cases[0].source_kind = CityPdCaseSource::ObservedOrganizerReceipt;
    assert_eq!(
        run_decision(&config(), &state, Currency::from_micro_units(6), 0),
        Err(CityPdError::InvalidProvenance)
    );
    state.cases[0] = case(20, 2);
    state.cases[0].status = CityPdCaseStatus::Closed;
    assert_eq!(
        run_decision(&config(), &state, Currency::from_micro_units(0), 0)
            .expect("valid City PD test fixture")
            .decision,
        CityPdDecision::NoCases
    );
    state.cases = vec![case(20, 2); CITY_PD_MAX_ROWS + 1];
    assert_eq!(
        run_decision(&config(), &state, Currency::from_micro_units(0), 0),
        Err(CityPdError::SizeLimit)
    );
}

#[test]
fn decision_basis_literal_bytes_and_each_input_are_bound() {
    let mut dossier = Dossier::new(NodeId(9));
    dossier.resolve_node(NodeId(20));
    let state = CityPdState {
        dossier,
        cases: vec![case(20, 2)],
        last_decision: None,
    };
    let original = run_decision(&config(), &state, Currency::from_micro_units(6), 1)
        .expect("valid identity test fixture")
        .decision_basis_digest;
    let basis = |c: &CityPdConfig, s: &CityPdState, balance, period| {
        run_decision(c, s, Currency::from_micro_units(balance), period)
            .expect("changed decision")
            .decision_basis_digest
    };
    let mut changed_config = config();
    changed_config.content_digest = [10; 32];
    assert_ne!(basis(&changed_config, &state, 6, 1), original);
    assert_ne!(basis(&config(), &state, 7, 1), original);
    assert_ne!(basis(&config(), &state, 6, 2), original);
    let mut changed_scope = state.clone();
    changed_scope.dossier.resolve_node(NodeId(30));
    assert_ne!(basis(&config(), &changed_scope, 6, 1), original);
    let mut changed_case = state.clone();
    changed_case.cases[0] = case(20, 3);
    assert_ne!(basis(&config(), &changed_case, 6, 1), original);
    let mut added_case = state.clone();
    added_case.cases.push(case(20, 3));
    assert_ne!(basis(&config(), &added_case, 6, 1), original);
    let mut closed = state.clone();
    closed.cases[0].status = CityPdCaseStatus::Closed;
    assert_eq!(closed.cases[0].case_id, state.cases[0].case_id);
    assert_ne!(basis(&config(), &closed, 6, 1), original);
    let mut actor_config = config();
    actor_config.actor_id = 10;
    let mut actor_state = state.clone();
    actor_state.dossier = Dossier::new(NodeId(10));
    actor_state.dossier.resolve_node(NodeId(20));
    actor_state.cases[0].actor_id = 10;
    actor_state.cases[0].case_id =
        practice_contract::city_pd_case_id(&actor_state.cases[0]).expect("changed case");
    assert_ne!(basis(&actor_config, &actor_state, 6, 1), original);
}

#[derive(Clone, Copy)]
enum AllocationOrder {
    Original,
    Reordered,
}

fn reconstructed_fixture(
    order: AllocationOrder,
) -> (
    babylon_graph::stable_element::StableElementResolver,
    CityPdState,
) {
    use babylon_graph::memory::MemoryGraph;
    use babylon_graph::stable_element::StableElementResolver;
    use babylon_graph::substrate::GraphSubstrate;
    use std::collections::HashMap;
    let mut graph = MemoryGraph::new();
    let mut names = HashMap::new();
    if matches!(order, AllocationOrder::Reordered) {
        let hidden = graph.add_node("actor").expect("hidden actor");
        names.insert(hidden, "hidden".to_owned());
    }
    let a = graph.add_node("actor").expect("actor");
    let b = graph.add_node("actor").expect("actor");
    let c = graph.add_node("actor").expect("actor");
    let (agency, alpha, beta) = if matches!(order, AllocationOrder::Reordered) {
        (c, b, a)
    } else {
        (a, b, c)
    };
    names.insert(agency, "agency".to_owned());
    names.insert(alpha, "a20".to_owned());
    names.insert(beta, "b30".to_owned());
    let resolver = StableElementResolver::seal(&graph, "demo/world", &names, &HashMap::new())
        .expect("sealed identities");
    let mut dossier = Dossier::new(agency);
    dossier.resolve_edge("false-belief", alpha, beta);
    (
        resolver,
        CityPdState {
            dossier,
            cases: vec![case(30, 3), case(20, 2)],
            last_decision: None,
        },
    )
}

#[test]
fn semantic_cases_and_decisions_survive_graph_reconstruction() {
    use babylon_graph::stable_element::StableElementResolver;

    let (resolver_a, state_a) = reconstructed_fixture(AllocationOrder::Original);
    let (resolver_b, state_b) = reconstructed_fixture(AllocationOrder::Reordered);
    let bindings = |resolver: &StableElementResolver| {
        [(9, "agency"), (20, "a20"), (30, "b30")]
            .into_iter()
            .map(|(id, name)| {
                (
                    id,
                    resolver
                        .node_key(
                            resolver
                                .node_handle_by_local_name(name)
                                .expect("valid identity test fixture"),
                        )
                        .expect("valid identity test fixture")
                        .clone(),
                )
            })
            .collect::<Vec<_>>()
    };
    let a = state_opponent::decide_city_pd(
        &config(),
        &state_a,
        &resolver_a,
        &bindings(&resolver_a),
        &BTreeMap::new(),
        Currency::from_micro_units(6),
        1,
    )
    .expect("first semantic decision");
    let b = state_opponent::decide_city_pd(
        &config(),
        &state_b,
        &resolver_b,
        &bindings(&resolver_b),
        &BTreeMap::new(),
        Currency::from_micro_units(6),
        1,
    )
    .expect("reconstructed semantic decision");
    assert_eq!(a, b);
    assert_eq!(
        practice_contract::encode_city_pd_decision(&a).expect("first receipt bytes"),
        practice_contract::encode_city_pd_decision(&b).expect("reconstructed receipt bytes")
    );
    for close in [false, true] {
        let mut left = state_a.clone();
        let mut right = state_b.clone();
        if close {
            for case in left.cases.iter_mut().chain(&mut right.cases) {
                case.status = CityPdCaseStatus::Closed;
            }
        }
        let decide = |state: &CityPdState, resolver: &StableElementResolver| {
            state_opponent::decide_city_pd(
                &config(),
                state,
                resolver,
                &bindings(resolver),
                &BTreeMap::new(),
                Currency::from_micro_units(0),
                1,
            )
            .expect("reconstructed refusal decision")
        };
        let left_decision = decide(&left, &resolver_a);
        let right_decision = decide(&right, &resolver_b);
        assert_eq!(left_decision, right_decision);
        if close {
            assert_eq!(left_decision.decision, CityPdDecision::NoCases);
        } else {
            assert!(matches!(
                left_decision.decision,
                CityPdDecision::NoFunds { .. }
            ));
        }
    }
    let CityPdDecision::Selected(intent) = a.decision else {
        panic!("selected")
    };
    let CityPdDecision::Selected(intent_b) = b.decision else {
        panic!("selected")
    };
    assert_eq!(
        practice_contract::encode_city_pd_intent(&intent).expect("first intent bytes"),
        practice_contract::encode_city_pd_intent(&intent_b).expect("reconstructed intent bytes")
    );
    // Neither case has been visited, so the lowest case identity is chosen, whatever the
    // graph's handles.
    let lowest = state_a
        .cases
        .iter()
        .map(|case| case.case_id)
        .min()
        .expect("two cases");
    assert_eq!(intent.case_id, lowest);
}

#[test]
fn rejects_case_targeting_its_own_semantic_actor() {
    let (resolver, mut state) = reconstructed_fixture(AllocationOrder::Original);
    let owner = state.dossier.owner();
    state.dossier = Dossier::new(owner);
    state.dossier.resolve_node(owner);
    state.cases = vec![case(config().actor_id, 2)];
    practice_contract::validate_city_pd_case(&state.cases[0]).expect("valid self-subject case");
    let bindings = [(
        config().actor_id,
        resolver.node_key(owner).expect("sealed owner").clone(),
    )];
    assert_eq!(
        state_opponent::decide_city_pd(
            &config(),
            &state,
            &resolver,
            &bindings,
            &BTreeMap::new(),
            Currency::from_micro_units(6),
            0,
        ),
        Err(CityPdError::InvalidIdentity)
    );
}

#[test]
fn rejects_missing_conflicting_aliased_and_foreign_relevant_bindings() {
    use babylon_graph::memory::MemoryGraph;
    use babylon_graph::stable_element::{StableElementKey, StableElementResolver};
    use babylon_graph::substrate::GraphSubstrate;
    use std::collections::HashMap;
    let mut graph = MemoryGraph::new();
    let owner = graph
        .add_node("actor")
        .expect("valid identity test fixture");
    let subject = graph
        .add_node("actor")
        .expect("valid identity test fixture");
    let other = graph
        .add_node("actor")
        .expect("valid identity test fixture");
    let names = HashMap::from([
        (owner, "agency".to_owned()),
        (subject, "a20".to_owned()),
        (other, "other".to_owned()),
    ]);
    let resolver = StableElementResolver::seal(&graph, "demo/world", &names, &HashMap::new())
        .expect("valid identity test fixture");
    let agency = resolver
        .node_key(owner)
        .expect("valid identity test fixture")
        .clone();
    let target = resolver
        .node_key(subject)
        .expect("valid identity test fixture")
        .clone();
    let other_key = resolver
        .node_key(other)
        .expect("valid identity test fixture")
        .clone();
    let mut dossier = Dossier::new(owner);
    dossier.resolve_node(subject);
    let state = CityPdState {
        dossier,
        cases: vec![case(20, 2)],
        last_decision: None,
    };
    let run = |bindings: &[(u64, StableElementKey)]| {
        state_opponent::decide_city_pd(
            &config(),
            &state,
            &resolver,
            bindings,
            &BTreeMap::new(),
            Currency::from_micro_units(6),
            0,
        )
    };
    assert_eq!(
        run(&[(9, agency.clone())]),
        Err(CityPdError::InvalidIdentity)
    );
    assert_eq!(
        run(&[(9, agency.clone()), (20, target.clone()), (20, other_key)]),
        Err(CityPdError::InvalidIdentity)
    );
    assert_eq!(
        run(&[(9, agency.clone()), (20, agency.clone())]),
        Err(CityPdError::InvalidIdentity)
    );
    let foreign = StableElementKey::Node {
        scenario: "other/world".to_owned(),
        local_name: "a20".to_owned(),
    };
    assert_eq!(
        run(&[(9, agency.clone()), (20, foreign.clone())]),
        Err(CityPdError::InvalidIdentity)
    );
    let missing = StableElementKey::Node {
        scenario: "demo/world".to_owned(),
        local_name: "missing".to_owned(),
    };
    assert_eq!(
        run(&[(9, agency.clone()), (20, missing)]),
        Err(CityPdError::InvalidIdentity)
    );
    let valid = [(9, agency), (20, target)];
    let expected = run(&valid).expect("valid identity test fixture");
    let mut with_hidden = valid.to_vec();
    with_hidden.push((999, foreign));
    assert_eq!(
        run(&with_hidden).expect("valid identity test fixture"),
        expected
    );
}

/// Two open cases (subjects 20 and 30) City PD can afford, and recorded odds over them and wait
/// in thirds: a quarter of the draw space each, the rest wait.
fn rolled_world() -> (CityPdState, CityPdRecordedOdds, [u8; 32], [u8; 32]) {
    let mut state = CityPdState {
        dossier: Dossier::new(NodeId(9)),
        cases: vec![case(20, 2), case(30, 3)],
        last_decision: None,
    };
    state.dossier.resolve_node(NodeId(20));
    state.dossier.resolve_node(NodeId(30));
    let (a, b) = (state.cases[0].case_id, state.cases[1].case_id);
    let odds = CityPdRecordedOdds {
        actor_id: 9,
        source_period: 4,
        record_sha256: [7; 32],
        acts: vec![
            CityPdActMass {
                act: practice_contract::city_pd_visit_act(20),
                mass_nanounits: 250_000_000,
            },
            CityPdActMass {
                act: practice_contract::city_pd_visit_act(30),
                mass_nanounits: 250_000_000,
            },
            CityPdActMass {
                act: CITY_PD_WAIT_ACT.to_owned(),
                mass_nanounits: 500_000_000,
            },
        ],
    };
    (state, odds, a, b)
}

fn roll_at(state: &CityPdState, odds: &CityPdRecordedOdds, draw: u64) -> CityPdDecisionReceipt {
    run_decision_with_roll(
        &config(),
        state,
        &BTreeMap::new(),
        Currency::from_micro_units(100),
        5,
        Some(CityPdRollInput { odds, draw }),
    )
    .expect("a roll on valid recorded odds")
}

#[test]
fn the_draw_picks_the_act_whose_share_of_the_draw_space_it_falls_in() {
    let (state, odds, a, b) = rolled_world();
    let quarter = u64::MAX / 4;
    let first = roll_at(&state, &odds, 0);
    let CityPdDecision::Selected(intent) = &first.decision else {
        panic!("the first quarter visits the first case: {first:?}");
    };
    assert_eq!(intent.case_id, a);
    let second = roll_at(&state, &odds, quarter + 10);
    let CityPdDecision::Selected(intent) = &second.decision else {
        panic!("the second quarter visits the second case: {second:?}");
    };
    assert_eq!(intent.case_id, b);
    let waited = roll_at(&state, &odds, u64::MAX);
    assert_eq!(waited.decision, CityPdDecision::Waited);
    let roll = waited
        .roll
        .as_ref()
        .expect("a rolled decision keeps its roll");
    assert_eq!(
        (roll.draw, roll.selected.as_str()),
        (u64::MAX, CITY_PD_WAIT_ACT)
    );
    for receipt in [&first, &second, &waited] {
        practice_contract::validate_city_pd_decision(receipt).expect("a rolled receipt validates");
    }
}

#[test]
fn a_closed_case_loses_its_chance_and_odds_of_another_period_are_refused() {
    let (mut state, odds, _, b) = rolled_world();
    state.cases[0].status = CityPdCaseStatus::Closed;
    let receipt = roll_at(&state, &odds, 0);
    let roll = receipt.roll.as_ref().expect("rolled");
    assert_eq!(
        roll.acts.len(),
        2,
        "the closed case's act is dropped, wait kept"
    );
    let CityPdDecision::Selected(intent) = &receipt.decision else {
        panic!("the draw now falls on the open case: {receipt:?}");
    };
    assert_eq!(intent.case_id, b);
    let earlier = CityPdRecordedOdds {
        source_period: 3,
        ..odds
    };
    assert_eq!(
        run_decision_with_roll(
            &config(),
            &state,
            &BTreeMap::new(),
            Currency::from_micro_units(100),
            5,
            Some(CityPdRollInput {
                odds: &earlier,
                draw: 0
            }),
        ),
        Err(CityPdError::InvalidTiming)
    );
}

#[test]
fn without_funds_the_roll_is_not_taken_and_without_odds_the_rotation_decides() {
    let (state, odds, a, b) = rolled_world();
    let broke = run_decision_with_roll(
        &config(),
        &state,
        &BTreeMap::new(),
        Currency::from_micro_units(0),
        5,
        Some(CityPdRollInput {
            odds: &odds,
            draw: u64::MAX,
        }),
    )
    .expect("a decision");
    assert!(matches!(broke.decision, CityPdDecision::NoFunds { .. }));
    assert_eq!(broke.roll, None);
    let rotation = run_decision(&config(), &state, Currency::from_micro_units(100), 5)
        .expect("a rotation decision");
    assert_eq!(rotation.roll, None);
    let CityPdDecision::Selected(intent) = &rotation.decision else {
        panic!("the rotation visits: {rotation:?}");
    };
    assert!(
        [a, b].contains(&intent.case_id),
        "the rotation visits one of its open cases"
    );
}

#[test]
fn when_every_weighed_visit_has_closed_the_rotation_decides() {
    let (mut state, odds, _, _) = rolled_world();
    let mut later = case(25, 4);
    later.acquired_period = 4;
    later.case_id = practice_contract::city_pd_case_id(&later).expect("valid City PD test fixture");
    state.dossier.resolve_node(NodeId(25));
    state.cases[0].status = CityPdCaseStatus::Closed;
    state.cases[1].status = CityPdCaseStatus::Closed;
    state.cases.push(later.clone());
    let receipt = roll_at(&state, &odds, u64::MAX);
    assert_eq!(
        receipt.roll, None,
        "a stale record does not hold the new case back"
    );
    let CityPdDecision::Selected(intent) = &receipt.decision else {
        panic!("the rotation visits the case opened since: {receipt:?}");
    };
    assert_eq!(intent.case_id, later.case_id);
}
