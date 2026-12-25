//! A rule ties together everyone who did the same thing, named by the act on record and never by a
//! list (ADR501 S11, §2.8 `members-where`).
//!
//! Two records are used, because the game may keep an act either way: a tie from a group to the
//! place it struck, stamped with the turn, and the hours a group struck, kept on its membership in
//! a workforce. Everything runs through `babylon_tick::run_once_into`, the entry the CLI driver and
//! the client's engine link call.

use babylon_bsl::causal_contract::{EffectSignature, ShapeVerb};
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::state_hash::CanonicalState;
use babylon_graph::substrate::{Direction, GraphSubstrate, NodeId};
use babylon_tick::TickReport;

const PLANT: NodeId = NodeId(0);
const MILL: NodeId = NodeId(1);
const DEPOT: NodeId = NodeId(2);
const ANA: NodeId = NodeId(3);
const BEN: NodeId = NodeId(4);
const CAL: NodeId = NodeId(5);
const DEE: NodeId = NodeId(6);
const EVE: NodeId = NodeId(7);

/// Three workplaces and five groups. `called` is the number of the place a group walks out of, 0
/// for none, and `ago` is how many turns ago it did: Eve's strike at the plant is an old one.
const WORLD: &str = r"
(scenario workplace/ties-by-act
  (defvocabulary NodeType (WORKPLACE SOCIAL_CLASS))
  (defvocabulary EdgeType (STRUCK))
  (defvocabulary HyperedgeType (STRIKE WORKFORCE))
  (deffield workplace/number int extensive)
  (deffield social-class/called int extensive)
  (deffield social-class/ago int extensive)
  (deffield struck/turn int extensive)
  (deffield strike/turn int extensive)
  (deffield strike/hours int extensive :member NodeType/SOCIAL_CLASS)
  (deffield workforce/struck-hours int extensive :member NodeType/SOCIAL_CLASS)
  (ceiling EdgeType/STRUCK :ceiling 15)
  (ceiling HyperedgeType/STRIKE :ceiling 3 :max-members 5)
  (node plant NodeType/WORKPLACE (workplace/number 1))
  (node mill NodeType/WORKPLACE (workplace/number 2))
  (node depot NodeType/WORKPLACE (workplace/number 3))
  (node ana NodeType/SOCIAL_CLASS (social-class/called 1) (social-class/ago 0))
  (node ben NodeType/SOCIAL_CLASS (social-class/called 2) (social-class/ago 0))
  (node cal NodeType/SOCIAL_CLASS (social-class/called 1) (social-class/ago 0))
  (node dee NodeType/SOCIAL_CLASS (social-class/called 2) (social-class/ago 0))
  (node eve NodeType/SOCIAL_CLASS (social-class/called 1) (social-class/ago 40))
  (hyperedge plant-crew HyperedgeType/WORKFORCE
    (members plant (member NodeType/SOCIAL_CLASS ana (workforce/struck-hours 8))
                   (member NodeType/SOCIAL_CLASS cal (workforce/struck-hours 5))
                   (member NodeType/SOCIAL_CLASS eve (workforce/struck-hours 0))))
  (hyperedge mill-crew HyperedgeType/WORKFORCE
    (members mill (member NodeType/SOCIAL_CLASS ben (workforce/struck-hours 3))
                  (member NodeType/SOCIAL_CLASS dee (workforce/struck-hours 4)))))
";

const ITS: &str = ":material-basis \"a test of ties by act: the groups and their strikes are made \
                   up\" :fuel 4096";

/// Every group that walked out writes its act: which place, and in which turn.
fn walk_out() -> String {
    format!(
        "(rule social-class/a-walk-out :role mechanic :evidence derived {ITS} \
         (bindings (binding called :field social-class/called) (binding ago :field social-class/ago) \
          (binding now :tick)) \
         (when (> called 0)) \
         (effects (for-each (nodes NodeType/WORKPLACE) :as place \
           (guard (= (field-of place workplace/number) called) \
             (add-edge EdgeType/STRUCK self place :strength 1c (struck/turn (- now ago)))))))"
    )
}

const AT_THIS_PLACE: &str = "(neighbors self EdgeType/STRUCK :in NodeType/SOCIAL_CLASS) \
     (= (field-of (edge-between EdgeType/STRUCK it self) struck/turn) now)";

