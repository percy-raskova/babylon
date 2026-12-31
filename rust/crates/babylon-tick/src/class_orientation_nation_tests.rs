//! How each nation's people of a group pick their side (ADR487): the design's own tests, on one household group.

use super::{ClassPeople, GroupPeople, Movement, OfferMade, OrientationReceipts, Standing};
use crate::class_reading::{Crew, HouseholdStake, Relation};
use crate::leaning::{GroupLeaning, Leaning, Part, Showing};
use crate::material_world::{ClassHoursRegister, YEAR_PERIODS};
use crate::nation_sides::{self, NationPart};
use babylon_graph::substrate::HyperedgeId;
use babylon_material_circuit::{FinalDemandPrincipalId, SiteId};
use std::collections::{BTreeMap, BTreeSet};

/// What work above the line pays beyond one's own hours, and what relief pays someone who looks for work.
const GAIN: u128 = 1_000;
const RELIEF: u128 = 300;

fn group() -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([1; 32])
}

fn police() -> SiteId {
    SiteId::from_bytes([9; 32])
}

/// A nation's people of the group: those at work are paid above the line, those outside work are shut out.
fn nation(settler: bool, at_work: u64, looking: u64, outside: u64) -> NationPart {
    NationPart {
        settler,
        own: at_work + looking + outside,
        at_work,
        looking,
        outside,
        on_relief: looking,
        ..NationPart::default()
    }
}

/// One period of the group.
#[derive(Clone)]
struct Period {
    parts: Vec<NationPart>,
    /// Its people at work for the police.
    police: u64,
    met: Part,
    without: u64,
    movement: Option<Movement>,
}

impl Period {
    fn of(parts: &[NationPart]) -> Self {
        Self {
            parts: parts.to_vec(),
            police: 0,
            met: Part::NONE,
            without: 0,
            movement: None,
        }
    }

    fn sum(&self, of: fn(&NationPart) -> u64) -> u64 {
        self.parts.iter().map(of).sum()
    }

    /// Lean the group, by nation where `counted`, and else as one.
    fn lean(&self, counted: bool, memory: &mut ClassHoursRegister) -> Vec<GroupLeaning> {
        let (at_work, looking) = (self.sum(|row| row.at_work), self.sum(|row| row.looking));
        let outside = self.sum(|row| row.outside);
        let class = |at: u64, relation, persons, holding| ClassPeople {
            class: HyperedgeId(at),
            relation,
            persons,
            holding,
        };
        let people = at_work + looking + outside;
        let group_people = GroupPeople {
            memberships: vec![
                class(1, Relation::LabourAristocracy, at_work, at_work),
                class(2, Relation::LabourReserve, looking, looking),
                class(3, Relation::Lumpen, outside, 0),
            ],
            people,
            holding: at_work + looking,
        };
        let crew = |people| Crew {
            people,
            over: people,
            own: 0,
        };
        let elsewhere = SiteId::from_bytes([5; 32]);
        let stake = HouseholdStake {
            at_work: BTreeMap::from([
                (elsewhere, crew(at_work - self.police)),
                (police(), crew(self.police)),
            ]),
            ..HouseholdStake::default()
        };
        // The program takes and pays inside the group here, so its relief is as much either way.
        let standing = Standing {
            rent_share: GAIN * u128::from(at_work),
            social_wage: RELIEF * u128::from(looking),
            ..Standing::default()
        };
        let paid = standing.going_along_pays().expect("the people add up") / u128::from(people);
        let whole = Showing {
            people,
            holding: group_people.holding,
            paid_each: u64::try_from(paid).expect("the people add up"),
            met: self.met,
            without: self.without,
            won: 0,
            joined_at_home: 0,
            provided_for: 0,
            kept: 0,
            kept_each: 0,
            proven: self
                .movement
                .as_ref()
                .is_some_and(Movement::has_proven_itself),
            offered: Part::ALL,
            bid: false,
            outbid: 0,
        };
        let offer = OfferMade {
            to: BTreeMap::from([(group(), self.parts.clone())]),
            police: Some(police()),
            ..OfferMade::default()
        };
        let receipts = OrientationReceipts {
            stakes: &BTreeMap::new(),
            consumption: &[],
            services: &[],
            demand: &[],
            markets: &[],
            harvests: &[],
            public_offices: &BTreeSet::new(),
            tiers: &[],
            programs: &[],
            labor_use: &[],
            movement: self.movement.as_ref(),
            residents: &[],
            homes: &BTreeMap::new(),
            offer: counted.then_some(&offer),
        };
        let around = (group(), &receipts);
        super::lean_group(&group_people, &standing, &stake, &whole, around, memory)
            .expect("the people add up")
    }

    /// Two years of `before` and then a year of this one, by nation: each nation's sides at the end.
    fn after(&self, before: &Self) -> Vec<Leaning> {
        let mut memory = ClassHoursRegister::default();
        for _ in 0..2 * YEAR_PERIODS {
            before.lean(true, &mut memory);
        }
        let mut sides = Vec::new();
        for _ in 0..YEAR_PERIODS {
            sides = self.lean(true, &mut memory);
        }
        sides.into_iter().map(both).collect()
    }
}

