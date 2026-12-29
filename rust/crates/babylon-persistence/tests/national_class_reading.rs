//! The class reading of ADR342 on the national world: each period's relations are read into the
//! class hypergraph and conserve that period's receipts; with the setting off nothing moves.
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{
    AccountId, CircuitAccounting, FinalDemandPrincipalId, LaborCompensation, StaffingMemberReceipt,
};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog};
use babylon_persistence::identity::CampaignId;
use babylon_practice_contract::OrderedPracticeActionBatch;
use babylon_tick::class_orientation;
use babylon_tick::material_replay::{MaterialReplaySession, PreparedMaterialTick};
use babylon_tick::material_world::{self, MaterialTickReceipts, PlaceMoves};
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;
use uuid::Uuid;

#[path = "support/class_print.rs"]
mod class_print;
use class_print::Reading;
#[path = "support/game_books.rs"]
mod game_books;
use game_books::GameBooks;

const DEFINES: &[u8] = include_bytes!("../../../../content/scenarios/national/defines.toml");

/// The shipped world's first-period world hash with the class reading off. It was computed at 8bd6bcbb
/// before the class reading, and moved since: the organizer's campaign carries agitation's terms and its
/// empty book of readiness (PER-56), then the detention terms (PER-385; 420f002c at caa3d227e). Three
/// merges then moved it by design and none re-pinned it (PER-420): the doctrine tree's
/// `[organizer.doctrine]` (PER-403, #1215 at 352243786: 6915bfec), the slices with the flat dues deleted
/// from the defines (ADR348, 33b3968d6 in #1232 at fd034571e: 0c18d7a1), and the state and federal
/// forces' `[state_police]` and `[federal_force]` (ADR347, PER-411, #1231 at 09215e26b: 097cf075). Machines
/// that stand idle in the first period now age too (ADR371: 035ffc43). The Minor Outlying Islands open with
/// nobody (ADR473: 64acf624).
/// ADR420 and ADR421 change the company type and how it orders machines. ADR423 adds locals and a coalition.
const SHIPPED_FIRST_WORLD_HASH: &str =
    "41721abda3648de18e148f6d2797fd6bae63657fa0b6dc7edbc191a37e3cbab9";

/// Whether the campaign's defines turn the class hypergraph on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Setting {
    On,
    Off,
}

fn capture(setting: Setting) -> CapturedEconomicCatalog {
    let input = if setting == Setting::On {
        let mut defines = DEFINES.to_vec();
        defines.extend_from_slice(b"\n[class_hypergraph]\nenabled = true\n");
        economic_catalog::national_catalog_input_for(&defines).expect("the setting parses")
    } else {
        economic_catalog::national_catalog_input()
    };
    CapturedEconomicCatalog::capture(input, None).expect("the national world captures")
}

fn session(capture: &CapturedEconomicCatalog) -> MaterialReplaySession<HypergraphStore> {
    CapturedEconomicCatalog::decode(capture.canonical_bytes(), capture.digest())
        .expect("reopen the captured inputs")
        .create_foundation(
            ReplaySessionId::try_from("class/national-reading").expect("stable campaign"),
            ReplaySeed::new(37),
        )
        .expect("the national foundation")
        .into_session()
        .expect("a typed replay session")
}

fn prepare(live: &MaterialReplaySession<HypergraphStore>) -> PreparedMaterialTick<HypergraphStore> {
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
    live.prepare_advance(&actions).expect("a closed period")
}

/// Close and publish one period, returning its receipts and its identity's world hash.
fn advance(live: &mut MaterialReplaySession<HypergraphStore>) -> (MaterialTickReceipts, [u8; 32]) {
    let tick = prepare(live);
    let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
        .expect("the period's receipts decode");
    let hash = tick.identity().result_world_hash();
    live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
        Ok::<_, &str>(ReplayCommitDisposition::Committed)
    })
    .expect("the period publishes");
    (receipts, hash)
}

/// One membership amount as the exact integer the reading wrote; printing a binary64 integer
/// to no decimals gives its exact digits.
fn integer(value: f64) -> u128 {
    assert!(
        value >= 0.0 && value.fract() == 0.0,
        "every class amount is a nonnegative integer, found {value}"
    );
    format!("{value:.0}")
        .parse()
        .expect("an exact integer prints as digits")
}

