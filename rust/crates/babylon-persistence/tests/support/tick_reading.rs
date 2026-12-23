//! The bench's readers on the real tick (PER-370): the adjusted country is advanced by the tick, and after each
//! close the tables the bench prints of its own step are printed of the tick's receipts and state, with one
//! table of this reader's own: for every kind of workplace, the people at work, the hours the bound on hiring was
//! asked and what it cut by cause, and the stops and restarts. Nothing is asserted; a reader that
//! refuses its period says so and the run goes on.
use super::country_bench::BenchPeriod;
use super::equipment_count::EquipmentFacts;
use super::first_periods::Facts;
use super::household_accounts::Session;
use super::money_by_holder::{self, HolderCarried, HolderFacts, HolderOpen};
use super::money_circuit::{self, Carried, CircuitFacts, CircuitOpen};
use super::plan_terms::{self, PlanFacts, PlanOpen, PriceBase};
use super::provider_plans::ProviderFacts;
use super::public_accounts;
use super::site_money;
use super::where_it_stops::{self, StopsCarried, StopsOpen};
use super::work_limits::{self, Customers, LimitFacts, RunOpen};
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_material_circuit::{
    AdjustmentReceipt, HiringLimit, MaterialCatalog, PeriodOrders, ProcessId, RestartTest, StopHold,
};
use babylon_persistence::economic_catalog::EconomicOpening;
use babylon_tick::material_world::{self, MaterialTickReceipts};
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::collections::BTreeMap;
use std::io::Write as _;
use std::time::{Duration, Instant};

const TAG: &str = "TICK-CAUSE";

/// Prints lines and flushes them.
fn say(lines: &[String]) {
    let mut out = std::io::stdout().lock();
    for line in lines {
        writeln!(out, "{line}").expect("the line is written");
    }
    out.flush().expect("the lines are flushed");
}

/// Prints one reader's tables.
fn reader(read: impl FnOnce() -> Vec<String>) {
    say(&read());
}

/// The first period of a session, prepared and read, never committed.
pub fn first_period(live: &Session) -> Result<BenchPeriod, String> {
    let started = Instant::now();
    let actions = babylon_practice_contract::organizer_action_batch(
        live.material().organizer_config().expect("the organizer"),
        live.material()
            .organizer_state()
            .expect("current organizer"),
        None,
        live.graph_session().session_identity().clone(),
    )
    .map_err(|error| format!("at the organizer's actions: {error:?}"))?;
    let tick = live
        .prepare_advance(&actions)
        .map_err(|error| format!("at prepare_advance: {error:?}"))?;
    let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
        .map_err(|error| format!("at the receipts' decode: {error:?}"))?;
    Ok(stepped(1, receipts, started.elapsed()))
}

/// What the readers know of the opening and carry from close to close.
pub struct TickReaders {
    facts: Facts,
    limits: LimitFacts,
    circuit: CircuitFacts,
    holders: HolderFacts,
    plans: PlanFacts,
    equipment: EquipmentFacts,
    providers: ProviderFacts,
    carried: Carried,
    holders_carried: HolderCarried,
    stops_carried: StopsCarried,
    price_base: PriceBase,
    nameplates: BTreeMap<ProcessId, u64>,
    customers: Customers,
}

/// The state at the open of a period, as each reader keeps it.
struct Opens {
    run: RunOpen,
    circuit: CircuitOpen,
    plan: PlanOpen,
    holders: HolderOpen,
    stops: StopsOpen,
}

/// One kind of workplace in one period.
#[derive(Default)]
struct Kind {
    /// Persons at work at the open and at the close, before the moves between places, by where they live:
    /// the counties, abroad, a dependency.
    opening: [u64; 3],
    closing: [u64; 3],
    hires: u64,
    separations: u64,
    /// Workplaces with a bound on hiring, the hours asked, and the hours cut by `HiringLimit`.
    bounded: u64,
    asked_hours: u128,
    cut_hours: [u128; 5],
    /// Hours the closing people work, for the hours of one job.
    closing_hours: u128,
    /// The stop rule: workplaces it read, those that could not pay, those held back; restarts tested and passed.
    stops: u64,
    could_not_pay: u64,
    held: u64,
    restarts: u64,
    failed: u64,
    no_buyer: u64,
    restarted: u64,
    /// Workplaces without cash whose owners were asked for wages, and those whose owners put them in.
    without_cash: u64,
    wages_put_in: u64,
}