fn both(side: GroupLeaning) -> Leaning {
    nation_sides::sum([side.holding, side.nothing_to_lose].into_iter())
}

fn all(sides: &[GroupLeaning]) -> Leaning {
    nation_sides::sum(sides.iter().copied().map(both))
}

/// A proven movement with `members` in the group, whom it gave `provision` in all.
fn movement(members: u64, provision: u128) -> Movement {
    Movement {
        members: BTreeMap::from([(group(), members)]),
        came_through: true,
        provision: BTreeMap::from([(group(), provision)]),
        ..Movement::default()
    }
}

#[test]
fn a_group_of_one_nation_leans_as_a_group_does() {
    let before = Period::of(&[nation(true, 900, 50, 50), nation(false, 0, 0, 0)]);
    let mut after = Period::of(&[nation(true, 700, 250, 50), nation(false, 0, 0, 0)]);
    after.met = Part { part: 1, whole: 5 };
    after.without = 90;
    let (mut by_nation, mut whole) = (ClassHoursRegister::default(), ClassHoursRegister::default());
    for period in 0..40 {
        let now = if period < 26 { &before } else { &after };
        let sides = now.lean(true, &mut by_nation);
        assert_eq!(sides[0], now.lean(false, &mut whole)[0], "{period}");
        assert_eq!(sides[1].people(), 0);
    }
    assert_eq!(by_nation.nations[&group()][0], whole.groups[&group()]);
    assert!(whole.groups[&group()].turned > 0, "the group lost ground");
}

/// The guard's first test: "With nobody acting, changing a group's nation changes nothing."
#[test]
fn with_nothing_gained_or_lost_changing_a_group_s_nation_changes_nothing() {
    let settled = |nations: [bool; 3]| {
        let mut period = Period::of(&[
            nation(nations[0], 500, 20, 80),
            nation(nations[1], 300, 60, 90),
            nation(nations[2], 100, 10, 40),
        ]);
        period.without = 60;
        let mut memory = ClassHoursRegister::default();
        let mut sides = Vec::new();
        for _ in 0..30 {
            sides = period.lean(true, &mut memory);
        }
        (
            sides,
            period.lean(false, &mut ClassHoursRegister::default()),
        )
    };
    let (sides, whole) = settled([true, false, false]);
    assert_eq!(all(&sides), all(&whole));
    assert_eq!((all(&sides).fascist, all(&sides).stranded), (0, 60));
    for nations in [
        [false, true, false],
        [false, false, true],
        [false; 3],
        [true; 3],
    ] {
        assert_eq!(settled(nations).0, sides, "{nations:?}");
    }
}

/// "A threatened Settler household can turn fascist. A threatened Black one can't, unless it is paid by the police."
#[test]
fn a_threatened_settler_turns_fascist_and_a_threatened_black_worker_only_on_a_police_wage() {
    let before = Period::of(&[nation(true, 400, 0, 0), nation(false, 400, 0, 0)]);
    let mut after = Period::of(&[nation(true, 200, 200, 0), nation(false, 200, 200, 0)]);
    let [settler, black] = after.after(&before)[..] else {
        panic!("two nations");
    };
    // Half of each works for 1,000 and half is on 300: 35 parts of a hundred are gone.
    assert_eq!((settler.fascist, settler.stranded), (140, 0));
    assert_eq!((black.fascist, black.stranded), (0, 140));
    after.police = 100;
    let [_, black] = after.after(&before)[..] else {
        panic!("two nations");
    };
    // A quarter of those at work are police, so fifty of the 400 are.
    assert_eq!((black.fascist, black.stranded), (18, 122));
}

/// Two nations trade a hundred jobs. The group is paid what it was and as a whole lost nothing, so its people used to
/// go along. Those who lost the jobs are threatened, and those who got them are not.
#[test]
fn whoever_lost_the_jobs_is_threatened_and_whoever_got_them_is_not() {
    let before = Period::of(&[nation(true, 400, 100, 0), nation(false, 400, 100, 0)]);
    let after = Period::of(&[nation(true, 500, 0, 0), nation(false, 300, 200, 0)]);
    let [settler, black] = after.after(&before)[..] else {
        panic!("two nations");
    };
    assert_eq!(settler.liberal, 500);
    // They had 400 thousand and 30 thousand, and have 300 and 60: seven parts of 43 are gone.
    assert_eq!((black.fascist, black.stranded), (0, 81));
    let mut memory = ClassHoursRegister::default();
    for period in 0..39 {
        let now = if period < 26 { &before } else { &after };
        assert_eq!(all(&now.lean(false, &mut memory)).stranded, 0);
    }
}

