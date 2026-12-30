//! Wayne's street economy on the real tick (ADR490): the game's country is stepped as a campaign steps it, and each
//! period what was sold and taken is read back from the graph and held to add up with the money that moved.
//! `BABYLON_TICK_PERIODS` lengthens the run and `BABYLON_TICK_SESSION` names its session, so it plays the same game as
//! the other long runs.
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{AdjustmentReceipt, CashTransferPurpose, MoneyTransferPurpose};
use babylon_persistence::economic_catalog::{
    self, CapturedEconomicCatalog, EconomicCatalogInput, SourceArtifact, SourceArtifactKind,
};
use babylon_persistence::identity::CampaignId;
use babylon_tick::food_stamps;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::{self, MaterialTickReceipts, PlaceMoves};
use babylon_tick::nations;
use babylon_tick::prisons;
use babylon_tick::replay_session::ReplayCommitDisposition;
use babylon_tick::street;
use babylon_tick::street_away;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Write as _;
use std::time::Instant;
use uuid::Uuid;

/// Two periods in the ordinary suite, about a minute each: the rules read the first, and the street opens in the second.
const PERIODS: u64 = 2;

type Session = MaterialReplaySession<HypergraphStore>;

/// The session's name unless the run gives its own.
const SESSION: &str = "adjusted/national-street";

fn session(name: &str, input: EconomicCatalogInput, seed: i64) -> Session {
    CapturedEconomicCatalog::capture_national_campaign(
        input,
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036)),
    )
    .expect("the national campaign")
    .create_foundation(
        ReplaySessionId::try_from(name).expect("session identity"),
        ReplaySeed::new(seed),
    )
    .expect("the country builds the foundation")
    .into_session()
    .expect("a typed replay session")
}

/// One period with the standing routine.
fn step(live: &mut Session) -> MaterialTickReceipts {
    let started = Instant::now();
    let actions = {
        let world = live.material();
        babylon_practice_contract::organizer_action_batch(
            world.organizer_config().expect("the organizer"),
            world.organizer_state().expect("the organizer's state"),
            None,
            live.graph_session().session_identity().clone(),
        )
        .expect("the organizer's actions")
    };
    let tick = live.prepare_advance(&actions).expect("the period closes");
    let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
        .expect("the receipts decode");
    live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
        Ok::<_, &str>(ReplayCommitDisposition::Committed)
    })
    .expect("the period commits");
    println!(
        "JOBS p{} {} at work in the counties, in {:?}",
        live.completed_tick(),
        counties_at_work(&receipts),
        started.elapsed()
    );
    receipts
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

/// What the period's payments of one purpose come to, in micro-units.
fn moved(receipts: &MaterialTickReceipts, purpose: CashTransferPurpose) -> i128 {
    receipts
        .money_transfers
        .iter()
        .filter(|row| row.purpose == MoneyTransferPurpose::Cash(purpose))
        .map(|row| row.credit.delta.micro_units())
        .sum()
}

/// A place's street economy as its node and its groups' memberships hold it, in micro-units.
struct Reading {
    sold: i128,
    to_runners: i128,
    to_supplier: i128,
    taken: i128,
    from_shops: i128,
    hours: f64,
    groups: Vec<Group>,
}

struct Group {
    name: String,
    /// What the rules read, in the order of `street::EVIDENCE`, and what the group needs, in whole dollars and people.
    evidence: String,
    part: f64,
    short: f64,
    spent: i128,
    earned: i128,
    took: i128,
    robbed: i128,
}

/// What the county's jail took in, by the hours on the street (ADR491): those taken for the street are some of all those
/// taken in, and no more than that part of the opening's arrests grown by the hours.
fn arrests(live: &Session) -> String {
    let graph = live.graph_session().graph();
    let jail = graph
        .nodes(prisons::PRISON)
        .into_iter()
        .find(|node| graph.node_attribute(*node, prisons::KIND).ok() == Some(1.0))
        .expect("the county's jail");
    let [taken, on_the_street, held, hours, known] = [
        "prison/taken",
        "prison/taken-street",
        "prison/held",
        prisons::STREET_HOURS,
        prisons::STREET_HOURS_OPEN,
    ]
    .map(|field| graph.node_attribute(jail, field).expect("a jail's figure"));
    assert!(on_the_street <= taken, "{on_the_street} of {taken}");
    assert!(known > 0.0, "the jail knows its county's street");
    format!("took {taken} street {on_the_street} held {held} hours {hours} of {known}")
}

