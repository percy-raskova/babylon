//! Wayne's nations on the real tick (ADR480): the game's country is stepped as a campaign steps it, and each period
//! the nations' counts are held to add up to their household groups' living people, and the settler program to pay
//! what it took. `BABYLON_TICK_PERIODS` lengthens the run and `BABYLON_TICK_SESSION` names its session, so it
//! plays the same game as the other long runs. Each period prints the counties' people at work, the nations, the
//! settler program and the regions abroad.
#[path = "support/region_politics.rs"]
mod region_politics;

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::{GraphSubstrate, HyperedgeId, NodeId};
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{AccountId, AdjustmentReceipt, PublicTransferTreatment};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog, ModRules};
use babylon_persistence::identity::CampaignId;
use babylon_tick::class_orientation::LEANINGS;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::{self, MaterialTickReceipts, PlaceMoves};
use babylon_tick::nation_jail::{BODY_JAIL, MEMBER_JAIL};
use babylon_tick::nation_sides::{BODY_SIDES, MEMBER_SIDES};
use babylon_tick::nations::{self, CUT, LIBERATION_HOURS, NATION, NATION_BODY, SETTLER_PROGRAM};
use babylon_tick::owners_council::{COUNCIL_PAID, OWNERS_COUNCIL};
use babylon_tick::replay_session::ReplayCommitDisposition;
use babylon_tick::street;
use babylon_tick::street_away::GROUP_AWAY;
use std::collections::BTreeMap;
use std::time::Instant;
use uuid::Uuid;

/// One period in the ordinary suite, since each takes about a minute.
const PERIODS: u64 = 1;
/// The session's name unless the run gives its own.
const SESSION: &str = "adjusted/national-homes";
/// The census's counts of each nation's people in the county (`[nations]` in game.toml, each row's source).
const CENSUS: [(&str, i64); 6] = [
    ("nation-settler", 728_272),
    ("nation-black", 652_191),
    ("nation-chicano", 83_450),
    ("nation-indigenous", 5_317),
    ("nation-arab", 120_640),
    ("nation-migrants", 65_589),
];

/// A mod under which the program is law from the first period on, so that a test needs no region to break away. The
/// shipped rule still runs beside it, and gives a step back each period.
const FASCISTS_IN_POWER: &str = r#"(rule mod-test/fascists-in-power
  :role mechanic
  :evidence designed
  :material-basis "A test mod: the settler program is law from the start."
  :fuel 64
  (anchor :after ooda)
  (bindings (binding step :field settler-program/step-bps))
  (when #t)
  (effects (update-node self settler-program/cut-bps (set (* step 5)))))
"#;

/// A mod under which the county sets a twentieth of its police force's pay aside each period, so that a test needs no
/// movement to press it (ADR484).
const PRESSED: &str = r#"(rule mod-test/pressed
  :role mechanic
  :evidence designed
  :material-basis "A test mod: the county is pressed from the start."
  :fuel 64
  (anchor :after ooda)
  (bindings (binding step :field owners-council/step-bps))
  (when #t)
  (effects (update-node self owners-council/set-aside-bps (set (* step 5)))))
"#;

type Session = MaterialReplaySession<HypergraphStore>;

fn no_mods() -> ModRules {
    ModRules::from_files(Vec::new()).expect("no mod files")
}

fn session(name: &str, mods: &ModRules) -> Session {
    CapturedEconomicCatalog::capture_national_campaign_with_mods(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036)),
        mods,
    )
    .expect("the national campaign")
    .create_foundation(
        ReplaySessionId::try_from(name).expect("session identity"),
        ReplaySeed::new(319),
    )
    .expect("the country builds the foundation")
    .into_session()
    .expect("a typed replay session")
}

/// The graph's count as a whole number.
fn whole(value: f64) -> i64 {
    format!("{value:.0}").parse().expect("a whole count")
}

