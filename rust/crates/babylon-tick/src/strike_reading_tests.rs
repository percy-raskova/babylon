//! The strikes on the graph against the books they are read from (PER-210): the hours withheld are given turn by
//! turn, and what the graph holds after each is set against a second reading of the same receipts, made here in
//! the plainest way.

use super::{
    EndNames, HoursByHome, StrikeBooks, StrikeEnd, StrikeReading, StrikeReadingError, StrikeRoom,
    BEGAN, END, HELPED, HOURS, STRIKE_END, STRIKE_TYPE, THROUGH, TURNS, TURNS_OUT,
};
use crate::material_staffing::{
    HouseholdNodeBinding, StaffingComposition, StaffingEffectContext, StaffingMemberNodeBinding,
    StaffingNodeBinding,
};
use babylon_bsl::manifest::Manifest;
use babylon_bsl::scenario;
use babylon_bsl::typecheck::TypeEnv;
use babylon_bsl::types::EnumRegistry;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::{StableElementKey, StableElementResolver};
use babylon_graph::substrate::{GraphSubstrate, HyperedgeId, NodeId};
use babylon_material_circuit::{
    FinalDemandPrincipalId, ProcessId, SiteId, StaffingMemberBinding, StaffingMemberId,
    StaffingPolicy, StaffingPoolBinding, StaffingPoolId, StaffingWorkSource, UnitId,
    WithheldReceipt,
};
use std::collections::{BTreeMap, BTreeSet};

const SCOPE: &str = "fixture/strikes";
const PLACES: [&str; 3] = ["plant", "mill", "depot"];
const HOMES: [&str; 4] = ["home-a", "home-b", "home-c", "home-d"];

const DECLARATIONS: &str = "(defvocabulary NodeType (BUSINESS HOUSEHOLD))
     (defvocabulary HyperedgeType (WORKFORCE STRIKE))
     (manifest growth (ceiling HyperedgeType/STRIKE :ceiling 40 :max-members 5))
     (defenum StrikeEnd (STANDING WON CALLED_OFF WENT_BACK))
     (deffield strike/began int extensive)
     (deffield strike/called int extensive)
     (deffield strike/turns int extensive)
     (deffield strike/end enum StrikeEnd)
     (deffield strike/hours int extensive :member NodeType/HOUSEHOLD)
     (deffield strike/turns-out int extensive :member NodeType/HOUSEHOLD)
     (deffield strike/helped int extensive :member NodeType/HOUSEHOLD)
     (deffield strike/through int extensive :member NodeType/HOUSEHOLD)";

fn site(place: usize) -> SiteId {
    SiteId::from_bytes([u8::try_from(place + 1).expect("a small fixture"); 32])
}

fn principal(home: usize) -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([u8::try_from(home + 1).expect("a small fixture"); 32])
}

fn node_key(name: &str) -> StableElementKey {
    StableElementKey::Node {
        scenario: SCOPE.to_owned(),
        local_name: name.to_owned(),
    }
}

fn composition() -> StaffingComposition {
    let workplaces = PLACES
        .iter()
        .enumerate()
        .map(|(index, place)| {
            let number = u8::try_from(index + 1).expect("a small fixture");
            let pool = StaffingPoolBinding::try_new(
                StaffingPoolId::from_bytes([number; 32]),
                site(index),
                UnitId::from_bytes([9; 32]),
                1,
                StaffingPolicy::one_period(160).expect("the fixture policy is admitted"),
                vec![StaffingWorkSource::Production(ProcessId::from_bytes(
                    [number; 32],
                ))],
            )
            .expect("the fixture pool is admitted");
            let member = StaffingMemberBinding::try_new(
                StaffingMemberId::from_bytes([number; 32]),
                principal(0),
                "county:26163".parse().expect("the fixture county parses"),
                1,
            )
            .expect("the fixture member is admitted");
            let cell =
                StaffingMemberNodeBinding::try_new(node_key(&format!("{place}-cell")), member)
                    .expect("the fixture cell is admitted");
            StaffingNodeBinding::try_new(node_key(place), pool, vec![cell])
                .expect("the fixture workplace is admitted")
        })
        .collect();
    StaffingComposition::try_new(workplaces)
        .expect("the fixture composition is admitted")
        .with_households(
            HOMES
                .iter()
                .enumerate()
                .map(|(index, home)| {
                    HouseholdNodeBinding::try_new(principal(index), node_key(home))
                        .expect("the fixture household is admitted")
                })
                .collect(),
        )
        .expect("the fixture households are admitted")
}

