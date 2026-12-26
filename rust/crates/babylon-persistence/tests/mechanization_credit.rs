//! PER-388 and PER-393. Four independent runs of the national game with
//! identical campaign identity, time limit, actions and seed. Count movements
//! in money and in hours separately. No direction of change is a test oracle.
#[path = "support/mechanization_bills.rs"]
mod bills;

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::content_digest;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{
    CircuitAccounting, MaterialCatalog, MaterialCircuitState, MonetaryCircuit,
};
use babylon_persistence::economic_catalog::{
    self, CapturedEconomicCatalog, EconomicCatalogInput, SourceArtifact, SourceArtifactKind,
};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::national_economy::NationalGamePolicy;
use babylon_recorded_labor::{AgencyHours, PeriodView, ReceiptView};
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::{self, MaterialTickReceipts, PlaceMoves};
use babylon_tick::profit_rate::{HoursComposition, PeriodRecords, ProfitRateReading, SiteKind};
use babylon_tick::replay_session::ReplayCommitDisposition;
use bills::Settlement;
use serde::Serialize;
use std::time::Instant;
use uuid::Uuid;

const SESSION: &str = "adjusted/national-tick";
const SEED: i64 = 319;
const ON: &str = "\n[credit]\nbills = true\n";
const OFF: &str = "\n[credit]\nbills = false\n";
const SWITCH: &str = "mechanize_on_reinvest = true\n\n";
type Live = MaterialReplaySession<HypergraphStore>;

#[derive(Clone, Copy, Debug, Serialize)]
struct Arm {
    machines: bool,
    credit: bool,
}

fn policy(input: &mut EconomicCatalogInput) -> &mut SourceArtifact {
    let mut rows = input
        .sources
        .iter_mut()
        .filter(|s| s.kind() == SourceArtifactKind::NationalGamePolicy);
    let row = rows.next().expect("one national policy");
    assert!(rows.next().is_none());
    row
}

fn input(arm: Arm) -> EconomicCatalogInput {
    let mut game = economic_catalog::national_game_catalog_input();
    let mut trial = if arm.machines {
        economic_catalog::national_mechanized_game_catalog_input().expect("mechanized preset")
    } else {
        game.clone()
    };
    // The experiment helper emits a continuous observer input. Play every
    // arm for the same finite duration the real campaign captures.
    trial.duration = game.duration;
    let control = policy(&mut game).clone();
    let selected = policy(&mut trial);
    let text = std::str::from_utf8(selected.bytes()).expect("defines");
    assert_eq!(text.matches(ON).count(), 1);
    if arm.machines {
        let added = text
            .strip_prefix(std::str::from_utf8(control.bytes()).expect("game"))
            .expect("game prefix");
        assert_eq!(
            added.strip_prefix(SWITCH),
            Some(include_str!(
                "../../../../content/scenarios/national-rebuilt/mechanization.toml"
            ))
        );
    } else {
        assert_eq!(*selected, control);
    }
    if !arm.credit {
        *selected = SourceArtifact::capture(
            SourceArtifactKind::NationalGamePolicy,
            text.replacen(ON, OFF, 1).into_bytes(),
        );
    }
    let terms = NationalGamePolicy::from_captured_bytes(selected.bytes()).expect("game terms");
    assert!(terms.economy_adjustment && terms.credit.public_debt.is_some());
    assert_eq!(terms.credit.bills, arm.credit);
    assert_eq!(terms.mechanization.is_some(), arm.machines);
    *policy(&mut game) = selected.clone();
    assert!(
        trial == game,
        "a non-policy source or campaign setting drifted"
    );
    trial
}

#[test]
fn the_presets_differ_only_by_the_two_switches_and_machine_table() {
    for machines in [false, true] {
        for credit in [false, true] {
            let _ = input(Arm { machines, credit });
        }
    }
}

fn money(state: &MaterialCircuitState) -> &MonetaryCircuit {
    let CircuitAccounting::Monetary(book) = &state.accounting else {
        panic!("national monetary game")
    };
    book
}

fn cash(state: &MaterialCircuitState) -> i128 {
    money(state)
        .book
        .total_cash_and_reserves()
        .expect("balance")
        .micro_units()
}

