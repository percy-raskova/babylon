//! The rules of the world abroad (`content/scenarios/national/labour-access.bsl`, ADR392 B1 to B7) on regions whose
//! measures the test writes: when a region breaks away, what tipped it, how a movement grows and loses, and how one
//! that has won helps the others.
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
use babylon_tick::labour_access::{
    AID_HOURS, CAUSE, HOLDER, LIMITED, LIMIT_GRAMS, MEMBERS, MEMBERS_BY_HELP, MOVEMENT_HOURS,
    POLICE_HOURS, REGION, SENT_HOURS,
};
use babylon_tick::material_state::MaterialState;
use babylon_tick::replay_session::ReplayTickSession;
use std::fmt::Write as _;

const STRUCTURE: &str =
    include_str!("../../../../content/scenarios/national/structure-companies-class.bscn");
const RULES: &str = include_str!("../../../../content/scenarios/national/labour-access.bsl");

/// A region of 1,000,000 people that gave 60,000,000 hours, of which wages brought `back` back.
#[derive(Clone, Copy)]
struct Region {
    holder: u64,
    members: u64,
    back: u64,
    /// The hours the government's taxes would hire: 2 in 100 of them are police.
    state_hours: u64,
    /// The police of the period before.
    police: u64,
}

const DRAINED: Region = Region {
    holder: 2,
    members: 0,
    back: 30_000_000,
    state_hours: 10_000_000,
    police: 200_000,
};

struct World(ReplayTickSession<HypergraphStore>, ReplaySessionId);

impl World {
    fn open(name: &str, regions: &[Region]) -> Self {
        Self::with_mod(name, regions, "")
    }