struct World {
    graph: HypergraphStore,
    types: TypeEnv,
    enums: EnumRegistry,
    resolver: StableElementResolver,
    ceilings: Manifest,
    composition: StaffingComposition,
    /// When the strike that stands at each place was first called.
    called: [Option<u64>; PLACES.len()],
    /// The hours each group worked at each place in the turn, and gave to contacts there in the turn before.
    worked: [HoursByHome; PLACES.len()],
    helped: [HoursByHome; PLACES.len()],
}

/// What a strike's tie says, by names: the workplace, the first turn, the turns, the end, and each group's hours
/// and turns.
type Told = (usize, u64, u64, &'static str, BTreeMap<usize, (u64, u64)>);

impl World {
    fn of(declarations: &str) -> Self {
        let source = format!(
            "(scenario {SCOPE} {declarations}
               (node plant NodeType/BUSINESS) (node mill NodeType/BUSINESS)
               (node depot NodeType/BUSINESS)
               (node home-a NodeType/HOUSEHOLD) (node home-b NodeType/HOUSEHOLD)
               (node home-c NodeType/HOUSEHOLD) (node home-d NodeType/HOUSEHOLD)
               (hyperedge crew HyperedgeType/WORKFORCE (members plant home-a home-b home-c)))"
        );
        let mut graph = HypergraphStore::new();
        let loaded =
            scenario::load_scenario(&source, &mut graph).expect("the authored scenario compiles");
        let resolver = StableElementResolver::seal(
            &graph,
            &loaded.id,
            &loaded.node_content_ids,
            &loaded.hyperedge_content_ids,
        )
        .expect("the fixture seals");
        Self {
            graph,
            types: TypeEnv {
                membership_fields: loaded.membership_fields,
                fields: loaded.fields,
                exemptions: &[],
            },
            enums: loaded.enums,
            resolver,
            ceilings: loaded.room,
            composition: composition(),
            called: [None; PLACES.len()],
            worked: Default::default(),
            helped: Default::default(),
        }
    }

    fn new() -> Self {
        Self::of(DECLARATIONS)
    }

    fn room(&self) -> Option<StrikeRoom> {
        StrikeRoom::declared(&self.ceilings)
    }

    /// Read one turn: `(place, home, hours)` for each receipt, and how each place's strike ended, if it did.
    fn turn(
        &mut self,
        period: u64,
        withheld: &[(usize, usize, u64)],
        ended: &dyn Fn(usize) -> StrikeEnd,
    ) -> Result<StrikeReading, StrikeReadingError> {
        let withheld: Vec<_> = withheld
            .iter()
            .map(|(place, home, hours)| WithheldReceipt {
                period,
                member_id: StaffingMemberId::from_bytes([1; 32]),
                site_id: site(*place),
                payee: principal(*home),
                rolls_hours: 100,
                withheld_hours: *hours,
            })
            .collect();
        self.read(period, &withheld, ended)
    }

    fn read(
        &mut self,
        period: u64,
        withheld: &[WithheldReceipt],
        ended: &dyn Fn(usize) -> StrikeEnd,
    ) -> Result<StrikeReading, StrikeReadingError> {
        let place_of = |id: SiteId| {
            (0..PLACES.len())
                .find(|place| site(*place) == id)
                .expect("a fixture workplace")
        };
        let room = self.room();
        super::apply_strike_reading(
            &mut self.graph,
            StaffingEffectContext {
                types: &self.types,
                enums: &self.enums,
                resolver: &self.resolver,
            },
            &self.composition,
            room,
            StrikeBooks {
                period,
                withheld,
                ended: &|id| ended(place_of(id)),
                called: &|id| self.called[place_of(id)],
                worked: &|id| self.worked[place_of(id)].clone(),
                helped: &|id| self.helped[place_of(id)].clone(),
            },
        )
    }

    fn node(&self, name: &str) -> NodeId {
        self.resolver
            .node_handle_by_local_name(name)
            .expect("the fixture names its nodes")
    }

    /// Each group's hours at the strike of `place`: withheld, given in help, and worked through it.
    fn stood_at(&self, place: usize) -> BTreeMap<usize, (u64, u64, u64)> {
        let at = |id: &HyperedgeId| {
            let members = self.graph.members_of(*id).expect("a standing tie");
            members.contains(&self.node(PLACES[place]))
        };
        let strike = self.graph.hyperedges("STRIKE").into_iter().find(at);
        let strike = strike.expect("a strike stands there");
        let read = |home: &str, field| {
            let value = self
                .graph
                .membership_attribute(strike, self.node(home), field);
            value.map(|value| super::whole(value, "hours").expect("whole hours"))
        };
        (0..HOMES.len())
            .filter_map(|home| {
                let name = HOMES[home];
                let part = (
                    read(name, HOURS).ok()?,
                    read(name, HELPED).ok()?,
                    read(name, THROUGH).ok()?,
                );
                Some((home, part))
            })
            .collect()
    }

    fn strikes(&self) -> Vec<Told> {
        let names = self.enums.resolve(STRIKE_END).expect("the ends are named");
        let count = |value: f64| super::whole(value, "a count").expect("a whole count");
        let mut told: Vec<Told> = self
            .graph
            .hyperedges("STRIKE")
            .into_iter()
            .map(|id| {
                let members = self.graph.members_of(id).expect("a standing tie");
                let on_tie = |field| {
                    count(
                        self.graph
                            .hyperedge_attribute(id, field)
                            .expect("a strike carries its fields"),
                    )
                };
                let places: Vec<_> = (0..PLACES.len())
                    .filter(|place| members.contains(&self.node(PLACES[*place])))
                    .collect();
                let [place] = places[..] else {
                    panic!("one workplace to a strike: {places:?}");
                };
                let parts = (0..HOMES.len())
                    .filter(|home| members.contains(&self.node(HOMES[*home])))
                    .map(|home| {
                        let on_member = |field| {
                            count(
                                self.graph
                                    .membership_attribute(id, self.node(HOMES[home]), field)
                                    .expect("a group carries its part"),
                            )
                        };
                        (home, (on_member(HOURS), on_member(TURNS_OUT)))
                    })
                    .collect();
                let end = u32::try_from(on_tie(END)).expect("a small number");
                let end = self.enums.member(names, end).expect("a declared end");
                let end = StrikeEnd::ALL
                    .into_iter()
                    .map(StrikeEnd::member)
                    .find(|name| *name == end)
                    .expect("one of the four");
                (place, on_tie(BEGAN), on_tie(TURNS), end, parts)
            })
            .collect();
        told.sort();
        told
    }
}

