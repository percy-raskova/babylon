//! The laws of a turn's graph, on many small graphs. The same laws are held against played games in the live
//! database tests.
use super::{BothWays, Flows, TooLarge};
use std::collections::BTreeMap;

/// A small, repeatable source of numbers.
struct Dice(u64);

impl Dice {
    fn below(&mut self, bound: u64) -> u64 {
        // Steele, Lea and Flood's SplitMix64.
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (mixed ^ (mixed >> 31)) % bound
    }
}

const THINGS: u64 = 12;

/// A graph of at most forty arrows between twelve things, of three kinds.
fn graph(dice: &mut Dice) -> Flows<u64, u64> {
    let arrows: Vec<_> = (0..dice.below(40))
        .map(|_| {
            (
                dice.below(THINGS),
                dice.below(THINGS),
                dice.below(3),
                u128::from(dice.below(1_000)),
            )
        })
        .collect();
    Flows::gather(arrows).expect("small sums fit")
}

/// A screen that stands the twelve things in five spots.
fn screen(dice: &mut Dice) -> Vec<u64> {
    (0..THINGS).map(|_| dice.below(5)).collect()
}

fn spot(screen: &[u64]) -> impl Fn(&u64) -> u64 + '_ {
    |thing| screen[usize::try_from(*thing).expect("a small thing")]
}

fn together(one: &Flows<u64, u64>, other: &Flows<u64, u64>) -> Flows<u64, u64> {
    Flows::gather(
        one.arrows()
            .chain(other.arrows())
            .map(|(from, to, kind, amount)| (*from, *to, *kind, amount)),
    )
    .expect("small sums fit")
}

fn each(law: impl Fn(&mut Dice)) {
    for seed in 0..500 {
        law(&mut Dice(seed));
    }
}

#[test]
fn adding_up_then_going_to_a_screen_is_going_to_it_then_adding_up() {
    each(|dice| {
        let (one, other, screen) = (graph(dice), graph(dice), screen(dice));
        let shown = |flows: &Flows<u64, u64>| {
            flows
                .along(spot(&screen), |kind| kind % 2)
                .expect("small sums fit")
        };
        assert_eq!(
            shown(&together(&one, &other)),
            together(&shown(&one), &shown(&other))
        );
    });
}

#[test]
fn a_screen_of_a_screen_is_one_screen() {
    each(|dice| {
        let flows = graph(dice);
        let near = screen(dice);
        let far: Vec<u64> = (0..5).map(|_| dice.below(3)).collect();
        let steps = flows
            .along(spot(&near), |kind| *kind)
            .and_then(|flows| flows.along(spot(&far), |kind| kind % 2))
            .expect("small sums fit");
        let at_once = flows
            .along(|thing| spot(&far)(&spot(&near)(thing)), |kind| kind % 2)
            .expect("small sums fit");
        assert_eq!(steps, at_once);
    });
}

#[test]
fn what_leaves_one_thing_arrives_at_another_on_every_screen() {
    each(|dice| {
        let (flows, screen) = (graph(dice), screen(dice));
        let ends = flows.both_ways().expect("small sums fit");
        let all = flows.all().expect("small sums fit");
        for way in [|both: &BothWays| both.into, |both: &BothWays| both.out] {
            assert_eq!(ends.values().map(way).sum::<u128>(), all);
        }
        // The ends of the picture are the ends of the graph, stood where the screen stands them.
        let mut stood = BTreeMap::<u64, BothWays>::new();
        for (thing, both) in &ends {
            let there = stood.entry(spot(&screen)(thing)).or_default();
            there.into += both.into;
            there.out += both.out;
        }
        let picture = flows
            .along(spot(&screen), |kind| *kind)
            .expect("small sums fit");
        assert_eq!(picture.both_ways().expect("small sums fit"), stood);
    });
}

#[test]
fn the_ties_of_one_thing_are_the_part_of_the_whole_that_touches_it() {
    each(|dice| {
        let flows = graph(dice);
        let ends = flows.both_ways().expect("small sums fit");
        for thing in 0..THINGS {
            let near = flows.touching(&thing);
            let whole = ends.get(&thing).copied().unwrap_or_default();
            let part = near
                .both_ways()
                .expect("small sums fit")
                .get(&thing)
                .copied()
                .unwrap_or_default();
            assert_eq!(part, whole);
            assert_eq!(near.touching(&thing), near);
        }
    });
}

#[test]
fn a_sum_that_does_not_fit_is_refused_and_nothing_is_kept_as_zero() {
    assert_eq!(
        Flows::gather([(1, 2, 'a', u128::MAX), (1, 2, 'a', 1)]),
        Err(TooLarge)
    );
    let split = Flows::gather([(1, 2, 'a', u128::MAX), (3, 2, 'a', 1)]).expect("two arrows fit");
    assert_eq!(split.along(|_| 0, |kind| *kind), Err(TooLarge));
    assert_eq!(split.all(), Err(TooLarge));
    assert_eq!(split.both_ways(), Err(TooLarge));
    let nothing = Flows::gather([(1, 2, 'a', 0)]).expect("nothing fits");
    assert_eq!(nothing, Flows::default());
}
