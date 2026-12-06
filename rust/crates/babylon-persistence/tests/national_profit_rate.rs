//! The rate of profit in hours of labour on the game's own tick (Capital III, part 3): read period by period
//! from the recorded-labor ledger, with the opening stock valued once at its catalog recipes
//! (`babylon_tick::profit_rate`). The reading is never tuned and never asserted; the tendency test asserts what
//! Marx's law would show and is ignored until capital techniques can raise the composition (PER-388).
//!
//! `PROFIT_DEFINES` chooses the defines: `mended` (the default: the rebuilt country with its opening side file
//! and `[economy_adjustment]` on, as `national_adjusted_tick.rs` builds it), `rebuilt` (the defines alone) or
//! `shipped` (the schema 7 country). `PROFIT_PERIODS` sets how many
//! closes (52 for the reading, 260 for the tendency). `PROFIT_OUT` names a file for the print; without it the
//! print goes to standard output.
//!
//! `cargo test --release -p babylon-persistence --test national_profit_rate -- --ignored --nocapture`
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{MaterialCatalog, SiteId};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog, EconomicOpening};
use babylon_persistence::identity::CampaignId;
use babylon_practice_contract::OrderedPracticeActionBatch;
use babylon_recorded_labor::{AgencyHours, PeriodView, ReceiptView};
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world;
use babylon_tick::profit_rate::{
    HoursComposition, PeriodRecords, ProfitRatePeriod, ProfitRateReading, SiteKind,
};
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use uuid::Uuid;

const SHIPPED: &[u8] = include_bytes!("../../../../content/scenarios/national/defines.toml");
const REBUILT: &[u8] =
    include_bytes!("../../../../content/scenarios/national-rebuilt/defines.toml");
const OPENING_CUSTOM: &[u8] =
    include_bytes!("../../../../content/scenarios/national-rebuilt/opening-custom.toml");
const MECHANIZATION: &[u8] =
    include_bytes!("../../../../content/scenarios/national-rebuilt/mechanization.toml");

const HOUR: u128 = 1_000_000;

fn capture(which: &str) -> CapturedEconomicCatalog {
    if which == "mended" {
        let mut text = REBUILT.to_vec();
        text.push(b'\n');
        text.extend_from_slice(OPENING_CUSTOM);
        text.extend_from_slice(b"\n[economy_adjustment]\nenabled = true\n");
        if mechanize_from_env() {
            text.extend_from_slice(b"mechanize_on_reinvest = true\n\n");
            text.extend_from_slice(MECHANIZATION);
        }
        let input = economic_catalog::national_catalog_input_for(&text)
            .expect("the defines, the side file and the setting parse");
        let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0026_1205_0394));
        return CapturedEconomicCatalog::capture_national_campaign(input, campaign)
            .expect("the national campaign");
    }
    let defines = if which == "rebuilt" { REBUILT } else { SHIPPED };
    let input = economic_catalog::national_catalog_input_for(defines).expect("the defines parse");
    CapturedEconomicCatalog::capture(input, None).expect("the national world captures")
}

fn session(capture: &CapturedEconomicCatalog) -> MaterialReplaySession<HypergraphStore> {
    CapturedEconomicCatalog::decode(capture.canonical_bytes(), capture.digest())
        .expect("reopen the captured inputs")
        .create_foundation(
            ReplaySessionId::try_from("profit/reading").expect("stable campaign"),
            ReplaySeed::new(37),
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

fn defines_from_env() -> String {
    match std::env::var("PROFIT_DEFINES").as_deref() {
        Ok("rebuilt") => "rebuilt".into(),
        Ok("shipped") => "shipped".into(),
        _ => "mended".into(),
    }
}

/// `PROFIT_MECHANIZE=1` turns on mechanization on reinvestment (PER-388) in the mended country.
fn mechanize_from_env() -> bool {
    std::env::var("PROFIT_MECHANIZE").as_deref() == Ok("1")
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

fn periods_from_env(default: u64) -> u64 {
    std::env::var("PROFIT_PERIODS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn run(periods: u64) -> Run {
    let which = defines_from_env();
    let capture = capture(&which);
    let mut live = session(&capture);
    let labels = Labels::read(capture.opening(), live.catalog());
    let mut reading = ProfitRateReading::open(live.catalog(), live.material().state())
        .expect("the reading opens on the national opening");
    let unvalued = reading.unvalued();
    let mut head = String::new();
    writeln!(
        head,
        "# profit rate in hours, tick-{which}: lambda solved in {} rounds; opening estimate {} h; unvalued opening \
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
        let (stepped, steps_taken, pending) = steps(&live);
        eprintln!(
            "profit rate: closed period {} r_capital(world) {} stepped {stepped} steps {steps_taken} pending {pending}",
            period.period,
            rate(summed.world.profit_rate_on_capital())
        );
        read.push((period, summed));
    }
    Run {
        tag: if mechanize_from_env() {
            format!("tick-{which}-mechanized")
        } else {
            format!("tick-{which}")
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

/// The sign of the least-squares slope of `y` over `t`: `n Σ t·y` against `Σ t Σ y`.
fn slope_sign(values: &[i128]) -> Ordering {
    let range = "rates in parts per million over a few hundred periods stay in range";
    let n = i128::try_from(values.len()).expect(range);
    let (mut st, mut sy, mut sty) = (0_i128, 0_i128, 0_i128);
    for (t, y) in values.iter().enumerate() {
        let t = i128::try_from(t).expect(range);
        st = st.checked_add(t).expect(range);
        sy = sy.checked_add(*y).expect(range);
        sty = sty
            .checked_add(t.checked_mul(*y).expect(range))
            .expect(range);
    }
    let left = n.checked_mul(sty).expect(range);
    let right = st.checked_mul(sy).expect(range);
    left.cmp(&right)
}

#[test]
#[ignore = "needs capital techniques (PER-388): recipes are fixed, nothing can raise the composition"]
fn the_rate_of_profit_tends_to_fall_as_the_composition_rises() {
    let run = run(periods_from_env(260));
    let rates: Vec<i128> = run
        .periods
        .iter()
        .map(|(_, s)| {
            s.world
                .profit_rate_on_capital()
                .expect("a rate each period")
        })
        .collect();
    let compositions: Vec<i128> = run
        .periods
        .iter()
        .map(|(_, s)| {
            s.world
                .capital_to_living()
                .expect("hours worked each period")
        })
        .collect();
    assert_eq!(
        slope_sign(&rates),
        Ordering::Less,
        "the rate of profit on capital advanced falls over the run"
    );
    assert!(
        rates
            .windows(4)
            .any(|w| w[0] < w[1] && w[1] < w[2] && w[2] < w[3]),
        "the fall is a tendency: in some four periods the rate rises"
    );
    assert_eq!(
        slope_sign(&compositions),
        Ordering::Greater,
        "the composition K/L rises over the run"
    );
    assert!(
        compositions.last() > compositions.first(),
        "the run ends with more capital to each hour worked than it began"
    );
    // K/L also rises when the same machines stand idle: the law needs the composition to rise with the
    // capacity in use, not because of what stands unused.
    let utilisation: Vec<i128> = run
        .periods
        .iter()
        .map(|(_, s)| s.world.utilisation().unwrap_or(0))
        .collect();
    assert_ne!(
        slope_sign(&utilisation),
        Ordering::Less,
        "the composition rises from capital in use, not from idle capital: utilisation does not fall"
    );
}
