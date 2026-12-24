//! Who starves (ADR393): `content/scenarios/national/hunger.bsl` on household accounts whose food the test sets, over
//! the periods. In the game each close leaves that figure and buries the dead; here the food stays as it was set, and
//! so do the million persons, so every count is of a million of the living.
#[allow(
    dead_code,
    reason = "the tick integration reuses only the checked loader"
)]
#[path = "../../babylon-persistence/src/michigan_dynamic_hex_foundation.rs"]
mod michigan_dynamic_hex_foundation;

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_bsl::{canonical_ast, rule_pipeline};
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::content_digest::ContentDigest;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_kernel::tick_content_hash::RefDigest;
use babylon_practice_contract::OrderedPracticeActionBatch;
use babylon_tick::hunger::{FOOD_SHORT, FOOD_SPREAD, STARVED};
use babylon_tick::material_state::MaterialState;
use babylon_tick::replay_session::ReplayTickSession;
use std::fmt::Write as _;

const STRUCTURE: &str =
    include_str!("../../../../content/scenarios/national/structure-companies-class.bscn");
/// It declares the `floor` that hunger rounds with.
const CLASS_THEORY: &str = include_str!("../../../../content/scenarios/national/class-theory.bsl");
const HUNGER: &str = include_str!("../../../../content/scenarios/national/hunger.bsl");
const RANKS: usize = 16;
const PERSONS: u64 = 1_000_000;

struct World(ReplayTickSession<HypergraphStore>, ReplaySessionId, u64);

impl World {
    /// One household account a row, each with these fields beside its million persons.
    fn open(name: &str, households: &[&str]) -> Self {
        let rules = format!("{CLASS_THEORY}\n{HUNGER}");
        let mut scenario = STRUCTURE
            .trim_end()
            .strip_suffix(')')
            .expect("the structure closes")
            .to_owned();
        for (index, fields) in households.iter().enumerate() {
            write!(
                scenario,
                "\n(node h{index} NodeType/HOUSEHOLD (household/living-persons {PERSONS}) {fields})"
            )
            .expect("a string takes every write");
        }
        scenario.push(')');
        let id = ReplaySessionId::try_from(name).expect("a stable name");
        let forms = rule_pipeline::split_content(&rules)
            .expect("the rules split")
            .1
            .into_iter()
            .map(|rule| rule.form)
            .collect::<Vec<_>>();
        let foundation = michigan_dynamic_hex_foundation::michigan_dynamic_hex_foundation()
            .expect("the governed foundation decodes");
        let session = ReplayTickSession::new(
            &scenario,
            None,
            &rules,
            HypergraphStore::default(),
            id.clone(),
            ReplaySeed::new(319),
            ContentDigest {
                defines_hash: [0x2d; 32],
                rules_hash: canonical_ast::rules_hash_of(&forms).expect("the rules hash"),
            },
            RefDigest::from_bytes(foundation.reference_bundle_digest()),
            MaterialState::try_new(foundation).expect("the material state"),
        )
        .expect("the rules are admitted");
        Self(session, id, 0)
    }

    /// Close one period, and return how many of each account starved in it.
    fn close(&mut self) -> Vec<u64> {
        self.2 += 1;
        let actions =
            OrderedPracticeActionBatch::empty(self.1.clone(), self.2).expect("an empty batch");
        self.0
            .advance(&mut CollectingSink::default(), &actions)
            .expect("the period closes");
        self.read(STARVED)
            .into_iter()
            .map(|starved| starved.map_or(0, whole))
            .collect()
    }

    /// The dead of each account over the periods, and in the last of them.
    fn close_many(&mut self, periods: usize) -> Vec<Vec<u64>> {
        (0..periods).map(|_| self.close()).collect()
    }

    /// One field of each account, where it carries it.
    fn read(&self, field: &str) -> Vec<Option<f64>> {
        let graph = self.0.graph();
        graph
            .nodes("HOUSEHOLD")
            .into_iter()
            .map(|node| graph.node_attribute(node, field).ok())
            .collect()
    }
}

/// The graph holds a whole number as a binary64.
fn whole(value: f64) -> u64 {
    format!("{value:.0}").parse().expect("a whole number")
}

/// One account's dead, period by period.
fn of(account: usize, periods: &[Vec<u64>]) -> Vec<u64> {
    periods.iter().map(|dead| dead[account]).collect()
}

