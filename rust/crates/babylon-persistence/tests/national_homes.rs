//! Wayne's homes on the real tick (ADR430): the game's country is stepped as a campaign steps it, and each
//! period's rent, arrears, evictions and landlords' books are read back from the graph and held to add up.
//! `BABYLON_TICK_PERIODS` lengthens the run and `BABYLON_TICK_SESSION` names its session, so it plays the same game as
//! the other long runs. Each period prints the counties' people at work, the county's homes, its landlords and the
//! regions abroad.
#[path = "support/region_politics.rs"]
mod region_politics;

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{
    AccountId, CashTransferPurpose, CircuitAccounting, MoneyTransferPurpose,
};
use babylon_persistence::economic_catalog::{
    self, CapturedEconomicCatalog, SourceArtifact, SourceArtifactKind,
};
use babylon_persistence::identity::CampaignId;
use babylon_practice_contract::{
    OrganizerAllocation, OrganizerChoice, OrganizerCommand, OrganizerLandlord,
    OrganizerMeetingOrder, OrganizerRentStrikeEnd,
};
use babylon_tick::homes;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::{self, MaterialTickReceipts, PlaceMoves};
use babylon_tick::nations;
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::collections::BTreeMap;
use std::time::Instant;
use uuid::Uuid;

/// One period in the ordinary suite, since each takes about a minute.
const PERIODS: u64 = 1;

type Session = MaterialReplaySession<HypergraphStore>;

/// The session's name unless the run gives its own.
const SESSION: &str = "adjusted/national-homes";

fn country() -> CapturedEconomicCatalog {
    CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036)),
    )
    .expect("the national campaign")
}

fn session(name: &str) -> Session {
    found(country(), name)
}

fn found(country: CapturedEconomicCatalog, name: &str) -> Session {
    country
        .create_foundation(
            ReplaySessionId::try_from(name).expect("session identity"),
            ReplaySeed::new(319),
        )
        .expect("the country builds the foundation")
        .into_session()
        .expect("a typed replay session")
}

fn count(graph: &HypergraphStore, node: NodeId, field: &str) -> i64 {
    whole(
        graph
            .node_attribute(node, field)
            .expect("a landlord's count"),
    )
}

