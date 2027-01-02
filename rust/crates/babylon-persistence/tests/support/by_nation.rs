//! What a closed period did in the county by nation: a reading for long games that no rule uses.
//!
//! The game counts by nation who works, who looks for work and who is shut out of it (ADR482, ADR485), who is arrested
//! and who is away in jail or prison (ADR486), who is put out of a home (ADR436), and how people lean (ADR487): those are
//! read as they stand. It counts pay and votes by household group and not by nation. This reading deals each of those over a
//! group's nations, by its people of each nation who stand where the figure falls: pay by those at work, a vote by
//! those who work in a household that votes with someone at work. So two nations differ in them only as far as their
//! people live in other groups and stand elsewhere in the labour market, and never because a rule treats a voter by
//! nation: none does.
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::{GraphSubstrate, HyperedgeId, NodeId};
use babylon_material_circuit::FinalDemandPrincipalId;
use babylon_persistence::national_economy::government::ContestPage;
use babylon_tick::class_orientation::LEANINGS;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::nation_jail::MEMBER_JAIL;
use babylon_tick::nation_sides::MEMBER_SIDES;
use babylon_tick::nations;
use babylon_tick::street;

type Live = MaterialReplaySession<HypergraphStore>;

/// A household group's people of one nation, whoever two nations count once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct People {
    pub all: u64,
    pub at_work: u64,
    pub looking: u64,
    pub all_year: u64,
    pub shut_out: u64,
}

impl People {
    /// Those whom no wage reaches: the street deals its hours by them (ADR490 R8).
    const fn no_wage(&self) -> u64 {
        self.looking + self.shut_out
    }
}

/// Where in the labour market a figure falls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stand {
    AtWork,
    Looking,
    ShutOut,
    NoWage,
    Anywhere,
}

/// Deal `total` over the nations by their people at `stand`, in whole ones by largest remainder. Where nobody stands
/// there the group's people of any standing share it, so nothing is lost.
pub fn deal(total: u64, people: &[People], stand: Stand) -> Vec<u64> {
    let of = |stand: Stand| -> Vec<u64> {
        let read = |row: &People| match stand {
            Stand::AtWork => row.at_work,
            Stand::Looking => row.looking,
            Stand::ShutOut => row.shut_out,
            Stand::NoWage => row.no_wage(),
            Stand::Anywhere => row.all,
        };
        people.iter().map(read).collect()
    };
    let mut weights = of(stand);
    if weights.iter().all(|people| *people == 0) {
        weights = of(Stand::Anywhere);
    }
    let sum: u128 = weights.iter().map(|weight| u128::from(*weight)).sum();
    if sum == 0 {
        return vec![0; people.len()];
    }
    let exact = |weight: u64| u128::from(total) * u128::from(weight);
    let whole = |amount: u128| u64::try_from(amount).expect("a part is no larger than the whole");
    let mut dealt: Vec<u64> = weights.iter().map(|w| whole(exact(*w) / sum)).collect();
    let mut order: Vec<usize> = (0..weights.len()).collect();
    order.sort_by_key(|at| std::cmp::Reverse(exact(weights[*at]) % sum));
    let left = usize::try_from(total - dealt.iter().sum::<u64>()).expect("fewer than the nations");
    for at in order.into_iter().take(left) {
        dealt[at] += 1;
    }
    dealt
}

/// What a nation's people did and had done to them in the period.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub people: People,
    /// Wages, in dollars.
    pub pay: u64,
    /// What the groups' people who go short lack, in dollars.
    pub lack: u64,
    /// People who went without part of what they need.
    pub without: u64,
    pub street_hours: u64,
    pub arrested: u64,
    /// In jail or prison as the period closes.
    pub away: u64,
    /// Households put out of their home.
    pub put_out: u64,
    /// People by how they lean, in the order of `LEANINGS`.
    pub leaning: [u64; LEANINGS.len()],
}

struct Group {
    node: NodeId,
    principal: FinalDemandPrincipalId,
    people: Vec<People>,
    /// Those arrested and those away, by nation, and the households put out.
    done: Vec<[u64; 3]>,
    /// How each nation's people lean, in the order of `LEANINGS`.
    sides: Vec<[u64; LEANINGS.len()]>,
}

pub struct Reading {
    pub names: Vec<String>,
    pub rows: Vec<Row>,
    groups: Vec<Group>,
}

