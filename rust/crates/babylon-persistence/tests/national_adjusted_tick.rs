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
use babylon_material_circuit::{
    CircuitAccounting, CommodityKind, CompanyProcessPlan, GoodId, MaterialCatalog,
    MaterialCircuitState, ProcessId, SiteId, UnitId, MAX_INSTALLED_EQUIPMENT_COHORTS,
};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::material_storage::{
    self, MaterialProvenance, OpeningRegister, MAX_STORED_MATERIAL_LOOKUP_DELTA_BYTES,
    MAX_STORED_MATERIAL_RECEIPT_BYTES, MAX_STORED_MATERIAL_REGISTER_BYTES,
};
use babylon_tick::company_graph;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_staffing::{
    StaffingNodeBinding, EMPLOYED_POPULATION, RESERVE_POPULATION,
};
use babylon_tick::material_world::{self, MaterialTickReceipts, MaterialWorldRegister, PlaceMoves};
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::time::Instant;
use uuid::Uuid;

#[path = "support/tick_table.rs"]
mod tick_table;
use tick_table::Tables;

/// The name of the plain run's session, and another: a run's course must not follow its session's name.
const PLAIN_SESSION: &str = "adjusted/national-tick";
const OTHER_SESSION: &str = "adjusted/tick-read";

/// The periods of the count unless the run names its own: one quarter.
const PERIODS: u64 = 13;

fn session() -> MaterialReplaySession<HypergraphStore> {
    session_domestic_sites_and_tables(PLAIN_SESSION).0
}

/// The session, the workplaces of the counties (the bench's sellers: not abroad, not a dependency), and the
/// tables the run asks for.
fn session_domestic_sites_and_tables(
    name: &str,
) -> (
    MaterialReplaySession<HypergraphStore>,
    BTreeSet<SiteId>,
    Option<Tables>,
) {
    let input = economic_catalog::national_game_catalog_input();
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036));
    let captured = CapturedEconomicCatalog::capture_national_campaign(input, campaign)
        .expect("the national campaign");
    let domestic = captured
        .view()
        .opening
        .sites
        .iter()
        .filter(|site| site.location.to_string().starts_with("county:"))
        .map(|site| site.site_id)
        .collect();
    let opening = captured.opening().clone();
    let live = captured
        .create_foundation(
            ReplaySessionId::try_from(name).expect("session identity"),
            ReplaySeed::new(319),
        )
        .expect("the adjusted country builds the foundation")
        .into_session()
        .expect("a typed replay session");
    let tables = Tables::from_env(&opening, live.catalog());
    (live, domestic, tables)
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

/// The periods the run closes: `BABYLON_TICK_PERIODS`, or one quarter. `BABYLON_TICK_SESSION` names its session.
fn periods() -> u64 {
    std::env::var("BABYLON_TICK_PERIODS").map_or(PERIODS, |text| {
        text.parse()
            .expect("BABYLON_TICK_PERIODS is a count of periods")
    })
}

/// Prints one line of the run and flushes it, so a watcher of the log sees each period as it closes.
fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}").expect("the line is written");
    out.flush().expect("the line is flushed");
}

/// What a process makes in a batch, and the products that can be stocked: what the bench's OUTPUT lines read
/// of the catalog.
struct Products {
    outputs: BTreeMap<ProcessId, (GoodId, UnitId, u64)>,
    storable: BTreeSet<(GoodId, UnitId)>,
    domestic: BTreeSet<SiteId>,
}

impl Products {
    fn of(catalog: &MaterialCatalog, domestic: BTreeSet<SiteId>) -> Self {
        Self {
            domestic,
            outputs: catalog
                .process_outputs
                .iter()
                .map(|o| (o.process_id, (o.good_id, o.unit_id, o.quantity_per_batch)))
                .collect(),
            storable: catalog
                .commodities
                .iter()
                .filter(|c| matches!(c.kind, CommodityKind::Storable { .. }))
                .map(|c| (c.good_id, c.unit_id))
                .collect(),
        }
    }