/// The graph's count as a whole number.
fn whole(value: f64) -> i64 {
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
        let (mut landlord, mut let_homes) = (None, 0_i64);
        for member in graph.members_of(tenancy).expect("members") {
            if graph.node_type_of(member).expect("a type") == homes::LANDLORD {
                landlord = Some(member);
            } else {
                let read = |field: &str| {
                    whole(
                        graph
                            .membership_attribute(tenancy, member, field)
                            .expect("a tenancy's count"),
                    )
                };
                let behind = read("tenancy/late") + read("tenancy/filed") + read("tenancy/ordered");
                assert!(behind <= read("tenancy/homes"));
                let_homes += read("tenancy/homes");
            }
        }
        let landlord = landlord.expect("a tenancy's landlord");
        let homes_of = count(graph, landlord, "landlord/homes");
        assert_eq!(count(graph, landlord, "landlord/let"), let_homes);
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
        .map(whole)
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
    say_waiting(live);
    say_nations(live);
    say_owners(live);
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

/// Who owns, rents, has no home and was put out, by nation (ADR436).
fn say_nations(live: &Session) {
    let graph = live.graph_session().graph();
    for body in graph.nodes(nations::NATION_BODY) {
        let [owns, rents, without, put_out] =
            nations::BODY_HOMES.map(|field| count(graph, body, field));
        println!(
            "NATION {} owns {owns} rents {rents} without {without} put out {put_out}",
            name(live, body)
        );
    }
}

/// Each group's households without a home: how long they have waited, who can rent and where they stay.
fn say_waiting(live: &Session) {
    let graph = live.graph_session().graph();
    let open: i64 = graph
        .nodes(homes::LANDLORD)
        .into_iter()
        .map(|node| count(graph, node, "landlord/open-empty"))
        .sum();
    println!("WAIT empty homes open to a record {open}");
    for node in graph.nodes("HOUSEHOLD") {
        if graph.node_attribute(node, homes::UNHOUSED).is_err() {
            continue;
        }
        let read = |field: &str| count(graph, node, field);
        let (looking, priced_out) = (homes::LOOKING.map(read), homes::PRICED_OUT.map(read));
        let without = read(homes::UNHOUSED);
        assert_eq!(
            looking.iter().chain(&priced_out).sum::<i64>(),
            without,
            "every household without a home waits once"
        );
        let [priced_bps, saving, saved, hosted, shelter, outside, record, others, year, found, refused] =
            homes::WAIT_COUNTS.map(read);
        assert_eq!(
            others + hosted + shelter + outside,
            without,
            "and stays somewhere"
        );
        println!(
            "  {} without {without} looking {looking:?} priced out {priced_out:?} ({priced_bps} bps) saving {saving} {saved} hosted {hosted} shelter {shelter} outside {outside} record {record} a year {year} found {found} refused {refused}",
            name(live, node),
        );
    }
}

/// The price of a home, and each group of owners: what it has in its homes and where its loans stand.
fn say_owners(live: &Session) {
    let graph = live.graph_session().graph();
    let market = graph.nodes(homes::HOME_MARKET)[0];
    println!(
        "OWNERS price ${} earns ${} unsold {}",
        dollars(graph, market, homes::PRICE),
        dollars(graph, market, homes::EARNS),
        count(graph, market, "home-market/unsold")
    );
    let loans = graph.hyperedges(homes::HOME_LOAN)[0];
    let borrowers = graph.members_of(loans).expect("members");
    for node in graph.nodes("HOUSEHOLD") {
        if graph.node_attribute(node, homes::OWNED_HOMES).is_err() {
            continue;
        }
        let [paid_off, paying, behind, under_water] =
            homes::STAKE_COUNTS.map(|field| count(graph, node, field));
        assert_eq!(
            count(graph, node, homes::OWNED_HOMES),
            paid_off + paying + behind,
            "an owner's home stands at one step"
        );
        let (equity, before) = (
            dollars(graph, node, homes::EQUITY),
            dollars(graph, node, homes::EQUITY_BEFORE),
        );
        println!(
            "  {} owns {} paid off {paid_off} paying {paying} behind {behind} under water {under_water} equity ${equity} before ${before} no home {}",
            name(live, node),
            count(graph, node, homes::OWNED_HOMES),
            count(graph, node, homes::UNHOUSED)
        );
        if borrowers.contains(&node) {
            let read = |field: &str| {
                graph
                    .membership_attribute(loans, node, field)
                    .expect("a count")
            };
            println!(
                "    late {:?} noticed {} redeeming {:?} ordered {} unsold {} ended {} foreclosed {} put out {}",
                homes::LATE.map(read),
                read("home-loan/noticed"),
                homes::REDEEMING.map(read),
                read("home-loan/ordered"),
                read("home-loan/unsold"),
                read("home-loan/paid-off"),
                read("home-loan/foreclosed"),
                read("home-loan/put-out")
            );
        }
    }
}

/// One period with `choice` committed, or with the standing routine.
fn step(live: &mut Session, choice: Option<OrganizerChoice>) {
    let started = Instant::now();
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
    let mut moved: BTreeMap<&str, i128> = BTreeMap::new();
    for row in &receipts.money_transfers {
        let kind = match row.purpose {
            MoneyTransferPurpose::Cash(CashTransferPurpose::Rent) => "rent",
            MoneyTransferPurpose::Cash(CashTransferPurpose::MortgagePayment) => "mortgages",
            MoneyTransferPurpose::Cash(CashTransferPurpose::RentTake) => "to owners",
            MoneyTransferPurpose::Cash(CashTransferPurpose::HomeLoanInterest) => "loan interest",
            MoneyTransferPurpose::Cash(CashTransferPurpose::HomeLoanPrincipal) => "loan principal",
            MoneyTransferPurpose::Cash(CashTransferPurpose::HomePurchase) => "homes bought",
            _ => continue,
        };
        *moved.entry(kind).or_default() += row.credit.delta.micro_units() / 1_000_000;
    }
    live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
        Ok::<_, &str>(ReplayCommitDisposition::Committed)
    })
    .expect("the period commits");
    assert!(moved["rent"] > 0, "rent is paid every period");
    println!(
        "JOBS p{} {} at work in the counties, in {:?}",
        live.completed_tick(),
        counties_at_work(&receipts),
        started.elapsed()
    );
    println!("  moved {moved:?}");
    holds_together(live);
}