    fn with_mod(name: &str, regions: &[Region], added: &str) -> Self {
        let rules = format!("{RULES}\n{added}");
        let mut scenario = STRUCTURE
            .trim_end()
            .strip_suffix(')')
            .expect("the structure closes")
            .to_owned();
        for (index, region) in regions.iter().enumerate() {
            write!(
                scenario,
                "\n(node r{index} NodeType/REGION (region/code {}) (region/shipped-grams 9) (region/limited 0) \
                 (region/limit-grams 0) (region/profits-stay 0) (region/limited-since 0) (region/persons 1000000) \
                 (region/hours-given 60000000) (region/hours-back {}) (region/state-hours {}) (region/needs-unmet-bps 0) \
                 (region/holder {}) (region/members {}) (region/movement-hours 0) (region/aid-hours 0) (region/members-by-help 0) \
                 (region/police-hours {}) (region/police-hours-before 0) (region/sent-hours 0) \
                 (region/needs-aid 0) (region/cause 0) (region/member-hours 2) (region/recruit-hours 4) \
                 (region/arrest-hours 8) (region/police-bps 200) (region/hours-beyond 0))",
                index + 1,
                region.back,
                region.state_hours,
                region.holder,
                region.members,
                region.police,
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
        Self(session, id)
    }

    fn close(&mut self, period: u64) {
        let actions =
            OrderedPracticeActionBatch::empty(self.1.clone(), period).expect("an empty batch");
        self.0
            .advance(&mut CollectingSink::default(), &actions)
            .expect("the period closes");
    }

    /// One field of each region, in order. The graph holds a whole number as a binary64.
    fn read(&self, field: &str) -> Vec<u64> {
        let graph = self.0.graph();
        graph
            .nodes(REGION)
            .into_iter()
            .map(|node| {
                let value = graph.node_attribute(node, field).expect("the field");
                format!("{value:.0}").parse().expect("a whole number")
            })
            .collect()
    }
}

/// A region breaks away once its movement's hours over the police's pass the part of their hours that its people's
/// wages bring back; its working people hold it from then on, and it sends nothing.
#[test]
fn a_region_breaks_away_once_its_movement_outweighs_going_along() {
    // 200,000 hours of police, and half the hours come back: past 100,000 hours of the movement, 50,000 members, it
    // breaks. A region held by its own owners never does.
    let strong = Region {
        members: 70_000,
        ..DRAINED
    };
    let weak = Region {
        members: 20_000,
        ..DRAINED
    };
    let owners = Region {
        holder: 1,
        members: 70_000,
        ..DRAINED
    };
    let content = Region {
        members: 70_000,
        back: 90_000_000,
        ..DRAINED
    };
    let mut world = World::open("abroad/break", &[strong, weak, owners, content]);
    world.close(1);
    assert_eq!(world.read(HOLDER), [3, 2, 1, 2]);
    assert_eq!(world.read(LIMITED), [1, 0, 0, 0]);
    assert_eq!(world.read(LIMIT_GRAMS), [0; 4]);
    assert_eq!(world.read(CAUSE), [1, 0, 0, 0]);
    assert_eq!(world.read(POLICE_HOURS)[0], 200_000);
}

/// The hours of a movement that has won go in equal parts to those still fighting. They win people over there, and
/// the people they brought can carry a region.
#[test]
fn a_movement_that_has_won_sends_its_hours_to_the_others() {
    let won = Region {
        holder: 3,
        members: 150_000,
        ..DRAINED
    };
    let near = Region {
        members: 10_000,
        ..DRAINED
    };
    let far = Region {
        state_hours: 100_000_000_000,
        ..DRAINED
    };
    let mut world = World::open("abroad/aid", &[won, near, far]);
    let mut period = 0;
    while world.read(HOLDER)[1] == 2 {
        period += 1;
        assert!(period < 10, "the help brings enough people");
        world.close(period);
        assert_eq!(world.read(SENT_HOURS), [300_000, 0, 0]);
        assert_eq!(world.read(AID_HOURS), [0, 150_000, 150_000]);
    }
    assert_eq!(world.read(HOLDER), [3, 3, 2]);
    assert_eq!(
        world.read(CAUSE),
        [0, 2, 0],
        "the revolution abroad carried it"
    );
    world.close(period + 1);
    assert_eq!(
        world.read(AID_HOURS)[2],
        world.read(SENT_HOURS)[0] + world.read(SENT_HOURS)[1],
        "the last one fighting gets all of it"
    );
}

/// Hours sent from abroad face no police: more of them than would break a region leave it held, until the people
/// they win over outweigh its police (the Director, 2026-12-29: "Slow it down").
#[test]
fn hours_sent_from_abroad_do_not_face_the_police() {
    let won = Region {
        holder: 3,
        members: 160_000,
        ..DRAINED
    };
    // 600,000 hours of police and half the hours come back: it breaks past 300,000 hours. 320,000 are sent, which
    // win over 80,000 people at the very most, who give 160,000.
    let empty = Region {
        state_hours: 30_000_000,
        ..DRAINED
    };
    let mut world = World::open("abroad/faces-no-police", &[won, empty]);
    world.close(1);
    assert_eq!(world.read(AID_HOURS), [0, 320_000]);
    assert_eq!(world.read(HOLDER), [3, 2], "the police there still hold it");
    let mut period = 1;
    while world.read(HOLDER)[1] == 2 {
        assert_eq!(world.read(MOVEMENT_HOURS)[1], world.read(MEMBERS)[1] * 2);
        assert!(world.read(MEMBERS)[1] <= 150_000);
        period += 1;
        assert!(period < 60, "the people it won over win in the end");
        world.close(period);
    }
    assert!(world.read(MEMBERS)[1] > 150_000);
    assert_eq!(world.read(CAUSE), [0, 2], "help had brought them all");
}

/// A movement that help from abroad started owes its win to that help, also when the help has stopped by then.
#[test]
fn a_movement_that_help_started_was_carried_by_it() {
    const STOPS: &str = r#"(rule mod-test/help-stops
  :role mechanic
  :evidence designed
  :material-basis "A test mod: the movement that has won sends nothing after the second period."
  :fuel 128
  (anchor :after metabolism)
  (bindings
    (binding period :tick)
    (binding code :field region/code)
    (binding members :field region/members))
  (when (= period 2))
  (effects
    (update-node self region/members (set (if (= code 1) 0 members)))))
"#;
    let won = Region {
        holder: 3,
        members: 50_000,
        ..DRAINED
    };
    // No member of its own, and 500,000 hours of police: past 250,000 hours it breaks away.
    let empty = Region {
        state_hours: 25_000_000,
        ..DRAINED
    };
    let mut world = World::with_mod("abroad/started-by-help", &[won, empty], STOPS);
    let mut period = 0;
    while world.read(HOLDER)[1] == 2 {
        period += 1;
        assert!(period < 60, "the movement wins in the end");
        world.close(period);
        assert_eq!(world.read(MEMBERS_BY_HELP)[1], world.read(MEMBERS)[1]);
        assert_eq!(world.read(AID_HOURS)[1] > 0, period <= 2);
    }
    assert!(period > 2, "it wins with its members' hours alone");
    assert_eq!(
        world.read(CAUSE),
        [0, 2],
        "the revolution abroad carried it"
    );
}

/// Without help from abroad every member is the movement's own.
#[test]
fn a_movement_without_help_counts_every_member_as_its_own() {
    let small = Region {
        members: 10_000,
        state_hours: 32_000_000,
        ..DRAINED
    };
    let mut world = World::open("abroad/its-own", &[small; 12]);
    for period in 1..=6 {
        world.close(period);
        assert_eq!(world.read(MEMBERS_BY_HELP), [0; 12]);
    }
}

/// A government that cannot pay the police it had falls to a movement those would have held.
#[test]
fn a_government_that_cannot_pay_its_police_falls() {
    let broke = Region {
        members: 70_000,
        police: 900_000,
        ..DRAINED
    };
    let mut world = World::open("abroad/instability", &[broke]);
    world.close(1);
    assert_eq!((world.read(HOLDER), world.read(CAUSE)), (vec![3], vec![3]));
}

/// A mod writes the same fields once a period has closed, and the next period's rules start from what it wrote.
#[test]
fn a_mod_moves_a_region_for_the_next_period() {
    const MOD: &str = r#"(rule mod-test/moves-two
  :role mechanic
  :evidence designed
  :material-basis "A test mod: the first region is limited, and the second gets a movement."
  :fuel 128
  (anchor :after metabolism)
  (bindings
    (binding period :tick)
    (binding code :field region/code))
  (when (= period 1))
  (effects
    (update-node self region/limited (set (if (= code 1) 1 0)))
    (update-node self region/limit-grams (set (if (= code 1) 5 0)))
    (update-node self region/members (set (if (= code 2) 400000 0)))))
"#;
    let mut world = World::with_mod("abroad/mod", &[DRAINED; 3], MOD);
    world.close(1);
    assert_eq!(world.read(HOLDER), [2, 2, 2]);
    assert_eq!(world.read(MEMBERS), [0, 400_000, 0]);
    world.close(2);
    assert_eq!(world.read(LIMITED), [1, 1, 0]);
    assert_eq!(world.read(LIMIT_GRAMS), [5, 0, 0]);
    assert_eq!(world.read(HOLDER), [2, 3, 2]);
}