fn open(arm: Arm) -> Live {
    let capture = CapturedEconomicCatalog::capture_national_campaign(
        input(arm),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1205_0394)),
    )
    .expect("national capture");
    eprintln!(
        "PER388 input arm={arm:?} session={SESSION} seed={SEED} compiler={} digest={:02x?}",
        capture.compiler_version(),
        capture.digest()
    );
    let live = capture
        .create_foundation(
            ReplaySessionId::try_from(SESSION).expect("session"),
            ReplaySeed::new(SEED),
        )
        .expect("national foundation")
        .into_session()
        .expect("material session");
    let p = live
        .catalog()
        .market_clearing
        .as_ref()
        .expect("adjusted market");
    assert_eq!(p.mechanize_on_reinvest, arm.machines);
    assert_eq!(!p.mechanization.is_empty(), arm.machines);
    assert_eq!(!p.mechanization_industries.is_empty(), arm.machines);
    assert_eq!(p.bills_between_businesses, arm.credit);
    assert!(p.public_debt.is_some());
    assert!(
        p.restock_by_shares && p.restock_soonest_maker_first && p.equipment_soonest_maker_first
    );
    assert!(p.limits_share_the_margin && p.restart_prices_unoffered_input_free);
    assert!(p.equipment_ordered_ahead && p.equipment_fund_counts_savings);
    assert!(
        money(live.material().state()).financial.bills.is_empty(),
        "a new campaign carries no prior bills"
    );
    eprintln!("PER388 orders=shares,soonest equipment=ahead,soonest,savings price=margin,free-unoffered-restart public_debt=true ranges={} industries={}",p.mechanization.len(),p.mechanization_industries.len());
    live
}

#[derive(Serialize)]
struct Hours {
    living: u128,
    constant: u128,
    variable: u128,
    capital: u128,
    recorded_capital: u128,
    surplus: i128,
    capital_per_labor_ppm: Option<i128>,
    organic_composition_ppm: Option<i128>,
    profit_on_capital_ppm: Option<i128>,
    profit_on_cost_ppm: Option<i128>,
}

fn hours(
    reading: &mut ProfitRateReading,
    catalog: &MaterialCatalog,
    before: &MaterialCircuitState,
    after: &MaterialCircuitState,
    receipts: &MaterialTickReceipts,
) -> Hours {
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
            before,
            after,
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
                common_harvests: receipts.common_harvests.clone(),
            },
        },
        money_transfers: &receipts.money_transfers,
        wage_accruals: &receipts.wage_accruals,
    };
    let period = reading
        .close_records(catalog, &records)
        .expect("recorded hours");
    assert_eq!(period.period, receipts.resolve_tick);
    let mut world = HoursComposition::default();
    let mut assigned = period.variable_unattributed;
    for row in period.sites.values() {
        assigned += row.hours.variable;
        if matches!(row.kind, SiteKind::Producing) {
            world = world.checked_add(row.hours).expect("producer hours");
        }
    }
    assert_eq!(
        assigned, period.to_households.work,
        "every hour bought by wages"
    );
    Hours {
        living: world.living,
        constant: world.constant_used,
        variable: world.variable,
        capital: world.capital_advanced,
        recorded_capital: world.capital_advanced_recorded,
        surplus: world.surplus().expect("producer surplus"),
        capital_per_labor_ppm: world.capital_to_living(),
        organic_composition_ppm: world.organic_composition(),
        profit_on_capital_ppm: world.profit_rate_on_capital(),
        profit_on_cost_ppm: world.profit_rate_on_cost(),
    }
}

#[derive(Default, Serialize)]
struct Equipment {
    orders: u64,
    units_admitted: u64,
    order_value: i128,
    units_installed: u64,
    newly_capitalized: i128,
    stepped_processes: usize,
    steps: u64,
    pending: usize,
}

fn investment(after: &MaterialCircuitState, receipts: &MaterialTickReceipts) -> Equipment {
    let mut report = Equipment::default();
    for row in &receipts.investment {
        row.validate().expect("funded request");
        report.orders += u64::from(row.admitted_units > 0);
        report.units_admitted += row.admitted_units;
        report.order_value += row.unit_price.micro_units() * i128::from(row.admitted_units);
    }
    for row in &receipts.installation {
        row.validate().expect("installation costs");
        if row.remaining_hours == 0 {
            report.units_installed += row.units;
        }
        report.newly_capitalized +=
            row.materials_capitalized.micro_units() + row.wages_capitalized.micro_units();
    }
    for row in &after.capacity_reservations.equipment.techniques {
        report.stepped_processes += usize::from(row.step > 0);
        report.steps += u64::from(row.step);
        report.pending += usize::from(row.pending);
    }
    report
}