/// The people at work who live in the counties, as the period closed.
fn counties_at_work(receipts: &MaterialTickReceipts) -> u64 {
    let moves = PlaceMoves::new(&receipts.adjustments).expect("the period's moves");
    receipts
        .staffing_members
        .iter()
        .filter(|row| row.member.residence().to_string().starts_with("county:"))
        .map(|row| moves.closing(row).expect("a member's close").0)
        .sum()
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

/// The money the side file records for a household, in millionths of a dollar.
fn recorded_cash(local_name: &str) -> i128 {
    let rows = include_str!("../../../../content/scenarios/national-rebuilt/opening-game.toml");
    let row = format!("{{ household = \"{local_name}\", micros = ");
    let after = rows.split(&row).nth(1).expect("the household's row");
    after
        .split(' ')
        .next()
        .and_then(|text| text.parse().ok())
        .expect("a whole count of millionths")
}

#[test]
fn the_game_opens_with_the_rent_of_the_period_before_in_the_owners_hands() {
    let country = country();
    let owners: Vec<(String, i128)> = country
        .opening()
        .households
        .iter()
        .filter_map(|row| match &row.subject {
            StableElementKey::Node { local_name, .. }
                if local_name.ends_with("-owner-003236313633") =>
            {
                Some((local_name.clone(), row.opening_cash.micro_units()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(owners.len(), 2, "the county's owner groups");
    let live = found(country, SESSION);
    let graph = live.graph_session().graph();
    let micros = |node: NodeId, field: &str| {
        graph
            .node_attribute_currency(node, field)
            .expect("a landlord's money")
            .micro_units()
    };
    let taken: i128 = graph
        .nodes(homes::LANDLORD)
        .into_iter()
        .map(|node| {
            i128::from(count(graph, node, "landlord/let")) * micros(node, "landlord/sitting-rent")
                - micros(node, "landlord/mortgage-due")
        })
        .sum();
    let handed_over: i128 = owners
        .iter()
        .map(|(name, cash)| cash - recorded_cash(name))
        .sum();
    assert!(
        taken > 0 && (taken - handed_over).abs() < 10,
        "{taken} taken, {handed_over} in hand"
    );
}

#[test]
fn waynes_tenants_pay_rent_and_its_landlords_keep_books() {
    let name = std::env::var("BABYLON_TICK_SESSION").unwrap_or_else(|_| SESSION.to_owned());
    let mut live = session(&name);
    holds_together(&live);
    say(&live, 0);
    let periods = std::env::var("BABYLON_TICK_PERIODS")
        .map_or(PERIODS, |text| text.parse().expect("a count of periods"));
    for period in 1..=periods {
        step(&mut live, None);
        say(&live, period);
        println!("{}", region_politics::rent_line(&live));
        for line in region_politics::lines(&live) {
            println!("{line}");
        }
    }
    let state = live.material().organizer_state().expect("the organizer");
    assert_eq!(
        state.landlords.len(),
        14,
        "the organization reads every landlord"
    );
    let lender = state.lender.as_ref().expect("the lenders are read");
    assert!(lender.loans > 200_000, "most owners owe a loan: {lender:?}");
    // From the first close on, the count of homes that beats a landlord is there for every one that owes a lender
    // (ADR434), and it is more than its lender's need alone would ask, since it keeps money in hand.
    for row in &state.landlords {
        println!("TO WIN {} {row:?}", row.landlord);
    }
    let linwood = seen(&live, landlord(&live, "Linwood Avenue Apartments")).expect("it is read");
    let spare = i128::from(linwood.let_homes - linwood.behind)
        - linwood.mortgage_due_micros / linwood.sitting_rent_micros;
    let needed = linwood.homes_to_win.expect("a strike can beat it");
    assert!(i128::from(needed) > spare && needed <= linwood.let_homes);
}

/// The game's country with one meeting bringing `homes` homes into a tenants' committee.
fn country_with_meetings_of(homes: u64) -> CapturedEconomicCatalog {
    let mut input = economic_catalog::national_game_catalog_input();
    for source in &mut input.sources {
        if source.kind() == SourceArtifactKind::NationalGamePolicy {
            let text = String::from_utf8_lossy(source.bytes()).into_owned();
            assert!(
                text.contains("meeting_homes = 12"),
                "the game's file holds the figure"
            );
            let changed = text.replace("meeting_homes = 12", &format!("meeting_homes = {homes}"));
            *source = SourceArtifact::capture(source.kind(), changed.into_bytes());
        }
    }
    CapturedEconomicCatalog::capture_national_campaign(
        input,
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036)),
    )
    .expect("the national campaign")
}

/// One meeting has brought `homes` of a landlord's homes into the committee on the real tick: the game, the landlord
/// and the count that stands there.
fn organized(label: &str, homes: u64) -> (Session, u64, u64) {
    let mut live = found(country_with_meetings_of(homes), SESSION);
    let landlord = landlord(&live, label);
    step(&mut live, Some(OrganizerChoice::MeetTenants { landlord }));
    step(&mut live, None);
    let row = seen(&live, landlord).expect("the landlord is read");
    assert_eq!(row.organized, homes, "one meeting brought them all in");
    let needed = row.homes_to_win.expect("a strike can beat it");
    println!("COUNT {needed} {row:?}");
    (live, landlord, needed)
}

/// Plays a rent strike of `homes` at a landlord's on the real tick, and gives the count that stood when it was called and
/// how it ended.
fn strike_of(label: &str, homes: u64) -> (u64, OrganizerRentStrikeEnd) {
    let (mut live, landlord, needed) = organized(label, homes);
    step(
        &mut live,
        Some(OrganizerChoice::CallRentStrike { landlord }),
    );
    for _ in 0..6 {
        step(&mut live, None);
        let row = seen(&live, landlord).expect("the landlord is read");
        println!("STRIKE OF {homes} {row:?}");
        if let Some(end) = row.strike_end {
            return (needed, end);
        }
    }
    panic!("a strike ends within the court's periods");
}

const LINWOOD: &str = "Linwood Avenue Apartments";
const SEVEN_MILE: &str = "The owner of the Seven Mile flats";

#[test]
#[ignore = "ADR434: a rent strike at the count on the real tick, about ten periods"]
fn a_rent_strike_at_the_count_wins_on_the_real_tick() {
    let (_, _, needed) = organized(LINWOOD, 12);
    let end = strike_of(LINWOOD, needed);
    assert_eq!(end, (needed, OrganizerRentStrikeEnd::Won));
}

#[test]
#[ignore = "ADR434: a rent strike at the count of another landlord on the real tick, about ten periods"]
fn a_rent_strike_at_the_smallest_count_wins_on_the_real_tick() {
    let (_, _, needed) = organized(SEVEN_MILE, 12);
    let end = strike_of(SEVEN_MILE, needed);
    assert_eq!(end, (needed, OrganizerRentStrikeEnd::Won));
}

#[test]
#[ignore = "ADR434: a rent strike one home under the count on the real tick, about ten periods"]
fn a_rent_strike_one_home_under_the_count_loses_on_the_real_tick() {
    let (_, _, needed) = organized(LINWOOD, 12);
    let end = strike_of(LINWOOD, needed - 1);
    assert_eq!(end, (needed, OrganizerRentStrikeEnd::Lost));
}

#[test]
#[ignore = "ADR430: a rent strike on the real tick, seven periods at about a minute each"]
fn organized_tenants_beat_a_landlord_that_owes_a_lender() {
    let mut live = session(SESSION);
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
            assert_eq!(row.closed_to_a_record, 0, "it takes anyone from now on");
            return;
        }
        assert_eq!(row.strike_end, None);
        assert!(
            row.closed_to_a_record > 0,
            "half its homes are closed to a record"
        );
    }
    panic!("the landlord outlasted its tenants");
}

#[test]
#[ignore = "ADR431: people at the doors on the real tick, four or five periods at about a minute each"]
fn people_at_the_doors_send_the_officers_away() {
    let mut live = session(SESSION);
    // The largest landlord with one door to knock at: the officers come to a home or two of its tenants a period.
    let at = landlord(&live, "Joy Road Rentals");
    for period in 1..=8 {
        let organized = seen(&live, at).map_or(0, |row| row.organized);
        let choice = if organized == 0 {
            OrganizerChoice::MeetTenants { landlord: at }
        } else {
            OrganizerChoice::StandAtDoors { at }
        };
        step(&mut live, Some(choice));
        let row = seen(&live, at).expect("the landlord is read");
        println!("DOORS p{period} {row:?}");
        if row.stopped > 0 {
            assert_eq!(row.evicted, 0, "a committee holds every door there");
            return;
        }
    }
    panic!("the officers were never sent away");
}

#[test]
#[ignore = "ADR432: members take people in on the real tick, three periods at about a minute each"]
fn members_take_in_people_without_a_home() {
    let mut live = session(SESSION);
    let without = |live: &Session| {
        let state = live.material().organizer_state().expect("the organizer");
        state
            .without_homes
            .expect("the county's people are counted")
    };
    step(&mut live, None);
    let before = without(&live);
    assert!(before.in_shelters + before.outside > 0);
    // The act is ordered in one period, and the people move in as the next one opens.
    step(&mut live, Some(OrganizerChoice::TakeIn));
    let state = live.material().organizer_state().expect("the organizer");
    println!("TAKE IN {:?}", state.tenant_act);
    step(&mut live, None);
    println!("TAKEN IN {:?}", without(&live));
    assert!(without(&live).with_members > 0, "someone has a room");
}
