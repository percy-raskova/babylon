//! The way that money goes on the map: from place to neighbouring place, along shared lines.
//!
//! Two places pay each other wherever they are, and thousands of lines across each other say
//! nothing. So each payment goes over the places between its ends, and a way that much money
//! takes draws the rest to it. A line is as wide as all that passes there, so no dollar is lost.
//! A way stays the same from one period to the next, so that only a number can move a line.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_kernel::geography::CountyGeoid;
use babylon_persistence::observer_reader::CountyBooks;
use bevy::math::{Rect, Vec2};

use super::reading::{Reading, Stream, Streams};
use crate::atlas::CountyAtlas;

/// How many of the largest payments choose their way one by one; the others follow them.
const LEADERS: usize = 300;
/// What a way costs once a leader has taken it, in parts of its length.
const TAKEN: f32 = 0.45;
/// How many places a region abroad is tied to.
const LANDINGS: usize = 2;

/// A place on the map, or a region or territory beside it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Stop {
    pub(super) end: EconomicLocation,
    /// In widths of the country: x to the east, y to the south, from its middle.
    pub(super) at: Vec2,
}

/// The money between two neighbours, one way.
pub(super) type Rivers = BTreeMap<(usize, usize), Streams>;

/// The places and the ways between them.
#[derive(Clone, Debug, Default)]
pub(super) struct Network {
    pub(super) nodes: Vec<Stop>,
    index: BTreeMap<EconomicLocation, usize>,
    /// The neighbours of each node, with the length of the way there.
    near: Vec<BTreeMap<usize, f32>>,
    /// What each way costs now: less where a leader went.
    cost: Vec<BTreeMap<usize, f32>>,
    /// The way between two nodes, from the lower to the higher.
    ways: BTreeMap<(usize, usize), Vec<usize>>,
}

/// Where a region abroad stands beside the country.
pub(super) const fn beside(region: ForeignCounterpart) -> Vec2 {
    match region {
        ForeignCounterpart::Canada => Vec2::new(0.05, -0.40),
        ForeignCounterpart::Russia => Vec2::new(-0.21, -0.40),
        ForeignCounterpart::Japan => Vec2::new(-0.57, -0.24),
        ForeignCounterpart::China => Vec2::new(-0.60, -0.10),
        ForeignCounterpart::RemainingAsiaPacific => Vec2::new(-0.60, 0.05),
        ForeignCounterpart::India => Vec2::new(-0.58, 0.20),
        ForeignCounterpart::Mexico => Vec2::new(-0.14, 0.37),
        ForeignCounterpart::LatinAmericaCaribbean => Vec2::new(0.20, 0.38),
        ForeignCounterpart::SubSaharanAfrica => Vec2::new(0.60, 0.25),
        ForeignCounterpart::WestAsiaNorthAfrica => Vec2::new(0.65, 0.12),
        ForeignCounterpart::EuropeanUnion => Vec2::new(0.65, -0.05),
        ForeignCounterpart::RemainingEurope => Vec2::new(0.61, -0.22),
    }
}

/// A state that stands beside the country, smaller than its true size.
pub(super) struct Apart {
    /// The code its counties begin with.
    pub(super) code: &'static str,
    /// Its name, as the owner of what stands in it.
    pub(super) whose: &'static str,
    /// The west end of the state's places, halfway between its north and its south.
    pub(super) west: Vec2,
    /// How far its places reach from west to east.
    wide: f32,
}

pub(super) const APART: [Apart; 2] = [
    Apart {
        code: "02",
        whose: "Alaska\u{2019}s",
        west: Vec2::new(-0.53, -0.40),
        wide: 0.21,
    },
    Apart {
        code: "15",
        whose: "Hawaii\u{2019}s",
        west: Vec2::new(-0.48, 0.33),
        wide: 0.12,
    },
];

/// The first of the territories, which stand in a row.
pub(super) const TERRITORIES: Vec2 = Vec2::new(0.44, 0.36);

fn territory(order: usize) -> Vec2 {
    let order = u8::try_from(order).unwrap_or(u8::MAX);
    TERRITORIES + Vec2::X * f32::from(order) * 0.032
}