/// The settler program takes relief from people who look for work in one nation and pays another. Those it takes from
/// read as having lost it, and the group as a whole was paid the same.
#[test]
fn relief_taken_from_one_nation_threatens_it_and_holds_the_other() {
    let before = Period::of(&[nation(true, 300, 100, 0), nation(false, 200, 200, 0)]);
    let mut after = before.clone();
    after.parts[1].taken = 200 * RELIEF;
    after.parts[0].paid = 200 * RELIEF;
    let [settler, black] = after.after(&before)[..] else {
        panic!("two nations");
    };
    assert_eq!(settler.liberal, 400, "they gained");
    // They had 200 thousand from work and 60 thousand of relief: six parts of 26 are gone.
    assert_eq!((black.fascist, black.stranded), (0, 92));
}

/// "One layoff, three households." The plant cuts a shift. A Settler paid above the line goes fascist, a Black worker
/// paid above it is stranded, and moves once a movement that has proven itself has met them, and a Settler who was
/// shut out before is bid for by the program, which delivered help outbids.
#[test]
fn one_layoff_sends_three_households_three_ways() {
    let before = Period::of(&[nation(true, 400, 0, 100), nation(false, 400, 0, 0)]);
    let mut after = Period::of(&[nation(true, 200, 200, 100), nation(false, 200, 200, 0)]);
    after.without = 60;
    let sides = |period: &Period| {
        let mut memory = ClassHoursRegister::default();
        for _ in 0..2 * YEAR_PERIODS {
            before.lean(true, &mut memory);
        }
        let mut sides = Vec::new();
        for _ in 0..YEAR_PERIODS {
            sides = period.lean(true, &mut memory);
        }
        sides
    };
    // Nobody acts: those stranded by the layoff count among the sixty who go without, so nobody else does.
    let now = sides(&after);
    assert!(now[0].holding.fascist > 0 && now[0].holding.stranded == 0);
    assert!(now[1].holding.fascist == 0 && now[1].holding.stranded > 60);
    assert_eq!(now[0].nothing_to_lose.liberal, 100);
    // More go without: the shut out come first, and while the program pays nothing they are stranded too.
    after.without = 60 + now[1].holding.stranded;
    let now = sides(&after);
    assert_eq!(now[0].nothing_to_lose.stranded, 60);
    // The program becomes law and pays every Settler ten.
    after.parts[0].paid = 10 * 500;
    after.parts[1].taken = 10 * 500;
    let now = sides(&after);
    let black = now[1].holding.stranded;
    let shut_out = now[0].nothing_to_lose;
    assert_eq!((shut_out.stranded, shut_out.revolutionary), (0, 0));
    assert!(shut_out.fascist > 0 && black > 0);
    // A proven movement that met half of the plant and gave twenty of its members there more than ten each.
    after.met = Part { part: 1, whole: 2 };
    after.movement = Some(movement(20, 20 * 11));
    let now = sides(&after);
    assert_eq!(now[0].nothing_to_lose.revolutionary, 20);
    assert!(now[1].holding.revolutionary > 0 && now[1].holding.fascist == 0);
    // Ten each is what the program pays them already: it takes more.
    after.movement = Some(movement(20, 20 * 10));
    assert!(sides(&after)[0].nothing_to_lose.revolutionary < 20);
}

/// Someone who was offered nothing never took the offer, so meeting them after they lost ground still turns them. One
/// who took it keeps it.
#[test]
fn whom_the_offer_was_never_made_to_can_be_met_afterwards() {
    let before = Period::of(&[nation(true, 400, 0, 0), nation(false, 400, 0, 0)]);
    let mut after = Period::of(&[nation(true, 200, 200, 0), nation(false, 200, 200, 0)]);
    let mut memory = ClassHoursRegister::default();
    for _ in 0..2 * YEAR_PERIODS {
        before.lean(true, &mut memory);
    }
    for _ in 0..YEAR_PERIODS {
        after.lean(true, &mut memory);
    }
    after.met = Part { part: 1, whole: 2 };
    after.movement = Some(movement(0, 0));
    let sides = after.lean(true, &mut memory);
    assert_eq!(sides[0].holding.revolutionary, 0, "they took it");
    let (won, left) = (sides[1].holding.revolutionary, sides[1].holding.stranded);
    assert!(
        won.abs_diff(left) <= 1 && won > 0,
        "half of them: {won} and {left}"
    );
}

/// The nations' people come to the group's, whoever is counted, and nobody is lost in a deal.
#[test]
fn the_nations_people_come_to_the_group_s() {
    let mut period = Period::of(&[
        nation(true, 501, 23, 77),
        nation(false, 333, 61, 90),
        nation(false, 7, 1, 0),
    ]);
    let mut memory = ClassHoursRegister::default();
    for turn in 0..60_u64 {
        period.parts[0].at_work = 501 - (turn * 7) % 90;
        period.parts[1].looking = 61 + (turn * 11) % 70;
        period.without = turn * 13 % 200;
        let sides = period.lean(true, &mut memory);
        let people: u64 = sides.iter().map(|side| side.people()).sum();
        let counted = period.sum(|row| row.at_work + row.looking + row.outside);
        assert_eq!(people, counted, "{turn}");
        assert_eq!(all(&sides).people(), counted);
    }
}