const fn limit_index(limit: HiringLimit) -> usize {
    match limit {
        HiringLimit::None => 0,
        HiringLimit::Capacity => 1,
        HiringLimit::Inputs => 2,
        HiringLimit::Money => 3,
        HiringLimit::Other => 4,
    }
}

fn residence_index(residence: &str) -> usize {
    if residence.starts_with("county:") {
        0
    } else if residence.starts_with("foreign:") {
        1
    } else {
        2
    }
}

impl TickReaders {
    /// Reads the opening and the catalog the tick runs under.
    pub fn read(opening: &EconomicOpening, catalog: &MaterialCatalog) -> Self {
        let holders = HolderFacts::read(opening, catalog);
        Self {
            providers: ProviderFacts::read(&holders, catalog),
            facts: Facts::read(opening, catalog),
            limits: LimitFacts::read(opening, catalog),
            circuit: CircuitFacts::read(opening, catalog),
            holders,
            plans: PlanFacts::read(catalog),
            equipment: EquipmentFacts::read(catalog),
            carried: Carried::default(),
            holders_carried: HolderCarried::default(),
            stops_carried: StopsCarried::default(),
            price_base: PriceBase::default(),
            nameplates: BTreeMap::new(),
            customers: Customers::default(),
        }
    }

    /// The tables of the opening.
    pub fn open(&mut self, live: &Session) {
        let state = live.material().state();
        say(&[
            work_limits::header(),
            money_circuit::header(),
            self.circuit.rules().to_owned(),
            plan_terms::header(),
        ]);
        say(&work_limits::opening_nameplate_lines(
            &self.facts,
            &self.limits,
            state,
            &mut self.nameplates,
        ));
        say(&money_by_holder::opening_lines(
            &self.holders,
            &mut self.holders_carried,
            state,
        ));
    }

    /// Advances the tick one period and prints every reader's tables of it. A refusal is the error's text.
    pub fn close(&mut self, live: &mut Session, period: u64) -> Result<(), String> {
        self.close_with_orders(live, period, None, |_| {})
    }

