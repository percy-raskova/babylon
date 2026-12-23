//! The rate of profit in hours of labour on the game's own tick (Capital III, part 3): read period by period
//! from the recorded-labor ledger, with the opening stock valued once at its catalog recipes
//! (`babylon_tick::profit_rate`). The rate is never tuned and its course never asserted. The pair of runs with and
//! without mechanization on reinvestment (PER-388) asserts that the reading is exact in hours and that mechanizing
//! raises the composition.
//!
//! The country is the one a new game plays (`national_game_catalog_input`), under the campaign and session of
//! `national_adjusted_tick.rs`. `PROFIT_MECHANIZE=0` turns mechanization off; `PROFIT_PERIODS` sets how many
//! closes (52 unless set); `PROFIT_SESSION` names another session; `PROFIT_OUT` names a file for the print; without it the
//! print goes to standard output.
//!
//! `cargo test --release -p babylon-persistence --test national_profit_rate -- --ignored --nocapture`
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{MaterialCatalog, SiteId};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog, EconomicOpening};
use babylon_persistence::identity::CampaignId;
use babylon_practice_contract::OrderedPracticeActionBatch;
use babylon_recorded_labor::{AgencyHours, PeriodView, ReceiptView};
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_staffing::EMPLOYED_POPULATION;
use babylon_tick::material_world;
use babylon_tick::profit_rate::{
    HoursComposition, PeriodRecords, ProfitRatePeriod, ProfitRateReading, SiteKind,
};
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use uuid::Uuid;

const HOUR: u128 = 1_000_000;

/// The country a new game plays, with or without mechanization on reinvestment.
fn capture(mechanize: bool) -> CapturedEconomicCatalog {
    let input = if mechanize {
        economic_catalog::national_game_catalog_input()
    } else {
        economic_catalog::national_unmechanized_game_catalog_input()
            .expect("the game's defines with the switch off parse")
    };
    // The campaign and session of the country's own tick (`national_adjusted_tick.rs`), so the pair reads the
    // same country the ADR343 count plays.
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036));
    CapturedEconomicCatalog::capture_national_campaign(input, campaign)
        .expect("the national campaign")
}

fn session(capture: &CapturedEconomicCatalog) -> MaterialReplaySession<HypergraphStore> {
    CapturedEconomicCatalog::decode(capture.canonical_bytes(), capture.digest())
        .expect("reopen the captured inputs")
        .create_foundation(
            ReplaySessionId::try_from(session_name().as_str()).expect("stable campaign"),
            ReplaySeed::new(319),
        )
        .expect("the national foundation")
        .into_session()
        .expect("a typed replay session")
}

/// Close and publish one period as the game does, and read it.
fn advance(
    live: &mut MaterialReplaySession<HypergraphStore>,
    reading: &mut ProfitRateReading,
) -> ProfitRatePeriod {
    let before = live.material().state().clone();
    let session = live.graph_session().session_identity().clone();
    let actions = if let Some(config) = live.material().organizer_config() {
        babylon_practice_contract::organizer_action_batch(
            config,
            live.material()
                .organizer_state()
                .expect("current organizer"),
            None,
            session,
        )
        .expect("an ordinary organizer period")
    } else {
        OrderedPracticeActionBatch::empty(session, live.completed_tick() + 1)
            .expect("an observer-only period")
    };
    let tick = live.prepare_advance(&actions).expect("a closed period");
    let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
        .expect("the period's receipts decode");
    live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
        Ok::<_, &str>(ReplayCommitDisposition::Committed)
    })
    .expect("the period publishes");
    let agency: Vec<AgencyHours> = receipts
        .agency_paid
        .iter()
        .map(|row| AgencyHours {
            principal_id: row.principal_id,
            labor_unit_id: row.labor_unit_id,
            hours: row.hours,
        })
        .collect();
    let records = PeriodRecords {
        view: PeriodView {
            period: before.period,
            before: &before,
            after: live.material().state(),
            receipts: ReceiptView {
                aid: &receipts.aid,
                collections: &receipts.collections,
                agency: &agency,
                installation: &receipts.installation,
                equipment_wear: &receipts.equipment_wear,
                maintenance: receipts.maintenance.as_ref(),
                production: &receipts.production,
                dispatches: &receipts.dispatches,
                losses: &receipts.losses,
                arrivals: &receipts.arrivals,
                handling: &receipts.handling,
                local_fulfillments: &receipts.local_fulfillments,
                local_transfers: &receipts.local_transfers,
                procurement: &receipts.procurement,
                service_outputs: &receipts.service_outputs,
                service_performance: &receipts.service_performance,
                household_services: &receipts.household_services,
                household_wants: &receipts.household_wants,
                household_consumption: &receipts.household_consumption,
            },
        },
        money_transfers: &receipts.money_transfers,
        wage_accruals: &receipts.wage_accruals,
    };
    reading
        .close_records(live.catalog(), &records)
        .unwrap_or_else(|error| {
            panic!(
                "the reading refused period {} (the close into {}): {error:?}",
                before.period,
                before.period + 1
            )
        })
}