/// A rule that fires once for each workplace, because it reads a workplace's own field.
fn at_each_place(name: &str, effects: &str) -> String {
    format!(
        "(rule social-class/{name} :role mechanic :evidence derived {ITS} \
         (bindings (binding number :field workplace/number) (binding now :tick)) \
         (when (> number 0)) (effects {effects}))"
    )
    .replace("STRUCK_HERE_NOW", AT_THIS_PLACE)
}

/// Whoever struck this place this turn stands in one tie.
const TIE_THEM: &str = "(add-hyperedge HyperedgeType/STRIKE together \
     (members-where NodeType/SOCIAL_CLASS STRUCK_HERE_NOW (strike/hours number)) \
     (strike/turn now))";

fn tie_where_somebody_struck() -> String {
    at_each_place(
        "b-tie",
        &format!("(guard (exists STRUCK_HERE_NOW) {TIE_THEM})"),
    )
}

struct Run {
    graph: HypergraphStore,
    sink: CollectingSink,
    outcome: Result<TickReport, String>,
}

fn run_in(world: &str, rules: &[String]) -> Run {
    let mut graph = HypergraphStore::new();
    let mut sink = CollectingSink::default();
    let outcome = babylon_tick::run_once_into(world, &rules.join("\n"), &mut graph, &mut sink);
    Run {
        graph,
        sink,
        outcome,
    }
}

fn run(rules: &[String]) -> Run {
    let run = run_in(WORLD, rules);
    run.outcome.as_ref().expect("the turn ran");
    run
}

fn refused_in(world: &str, rules: &[String]) -> String {
    let run = run_in(world, rules);
    let refusal = run.outcome.expect_err("the rule must be refused");
    assert_eq!(
        run.graph.state_hash().expect("an empty store hashes"),
        HypergraphStore::new()
            .state_hash()
            .expect("so does a new one"),
        "a refused turn publishes nothing"
    );
    assert!(run.sink.events.is_empty(), "and emits nothing");
    refusal
}

fn refused(rules: &[String]) -> String {
    refused_in(WORLD, rules)
}

/// Who stands in each strike, in the order the ties were made.
fn strikes(run: &Run) -> Vec<Vec<NodeId>> {
    run.graph
        .hyperedges("STRIKE")
        .into_iter()
        .map(|id| run.graph.members_of(id).expect("a standing tie"))
        .collect()
}

/// Two strikes in one turn make two ties. Nobody stands in the other's, nobody who struck in an
/// earlier turn is brought in, and the place where nobody struck makes no tie.
#[test]
fn two_strikes_in_one_turn_never_share_their_people() {
    let run = run(&[walk_out(), tie_where_somebody_struck()]);
    assert_eq!(strikes(&run), [vec![ANA, CAL], vec![BEN, DEE]]);
    let [plant, mill] = run.graph.hyperedges("STRIKE")[..] else {
        panic!("two strikes, two ties");
    };
    let hours = |tie, member| run.graph.membership_attribute(tie, member, "strike/hours");
    assert_eq!((hours(plant, ANA), hours(plant, CAL)), (Ok(1.0), Ok(1.0)));
    assert_eq!((hours(mill, BEN), hours(mill, DEE)), (Ok(2.0), Ok(2.0)));
    assert!(
        run.graph
            .neighbors(PLANT, "STRUCK", Direction::In)
            .expect("the plant is there")
            .contains(&EVE),
        "Eve's old act is still on record, and is not this turn's"
    );
    assert_eq!(
        run.graph.neighbors(DEPOT, "STRUCK", Direction::In),
        Ok(Vec::new()),
        "nobody struck the depot"
    );
}

/// A group with work at both places can walk out of both. It then stands in both ties, and the two
/// strikes are still two.
#[test]
fn a_group_that_struck_twice_stands_in_two_ties() {
    let world = WORLD.replace(
        "(social-class/called 1) (social-class/ago 40)",
        "(social-class/called 0) (social-class/ago 40)",
    );
    let both = format!(
        "(rule social-class/a-walk-out-of-both :role mechanic :evidence derived {ITS} \
         (bindings (binding ago :field social-class/ago) (binding now :tick)) (when (= ago 40)) \
         (effects (for-each (nodes NodeType/WORKPLACE) :as place \
           (guard (< (field-of place workplace/number) 3) \
             (add-edge EdgeType/STRUCK self place :strength 1c (struck/turn now))))))"
    );
    let run = run_in(&world, &[walk_out(), both, tie_where_somebody_struck()]);
    run.outcome.as_ref().expect("the turn ran");
    assert_eq!(strikes(&run), [vec![ANA, CAL, EVE], vec![BEN, DEE, EVE]]);
}