    /// `close` with the orders of the period (ADR323), and `observe` shown the period's receipts before the
    /// readers take them.
    pub fn close_with_orders(
        &mut self,
        live: &mut Session,
        period: u64,
        orders: Option<&PeriodOrders>,
        observe: impl FnOnce(&MaterialTickReceipts),
    ) -> Result<(), String> {
        let started = Instant::now();
        let state = live.material().state();
        let opens = Opens {
            run: RunOpen::read(state),
            circuit: CircuitOpen::read(&self.circuit, state),
            plan: PlanOpen::read(state),
            holders: HolderOpen::read(&self.holders, &mut self.holders_carried, state),
            stops: StopsOpen::read(state),
        };
        let actions = babylon_practice_contract::organizer_action_batch(
            live.material().organizer_config().expect("the organizer"),
            live.material()
                .organizer_state()
                .expect("current organizer"),
            None,
            live.graph_session().session_identity().clone(),
        )
        .map_err(|error| format!("at the organizer's actions: {error:?}"))?;
        let tick = live
            .prepare_advance_with_orders(&actions, None, orders)
            .map_err(|error| format!("at prepare_advance: {error:?}"))?;
        let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
            .map_err(|error| format!("at the receipts' decode: {error:?}"))?;
        observe(&receipts);
        live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
            Ok::<_, &str>(ReplayCommitDisposition::Committed)
        })
        .map_err(|error| format!("at the commit: {error:?}"))?;
        say(&self.cause_lines(period, &receipts));
        say(&[people_line(period, &receipts)]);
        say(&self.machine_lines(period, &receipts, live));
        let stepped = stepped(period, receipts, started.elapsed());
        self.tables(period, &opens, &stepped, live);
        Ok(())
    }

    fn tables(&mut self, period: u64, opens: &Opens, stepped: &BenchPeriod, live: &Session) {
        let state = live.material().state();
        let made = money_circuit::made(&self.circuit, &opens.circuit, stepped);
        let equipment = self.equipment.close(state, stepped);
        say(&[
            format!(
                "TICK-COUNT {period}: goods made {}, services made {} and of them by private service providers {} (thousand millions of dollars at the prices posted at the open); installed machines {}; {}; {:.1} s",
                money_circuit::bn(made.goods),
                money_circuit::bn(made.services),
                money_circuit::bn(made.private_services),
                EquipmentFacts::installed(state),
                equipment.line(),
                stepped.elapsed.as_secs_f64(),
            ),
            format!(
                "TICK-PUBLIC {period}: {}",
                public_accounts::line(state, stepped)
            ),
        ]);
        say(&[format!(
            "TICK-NO-CASH {period}: workplaces holding under one dollar after the close, of all of the kind: {}",
            self.circuit
                .without_cash(state)
                .iter()
                .map(|(kind, (all, without))| format!("{kind} {without} of {all}"))
                .collect::<Vec<_>>()
                .join("; ")
        )]);
        reader(|| self.providers.close(&self.holders, stepped, state));
        reader(|| site_money::close(stepped, state));
        reader(|| {
            money_by_holder::close(
                &self.holders,
                &opens.holders,
                stepped,
                state,
                &mut self.holders_carried,
            )
        });
        reader(|| {
            where_it_stops::close(
                &self.holders,
                &opens.stops,
                stepped,
                state,
                &mut self.stops_carried,
            )
        });
        reader(|| {
            work_limits::close(
                &self.facts,
                &self.limits,
                &opens.run,
                stepped,
                state,
                &mut self.nameplates,
                &mut self.customers,
            )
            .unwrap_or_else(|error| vec![format!("TICK-READER {period}: work limits: {error}")])
        });
        reader(|| {
            money_circuit::close(
                &self.circuit,
                &opens.circuit,
                stepped,
                state,
                &mut self.carried,
            )
            .unwrap_or_else(|error| vec![format!("TICK-READER {period}: money circuit: {error}")])
        });
        reader(|| {
            plan_terms::close(
                (&self.facts, &self.circuit, &self.plans),
                &opens.plan,
                stepped,
                state,
                &mut self.price_base,
            )
            .unwrap_or_else(|error| vec![format!("TICK-READER {period}: plan terms: {error}")])
        });
    }

    /// What every kind of workplace asked of machines at the close and what bound it: units asked to replace and to
    /// expand by and units admitted, worth at the price each decision met; the worth asked and not admitted by
    /// what held it (the buyer's free cash, else its owners' budget); the free cash above the floor of the
    /// workplaces that asked for nothing; and the steps its processes stand at (ADR396).
    fn machine_lines(
        &self,
        period: u64,
        receipts: &MaterialTickReceipts,
        live: &Session,
    ) -> Vec<String> {
        #[derive(Default)]
        struct Machines {
            asked: [u64; 2],
            admitted: u64,
            asked_worth: i128,
            admitted_worth: i128,
            short_of_cash: i128,
            short_of_budget: i128,
            idle_cash: BTreeMap<babylon_material_circuit::SiteId, i128>,
            steps: u64,
            stepped: u64,
        }
        let techniques = &live
            .material()
            .state()
            .capacity_reservations
            .equipment
            .techniques;
        let mut kinds: BTreeMap<&'static str, Machines> = BTreeMap::new();
        for row in &receipts.investment {
            let kind = kinds.entry(self.circuit.kind(row.site_id)).or_default();
            let price = row.unit_price.micro_units();
            let asked = row.replacement_requested_units + row.expansion_requested_units;
            let missing = i128::from(asked.saturating_sub(row.admitted_units)) * price;
            kind.asked[0] += row.replacement_requested_units;
            kind.asked[1] += row.expansion_requested_units;
            kind.admitted += row.admitted_units;
            kind.asked_worth += i128::from(asked) * price;
            kind.admitted_worth += i128::from(row.admitted_units) * price;
            let cash = row.free_cash.micro_units();
            if asked == 0 {
                kind.idle_cash.insert(row.site_id, cash);
            } else if cash < i128::from(row.admitted_units + 1) * price {
                kind.short_of_cash += missing;
            } else {
                kind.short_of_budget += missing;
            }
            if let Ok(at) = techniques.binary_search_by_key(&row.process_id, |step| step.process_id)
            {
                kind.steps += u64::from(techniques[at].step);
                kind.stepped += u64::from(techniques[at].step > 0);
            }
        }
        kinds
            .iter()
            .map(|(name, kind)| {
                format!(
                    "TICK-MACHINES {period} {name}: asked to replace {} and to expand by {} units worth {}, admitted {} worth {}; not admitted for want of the buyer's cash {}, of its owners' budget {}; free cash of workplaces that asked for none {}; processes past step 0 {} at {} steps",
                    kind.asked[0],
                    kind.asked[1],
                    money_circuit::bn(kind.asked_worth),
                    kind.admitted,
                    money_circuit::bn(kind.admitted_worth),
                    money_circuit::bn(kind.short_of_cash),
                    money_circuit::bn(kind.short_of_budget),
                    money_circuit::bn(kind.idle_cash.values().sum()),
                    kind.stepped,
                    kind.steps,
                )
            })
            .collect()
    }

    /// This reader's own table: every kind of workplace's people, bound on hiring, stops and restarts.
    fn cause_lines(&self, period: u64, receipts: &MaterialTickReceipts) -> Vec<String> {
        let mut kinds: BTreeMap<&'static str, Kind> = BTreeMap::new();
        for row in &receipts.staffing_members {
            let kind = kinds.entry(self.circuit.kind(row.site_id)).or_default();
            let lives = residence_index(&row.member.residence().to_string());
            kind.opening[lives] += row.opening_employed;
            kind.closing[lives] += row.closing_employed;
            kind.hires += row.hires;
            kind.separations += row.separations;
            kind.closing_hours +=
                u128::from(row.closing_employed) * u128::from(row.hours_per_person);
        }
        for row in &receipts.adjustments {
            match row {
                AdjustmentReceipt::HiringBound(bound) => {
                    let kind = kinds.entry(self.circuit.kind(bound.site_id)).or_default();
                    kind.bounded += 1;
                    kind.asked_hours += u128::from(bound.asked_hours);
                    kind.cut_hours[limit_index(bound.limit)] +=
                        u128::from(bound.asked_hours.saturating_sub(bound.bound_hours));
                }
                AdjustmentReceipt::Stop(stop) => {
                    let kind = kinds.entry(self.circuit.kind(stop.site_id)).or_default();
                    kind.stops += 1;
                    kind.could_not_pay += u64::from(stop.could_not_pay);
                    kind.held += u64::from(stop.hold == StopHold::Held);
                }
                AdjustmentReceipt::Restart(restart) if restart.test == RestartTest::WithoutCash => {
                    let kind = kinds.entry(self.circuit.kind(restart.site_id)).or_default();
                    kind.without_cash += 1;
                    kind.wages_put_in += u64::from(restart.money.micro_units() > 0);
                }
                AdjustmentReceipt::Restart(restart) => {
                    let kind = kinds.entry(self.circuit.kind(restart.site_id)).or_default();
                    kind.restarts += 1;
                    kind.failed += u64::from(restart.test == RestartTest::Failed);
                    kind.no_buyer += u64::from(restart.test == RestartTest::NoBuyer);
                    kind.restarted += u64::from(restart.test == RestartTest::Restarted);
                }
                _ => {}
            }
        }
        kinds
            .iter()
            .map(|(name, kind)| {
                let closing: u64 = kind.closing.iter().sum();
                let hours_a_job = if closing == 0 {
                    0
                } else {
                    kind.closing_hours / u128::from(closing)
                };
                format!(
                    "{TAG} {period} {name}: at work at the open {} and at the close {} (of the counties {} to {}, of abroad {} to {}, of a dependency {} to {}), hired {}, let go {}; hours a job {hours_a_job}; bound on hiring: workplaces {}, hours asked {}, cut by capacity {}, by inputs {}, by money {}, by another rule {}; stop rule: read {}, could not pay {}, held {}; restart receipts {}, failed {}, passed with no owner's money {}, restarted {}; without cash, owners asked for wages {}, put them in {}",
                    kind.opening.iter().sum::<u64>(),
                    closing,
                    kind.opening[0],
                    kind.closing[0],
                    kind.opening[1],
                    kind.closing[1],
                    kind.opening[2],
                    kind.closing[2],
                    kind.hires,
                    kind.separations,
                    kind.bounded,
                    kind.asked_hours,
                    kind.cut_hours[1],
                    kind.cut_hours[2],
                    kind.cut_hours[3],
                    kind.cut_hours[4],
                    kind.stops,
                    kind.could_not_pay,
                    kind.held,
                    kind.restarts,
                    kind.failed,
                    kind.no_buyer,
                    kind.restarted,
                    kind.without_cash,
                    kind.wages_put_in,
                )
            })
            .collect()
    }
}