fn county_jobs(receipts: &MaterialTickReceipts) -> (u64, u64) {
    let moves = PlaceMoves::new(&receipts.adjustments).expect("moves");
    let (mut jobs, mut looking) = (0, 0);
    for row in &receipts.staffing_members {
        if matches!(row.member.residence(), EconomicLocation::County(_)) {
            let (working, seeking) = moves.closing(row).expect("workforce after moves");
            jobs += working;
            looking += seeking;
        }
    }
    assert!(jobs + looking > 0);
    (jobs, looking)
}

#[derive(Serialize)]
struct Report {
    arm: Arm,
    period: u64,
    jobs: u64,
    looking: u64,
    cash_and_reserves: i128,
    machinery: Equipment,
    bills: Settlement,
    hours: Hours,
    receipt_digest: [u8; 32],
    elapsed_ms: u128,
    peak_kib: Option<u64>,
}

fn peak_kib() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

fn advance(
    live: &mut Live,
    reading: &mut ProfitRateReading,
    arm: Arm,
    opening_cash: i128,
) -> Report {
    let started = Instant::now();
    let frame = live.material();
    let actions = babylon_practice_contract::organizer_action_batch(
        frame.organizer_config().expect("organizer"),
        frame.organizer_state().expect("organizer state"),
        None,
        live.graph_session().session_identity().clone(),
    )
    .expect("no new order");
    let period = live.completed_tick() + 1;
    eprintln!("PER388 start {arm:?} period={period}");
    let tick = live
        .prepare_advance_with_organizer(&actions, None)
        .expect("national tick");
    let bytes = tick.material().receipt_bytes();
    let receipt_digest = content_digest::sha256_of(bytes);
    assert_eq!(tick.identity().receipt_digest(), receipt_digest);
    let receipts = material_world::decode_material_receipts(bytes).expect("validated receipts");
    assert_eq!(receipts.resolve_tick, period);
    let before = frame.state();
    let after = tick.material().register().state();
    let cash_and_reserves = cash(after);
    assert_eq!(cash_and_reserves, opening_cash);
    let bills = bills::settle(
        &money(before).financial.bills,
        &money(after).financial.bills,
        &receipts,
        arm,
    );
    let machinery = investment(after, &receipts);
    if !arm.machines {
        assert_eq!((machinery.steps, machinery.pending), (0, 0));
    }
    let (jobs, looking) = county_jobs(&receipts);
    let hours = hours(reading, live.catalog(), before, after, &receipts);
    drop(receipts);
    live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
        Ok::<_, &str>(ReplayCommitDisposition::Committed)
    })
    .expect("in-memory commit");
    assert_eq!(live.completed_tick(), period);
    Report {
        arm,
        period,
        jobs,
        looking,
        cash_and_reserves,
        machinery,
        bills,
        hours,
        receipt_digest,
        elapsed_ms: started.elapsed().as_millis(),
        peak_kib: peak_kib(),
    }
}

fn flag(key: &str) -> bool {
    std::env::var(key)
        .expect("explicit trial arm")
        .parse()
        .expect("true or false")
}

#[test]
#[ignore = "one national trial arm, 175 periods or more"]
fn national_mechanization_and_credit() {
    let arm = Arm {
        machines: flag("BABYLON_MACHINES"),
        credit: flag("BABYLON_BILLS"),
    };
    let periods = std::env::var("BABYLON_TICK_PERIODS")
        .map_or(175, |s| s.parse::<u64>().expect("period count"));
    assert!((1..=260).contains(&periods));
    let mut live = open(arm);
    let opening_cash = cash(live.material().state());
    let mut reading =
        ProfitRateReading::open(live.catalog(), live.material().state()).expect("labor ledger");
    eprintln!(
        "PER388 opening cash={opening_cash} estimate={} unvalued_positions={}",
        reading.opening_estimate(),
        reading.unvalued().positions
    );
    let (mut stepped, mut drawn, mut settled) = (false, false, false);
    for _ in 0..periods {
        let report = advance(&mut live, &mut reading, arm, opening_cash);
        stepped |= report.machinery.steps > 0;
        drawn |= report.bills.flow.drawn > 0;
        settled |= report.bills.flow.paid + report.bills.flow.cancelled > 0;
        eprintln!(
            "PER388 row {}",
            serde_json::to_string(&report).expect("period report")
        );
    }
    if periods >= 175 {
        assert_eq!(stepped, arm.machines, "mechanization must be exercised");
        assert_eq!(drawn, arm.credit, "new bills must be exercised");
        assert_eq!(
            settled, arm.credit,
            "old debt must settle outside same-period returns"
        );
        eprintln!("PER388 qualified {arm:?} periods={periods}");
    } else {
        eprintln!("PER388 short diagnostic only, periods={periods}");
    }
}
