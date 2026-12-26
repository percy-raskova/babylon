//! Isolated check of the ADR393 rule from #1381 at 679839122. Food access
//! is an input to this test. Employment and national supply are separate.
//! #1381's fixed-population comparison is only a control. For the late loss
//! and recovery, take deaths out before the next round. Carry every rank field.
use crate::tick_runner::{prepare_rules, run_prepared_tick, PreparedRules};
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_kernel::replay::ReplaySessionId;

const RULE: &str = include_str!("../tests/fixtures/hunger.bsl");
const FIELDS: &str = "(defvocabulary NodeType (HOUSEHOLD))
  (deffield household/living-persons int extensive)
  (deffield household/food-short-bps int intensive)
  (deffield household/food-spread-bps int intensive)
  (deffield household/starved int extensive)
  (deffield household/hunger-days-01 real intensive)
  (deffield household/hunger-days-02 real intensive)
  (deffield household/hunger-days-03 real intensive)
  (deffield household/hunger-days-04 real intensive)
  (deffield household/hunger-days-05 real intensive)
  (deffield household/hunger-days-06 real intensive)
  (deffield household/hunger-days-07 real intensive)
  (deffield household/hunger-days-08 real intensive)
  (deffield household/hunger-days-09 real intensive)
  (deffield household/hunger-days-10 real intensive)
  (deffield household/hunger-days-11 real intensive)
  (deffield household/hunger-days-12 real intensive)
  (deffield household/hunger-days-13 real intensive)
  (deffield household/hunger-days-14 real intensive)
  (deffield household/hunger-days-15 real intensive)
  (deffield household/hunger-days-16 real intensive)
  (deffield household/hunger-left-01 int intensive)
  (deffield household/hunger-left-02 int intensive)
  (deffield household/hunger-left-03 int intensive)
  (deffield household/hunger-left-04 int intensive)
  (deffield household/hunger-left-05 int intensive)
  (deffield household/hunger-left-06 int intensive)
  (deffield household/hunger-left-07 int intensive)
  (deffield household/hunger-left-08 int intensive)
  (deffield household/hunger-left-09 int intensive)
  (deffield household/hunger-left-10 int intensive)
  (deffield household/hunger-left-11 int intensive)
  (deffield household/hunger-left-12 int intensive)
  (deffield household/hunger-left-13 int intensive)
  (deffield household/hunger-left-14 int intensive)
  (deffield household/hunger-left-15 int intensive)
  (deffield household/hunger-left-16 int intensive)";
const POP: u64 = 1_000_000;

struct Memory {
    graph: HypergraphStore,
    rules: PreparedRules,
    session: ReplaySessionId,
    tick: i64,
}

impl Memory {
    fn new(spread: u16) -> Self {
        let world = format!("(scenario vitality/late-shortage {FIELDS} (node home NodeType/HOUSEHOLD (household/living-persons {POP}) (household/food-short-bps 0) (household/food-spread-bps {spread})))");
        let mut graph = HypergraphStore::new();
        let rules = prepare_rules(&world, None, RULE, &mut graph).expect("the food rule loads");
        Self {
            graph,
            rules,
            session: ReplaySessionId::try_from("vitality/late-shortage").expect("stable session"),
            tick: 0,
        }
    }

    fn step(&mut self, population: u64, short: u16) -> u64 {
        let persons = f64::from(u32::try_from(population).expect("population fits the fixture"));
        self.graph
            .update_node(NodeId(0), "household/living-persons", persons)
            .expect("record survivors");
        self.graph
            .update_node(NodeId(0), "household/food-short-bps", f64::from(short))
            .expect("record food access");
        self.tick += 1;
        run_prepared_tick(
            &self.rules,
            &mut self.graph,
            &mut CollectingSink::default(),
            &self.session,
            self.tick,
        )
        .expect("the food rule runs");
        let dead = self
            .graph
            .node_attribute(NodeId(0), "household/starved")
            .unwrap_or_default();
        format!("{dead:.0}")
            .parse()
            .expect("whole nonnegative count")
    }
}

#[test]
fn matches_the_existing_fixed_population_control() {
    for (short, spread, expected) in [(5000, 800, 550), (5000, 1580, 50_935), (2500, 800, 0)] {
        let mut memory = Memory::new(spread);
        let deaths: u64 = (1..=13).map(|_| memory.step(POP, short)).sum();
        assert_eq!(deaths, expected, "{short} {spread}");
    }
}

#[test]
fn a_shortage_that_begins_after_turn_43_is_counted_and_can_end() {
    let run = |end: u16| {
        let mut memory = Memory::new(1580);
        let mut alive = POP;
        let mut losses = Vec::new();
        for t in 1..=80 {
            let short = if (44..=end).contains(&t) { 5000 } else { 0 };
            let dead = memory.step(alive, short);
            alive = alive.checked_sub(dead).expect("no more deaths than living");
            losses.push(dead);
        }
        assert_eq!(alive + losses.iter().sum::<u64>(), POP);
        losses
    };
    let control = run(43);
    let restored = run(49);
    let sustained = run(80);
    for r in [&control, &restored, &sustained] {
        let first = r.iter().position(|x| *x > 0).map(|i| i + 1);
        println!(
            "first={first:?}, total={}, after p49={}",
            r.iter().sum::<u64>(),
            r[49..].iter().sum::<u64>()
        );
        assert_eq!(r[..43].iter().sum::<u64>(), 0);
    }
    assert_eq!(control.iter().sum::<u64>(), 0);
    assert_eq!(
        restored.iter().position(|loss| *loss > 0),
        Some(46),
        "the first loss is on turn 47"
    );
    assert_eq!(restored.iter().sum::<u64>(), 870);
    assert_eq!(restored[..49], sustained[..49]);
    assert_eq!(restored[49..].iter().sum::<u64>(), 0);
    assert_eq!(sustained.iter().sum::<u64>(), 204_000);
}