    /// The goods and the services the period made, in micros at the prices posted at its open, as the
    /// bench's `made` sums them over the sellers of the counties.
    fn made(
        &self,
        prices: &BTreeMap<(SiteId, GoodId, UnitId), i128>,
        receipts: &MaterialTickReceipts,
    ) -> (i128, i128) {
        let mut goods = 0_i128;
        for row in &receipts.production {
            let Some((good, unit, per_batch)) = self.outputs.get(&row.process_id).copied() else {
                continue;
            };
            if !self.storable.contains(&(good, unit)) || !self.domestic.contains(&row.site_id) {
                continue;
            }
            if let Some(price) = prices.get(&(row.site_id, good, unit)) {
                goods += i128::from(row.produced_batches) * price * i128::from(per_batch);
            }
        }
        let services = receipts
            .service_outputs
            .iter()
            .filter(|row| self.domestic.contains(&row.site_id))
            .filter_map(|row| {
                prices
                    .get(&(row.site_id, row.good_id, row.unit_id))
                    .map(|price| i128::from(row.produced_quantity) * price)
            })
            .sum();
        (goods, services)
    }
}

/// Every seller's posted price in a state, in micros.
fn posted_prices(state: &MaterialCircuitState) -> BTreeMap<(SiteId, GoodId, UnitId), i128> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the country is monetary");
    };
    economy
        .recurring
        .iter()
        .flat_map(|recurring| recurring.offers.iter())
        .map(|offer| {
            (
                (offer.site_id, offer.good_id, offer.unit_id),
                offer.unit_price.micro_units(),
            )
        })
        .collect()
}

/// Micros as thousand millions of dollars, to three places.
fn thousand_millions(micros: i128) -> String {
    let millions = micros / 1_000_000_000_000;
    format!("{}.{:03}", millions / 1000, millions % 1000)
}

/// The process's resident and peak memory, in megabytes, where the system tells.
fn memory() -> String {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let megabytes = |name: &str| {
        status
            .lines()
            .find_map(|line| line.strip_prefix(name))
            .and_then(|rest| rest.split_whitespace().next()?.parse::<u64>().ok())
            .map_or_else(
                || "?".to_owned(),
                |kilobytes| (kilobytes / 1024).to_string(),
            )
    };
    format!(
        "{} MB now, {} MB peak",
        megabytes("VmRSS:"),
        megabytes("VmHWM:")
    )
}

/// The people the county review holds away from their crews: at work, looking, and the rows.
fn away(live: &MaterialReplaySession<HypergraphStore>) -> (u64, u64, usize) {
    live.material().county_review().map_or((0, 0, 0), |county| {
        let away = &county.state().roster.away;
        let (at_work, seeking) = away.iter().fold((0, 0), |sum, row| {
            (sum.0 + row.at_work, sum.1 + row.seeking)
        });
        (at_work, seeking, away.len())
    })
}

/// The period's machine aging (ADR371): its wear rows, those of processes that made nothing, and the cohorts
/// whose service ended, which retire at the close.
fn aging(receipts: &MaterialTickReceipts) -> (usize, usize, usize) {
    let made: BTreeSet<(SiteId, ProcessId)> = receipts
        .production
        .iter()
        .filter(|row| row.produced_batches > 0)
        .map(|row| (row.site_id, row.process_id))
        .collect();
    let wear = &receipts.equipment_wear;
    let idle = wear
        .iter()
        .filter(|row| !made.contains(&(row.site_id, row.process_id)))
        .count();
    let retired = wear
        .iter()
        .filter(|row| row.remaining_service_batches == 0)
        .count();
    (wear.len(), idle, retired)
}