/// The sum of one membership field over the household members of every hyperedge of a type,
/// with the largest single amount; `relation` keeps only the `CLASS` hyperedges of one relation.
fn total(graph: &HypergraphStore, kind: &str, field: &str, relation: Option<u8>) -> (u128, u128) {
    let (mut sum, mut largest) = (0_u128, 0_u128);
    for hyperedge in graph.hyperedges(kind) {
        if let Some(index) = relation {
            // The graph stores an enum member as its declaration ordinal.
            let value = integer(
                graph
                    .hyperedge_attribute(hyperedge, "class/relation")
                    .expect("a class hyperedge carries its relation"),
            );
            if value != u128::from(index) {
                continue;
            }
        }
        for member in graph.members_of(hyperedge).expect("the hyperedge exists") {
            if graph.node_type_of(member).expect("the member exists") != "HOUSEHOLD" {
                continue;
            }
            let amount = class_print::membership_amount(graph, hyperedge, member, field);
            sum += amount;
            largest = largest.max(amount);
        }
    }
    (sum, largest)
}

fn micro_units(amount: Currency) -> u128 {
    u128::try_from(amount.micro_units()).expect("a paid amount is nonnegative")
}

/// The period's moves between places. The reading counts people where the moves left them.
fn moves(receipts: &MaterialTickReceipts) -> PlaceMoves {
    PlaceMoves::new(&receipts.adjustments).expect("the period's moves")
}

/// One member's people at work and looking for work after the period's moves.
fn closing(moves: &PlaceMoves, row: &StaffingMemberReceipt) -> (u64, u64) {
    moves
        .closing(row)
        .expect("nobody leaves who was not looking")
}

/// Totals of one period's receipts: everyone's, and those of households with a place.
fn assert_conserved(
    live: &MaterialReplaySession<HypergraphStore>,
    receipts: &MaterialTickReceipts,
) {
    let graph = live.graph_session().graph();
    let period = live.completed_tick();
    // A household abroad or in a dependency has no place, so no class of a place carries it.
    let placed: BTreeSet<FinalDemandPrincipalId> = live
        .material()
        .state()
        .final_demand_principals
        .iter()
        .filter(|row| matches!(row.location, EconomicLocation::County(_)))
        .map(|row| row.id)
        .collect();
    let in_place =
        |account: AccountId| matches!(account, AccountId::Household(id) if placed.contains(&id));
    let moves = moves(receipts);
    let wages: u128 = receipts
        .wage_accruals
        .iter()
        .filter(|r| {
            matches!(
                (r.employer, r.payee),
                (AccountId::Site(_), AccountId::Household(_))
            )
        })
        .map(|r| micro_units(r.amount))
        .sum();
    let distributions: u128 = receipts
        .company_distributions
        .iter()
        .filter(|r| matches!(r.beneficiary, AccountId::Household(_)))
        .map(|r| micro_units(r.paid))
        .sum();
    let placed_distributions: u128 = receipts
        .company_distributions
        .iter()
        .filter(|r| in_place(r.beneficiary))
        .map(|r| micro_units(r.paid))
        .sum();
    let transfers: u128 = receipts
        .public_budgets
        .iter()
        .filter(|r| in_place(r.recipient))
        .map(|r| micro_units(r.paid))
        .sum();
    let reserve: u128 = receipts
        .staffing_members
        .iter()
        .map(|r| u128::from(closing(&moves, r).1))
        .sum();
    let placed_reserve: u128 = receipts
        .staffing_members
        .iter()
        .filter(|r| in_place(AccountId::Household(r.member.household_id())))
        .map(|r| u128::from(closing(&moves, r).1))
        .sum();
    let read_wages = total(graph, "WORKFORCE", "workforce/wages", None);
    let read_distributions = total(graph, "OWNERS", "owners/distributions", None);
    let ownership = total(graph, "CLASS", "class/income", Some(4));
    let public = total(graph, "CLASS", "class/income", Some(5));
    let reserve_persons = total(graph, "CLASS", "class/persons", Some(2));
    println!(
        "class reading period {period}: wages {wages} (largest {}), distributions \
         {distributions} (largest {}), transfers {transfers} (largest {}), reserve {reserve} \
         ({placed_reserve} in places)",
        read_wages.1, ownership.1, public.1
    );
    assert!(
        wages > 0 && reserve > 0,
        "the national world pays wages and keeps a reserve"
    );
    assert_eq!(read_wages.0, wages, "period {period}: workforce wages");
    assert_eq!(
        read_distributions.0, distributions,
        "period {period}: owners distributions"
    );
    assert_eq!(
        ownership.0, placed_distributions,
        "period {period}: ownership income"
    );
    assert_eq!(
        public.0, transfers,
        "period {period}: public revenue income"
    );
    assert_eq!(
        reserve_persons.0, placed_reserve,
        "period {period}: reserve persons"
    );
    assert_lumpen(live, receipts);
    assert_wage_selling(live, receipts);
}