impl Apart {
    /// Moves the state's places beside the country, each still where it lies among the others.
    fn set_beside(&self, mut places: Vec<&mut Vec2>) {
        let Some(land) = places
            .iter()
            .map(|at| Rect::from_corners(**at, **at))
            .reduce(|land, at| land.union(at))
        else {
            return;
        };
        let scale = self.wide / land.width().max(1e-4);
        for at in &mut places {
            **at = self.west + (**at - Vec2::new(land.min.x, land.center().y)) * scale;
        }
    }
}

/// The whole country's places, with each one's middle and its neighbours, from the counties whose
/// books they keep. `at` lays a point of the atlas on the country.
pub(super) fn network(
    atlas: &CountyAtlas,
    books: &CountyBooks,
    ends: impl IntoIterator<Item = EconomicLocation>,
    at: impl Fn(Vec2) -> Vec2,
) -> Network {
    let mut net = Network::default();
    let ends: BTreeSet<EconomicLocation> = ends.into_iter().collect();
    let hub = |county: CountyGeoid| {
        let index = atlas.index_of_fips(county.as_str())?;
        Some(at(atlas.county(index)?.centroid))
    };
    let mut stands: Vec<(EconomicLocation, CountyGeoid, Vec2)> = ends
        .iter()
        .filter_map(|&end| match end {
            EconomicLocation::County(county) => Some((end, county.geoid(), hub(county.geoid())?)),
            _ => None,
        })
        .collect();
    for state in &APART {
        state.set_beside(
            stands
                .iter_mut()
                .filter(|(_, county, _)| county.as_str().starts_with(state.code))
                .map(|(_, _, at)| at)
                .collect(),
        );
    }
    for (end, _, at) in stands {
        net.add(end, at);
    }
    let domestic = net.nodes.len();
    net.join_neighbours(atlas, books);
    let mainland = net.join_parts(domestic);
    let mut territories = 0;
    for &end in &ends {
        let at = match end {
            EconomicLocation::County(_) => continue,
            EconomicLocation::Foreign(region) => beside(region),
            EconomicLocation::Dependency(_) => {
                territories += 1;
                territory(territories - 1)
            }
        };
        let node = net.add(end, at);
        let mut landings: Vec<(f32, usize)> = mainland
            .iter()
            .map(|&place| (net.nodes[place].at.distance(at), place))
            .collect();
        landings.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, place) in landings.into_iter().take(LANDINGS) {
            net.join(node, place);
        }
    }
    net.cost.clone_from(&net.near);
    net
}

impl Network {
    fn add(&mut self, end: EconomicLocation, at: Vec2) -> usize {
        let index = self.nodes.len();
        self.nodes.push(Stop { end, at });
        self.index.insert(end, index);
        self.near.push(BTreeMap::new());
        index
    }

    fn join(&mut self, a: usize, b: usize) {
        if a != b {
            let length = self.nodes[a].at.distance(self.nodes[b].at).max(1e-4);
            self.near[a].insert(b, length);
            self.near[b].insert(a, length);
        }
    }

    pub(super) fn node_of(&self, end: EconomicLocation) -> Option<usize> {
        self.index.get(&end).copied()
    }

    /// Joins two places where a county of one touches a county of the other.
    fn join_neighbours(&mut self, atlas: &CountyAtlas, books: &CountyBooks) {
        let place = |net: &Self, county: usize| {
            let county = CountyGeoid::try_from(atlas.county(county)?.fips).ok()?;
            let hub = EconomicLocation::domestic_county(books.place_of(county)?).ok()?;
            net.node_of(hub)
        };
        for county in 0..atlas.len() {
            let Some(here) = place(self, county) else {
                continue;
            };
            for &other in atlas.neighbors(county) {
                if let Some(there) = usize::try_from(other)
                    .ok()
                    .and_then(|other| place(self, other))
                {
                    self.join(here, there);
                }
            }
        }
    }