fn count(graph: &HypergraphStore, node: NodeId, field: &str) -> i64 {
    whole(graph.node_attribute(node, field).expect("a count"))
}

fn dollars(graph: &HypergraphStore, node: NodeId, field: &str) -> i128 {
    graph
        .node_attribute_currency(node, field)
        .expect("an amount of money")
        .micro_units()
        / 1_000_000
}

fn name(live: &Session, node: NodeId) -> String {
    match live.graph_session().stable_resolver().node_key(node) {
        Ok(StableElementKey::Node { local_name, .. }) => local_name.clone(),
        other => panic!("a nation's name: {other:?}"),
    }
}

/// Each group's people are all counted, once, over its nations: `field` holds them on the household's node.
fn adds_up(live: &Session, field: &str) {
    let graph = live.graph_session().graph();
    let mut counted: BTreeMap<NodeId, i64> = BTreeMap::new();
    for nation in graph.hyperedges(NATION) {
        for member in graph.members_of(nation).expect("members") {
            if graph.node_type_of(member).expect("a type") == "HOUSEHOLD" {
                let read = |field: &str| {
                    whole(
                        graph
                            .membership_attribute(nation, member, field)
                            .expect("a membership's count"),
                    )
                };
                *counted.entry(member).or_default() +=
                    read("nation/persons") - read("nation/also-counted");
            }
        }
    }
    assert!(!counted.is_empty());
    for (household, persons) in counted {
        assert_eq!(
            persons,
            count(graph, household, field),
            "{}",
            name(live, household)
        );
    }
}

/// Whether a class body is a place's lumpen, the fourth of the class relations (ADR342).
fn lumpen_of_the_class(graph: &HypergraphStore, class: HyperedgeId) -> bool {
    let relation = graph.hyperedge_attribute(class, "class/relation");
    (relation.expect("a class body's relation") - 3.0).abs() < 0.5
}

/// Each group's lumpen are all dealt over its nations, and the nations' come to the county's (ADR485).
fn the_shut_out_add_up(live: &Session) {
    let graph = live.graph_session().graph();
    let mut dealt: BTreeMap<NodeId, i64> = BTreeMap::new();
    let mut county = 0;
    for nation in graph.hyperedges(NATION) {
        let mut own = 0;
        for member in graph.members_of(nation).expect("members") {
            if graph.node_type_of(member).expect("a type") == "HOUSEHOLD" {
                let lumpen = whole(
                    graph
                        .membership_attribute(nation, member, nations::MEMBER_LUMPEN)
                        .expect("a membership's count"),
                );
                *dealt.entry(member).or_default() += lumpen;
                own += lumpen;
            }
        }
        let body = graph
            .members_of(nation)
            .expect("members")
            .into_iter()
            .find(|member| graph.node_type_of(*member).expect("a type") == NATION_BODY)
            .expect("the nation's node");
        assert_eq!(count(graph, body, nations::BODY_LUMPEN), own);
        println!("  {} lumpen {own}", name(live, body));
        county += own;
    }
    let mut of_the_class = 0;
    for (household, lumpen) in dealt {
        let class: i64 = graph
            .hyperedges_of(household, "CLASS")
            .expect("the household")
            .into_iter()
            .filter(|class| lumpen_of_the_class(graph, *class))
            .map(|class| {
                whole(
                    graph
                        .membership_attribute(class, household, "class/persons")
                        .expect("the class's count"),
                )
            })
            .sum();
        assert_eq!(lumpen, class, "{}", name(live, household));
        of_the_class += class;
    }
    assert!(of_the_class > 0, "somebody is shut out");
    assert_eq!(county, of_the_class);
}