/// Every wage of a place stands in one wage-selling relation. Every employed person and hour on the clock stands there
/// too, or with the owners where they work for themselves (ADR425 C2.1).
fn assert_wage_selling(
    live: &MaterialReplaySession<HypergraphStore>,
    receipts: &MaterialTickReceipts,
) {
    let graph = live.graph_session().graph();
    let period = live.completed_tick();
    let placed: BTreeSet<FinalDemandPrincipalId> = live
        .material()
        .state()
        .final_demand_principals
        .iter()
        .filter(|row| matches!(row.location, EconomicLocation::County(_)))
        .map(|row| row.id)
        .collect();
    let in_place =
        |account: AccountId| matches!(account, AccountId::Household(id) if placed.contains(&id));
    let moves = moves(receipts);
    let employed: u128 = receipts
        .staffing_members
        .iter()
        .filter(|r| in_place(AccountId::Household(r.member.household_id())))
        .map(|r| u128::from(closing(&moves, r).0))
        .sum();
    let placed_wages: u128 = receipts
        .wage_accruals
        .iter()
        .filter(|r| matches!(r.employer, AccountId::Site(_)) && in_place(r.payee))
        .map(|r| micro_units(r.amount))
        .sum();
    let attended: u128 = receipts
        .member_labor_use
        .iter()
        .filter(|r| in_place(AccountId::Household(r.payee)))
        .map(|r| u128::from(r.attended_hours))
        .sum();
    println!("class reading period {period}: {attended} hours on the clock in places");
    let wage_selling =
        |field| total(graph, "CLASS", field, Some(0)).0 + total(graph, "CLASS", field, Some(1)).0;
    let owners = |field| total(graph, "CLASS", field, Some(4)).0;
    let for_themselves: u128 = working_for_themselves(receipts, &moves).values().sum();
    assert_eq!(
        owners("class/persons"),
        for_themselves,
        "period {period}: the owners' persons are those who work for themselves"
    );
    assert_eq!(
        wage_selling("class/persons") + for_themselves,
        employed,
        "period {period}: every other employed person of a place is proletarian or labour aristocrat"
    );
    assert_eq!(
        wage_selling("class/income"),
        placed_wages,
        "period {period}: the wage-selling relations carry every wage of a place"
    );
    assert_eq!(
        wage_selling("class/hours") + owners("class/hours"),
        attended,
        "period {period}: the two carry every hour on the clock"
    );
    assert_bribe(live, receipts);
}

/// Each household's persons who work for themselves, or unpaid for their family's business, as the period closed.
fn working_for_themselves(
    receipts: &MaterialTickReceipts,
    moves: &PlaceMoves,
) -> BTreeMap<FinalDemandPrincipalId, u128> {
    let members: BTreeSet<_> = receipts
        .member_labor_use
        .iter()
        .filter(|row| !matches!(row.compensation, LaborCompensation::Wage(_)))
        .map(|row| row.member_id)
        .collect();
    let mut persons = BTreeMap::new();
    for row in &receipts.staffing_members {
        if members.contains(&row.member.member_id()) {
            *persons.entry(row.member.household_id()).or_default() +=
                u128::from(closing(moves, row).0);
        }
    }
    persons
}