/// The rows that grow with the length of a run, against the limits they are written under.
fn rows_line(
    period: u64,
    live: &MaterialReplaySession<HypergraphStore>,
    receipts: &MaterialTickReceipts,
    away_rows: usize,
) -> String {
    let state = live.material().state();
    let (aged, idle, retired) = aging(receipts);
    format!(
        "TICK-ROWS {period}: installed cohorts {} of {MAX_INSTALLED_EQUIPMENT_COHORTS}, aged {aged} ({idle} idle), retired {retired}, installations in work {}, away rows {away_rows}, adjustments {} of 262144; receipt rows: installation {}, investment {}, dispatches {}, arrivals {}, deliveries {}, realizations {}, local fulfilments {} of 65536, local transfers {}, markets {}, wants {}, staffing members {}, transfers {}; memory {}",
        state.capacity_reservations.equipment.cohorts.len(),
        state.capacity_reservations.equipment.pending.len(),
        receipts.adjustments.len(),
        receipts.installation.len(),
        receipts.investment.len(),
        receipts.dispatches.len(),
        receipts.arrivals.len(),
        receipts.deliveries.len(),
        receipts.realizations.len(),
        receipts.local_fulfillments.len(),
        receipts.local_transfers.len(),
        receipts.market_clearings.len(),
        receipts.household_wants.len(),
        receipts.staffing_members.len(),
        receipts.money_transfers.len(),
        memory(),
    )
}

/// The change from `before` to `after` in hundredths of a percent of `before`.
fn change_in_hundredths(before: u64, after: u64) -> i128 {
    if before == 0 {
        return 0;
    }
    (i128::from(after) - i128::from(before)) * 10_000 / i128::from(before)
}

fn percent(hundredths: i128) -> String {
    let sign = if hundredths < 0 { "-" } else { "+" };
    let size = hundredths.unsigned_abs();
    format!("{sign}{}.{:02}", size / 100, size % 100)
}

/// One closed period of the run.
struct Closed {
    of_counties: u64,
    placed: u64,
    encoded: usize,
    goods: i128,
    services: i128,
    receipts: MaterialTickReceipts,
    prices: BTreeMap<(SiteId, GoodId, UnitId), i128>,
}

/// Closes one period on the tick, or says why it is refused.
fn close(
    live: &mut MaterialReplaySession<HypergraphStore>,
    products: &Products,
) -> Result<Closed, String> {
    let identity = live.graph_session().session_identity().clone();
    let actions = babylon_practice_contract::organizer_action_batch(
        live.material().organizer_config().expect("the organizer"),
        live.material()
            .organizer_state()
            .expect("current organizer"),
        None,
        identity,
    )
    .map_err(|error| format!("at the organizer's actions: {error:?}"))?;
    let prices = posted_prices(live.material().state());
    let tick = live
        .prepare_advance(&actions)
        .map_err(|error| format!("at prepare_advance: {error:?}"))?;
    let encoded = tick.material().receipt_bytes().len();
    let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
        .map_err(|error| format!("at the receipts' decode: {error:?}"))?;
    let moves = PlaceMoves::new(&receipts.adjustments)
        .map_err(|error| format!("at the period's moves: {error:?}"))?;
    // The country's own people are the households of its counties; the rest live abroad or in a
    // dependency.
    let (mut placed, mut of_counties) = (0_u64, 0_u64);
    for row in &receipts.staffing_members {
        let (at_work, _) = moves
            .closing(row)
            .map_err(|error| format!("at a member's close after its moves: {error:?}"))?;
        placed += at_work;
        if row.member.residence().to_string().starts_with("county:") {
            of_counties += at_work;
        }
    }
    let (goods, services) = products.made(&prices, &receipts);
    live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
        Ok::<_, &str>(ReplayCommitDisposition::Committed)
    })
    .map_err(|error| format!("at the commit: {error:?}"))?;
    Ok(Closed {
        of_counties,
        placed,
        encoded,
        goods,
        services,
        receipts,
        prices,
    })
}