    /// Ties what no border joins, an island or a state apart, to the nearest place of the largest
    /// part, and returns that part.
    fn join_parts(&mut self, count: usize) -> Vec<usize> {
        let mut parts: Vec<Vec<usize>> = vec![];
        let mut seen = BTreeSet::new();
        for start in 0..count {
            if !seen.insert(start) {
                continue;
            }
            let (mut part, mut next) = (vec![start], vec![start]);
            while let Some(node) = next.pop() {
                for &other in self.near[node].keys() {
                    if seen.insert(other) {
                        part.push(other);
                        next.push(other);
                    }
                }
            }
            parts.push(part);
        }
        parts.sort_by_key(|part| Reverse(part.len()));
        let mut parts = parts.into_iter();
        let mainland = parts.next().unwrap_or_default();
        for part in parts {
            let nearest = part
                .iter()
                .flat_map(|&a| mainland.iter().map(move |&b| (a, b)))
                .min_by(|x, y| {
                    let far = |(a, b): (usize, usize)| self.nodes[a].at.distance(self.nodes[b].at);
                    far(*x).total_cmp(&far(*y))
                });
            if let Some((a, b)) = nearest {
                self.join(a, b);
            }
        }
        mainland
    }

    /// The cheapest way from `start` to each node, as the node before it on that way.
    fn spread(&self, start: usize) -> Vec<Option<usize>> {
        let mut before = vec![None; self.nodes.len()];
        let mut far = vec![f32::INFINITY; self.nodes.len()];
        far[start] = 0.0;
        // The bits of positive numbers order as the numbers do.
        let mut heap = BinaryHeap::from([Reverse((0_u32, start))]);
        while let Some(Reverse((bits, node))) = heap.pop() {
            let so_far = f32::from_bits(bits);
            if so_far > far[node] {
                continue;
            }
            for (&other, cost) in &self.cost[node] {
                let there = so_far + cost;
                if there < far[other] {
                    far[other] = there;
                    before[other] = Some(node);
                    heap.push(Reverse((there.to_bits(), other)));
                }
            }
        }
        before
    }

    /// The nodes from `start` to `end` in the order of the way; `None` where none leads there.
    fn walk(before: &[Option<usize>], start: usize, end: usize) -> Option<Vec<usize>> {
        let mut way = vec![end];
        while way.last() != Some(&start) {
            way.push(before[*way.last()?]?);
        }
        way.reverse();
        Some(way)
    }

    /// Finds a way for each pair that has none yet: the largest first, one by one, and each draws the later ones.
    fn find_ways(&mut self, pairs: &BTreeMap<(usize, usize), u128>) {
        let mut open: Vec<((usize, usize), u128)> = pairs
            .iter()
            .filter(|(pair, _)| !self.ways.contains_key(*pair))
            .map(|(pair, amount)| (*pair, *amount))
            .collect();
        open.sort_by_key(|(pair, amount)| (Reverse(*amount), *pair));
        let rest = open.split_off(open.len().min(LEADERS.saturating_sub(self.ways.len())));
        for (pair, _) in open {
            let Some(way) = Self::walk(&self.spread(pair.0), pair.0, pair.1) else {
                continue;
            };
            for step in way.windows(2) {
                let cost = self.near[step[0]][&step[1]] * TAKEN;
                self.cost[step[0]].insert(step[1], cost);
                self.cost[step[1]].insert(step[0], cost);
            }
            self.ways.insert(pair, way);
        }
        let mut by_start = BTreeMap::<usize, Vec<usize>>::new();
        for ((start, end), _) in rest {
            by_start.entry(start).or_default().push(end);
        }
        for (start, ends) in by_start {
            let before = self.spread(start);
            for end in ends {
                if let Some(way) = Self::walk(&before, start, end) {
                    self.ways.insert((start, end), way);
                }
            }
        }
    }

    /// All that passes between each two neighbours, each way.
    pub(super) fn rivers(&mut self, reading: &Reading) -> Rivers {
        let flows: Vec<(usize, usize, Streams)> = reading
            .flows
            .iter()
            .filter_map(|((from, to), streams)| {
                Some((self.node_of(*from)?, self.node_of(*to)?, *streams))
            })
            .collect();
        let mut pairs = BTreeMap::<(usize, usize), u128>::new();
        for (from, to, streams) in &flows {
            let sum = pairs.entry((*from.min(to), *from.max(to))).or_default();
            *sum = sum.saturating_add(streams.all());
        }
        self.find_ways(&pairs);
        let mut rivers = Rivers::new();
        for (from, to, streams) in flows {
            let Some(way) = self.ways.get(&(from.min(to), from.max(to))) else {
                continue;
            };
            for step in way.windows(2) {
                let step = if from < to {
                    (step[0], step[1])
                } else {
                    (step[1], step[0])
                };
                let sum = rivers.entry(step).or_default();
                for stream in Stream::ALL {
                    sum.add(stream, streams.get(stream));
                }
            }
        }
        rivers
    }
}