/// Each household's persons at work by its line, from its workforce cells: those left out of the transfer, and those
/// who live off it (ADR425). Those who work for themselves are on neither side.
fn at_work_by_line(
    live: &MaterialReplaySession<HypergraphStore>,
    receipts: &MaterialTickReceipts,
) -> BTreeMap<NodeId, [u128; 2]> {
    let graph = live.graph_session().graph();
    let mut persons: BTreeMap<NodeId, [u128; 2]> = BTreeMap::new();
    for hyperedge in graph.hyperedges("WORKFORCE") {
        for member in graph.members_of(hyperedge).expect("the hyperedge exists") {
            if graph.node_type_of(member).expect("the member exists") != "HOUSEHOLD" {
                continue;
            }
            let amount = |field| class_print::membership_amount(graph, hyperedge, member, field);
            let (employed, left_out) = (amount("workforce/employed"), amount("workforce/left-out"));
            let over = employed
                .checked_sub(left_out)
                .expect("no more are left out than work there");
            let row = persons.entry(member).or_default();
            row[0] += left_out;
            row[1] += over;
        }
    }
    let resolver = live.graph_session().stable_resolver();
    let for_themselves = working_for_themselves(receipts, &moves(receipts));
    for home in live.labor().households() {
        let own = for_themselves.get(&home.principal()).copied().unwrap_or(0);
        if own > 0 {
            let StableElementKey::Node { local_name, .. } = home.subject() else {
                panic!("a household is a node");
            };
            let node = resolver
                .node_handle_by_local_name(local_name)
                .expect("the household's node");
            persons.entry(node).or_default()[1] -= own;
        }
    }
    persons
}

/// Each wage-selling membership holds exactly the persons that its household's workforce cells put on that side of
/// the line, the other relations command no hours, and every membership's persons lean one way each. The ten-trade
/// world pays everybody at a workplace its average, so in a period nobody may be under the line; the game's own test
/// asks for people on both sides of it.
fn assert_bribe(live: &MaterialReplaySession<HypergraphStore>, receipts: &MaterialTickReceipts) {
    let graph = live.graph_session().graph();
    let period = live.completed_tick();
    let expected = at_work_by_line(live, receipts);
    let mut read: BTreeMap<NodeId, [u128; 2]> = BTreeMap::new();
    let mut commanded = 0_u128;
    for hyperedge in graph.hyperedges("CLASS") {
        let relation = integer(
            graph
                .hyperedge_attribute(hyperedge, "class/relation")
                .expect("a class hyperedge carries its relation"),
        );
        for member in graph.members_of(hyperedge).expect("the hyperedge exists") {
            let amount = |field| class_print::membership_amount(graph, hyperedge, member, field);
            let persons = amount("class/persons");
            assert_eq!(
                class_orientation::LEANINGS.map(amount).iter().sum::<u128>(),
                persons,
                "period {period}: every person leans one way"
            );
            let hours = amount("class/hours-commanded");
            commanded += hours;
            match usize::try_from(relation) {
                Ok(side @ (0 | 1)) => read.entry(member).or_default()[side] += persons,
                _ => assert_eq!(hours, 0, "period {period}: only pay commands hours"),
            }
        }
    }
    for (member, sides) in &read {
        assert_eq!(
            *sides,
            expected.get(member).copied().unwrap_or_default(),
            "period {period}: the classes hold exactly the persons on each side of the line"
        );
    }
    let sum = |side: usize| read.values().map(|sides| sides[side]).sum::<u128>();
    println!(
        "class reading period {period}: {} proletarians and {} labour aristocrats; hours commanded {commanded}",
        sum(0),
        sum(1)
    );
    assert!(
        sum(0) + sum(1) > 0,
        "period {period}: somebody works for a wage"
    );
}

/// The class-hours frame's length in the register: the frame ends the register, after its length.
fn class_hours_frame_bytes(live: &MaterialReplaySession<HypergraphStore>) -> usize {
    const DOMAIN: &[u8] = b"babylon.material-world-register.class-hours.v2\0";
    let bytes = live.material().canonical_bytes();
    let at = bytes
        .windows(DOMAIN.len())
        .rposition(|window| window == DOMAIN)
        .expect("the register of a class world ends with its class-hours frame");
    let length = u64::from_be_bytes(bytes[at - 8..at].try_into().expect("a length"));
    assert_eq!(
        usize::try_from(length).expect("a length") + at,
        bytes.len(),
        "the class-hours frame is the register's last"
    );
    bytes.len() - at
}