fn whole(value: f64) -> u64 {
    format!("{:.0}", value.max(0.0))
        .parse()
        .expect("a whole number")
}

fn name(live: &Live, node: NodeId) -> String {
    match live.graph_session().stable_resolver().node_key(node) {
        Ok(StableElementKey::Node { local_name, .. }) => local_name.clone(),
        other => panic!("a nation's name: {other:?}"),
    }
}

/// The nations' hyperedges with their own nodes, in the graph's order.
fn bodies(live: &Live) -> Vec<(HyperedgeId, NodeId)> {
    let graph = live.graph_session().graph();
    let body = |nation| {
        graph
            .members_of(nation)
            .expect("members")
            .into_iter()
            .find(|node| graph.node_type_of(*node).ok() == Some(nations::NATION_BODY))
            .expect("the nation's node")
    };
    let nations = graph.hyperedges(nations::NATION).into_iter();
    nations.map(|nation| (nation, body(nation))).collect()
}

/// The county's groups in the street's order, each with its people of each nation.
fn groups(live: &Live, bodies: &[(HyperedgeId, NodeId)]) -> Vec<Group> {
    let graph = live.graph_session().graph();
    let resolver = live.graph_session().stable_resolver();
    let mut groups = Vec::new();
    for home in live.labor().households() {
        let StableElementKey::Node { local_name, .. } = home.subject() else {
            panic!("a household is a node");
        };
        let node = resolver.node_handle_by_local_name(local_name);
        let node = node.expect("the household's node");
        let people: Vec<People> = bodies
            .iter()
            .map(|(nation, _)| {
                let of = |field| {
                    let held = graph.membership_attribute(*nation, node, field);
                    held.map_or(0, whole)
                };
                let [at_work, looking, all_year, ..] = nations::MEMBER_WORK.map(of);
                People {
                    all: of(nations::MEMBER_COUNTS[0]) - of(nations::MEMBER_COUNTS[1]),
                    at_work,
                    looking,
                    all_year,
                    shut_out: of(nations::MEMBER_LUMPEN),
                }
            })
            .collect();
        if people.iter().any(|row| row.all > 0) {
            let [away, arrested] = MEMBER_JAIL;
            let [.., put_out] = nations::MEMBER_HOMES;
            let read = |nation: HyperedgeId, field: &str| {
                let held = graph.membership_attribute(nation, node, field);
                held.map_or(0, whole)
            };
            let done = [arrested, away, put_out];
            groups.push(Group {
                node,
                principal: home.principal(),
                people,
                done: bodies
                    .iter()
                    .map(|(nation, _)| done.map(|field| read(*nation, field)))
                    .collect(),
                sides: bodies
                    .iter()
                    .map(|(nation, _)| MEMBER_SIDES.map(|field| read(*nation, field)))
                    .collect(),
            });
        }
    }
    groups
}

/// The labour market's part of a class's people, by the code of its relation: the proletariat and the labour
/// aristocracy work, the reserve looks for work and the lumpen are shut out.
fn stand_of(relation: f64) -> Stand {
    match whole(relation) {
        0 | 1 => Stand::AtWork,
        2 => Stand::Looking,
        3 => Stand::ShutOut,
        _ => Stand::Anywhere,
    }
}

