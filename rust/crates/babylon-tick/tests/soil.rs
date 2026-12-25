//! The soil rule (`content/scenarios/national/soil.bsl`, ADR440) on places whose harvests the test writes: a line
//! under which soil holds, a lower plateau over it, the slow forming that is all that brings a loss back, and what
//! thin soil costs in hours.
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
use babylon_tick::farmland::{
    ACRES_KEPT, COMMON_FOOD, HOURS_FACTOR, LAND, SOIL, TONS_KEPT, TONS_LOST, TONS_LOST_FOR_OTHERS,
    WELLS,
};
use babylon_tick::material_state::MaterialState;
use babylon_tick::replay_session::ReplayTickSession;
use std::fmt::Write as _;

const STRUCTURE: &str =
    include_str!("../../../../content/scenarios/national/structure-companies-class.bscn");
const RULES: &str = include_str!("../../../../content/scenarios/national/soil.bsl");

/// A place of 1,300,000 acres where 5 tons of soil form on an acre in a year, far more than on any real one, so that a
/// period shows.
#[derive(Clone, Copy)]
struct Place {
    /// What the opening's work wears against what forms, in millionths.
    wear: u64,
    soil: u64,
    /// The last harvest, against 100 at the opening.
    batches: u64,
    /// Of 1,000 units of food, those that crossed the border.
    sent: u64,
    /// The hours members gave to common land there, against 3,620 hours of farm work at the opening.
    tended: u64,
    /// The water left in its wells; what the opening's work pumps and what comes back in a period, in billionths; and
    /// the basis points of the harvest that go with all of it.
    wells: [u64; 4],
}

const ONE: u64 = 1_000_000_000;
/// Land worked at just what forms.
const EVEN: Place = Place {
    wear: 1_000_000,
    soil: ONE,
    batches: 100,
    sent: 0,
    tended: 0,
    wells: [ONE, 0, 0, 0],
};

struct World(ReplayTickSession<HypergraphStore>, ReplaySessionId);