/// ADR486: each group's people in jail or prison are all counted, once, over its nations, and so are those the police
/// took in the period. Returns the county's by nation, those arrested first.
fn the_jailed_add_up(live: &Session) -> BTreeMap<String, [i64; 2]> {
    let graph = live.graph_session().graph();
    let [trade] = graph.hyperedges(street::TRADE)[..] else {
        panic!("one street trade");
    };
    let mut by_group: BTreeMap<NodeId, i64> = BTreeMap::new();
    let mut by_nation = BTreeMap::new();
    for nation in graph.hyperedges(NATION) {
        let mut own = [0; 2];
        let mut body = None;
        for member in graph.members_of(nation).expect("members") {
            if graph.node_type_of(member).expect("a type") != "HOUSEHOLD" {
                body = Some(member);
                continue;
            }
            let read = |field| {
                let held = graph.membership_attribute(nation, member, field);
                whole(held.expect("a membership's count"))
            };
            let [away, arrested] = MEMBER_JAIL.map(read);
            *by_group.entry(member).or_default() += away;
            own[0] += arrested;
            own[1] += away;
        }
        let body = body.expect("the nation's node");
        let [away, arrested] = BODY_JAIL.map(|field| count(graph, body, field));
        assert_eq!([arrested, away], own);
        by_nation.insert(name(live, body), own);
    }
    for (household, away) in by_group {
        let group = graph
            .membership_attribute(trade, household, GROUP_AWAY)
            .map_or(0, whole);
        assert_eq!(away, group, "{}", name(live, household));
    }
    by_nation
}

/// ADR487: in every household group the nations' people of each side come to the classes', to the person.
fn the_sides_add_up(live: &Session) {
    let graph = live.graph_session().graph();
    let mut by_group: BTreeMap<NodeId, [i64; 4]> = BTreeMap::new();
    for nation in graph.hyperedges(NATION) {
        for member in graph.members_of(nation).expect("members") {
            if graph.node_type_of(member).expect("a type") == "HOUSEHOLD" {
                let row = by_group.entry(member).or_default();
                for (sum, field) in row.iter_mut().zip(MEMBER_SIDES) {
                    let held = graph.membership_attribute(nation, member, field);
                    *sum += whole(held.expect("a membership's count"));
                }
            }
        }
    }
    let mut people = 0;
    for (household, sides) in by_group {
        let classes = graph
            .hyperedges_of(household, "CLASS")
            .expect("its classes");
        let of_the_classes = LEANINGS.map(|field| {
            let held = |class: &HyperedgeId| graph.membership_attribute(*class, household, field);
            classes
                .iter()
                .filter_map(|class| held(class).ok())
                .map(whole)
                .sum::<i64>()
        });
        assert_eq!(sides, of_the_classes, "{}", name(live, household));
        people += sides.iter().sum::<i64>();
    }
    assert!(people > 0, "somebody leans");
    for body in graph.nodes(NATION_BODY) {
        let sides = BODY_SIDES.map(|field| count(graph, body, field));
        println!("  SIDES {} {sides:?}", name(live, body));
    }
}

/// The program pays out what it took to the last cent, and only an oppressed nation's hours are liberation.
fn holds_together(live: &Session) {
    let graph = live.graph_session().graph();
    for body in graph.nodes(NATION_BODY) {
        let (oppressed, settler) = (
            count(graph, body, nations::OPPRESSED) == 1,
            count(graph, body, nations::SETTLER) == 1,
        );
        let hours = count(graph, body, "nation-body/hours-against");
        assert_eq!(
            count(graph, body, LIBERATION_HOURS),
            if oppressed { hours } else { 0 }
        );
        assert!(oppressed || dollars(graph, body, "nation-body/taken") == 0);
        assert!(settler || dollars(graph, body, "nation-body/paid") == 0);
    }
    let program = graph.nodes(SETTLER_PROGRAM)[0];
    let moved = |field| {
        graph
            .node_attribute_currency(program, field)
            .expect("an amount of money")
    };
    assert_eq!(
        moved("settler-program/paid"),
        moved("settler-program/taken")
    );
}