/// Jail takes people out of their households and brings them home (ADR493): everyone the jail counts as taken or home in
/// the period is one group's in the receipts, and everyone the groups have away is in jail or prison.
fn away_from_home(live: &Session, receipts: &MaterialTickReceipts) -> String {
    let graph = live.graph_session().graph();
    let jail = graph
        .nodes(prisons::PRISON)
        .into_iter()
        .find(|node| graph.node_attribute(*node, prisons::KIND).ok() == Some(1.0))
        .expect("the county's jail");
    let of = |field| graph.node_attribute(jail, field).expect("a jail's figure");
    let trade = graph.hyperedges(street::TRADE)[0];
    let away: f64 = graph
        .members_of(trade)
        .expect("members")
        .into_iter()
        .filter_map(|member| {
            graph
                .membership_attribute(trade, member, street_away::GROUP_AWAY)
                .ok()
        })
        .sum();
    assert_eq!(away, of("prison/held") + of("prison/away"));
    let (mut taken, mut looking, mut home, mut counted) = (0_u32, 0_u32, 0_u32, 0_u32);
    for row in &receipts.adjustments {
        if let AdjustmentReceipt::Jail(row) = row {
            let count = |people| u32::try_from(people).expect("a few people");
            taken += count(row.taken - row.idle);
            counted += count(row.idle);
            looking += count(row.looking);
            home += count(row.home);
        }
    }
    assert_eq!(f64::from(taken), of("prison/taken"));
    assert_eq!(f64::from(home), of("prison/home"));
    assert_eq!(
        f64::from(counted),
        of("prison/first-gone") + of("prison/first-back")
    );
    let (mut jobs, mut idle, mut back) = (0, 0, 0);
    let county = "county:26163";
    let live_there: BTreeSet<_> = receipts
        .staffing_members
        .iter()
        .filter(|row| row.member.residence().to_string() == county)
        .map(|row| row.member.member_id())
        .collect();
    for row in &receipts.resident_workforce_attrition {
        if live_there.contains(&row.member_id) {
            jobs += row.employed_removed;
            idle += row.reserve_removed;
            back += row.reserve_returned;
        }
    }
    format!(
        "away {away:.0} for the street {:.0} taken {taken} looking {looking} home {home} of the opening {counted}; Wayne's workforce: {jobs} left work, {idle} left looking, {back} back looking",
        of("prison/held-street")
    )
}

/// Everyone with a felony record is one group's (ADR495): the period adds those new to one, and the organization's
/// record holds the sum. `before` is the last period's sum, 0 before the first.
fn with_a_record(live: &Session, before: u64) -> u64 {
    let graph = live.graph_session().graph();
    let [trade] = graph.hyperedges(street::TRADE)[..] else {
        panic!("one street trade");
    };
    let mut all = 0;
    for member in graph.members_of(trade).expect("members") {
        let of = |field| graph.membership_attribute(trade, member, field).ok();
        let people = |value: Option<f64>| -> u64 {
            format!("{:.0}", value.unwrap_or(0.0))
                .parse()
                .expect("people")
        };
        let count = people(of(street_away::GROUP_RECORD));
        println!("  record {} {count}", name(live, member));
        all += count;
    }
    let new: f64 = graph
        .nodes(prisons::PRISON)
        .into_iter()
        .filter_map(|node| graph.node_attribute(node, "prison/new-record").ok())
        .sum();
    let world = live.material();
    let seen = world
        .organizer_state()
        .and_then(|state| state.street.as_ref());
    assert_eq!(seen.expect("the county's street").records, all);
    if before > 0 {
        println!("  new to a record next period {new:.0}");
        assert!(all >= before && all - before < 200, "{before} to {all}");
    } else {
        // 8 in 100 of the country's adults have one; Wayne's Black share is nearly three times the country's.
        assert!((130_000..200_000).contains(&all), "{all} open with one");
    }
    all
}