/// Working-age adults beyond each place's labour force, by FIPS: the most its lumpen can be.
fn excluded_by_place(
    live: &MaterialReplaySession<HypergraphStore>,
    receipts: &MaterialTickReceipts,
) -> BTreeMap<u128, u128> {
    let moves = moves(receipts);
    let mut force: BTreeMap<FinalDemandPrincipalId, u64> = BTreeMap::new();
    for row in &receipts.staffing_members {
        let (employed, looking) = closing(&moves, row);
        *force.entry(row.member.household_id()).or_default() += employed + looking;
    }
    let places: BTreeMap<FinalDemandPrincipalId, u128> = live
        .material()
        .state()
        .final_demand_principals
        .iter()
        .filter_map(|row| match row.location {
            EconomicLocation::County(county) => Some((
                row.id,
                county
                    .geoid()
                    .as_str()
                    .parse()
                    .expect("a FIPS code is digits"),
            )),
            _ => None,
        })
        .collect();
    let mut excluded: BTreeMap<u128, u128> = BTreeMap::new();
    for row in &receipts.household_lifecycle {
        if let Some(fips) = places.get(&row.principal_id) {
            let outside = row
                .closing
                .age_18_64
                .saturating_sub(force.get(&row.principal_id).copied().unwrap_or_default());
            *excluded.entry(*fips).or_default() += u128::from(outside);
        }
    }
    excluded
}

/// The `LUMPEN` persons of every place: none in a household of the top tenth, none beyond the
/// place's working-age adults outside work and the job search, and no hours or income.
fn assert_lumpen(live: &MaterialReplaySession<HypergraphStore>, receipts: &MaterialTickReceipts) {
    let graph = live.graph_session().graph();
    let period = live.completed_tick();
    let mut owners = BTreeSet::new();
    for hyperedge in graph.hyperedges("OWNERS") {
        owners.extend(graph.members_of(hyperedge).expect("the hyperedge exists"));
    }
    let excluded = excluded_by_place(live, receipts);
    let (mut total, mut owners_lumpen, mut places_read, mut unbanded) =
        (0_u128, 0_u128, 0_usize, 0_usize);
    for hyperedge in graph.hyperedges("CLASS") {
        let attribute = |field| {
            integer(
                graph
                    .hyperedge_attribute(hyperedge, field)
                    .expect("a class hyperedge carries its relation and place"),
            )
        };
        if attribute("class/relation") != 3 {
            continue;
        }
        places_read += 1;
        let fips = attribute("class/county-fips");
        let banded = attribute("class/banded");
        assert!(banded <= 1, "period {period}: banded is 1 or 0");
        unbanded += usize::from(banded == 0);
        let mut place = 0;
        for member in graph.members_of(hyperedge).expect("the hyperedge exists") {
            let amount = |field| class_print::membership_amount(graph, hyperedge, member, field);
            assert_eq!(
                amount("class/hours") + amount("class/income"),
                0,
                "period {period}: the lumpen have no hours or income"
            );
            let persons = amount("class/persons");
            if owners.contains(&member) {
                owners_lumpen += persons;
            }
            place += persons;
        }
        assert!(
            banded == 1 || place == 0,
            "period {period}: place {fips} is not banded, so it reads no lumpen"
        );
        assert!(
            place <= excluded.get(&fips).copied().unwrap_or_default(),
            "period {period}: place {fips} reads {place} lumpen beyond its excluded adults"
        );
        total += place;
    }
    println!(
        "class reading period {period}: {total} lumpen in {places_read} places, {unbanded} not \
         banded"
    );
    assert!(
        unbanded < places_read,
        "period {period}: most places obey the rule of thirds"
    );
    assert_eq!(
        owners_lumpen, 0,
        "period {period}: no lumpen in the top tenth"
    );
    assert!(
        total > 0,
        "period {period}: the bottom half of the country holds lumpen"
    );
}