/// ADR436: each group's homes are all counted, once, over its nations. Returns who owns, who rents, who has no home and
/// who was put out, by nation.
fn homes_add_up(live: &Session) -> BTreeMap<String, [i64; 4]> {
    let graph = live.graph_session().graph();
    let mut dealt: BTreeMap<NodeId, [i64; 4]> = BTreeMap::new();
    let mut by_nation = BTreeMap::new();
    for nation in graph.hyperedges(NATION) {
        let (mut own, mut body) = ([0; 4], None);
        for member in graph.members_of(nation).expect("members") {
            if graph.node_type_of(member).expect("a type") != "HOUSEHOLD" {
                body = Some(member);
                continue;
            }
            let group = dealt.entry(member).or_default();
            for (at, field) in nations::MEMBER_HOMES.into_iter().enumerate() {
                let read = graph.membership_attribute(nation, member, field);
                let held = whole(read.expect("a membership's count"));
                assert!(held >= 0);
                group[at] += held;
                own[at] += held;
            }
        }
        let body = body.expect("the nation's own node");
        assert_eq!(
            nations::BODY_HOMES.map(|field| count(graph, body, field)),
            own
        );
        by_nation.insert(name(live, body), own);
    }
    let mut put_out = 0;
    for (group, [owns, rents, without, out]) in dealt {
        put_out += out;
        let read = |field| graph.node_attribute(group, field).map(whole);
        // A group whose homes the county does not count, such as people in collective residence, has none here either.
        let Ok(owned) = read("household/owned-homes") else {
            assert_eq!((owns, rents, without, out), (0, 0, 0, 0));
            continue;
        };
        assert_eq!(owns, owned, "{}", name(live, group));
        assert_eq!(Ok(without), read("household/unhoused").map_err(|_| ()));
        assert!(rents > 0, "{}", name(live, group));
    }
    let landlords = graph.nodes("LANDLORD").into_iter();
    let evicted: i64 = landlords
        .map(|node| count(graph, node, "landlord/evicted"))
        .sum();
    assert!(
        put_out >= evicted,
        "owners are put out beside the {evicted} tenants"
    );
    by_nation
}

/// Of a hundred of a nation's households, those that own.
fn owning([owns, rents, without, _]: [i64; 4]) -> i64 {
    (100 * owns + (owns + rents + without) / 2) / (owns + rents + without)
}

fn say(live: &Session, period: u64) {
    let graph = live.graph_session().graph();
    let program = graph.nodes(SETTLER_PROGRAM)[0];
    println!(
        "PROGRAM p{period} next cut {} since {} rent {} lost {} taken ${} paid ${}",
        count(graph, program, CUT),
        count(graph, program, "settler-program/since"),
        count(graph, program, "settler-program/rent"),
        count(graph, program, "settler-program/lost-rent"),
        dollars(graph, program, "settler-program/taken"),
        dollars(graph, program, "settler-program/paid"),
    );
    for body in graph.nodes(NATION_BODY) {
        println!(
            "  {} persons {} also {} against {} liberation {} taken ${} paid ${}",
            name(live, body),
            count(graph, body, "nation-body/persons"),
            count(graph, body, "nation-body/also-counted"),
            count(graph, body, "nation-body/hours-against"),
            count(graph, body, LIBERATION_HOURS),
            dollars(graph, body, "nation-body/taken"),
            dollars(graph, body, "nation-body/paid"),
        );
    }
}