/// The adjusted country on the real tick for `BABYLON_TICK_PERIODS` periods (thirteen unless set): one
/// line a period, flushed, and a refusal printed whole before the process ends with a failure.
#[test]
#[ignore = "PER-371 step 6: the adjusted country on the real tick, about 45 seconds a period"]
fn the_adjusted_country_runs_its_periods_on_the_tick() {
    let started = Instant::now();
    let name = std::env::var("BABYLON_TICK_SESSION").unwrap_or_else(|_| PLAIN_SESSION.to_owned());
    let (mut live, domestic, mut tables) = session_domestic_sites_and_tables(&name);
    // A run longer than the campaign plays on past its final period, as the player may (ADR370).
    if live
        .duration()
        .final_period()
        .is_some_and(|last| periods() > last)
    {
        live.continue_past_final_period()
            .expect("a finite campaign plays on past its final period");
    }
    let products = Products::of(live.catalog(), domestic);
    let opening_money = money(live.material().state());
    let (mut before, reserve) = people(&live);
    say(&format!(
        "TICK OPEN: at work {before}, looking {reserve}, money {opening_money}, opened in {:?}",
        started.elapsed()
    ));
    let (mut largest, mut largest_at, mut faults) = (0_i128, 0_u64, 0_u64);
    for period in 1..=periods() {
        let started = Instant::now();
        let closed = match close(&mut live, &products) {
            Ok(closed) => closed,
            Err(error) => {
                say(&format!("TICK REFUSED period {period} {error}"));
                std::process::exit(1);
            }
        };
        let (employed, reserve) = people(&live);
        let closing_money = money(live.material().state());
        let (away_at_work, away_seeking, away_rows) = away(&live);
        let change = change_in_hundredths(before, employed);
        if change.abs() > largest.abs() {
            (largest, largest_at) = (change, period);
        }
        let money_equal = closing_money == opening_money;
        let agree = closed.placed == employed;
        faults += u64::from(!money_equal) + u64::from(!agree);
        say(&format!(
            "TICK {period}: the counties' households at work {}, everyone at work {employed}, looking {reserve}, away at work {away_at_work}, away looking {away_seeking}, money equal {}, receipts and graph agree {}, goods made {}, services made {} (the counties' sellers, thousand millions at the prices posted at the open), change {}%, largest so far {}% at {largest_at}, {:.1} s, encoded {}.{} MB",
            closed.of_counties,
            if money_equal { "yes" } else { "no" },
            if agree { "yes" } else { "no" },
            thousand_millions(closed.goods),
            thousand_millions(closed.services),
            percent(change),
            percent(largest),
            started.elapsed().as_secs_f64(),
            closed.encoded * 10 / 1_048_576 / 10,
            closed.encoded * 10 / 1_048_576 % 10,
        ));
        say(&rows_line(period, &live, &closed.receipts, away_rows));
        if let Some(tables) = &mut tables {
            tables.write(
                period,
                &closed.receipts,
                &closed.prices,
                live.material().state(),
            );
        }
        before = employed;
    }
    assert_eq!(
        faults, 0,
        "money is the opening's and the receipts end people where the graph has them"
    );
}

/// Says where two periods' receipts part: for each family that differs, its lengths and its first rows that
/// differ.
macro_rules! parted_families {
    ($lines:ident, $ours:ident, $theirs:ident, $($family:ident),+ $(,)?) => {
        $(
            $lines.extend(parted_family(
                stringify!($family),
                &$ours.$family,
                &$theirs.$family,
            ));
        )+
    };
}

fn parted_family<Row: PartialEq + std::fmt::Debug>(
    family: &str,
    ours: &[Row],
    theirs: &[Row],
) -> Option<String> {
    if ours == theirs {
        return None;
    }
    let at = ours
        .iter()
        .zip(theirs)
        .position(|(ours, theirs)| ours != theirs);
    Some(format!(
        "PARTED {family}: {} rows and {} rows; first row that differs {at:?}: {:?} | {:?}",
        ours.len(),
        theirs.len(),
        at.map(|at| &ours[at]),
        at.map(|at| &theirs[at]),
    ))
}

