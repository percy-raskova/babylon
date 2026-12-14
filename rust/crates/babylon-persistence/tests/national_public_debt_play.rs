//! Wayne's county books on the real tick (ADR362): the game's country stepped in memory through the material
//! replay session, one ledger line a period: what the county received, what it owes, the bonds it sold, the
//! interest due and paid, its rate and skips, the claim it protects, City PD's force paid and its visit, the
//! State's tree, and whether the money of the opening is exact.
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{
    AdjustmentReceipt, CircuitAccounting, MaterialCircuitState, PublicAccountId, PublicDebtEvent,
    PublicTransferTreatment,
};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog};
use babylon_persistence::identity::CampaignId;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::{self, MaterialTickReceipts};
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::io::Write as _;
use std::time::Instant;
use uuid::Uuid;

fn periods() -> u64 {
    std::env::var("BABYLON_TICK_PERIODS")
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or(52)
}

fn session_name() -> String {
    std::env::var("BABYLON_DEBT_SESSION").unwrap_or_else(|_| "adjusted/tick-third".to_owned())
}

fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}").expect("stdout");
    out.flush().expect("stdout");
}

fn money(state: &MaterialCircuitState) -> i128 {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the game keeps money");
    };
    economy
        .book
        .total_cash_and_reserves()
        .expect("the book totals")
        .micro_units()
}

/// Millions of the currency, to one decimal.
fn m(micros: i128) -> String {
    let tenths = micros / 100_000;
    format!("{}.{}", tenths / 10, (tenths % 10).abs())
}

fn step(live: &mut MaterialReplaySession<HypergraphStore>) -> Result<MaterialTickReceipts, String> {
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
    let tick = live
        .prepare_advance(&actions)
        .map_err(|error| format!("at prepare_advance: {error:?}"))?;
    let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
        .map_err(|error| format!("at the receipts' decode: {error:?}"))?;
    live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
        Ok::<_, &str>(ReplayCommitDisposition::Committed)
    })
    .map_err(|error| format!("at the commit: {error:?}"))?;
    Ok(receipts)
}

fn ledger(
    period: u64,
    live: &MaterialReplaySession<HypergraphStore>,
    receipts: &MaterialTickReceipts,
    public: PublicAccountId,
    exact: bool,
) -> String {
    let state = live.material().state();
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the game keeps money");
    };
    let book = economy
        .financial
        .debt_books
        .iter()
        .find(|book| book.account == public);
    let mut sums = [0_i128; 5];
    let mut lenders = 0_usize;
    for row in &receipts.adjustments {
        if let AdjustmentReceipt::PublicDebt(r) = row {
            sums[r.event as usize - 1] += r.amount.micro_units();
            lenders += usize::from(r.event == PublicDebtEvent::Sold);
        }
    }
    let [sold, paid, overdue, repaid, charged] = sums;
    let row = |treatment| {
        receipts
            .public_budgets
            .iter()
            .filter(|r| r.public_account == public && r.treatment == treatment && r.priority == 0)
            .fold((0_i128, 0_i128), |(asked, got), r| {
                (
                    asked + r.requested.micro_units(),
                    got + r.paid.micro_units(),
                )
            })
    };
    let (force_asked, force_paid) = row(PublicTransferTreatment::AgencyPayroll);
    let (visit_asked, visit_paid) = row(PublicTransferTreatment::AgencyAppropriation);
    let (grant_asked, grant_paid) = row(PublicTransferTreatment::ProviderOperatingGrant);
    let relief: i128 = receipts
        .public_budgets
        .iter()
        .filter(|r| r.public_account == public && r.priority > 0)
        .map(|r| r.paid.micro_units())
        .sum();
    let cash = economy
        .book
        .cash(babylon_material_circuit::AccountId::Public(public))
        .expect("Wayne's account")
        .micro_units();
    let pd = live.material().city_pd();
    let nodes = pd
        .and_then(|pd| pd.state_tree.as_ref())
        .map_or(0, |tree| tree.holding.len());
    let visits = pd.map_or(0, |pd| {
        pd.attempts
            .iter()
            .filter(|a| a.receipt.resolve_period == period)
            .count()
    });
    let (receipts_m, owed, rate, skips, protects, memory) =
        book.map_or((0, 0, 0, 0, "-".to_owned(), "-".to_owned()), |b| {
            (
                b.receipts.micro_units(),
                b.owed().expect("owed").micro_units(),
                b.rate_bps,
                b.skips_in_year(),
                format!("{:?}", b.protects),
                b.memory.map_or("-".to_owned(), |mem| {
                    format!(
                        "threat {:?} skips {} arrears {}",
                        mem.threat,
                        mem.skips,
                        m(mem.arrears.micro_units())
                    )
                }),
            )
        });
    format!(
        "DEBT {period}: receipts {} cash {} | grants {}/{} force {}/{} visit {}/{} relief {} | sold {} to {lenders} | due {} paid {} overdue {} repaid {} charged {} | owed {} rate {rate} skips {skips} protects-next {protects} memory [{memory}] | visits {visits} tree nodes {nodes} | money exact {}",
        m(receipts_m),
        m(cash),
        m(grant_paid),
        m(grant_asked),
        m(force_paid),
        m(force_asked),
        m(visit_paid),
        m(visit_asked),
        m(relief),
        m(sold),
        m(paid + overdue),
        m(paid),
        m(overdue),
        m(repaid),
        m(charged),
        m(owed),
        if exact { "yes" } else { "NO" },
    )
}

/// The game's country for `BABYLON_TICK_PERIODS` periods (52 unless set) on the session `BABYLON_DEBT_SESSION`
/// (`adjusted/tick-third` unless set), with no organizer command.
#[test]
#[ignore = "ADR362: Wayne's county books over a year of play, about a minute a period"]
fn wayne_s_county_books_over_the_periods() {
    let started = Instant::now();
    let captured = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036)),
    )
    .expect("the national campaign");
    let public = PublicAccountId::from_bytes(
        captured
            .city_pd_config()
            .expect("the game has City PD")
            .public_account_id,
    );
    let mut live = captured
        .create_foundation(
            ReplaySessionId::try_from(session_name().as_str()).expect("session identity"),
            ReplaySeed::new(319),
        )
        .expect("the foundation")
        .into_session()
        .expect("a typed replay session");
    let opening = money(live.material().state());
    say(&format!(
        "DEBT OPEN: money {opening}, opened in {:?}",
        started.elapsed()
    ));
    let mut faults = 0_u64;
    for period in 1..=periods() {
        let at = Instant::now();
        let receipts = match step(&mut live) {
            Ok(receipts) => receipts,
            Err(error) => {
                say(&format!("DEBT REFUSED period {period} {error}"));
                std::process::exit(1);
            }
        };
        let exact = money(live.material().state()) == opening;
        faults += u64::from(!exact);
        say(&format!(
            "{} | {:.0} s",
            ledger(period, &live, &receipts, public, exact),
            at.elapsed().as_secs_f64()
        ));
    }
    assert_eq!(faults, 0, "money is the opening's at every close");
}
