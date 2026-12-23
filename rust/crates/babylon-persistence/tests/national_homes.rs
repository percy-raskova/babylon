//! Wayne's homes on the real tick (ADR430): the game's country is stepped as a campaign steps it, and each
//! period's rent, arrears, evictions and landlords' books are read back from the graph and held to add up.
//! `BABYLON_TICK_PERIODS` lengthens the run; each period prints one line for the county and one a landlord.
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{
    AccountId, CashTransferPurpose, CircuitAccounting, MoneyTransferPurpose,
};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog};
use babylon_persistence::identity::CampaignId;
use babylon_practice_contract::{
    OrganizerAllocation, OrganizerChoice, OrganizerCommand, OrganizerLandlord,
    OrganizerMeetingOrder, OrganizerRentStrikeEnd,
};
use babylon_tick::homes;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world;
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::collections::BTreeMap;
use uuid::Uuid;

/// One period in the ordinary suite, since each takes about a minute.
const PERIODS: u64 = 1;

type Session = MaterialReplaySession<HypergraphStore>;

fn session() -> Session {
    CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036)),
    )
    .expect("the national campaign")
    .create_foundation(
        ReplaySessionId::try_from("adjusted/national-homes").expect("session identity"),
        ReplaySeed::new(319),
    )
    .expect("the country builds the foundation")
    .into_session()
    .expect("a typed replay session")
}

fn count(graph: &HypergraphStore, node: NodeId, field: &str) -> i64 {
    let value = graph
        .node_attribute(node, field)
        .expect("a landlord's count");
    format!("{value:.0}").parse().expect("a whole count")
}

fn dollars(graph: &HypergraphStore, node: NodeId, field: &str) -> i128 {
    graph
        .node_attribute_currency(node, field)
        .expect("a landlord's money")
        .micro_units()
        / 1_000_000
}

fn name(live: &Session, node: NodeId) -> String {
    match live.graph_session().stable_resolver().node_key(node) {
        Ok(StableElementKey::Node { local_name, .. }) => local_name.clone(),
        other => panic!("a landlord's name: {other:?}"),
    }
}

/// The landlords' homes add up with their tenancies, and each landlord's books are its account.
fn holds_together(live: &Session) {
    let graph = live.graph_session().graph();
    let CircuitAccounting::Monetary(economy) = &live.material().state().accounting else {
        panic!("the country is monetary");
    };
    let scope = live.graph_session().stable_resolver().scenario_scope();
    for tenancy in graph.hyperedges(homes::TENANCY) {
        let (mut landlord, mut let_homes) = (None, 0.0);
        for member in graph.members_of(tenancy).expect("members") {
            if graph.node_type_of(member).expect("a type") == homes::LANDLORD {
                landlord = Some(member);
            } else {
                let read = |field: &str| {
                    graph
                        .membership_attribute(tenancy, member, field)
                        .expect("a tenancy's count")
                };
                let behind = read("tenancy/late") + read("tenancy/filed") + read("tenancy/ordered");
                assert!(behind <= read("tenancy/homes"));
                let_homes += read("tenancy/homes");
            }
        }
        let landlord = landlord.expect("a tenancy's landlord");
        let homes_of = count(graph, landlord, "landlord/homes");
        assert_eq!(count(graph, landlord, "landlord/let"), let_homes as i64);
        assert_eq!(
            homes_of,
            count(graph, landlord, "landlord/let") + count(graph, landlord, "landlord/empty")
        );
        let account = homes::landlord_account(scope, &name(live, landlord));
        assert_eq!(
            economy
                .book
                .cash(AccountId::Organization(account))
                .expect("the landlord's account"),
            graph
                .node_attribute_currency(landlord, "landlord/cash")
                .expect("the landlord's cash")
        );
    }
}