/// Each class's own node carries its class's sums of this period, and the fundamental theorem's imperial
/// rent on them: the hours back through wages beyond the hours given, zero when no more came back.
/// Returns the country's imperial rent in hours and how many classes carry any.
fn assert_bodies(live: &MaterialReplaySession<HypergraphStore>) -> (u128, usize) {
    let graph = live.graph_session().graph();
    let mut classes = BTreeMap::new();
    for hyperedge in graph.hyperedges("CLASS") {
        let key = |field| {
            integer(
                graph
                    .hyperedge_attribute(hyperedge, field)
                    .expect("a class names its place and relation"),
            )
        };
        assert!(classes
            .insert((key("class/county-fips"), key("class/relation")), hyperedge)
            .is_none());
    }
    let bodies = graph.nodes("CLASS_BODY");
    assert_eq!(bodies.len(), classes.len(), "one body for each class");
    let (mut rent, mut bribed) = (0_u128, 0_usize);
    for body in bodies {
        let read = |field| integer(graph.node_attribute(body, field).expect("a body amount"));
        let hyperedge = classes[&(read("class-body/county-fips"), read("class-body/relation"))];
        let sum = |field| {
            graph
                .members_of(hyperedge)
                .expect("the class exists")
                .into_iter()
                .map(|member| class_print::membership_amount(graph, hyperedge, member, field))
                .sum::<u128>()
        };
        assert_eq!(read("class-body/persons"), sum("class/persons"));
        assert_eq!(
            read("class-body/hours-commanded"),
            sum("class/hours-commanded")
        );
        // The hours given are the hours on the clock and at home with it.
        let given = read("class-body/hours-given");
        assert!(given >= sum("class/hours"));
        let commanded = read("class-body/hours-commanded");
        let expected = commanded.saturating_sub(given);
        assert_eq!(
            read("class-body/imperial-rent"),
            expected,
            "the fundamental theorem on the class"
        );
        rent += expected;
        bribed += usize::from(expected > 0);
    }
    (rent, bribed)
}

#[test]
fn each_period_reads_its_relations_into_the_class_hypergraph_and_replays() {
    let capture = capture(Setting::On);
    let mut live = session(&capture);
    let (first, first_hash) = advance(&mut live);
    assert_conserved(&live, &first);
    assert_bodies(&live);
    let (second, second_hash) = advance(&mut live);
    assert_conserved(&live, &second);
    assert_bodies(&live);
    drop(live);
    let mut replay = session(&capture);
    assert_eq!(advance(&mut replay).1, first_hash, "period one replays");
    assert_eq!(advance(&mut replay).1, second_hash, "period two replays");
}

#[test]
fn the_shipped_world_keeps_its_first_period_with_the_setting_off() {
    let capture = capture(Setting::Off);
    let mut live = session(&capture);
    let (_, hash) = advance(&mut live);
    assert!(
        live.graph_session().graph().hyperedges("CLASS").is_empty(),
        "the setting is off, so the graph has no class layer"
    );
    assert_eq!(
        babylon_tick::hex(&hash),
        SHIPPED_FIRST_WORLD_HASH,
        "the shipped world's first period moved with the setting off"
    );
}

/// The game a `national-world-classes` campaign founds: the twelve-trade country with the organizer's
/// campaign and the class hypergraph on.
fn capture_class_game() -> CapturedEconomicCatalog {
    let input = economic_catalog::national_class_game_catalog_input()
        .expect("the class game's input parses");
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036));
    CapturedEconomicCatalog::capture_national_campaign(input, campaign)
        .expect("the class game captures")
}

/// The class reading on the game's country: each of its first six periods closes with the
/// setting on, and its class hypergraph conserves that period's receipts as the ten-trade
/// world's does. The same play has its books added up a second time.
///
/// The game founds with the setting on since the ceremony of 2026-12-11 raised the graph and
/// foundation bounds to 128 MiB, and its money stands on the memberships' exact lane.
#[test]
fn the_game_reads_its_relations_into_the_class_hypergraph() {
    let started = Instant::now();
    // The game's capture carries the campaign's organizer, so it founds as a campaign founds it.
    let country = capture_class_game();
    let sites = game_books::sites_of(&country);
    let mut live = country
        .create_foundation(
            ReplaySessionId::try_from("class/game-reading").expect("stable campaign"),
            ReplaySeed::new(319),
        )
        .expect("the class game's foundation")
        .into_session()
        .expect("a typed replay session");
    println!(
        "class game: founded in {} s, class-hours frame {} bytes",
        started.elapsed().as_secs(),
        class_hours_frame_bytes(&live)
    );
    let mut books = GameBooks::open(sites, &live);
    let mut owed = BTreeMap::new();
    for period in 1..=6 {
        let started = Instant::now();
        let (receipts, hash) = advance(&mut live);
        println!(
            "class game: period {period} closed in {} s, world hash {}, class-hours frame {} bytes",
            started.elapsed().as_secs(),
            babylon_tick::hex(&hash),
            class_hours_frame_bytes(&live)
        );
        assert!(
            !live.graph_session().graph().hyperedges("CLASS").is_empty(),
            "period {period}: the game's graph has its class layer"
        );
        assert_conserved(&live, &receipts);
        let (rent, bribed) = assert_bodies(&live);
        assert!(
            bribed > 0,
            "period {period}: in the game some workers live off the transfer"
        );
        let people = |relation| {
            let graph = live.graph_session().graph();
            total(graph, "CLASS", "class/persons", Some(relation)).0
        };
        let (left_out, living_off_it) = (people(0), people(1));
        assert!(
            left_out > 0 && left_out < living_off_it,
            "period {period}: the transfer misses {left_out} people and {living_off_it} live off it"
        );
        println!("class game: period {period} imperial rent {rent} hours on {bribed} classes");
        owed = assert_food_stamps(&live, &receipts, &owed);
        books.read(&live, &receipts);
    }
    books.close();
}