/// The act can stand on a membership: the hours a group struck, in the workforce it belongs to. The
/// workplace is a member of its workforce too, and it is not a group, so it is passed over before
/// anything is asked of it.
#[test]
fn the_act_can_be_read_from_a_workforce_and_the_hours_come_along() {
    let struck = "(> (membership-field-of crew it workforce/struck-hours) 0)";
    let rule = at_each_place(
        "a-tie",
        &format!(
            "(guard (= number 1) (for-each (hyperedges HyperedgeType/WORKFORCE) :as crew \
               (add-hyperedge HyperedgeType/STRIKE together \
                 (members-where NodeType/SOCIAL_CLASS (members-of crew HyperedgeType/WORKFORCE) \
                   {struck} (strike/hours (membership-field-of crew it workforce/struck-hours))) \
                 (strike/turn now))))"
        ),
    );
    let run = run(&[rule]);
    assert_eq!(strikes(&run), [vec![ANA, CAL], vec![BEN, DEE]]);
    let [plant, mill] = run.graph.hyperedges("STRIKE")[..] else {
        panic!("two strikes, two ties");
    };
    let hours = |tie, member| run.graph.membership_attribute(tie, member, "strike/hours");
    assert_eq!((hours(plant, ANA), hours(plant, CAL)), (Ok(8.0), Ok(5.0)));
    assert_eq!((hours(mill, BEN), hours(mill, DEE)), (Ok(3.0), Ok(4.0)));
    assert!(
        strikes(&run)
            .iter()
            .all(|people| !people.contains(&PLANT) && !people.contains(&MILL)),
        "a workplace does not strike"
    );
}

/// A tie nobody belongs to is refused, and the whole turn with it: at the depot nobody struck. A
/// rule that may find nobody asks first.
#[test]
fn a_tie_nobody_belongs_to_is_refused() {
    let refusal = refused(&[walk_out(), at_each_place("b-tie", TIE_THEM)]);
    assert!(refusal.contains("E-EVAL-031"), "{refusal}");
    assert!(refusal.contains("nobody"), "{refusal}");
    // Nobody at all struck this turn: with the question first, no tie and no fault.
    assert_eq!(strikes(&run(&[tie_where_somebody_struck()])), [[]; 0]);
}

/// Naming people by their act and naming them one by one make the same world, to the byte.
#[test]
fn it_is_the_tie_a_list_would_have_made() {
    let one = |effects: &str| {
        run(&[at_each_place(
            "a-tie",
            &format!("(guard (= number 1) {effects})"),
        )])
    };
    let called = "(field-of it social-class/called)";
    let by_act = one(&format!(
        "(add-hyperedge HyperedgeType/STRIKE together (members-where NodeType/SOCIAL_CLASS \
           (nodes NodeType/SOCIAL_CLASS) (= {called} 2) (strike/hours {called})) (strike/turn now))"
    ));
    let pick = |op: &str| {
        format!(
            "(select-{op} (nodes NodeType/SOCIAL_CLASS) (if (= {called} 2) (field-of it \
              social-class/called) 0))"
        )
    };
    // Ben is the first of the two in the world's order; Dee is the other, found as not Ben.
    let ben = pick("max");
    let dee = format!(
        "(select-max (nodes NodeType/SOCIAL_CLASS) (if (and (= {called} 2) (!= it {ben})) 1 0))"
    );
    let by_list = one(&format!(
        "(add-hyperedge HyperedgeType/STRIKE together (members \
           (member NodeType/SOCIAL_CLASS {dee} (strike/hours 2)) \
           (member NodeType/SOCIAL_CLASS {ben} (strike/hours 2))) (strike/turn now))"
    ));
    assert_eq!(strikes(&by_act), [vec![BEN, DEE]]);
    let after = |run: &Run| run.outcome.as_ref().expect("the turn ran").world_after;
    assert_eq!(after(&by_act), after(&by_list));
}