/// ADR476: in every place of the game, in the country and abroad, the people at work or looking for work are the
/// opening's part of those aged 18 to 64. In each household those who came of age join them and those who retired or
/// died leave them, and jail moves its own one by one.
fn the_workforce_follows_the_people(receipts: &MaterialTickReceipts) {
    let signed = |people: u64| i64::try_from(people).expect("a count of people");
    let mut homes = BTreeMap::new();
    let mut after: BTreeMap<_, i64> = BTreeMap::new();
    for row in &receipts.staffing_members {
        let home = row.member.household_id();
        homes.insert(row.member.member_id(), (home, row.member.residence()));
        *after.entry(home).or_default() += signed(row.opening_employed + row.opening_reserve);
    }
    let places: BTreeMap<_, _> = homes.values().copied().collect();
    let mut changed: BTreeMap<_, i64> = after.keys().map(|home| (*home, 0)).collect();
    for row in &receipts.resident_workforce_attrition {
        *changed.get_mut(&homes[&row.member_id].0).expect("its home") +=
            signed(row.reserve_returned) - signed(row.employed_removed + row.reserve_removed);
    }
    let mut owed = BTreeMap::new();
    // By place: at work or looking, and aged 18 to 64, before the close and after it, jail apart.
    let mut counted: BTreeMap<_, [i128; 4]> = BTreeMap::new();
    for row in &receipts.household_lifecycle {
        let Some(place) = places.get(&row.principal_id) else {
            continue;
        };
        let moved = signed(row.workforce_joined) - signed(row.workforce_left);
        let before = after[&row.principal_id] - changed[&row.principal_id];
        let adults = signed(row.opening.age_18_64);
        let grown = signed(row.reached_18) - signed(row.reached_65 + row.deaths.age_18_64);
        let row_counts = [before, before + moved, adults, adults + grown];
        for (sum, count) in counted
            .entry(*place)
            .or_default()
            .iter_mut()
            .zip(row_counts)
        {
            *sum += i128::from(count);
        }
        owed.insert(row.principal_id, moved);
    }
    if receipts.household_lifecycle[0].period == 1 {
        for (place, [before, now, adults, grown]) in &counted {
            assert_eq!(*now, (before * grown + adults / 2) / adults, "{place}");
        }
        let abroad = |place: &EconomicLocation| !matches!(place, EconomicLocation::County(_));
        assert!(
            counted
                .iter()
                .any(|(at, row)| abroad(at) && row[0] != row[1])
                && counted
                    .iter()
                    .any(|(at, row)| !abroad(at) && row[0] != row[1]),
            "the workforce changes in the country and abroad"
        );
    }
    for row in &receipts.adjustments {
        if let AdjustmentReceipt::Jail(row) = row {
            *owed.get_mut(&row.principal_id).expect("its home") +=
                signed(row.home) - signed(row.taken - row.idle);
        }
    }
    assert_eq!(changed, owed);
}

/// Close one period, and hand back its receipts.
fn step(live: &mut Session) -> MaterialTickReceipts {
    let started = Instant::now();
    let (config, state) = (
        live.material().organizer_config().expect("the organizer"),
        live.material()
            .organizer_state()
            .expect("the organizer's state"),
    );
    let actions = babylon_practice_contract::organizer_action_batch(
        config,
        state,
        None,
        live.graph_session().session_identity().clone(),
    )
    .expect("the organizer's actions");
    let tick = live
        .prepare_advance_with_organizer(&actions, None)
        .expect("the period closes");
    let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
        .expect("the receipts decode");
    live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
        Ok::<_, &str>(ReplayCommitDisposition::Committed)
    })
    .expect("the period commits");
    the_workforce_follows_the_people(&receipts);
    let moves = PlaceMoves::new(&receipts.adjustments).expect("the period's moves");
    // Who works and who looks for work.
    let workforce = |residence: &str| -> [u64; 2] {
        receipts
            .staffing_members
            .iter()
            .filter(|row| row.member.residence().to_string().starts_with(residence))
            .map(|row| moves.closing(row).expect("a member's close"))
            .fold([0, 0], |sum, row| [sum[0] + row.0, sum[1] + row.1])
    };
    // Everyone at work or looking in the county is counted once, over the nations (ADR482), those who came of age
    // among them (ADR476).
    let graph = live.graph_session().graph();
    let counted = ["nation-body/at-work", "nation-body/looking"].map(|field| -> u64 {
        graph
            .nodes(NATION_BODY)
            .into_iter()
            .map(|body| u64::try_from(count(graph, body, field)).expect("people"))
            .sum()
    });
    assert_eq!(counted, workforce("county:26163"));
    let [at_work, _] = workforce("county:");
    println!(
        "JOBS p{} {at_work} at work in the counties, in {:?}",
        live.completed_tick(),
        started.elapsed()
    );
    receipts
}