impl World {
    fn open(name: &str, places: &[Place]) -> Self {
        // The game declares the rounding once, for every rule of its roster.
        let rules = format!("(intrinsic floor :params (real) :returns int :cost 5)\n{RULES}");
        let mut scenario = STRUCTURE
            .trim_end()
            .strip_suffix(')')
            .expect("the structure closes")
            .to_owned();
        for (index, place) in places.iter().enumerate() {
            let [wells, pumped, refill, loss] = place.wells;
            write!(
                scenario,
                "\n(node l{index} NodeType/LAND (land/code {index}) (land/acres 1300000) (land/open-wear {}) \
                 (land/formed-pounds 10000) (land/farm-share-bps 3620) (land/pace 4000000) \
                 (land/yield-loss-bps 681) (land/soil {}) (land/hours-factor 1000000000) (land/tons-lost 0) \
                 (land/tons-lost-for-others 0) (land/open-batches 100) (land/batches {}) (land/made 1000) \
                 (land/sent-abroad {}) (land/open-hours 10000) (land/hand-yield 92142) (land/common-hours {}) \
                 (land/common-food 0) (land/tons-kept 0) (land/acres-kept 0) (land/wells {wells}) \
                 (land/wells-pumped {pumped}) (land/wells-refill {refill}) (land/wells-loss-bps {loss}))",
                place.wear, place.soil, place.batches, place.sent, place.tended,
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

    /// One field of each place, in order. The graph holds a whole number as a binary64.
    fn read(&self, field: &str) -> Vec<u64> {
        let graph = self.0.graph();
        graph
            .nodes(LAND)
            .into_iter()
            .map(|node| {
                let value = graph.node_attribute(node, field).expect("the field");
                format!("{value:.0}").parse().expect("a whole number")
            })
            .collect()
    }
}

/// Nobody draws the line: soil worked at what forms stands, under it stands too, and over it falls.
#[test]
fn soil_holds_up_to_what_forms_and_falls_over_it() {
    let mut world = World::open(
        "soil/line",
        &[
            Place { batches: 0, ..EVEN },
            Place {
                batches: 50,
                ..EVEN
            },
            EVEN,
            Place {
                batches: 150,
                ..EVEN
            },
            Place {
                wear: 1_500_000,
                ..EVEN
            },
        ],
    );
    world.close(1);
    // Half as hard again wears 6 thousandths in a period and 4 come back.
    assert_eq!(world.read(SOIL), [ONE, ONE, ONE, 998_000_000, 998_000_000]);
    let factor = world.read(HOURS_FACTOR);
    assert_eq!(
        factor[..3],
        [ONE; 3],
        "whole soil takes the opening's hours"
    );
    // The harvest is 0.0681 of the two thousandths lower: 0.638 + 0.362 / 0.9998638.
    assert_eq!(factor[3], 1_000_049_311);
}

/// Worked over the line for ever, soil does not go to nothing: it settles where thin soil loses no more than comes
/// back, one over the wear of the whole. That is lower ground and no recovery.
#[test]
fn soil_worked_too_hard_settles_lower_and_stays_there() {
    let twice = Place {
        wear: 2_000_000,
        ..EVEN
    };
    let settled = Place {
        soil: ONE / 2,
        ..twice
    };
    let below = Place {
        soil: ONE / 4,
        ..twice
    };
    let mut world = World::open("soil/plateau", &[twice, settled, below]);
    let mut last = world.read(SOIL);
    for period in 1..=40 {
        world.close(period);
        let soil = world.read(SOIL);
        assert!(soil[0] < last[0], "still falling");
        assert_eq!(soil[1], ONE / 2, "settled");
        assert!(soil[2] > last[2], "land worn past it gains");
        last = soil;
    }
}

/// Rest gives back what forms in the period and no more, however much is gone, and never past the opening's.
#[test]
fn only_what_forms_comes_back() {
    let resting = |soil| Place {
        soil,
        batches: 0,
        ..EVEN
    };
    let mut world = World::open(
        "soil/rest",
        &[resting(0), resting(ONE / 2), resting(ONE - 1), resting(ONE)],
    );
    world.close(1);
    assert_eq!(world.read(SOIL), [4_000_000, 504_000_000, ONE, ONE]);
}

/// With half the soil gone the harvest is 3.4% lower, and only the farm's part of the hours grows for it.
#[test]
fn thin_soil_costs_the_farm_s_part_of_the_hours() {
    let bare = Place {
        soil: ONE / 2,
        wear: 2_000_000,
        ..EVEN
    };
    let gone = Place {
        soil: 0,
        wear: 0,
        ..EVEN
    };
    let mut world = World::open("soil/hours", &[bare, gone]);
    world.close(1);
    let factor = world.read(HOURS_FACTOR);
    // 0.638 + 0.362 / 0.96595, and with only the period's own soil 0.638 + 0.362 / 0.9321724.
    assert_eq!(factor, [1_012_760_598, 1_026_340_182]);
    assert!(factor[1] <= babylon_material_circuit::MAX_HOURS_FACTOR_PPB);
}

/// 1,300,000 acres on which 5 tons a year each form, worked at that, lose 500,000 tons in a thirteenth of it, and the food sent away
/// carries its part of them.
#[test]
fn the_tons_lost_are_counted_and_the_part_that_fed_others() {
    let mut world = World::open(
        "soil/tons",
        &[
            Place { sent: 250, ..EVEN },
            Place {
                batches: 200,
                ..EVEN
            },
            Place {
                batches: 0,
                sent: 40,
                ..EVEN
            },
        ],
    );
    world.close(1);
    assert_eq!(world.read(TONS_LOST), [500_000, 1_000_000, 0]);
    assert_eq!(world.read(TONS_LOST_FOR_OTHERS), [125_000, 0, 0]);
}

/// An hour on common land saves what an hour of the opening's farm work wears: as many hours as the farms took save all
/// of it, half as many save half, and more than that make no soil (ADR441).
#[test]
fn members_save_soil_by_the_hours_they_give_and_make_none() {
    let worked = Place {
        wear: 2_000_000,
        soil: 800_000_000,
        ..EVEN
    };
    let tended = |tended| Place { tended, ..worked };
    let mut world = World::open(
        "soil/tended",
        &[worked, tended(1_810), tended(3_620), tended(36_200)],
    );
    world.close(1);
    // Work takes 6,400,000 and 4,000,000 form.
    assert_eq!(
        world.read(SOIL),
        [797_600_000, 800_800_000, 804_000_000, 804_000_000]
    );
    assert_eq!(world.read(TONS_KEPT), [0, 500_000, 1_000_000, 1_000_000]);
    // Half the farms' hours save the wear of half the land.
    assert_eq!(world.read(ACRES_KEPT), [0, 650_000, 1_300_000, 1_300_000]);
}

/// What an hour by hand grows, less of it on worn soil, in whole units of food.
#[test]
fn common_land_grows_food_by_the_hour_and_less_on_worn_soil() {
    let tended = |soil, tended| Place {
        soil,
        tended,
        ..EVEN
    };
    let mut world = World::open(
        "soil/common-food",
        &[
            tended(ONE, 3_620),
            tended(800_000_000, 3_620),
            tended(ONE, 10),
            tended(ONE, 0),
        ],
    );
    world.close(1);
    assert_eq!(world.read(COMMON_FOOD), [333, 329, 0, 0]);
}

/// Water falls by what the farms pump over what comes back, by how hard they work, and rises again where they rest:
/// never past the opening's, nor under nothing (ADR511).
#[test]
fn wells_fall_by_what_is_pumped_over_what_comes_back() {
    let pumped = |wells, batches| Place {
        batches,
        wells: [wells, 3_000_000, 1_000_000, 2_500],
        ..EVEN
    };
    let mut world = World::open(
        "soil/wells",
        &[
            pumped(ONE, 100),
            pumped(ONE, 200),
            pumped(ONE / 2, 0),
            pumped(ONE, 0),
            pumped(1_500_000, 100),
            EVEN,
        ],
    );
    world.close(1);
    assert_eq!(
        world.read(WELLS),
        [998_000_000, 995_000_000, 501_000_000, ONE, 0, ONE]
    );
}

/// With half the water gone, half of the harvest that grew on it is gone too, and only the farm's part of the hours
/// grows for it. What members grow by hand doesn't stand on the farms' wells.
#[test]
fn a_harvest_loses_what_its_wells_carried() {
    let half = Place {
        tended: 3_620,
        wells: [ONE / 2, 0, 0, 2_500],
        ..EVEN
    };
    let mut world = World::open(
        "soil/dry",
        &[
            half,
            Place {
                wells: [0, 0, 0, 2_500],
                ..EVEN
            },
        ],
    );
    world.close(1);
    // 0.638 + 0.362 / 0.875, and 0.638 + 0.362 / 0.75.
    assert_eq!(world.read(HOURS_FACTOR), [1_051_714_285, 1_120_666_666]);
    assert_eq!(world.read(COMMON_FOOD), [333, 0]);
}