fn read(live: &Session) -> Reading {
    let graph = live.graph_session().graph();
    let [node] = graph.nodes(street::STREET)[..] else {
        panic!("one street economy");
    };
    let [trade] = graph.hyperedges(street::TRADE)[..] else {
        panic!("one street trade");
    };
    let money = |field: &str| {
        let value = graph.node_attribute_currency(node, field);
        value.expect("the place's money").micro_units()
    };
    let [sold, to_runners, to_supplier, taken, from_shops, stolen_pay] = street::MONEY.map(money);
    println!("  stolen pay ${}", stolen_pay / 1_000_000);
    println!("  jail {}", arrests(live));
    let groups = graph
        .members_of(trade)
        .expect("members")
        .into_iter()
        .filter(|member| *member != node)
        .map(|member| {
            let money = |field: &str| {
                let value = graph.membership_attribute_currency(trade, member, field);
                value.expect("a group's money").micro_units()
            };
            let [spent, earned, took, robbed] = street::GROUP_MONEY.map(money);
            Group {
                name: name(live, member),
                evidence: evidence(live, member),
                part: graph
                    .membership_attribute(trade, member, street::PART)
                    .expect("a group's part"),
                short: graph
                    .node_attribute(member, street::GOES_SHORT)
                    .unwrap_or(0.0),
                spent,
                earned,
                took,
                robbed,
            }
        })
        .collect();
    Reading {
        sold,
        to_runners,
        to_supplier,
        taken,
        from_shops,
        hours: graph
            .node_attribute(node, street::HOURS)
            .expect("the hours"),
        groups,
    }
}

fn evidence(live: &Session, member: NodeId) -> String {
    let graph = live.graph_session().graph();
    let mut text = String::new();
    for field in [food_stamps::NEEDS_COST, food_stamps::STAMPS]
        .into_iter()
        .chain(street::EVIDENCE)
    {
        let value = graph.node_attribute(member, field).unwrap_or(-1.0);
        let name = field.trim_start_matches("household/");
        write!(text, " {name} {value:.0}").expect("a string takes text");
    }
    let shut_out = graph
        .node_attribute(member, street::SHUT_OUT)
        .unwrap_or(-1.0);
    let nations = graph
        .hyperedges_of(member, nations::NATION)
        .unwrap_or_default();
    let [people, twice] = [0, 1].map(|at| -> f64 {
        let field = nations::MEMBER_COUNTS[at];
        nations
            .iter()
            .filter_map(|nation| graph.membership_attribute(*nation, member, field).ok())
            .sum()
    });
    if !nations.is_empty() {
        let dealt: f64 = nations
            .iter()
            .filter_map(|nation| {
                let field = nations::MEMBER_LUMPEN;
                graph.membership_attribute(*nation, member, field).ok()
            })
            .sum();
        assert_eq!(shut_out, dealt, "the street and the nations count the same");
    }
    write!(text, " shut-out {shut_out:.0} people {:.0}", people - twice)
        .expect("a string takes text");
    text
}

fn name(live: &Session, node: NodeId) -> String {
    match live.graph_session().stable_resolver().node_key(node) {
        Ok(StableElementKey::Node { local_name, .. }) => local_name.clone(),
        other => panic!("a household's name: {other:?}"),
    }
}

/// Every dollar sold and taken adds up, and the graph holds what the payments moved: all of it but what passed inside
/// one group's purse.
fn holds_together(reading: &Reading, receipts: &MaterialTickReceipts) {
    let sum = |read: fn(&Group) -> i128| reading.groups.iter().map(read).sum::<i128>();
    assert_eq!(sum(|row| row.spent), reading.sold);
    assert_eq!(
        reading.sold,
        sum(|row| row.earned) + reading.to_runners + reading.to_supplier
    );
    assert_eq!(sum(|row| row.took), reading.taken);
    assert_eq!(reading.taken, reading.from_shops + sum(|row| row.robbed));
    assert!(moved(receipts, CashTransferPurpose::StreetSale) <= reading.sold);
    assert!(moved(receipts, CashTransferPurpose::Theft) <= reading.taken);
}