/// The opening's groups are the game's and not the census's, so a nation's count may stand a little off its source.
#[test]
fn waynes_people_have_their_nations_and_every_period_keeps_the_counts() {
    let name_of_session =
        std::env::var("BABYLON_TICK_SESSION").unwrap_or_else(|_| SESSION.to_owned());
    let mut live = session(&name_of_session, &no_mods());
    say(&live, 0);
    adds_up(&live, "household/persons");
    let graph = live.graph_session().graph();
    let counted: BTreeMap<String, i64> = graph
        .nodes(NATION_BODY)
        .into_iter()
        .map(|body| (name(&live, body), count(graph, body, "nation-body/persons")))
        .collect();
    for (nation, census) in CENSUS {
        let off = (counted[nation] - census).abs();
        assert!(
            off * 20 <= census,
            "{nation}: {} for {census}",
            counted[nation]
        );
    }
    // The Census's own shares, give or take what dealing them inside each household group moves.
    let homes = homes_add_up(&live);
    for (nation, census) in [
        ("nation-settler", 77),
        ("nation-black", 47),
        ("nation-chicano", 63),
        ("nation-indigenous", 68),
        ("nation-arab", 60),
    ] {
        let own = owning(homes[nation]);
        assert!((own - census).abs() <= 5, "{nation}: {own} for {census}");
    }
    let periods = std::env::var("BABYLON_TICK_PERIODS")
        .map_or(PERIODS, |text| text.parse().expect("a count of periods"));
    for period in 1..=periods {
        step(&mut live);
        println!("HOMES p{period} {:?}", homes_add_up(&live));
        say(&live, period);
        println!("{}", region_politics::rent_line(&live));
        for line in region_politics::lines(&live) {
            println!("{line}");
        }
        adds_up(&live, "household/living-persons");
        the_shut_out_add_up(&live);
        the_sides_add_up(&live);
        holds_together(&live);
        println!("JAIL p{period} {:?}", the_jailed_add_up(&live));
    }
}

/// ADR482: as the game opens each nation has its Census share of people out of work, and employers turn the Black nation
/// away more often, so its people stay out of work more often than the Settler nation's.
#[test]
fn employers_turn_some_nations_away_from_the_first_period() {
    let mut live = session("adjusted/national-nations-work", &no_mods());
    step(&mut live);
    the_shut_out_add_up(&live);
    let graph = live.graph_session().graph();
    let out_of_work = |nation: &str| {
        let mut bodies = graph.nodes(NATION_BODY).into_iter();
        let body = bodies
            .find(|body| name(&live, *body) == nation)
            .expect("the nation");
        let read = |field| count(graph, body, field);
        let (at_work, looking) = (read("nation-body/at-work"), read("nation-body/looking"));
        assert_eq!(
            read("nation-body/shut-out"),
            0,
            "nobody has looked for a year"
        );
        assert!(read("nation-body/with-record") > 0);
        1_000 * looking / (at_work + looking)
    };
    let (black, settler) = (out_of_work("nation-black"), out_of_work("nation-settler"));
    assert!(black > 2 * settler, "{black} and {settler} in a thousand");
    // ADR486: arrests go by the record, which found 76 Black people of every 100 in the jail.
    let jailed = the_jailed_add_up(&live);
    for which in [0, 1] {
        let all: i64 = jailed.values().map(|row| row[which]).sum();
        let part = 100 * jailed["nation-black"][which] / all;
        assert!((70..=80).contains(&part), "{part} of 100, of {all}");
    }
}

