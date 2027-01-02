//! The rules of the jails and prisons (`content/scenarios/national/prisons.bsl`, ADR450 and ADR451) on prisons whose
//! measures the test writes: who is held is counted once, how organizing inside grows and is broken up, when the
//! people held rise, and how an uprising ends.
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
use babylon_tick::material_state::MaterialState;
use babylon_tick::prisons::{JAIL, PRISON, STATE_PRISON};
use babylon_tick::replay_session::ReplayTickSession;
use std::fmt::Write as _;

const STRUCTURE: &str =
    include_str!("../../../../content/scenarios/national/structure-companies-class.bscn");
const RULES: &str = include_str!("../../../../content/scenarios/national/prisons.bsl");

/// A prison of 1,200 people and 160 posts, 120 of them filled. Its officers can hold 480 people by force, and still
/// deliver three quarters of what the people held need: past 360 organized, it rises.
#[derive(Clone, Copy)]
struct Prison {
    kind: u64,
    held: u64,
    members: u64,
    families: u64,
    officers: u64,
    /// The part of the first period's public hours still paid for, in 100.
    paid: u64,
    standing: u64,
    since: u64,
    family_hours: u64,
    study_hours: u64,
    leave_bps: u64,
    intake: u64,
    share: (u64, u64),
    /// Of those who come in from outside, the organized, in 10,000.
    organized_bps: u64,
    /// The people out of work, of 500 in the first period.
    street: u64,
    /// How the police go after the street (ADR492).
    policing: u64,
    /// Those held for selling or taking, and the county's people in state prison (ADR493).
    held_street: u64,
    away: u64,
}

const QUIET: Prison = Prison {
    kind: STATE_PRISON,
    held: 1_200,
    members: 0,
    families: 0,
    officers: 120,
    paid: 100,
    standing: 0,
    since: 0,
    family_hours: 0,
    study_hours: 0,
    leave_bps: 0,
    intake: 0,
    share: (0, 0),
    organized_bps: 0,
    street: 500,
    policing: 0,
    held_street: 0,
    away: 0,
};

/// What a period leaves, nothing yet.
const NOTHING_YET: [&str; 29] = [
    "taken",
    "taken-street",
    "leaving",
    "sent",
    "elsewhere",
    "arrived",
    "released",
    "moved",
    "moved-members",
    "in-transit",
    "in-transit-members",
    "rises-from",
    "rose-with",
    "outside-hours",
    "force-hours",
    "freed",
    "dead",
    "deaths",
    "out",
    "lost",
    "state-had",
    "state-out",
    "state-lost",
    "home",
    "home-lost",
    "first-gone",
    "first-back",
    "ended",
    "new-record",
];

struct World(ReplayTickSession<HypergraphStore>, ReplaySessionId);

impl World {
    fn open(name: &str, prisons: &[Prison]) -> Self {
        Self::with_mod(name, prisons, "")
    }