fn say(live: &Session, period: u64) {
    let graph = live.graph_session().graph();
    let landlords = graph.nodes(homes::LANDLORD);
    let sum = |field: &str| -> i64 { landlords.iter().map(|n| count(graph, *n, field)).sum() };
    let money = |field: &str| -> i128 { landlords.iter().map(|n| dollars(graph, *n, field)).sum() };
    let unhoused: i64 = graph
        .nodes("HOUSEHOLD")
        .into_iter()
        .filter_map(|node| graph.node_attribute(node, homes::UNHOUSED).ok())
        .map(|value| value as i64)
        .sum();
    println!(
        "HOMES p{period} let {} empty {} behind {} filed {} ordered {} evicted {} unhoused {unhoused} turned-away {} collected ${} taken ${} owed ${} cash ${} receivers {}",
        sum("landlord/let"), sum("landlord/empty"), sum("landlord/late"), sum("landlord/filings"),
        sum("landlord/orders"), sum("landlord/evicted"), sum("landlord/turned-away"),
        money("landlord/collected"), money("landlord/taken"), money("landlord/owed"),
        money("landlord/cash"), sum("landlord/receiver"),
    );
    for node in landlords {
        println!(
            "  {} homes {} let {} behind {} evicted {} ask ${} sit ${} due ${} cash ${} missed {} files {}",
            name(live, node), count(graph, node, "landlord/homes"), count(graph, node, "landlord/let"),
            count(graph, node, "landlord/late"), count(graph, node, "landlord/evicted"),
            dollars(graph, node, "landlord/asking-rent"), dollars(graph, node, "landlord/sitting-rent"),
            dollars(graph, node, "landlord/mortgage-due"), dollars(graph, node, "landlord/cash"),
            count(graph, node, "landlord/missed"), count(graph, node, "landlord/files"),
        );
    }
    for tenancy in graph.hyperedges(homes::TENANCY) {
        let members = graph.members_of(tenancy).expect("members");
        let pool = members
            .iter()
            .any(|n| name(live, *n) == "landlord-companies-without-mortgages");
        for member in members {
            if pool && graph.node_type_of(member).expect("a type") == "HOUSEHOLD" {
                let read = |field: &str| {
                    graph
                        .membership_attribute(tenancy, member, field)
                        .expect("a count")
                };
                println!(
                    "    {} homes {} late {} filed {} ordered {}",
                    name(live, member),
                    read("tenancy/homes"),
                    read("tenancy/late"),
                    read("tenancy/filed"),
                    read("tenancy/ordered")
                );
            }
        }
    }
}

fn purpose_name(purpose: MoneyTransferPurpose) -> String {
    let text = format!("{purpose:?}");
    text.split_once('(')
        .filter(|(kind, _)| *kind != "Cash")
        .map_or_else(|| text.clone(), |(kind, _)| kind.to_owned())
}

/// What each tenant group was paid and paid out before its rent and after it, by purpose.
fn purses(live: &Session, rows: &[babylon_material_circuit::MoneyTransferReceipt]) {
    use babylon_material_circuit::{MoneyLocation, MoneyTransferPurpose as Purpose};
    let CircuitAccounting::Monetary(economy) = &live.material().state().accounting else {
        return;
    };
    let groups: std::collections::BTreeSet<AccountId> = rows
        .iter()
        .filter(|row| matches!(row.purpose, Purpose::Cash(CashTransferPurpose::Rent)))
        .filter_map(|row| match row.debit.location {
            MoneyLocation::Cash(id @ AccountId::Household(_)) => Some(id),
            _ => None,
        })
        .collect();
    for id in &groups {
        let opened = economy.book.cash(*id).expect("cash").micro_units() / 1_000_000;
        let mut before: BTreeMap<String, i128> = BTreeMap::new();
        let mut after: BTreeMap<String, i128> = BTreeMap::new();
        let mut rent_seen = false;
        for row in rows {
            rent_seen |= matches!(row.purpose, Purpose::Cash(CashTransferPurpose::Rent));
            for (side, sign) in [(&row.debit, -1), (&row.credit, 1)] {
                if side.location == MoneyLocation::Cash(*id) {
                    *if rent_seen { &mut after } else { &mut before }
                        .entry(purpose_name(row.purpose))
                        .or_default() += sign * side.delta.micro_units().abs();
                }
            }
        }
        let whole = |sums: BTreeMap<String, i128>| -> String {
            sums.into_iter()
                .map(|(name, sum)| format!("{name} {}", sum / 1_000_000))
                .collect::<Vec<_>>()
                .join(", ")
        };
        println!(
            "  PURSE {:.40} opened ${opened} | before rent: {} | after: {}",
            format!("{id:?}"),
            whole(before),
            whole(after)
        );
    }
}