/// ADR404 on the game's own country. This period paid food stamps to the households in `owed` and nobody else.
/// Returns whom the next period owes, reckoned here from what the close left on each household's node.
fn assert_food_stamps(
    live: &MaterialReplaySession<HypergraphStore>,
    receipts: &MaterialTickReceipts,
    owed: &BTreeMap<FinalDemandPrincipalId, u128>,
) -> BTreeMap<FinalDemandPrincipalId, u128> {
    let paid: BTreeMap<_, _> = receipts
        .public_programs
        .iter()
        .filter(|row| row.program.as_str() == "food_stamps")
        .map(|row| {
            assert_eq!(
                row.paid, row.due,
                "the fund has the money in ordinary times"
            );
            (row.recipient, row.due.micro_units())
        })
        .collect();
    let expected: BTreeMap<_, _> = owed
        .iter()
        .map(|(household, dollars)| {
            (
                *household,
                i128::try_from(*dollars).expect("in range") * 1_000_000,
            )
        })
        .collect();
    assert_eq!(paid, expected);
    let CircuitAccounting::Monetary(economy) = &live.material().state().accounting else {
        panic!("the national economy has money");
    };
    let recurring = economy.recurring.as_deref().expect("a recurring economy");
    let cohorts: BTreeMap<_, _> = recurring
        .households
        .iter()
        .map(|cohort| (cohort.principal_id, cohort))
        .collect();
    let graph = live.graph_session().graph();
    let mut next = BTreeMap::new();
    let mut counties = 0;
    let mut covered_persons = 0;
    for household in live.labor().households() {
        let resident = live
            .material()
            .state()
            .final_demand_principals
            .iter()
            .find(|resident| resident.id == household.principal())
            .expect("a household lives somewhere");
        let StableElementKey::Node { local_name, .. } = household.subject() else {
            panic!("a household is a node");
        };
        let node = live
            .graph_session()
            .stable_resolver()
            .node_handle_by_local_name(local_name)
            .expect("the household's node");
        let read = |field| graph.node_attribute(node, field).map_or(0, integer);
        let [persons, homes, needs, food, income, savings, children, jobless] =
            babylon_tick::food_stamps::EVIDENCE.map(read);
        // The graph's counts are the people alive as the next period opens.
        let cohort = cohorts[&household.principal()];
        assert_eq!(
            (persons, homes),
            (u128::from(cohort.persons), u128::from(cohort.households))
        );
        if !matches!(resident.location, EconomicLocation::County(_)) {
            assert_eq!((needs, food, income), (0, 0, 0), "{}", resident.location);
            continue;
        }
        counties += 1;
        assert!(food <= needs && (needs > 0) == (persons > 0));
        let covered = persons.saturating_sub(jobless.saturating_sub(children));
        if savings <= 3_000 * homes && needs > income && covered > 0 {
            // The rule's own arithmetic, in the lane of reals; the close pays whole dollars.
            let lacked = (needs - income).min(food);
            let as_real = |count: u128| -> f64 { count.to_string().parse().expect("a number") };
            let dollars = (as_real(lacked) * (as_real(covered) / as_real(persons))).floor();
            if dollars >= 1.0 {
                next.insert(household.principal(), integer(dollars));
                covered_persons += covered;
            }
        }
    }
    println!(
        "food stamps: {} households of {counties}, {covered_persons} persons covered, are owed {} dollars next",
        next.len(),
        next.values().sum::<u128>()
    );
    assert!(counties > 1_000);
    next
}

/// The periods the class print asks for: `CLASS_PERIODS`, else 13.
fn periods_asked() -> u64 {
    std::env::var("CLASS_PERIODS").map_or(13, |text| {
        text.parse()
            .expect("CLASS_PERIODS is a whole number of periods")
    })
}