/// The economies of the print.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Scope {
    Counties,
    Abroad,
    Dependencies,
}

impl Scope {
    const ALL: [Scope; 3] = [Scope::Counties, Scope::Abroad, Scope::Dependencies];

    fn of(location: EconomicLocation) -> Self {
        match location {
            EconomicLocation::County(_) => Self::Counties,
            EconomicLocation::Foreign(_) => Self::Abroad,
            EconomicLocation::Dependency(_) => Self::Dependencies,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Counties => "counties",
            Self::Abroad => "abroad",
            Self::Dependencies => "dependencies",
        }
    }
}

/// Who each site is: its economy and its industry (the commodity key of its first process's output).
struct Labels {
    scopes: BTreeMap<SiteId, Scope>,
    industries: BTreeMap<SiteId, String>,
}

impl Labels {
    fn read(opening: &EconomicOpening, catalog: &MaterialCatalog) -> Self {
        let keys: BTreeMap<_, _> = opening
            .commodity_labels
            .iter()
            .map(|l| ((l.good_id, l.unit_id), l.key.clone()))
            .collect();
        let mut industries = BTreeMap::new();
        for output in &catalog.process_outputs {
            industries.entry(output.site_id).or_insert_with(|| {
                keys.get(&(output.good_id, output.unit_id))
                    .cloned()
                    .unwrap_or_else(|| "unlabelled".into())
            });
        }
        Self {
            scopes: opening
                .sites
                .iter()
                .map(|s| (s.site_id, Scope::of(s.location)))
                .collect(),
            industries,
        }
    }

    /// A site the opening does not place is read as the counties'.
    fn scope(&self, site: SiteId) -> Scope {
        self.scopes.get(&site).copied().unwrap_or(Scope::Counties)
    }
}

/// One period summed: producing sites by economy and in the world, merchants by economy, industries.
#[derive(Default)]
struct Summed {
    producing: BTreeMap<Scope, HoursComposition>,
    world: HoursComposition,
    merchants: BTreeMap<Scope, HoursComposition>,
    others: HoursComposition,
    industries: BTreeMap<String, HoursComposition>,
}

fn add(total: &mut HoursComposition, row: HoursComposition) {
    *total = total.checked_add(row).expect("the hours stay in range");
}

fn sum(labels: &Labels, period: &ProfitRatePeriod) -> Summed {
    let mut summed = Summed::default();
    for (site, row) in &period.sites {
        match row.kind {
            SiteKind::Producing => {
                add(
                    summed.producing.entry(labels.scope(*site)).or_default(),
                    row.hours,
                );
                add(&mut summed.world, row.hours);
                let industry = labels
                    .industries
                    .get(site)
                    .cloned()
                    .unwrap_or_else(|| "unlabelled".into());
                add(summed.industries.entry(industry).or_default(), row.hours);
            }
            SiteKind::Merchant => add(
                summed.merchants.entry(labels.scope(*site)).or_default(),
                row.hours,
            ),
            SiteKind::Other => add(&mut summed.others, row.hours),
        }
    }
    summed
}

/// Parts per million as a decimal with four places, or `-` when the rate refuses.
fn rate(value: Option<i128>) -> String {
    match value {
        None => "-".into(),
        Some(ppm) => {
            let sign = if ppm < 0 { "-" } else { "" };
            let ppm = ppm.unsigned_abs();
            format!("{sign}{}.{:04}", ppm / 1_000_000, (ppm % 1_000_000) / 100)
        }
    }
}