    fn with_mod(name: &str, prisons: &[Prison], added: &str) -> Self {
        let rules = format!("{RULES}\n{added}");
        let mut scenario = STRUCTURE
            .trim_end()
            .strip_suffix(')')
            .expect("the structure closes")
            .to_owned();
        for (index, row) in prisons.iter().enumerate() {
            write!(scenario, "\n(node p{index} NodeType/PRISON").expect("a string");
            for (field, value) in [
                ("code", index as u64 + 1),
                ("kind", row.kind),
                ("county", 26_163),
                ("held", row.held),
                ("members", row.members),
                ("families", row.families),
                ("officers", 0),
                ("posts", 160),
                ("officers-open", row.officers),
                ("held-open", 1_200),
                ("year-dollars", 0),
                ("standing", row.standing),
                ("since", row.since),
                ("held-street", row.held_street),
                ("away", row.away),
                ("first-held", if row.kind == JAIL { row.held } else { 0 }),
                ("first-away", row.away),
                ("public-hours", row.paid),
                ("public-hours-open", 100),
                ("street-hours", row.street),
                ("street-hours-open", 500),
                ("policing", row.policing),
                ("study-hours", row.study_hours),
                ("family-hours", row.family_hours),
                ("intake-open", row.intake),
                ("leave-bps", row.leave_bps),
                ("sent-bps", if row.kind == JAIL { 5_000 } else { 0 }),
                ("elsewhere-bps", if row.kind == JAIL { 70_000 } else { 0 }),
                ("share-from", row.share.0),
                ("share-to", row.share.1),
                ("organized-bps", row.organized_bps),
                ("drug-bps", 2_500),
                ("theft-bps", 2_400),
                ("looking-bps", 2_900),
                ("had-record-bps", 4_300),
                ("month-hours", 160),
                ("visited-bps", 3_100),
                ("death-bps", 226),
                ("post-hours", 160),
                ("member-hours", 2),
                ("rising-hours", 8),
                ("recruit-hours", 4),
                ("search-hours", 8),
                ("search-bps", 2_000),
                ("shift-hours", 8),
                ("control-capacity", 4),
                ("hold-bps", 5_000),
                ("hold-periods", 1),
                ("terms-periods", 13),
            ]
            .into_iter()
            .chain(NOTHING_YET.map(|field| (field, 0)))
            {
                write!(scenario, " (prison/{field} {value})").expect("a string");
            }
            scenario.push(')');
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

    /// One field of each prison, in order. The graph holds a whole number as a binary64.
    fn read(&self, field: &str) -> Vec<u64> {
        let graph = self.0.graph();
        graph
            .nodes(PRISON)
            .into_iter()
            .map(|node| {
                let value = graph
                    .node_attribute(node, &format!("prison/{field}"))
                    .expect("the field");
                format!("{value:.0}").parse().expect("a whole number")
            })
            .collect()
    }

    fn sum(&self, field: &str) -> u64 {
        self.read(field).iter().sum()
    }
}

/// People go from the street to jail, on to prison or home, and home from prison. Nobody is lost and nobody is
/// counted twice, whatever the shares leave over.
#[test]
fn everyone_held_is_counted_once_as_they_move() {
    let jail = Prison {
        kind: JAIL,
        held: 1_481,
        leave_bps: 1_033,
        intake: 153,
        officers: 160,
        ..QUIET
    };
    let prison = |from, to| Prison {
        leave_bps: 207,
        share: (from, to),
        ..QUIET
    };
    let mut world = World::open(
        "prison/doors",
        &[
            jail,
            prison(0, 3_333),
            prison(3_333, 6_667),
            prison(6_667, 10_000),
        ],
    );
    for period in 1..=30 {
        let before = world.sum("held") + world.sum("moved");
        world.close(period);
        let came = world.sum("taken") + world.sum("elsewhere");
        let left = world.sum("released") + world.sum("freed");
        assert_eq!(
            world.sum("held") + world.sum("moved"),
            before + came - left,
            "period {period}"
        );
    }
    assert_eq!(world.read("taken"), [153, 0, 0, 0]);
    // The jail lets go 153 of 1,481 a period: half go on to prison, and the other courts send seven for each of them.
    assert!((70..=80).contains(&world.read("sent")[0]));
    assert!(world.read("held")[1..].iter().all(|held| *held > 1_200));
}

/// A few of those who come in from outside are organized, so organizing that was broken up starts again.
#[test]
fn organizing_starts_again_with_those_who_come_in() {
    let organized_bps = 200;
    let jail = Prison {
        kind: JAIL,
        held: 1_481,
        leave_bps: 1_033,
        intake: 153,
        organized_bps,
        ..QUIET
    };
    let prison = Prison {
        share: (0, 10_000),
        organized_bps,
        ..QUIET
    };
    let mut world = World::open("prison/embers", &[jail, prison]);
    world.close(1);
    let came = world.sum("sent") + world.sum("elsewhere");
    assert_eq!(world.read("arrived"), [0, came]);
    // One in fifty of the 153 taken in, and of those the courts sent on, before the period's organizing.
    let members = world.read("members");
    assert!((1..=9).contains(&members[0]), "{members:?}");
    assert!(members[1] >= came / 100, "{members:?} of {came}");
}

/// Fewer hours of public work paid for leave fewer officers and fewer arrests.
#[test]
fn less_public_money_leaves_fewer_officers_and_fewer_arrests() {
    let jail = Prison {
        kind: JAIL,
        intake: 100,
        paid: 80,
        ..QUIET
    };
    let mut world = World::open("prison/cuts", &[jail]);
    world.close(1);
    assert_eq!(world.read("officers"), [96]);
    assert_eq!(world.read("taken"), [80]);
}

/// The part of the people arrested for selling or taking follows the hours put into the street; the rest does not.
#[test]
fn arrests_rise_and_fall_with_the_street_for_its_part_alone() {
    for (street, taken) in [(0, 51), (500, 100), (1_500, 198)] {
        let jail = Prison {
            kind: JAIL,
            intake: 100,
            street,
            ..QUIET
        };
        let mut world = World::open("prison/street", &[jail]);
        world.close(1);
        assert_eq!(world.read("taken"), [taken], "{street} hours");
    }
}

/// The policy the county votes in says whom the police still jail (ADR492): sweeps as at the opening, only the people
/// who take where they answer reported thefts, and nobody of the street where there is no jail for it.
#[test]
fn the_countys_policy_says_which_of_the_street_goes_to_jail() {
    for (policing, taken, street) in [(0, 100, 49), (1, 100, 49), (2, 75, 24), (3, 51, 0)] {
        let jail = Prison {
            kind: JAIL,
            intake: 100,
            policing,
            ..QUIET
        };
        let mut world = World::open("prison/policing", &[jail]);
        world.close(1);
        assert_eq!(world.read("taken"), [taken], "policy {policing}");
        assert_eq!(world.read("taken-street"), [street], "policy {policing}");
    }
}

/// The people held rise once the organized among them, over those the officers can hold by force, pass the part of
/// what they need that serving time quietly still gives them. Where every post is filled that part is all of it, so
/// more have to be organized than the officers can hold by force.
#[test]
fn a_prison_rises_once_rising_carries_more_through_than_serving_time() {
    let organized = |members| Prison { members, ..QUIET };
    let staffed = |members, study_hours| Prison {
        members,
        study_hours,
        officers: 160,
        ..QUIET
    };
    let cut = Prison {
        members: 200,
        paid: 70,
        ..QUIET
    };
    let mut world = World::open(
        "prison/rise",
        &[
            organized(500),
            organized(200),
            staffed(600, 0),
            cut,
            staffed(1_000, 8_000),
        ],
    );
    world.close(1);
    assert_eq!(
        world.read("standing"),
        [1, 0, 0, 1, 1],
        "{:?}",
        world.read("members")
    );
    assert_eq!(world.read("since"), [1, 0, 0, 1, 1]);
    assert_eq!(world.read("deaths"), [0; 5]);
    // 160 officers can hold 640 people by force.
    assert_eq!(world.read("rises-from")[2..], [641, 177, 641]);
    assert!(world.read("rose-with")[0] > 360);
}

/// Where people outside keep a line to those inside, they wait until half are organized and can hold the prison. Where
/// nobody does, they rise as soon as rising carries more through.
#[test]
fn a_line_to_the_outside_lets_people_wait_until_they_can_hold_the_prison() {
    let alone = Prison {
        members: 500,
        ..QUIET
    };
    let in_touch = Prison {
        study_hours: 8,
        ..alone
    };
    let through_families = Prison {
        family_hours: 8,
        ..alone
    };
    let ready = Prison {
        members: 1_100,
        ..in_touch
    };
    let mut world = World::open("prison/rise", &[alone, in_touch, through_families, ready]);
    world.close(1);
    assert_eq!(world.read("standing"), [1, 0, 0, 1]);
    assert_eq!(world.read("rises-from"), [361, 600, 600, 600]);
}

/// The people a county has in jail and in prison are its own stock (ADR493): everyone taken joins it, everyone who comes
/// home leaves it, and in the end as large a part of them goes home as of everyone the State holds.
#[test]
fn a_countys_people_away_are_counted_until_they_come_home() {
    let jail = Prison {
        kind: JAIL,
        held: 1_480,
        held_street: 725,
        away: 300,
        leave_bps: 1_033,
        intake: 153,
        officers: 160,
        ..QUIET
    };
    let prison = Prison {
        held: 2_400,
        leave_bps: 1_000,
        share: (0, 10_000),
        ..QUIET
    };
    let mut world = World::open("prison/away", &[jail, prison]);
    let mut records = 0;
    for period in 1..=20 {
        let before = world.read("held")[0] + world.read("away")[0];
        let first = world.read("first-held")[0] + world.read("first-away")[0];
        world.close(period);
        let one = |field| world.read(field)[0];
        assert_eq!(
            one("held") + one("away"),
            before + one("taken") - one("home") - one("home-lost"),
            "period {period}"
        );
        assert!(one("home") > one("released"), "some come home from prison");
        assert_eq!(
            one("first-held") + one("first-away"),
            first - one("first-gone") - one("first-back"),
            "those of the opening leave once"
        );
        assert!(one("first-held") <= one("held") && one("first-away") <= one("away"));
        assert!(one("held-street") <= one("held"));
        // 57 of every 100 home from a term begun in play are new to a record, whatever the periods' own rounding (ADR495).
        records += one("new-record");
        assert_eq!(records, one("ended") * 57 / 100);
        assert!(
            one("ended") <= one("home") * period,
            "only people who came home"
        );
    }
    assert!(records > 0, "somebody came home from a term begun in play");
    assert_eq!(world.read("home-lost"), [0, 0]);
    // 49 in 100 of those taken are taken for the street, so about that part of the jail stays theirs.
    let part = world.read("held-street")[0] * 100 / world.read("held")[0];
    assert!((46..=50).contains(&part), "{part}");
}

/// Fewer than half organized cannot hold the prison: the State retakes it in the next period, people die, and those
/// who were organized are moved, which carries what they know to the other prisons.
#[test]
fn a_prison_that_cannot_be_held_is_retaken() {
    // 168 organized win 144 or 288 over in a period of holding the prison: still fewer than half.
    let few = Prison {
        members: 168,
        standing: 1,
        share: (0, 1_000),
        ..QUIET
    };
    let other = Prison {
        share: (1_000, 10_000),
        ..QUIET
    };
    let mut world = World::open("prison/retaken", &[few, other]);
    world.close(1);
    assert_eq!(world.read("standing")[0], 3);
    let dead = world.read("deaths")[0];
    let moved = world.read("moved")[0];
    assert!((3..=13).contains(&dead), "{dead}");
    assert_eq!(world.read("lost"), [dead, 0]);
    assert_eq!(world.read("held")[0], 1_200 - dead - moved);
    assert_eq!(world.read("members")[0], 0);
    world.close(2);
    assert_eq!(world.sum("held") + world.sum("deaths"), 2_400);
    assert_eq!(world.sum("lost"), 0, "they are dead once");
    assert_eq!(world.sum("moved"), 0);
    let arrived = world.read("arrived");
    assert_eq!(arrived, [moved / 10, moved - moved / 10]);
    assert!(world.read("members")[1] > 0, "they carry it with them");
}

/// A jail or a prison that its people hold takes nobody in. Those bound for it wait on the way and are shared out in the
/// next period, and everyone is still counted once.
#[test]
fn a_prison_its_people_hold_takes_nobody_in() {
    let jail = Prison {
        kind: JAIL,
        held: 1_481,
        leave_bps: 1_033,
        intake: 153,
        ..QUIET
    };
    let held_by_its_people = Prison {
        members: 900,
        standing: 1,
        share: (0, 5_000),
        ..QUIET
    };
    let open = Prison {
        share: (5_000, 10_000),
        ..QUIET
    };
    let risen_jail = Prison {
        standing: 1,
        members: 900,
        ..jail
    };
    let mut world = World::open("prison/shut", &[jail, held_by_its_people, open, risen_jail]);
    world.close(1);
    assert_eq!(world.read("standing")[1], 1);
    assert_eq!(world.read("arrived")[1], 0);
    assert_eq!(world.read("held")[1], 1_200);
    let waiting = world.read("moved")[1];
    assert!(waiting > 0 && waiting.abs_diff(world.read("arrived")[2]) <= 1);
    assert_eq!(world.read("taken"), [153, 0, 0, 0]);
    let total = |world: &World| world.sum("held") + world.sum("moved") + world.sum("deaths");
    let before = total(&world);
    world.close(2);
    let came = world.sum("taken") + world.sum("elsewhere");
    assert_eq!(
        total(&world),
        before + came - world.sum("released") - world.sum("freed")
    );
}

/// Half organized hold the prison. With enough families outside the State settles, and lets people go until its
/// officers can serve the rest; without them it retakes the prison a period later.
#[test]
fn winning_also_takes_support_outside() {
    let held = Prison {
        members: 700,
        standing: 1,
        ..QUIET
    };
    let backed = Prison {
        families: 372,
        ..held
    };
    let mut world = World::open("prison/ending", &[held, backed]);
    world.close(1);
    assert_eq!(world.read("standing"), [1, 2]);
    // 120 officers of 160 posts serve 900 of 1,200.
    assert_eq!(world.read("held"), [1_200, 900]);
    assert_eq!(world.read("freed"), [0, 300]);
    let (outside, force) = (world.read("outside-hours"), world.read("force-hours"));
    assert!(
        outside[0] < force[0] && outside[1] > force[1],
        "{outside:?} {force:?}"
    );
    assert_eq!(world.sum("deaths"), 0);
    world.close(2);
    assert_eq!(world.read("standing"), [3, 2]);
    assert!(world.read("deaths")[0] >= 15);
}

/// The hours the organization sends win people over inside and families outside; the officers' searches break up what
/// they find. Families cannot be more than those who still visit.
#[test]
fn hours_from_outside_carry_the_organizing_inside() {
    let alone = Prison {
        members: 60,
        ..QUIET
    };
    let helped = Prison {
        study_hours: 400,
        family_hours: 200,
        ..alone
    };
    let pairs: Vec<_> = (0..12).map(|index| [alone, helped][index % 2]).collect();
    let mut world = World::open("prison/study", &pairs);
    world.close(1);
    let members = world.read("members");
    // 3,840 hours of searches find one of the 60 for each 8, over the whole prison: 24. The 60 win 28 of the others.
    for (index, count) in members.iter().enumerate() {
        let expected = if index % 2 == 0 {
            [36, 64, 92]
        } else {
            [36, 159, 282]
        };
        assert!(expected.contains(count), "{members:?}");
    }
    assert_eq!(world.read("families")[1], 50);
    let mut again = World::open("prison/study", &pairs);
    again.close(1);
    assert_eq!(again.read("members"), members);
    for period in 2..=20 {
        world.close(period);
    }
    assert!(world.read("families").iter().all(|count| *count <= 372));
}

/// A mod writes the same fields once a period has closed, and the next period's rules start from what it wrote.
#[test]
fn a_mod_organizes_a_prison() {
    const MOD: &str = r#"(rule mod-test/inside
  :role mechanic
  :evidence designed
  :material-basis "A test mod: after period 1 most of the first prison is organized."
  :fuel 64
  (anchor :after metabolism)
  (bindings
    (binding period :tick)
    (binding code :field prison/code))
  (when (and (= period 1) (= code 1)))
  (effects
    (update-node self prison/members (set 1000))))
"#;
    let mut world = World::with_mod("prison/mod", &[QUIET; 2], MOD);
    world.close(1);
    assert_eq!(world.read("standing"), [0, 0]);
    world.close(2);
    assert_eq!(world.read("standing"), [1, 0]);
}

/// A late change to the public hours paid for, using the two pairs of Michigan averages from
/// #1448 (tenths of a million, with 42 million at opening). This tests the prison rules given
/// those hours. It does not exercise the supplier search that produced the averages.
/// Each pair puts the eight nearest suppliers first, the longer reach second.
#[test]
fn the_hours_paid_for_at_the_fiftieth_close_set_the_next_shifts_and_rising_thresholds() {
    const MOD: &str = r#"(rule mod-test/late-hours
  :role mechanic
  :evidence designed
  :material-basis "After 50 full shifts the same number organize at four places, and the offices can pay for different hours."
  :fuel 128
  (anchor :after metabolism)
  (bindings
    (binding period :tick)
    (binding code :field prison/code))
  (when (= period 50))
  (effects
    (update-node self prison/members (set 250))
    (update-node self prison/public-hours-open (set 420))
    (update-node self prison/public-hours
      (set (if (= code 1) 323 (if (= code 2) 384 (if (= code 3) 332 386)))))))
"#;
    let mut world = World::with_mod("prison/late-hours", &[QUIET; 4], MOD);
    for period in 1..=50 {
        world.close(period);
        assert_eq!(world.read("officers"), [120; 4]);
        assert_eq!(world.read("standing"), [0; 4]);
    }
    assert_eq!(world.read("members"), [250; 4]);
    assert_eq!(world.read("public-hours"), [323, 384, 332, 386]);
    // Each place gets its own organizing draw. At each rising, compare the number
    // actually organized there with BOTH thresholds in its pair.
    for (period, since) in [(51, [0, 0, 51, 0]), (52, [52, 0, 51, 0])] {
        world.close(period);
        assert_eq!(world.read("officers"), [92, 109, 94, 110]);
        let threshold = world.read("rises-from");
        assert_eq!(threshold, [212, 298, 221, 303]);
        assert_eq!(world.read("since"), since);
        assert_eq!(
            world.read("standing"),
            since.map(|start| u64::from(start > 0))
        );
        let place = if period == 51 { 2 } else { 0 };
        let organized = world.read("rose-with")[place];
        assert!((threshold[place]..threshold[place + 1]).contains(&organized));
    }
}
