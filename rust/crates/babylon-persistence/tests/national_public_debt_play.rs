//! Wayne's county books on the real tick (ADR362): the game's country stepped in memory through the material
//! replay session, one ledger line a period: what the county received, what it owes, the bonds it sold, the
//! interest due and paid, its rate and skips, the claim it protects, City PD's force paid and its visit, the
//! State's tree, and whether the money of the opening is exact.
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, CircuitAccounting, MaterialCircuitState, PublicAccountId,
    PublicBudgetReceipt, PublicDebtEvent, PublicTransferTreatment,
};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog};
use babylon_persistence::identity::CampaignId;
use babylon_practice_contract::{
    OrganizerAllocation, OrganizerChoice, OrganizerCommand, OrganizerCommitment,
    OrganizerMeetingOrder, TreeNodeId,
};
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

/// From which period the organization agitates in public each period (`BABYLON_DEBT_AGITATE_FROM`), if any.
fn agitate_from() -> Option<u64> {
    std::env::var("BABYLON_DEBT_AGITATE_FROM")
        .ok()
        .and_then(|text| text.parse().ok())
}

/// The organizer's order `choice` as the engine admits it, or why not.
fn admit(
    live: &MaterialReplaySession<HypergraphStore>,
    choice: OrganizerChoice,
) -> Result<OrganizerCommitment, String> {
    let config = live.material().organizer_config().ok_or("no organizer")?;
    let state = live.material().organizer_state().ok_or("no organizer")?;
    babylon_practice_contract::admit_organizer(
        config,
        state,
        &OrganizerCommand {
            meeting: OrganizerMeetingOrder::default(),
            allocation: OrganizerAllocation::None,
            campaign_id: config.campaign_id,
            actor_id: config.controlled_actor_id,
            authority_id: config.input_authority_id,
            expected_period: state.period,
            content_digest: config.content_digest,
            resource_digest: babylon_practice_contract::organizer_resource_digest()
                .map_err(|error| format!("{error:?}"))?,
            nonce: [7; 16],
            choice,
        },
    )
    .map_err(|error| format!("{error:?}"))
}

/// Agitation at the organizer's workplace cell; where the declared line does not open it yet, the declaration of
/// the mass line's next node that does (social investigation, then from the masses to the masses).
fn agitation(live: &MaterialReplaySession<HypergraphStore>) -> Result<OrganizerCommitment, String> {
    let site = live
        .material()
        .organizer_config()
        .and_then(|config| config.agitation.as_ref())
        .ok_or("no agitation terms")?
        .workplace_cell;
    let refused = match admit(live, OrganizerChoice::Agitate { site }) {
        Ok(accepted) => return Ok(accepted),
        Err(why) => why,
    };
    let catalog = babylon_practice_contract::doctrine_tree_catalog();
    for slug in [
        babylon_practice_contract::SOCIAL_INVESTIGATION,
        babylon_practice_contract::FROM_THE_MASSES_TO_THE_MASSES,
    ] {
        let node = TreeNodeId::new(slug)
            .ok()
            .and_then(|id| catalog.get(&id))
            .ok_or("no such node")?
            .identity();
        if let Ok(accepted) = admit(live, OrganizerChoice::DeclareDoctrine { node }) {
            return Ok(accepted);
        }
    }
    Err(refused)
}

/// One period, with the organizer's agitation where asked; the receipts, whether it agitated, and the words of the
/// county's debt events the period recorded.
fn step(
    live: &mut MaterialReplaySession<HypergraphStore>,
    agitate: bool,
) -> Result<(MaterialTickReceipts, bool, Vec<String>), String> {
    let identity = live.graph_session().session_identity().clone();
    let (accepted, refused) = if agitate {
        match agitation(live) {
            Ok(accepted) => (Some(accepted), None),
            Err(why) => (None, Some(why)),
        }
    } else {
        (None, None)
    };
    if let Some(why) = refused {
        say(&format!("DEBT AGITATION REFUSED: {why}"));
    }
    let actions = babylon_practice_contract::organizer_action_batch(
        live.material().organizer_config().expect("the organizer"),
        live.material()
            .organizer_state()
            .expect("current organizer"),
        accepted.as_ref(),
        identity,
    )
    .map_err(|error| format!("at the organizer's actions: {error:?}"))?;
    let tick = live
        .prepare_advance_with_organizer(&actions, accepted.as_ref())
        .map_err(|error| format!("at prepare_advance: {error:?}"))?;
    let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
        .map_err(|error| format!("at the receipts' decode: {error:?}"))?;
    let county: Vec<String> = tick
        .events()
        .events()
        .iter()
        .filter(|event| {
            event.writes.iter().any(|w| {
                [
                    babylon_practice_contract::COUNTY_DEBT_ORDER,
                    babylon_practice_contract::COUNTY_DEBT_PAYMENT,
                    babylon_practice_contract::PUBLIC_DEBT_SKIP,
                    babylon_practice_contract::FORCE_UNPAID,
                ]
                .contains(&w.as_str())
            })
        })
        .map(|event| event.writes.join("+"))
        .chain(
            accepted
                .as_ref()
                .map(|a| format!("order:{:?}", a.command.choice)),
        )
        .collect();
    live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
        Ok::<_, &str>(ReplayCommitDisposition::Committed)
    })
    .map_err(|error| format!("at the commit: {error:?}"))?;
    Ok((receipts, accepted.is_some(), county))
}