fn went_back(_: usize) -> StrikeEnd {
    StrikeEnd::WentBack
}

fn parts<const N: usize>(rows: [(usize, (u64, u64)); N]) -> BTreeMap<usize, (u64, u64)> {
    rows.into()
}

/// Paid employer and donor have the same identities as the plant and home-a.
/// Pass through the stored withholding receipts unchanged. The separate
/// hours off the job must not be read as hours on strike.
#[test]
fn only_the_remaining_crew_is_on_strike_after_the_fund_keeps_one_cadre() {
    let receipts = crate::material_world::cadre_strike_tests::one_paid();
    let mut world = World::new();
    world
        .read(2, &receipts.withheld, &went_back)
        .expect("the strike reads");
    assert_eq!(
        world.strikes(),
        [(0, 2, 1, "STANDING", parts([(0, (320, 1))]))],
        "the two workers withhold their own hours"
    );
}

#[test]
fn a_strike_is_one_tie_that_says_who_where_how_long_and_how_it_ended() {
    let mut world = World::new();
    // home-a is paid through two jobs at the plant: its hours are summed.
    let first = world
        .turn(5, &[(0, 0, 8), (0, 0, 3), (0, 1, 4)], &went_back)
        .expect("the turn reads");
    assert_eq!(
        world.strikes(),
        [(0, 5, 1, "STANDING", parts([(0, (11, 1)), (1, (4, 1))]))]
    );
    let (receipts, shape) = first.into_parts();
    assert!(!receipts.is_empty(), "the tie made is on the audit record");
    let shape = shape.expect("the tie changed the graph");
    assert_eq!(shape.hyperedges.len(), 1);
    // home-b works again; home-a stays out alone. The same tie, a turn longer.
    let second = world
        .turn(6, &[(0, 0, 11)], &went_back)
        .expect("the turn reads");
    assert_eq!(
        world.strikes(),
        [(0, 5, 2, "STANDING", parts([(0, (22, 2)), (1, (4, 1))]))]
    );
    assert!(second.into_parts().1.is_none(), "nobody new, so no new tie");
    world
        .turn(7, &[], &|_| StrikeEnd::Won)
        .expect("the turn reads");
    let over = [(0, 5, 2, "WON", parts([(0, (22, 2)), (1, (4, 1))]))];
    assert_eq!(world.strikes(), over);
    let quiet = world.turn(8, &[], &went_back).expect("the turn reads");
    assert_eq!(quiet.writes(), [], "what is over is not written again");
    assert_eq!(world.strikes(), over);
}