impl Reading {
    /// The period that has just closed in `live`.
    pub fn of(live: &Live) -> Self {
        let bodies = bodies(live);
        let mut reading = Self {
            names: bodies.iter().map(|(_, body)| name(live, *body)).collect(),
            rows: vec![Row::default(); bodies.len()],
            groups: groups(live, &bodies),
        };
        let graph = live.graph_session().graph();
        let [trade] = graph.hyperedges(street::TRADE)[..] else {
            panic!("one street trade");
        };
        for group in &reading.groups {
            let node = |field| graph.node_attribute(group.node, field).map_or(0, whole);
            let trade = |field| {
                let value = graph.membership_attribute(trade, group.node, field);
                value.map_or(0, whole)
            };
            let deal = |total, stand| deal(total, &group.people, stand);
            let [_, paid, unearned, ..] = street::EVIDENCE.map(node);
            let pay = deal(paid.saturating_sub(unearned), Stand::AtWork);
            let lack = deal(node(street::GOES_SHORT), Stand::NoWage);
            let hours = deal(trade(street::GROUP_HOURS), Stand::NoWage);
            for (at, row) in reading.rows.iter_mut().enumerate() {
                let people = group.people[at];
                row.people.all += people.all;
                row.people.at_work += people.at_work;
                row.people.looking += people.looking;
                row.people.all_year += people.all_year;
                row.people.shut_out += people.shut_out;
                row.pay += pay[at];
                row.lack += lack[at];
                row.street_hours += hours[at];
                let [arrested, away, put_out] = group.done[at];
                row.arrested += arrested;
                row.away += away;
                row.put_out += put_out;
                for (all, people) in row.leaning.iter_mut().zip(group.sides[at]) {
                    *all += people;
                }
            }
            for class in graph.hyperedges_of(group.node, "CLASS").unwrap_or_default() {
                let relation = graph.hyperedge_attribute(class, "class/relation");
                let stand = stand_of(relation.expect("a class's relation"));
                let of = |field| {
                    let value = graph.membership_attribute(class, group.node, field);
                    deal(value.map_or(0, whole), stand)
                };
                for (row, part) in reading.rows.iter_mut().zip(of("class/without")) {
                    row.without += part;
                }
            }
        }
        reading
    }

    /// The votes of an election's contests by nation: for the body's holder and against it.
    pub fn votes(&self, live: &Live, contests: &[ContestPage]) -> Option<Vec<[u64; 2]>> {
        let review = live.material().county_review()?;
        let mut votes = vec![[0; 2]; self.names.len()];
        for contest in contests {
            for row in contest.rows.iter().filter_map(|row| row.get().ok()) {
                let at = usize::try_from(row.key.group).expect("a group's place");
                let id = review.config().groups[at].group_id;
                let people = self
                    .groups
                    .iter()
                    .find(|group| group.principal.as_bytes() == id)
                    .map_or(&[][..], |group| &group.people[..]);
                let stand = if row.key.at_work > 0 {
                    Stand::AtWork
                } else if row.key.seeking > 0 {
                    Stand::Looking
                } else {
                    Stand::Anywhere
                };
                for (which, count) in [row.kept, row.switched].into_iter().enumerate() {
                    for (all, part) in votes.iter_mut().zip(deal(count, people, stand)) {
                        all[which] += part;
                    }
                }
            }
        }
        Some(votes)
    }

    /// One line a nation.
    pub fn lines(&self, period: u64) -> Vec<String> {
        let line = |(name, row): (&String, &Row)| {
            let People {
                all,
                at_work,
                looking,
                all_year,
                shut_out,
            } = row.people;
            let leaning: Vec<String> = LEANINGS
                .iter()
                .zip(row.leaning)
                .map(|(field, people)| format!("{} {people}", field.trim_start_matches("class/")))
                .collect();
            format!(
                "NATION {period} {name} people {all} work {at_work} looking {looking} year {all_year} shut-out {shut_out} \
                 pay {} lack {} without {} street {} arrested {} away {} put-out {} {}",
                row.pay,
                row.lack,
                row.without,
                row.street_hours,
                row.arrested,
                row.away,
                row.put_out,
                leaning.join(" ")
            )
        };
        self.names.iter().zip(&self.rows).map(line).collect()
    }
}

#[test]
fn a_figure_is_dealt_in_whole_ones_by_who_stands_there_and_nothing_is_lost() {
    let people = |at_work, looking, shut_out| People {
        all: 1_000,
        at_work,
        looking,
        all_year: 0,
        shut_out,
    };
    let nations = [people(600, 30, 70), people(300, 0, 0), people(100, 10, 0)];
    assert_eq!(deal(10, &nations, Stand::AtWork), [6, 3, 1]);
    // 7 over 30 and 10 is 5.25 and 1.75: the larger remainder takes the last one.
    assert_eq!(deal(7, &nations, Stand::Looking), [5, 0, 2]);
    assert_eq!(deal(11, &nations, Stand::NoWage), [10, 0, 1]);
    assert_eq!(deal(4, &nations, Stand::ShutOut), [4, 0, 0]);
    // Where nobody stands, the group's people share it.
    let idle = [people(0, 0, 0), people(0, 0, 0)];
    assert_eq!(deal(5, &idle, Stand::Looking), [3, 2]);
    assert_eq!(deal(5, &[People::default()], Stand::Looking), [0]);
}