fn parted(ours: &MaterialTickReceipts, theirs: &MaterialTickReceipts) -> Vec<String> {
    let mut lines = Vec::new();
    parted_families!(
        lines,
        ours,
        theirs,
        agency_paid,
        household_time,
        household_lifecycle,
        resident_workforce_attrition,
        aid,
        collections,
        installation,
        installation_decisions,
        equipment_wear,
        investment,
        staffing_members,
        member_labor_use,
        public_budgets,
        taxes,
        distributions,
        company_basis,
        company_distributions,
        contributions,
        service_performance,
        household_services,
        service_markets,
        service_outputs,
        income,
        household_demand,
        household_consumption,
        procurement,
        production_plans,
        prices,
        money_transfers,
        wage_accruals,
        labor_use,
        production,
        dispatches,
        losses,
        arrivals,
        deliveries,
        realizations,
        handling,
        local_fulfillments,
        local_transfers,
        market_clearings,
        household_wants,
        household_tiers,
        public_programs,
        adjustments,
    );
    lines
}

/// What each company puts into its workplaces after the last close, by the order its node holds.
fn company_plans(live: &MaterialReplaySession<HypergraphStore>) -> Vec<Vec<CompanyProcessPlan>> {
    let graph = live.graph_session().graph();
    let resolver = live.graph_session().stable_resolver();
    let Some(register) = live.material().company_portfolios() else {
        return Vec::new();
    };
    register
        .companies
        .iter()
        .map(|row| {
            let key = company_graph::company_key(resolver.scenario_scope(), row.company);
            let StableElementKey::Node { local_name, .. } = &key else {
                panic!("a company's subject is a node");
            };
            let node = resolver
                .node_handle_by_local_name(local_name)
                .expect("the company's node");
            let least_rate = GraphSubstrate::node_attribute(graph, node, company_graph::LEAST_RATE)
                .ok()
                .and_then(company_graph::whole_number)
                .expect("the company's order");
            row.plan(least_rate).expect("a company's plan")
        })
        .collect()
}

/// Closes one period of a session and hands back its receipts.
fn receipts_of(live: &mut MaterialReplaySession<HypergraphStore>) -> MaterialTickReceipts {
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
    let tick = live
        .prepare_advance(&actions)
        .expect("the period is prepared");
    let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
        .expect("the period's receipts decode");
    live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
        Ok::<_, &str>(ReplayCommitDisposition::Committed)
    })
    .expect("the period publishes");
    receipts
}

/// Two sessions of the same country and seed that differ in their names alone open the same, and are read
/// side by side after it: each close's companies whose plan differs, and the first row of each
/// family of receipts that differs. A session's name keys every draw (ADR248), so the closes are read and not
/// asserted. `BABYLON_TICK_PERIODS` sets the periods (three unless set).
#[test]
#[ignore = "PER-370: two sessions of the adjusted country side by side, about a minute and a half a period"]
fn two_names_of_one_country_are_read_side_by_side() {
    let periods = std::env::var("BABYLON_TICK_PERIODS").map_or(3, |text| {
        text.parse()
            .expect("BABYLON_TICK_PERIODS is a count of periods")
    });
    let mut ours = session_domestic_sites_and_tables(PLAIN_SESSION).0;
    let mut theirs = session_domestic_sites_and_tables(OTHER_SESSION).0;
    assert!(
        ours.material().state() == theirs.material().state() && ours.catalog() == theirs.catalog(),
        "a session's name changes nothing of its opening"
    );
    for period in 1..=periods {
        let (first, second) = (receipts_of(&mut ours), receipts_of(&mut theirs));
        let lines = parted(&first, &second);
        let (planned, other) = (company_plans(&ours), company_plans(&theirs));
        let unlike: Vec<_> = planned.iter().zip(&other).filter(|(a, b)| a != b).collect();
        say(&format!(
            "NAMES {period}: {} companies with a plan; {} plan otherwise under the other name; the first: {:?}",
            planned.len(),
            unlike.len(),
            unlike.first(),
        ));
        let same_state = ours.material().state() == theirs.material().state();
        say(&format!(
            "NAMES {period}: {} families differ, the same state after {same_state}",
            lines.len()
        ));
        for line in &lines {
            say(line);
        }
    }
}