fn say(reading: &Reading, period: u64) {
    let dollars = |micros: i128| micros / 1_000_000;
    println!(
        "STREET p{period} sold ${} runners ${} supplier ${} taken ${} shops ${} hours {:.0}",
        dollars(reading.sold),
        dollars(reading.to_runners),
        dollars(reading.to_supplier),
        dollars(reading.taken),
        dollars(reading.from_shops),
        reading.hours
    );
    for row in &reading.groups {
        println!(
            "  {} part {:.0} next short ${:.0} spent ${} earned ${} took ${} robbed ${}{}",
            row.name,
            row.part,
            row.short,
            dollars(row.spent),
            dollars(row.earned),
            dollars(row.took),
            dollars(row.robbed),
            row.evidence
        );
    }
}

#[test]
fn waynes_people_who_go_short_turn_to_the_street() {
    let name = std::env::var("BABYLON_TICK_SESSION").unwrap_or_else(|_| SESSION.to_owned());
    let input = economic_catalog::national_game_catalog_input();
    let mut live = session(&name, input, 319);
    let periods = std::env::var("BABYLON_TICK_PERIODS")
        .map_or(PERIODS, |text| text.parse().expect("a count of periods"));
    // The rules have read nothing before the first period closes, so nobody is on the street in it. After that the
    // street is open whenever somebody went short in the period before.
    let mut someone_is_short = false;
    let mut records = 0;
    for period in 1..=periods {
        let receipts = step(&mut live);
        let reading = read(&live);
        say(&reading, period);
        holds_together(&reading, &receipts);
        println!("  home {}", away_from_home(&live, &receipts));
        records = with_a_record(&live, records);
        // Where little is lacked, what people in jail would have sold can cover all that selling could (ADR493), so
        // nothing is sold and only the rest is taken.
        assert!(reading.sold == 0 || someone_is_short);
        assert_eq!(reading.sold + reading.taken > 0, someone_is_short);
        assert_eq!(reading.hours > 0.0, someone_is_short);
        someone_is_short = reading.groups.iter().any(|row| row.short > 0.0);
        assert!(period > 1 || someone_is_short, "Wayne opens short");
    }
}

/// The game's sources with a street where nobody sells and nobody takes: the rules still read who goes short, so the
/// same figures stand beside those of the game.
fn quiet_street() -> EconomicCatalogInput {
    let mut input = economic_catalog::national_game_catalog_input();
    let source = input
        .sources
        .iter_mut()
        .find(|source| source.kind() == SourceArtifactKind::NationalGamePolicy)
        .expect("the game's defines");
    let mut text = String::from_utf8(source.bytes().to_vec()).expect("the defines are text");
    for (line, quiet) in [
        ("\nselling_bps = 4000\n", "\nselling_bps = 0\n"),
        ("\ntaken_bps = 2500\n", "\ntaken_bps = 0\n"),
    ] {
        assert_eq!(text.matches(line).count(), 1, "{line}");
        text = text.replace(line, quiet);
    }
    *source = SourceArtifact::capture(SourceArtifactKind::NationalGamePolicy, text.into_bytes());
    input
}

/// A nation's people of the household groups on the street: how many of them look for work or are shut out of it, and
/// the group's street hours and what it lacks after the street, dealt over its nations by those people.
#[derive(Default)]
struct OfNation {
    kept_out: f64,
    hours: f64,
    lacks: f64,
    records: f64,
}