fn hours(micro: u128) -> u128 {
    micro / HOUR
}

fn signed_hours(micro: Option<i128>) -> String {
    micro.map_or_else(|| "-".into(), |m| (m / 1_000_000).to_string())
}

const HEADER: &str = "period\tscope\tL_h\tc_h\tv_h\ts_h\tK_h\ts/v\tc/v\tK/v\tK/L\tr_cost\tr_capital\tutil\test_K\test_c\thandling_h";

fn line(out: &mut String, period: u64, scope: &str, c: &HoursComposition) {
    writeln!(
        out,
        "{period}\t{scope}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
        hours(c.living),
        hours(c.constant_used),
        hours(c.variable),
        signed_hours(c.surplus()),
        hours(c.capital_advanced),
        rate(c.rate_of_surplus_value()),
        rate(c.organic_composition()),
        rate(c.capital_to_variable()),
        rate(c.capital_to_living()),
        rate(c.profit_rate_on_cost()),
        rate(c.profit_rate_on_capital()),
        rate(c.utilisation()),
        rate(c.estimate_share_of_capital()),
        rate(c.estimate_share_of_constant()),
        hours(c.handling),
    )
    .expect("String write");
}

/// What a run read: every period's record, summed.
struct Run {
    tag: String,
    head: String,
    periods: Vec<(ProfitRatePeriod, Summed)>,
}

/// The session's name: the country's own count's unless `PROFIT_SESSION` names another.
fn session_name() -> String {
    std::env::var("PROFIT_SESSION").unwrap_or_else(|_| "adjusted/national-tick".into())
}

/// The game mechanizes; `PROFIT_MECHANIZE=0` turns mechanization on reinvestment (PER-388) off.
fn mechanize_from_env() -> bool {
    std::env::var("PROFIT_MECHANIZE").as_deref() != Ok("0")
}

/// The processes standing past step 0, the steps they stand at in all, and those with a step pending.
fn steps(live: &MaterialReplaySession<HypergraphStore>) -> (usize, u64, usize) {
    let rows = &live
        .material()
        .state()
        .capacity_reservations
        .equipment
        .techniques;
    (
        rows.iter().filter(|row| row.step > 0).count(),
        rows.iter().map(|row| u64::from(row.step)).sum(),
        rows.iter().filter(|row| row.pending).count(),
    )
}

/// The people employed at the sites of one economy, read from the member nodes of the graph.
fn at_work(live: &MaterialReplaySession<HypergraphStore>, labels: &Labels, scope: Scope) -> String {
    let graph = live.graph_session().graph();
    let resolver = live.graph_session().stable_resolver();
    let mut employed = 0.0_f64;
    for binding in live.labor().bindings() {
        if labels.scope(binding.pool().site_id()) != scope {
            continue;
        }
        for member in binding.members() {
            let StableElementKey::Node { local_name, .. } = member.subject() else {
                panic!("a member's subject is a node");
            };
            let node = resolver
                .node_handle_by_local_name(local_name)
                .expect("the member's node");
            employed +=
                GraphSubstrate::node_attribute(graph, node, EMPLOYED_POPULATION).expect("employed");
        }
    }
    format!("{employed:.0}")
}

/// The hours the game itself wrote to its capital bodies (ADR396) are this reading's, to the hour, and the rate its
/// rule worked out from them is this reading's rate.
fn the_game_reads_the_same(live: &MaterialReplaySession<HypergraphStore>, summed: &Summed) {
    let scope = |scope| summed.producing.get(&scope).copied().unwrap_or_default();
    let abroad = scope(Scope::Abroad)
        .checked_add(scope(Scope::Dependencies))
        .expect("the sums stay in range");
    let graph = live.graph_session().graph();
    let resolver = live.graph_session().stable_resolver();
    for (name, read) in [
        ("world", summed.world),
        ("country", scope(Scope::Counties)),
        ("abroad", abroad),
    ] {
        let body = resolver
            .node_handle_by_local_name(&format!("capital-body-{name}"))
            .expect("the game's capital body");
        let field = |field: &str| {
            GraphSubstrate::node_attribute(graph, body, &format!("capital-body/{field}"))
                .expect("the body holds the field")
        };
        for (hours, held) in [
            ("hours-worked", read.living),
            ("hours-used", read.constant_used),
            ("hours-paid", read.variable),
            ("hours-advanced", read.capital_advanced),
        ] {
            assert_eq!(
                format!("{:.0}", field(hours)),
                (held / HOUR).to_string(),
                "{name} {hours}"
            );
        }
        let ppm = read
            .profit_rate_on_capital()
            .map_or_else(|| "0".to_owned(), |rate| rate.to_string());
        let written = field("profit-rate") * 1.0e6;
        assert!(
            (written - ppm.parse::<f64>().expect("a whole number")).abs() < 2.0,
            "{name}: the rule wrote {written} for {ppm}"
        );
    }
}