/// The periods the stored-record test closes: by the third the country has wants, benefits, moves and a
/// returned advance.
const STORED_PERIODS: u64 = 3;

/// The class rules' memory, with which a register ends.
fn class_memory(register: &MaterialWorldRegister) -> &[u8] {
    let named = register
        .class_hours_framed()
        .expect("the register is walked")
        .expect("the adjusted country keeps the class rules' memory");
    let bytes = register.canonical_bytes();
    let length = usize::try_from(named.framed_length).expect("a length in bytes");
    &bytes[bytes.len() - length..]
}

/// Each period's register and receipts go through the storage a campaign writes to its database, and come
/// back as the same bytes. The register's package names the class rules' memory by length and digest, and a
/// campaign keeps that memory itself beside its last two periods (PER-412). So it is handed back here as reopening
/// a saved game hands it back, and the register comes back whole. Without it, as an older period is read, the
/// register comes back in its stored form. The sizes printed are the three stored columns of a period.
#[test]
#[ignore = "PER-371 step 7: three periods of the adjusted country through record storage, about four minutes"]
fn the_adjusted_country_s_periods_are_stored_and_read_back() {
    let mut live = session();
    let opening =
        OpeningRegister::from_opening(live.material()).expect("the opening register is stored");
    let chain = material_storage::initial_lookup_chain(&opening).expect("the first lookup chain");
    println!(
        "STORED OPEN: register {} bytes, {} identities",
        live.material().canonical_bytes().len(),
        opening.lookup().entries().len()
    );
    for period in 1..=STORED_PERIODS {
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
        let tick = live
            .prepare_advance(&actions)
            .expect("the period is prepared");
        let started = Instant::now();
        let register = tick.material().register();
        let receipts = tick.material().receipt_bytes();
        let stored = material_storage::encode(register, receipts, &opening, chain)
            .unwrap_or_else(|error| panic!("period {period} is not stored: {error:?}"));
        let encoded = started.elapsed();
        println!(
            "STORED {period}: register {} of {} bytes, receipts {} of {} bytes, lookup {} bytes, encoded in {encoded:?}",
            stored.register_storage_bytes.len(),
            register.canonical_bytes().len(),
            stored.receipt_storage_bytes.len(),
            receipts.len(),
            stored.lookup_delta_bytes.len(),
        );
        assert!(stored.register_storage_bytes.len() <= MAX_STORED_MATERIAL_REGISTER_BYTES);
        assert!(stored.receipt_storage_bytes.len() <= MAX_STORED_MATERIAL_RECEIPT_BYTES);
        assert!(stored.lookup_delta_bytes.len() <= MAX_STORED_MATERIAL_LOOKUP_DELTA_BYTES);
        let memory = class_memory(register);
        let read = |memory| {
            material_storage::decode(
                MaterialProvenance {
                    catalog: live.catalog(),
                    opening: &opening,
                    resolver: Some(live.graph_session().stable_resolver()),
                },
                period,
                &stored.register_storage_bytes,
                &stored.receipt_storage_bytes,
                &stored.lookup,
                stored.lookup_chain,
                memory,
            )
            .unwrap_or_else(|error| panic!("period {period} is not read back: {error:?}"))
        };
        let started = Instant::now();
        let (read_register, read_receipts) = read(Some(memory));
        println!("STORED {period}: read back in {:?}", started.elapsed());
        assert!(
            read_register == register.canonical_bytes(),
            "the register is the same, the class rules' memory included"
        );
        let (without, same_receipts) = read(None);
        assert!(
            without == *register.stored_form().expect("the stored form"),
            "without the memory the register is its stored form"
        );
        assert!(
            without != read_register,
            "and the memory is missing from it"
        );
        assert!(same_receipts == receipts, "the receipts don't need it");
        assert!(read_receipts == receipts, "the receipts are the same");
        live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
            Ok::<_, &str>(ReplayCommitDisposition::Committed)
        })
        .expect("the period publishes");
    }
}