/// Who is on the street by nation. Nothing in the game says whose the hours are, so this deals each group's by its
/// people of each nation who have no work and are kept out of it, and by all its people where nobody is.
fn by_nation(live: &Session) -> BTreeMap<String, OfNation> {
    let graph = live.graph_session().graph();
    let [trade] = graph.hyperedges(street::TRADE)[..] else {
        panic!("one street trade");
    };
    let mut rows: BTreeMap<String, OfNation> = BTreeMap::new();
    for group in graph.members_of(trade).expect("members") {
        let of = |field| {
            graph
                .membership_attribute(trade, group, field)
                .unwrap_or(0.0)
        };
        let money = |field| {
            let held = graph.membership_attribute_currency(trade, group, field);
            held.map_or(0.0, |held| {
                f64::from(i32::try_from(held.micro_units() / 1_000_000).expect("a group's dollars"))
            })
        };
        let (hours, short) = (
            of(street::GROUP_HOURS),
            graph
                .node_attribute(group, street::GOES_SHORT)
                .unwrap_or(0.0),
        );
        let lacks =
            (short - money(street::GROUP_MONEY[1]) - money(street::GROUP_MONEY[2])).max(0.0);
        let mut dealt = Vec::new();
        for nation in graph
            .hyperedges_of(group, nations::NATION)
            .unwrap_or_default()
        {
            let body = graph
                .members_of(nation)
                .expect("members")
                .into_iter()
                .find(|node| graph.node_type_of(*node).ok() == Some(nations::NATION_BODY))
                .expect("the nation's node");
            let of = |field| {
                graph
                    .membership_attribute(nation, group, field)
                    .unwrap_or(0.0)
            };
            let [_, looking, _, record, _] = nations::MEMBER_WORK.map(of);
            dealt.push((
                name(live, body),
                looking + of(nations::MEMBER_LUMPEN),
                of(nations::MEMBER_COUNTS[0]) - of(nations::MEMBER_COUNTS[1]),
                record,
            ));
        }
        let kept_out: f64 = dealt.iter().map(|row| row.1).sum();
        let people: f64 = dealt.iter().map(|row| row.2).sum();
        for (nation, out, own, record) in dealt {
            let share = if kept_out > 0.0 {
                out / kept_out
            } else {
                own / people
            };
            let row = rows.entry(nation).or_default();
            row.kept_out += out;
            row.hours += hours * share;
            row.lacks += lacks * share;
            row.records += record;
        }
    }
    rows
}

/// How many of Wayne's people went without part of what they need, and how many the labour market keeps out, off the
/// class layer; then how they lean.
fn classes(live: &Session) -> String {
    let graph = live.graph_session().graph();
    let [trade] = graph.hyperedges(street::TRADE)[..] else {
        panic!("one street trade");
    };
    let fields = [
        "class/persons",
        "class/without",
        "class/liberal",
        "class/revolutionary",
        "class/fascist",
        "class/stranded",
    ];
    let mut sums = [0.0; 6];
    for group in graph.members_of(trade).expect("members") {
        if graph.membership_attribute(trade, group, street::PART).ok() == Some(3.0) {
            continue;
        }
        for class in graph.hyperedges_of(group, "CLASS").unwrap_or_default() {
            for (sum, field) in sums.iter_mut().zip(fields) {
                *sum += graph
                    .membership_attribute(class, group, field)
                    .unwrap_or(0.0);
            }
        }
    }
    let [persons, without, liberal, revolutionary, fascist, stranded] = sums;
    format!("persons {persons:.0} without {without:.0} liberal {liberal:.0} revolutionary {revolutionary:.0} fascist {fascist:.0} stranded {stranded:.0}")
}

/// A game with nobody acting, printed a period at a time. `STREET_QUIET` plays it with nobody selling or taking,
/// `STREET_SEED` starts another, and `BABYLON_TICK_PERIODS` and `BABYLON_TICK_SESSION` are the other long runs'.
#[test]
#[ignore = "a national game: about half a minute a period"]
fn who_lives_off_the_street() {
    let name = std::env::var("BABYLON_TICK_SESSION")
        .unwrap_or_else(|_| "adjusted/national-tick".to_owned());
    let input = if std::env::var("STREET_QUIET").is_ok() {
        quiet_street()
    } else {
        economic_catalog::national_game_catalog_input()
    };
    let number = |key: &str, usual| {
        std::env::var(key).map_or(usual, |text| text.parse().expect("a whole number"))
    };
    let mut live = session(
        &name,
        input,
        i64::try_from(number("STREET_SEED", 319)).expect("a seed"),
    );
    let mut records = 0;
    for period in 1..=number("BABYLON_TICK_PERIODS", 52) {
        let receipts = step(&mut live);
        let reading = read(&live);
        say(&reading, period);
        holds_together(&reading, &receipts);
        println!("  JAIL p{period} {}", arrests(&live));
        println!("  HOME p{period} {}", away_from_home(&live, &receipts));
        records = with_a_record(&live, records);
        println!("  CLASS p{period} {}", classes(&live));
        for (nation, row) in by_nation(&live) {
            println!(
                "  NATION p{period} {nation} kept out {:.0} hours {:.0} lacks ${:.0} records {:.0}",
                row.kept_out, row.hours, row.lacks, row.records
            );
        }
        std::io::stdout().flush().expect("the lines are out");
    }
}