fn household_relief(public: PublicAccountId, rows: &[PublicBudgetReceipt]) -> i128 {
    rows.iter()
        .filter(|r| {
            r.public_account == public
                && r.treatment == PublicTransferTreatment::HouseholdIncomeSupport
        })
        .map(|r| r.paid.micro_units())
        .sum()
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
    let (city_asked, city_paid) = row(PublicTransferTreatment::CityOfficeGrant);
    let relief = household_relief(public, &receipts.public_budgets);
    let cash = economy
        .book
        .cash(AccountId::Public(public))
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
                b.receipts().micro_units(),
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
        "DEBT {period}: receipts {} cash {} | grants {}/{} municipal {}/{} force {}/{} visit {}/{} relief {} | sold {} to {lenders} | due {} paid {} overdue {} repaid {} charged {} | owed {} rate {rate} skips {skips} protects-next {protects} memory [{memory}] | visits {visits} tree nodes {nodes} | money exact {}",
        m(receipts_m),
        m(cash),
        m(grant_paid),
        m(grant_asked),
        m(city_paid),
        m(city_asked),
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
/// (`adjusted/tick-third` unless set), with no organizer command, or with agitation in public each period from
/// `BABYLON_DEBT_AGITATE_FROM`.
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
        let agitate = agitate_from().is_some_and(|from| period >= from);
        let (receipts, agitated, county) = match step(&mut live, agitate) {
            Ok(stepped) => stepped,
            Err(error) => {
                say(&format!("DEBT REFUSED period {period} {error}"));
                std::process::exit(1);
            }
        };
        let exact = money(live.material().state()) == opening;
        faults += u64::from(!exact);
        say(&format!(
            "{} | agitated {} | events [{}] | {:.0} s",
            ledger(period, &live, &receipts, public, exact),
            if agitated { "yes" } else { "no" },
            county.join(" "),
            at.elapsed().as_secs_f64()
        ));
    }
    assert_eq!(faults, 0, "money is the opening's at every close");
}

#[test]
fn wayne_relief_counts_paid_household_support_only() {
    use babylon_kernel::currency::Currency;
    use babylon_material_circuit::FinalDemandPrincipalId;
    use PublicTransferTreatment::{FederalGrantReturn, HouseholdIncomeSupport, StateGrantReturn};

    let county = PublicAccountId::from_bytes([1; 32]);
    let other = PublicAccountId::from_bytes([2; 32]);
    let support = PublicBudgetReceipt {
        period: 1,
        public_account: county,
        recipient: AccountId::Household(FinalDemandPrincipalId::from_bytes([3; 32])),
        treatment: HouseholdIncomeSupport,
        priority: 1,
        requested: Currency::from_micro_units(7),
        paid: Currency::from_micro_units(5),
        unfunded: Currency::from_micro_units(2),
    };
    let returned = |treatment, target| PublicBudgetReceipt {
        recipient: AccountId::Public(target),
        treatment,
        priority: u32::MAX,
        paid: support.requested,
        unfunded: Currency::from_micro_units(0),
        ..support.clone()
    };
    let rows = [
        returned(FederalGrantReturn, PublicAccountId::from_bytes([4; 32])),
        returned(StateGrantReturn, other),
        PublicBudgetReceipt {
            public_account: other,
            ..support.clone()
        },
        support,
    ];
    for row in &rows {
        row.validate().expect("valid payment");
    }
    assert_eq!(household_relief(county, &rows), 5);
}