/// With no food at all nobody lasts longer than the ten hunger strikers did: one in ten is gone after two periods,
/// 56 days, and everyone after three, 84 days. How the class shares nothing makes no difference.
#[test]
fn with_no_food_a_body_lasts_as_long_as_the_strikers_did() {
    let none = format!("({FOOD_SHORT} 10000)");
    let uneven = format!("({FOOD_SHORT} 10000) ({FOOD_SPREAD} 2650)");
    let mut world = World::open("hunger/none", &[&none, &uneven]);
    let dead = world.close_many(3);
    assert_eq!(of(0, &dead), [0, PERSONS / 10, PERSONS]);
    assert_eq!(of(1, &dead), of(0, &dead));
}

/// At half its food a class loses few in a year where it shares nearly evenly and more where it doesn't, and in both
/// more as it goes on. At three quarters it loses nobody.
#[test]
fn the_poorest_die_first_and_more_of_them_as_hunger_lasts() {
    let half = format!("({FOOD_SHORT} 5000)");
    let uneven = format!("({FOOD_SHORT} 5000) ({FOOD_SPREAD} 1580)");
    let most = format!("({FOOD_SHORT} 2500)");
    let mut world = World::open("hunger/half", &[&half, &uneven, &most]);
    let dead = world.close_many(13);
    let year = |account| of(account, &dead).iter().sum::<u64>();
    assert_eq!((year(0), year(1), year(2)), (550, 50_935, 0));
    let uneven = of(1, &dead);
    assert_eq!(uneven[..3], [0, 0, 0], "a body lasts for weeks");
    assert!(uneven[..6].iter().sum::<u64>() < uneven[6..].iter().sum::<u64>());
    // The poorest rank has run down furthest, and the ranks after it less and less.
    let days = (1..=RANKS)
        .map(|rank| world.read(&format!("household/hunger-days-{rank:02}"))[1].expect("days"))
        .collect::<Vec<_>>();
    assert!(days.windows(2).all(|pair| pair[0] >= pair[1]), "{days:?}");
    assert!(days[0] > 72.9 && days[RANKS - 1] < 0.1, "{days:?}");
}

/// Where the poorest get little of it, some die though there is food enough for everyone, and the rest never do.
#[test]
fn some_die_where_there_is_enough_for_everyone() {
    let uneven = format!("({FOOD_SHORT} 0) ({FOOD_SPREAD} 2650)");
    let mut world = World::open("hunger/enough", &[&uneven, ""]);
    let dead = world.close_many(39);
    let years = of(0, &dead);
    let year = |at: usize| years[13 * at..13 * (at + 1)].iter().sum::<u64>();
    assert_eq!([year(0), year(1), year(2)], [240, 460, 640]);
    assert_eq!(of(1, &dead).iter().sum::<u64>(), 0);
    assert_eq!(world.read(STARVED)[1], None, "it never went that hungry");
    assert_eq!(world.read("household/hunger-days-01")[1], None);
}

/// Food gives the days back, and the living are ranked anew once all of them are.
#[test]
fn food_gives_the_days_back() {
    let ranks = |days: u64, left: u64| {
        (1..=RANKS).fold(String::new(), |mut fields, rank| {
            write!(
                fields,
                "(household/hunger-days-{rank:02} {days}) (household/hunger-left-{rank:02} {left}) "
            )
            .expect("a string takes every write");
            fields
        })
    };
    let (tired, spent) = (ranks(20, 10), ranks(60, 7));
    let mut world = World::open("hunger/fed", &[&tired, &spent]);
    let read = |world: &World, name: &str| {
        let ranks = world.read(&format!("household/hunger-{name}-08"));
        [ranks[0].expect("a rank"), ranks[1].expect("a rank")].map(whole)
    };
    assert_eq!(world.close(), [0, 0]);
    assert_eq!(
        (read(&world, "days"), read(&world, "left")),
        ([0, 40], [10, 7])
    );
    let dead = world.close_many(3);
    assert_eq!(dead.concat().iter().sum::<u64>(), 0);
    assert_eq!(
        (read(&world, "days"), read(&world, "left")),
        ([0, 0], [10, 10])
    );
}

/// The close buries them, so the next period must not count them again.
#[test]
fn the_dead_are_buried_once() {
    let buried = format!("({STARVED} 400)");
    let mut world = World::open("hunger/buried", &[&buried]);
    assert_eq!(world.close(), [0]);
}