/// The people in the staffing's members by where they live (the counties, abroad, a dependency): at work and
/// looking at the open and the close, and those the household lifecycle took out of the members at the close
/// (a member's household no longer backs them: deaths and people past working).
fn people_line(period: u64, receipts: &MaterialTickReceipts) -> String {
    let mut lives = BTreeMap::new();
    let mut held = [[0_u64; 4]; 3];
    for row in &receipts.staffing_members {
        let at = residence_index(&row.member.residence().to_string());
        lives.insert((row.pool_id, row.member.member_id()), at);
        held[at][0] += row.opening_employed;
        held[at][1] += row.opening_reserve;
        held[at][2] += row.closing_employed;
        held[at][3] += row.closing_reserve;
    }
    let mut taken = [[0_u64; 2]; 3];
    let mut unplaced = 0_u64;
    for row in &receipts.resident_workforce_attrition {
        match lives.get(&(row.pool_id, row.member_id)) {
            Some(at) => {
                taken[*at][0] += row.employed_removed;
                taken[*at][1] += row.reserve_removed;
            }
            None => unplaced += row.employed_removed + row.reserve_removed,
        }
    }
    let part = |name: &str, at: usize| {
        format!(
            "{name}: at the open at work {} and looking {}, at the close at work {} and looking {}, taken out by the household lifecycle at work {} and looking {}",
            held[at][0], held[at][1], held[at][2], held[at][3], taken[at][0], taken[at][1],
        )
    };
    format!(
        "TICK-PEOPLE {period}: members living in {}; {}; {}; taken out of members not read {unplaced}",
        part("the counties", 0),
        part("abroad", 1),
        part("a dependency", 2),
    )
}

/// The tick's receipts as the bench hands a period to its readers. The members after the close and the count of
/// plans raised by spare money are the bench's own and are left empty: no reader used here reads them.
fn stepped(period: u64, receipts: MaterialTickReceipts, elapsed: Duration) -> BenchPeriod {
    BenchPeriod {
        period,
        market_clearings: receipts.market_clearings.clone(),
        adjustments: receipts.adjustments.clone(),
        public_programs: receipts.public_programs.clone(),
        receipts,
        closing_members: Vec::new(),
        spare_money_raised: 0,
        elapsed,
    }
}