/// Close and publish one period, or say why it did not close.
fn try_advance(live: &mut MaterialReplaySession<HypergraphStore>) -> Result<(), String> {
    let session = live.graph_session().session_identity().clone();
    let actions = match (
        live.material().organizer_config(),
        live.material().organizer_state(),
    ) {
        (Some(config), Some(state)) => {
            babylon_practice_contract::organizer_action_batch(config, state, None, session)
                .map_err(|error| format!("the organizer period is refused: {error:?}"))?
        }
        _ => OrderedPracticeActionBatch::empty(session, live.completed_tick() + 1)
            .map_err(|error| format!("the observer period is refused: {error:?}"))?,
    };
    let tick = live
        .prepare_advance(&actions)
        .map_err(|error| format!("the period does not close: {error:?}"))?;
    live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
        Ok::<_, &str>(ReplayCommitDisposition::Committed)
    })
    .map_err(|error| format!("the period does not publish: {error:?}"))?;
    Ok(())
}

fn print_lines(lines: &[String]) {
    for line in lines {
        println!("{line}");
    }
}

/// The class hypergraph of the national world, period by period: the country's six relations,
/// Wayne's and Cook's, and at the last closed period the ten places with the most lumpen. A
/// period that does not close ends the print with its reason.
#[test]
#[ignore = "prints CLASS_PERIODS national periods of the class hypergraph (13 unless set)"]
fn print_the_class_hypergraph_of_each_period() {
    let periods = periods_asked();
    let capture = capture(Setting::On);
    let mut live = session(&capture);
    let named = [(26163, "Wayne"), (17031, "Cook")];
    let mut last = None;
    for period in 1..=periods {
        if let Err(reason) = try_advance(&mut live) {
            println!("CLASS STOP: period {period} did not close: {reason}");
            break;
        }
        let reading = Reading::read(live.graph_session().graph());
        print_lines(&class_print::period_lines(period, &reading, &named));
        last = Some((period, reading));
    }
    let closed = last.as_ref().map_or(0, |(period, _)| *period);
    if let Some((period, reading)) = &last {
        print_lines(&class_print::lumpen_lines(*period, reading, 10));
    }
    println!("CLASS END: {closed} of {periods} periods closed");
}

/// Persons by how they lean, in the country and by relation, from the class hypergraph (ADR425).
fn orientation_lines(period: u64, graph: &HypergraphStore) -> Vec<String> {
    let mut persons = [[0_u128; 4]; 6];
    for hyperedge in graph.hyperedges("CLASS") {
        let relation = usize::try_from(integer(
            graph
                .hyperedge_attribute(hyperedge, "class/relation")
                .expect("a relation"),
        ))
        .expect("a relation index");
        for member in graph.members_of(hyperedge).expect("members") {
            for (sum, field) in persons[relation]
                .iter_mut()
                .zip(class_orientation::LEANINGS)
            {
                *sum += class_print::membership_amount(graph, hyperedge, member, field);
            }
        }
    }
    let row = |name: &str, counts: [u128; 4]| {
        let counts = class_orientation::LEANINGS
            .iter()
            .zip(counts)
            .map(|(field, count)| format!("{}={count}", field.trim_start_matches("class/")))
            .collect::<Vec<_>>()
            .join(" ");
        format!("ORIENT {period} {name} persons {counts}")
    };
    let country = std::array::from_fn(|lean| persons.iter().map(|row| row[lean]).sum());
    std::iter::once(row("country", country))
        .chain(
            class_print::RELATIONS
                .iter()
                .zip(persons)
                .map(|(name, counts)| row(name, counts)),
        )
        .collect()
}

/// The class orientation of the game's country, period by period.
#[test]
#[ignore = "prints CLASS_PERIODS periods of the game's class orientation (13 unless set)"]
fn print_the_class_orientation_of_each_period() {
    let periods = periods_asked();
    let mut live = capture_class_game()
        .create_foundation(
            ReplaySessionId::try_from("class/game-orientation").expect("stable campaign"),
            ReplaySeed::new(319),
        )
        .expect("the class game's foundation")
        .into_session()
        .expect("a typed replay session");
    for period in 1..=periods {
        if let Err(reason) = try_advance(&mut live) {
            println!("ORIENT STOP: period {period} did not close: {reason}");
            break;
        }
        print_lines(&orientation_lines(period, live.graph_session().graph()));
    }
}