/// It names the shape verb like any made tie, and no pair of members is tied by it.
#[test]
fn one_tie_is_made_and_no_pairs() {
    let run = run(&[walk_out(), tie_where_somebody_struck()]);
    let report = run.outcome.as_ref().expect("the turn ran");
    let made = report
        .audit_receipts
        .iter()
        .filter(|receipt| receipt.effect == EffectSignature::Shape(ShapeVerb::AddHyperedge))
        .count();
    assert_eq!(made, 2);
    assert!(run
        .graph
        .all_edges()
        .iter()
        .all(|(kind, ..)| kind == "STRUCK"));
}

/// What a rule may write is settled when it loads. The tie has to have room for everyone the search
/// could ever find, so a big strike never stops a turn.
#[test]
fn a_malformed_search_does_not_load() {
    let tie = |roster: &str| {
        at_each_place(
            "a-bad",
            &format!("(add-hyperedge HyperedgeType/STRIKE together {roster} (strike/turn now))"),
        )
    };
    let cases = [
        // No act: a search alone names nobody by what they did.
        (
            "(members-where NodeType/SOCIAL_CLASS (nodes NodeType/SOCIAL_CLASS))",
            "E-PARSE-042",
        ),
        // Ties are not members.
        (
            "(members-where NodeType/SOCIAL_CLASS (edges EdgeType/STRUCK) #t (strike/hours 1))",
            "yields no elements",
        ),
        (
            "(members-where EdgeType/STRUCK (nodes NodeType/SOCIAL_CLASS) #t (strike/hours 1))",
            "E-TYPE-011",
        ),
        // What the tie carries for each member is written whole, and only that.
        (
            "(members-where NodeType/SOCIAL_CLASS (nodes NodeType/SOCIAL_CLASS) #t)",
            "E-LOAD-047",
        ),
        (
            "(members-where NodeType/SOCIAL_CLASS (nodes NodeType/SOCIAL_CLASS) #t \
               (strike/hours 1) (workforce/struck-hours 1))",
            "E-TYPE-014",
        ),
        // The one the search is at is only there inside it.
        (
            "(members-where NodeType/SOCIAL_CLASS (neighbors worker EdgeType/STRUCK :in \
               NodeType/SOCIAL_CLASS) :as worker #t (strike/hours 1))",
            "E-TYPE-012",
        ),
    ];
    for (roster, expected) in cases {
        let refusal = refused(&[tie(roster)]);
        assert!(refusal.contains(expected), "{roster}\n  gave: {refusal}");
    }
    let small = WORLD.replace(
        "(ceiling HyperedgeType/STRIKE :ceiling 3 :max-members 5)",
        "(ceiling HyperedgeType/STRIKE :ceiling 3 :max-members 4)",
    );
    let refusal = refused_in(&small, &[walk_out(), tie_where_somebody_struck()]);
    assert!(refusal.contains("E-LOAD-042"), "{refusal}");
    assert!(refusal.contains("up to 5"), "{refusal}");
}

/// The cost proven at load covers the search: run on exactly that much, with everybody out at one
/// place, the turn goes through.
#[test]
fn the_proven_cost_is_enough_when_everybody_strikes() {
    let all_out = WORLD
        .replace("(social-class/called 2)", "(social-class/called 1)")
        .replace("(social-class/ago 40)", "(social-class/ago 0)");
    let with_fuel = |fuel: &str| {
        let tie = tie_where_somebody_struck().replace(":fuel 4096", &format!(":fuel {fuel}"));
        run_in(&all_out, &[walk_out(), tie])
    };
    let refusal = with_fuel("1").outcome.expect_err("one unit is too little");
    assert!(refusal.contains("E-LOAD-040"), "{refusal}");
    let proven = refusal
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|number| number.parse::<u64>().ok())
        .max()
        .expect("the refusal names the cost");
    let run = with_fuel(&proven.to_string());
    run.outcome.as_ref().expect("the proven cost is enough");
    assert_eq!(strikes(&run), [vec![ANA, BEN, CAL, DEE, EVE]]);
}

/// The same turn, twice, is the same world to the byte.
#[test]
fn ties_by_act_replay_exactly() {
    let rules = [walk_out(), tie_where_somebody_struck()];
    let after = |run: Run| run.outcome.expect("the turn ran").world_after;
    assert_eq!(after(run(&rules)), after(run(&rules)));
}