/// Every workplace of a strike that spread says when the whole of it was first called (ADR506), so its ties are read as
/// one act, also where the first workplace has won since. Where nobody called it, a walkout is an act of its own.
#[test]
fn the_ties_of_a_strike_that_spread_say_when_it_was_first_called() {
    let mut world = World::new();
    world.called = [Some(4), Some(4), None];
    world
        .turn(5, &[(0, 0, 8)], &went_back)
        .expect("the turn reads");
    world
        .turn(6, &[(1, 1, 4), (2, 2, 3)], &|_| StrikeEnd::Won)
        .expect("the turn reads");
    let called: Vec<_> = world
        .graph
        .hyperedges("STRIKE")
        .into_iter()
        .map(|id| {
            let strike = super::read_strike(
                &world.graph,
                &EndNames::read(&world.enums).expect("the ends"),
                id,
            )
            .expect("a strike");
            (strike.began, strike.called)
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    assert_eq!(called, [(5, 4), (6, 4), (6, 6)]);
}

/// The tie of a strike holds everybody who was there, on either side: who withheld hours, who came to help from
/// elsewhere, and who worked through it. Help is read a turn late, and none of it is lost when the strike ends.
#[test]
fn a_strike_keeps_who_worked_through_it_and_who_came_to_help() {
    let mut world = World::new();
    let hours = |rows: &[(usize, u64)]| -> HoursByHome {
        rows.iter()
            .map(|(home, hours)| (principal(*home), *hours))
            .collect()
    };
    world.worked = [hours(&[(0, 40), (1, 300)]), hours(&[(2, 900)]), hours(&[])];
    world.turn(1, &[(0, 0, 100)], &went_back).expect("reads");
    assert_eq!(
        world.stood_at(0),
        [(0, (100, 0, 40)), (1, (0, 0, 300))].into(),
        "nobody of the mill, where no strike stands"
    );
    world.helped[0] = hours(&[(3, 6), (0, 2)]);
    world.turn(2, &[(0, 0, 60)], &went_back).expect("reads");
    assert_eq!(
        world.stood_at(0),
        [(0, (160, 2, 80)), (1, (0, 0, 600)), (3, (0, 6, 0)),].into()
    );
    world.helped[0] = hours(&[(2, 5), (3, 1)]);
    world
        .turn(3, &[], &|_| StrikeEnd::CalledOff)
        .expect("reads");
    assert_eq!(
        world.stood_at(0),
        [
            (0, (160, 2, 80)),
            (1, (0, 0, 600)),
            (2, (0, 5, 0)),
            (3, (0, 7, 0)),
        ]
        .into(),
        "nobody works through a strike that is over"
    );
    let told = world.strikes();
    assert_eq!((told[0].2, told[0].3), (2, "CALLED_OFF"));
    world.turn(4, &[], &went_back).expect("reads");
    assert_eq!(world.stood_at(0)[&3], (0, 7, 0), "and gets no help");
}

#[test]
fn a_group_that_comes_out_later_joins_the_same_strike() {
    let mut world = World::new();
    world
        .turn(1, &[(1, 0, 5)], &went_back)
        .expect("the turn reads");
    let joined = world
        .turn(2, &[(1, 0, 5), (1, 2, 7)], &went_back)
        .expect("the turn reads");
    assert!(
        joined.into_parts().1.is_some(),
        "a tie's members never change"
    );
    assert_eq!(
        world.strikes(),
        [(1, 1, 2, "STANDING", parts([(0, (10, 2)), (2, (7, 1))]))],
        "one strike still, and what the first group did in it is kept"
    );
}

#[test]
fn each_end_is_written_by_its_own_name() {
    for (end, name) in [
        (StrikeEnd::Won, "WON"),
        (StrikeEnd::CalledOff, "CALLED_OFF"),
        (StrikeEnd::WentBack, "WENT_BACK"),
    ] {
        let mut world = World::new();
        world
            .turn(1, &[(0, 0, 5)], &went_back)
            .expect("the turn reads");
        world.turn(2, &[], &|_| end).expect("the turn reads");
        assert_eq!(
            world.strikes(),
            [(0, 1, 1, name, parts([(0, (5, 1))]))],
            "{end:?}"
        );
    }
}

#[test]
fn two_strikes_in_one_turn_are_two_ties_and_end_apart() {
    let mut world = World::new();
    world
        .turn(3, &[(0, 0, 5), (1, 0, 2), (1, 3, 6)], &went_back)
        .expect("the turn reads");
    world
        .turn(4, &[(1, 3, 6)], &|place| {
            if place == 0 {
                StrikeEnd::Won
            } else {
                StrikeEnd::WentBack
            }
        })
        .expect("the turn reads");
    assert_eq!(
        world.strikes(),
        [
            (0, 3, 1, "WON", parts([(0, (5, 1))])),
            (1, 3, 2, "STANDING", parts([(0, (2, 1)), (3, (12, 2))])),
        ]
    );
}

#[test]
fn people_out_again_right_after_a_win_are_in_a_new_strike() {
    let mut world = World::new();
    world
        .turn(1, &[(0, 0, 5)], &went_back)
        .expect("the turn reads");
    world
        .turn(2, &[(0, 0, 9)], &|_| StrikeEnd::Won)
        .expect("the turn reads");
    let latest = super::latest_walkouts(&world.graph, &world.enums).expect("the latest walkout");
    assert_eq!(
        latest.values().copied().collect::<Vec<_>>(),
        [super::Walkout {
            began: 2,
            turns: 1,
            hours: 9,
            end: StrikeEnd::Standing
        }]
    );
    assert_eq!(
        world.strikes(),
        [
            (0, 1, 1, "WON", parts([(0, (5, 1))])),
            (0, 2, 1, "STANDING", parts([(0, (9, 1))])),
        ]
    );
}

#[test]
fn no_hours_withheld_is_no_strike() {
    let mut world = World::new();
    let read = world
        .turn(1, &[(0, 0, 0)], &went_back)
        .expect("the turn reads");
    assert_eq!(read.writes(), []);
    assert_eq!(world.strikes(), []);
}

#[test]
fn a_campaign_that_declares_no_room_keeps_no_strikes() {
    let mut world = World::of(
        "(defvocabulary NodeType (BUSINESS HOUSEHOLD))
         (defvocabulary HyperedgeType (WORKFORCE))",
    );
    assert_eq!(world.room(), None);
    let read = world
        .turn(1, &[(0, 0, 5)], &went_back)
        .expect("the turn reads");
    assert_eq!(read.writes(), []);
    assert_eq!(world.graph.hyperedges("STRIKE"), []);
}

fn small(room: u64) -> World {
    World::of(&DECLARATIONS.replace(":ceiling 40", &format!(":ceiling {room}")))
}

#[test]
fn the_oldest_strike_that_is_over_makes_way_when_the_room_is_full() {
    let mut world = small(2);
    for (period, place) in [(1, 0), (3, 1), (5, 2)] {
        world
            .turn(period, &[(place, 0, 5)], &went_back)
            .expect("the turn reads");
        world.turn(period + 1, &[], &went_back).expect("it ends");
    }
    let began: Vec<_> = world.strikes().iter().map(|row| (row.0, row.1)).collect();
    assert_eq!(began, [(1, 3), (2, 5)], "the plant's, the oldest, is gone");
    // One that ends in the very turn its room is wanted goes too, and nothing is written to a tie that is gone.
    let mut world = small(1);
    world.turn(1, &[(0, 0, 5)], &went_back).expect("reads");
    world.turn(2, &[(1, 0, 5)], &went_back).expect("reads");
    assert_eq!(
        world.strikes(),
        [(1, 2, 1, "STANDING", parts([(0, (5, 1))]))]
    );
}

#[test]
fn a_strike_still_out_never_makes_way() {
    let mut world = small(1);
    world.turn(1, &[(0, 0, 5)], &went_back).expect("reads");
    assert_eq!(
        world
            .turn(2, &[(0, 0, 5), (1, 0, 5)], &went_back)
            .map(|_| ()),
        Err(StrikeReadingError::Full(1))
    );
}

#[test]
fn a_whole_workforce_has_to_fit_in_one_strike() {
    let world = World::new();
    let room = world.room().expect("the fixture declares room");
    assert_eq!(room.admit(&world.graph), Ok(()));
    let world = World::of(&DECLARATIONS.replace(":max-members 5", ":max-members 3"));
    let room = world.room().expect("the fixture declares room");
    assert_eq!(
        room.admit(&world.graph),
        Err(StrikeReadingError::Crew {
            members: 4,
            room: 3
        })
    );
}

#[test]
fn a_strike_the_turn_before_did_not_read_is_refused() {
    let mut world = World::new();
    world.turn(1, &[(0, 0, 5)], &went_back).expect("reads");
    assert!(matches!(
        world.turn(3, &[(0, 0, 5)], &went_back),
        Err(StrikeReadingError::Gap(_))
    ));
}

#[test]
fn a_receipt_of_nowhere_or_nobody_is_refused() {
    let mut world = World::new();
    assert_eq!(
        world.turn(1, &[(7, 0, 5)], &went_back).map(|_| ()),
        Err(StrikeReadingError::UnknownWorkplace(site(7)))
    );
    assert_eq!(
        world.turn(1, &[(0, 7, 5)], &went_back).map(|_| ()),
        Err(StrikeReadingError::UnknownHousehold(principal(7)))
    );
}

#[test]
fn the_names_and_fields_have_to_be_declared_as_they_are_written() {
    for (from, to) in [
        ("WENT_BACK", "GONE"),
        (":member NodeType/HOUSEHOLD", ":member NodeType/BUSINESS"),
        ("strike/turns int extensive", "strike/turns int intensive"),
        (
            "strike/hours int extensive :member NodeType/HOUSEHOLD",
            "strike/hours int extensive",
        ),
    ] {
        let mut world = World::of(&DECLARATIONS.replace(from, to));
        assert!(
            matches!(
                world.turn(1, &[(0, 0, 5)], &went_back),
                Err(StrikeReadingError::FieldDeclaration(_))
            ),
            "{to}"
        );
    }
}

/// A fixed walk (xorshift), so a failure names the seed that made it.
struct Walk(u64);

impl Walk {
    fn below(&mut self, bound: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % bound
    }
}

/// Every strike the receipts tell of, read the long way: for each workplace, each unbroken run of turns with hours
/// withheld, cut also where the books say it was won.
fn from_the_books(
    receipts: &[(u64, usize, usize, u64)],
    ends: &BTreeMap<(u64, usize), StrikeEnd>,
    last: u64,
) -> Vec<Told> {
    let mut told = Vec::new();
    for place in 0..PLACES.len() {
        let out = |period: u64| {
            receipts
                .iter()
                .any(|row| row.0 == period && row.1 == place && row.3 > 0)
        };
        let won = |period: u64| ends[&(period, place)] == StrikeEnd::Won;
        let mut period = 1;
        while period <= last {
            if !out(period) {
                period += 1;
                continue;
            }
            let began = period;
            period += 1;
            while period <= last && out(period) && !won(period) {
                period += 1;
            }
            let mut parts: BTreeMap<usize, (u64, u64)> = BTreeMap::new();
            for home in 0..HOMES.len() {
                let hours: Vec<u64> = (began..period)
                    .map(|turn| {
                        receipts
                            .iter()
                            .filter(|row| (row.0, row.1, row.2) == (turn, place, home))
                            .map(|row| row.3)
                            .sum()
                    })
                    .filter(|hours| *hours > 0)
                    .collect();
                if !hours.is_empty() {
                    parts.insert(home, (hours.iter().sum(), hours.len() as u64));
                }
            }
            let end = if period > last {
                StrikeEnd::Standing
            } else {
                ends[&(period, place)]
            };
            told.push((place, began, period - began, end.member(), parts));
        }
    }
    told.sort();
    told
}

/// Whoever comes out, wherever, for however long and however it ends, after every turn the graph says what the
/// books say.
#[test]
fn the_graph_never_disagrees_with_the_books() {
    const LAST: u64 = 30;
    for seed in 1..=40 {
        let mut walk = Walk(seed * 0x9e37_79b9);
        let mut world = World::of(&DECLARATIONS.replace(":ceiling 40", ":ceiling 200"));
        let mut receipts = Vec::new();
        let mut ends = BTreeMap::new();
        for period in 1..=LAST {
            let mut turn = Vec::new();
            for place in 0..PLACES.len() {
                let end = [StrikeEnd::Won, StrikeEnd::CalledOff, StrikeEnd::WentBack]
                    [usize::try_from(walk.below(3)).expect("small")];
                ends.insert((period, place), end);
                if walk.below(5) < 2 {
                    continue;
                }
                for home in 0..HOMES.len() {
                    // Up to two jobs a home, some of them with nobody out.
                    for _ in 0..walk.below(3) {
                        turn.push((place, home, walk.below(4)));
                    }
                }
            }
            receipts.extend(turn.iter().map(|row| (period, row.0, row.1, row.2)));
            world
                .turn(period, &turn, &|place| ends[&(period, place)])
                .expect("the turn reads");
            assert_eq!(
                world.strikes(),
                from_the_books(&receipts, &ends, period),
                "seed {seed}, turn {period}"
            );
        }
        assert!(world.strikes().len() > 5, "seed {seed} struck");
    }
}

#[test]
fn the_type_named_is_the_type_made() {
    assert_eq!(STRIKE_TYPE, format!("HyperedgeType/{}", super::STRIKE));
}