/// Part of the relief of Wayne's oppressed people goes to its Settler people, and nobody else pays for it or gets it.
#[test]
fn the_settler_program_moves_relief_and_no_new_money() {
    let mods = ModRules::from_files(vec![(
        "fascists-in-power.bsl".into(),
        FASCISTS_IN_POWER.as_bytes().to_vec(),
    )])
    .expect("the mod reads as rules");
    let mut live = session("adjusted/national-nations-program", &mods);
    for _ in 0..2 {
        step(&mut live);
        holds_together(&live);
        the_sides_add_up(&live);
    }
    say(&live, 2);
    let graph = live.graph_session().graph();
    let program = graph.nodes(SETTLER_PROGRAM)[0];
    assert!(count(graph, program, CUT) > 0);
    assert_eq!(count(graph, program, "settler-program/since"), 2);
    assert!(dollars(graph, program, "settler-program/taken") > 0);
    for body in graph.nodes(NATION_BODY) {
        let named = name(&live, body);
        let (taken, paid) = (
            dollars(graph, body, "nation-body/taken") > 0,
            dollars(graph, body, "nation-body/paid") > 0,
        );
        let expected = match named.as_str() {
            "nation-settler" => (false, true),
            "nation-unnamed" => (false, false),
            _ => (true, false),
        };
        assert_eq!((taken, paid), expected, "{named}");
    }
}

/// ADR484: the contracts come out of what the county pays the workplace of its police, to the last micro, and go to the
/// owners among the oppressed nations' people. Nobody of the player's organization is touched.
#[test]
fn a_pressed_county_buys_the_owners_out_of_its_police_force_s_pay() {
    let mods = ModRules::from_files(vec![("pressed.bsl".into(), PRESSED.as_bytes().to_vec())])
        .expect("the mod reads as rules");
    let mut live = session("adjusted/national-owners-council", &mods);
    let quiet = step(&mut live);
    let paid = |close: &MaterialTickReceipts| -> i128 {
        let rows = close.public_programs.iter();
        rows.filter(|row| row.program.as_str() == "county_contracts")
            .map(|row| {
                assert_eq!(row.paid, row.due, "a contract is paid whole");
                row.paid.micro_units()
            })
            .sum()
    };
    assert_eq!(paid(&quiet), 0, "nothing is set aside as the game opens");
    let bought = step(&mut live);
    let police = &live.material().city_pd().expect("City PD").config;
    let contracts = paid(&bought);
    let grants = bought.public_budgets.iter();
    let short: i128 = grants
        .filter(|row| row.treatment == PublicTransferTreatment::AgencyPayroll)
        .filter(|row| {
            matches!(row.recipient, AccountId::Site(site) if site.as_bytes() == police.payroll_site_account_id)
        })
        .map(|row| row.unfunded.micro_units())
        .sum();
    println!("CONTRACTS {contracts} micros, the force is short {short}");
    assert!(contracts > 0 && contracts <= police.payroll_micros / 20);
    assert_eq!(short, contracts, "the force gets that much less");
    let graph = live.graph_session().graph();
    let council = graph.nodes(OWNERS_COUNCIL)[0];
    let (owners, since) = (
        count(graph, council, "owners-council/people"),
        count(graph, council, "owners-council/since"),
    );
    assert!(owners > 0 && since == 2, "{owners} owners since {since}");
    let on_page = graph.node_attribute_currency(council, COUNCIL_PAID);
    assert_eq!(on_page.expect("an amount").micro_units(), contracts);
    let hours = |body| count(graph, body, LIBERATION_HOURS);
    let liberation: i64 = graph.nodes(NATION_BODY).into_iter().map(hours).sum();
    assert_eq!(count(graph, council, "owners-council/pressure"), liberation);
}