/// One period with `choice` committed, or with the standing routine.
fn step(live: &mut Session, choice: Option<OrganizerChoice>) {
    let started = std::time::Instant::now();
    let (config, state) = (
        live.material().organizer_config().expect("the organizer"),
        live.material()
            .organizer_state()
            .expect("the organizer's state"),
    );
    let commitment = choice.map(|choice| {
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
                    .expect("the resource contract"),
                nonce: [7; 16],
                choice,
            },
        )
        .expect("the act is admitted")
    });
    let actions = babylon_practice_contract::organizer_action_batch(
        config,
        state,
        commitment.as_ref(),
        live.graph_session().session_identity().clone(),
    )
    .expect("the organizer's actions");
    let tick = live
        .prepare_advance_with_organizer(&actions, commitment.as_ref())
        .expect("the period closes");
    let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
        .expect("the receipts decode");
    if std::env::var_os("BABYLON_HOMES_PURSES").is_some() {
        purses(live, &receipts.money_transfers);
    }
    let mut moved: BTreeMap<&str, i128> = BTreeMap::new();
    for row in &receipts.money_transfers {
        let kind = match row.purpose {
            MoneyTransferPurpose::Cash(CashTransferPurpose::Rent) => "rent",
            MoneyTransferPurpose::Cash(CashTransferPurpose::MortgagePayment) => "mortgages",
            MoneyTransferPurpose::Cash(CashTransferPurpose::RentTake) => "to owners",
            _ => continue,
        };
        *moved.entry(kind).or_default() += row.credit.delta.micro_units() / 1_000_000;
    }
    live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
        Ok::<_, &str>(ReplayCommitDisposition::Committed)
    })
    .expect("the period commits");
    assert!(moved["rent"] > 0, "rent is paid every period");
    println!("  moved {moved:?} in {:?}", started.elapsed());
    holds_together(live);
}

/// The landlord whose tenants the organization organizes in the strike's play.
fn landlord(live: &Session, label: &str) -> u64 {
    live.material()
        .organizer_config()
        .expect("the organizer")
        .county_landlords
        .iter()
        .find(|row| row.label == label)
        .expect("a landlord of the county")
        .landlord
}

fn seen(live: &Session, landlord: u64) -> Option<&OrganizerLandlord> {
    let state = live.material().organizer_state().expect("the organizer");
    state.landlords.iter().find(|row| row.landlord == landlord)
}

#[test]
fn waynes_tenants_pay_rent_and_its_landlords_keep_books() {
    let mut live = session();
    holds_together(&live);
    say(&live, 0);
    let periods = std::env::var("BABYLON_TICK_PERIODS")
        .map_or(PERIODS, |text| text.parse().expect("a count of periods"));
    for period in 1..=periods {
        step(&mut live, None);
        say(&live, period);
    }
    let state = live.material().organizer_state().expect("the organizer");
    assert_eq!(
        state.landlords.len(),
        14,
        "the organization reads every landlord"
    );
}

#[test]
#[ignore = "ADR430: a rent strike on the real tick, seven periods at about a minute each"]
fn organized_tenants_beat_a_landlord_that_owes_a_lender() {
    let mut live = session();
    let landlord = landlord(&live, "Linwood Avenue Apartments");
    let mut called = false;
    for period in 1..=10 {
        let known = seen(&live, landlord);
        let organized = known.map_or(0, |row| row.organized);
        let choice = if called {
            None
        } else if organized >= 36 {
            called = true;
            Some(OrganizerChoice::CallRentStrike { landlord })
        } else {
            Some(OrganizerChoice::MeetTenants { landlord })
        };
        step(&mut live, choice);
        let row = seen(&live, landlord).expect("the landlord is read");
        println!("STRIKE p{period} {row:?}");
        if row.strike_end == Some(OrganizerRentStrikeEnd::Won) {
            assert!(called && row.striking == 0 && row.withheld_micros == 0);
            assert!(row.sitting_rent_micros < 780_000_000, "the rent is cut");
            return;
        }
        assert_eq!(row.strike_end, None);
    }
    panic!("the landlord outlasted its tenants");
}