#[cfg(test)]
mod tests {
    use super::super::reading::support::{self, BILLION};
    use super::*;

    #[test]
    fn a_state_apart_stands_beside_the_country_in_its_own_shape() {
        let (mut a, mut b, mut c) = (
            Vec2::new(5.0, 1.0),
            Vec2::new(7.0, 2.0),
            Vec2::new(9.0, 3.0),
        );
        let state = &APART[0];
        state.set_beside(vec![&mut a, &mut b, &mut c]);
        assert_eq!(b, a.midpoint(c));
        assert!((a.x - state.west.x).abs() < 1e-6 && (b.y - state.west.y).abs() < 1e-6);
        assert!((c.x - a.x - state.wide).abs() < 1e-6);
        state.set_beside(vec![]);
    }

    /// Four places in a row, and a fifth that no border joins.
    fn row() -> Network {
        let mut net = Network::default();
        for (code, x, y) in [
            ("county:26163", 0.0, 0.0),
            ("county:17031", 1.0, 0.0),
            ("county:19153", 2.0, 0.0),
            ("county:06037", 3.0, 0.0),
            ("county:15003", 3.0, 2.0),
        ] {
            net.add(support::place(code), Vec2::new(x, y));
        }
        for (a, b) in [(0, 1), (1, 2), (2, 3)] {
            net.join(a, b);
        }
        let mainland = net.join_parts(5);
        assert_eq!(mainland.len(), 4);
        net.cost.clone_from(&net.near);
        net
    }

    #[test]
    fn a_place_no_border_joins_is_tied_to_the_nearest() {
        let net = row();
        assert_eq!(net.near[4].keys().collect::<Vec<_>>(), [&3]);
    }

    #[test]
    fn money_passes_every_place_between_its_ends_and_none_is_lost() {
        let mut net = row();
        let rivers = net.rivers(&support::reading());
        // Cook pays Los Angeles four billion in profits over Des Moines.
        for step in [(1, 2), (2, 3)] {
            assert_eq!(rivers[&step].get(Stream::Profits), 4 * BILLION);
        }
        assert_eq!(rivers[&(0, 1)].all(), 4 * BILLION);
        assert_eq!(rivers[&(1, 0)].all(), 2 * BILLION);
        assert!(!rivers.contains_key(&(2, 1)));
    }

    #[test]
    fn a_way_once_found_stays_when_the_amounts_change() {
        let mut net = row();
        let _ = net.rivers(&support::reading());
        let ways = net.ways.clone();
        let mut later = support::reading();
        for streams in later.flows.values_mut() {
            streams.add(Stream::Trade, 40 * BILLION);
        }
        let _ = net.rivers(&later);
        assert_eq!(net.ways, ways);
    }

    #[test]
    fn a_way_that_much_money_takes_draws_the_rest_to_it() {
        // Two ways from 0 to 3: over 1, a little shorter, and over 2.
        let mut net = Network::default();
        for (code, x, y) in [
            ("county:26163", 0.0, 0.0),
            ("county:17031", 1.0, 0.9),
            ("county:19153", 1.0, -1.0),
            ("county:06037", 2.0, 0.0),
        ] {
            net.add(support::place(code), Vec2::new(x, y));
        }
        for (a, b) in [(0, 1), (1, 3), (0, 2), (2, 3)] {
            net.join(a, b);
        }
        net.cost.clone_from(&net.near);
        net.find_ways(&BTreeMap::from([((0, 2), 9), ((2, 3), 8), ((0, 3), 1)]));
        assert_eq!(net.ways[&(0, 3)], [0, 2, 3]);
    }
}