/// The steps each industry has opened, in the order of its definitions.
fn frontiers(live: &MaterialReplaySession<HypergraphStore>) -> String {
    let rows: Vec<String> = live
        .material()
        .state()
        .capacity_reservations
        .equipment
        .frontiers
        .iter()
        .map(|row| row.open_steps.to_string())
        .collect();
    rows.join(",")
}

fn periods_from_env(default: u64) -> u64 {
    std::env::var("PROFIT_PERIODS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn run(periods: u64) -> Run {
    run_as(mechanize_from_env(), periods)
}

fn run_as(mechanize: bool, periods: u64) -> Run {
    let capture = capture(mechanize);
    let mut live = session(&capture);
    let labels = Labels::read(capture.opening(), live.catalog());
    let mut reading = ProfitRateReading::open(live.catalog(), live.material().state())
        .expect("the reading opens on the national opening");
    let unvalued = reading.unvalued();
    let mut head = String::new();
    writeln!(
        head,
        "# profit rate in hours, tick-game: lambda solved in {} rounds; opening estimate {} h; unvalued opening \
         positions {} ({} units of {} goods no process makes)",
        reading.recipes().rounds(),
        hours(reading.opening_estimate()),
        unvalued.positions,
        unvalued.units,
        unvalued.goods.len(),
    )
    .expect("String write");
    for good in &unvalued.goods {
        let key = capture
            .opening()
            .commodity_labels
            .iter()
            .find(|l| (l.good_id, l.unit_id) == *good)
            .map_or("unlabelled", |l| l.key.as_str());
        writeln!(head, "# unvalued good: {key}").expect("String write");
    }
    let mut read = Vec::new();
    for _ in 0..periods {
        let period = advance(&mut live, &mut reading);
        let summed = sum(&labels, &period);
        the_game_reads_the_same(&live, &summed);
        let (stepped, steps_taken, pending) = steps(&live);
        let counties = summed
            .producing
            .get(&Scope::Counties)
            .copied()
            .unwrap_or_default();
        eprintln!(
            "profit rate: closed period {} r world {} counties {} c/v world {} counties {} s/v world {} counties {} \
             K/L world {} | at work counties {} abroad {} | stepped {stepped} steps {steps_taken} pending {pending} \
             open {}",
            period.period,
            rate(summed.world.profit_rate_on_capital()),
            rate(counties.profit_rate_on_capital()),
            rate(summed.world.organic_composition()),
            rate(counties.organic_composition()),
            rate(summed.world.rate_of_surplus_value()),
            rate(counties.rate_of_surplus_value()),
            rate(summed.world.capital_to_living()),
            at_work(&live, &labels, Scope::Counties),
            at_work(&live, &labels, Scope::Abroad),
            frontiers(&live),
        );
        read.push((period, summed));
    }
    Run {
        tag: if mechanize {
            "tick-game-mechanized".into()
        } else {
            "tick-game".into()
        },
        head,
        periods: read,
    }
}

fn report(run: &Run) -> String {
    let mut out = run.head.clone();
    writeln!(
        out,
        "# producing sites; merchants' rows hold their commercial hours apart"
    )
    .expect("write");
    writeln!(out, "{HEADER}").expect("String write");
    for (period, summed) in &run.periods {
        let p = period.period;
        line(&mut out, p, "world", &summed.world);
        for scope in Scope::ALL {
            if let Some(c) = summed.producing.get(&scope) {
                line(&mut out, p, scope.name(), c);
            }
        }
        for scope in Scope::ALL {
            if let Some(c) = summed.merchants.get(&scope) {
                line(&mut out, p, &format!("merchants-{}", scope.name()), c);
            }
        }
        line(&mut out, p, "other-sites", &summed.others);
    }
    writeln!(out, "\n# to households (h): wages, profit, support, money held at the opening; v not shared to a site")
        .expect("String write");
    writeln!(out, "period\twork_h\towning_h\tsupport_h\tnot_recorded_h\tv_unattributed_h\tclosing_estimate_h\tclosing_recorded_h")
        .expect("String write");
    for (period, _) in &run.periods {
        let h = &period.to_households;
        writeln!(
            out,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            period.period,
            hours(h.work),
            hours(h.owning),
            hours(h.support),
            hours(h.not_recorded),
            hours(period.variable_unattributed),
            hours(period.closing_estimate),
            hours(period.closing_recorded),
        )
        .expect("String write");
    }
    writeln!(
        out,
        "\n# industries (producing sites, all economies), every 13th period"
    )
    .expect("write");
    writeln!(out, "{HEADER}").expect("String write");
    for (period, summed) in &run.periods {
        if period.period % 13 != 0 && period.period + 1 != run.periods.len() as u64 {
            continue;
        }
        for (industry, c) in &summed.industries {
            line(&mut out, period.period, industry, c);
        }
    }
    out
}

#[test]
#[ignore = "a long national run; read, never asserted"]
fn read_the_rate_of_profit_in_hours_on_the_tick() {
    let run = run(periods_from_env(52));
    let text = report(&run);
    match std::env::var("PROFIT_OUT") {
        Ok(path) => std::fs::write(path, text).expect("the print writes"),
        Err(_) => println!("{text}"),
    }
    eprintln!("profit rate: {} printed", run.tag);
}

/// The least-squares slope of `y` over `t` in millionths of a part per million a period, truncated toward zero:
/// printed, never asserted.
fn slope(values: &[i128]) -> Option<i128> {
    let range = "rates in parts per million over a few hundred periods stay in range";
    let n = i128::try_from(values.len()).expect(range);
    let (mut st, mut sy, mut sty, mut stt) = (0_i128, 0_i128, 0_i128, 0_i128);
    for (t, y) in values.iter().enumerate() {
        let t = i128::try_from(t).expect(range);
        st += t;
        sy = sy.checked_add(*y).expect(range);
        sty = sty
            .checked_add(t.checked_mul(*y).expect(range))
            .expect(range);
        stt += t * t;
    }
    let under = n * stt - st * st;
    let over = (n.checked_mul(sty).expect(range) - st.checked_mul(sy).expect(range))
        .checked_mul(1_000_000)
        .expect(range);
    (under != 0).then(|| over / under)
}

/// c to v of the last quarter of a run, all of its hours summed.
fn late_composition(run: &Run) -> i128 {
    let from = run.periods.len() - run.periods.len().div_ceil(4);
    let mut late = HoursComposition::default();
    for (_, summed) in &run.periods[from..] {
        add(&mut late, summed.world);
    }
    late.organic_composition()
        .expect("wages buy hours in the last quarter")
}

/// The law of the tendential fall (Capital III, chs. 13 and 14) is a tendency with counteracting causes, so no run
/// has to show the rate fall, and none is asked to. What must hold is that the reading loses no hour and that
/// mechanizing raises the composition; the slope of the rate is printed for both runs.
#[test]
#[ignore = "a pair of long national runs; run by name in release"]
fn the_reading_is_exact_and_mechanizing_raises_the_composition() {
    let periods = periods_from_env(52);
    let runs = [false, true].map(|mechanize| run_as(mechanize, periods));
    for run in &runs {
        for (period, _) in &run.periods {
            let shared: u128 = period.sites.values().map(|row| row.hours.variable).sum();
            assert_eq!(
                shared + period.variable_unattributed,
                period.to_households.work,
                "period {}: every hour that wages bought is some employer's v",
                period.period
            );
        }
        let rates: Vec<i128> = run
            .periods
            .iter()
            .filter_map(|(_, summed)| summed.world.profit_rate_on_capital())
            .collect();
        println!(
            "{}: c/v late {}, slope of the rate of profit on capital {:?} (millionths of a ppm a period)",
            run.tag,
            rate(Some(late_composition(run))),
            slope(&rates)
        );
    }
    let [plain, mechanized] = runs;
    assert!(
        late_composition(&mechanized) > late_composition(&plain),
        "mechanizing raises c to v"
    );
}
