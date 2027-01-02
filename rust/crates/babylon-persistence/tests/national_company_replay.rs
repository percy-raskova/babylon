//! The companies' orders bind the following material close and its first cold restart.
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementKey;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::FinalDemandPrincipalId;
use babylon_material_circuit::ResidentAges;
use babylon_material_circuit::{CompanyPortfolioRegister, ProcessId, SiteId};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog};
use babylon_practice_contract::OrderedPracticeActionBatch;
use babylon_tick::material_replay::{MaterialReplaySession, PreparedMaterialTick};
use babylon_tick::material_world::MaterialWorldRegister;
use babylon_tick::replay_session::ReplayCommitDisposition;
use babylon_tick::{company_graph, material_world};
use std::collections::{BTreeMap, BTreeSet};

fn first_session(capture: &CapturedEconomicCatalog) -> MaterialReplaySession<HypergraphStore> {
    CapturedEconomicCatalog::decode(capture.canonical_bytes(), capture.digest())
        .expect("reopen captured foundation inputs")
        .create_foundation(
            ReplaySessionId::try_from("company/national-replay").expect("stable campaign"),
            ReplaySeed::new(37),
        )
        .expect("current national foundation")
        .into_session()
        .expect("typed replay session")
}
fn prepare(s: &MaterialReplaySession<HypergraphStore>) -> PreparedMaterialTick<HypergraphStore> {
    let session = s.graph_session().session_identity().clone();
    let a = if let Some(config) = s.material().organizer_config() {
        babylon_practice_contract::organizer_action_batch(
            config,
            s.material().organizer_state().expect("current organizer"),
            None,
            session,
        )
        .expect("ordinary organizer period")
    } else {
        OrderedPracticeActionBatch::empty(session, s.completed_tick() + 1)
            .expect("observer-only period")
    };
    s.prepare_advance(&a).expect("native closed period")
}
/// What each company's order lets it buy in the next period, from the order its script left on its node.
fn ordered_limits(
    candidate: &PreparedMaterialTick<HypergraphStore>,
    register: &CompanyPortfolioRegister,
) -> BTreeMap<(SiteId, ProcessId), u64> {
    let graph = candidate.graph_report().result_stable_graph();
    let field = |company, name: &str| {
        let StableElementKey::Node { local_name, .. } =
            company_graph::company_key("economy/national-world", company)
        else {
            panic!("a company's subject is a node");
        };
        let (_, _, bits) = graph
            .rows()
            .node_f64()
            .iter()
            .find(|(node, field, _)| *node == local_name && field == name)
            .expect("the company's field");
        company_graph::whole_number(f64::from_bits(*bits)).expect("a whole number")
    };
    let mut limits = BTreeMap::new();
    for row in &register.companies {
        assert_eq!(row.period, 1);
        assert_eq!(field(row.company, company_graph::ORDER_PERIOD), 1);
        let least_rate = field(row.company, company_graph::LEAST_RATE);
        assert_eq!(
            least_rate,
            field(row.company, company_graph::MONEY_COST),
            "the shipped script puts money in wherever it earns what it costs"
        );
        for plan in row.plan(least_rate).expect("a company's plan") {
            let earned = row
                .processes
                .iter()
                .find(|r| (r.site, r.process) == (plan.site, plan.process))
                .expect("the plan's use");
            assert!(earned.income.micro_units() >= 0, "no money goes to a loss");
            limits.insert((plan.site, plan.process), plan.replacement + plan.expansion);
        }
    }
    limits
}
fn household_close(
    candidate: &PreparedMaterialTick<HypergraphStore>,
) -> BTreeMap<FinalDemandPrincipalId, (ResidentAges, u64)> {
    let source = candidate.material();
    assert_eq!(
        material_world::MaterialReceiptFormat::identify(source.receipt_bytes()),
        Some(material_world::MaterialReceiptFormat::HouseholdLifecycle)
    );
    let receipts = material_world::decode_material_receipts(source.receipt_bytes())
        .expect("national demographic receipt family");
    material_world::validate_retained_collection(source.register(), &receipts)
        .expect("life flows belong to the saved register");
    assert!(receipts.household_lifecycle.iter().any(|r| r.births > 0));
    assert!(receipts
        .household_lifecycle
        .iter()
        .any(|r| r.deaths.age_65_plus > 0));
    let book = source
        .register()
        .state()
        .household_lifecycle()
        .expect("captured national ages");
    let mut closing = BTreeMap::new();
    for row in &receipts.household_lifecycle {
        assert_eq!(row.period, 1);
        assert_eq!(
            book.position(row.principal_id)
                .expect("resident stock")
                .ages,
            row.closing
        );
        assert!(closing
            .insert(row.principal_id, (row.closing, row.closing_households))
            .is_none());
    }
    closing
}
#[test]
fn national_99_orders_bound_next_purchases_and_survive_full_checkpoint() {
    let capture =
        CapturedEconomicCatalog::capture(economic_catalog::national_catalog_input(), None)
            .expect("current company-enabled capture");
    let members: BTreeSet<_> = capture
        .national_companies()
        .expect("whole-site assignment")
        .members
        .iter()
        .map(|r| r.site)
        .collect();
    let mut live = first_session(&capture);
    let first = prepare(&live);
    let first_demography = household_close(&first);
    let register = first
        .material()
        .register()
        .company_portfolios()
        .expect("first observations");
    assert_eq!(register.companies.len(), 99);
    let limits = ordered_limits(&first, register);
    let expected_first = *first.identity();
    let expected_choices = first.graph_report().report().choice_receipts.clone();
    live.commit_prepared_and_publish(&mut CollectingSink::default(), first, |_, _| {
        Ok::<_, &str>(ReplayCommitDisposition::Committed)
    })
    .expect("publish first graph and material period");
    let second = prepare(&live);
    let receipts = material_world::decode_material_receipts(second.material().receipt_bytes())
        .expect("period-two purchases");
    let mut compared = 0;
    let mut bought = 0;
    for r in &receipts.investment {
        if members.contains(&r.site_id) {
            let limit = limits.get(&(r.site_id, r.process_id)).copied().unwrap_or(0);
            assert!(r.admitted_units <= limit);
            bought += r.admitted_units;
            compared += 1;
        }
    }
    assert!(compared > 0);
    // The machines are bought where they were allowed, whatever the country asked for in its second period.
    println!(
        "COMPANIES: allowed {}, bought {bought}",
        limits.values().sum::<u64>()
    );
    for row in &receipts.household_lifecycle {
        assert_eq!(
            first_demography.get(&row.principal_id),
            Some(&(row.opening, row.opening_households))
        );
    }
    let expected_second = *second.identity();
    let receipt_hash = second.identity().receipt_digest();
    drop(second);
    drop(live);
    let mut cold = first_session(&capture);
    let repeated = prepare(&cold);
    assert_eq!(*repeated.identity(), expected_first);
    assert_eq!(
        repeated.graph_report().report().choice_receipts,
        expected_choices
    );
    let graph = repeated.graph_report();
    let bytes = repeated.material().register().canonical_bytes().to_vec();
    let restored = MaterialWorldRegister::decode_external(cold.catalog(), bytes)
        .expect("rehydrated portfolio evidence");
    cold.restore_full_checkpoint(
        graph.result_stable_graph(),
        graph.material_state_rows(),
        graph.result_registers().canonical_bytes(),
        restored,
    )
    .expect("restore first committed graph and material register");
    drop(repeated);
    let resumed = prepare(&cold);
    assert_eq!(*resumed.identity(), expected_second);
    assert_eq!(resumed.identity().receipt_digest(), receipt_hash);
}
