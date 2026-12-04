//! The adjusted country on the real tick (PER-371): the rebuilt scenario with `[economy_adjustment]` on,
//! stepped through the material replay session as a campaign steps it.
//!
//! Each period is prepared, its receipts decoded and the period published. The test prints the people at
//! work after each close and holds the money of the opening at every close. A refusal is printed with its
//! period and fails the test: it names the next piece of work.
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{CircuitAccounting, MaterialCircuitState};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog};
use babylon_persistence::identity::CampaignId;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_staffing::{
    StaffingNodeBinding, EMPLOYED_POPULATION, RESERVE_POPULATION,
};
use babylon_tick::material_world::{self, PlaceMoves};
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::time::Instant;
use uuid::Uuid;

const DEFINES: &[u8] =
    include_bytes!("../../../../content/scenarios/national-rebuilt/defines.toml");
const OPENING_CUSTOM: &[u8] =
    include_bytes!("../../../../content/scenarios/national-rebuilt/opening-custom.toml");

/// The periods of the count: one quarter.
const PERIODS: u64 = 13;

fn session() -> MaterialReplaySession<HypergraphStore> {
    let mut text = DEFINES.to_vec();
    text.push(b'\n');
    text.extend_from_slice(OPENING_CUSTOM);
    text.extend_from_slice(b"\n[economy_adjustment]\nenabled = true\n");
    let input = economic_catalog::national_catalog_input_for(&text)
        .expect("the defines, the side file and the setting parse");
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036));
    CapturedEconomicCatalog::capture_national_campaign(input, campaign)
        .expect("the national campaign")
        .create_foundation(
            ReplaySessionId::try_from("adjusted/national-tick").expect("session identity"),
            ReplaySeed::new(319),
        )
        .expect("the adjusted country builds the foundation")
        .into_session()
        .expect("a typed replay session")
}

/// Total cash and reserves of the state's book, in millionths.
fn money(state: &MaterialCircuitState) -> i128 {
    match &state.accounting {
        CircuitAccounting::Monetary(economy) => economy
            .book
            .total_cash_and_reserves()
            .expect("the book adds up")
            .micro_units(),
        CircuitAccounting::PhysicalControl => panic!("the country is monetary"),
    }
}

/// The people at work and looking for work, read from the member nodes of the graph.
fn people(live: &MaterialReplaySession<HypergraphStore>) -> (u64, u64) {
    let graph = live.graph_session().graph();
    let resolver = live.graph_session().stable_resolver();
    let (mut employed, mut reserve) = (0.0_f64, 0.0_f64);
    for member in live
        .labor()
        .bindings()
        .iter()
        .flat_map(StaffingNodeBinding::members)
    {
        let StableElementKey::Node { local_name, .. } = member.subject() else {
            panic!("a member's subject is a node");
        };
        let node = resolver
            .node_handle_by_local_name(local_name)
            .expect("the member's node");
        employed +=
            GraphSubstrate::node_attribute(graph, node, EMPLOYED_POPULATION).expect("employed");
        reserve +=
            GraphSubstrate::node_attribute(graph, node, RESERVE_POPULATION).expect("reserve");
    }
    let whole = |value: f64| {
        format!("{value:.0}")
            .parse()
            .expect("a whole number of people")
    };
    (whole(employed), whole(reserve))
}

#[test]
#[ignore = "PER-371 step 6: thirteen periods of the adjusted country on the real tick, about nine minutes"]
fn the_adjusted_country_runs_thirteen_periods_on_the_tick() {
    let started = Instant::now();
    let mut live = session();
    let opening_money = money(live.material().state());
    let (employed, reserve) = people(&live);
    println!(
        "TICK OPEN: at work {employed}, looking {reserve}, money {opening_money}, opened in {:?}",
        started.elapsed()
    );
    for period in 1..=PERIODS {
        let started = Instant::now();
        let identity = live.graph_session().session_identity().clone();
        let actions = babylon_practice_contract::organizer_action_batch(
            live.material().organizer_config().expect("the organizer"),
            live.material()
                .organizer_state()
                .expect("current organizer"),
            None,
            identity,
        )
        .expect("an ordinary organizer period");
        let tick = match live.prepare_advance(&actions) {
            Ok(tick) => tick,
            Err(error) => {
                println!("TICK REFUSED period {period} at prepare_advance: {error:?}");
                panic!("period {period} is refused: {error:?}");
            }
        };
        let encoded = tick.material().receipt_bytes().len();
        let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
            .expect("the period's receipts decode");
        let moves = PlaceMoves::new(&receipts.adjustments).expect("the period's moves sum");
        // The country's own people are the households of its counties; the rest live abroad or in a
        // dependency.
        let (mut placed, mut of_counties) = (0_u64, 0_u64);
        for row in &receipts.staffing_members {
            let (at_work, _) = moves.closing(row).expect("a member closes after its moves");
            placed += at_work;
            if row.member.residence().to_string().starts_with("county:") {
                of_counties += at_work;
            }
        }
        live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
            Ok::<_, &str>(ReplayCommitDisposition::Committed)
        })
        .expect("the period publishes");
        let (employed, reserve) = people(&live);
        let closing_money = money(live.material().state());
        println!(
            "TICK {period}: the counties' households at work {of_counties}, everyone at work {employed} (receipts after moves {placed}), looking {reserve}, money {closing_money}, receipts {encoded} bytes, {:?}",
            started.elapsed()
        );
        if let Some(county) = live.material().county_review() {
            let state = county.state();
            let (away_at_work, away_seeking) = state.roster.away.iter().fold((0, 0), |sum, row| {
                (sum.0 + row.at_work, sum.1 + row.seeking)
            });
            let between_crews: u64 = state
                .last_facts
                .iter()
                .flat_map(|facts| &facts.moves)
                .map(|row| row.persons)
                .sum();
            println!(
                "TICK {period}: the county review holds schema {}, moved {between_crews} between its crews, away at work {away_at_work}, away looking {away_seeking}",
                state.schema_version
            );
        }
        assert_eq!(closing_money, opening_money, "money is the opening's");
        assert_eq!(
            placed, employed,
            "the receipts and their moves end people where the graph has them"
        );
    }
}