/// A period's organizing wins nobody, what the meetings come to, or twice that; the arrests are the same in each.
/// Another campaign draws otherwise, and the same campaign draws the same.
#[test]
fn a_movement_grows_by_its_meetings_and_loses_to_the_police() {
    let small = Region {
        members: 10_000,
        state_hours: 1_000_000_000,
        ..DRAINED
    };
    let regions = [small; 12];
    let mut world = World::open("abroad/growth", &regions);
    world.close(1);
    let members = world.read(MEMBERS);
    // 20,000 hours meet 5,000 people. Half their hours go to others and 1 in 100 is a member already: 2,450 join.
    // 20,000,000 hours of police make 2,500,000 arrests, over the whole people 1 in 100 of them a member's: 25,000,
    // more than there are.
    assert!(
        members
            .iter()
            .all(|count| [0, 2_450, 4_900].contains(count)),
        "{members:?}"
    );
    let quiet = Region {
        state_hours: 32_000_000,
        ..small
    };
    let regions = [quiet; 12];
    let mut world = World::open("abroad/growth", &regions);
    world.close(1);
    // 640,000 hours of police make 80,000 arrests, 800 of them members'.
    let members = world.read(MEMBERS);
    assert!(
        members
            .iter()
            .all(|count| [9_200, 11_650, 14_100].contains(count)),
        "{members:?}"
    );
    assert!(
        members.iter().any(|count| *count != members[0]),
        "each region draws its own"
    );
    let fielded: Vec<_> = members.iter().map(|count| count * 2).collect();
    assert_eq!(world.read(MOVEMENT_HOURS), fielded);
    let mut again = World::open("abroad/growth", &regions);
    again.close(1);
    assert_eq!(again.read(MEMBERS), members);
    let mut other = World::open("abroad/another-growth", &regions);
    other.close(1);
    assert_ne!(other.read(MEMBERS), members);
}
