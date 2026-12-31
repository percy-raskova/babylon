//! The class hypergraph of one county as the scene draws it.
//!
//! [`ClassScene::of`] is a pure mapping of one committed reading. A node stands for a class,
//! a workforce group, a named owner or the other owners together. A hyperedge stands for one
//! workforce group, or one owner, and joins it to each class that shares households with it.
//! The layout places what [`ClassScene::layout`] returns, and the scene draws the nodes and
//! the hyperedges of this value.
//!
//! A class is in the scene when a household stands in it: the reader counts a household
//! into a class when any amount of the household there is not zero. Persons do not decide.
//! The ownership and the public revenue are relations of money, and the engine reads no
//! person into them, so a class can hold households and an income with no person. Such a
//! class is sized by its income against the largest income of a class ([`money_size`]), so
//! its hull shows and its label reads its income. A class with no household has no node:
//! [`ClassScene::empty`] names it, and the overlay says so in one line
//! ([`ClassScene::empty_note`]).
//!
//! The scene also holds the flows of ADR322's bridge, from amounts the reading carries and
//! nothing else: each class's hours worked (`hours`, value produced) into the county's
//! production, and the hours it commanded back through wages (`hours_commanded_micros`, value
//! received) out of it. The gap between the two is the transfer the picture shows; no flow is
//! apportioned from one class to another. Each owner's distributions flow out of production to
//! its node, in money, since the reading carries no hours for them, and so does each class's
//! income. Hours and money are two streams with no rate between them (ADR317 R1): a flow names
//! its medium ([`FlowMedium`]), and its width is set against flows of that medium alone.
//!
//! A class's imperial rent (ADR365: the hours it commands through wages past the hours it
//! gives) flows in from [`FlowEnd::Periphery`], the edge of the picture, where the labour that
//! pays it is worked.
//!
//! The known-only view maps the public reading ([`ClassScene::of_public`]): the same class
//! nodes, the workforce groups by function, and every owner as one node that names no
//! company. One line names what that reading withholds ([`ClassScene::withheld_note`]).
//!
//! The seam for the industry layer is here. A production relation of the supply chain is one
//! more [`EdgeKind`], with nodes and hyperedges added to the same [`ClassScene`]. A strike
//! path is then a set of hyperedge ids that the scene lights. Neither exists yet.

use babylon_persistence::observer_reader::{
    ClassLinkTarget, ClassNode, ClassOrientation, ClassRelation, CountyClassGraph, OwnersAggregate,
    PublicClassGraph, PublicLinkTarget, WorkforceGroup, WorkforceGroupKey, WorkplacePlacement,
};

use crate::class_graph::read::ClassGraph;
use crate::class_layout::{LayoutEdge, LayoutGraph, LayoutGraphError, LayoutNode, NodeKind};
use crate::human_numbers;

/// The share of the largest class that the largest owner takes as its size weight.
///
/// Designed, for display only. Persons and money have no common unit, so the distributions
/// of the owners are set against each other, and the largest owner stands at one sixteenth
/// of the area of the largest class.
const OWNER_SIZE_DIVISOR: u128 = 16;

/// Millionths of an hour in one hour: the unit of the reading's hours commanded.
const MICROS_PER_HOUR: u128 = 1_000_000;

/// What a hyperedge of the scene stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum EdgeKind {
    /// The households of the joined classes work in one workforce group.
    Workforce,
    /// The households of the joined classes hold a claim on one owner.
    Ownership,
}

/// One node of the scene.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SceneNode {
    /// The stable id of the node, which the layout also uses.
    pub(crate) id: String,
    /// What the node stands for.
    pub(crate) kind: NodeKind,
    /// The relation of a class node; `None` for every other kind.
    pub(crate) class: Option<ClassRelation>,
    /// The size weight the layout takes its radius from.
    pub(crate) size: u64,
    /// The name the label shows.
    pub(crate) name: String,
    /// The measured amount the label shows under the name, with its unit.
    pub(crate) measure: String,
    /// The hours a class worked and the hours it commanded through wages, which the label
    /// shows under the measure; `None` for every other kind.
    pub(crate) hours: Option<String>,
}

/// One member of a hyperedge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SceneSpoke {
    /// The id of the member node.
    pub(crate) node: String,
    /// The households the member shares with the hyperedge. The anchor of the hyperedge, its
    /// workforce group or its owner, carries the weight of the whole hyperedge.
    pub(crate) households: u64,
}

/// One hyperedge of the scene: a workforce group or an owner, and the classes linked to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SceneEdge {
    /// The stable id of the hyperedge, which the layout also uses.
    pub(crate) id: String,
    /// What the hyperedge stands for.
    pub(crate) kind: EdgeKind,
    /// The anchor first, then each linked class in class order.
    pub(crate) spokes: Vec<SceneSpoke>,
    /// The households of every link of the hyperedge, added.
    pub(crate) weight: u64,
}

/// What a flow of the scene carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum FlowKind {
    /// The hours a class worked, into the county's production (ADR322: value produced).
    Worked,
    /// The hours a class commanded back through wages, out of the county's production
    /// (ADR322 H1 and H4: value received).
    Commanded,
    /// An owner's distributions, out of the county's production, in money (ADR317 R1: money
    /// is its own stream, with no rate to hours).
    Distributed,
    /// A class's income, out of the county's production, in money: the money twin of the hours
    /// it commanded back.
    Income,
    /// The hours a class commands past the hours it gives (ADR365: its imperial rent), in from
    /// the periphery beyond the county.
    Rent,
    /// The part of a class's won raise past the clock (ADR366): money the rent share already
    /// holds, so paid out of imperial rent, in from the periphery beyond the county.
    WonFromRent,
    /// The rest of a class's won raise, inside the clock: money out of the owners' profit, out
    /// of the county's production.
    WonFromProfit,
}

/// What a flow carries, as the eye tells it by its colour: hours, money or commodities.
///
/// Each medium has its own colour and its own scale of width. Hours and money have no rate
/// between them (ADR317 R1), so a width is only ever set against flows of its own medium.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum FlowMedium {
    Hours,
    Money,
    /// Commodities in their own units. The class reading carries no flow of commodities yet,
    /// so no flow of the scene is of this medium; its colour is kept apart for when one is.
    Commodities,
}

/// The figure a flow carries, in the unit of its medium.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FlowAmount {
    /// Millionths of an hour.
    Hours(u128),
    /// Millionths of the currency unit.
    Money(u64),
}

impl FlowAmount {
    /// The medium of the figure.
    pub(crate) const fn medium(self) -> FlowMedium {
        match self {
            Self::Hours(_) => FlowMedium::Hours,
            Self::Money(_) => FlowMedium::Money,
        }
    }

    /// The figure in the unit of its medium.
    pub(crate) fn figure(self) -> u128 {
        match self {
            Self::Hours(micro_hours) => micro_hours,
            Self::Money(micros) => u128::from(micros),
        }
    }
}

/// One end of a flow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FlowEnd {
    /// A node of the scene, by its id.
    Node(String),
    /// The county's production: where its workforce groups stand.
    Production,
    /// The periphery beyond the county, whose labour the imperial rent commands: the edge of
    /// the picture.
    Periphery,
}

/// One flow of the scene: an arrow between a node and the county's production.
///
/// A flow apportions nothing between classes: each class's hours go into production and come
/// back out of it, and the gap between the two is what the picture shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SceneFlow {
    /// The stable id of the flow.
    pub(crate) id: String,
    pub(crate) kind: FlowKind,
    pub(crate) from: FlowEnd,
    pub(crate) to: FlowEnd,
    /// The class whose hours or income flow; `None` for distributions.
    pub(crate) class: Option<ClassRelation>,
    /// The figure that flows, in the unit of its medium.
    pub(crate) amount: FlowAmount,
}

impl SceneFlow {
    /// What the flow carries.
    pub(crate) const fn medium(&self) -> FlowMedium {
        self.amount.medium()
    }
}

/// The nodes and the hyperedges of one county's class hypergraph.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ClassScene {
    pub(crate) nodes: Vec<SceneNode>,
    pub(crate) edges: Vec<SceneEdge>,
    /// The flows of hours and of money, each class's in class order (worked, commanded,
    /// income, rent), then the distributions in the order of the owners.
    pub(crate) flows: Vec<SceneFlow>,
    /// The classes no household stands in this period, in class order. They have no node.
    pub(crate) empty: Vec<ClassRelation>,
    /// What the public reading withholds as the figures of one household, one workplace or
    /// one company; `None` in the full view.
    pub(crate) withheld: Option<Withheld>,
}

/// What the public reading withholds, as its counts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Withheld {
    pub(crate) classes: Vec<ClassRelation>,
    pub(crate) groups: u64,
    pub(crate) owners: u64,
}

/// The largest persons, income and distributions of a reading, which size its nodes.
#[derive(Clone, Copy)]
struct Scale {
    class: u64,
    income: u64,
    distribution: u64,
}

impl Scale {
    fn of<'a>(classes: impl Iterator<Item = &'a ClassNode> + Clone, distributions: &[u64]) -> Self {
        let held = classes.filter(|class| class.households > 0);
        Self {
            class: held.clone().map(|class| class.persons).max().unwrap_or(0),
            income: held.map(|class| class.income_micros).max().unwrap_or(0),
            distribution: distributions.iter().copied().max().unwrap_or(0),
        }
    }

    fn owner(self, distributions: u64) -> u64 {
        owner_size(distributions, self.distribution, self.class)
    }
}

impl ClassScene {
    /// The scene of a reading of either view.
    pub(crate) fn of_reading(graph: &ClassGraph) -> Self {
        match graph {
            ClassGraph::Full(graph) => Self::of(graph),
            ClassGraph::Public(graph) => Self::of_public(graph),
        }
    }

    /// The scene of the full view's reading.
    pub(crate) fn of(graph: &CountyClassGraph) -> Self {
        let distributions: Vec<u64> = graph
            .owners
            .iter()
            .map(|owner| owner.distributions_micros)
            .chain(graph.other_owners.map(|rest| rest.distributions_micros))
            .collect();
        let scale = Scale::of(graph.classes.iter(), &distributions);
        let mut scene = Self::default();
        scene.add_classes(&graph.classes, scale);
        for group in &graph.workforces {
            let target = ClassLinkTarget::Workforce(group.key);
            scene.add_group(group, full_spokes(graph, &target));
        }
        for owner in &graph.owners {
            let anchor = format!("owner:{}", owner.company);
            scene.nodes.push(SceneNode {
                id: anchor.clone(),
                kind: NodeKind::Owner,
                class: None,
                size: scale.owner(owner.distributions_micros),
                name: owner.label.clone().unwrap_or_else(|| owner.company.clone()),
                measure: distributed(owner.distributions_micros),
                hours: None,
            });
            let target = ClassLinkTarget::Owner(owner.company.clone());
            let id = format!("owns:{}", owner.company);
            scene.join(
                id,
                EdgeKind::Ownership,
                anchor.clone(),
                full_spokes(graph, &target),
            );
            scene.distribute(&anchor, owner.distributions_micros);
        }
        if let Some(rest) = graph.other_owners {
            scene.nodes.push(SceneNode {
                id: OTHER_OWNERS_ID.into(),
                kind: NodeKind::OtherOwners,
                class: None,
                size: scale.owner(rest.distributions_micros),
                name: format!(
                    "{} other owners",
                    human_numbers::grouped(rest.companies.into())
                ),
                measure: distributed(rest.distributions_micros),
                hours: None,
            });
            scene.join(
                "owns:other".into(),
                EdgeKind::Ownership,
                OTHER_OWNERS_ID.into(),
                full_spokes(graph, &ClassLinkTarget::OtherOwners),
            );
            scene.distribute(OTHER_OWNERS_ID, rest.distributions_micros);
        }
        scene
    }

    /// The scene of the known-only view's reading: the class totals, the workforce groups by
    /// function and every owner as one node. It names no company.
    pub(crate) fn of_public(graph: &PublicClassGraph) -> Self {
        let distributions: Vec<u64> = graph
            .owners
            .iter()
            .map(|owners| owners.distributions_micros)
            .collect();
        let scale = Scale::of(graph.classes.iter(), &distributions);
        let mut scene = Self {
            withheld: Some(Withheld {
                classes: graph.withheld_classes.clone(),
                groups: graph.withheld_groups,
                owners: graph.withheld_owners,
            }),
            ..Self::default()
        };
        scene.add_classes(&graph.classes, scale);
        let spokes = |target: PublicLinkTarget| -> Vec<SceneSpoke> {
            graph
                .links
                .iter()
                .filter(|link| link.target == target)
                .map(|link| SceneSpoke {
                    node: class_id(link.class),
                    households: link.households,
                })
                .collect()
        };
        for group in &graph.workforces {
            scene.add_group(group, spokes(PublicLinkTarget::Workforce(group.key)));
        }
        if let Some(OwnersAggregate {
            companies,
            distributions_micros,
            ..
        }) = graph.owners
        {
            scene.nodes.push(SceneNode {
                id: ALL_OWNERS_ID.into(),
                kind: NodeKind::OtherOwners,
                class: None,
                size: scale.owner(distributions_micros),
                name: format!(
                    "All owners · {} companies",
                    human_numbers::grouped(companies.into())
                ),
                measure: distributed(distributions_micros),
                hours: None,
            });
            scene.join(
                "owns:all".into(),
                EdgeKind::Ownership,
                ALL_OWNERS_ID.into(),
                spokes(PublicLinkTarget::Owners),
            );
            scene.distribute(ALL_OWNERS_ID, distributions_micros);
        }
        scene
    }

    /// Adds a node and its flows for each class a household stands in, and names each other
    /// class as empty: the hours it worked, the hours it commanded back, its income in money
    /// and its imperial rent from the periphery, each where it is above zero.
    fn add_classes(&mut self, classes: &[ClassNode], scale: Scale) {
        for class in classes {
            // A link counts households that stand in its class, so no link of the reading
            // joins a class that is left out here.
            if class.households == 0 {
                self.empty.push(class.relation);
                continue;
            }
            let id = class_id(class.relation);
            self.nodes.push(SceneNode {
                id: id.clone(),
                kind: NodeKind::Class,
                class: Some(class.relation),
                size: class_size(class, scale.income, scale.class),
                name: class_name(class.relation).into(),
                measure: class_measure(class),
                hours: Some(class_hours(class)),
            });
            let worked = u128::from(class.hours) * MICROS_PER_HOUR;
            let commanded = u128::from(class.hours_commanded_micros);
            let rent = class.imperial_rent_micros.map_or(0, u128::from);
            let (won_from_rent, won_from_profit) = won_raise_parts(class);
            for (kind, amount, from, to) in [
                (
                    FlowKind::Worked,
                    FlowAmount::Hours(worked),
                    FlowEnd::Node(id.clone()),
                    FlowEnd::Production,
                ),
                (
                    FlowKind::Commanded,
                    FlowAmount::Hours(commanded),
                    FlowEnd::Production,
                    FlowEnd::Node(id.clone()),
                ),
                (
                    FlowKind::Income,
                    FlowAmount::Money(class.income_micros),
                    FlowEnd::Production,
                    FlowEnd::Node(id.clone()),
                ),
                (
                    FlowKind::Rent,
                    FlowAmount::Hours(rent),
                    FlowEnd::Periphery,
                    FlowEnd::Node(id.clone()),
                ),
                (
                    FlowKind::WonFromRent,
                    FlowAmount::Money(won_from_rent),
                    FlowEnd::Periphery,
                    FlowEnd::Node(id.clone()),
                ),
                (
                    FlowKind::WonFromProfit,
                    FlowAmount::Money(won_from_profit),
                    FlowEnd::Production,
                    FlowEnd::Node(id.clone()),
                ),
            ] {
                // Nothing flows, so no arrow: the label still reads the zero.
                if amount.figure() == 0 {
                    continue;
                }
                self.flows.push(SceneFlow {
                    id: format!("{}:{}", flow_tag(kind), class.relation.tag()),
                    kind,
                    from,
                    to,
                    class: Some(class.relation),
                    amount,
                });
            }
        }
    }

    /// Adds the node of a workforce group and its hyperedge to the classes of `spokes`.
    fn add_group(&mut self, group: &WorkforceGroup, spokes: Vec<SceneSpoke>) {
        let anchor = workforce_id(group.key);
        self.nodes.push(SceneNode {
            id: anchor.clone(),
            kind: NodeKind::WorkforceGroup,
            class: None,
            size: group.employed,
            name: workforce_name(group.key),
            measure: format!("{} employed", human_numbers::grouped(group.employed.into())),
            hours: None,
        });
        let id = format!("works:{}", workforce_tag(group.key));
        self.join(id, EdgeKind::Workforce, anchor, spokes);
    }

    /// Adds the flow of an owner's distributions from production to its node. An owner that
    /// distributed nothing has no arrow.
    fn distribute(&mut self, owner: &str, distributions: u64) {
        if distributions == 0 {
            return;
        }
        self.flows.push(SceneFlow {
            id: format!("{}:{owner}", flow_tag(FlowKind::Distributed)),
            kind: FlowKind::Distributed,
            from: FlowEnd::Production,
            to: FlowEnd::Node(owner.into()),
            class: None,
            amount: FlowAmount::Money(distributions),
        });
    }

    /// Adds the hyperedge that joins `anchor` to the classes of `classes`. An anchor that no
    /// class is linked to gets no hyperedge: a relation that joins no class is not drawn.
    fn join(&mut self, id: String, kind: EdgeKind, anchor: String, classes: Vec<SceneSpoke>) {
        if classes.is_empty() {
            return;
        }
        let weight = classes
            .iter()
            .fold(0_u64, |sum, spoke| sum.saturating_add(spoke.households));
        let mut spokes = vec![SceneSpoke {
            node: anchor,
            households: weight,
        }];
        spokes.extend(classes);
        self.edges.push(SceneEdge {
            id,
            kind,
            spokes,
            weight,
        });
    }

    /// The one line that names the classes with no household; `None` when every class has
    /// one. The scene is Wayne County's.
    pub(crate) fn empty_note(&self) -> Option<String> {
        let (last, rest) = self.empty.split_last()?;
        Some(format!(
            "No one reads {} in Wayne this period",
            named_classes(rest, *last)
        ))
    }

    /// The one line that names what the public reading withholds; `None` in the full view
    /// and when it withholds nothing.
    pub(crate) fn withheld_note(&self) -> Option<String> {
        let withheld = self.withheld.as_ref()?;
        let mut parts = Vec::new();
        if let Some((last, rest)) = withheld.classes.split_last() {
            parts.push(named_classes(rest, *last));
        }
        if withheld.groups > 0 {
            parts.push(counted(
                withheld.groups,
                "workforce group",
                "workforce groups",
            ));
        }
        if withheld.owners > 0 {
            parts.push(counted(withheld.owners, "owner", "owners"));
        }
        if parts.is_empty() {
            return None;
        }
        Some(format!(
            "Withheld as the figures of one household or one company: {}",
            parts.join("; ")
        ))
    }

    /// The lines that say what the arrows show; `None` while the scene has no flow.
    pub(crate) fn flows_note(&self) -> Option<String> {
        if self.flows.is_empty() {
            return None;
        }
        let has = |kind: FlowKind| self.flows.iter().any(|flow| flow.kind == kind);
        let mut note = String::from(
            "Arrows meet at the county's production, among its workforce groups: in, the hours \
             a class worked; out, the hours it commanded back through wages. Red carries hours, \
             gold carries money, and each width is set on its own medium's scale: no rate joins \
             an hour to a dollar.",
        );
        if has(FlowKind::Income) || has(FlowKind::Distributed) {
            note.push_str(
                "\nGold arrows carry each class's income and the owners' distributions, in \
                 dollars.",
            );
        }
        if has(FlowKind::Rent) {
            note.push_str(
                "\nTendrils from the edge carry imperial rent: the hours a class commands past the \
                 hours it gives, drawn in from the periphery.",
            );
        }
        if has(FlowKind::WonFromRent) || has(FlowKind::WonFromProfit) {
            note.push_str(
                "\nA won raise reaches its class twice: the part past the clock as a gold tendril \
                 from the edge, paid out of imperial rent; the rest as a gold arc out of \
                 production, paid out of the owners' profit.",
            );
        }
        Some(note)
    }

    /// The overlay's note: what the public reading withholds and which classes no household stands
    /// in, one line each; `None` when there is nothing to say. What the arrows show is told by a box.
    pub(crate) fn note(&self) -> Option<String> {
        let lines: Vec<String> = [self.withheld_note(), self.empty_note()]
            .into_iter()
            .flatten()
            .collect();
        (!lines.is_empty()).then(|| lines.join("\n"))
    }

    /// The graph the layout places.
    ///
    /// # Errors
    ///
    /// Returns a [`LayoutGraphError`] when the reading names one owner twice, or links one
    /// class to one target twice.
    pub(crate) fn layout(&self) -> Result<LayoutGraph, LayoutGraphError> {
        LayoutGraph::try_new(
            self.nodes.iter().map(|node| LayoutNode {
                id: node.id.clone(),
                kind: node.kind,
                size: node.size,
            }),
            self.edges.iter().map(|edge| LayoutEdge {
                id: edge.id.clone(),
                members: edge.spokes.iter().map(|spoke| spoke.node.clone()).collect(),
                weight: edge.weight,
            }),
        )
    }
}

/// The classes linked to `target` in the full reading, in class order.
fn full_spokes(graph: &CountyClassGraph, target: &ClassLinkTarget) -> Vec<SceneSpoke> {
    graph
        .links
        .iter()
        .filter(|link| &link.target == target)
        .map(|link| SceneSpoke {
            node: class_id(link.class),
            households: link.households,
        })
        .collect()
}

/// The names of `rest` and `last`, as one phrase: "A, B or C".
fn named_classes(rest: &[ClassRelation], last: ClassRelation) -> String {
    let last = class_name(last);
    if rest.is_empty() {
        return last.to_owned();
    }
    let rest: Vec<_> = rest.iter().copied().map(class_name).collect();
    format!("{} or {last}", rest.join(", "))
}

fn counted(count: u64, one: &str, many: &str) -> String {
    format!(
        "{} {}",
        human_numbers::grouped(count.into()),
        if count == 1 { one } else { many }
    )
}

/// The word that starts the id of a flow of this kind.
const fn flow_tag(kind: FlowKind) -> &'static str {
    match kind {
        FlowKind::Worked => "worked",
        FlowKind::Commanded => "commanded",
        FlowKind::Distributed => "distributed",
        FlowKind::Income => "income",
        FlowKind::Rent => "rent",
        FlowKind::WonFromRent => "won-from-rent",
        FlowKind::WonFromProfit => "won-from-profit",
    }
}

/// A class's won raise in two parts, in micro-dollars: the part past the clock, which the rent
/// share already holds and imperial rent pays, and the rest, out of the owners' profit. Both
/// are 0 for a class the reading did not weigh (the public view, or a period kept before the
/// orientation weighed it).
fn won_raise_parts(class: &ClassNode) -> (u64, u64) {
    class.survival.as_ref().map_or((0, 0), |survival| {
        let won = survival.now.won_raise_micros;
        let in_rent = survival.won_raise_in_rent_micros.min(won);
        (in_rent, won - in_rent)
    })
}

/// The hours a class worked and commanded through wages, as its label shows them.
fn class_hours(class: &ClassNode) -> String {
    format!(
        "{} h worked · {} h commanded through wages",
        human_numbers::grouped(class.hours.into()),
        human_numbers::micro_hours_to_hour(class.hours_commanded_micros.into())
    )
}

/// The id of the node of every owner in the known-only view.
const ALL_OWNERS_ID: &str = "owners:all";

/// The id of the node of the owners too small to name.
const OTHER_OWNERS_ID: &str = "owners:other";

/// The size weight of an owner with these distributions, against the largest distribution
/// of the reading and the persons of its largest class.
fn owner_size(distributions: u64, largest_distribution: u64, largest_class: u64) -> u64 {
    if largest_distribution == 0 {
        return 0;
    }
    let scaled = u128::from(distributions) * u128::from(largest_class)
        / (u128::from(largest_distribution) * OWNER_SIZE_DIVISOR);
    u64::try_from(scaled).unwrap_or(u64::MAX)
}

/// The size weight of a class that holds households: its persons, or for a class of money
/// with no person, [`money_size`].
fn class_size(class: &ClassNode, largest_income: u64, largest_class: u64) -> u64 {
    if class.persons > 0 {
        class.persons
    } else {
        money_size(class.income_micros, largest_income, largest_class)
    }
}

/// The size weight of a class of money with this income, against the largest income of a
/// class of the reading and the persons of its largest class.
///
/// Designed, for display only. Persons and money have no common unit, so the class of money
/// takes the share of the largest class that its income is of the largest income of a class.
/// A class with the largest income stands as large as the largest class.
fn money_size(income: u64, largest_income: u64, largest_class: u64) -> u64 {
    if largest_income == 0 {
        return 0;
    }
    let scaled = u128::from(income) * u128::from(largest_class) / u128::from(largest_income);
    u64::try_from(scaled).unwrap_or(u64::MAX)
}

/// The measured amount under the name of a class that holds households.
///
/// A class of persons shows its persons. A relation of money holds no person, and shows its
/// income. A class with neither shows the households that stand in it. The reader counts the
/// household nodes of the graph, each a household group (ADR342), so the words say so. A class
/// whose body stored an imperial rent above zero (ADR365) adds it, in hours to the nearest hour.
/// Once the orientation has read its households, a second line counts its persons by where they
/// survive (ledger 1.2).
fn class_measure(class: &ClassNode) -> String {
    let amount = class_amount(class);
    let measure = match class.imperial_rent_micros {
        Some(rent) if rent > 0 => format!(
            "{amount} · {} hours of imperial rent",
            human_numbers::micro_hours_to_hour(rent.into())
        ),
        _ => amount,
    };
    match orientation_line(&class.orientation) {
        Some(line) => format!("{measure}\n{line}"),
        None => measure,
    }
}

/// The persons of a class by where their households survive, the corners with anyone in them;
/// none while the orientation has read no household of the class.
pub(crate) fn orientation_line(orientation: &ClassOrientation) -> Option<String> {
    let parts: Vec<String> = [
        (orientation.liberal, "liberal"),
        (orientation.fascist, "fascist"),
        (orientation.revolutionary, "revolutionary"),
        (orientation.stranded, "stranded"),
    ]
    .into_iter()
    .filter(|(persons, _)| *persons > 0)
    .map(|(persons, corner)| format!("{} {corner}", human_numbers::grouped(persons.into())))
    .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// The class's own amount: persons, else income, else households.
fn class_amount(class: &ClassNode) -> String {
    if class.persons > 0 {
        format!("{} persons", human_numbers::grouped(class.persons.into()))
    } else if class.income_micros > 0 {
        format!(
            "{} income",
            human_numbers::currency_to_dollar(class.income_micros.into())
        )
    } else {
        format!(
            "{} household groups",
            human_numbers::grouped(class.households.into())
        )
    }
}

/// Distributions in millionths of the currency unit, as the label shows them.
fn distributed(micros: u64) -> String {
    format!(
        "{} distributed",
        human_numbers::currency_to_dollar(micros.into())
    )
}

/// The id of the node of a class.
pub(crate) fn class_id(relation: ClassRelation) -> String {
    format!("class:{}", relation.tag())
}

/// The function and the placement of a workforce group, as its ids end.
fn workforce_tag(key: WorkforceGroupKey) -> String {
    let function = key
        .function
        .map_or("unknown", |function| function.source_key());
    let placement = match key.placement {
        WorkplacePlacement::InCounty => "in-county",
        WorkplacePlacement::OutsideCounty => "outside-county",
        WorkplacePlacement::Unknown => "unknown",
    };
    format!("{function}:{placement}")
}

/// The id of the node of a workforce group.
pub(crate) fn workforce_id(key: WorkforceGroupKey) -> String {
    format!("workforce:{}", workforce_tag(key))
}

/// The name of a workforce group as the scene shows it.
fn workforce_name(key: WorkforceGroupKey) -> String {
    let placement = match key.placement {
        WorkplacePlacement::InCounty => "in county",
        WorkplacePlacement::OutsideCounty => "outside county",
        WorkplacePlacement::Unknown => "site unknown",
    };
    key.function.map_or_else(
        || "Workplaces with no known site".into(),
        |function| format!("{} · {placement}", function.label()),
    )
}

/// The name of a class as the scene shows it.
pub(crate) const fn class_name(relation: ClassRelation) -> &'static str {
    match relation {
        ClassRelation::Proletariat => "Proletariat",
        ClassRelation::LabourAristocracy => "Labor aristocracy",
        ClassRelation::LabourReserve => "Labor reserve",
        ClassRelation::Lumpen => "Lumpen",
        ClassRelation::Ownership => "Ownership",
        ClassRelation::PublicRevenue => "Public revenue",
    }
}

/// What the people whom the class rules count in a class are called. Whoever owns shares has a part in the ownership of
/// the class screen, but the persons it counts are those who work for themselves (ADR425 C2.1): the petty bourgeois.
pub(crate) const fn people_name(relation: ClassRelation) -> &'static str {
    match relation {
        ClassRelation::Ownership => "Petty bourgeois",
        _ => class_name(relation),
    }
}

#[cfg(test)]
pub(crate) mod fixture {
    use babylon_kernel::economic_identity::EconomicFunction;
    use babylon_persistence::observer_reader::{
        ClassLink, ClassLinkTarget, ClassNode, ClassOrientation, ClassRelation, CountyClassGraph,
        OtherOwners, OwnerNode, OwnersAggregate, PublicClassGraph, PublicClassLink,
        PublicLinkTarget, WorkforceGroup, WorkforceGroupKey, WorkplacePlacement,
    };

    use crate::class_graph::read;

    pub(crate) const MAKING: WorkforceGroupKey = WorkforceGroupKey {
        function: Some(EconomicFunction::Manufacturing),
        placement: WorkplacePlacement::InCounty,
    };
    pub(crate) const CARE: WorkforceGroupKey = WorkforceGroupKey {
        function: Some(EconomicFunction::HouseholdServices),
        placement: WorkplacePlacement::OutsideCounty,
    };
    pub(crate) const UNPLACED: WorkforceGroupKey = WorkforceGroupKey {
        function: None,
        placement: WorkplacePlacement::Unknown,
    };

    fn class(relation: ClassRelation, persons: u64) -> ClassNode {
        ClassNode {
            relation,
            households: persons / 2,
            persons,
            hours: 0,
            income_micros: 0,
            hours_commanded_micros: 0,
            hours_given_micros: None,
            imperial_rent_micros: None,
            survival: None,
            banded: None,
            orientation: ClassOrientation::default(),
        }
    }

    fn group(key: WorkforceGroupKey, employed: u64) -> WorkforceGroup {
        WorkforceGroup {
            key,
            workplaces: 3,
            households: employed,
            employed,
            left_out: 0,
            hours: 0,
            wages_micros: 0,
        }
    }

    fn link(class: ClassRelation, target: ClassLinkTarget, households: u64) -> ClassLink {
        ClassLink {
            class,
            target,
            households,
        }
    }

    /// The proletariat's hours worked and commanded through wages: it commands back fewer
    /// hours than it works.
    pub(crate) const PROLETARIAN_HOURS: (u64, u64) = (2_000_000, 1_500_000_000_000);
    /// The labour aristocracy's: it commands back more hours than it works.
    pub(crate) const ARISTOCRATIC_HOURS: (u64, u64) = (400_000, 600_000_000_000);

    /// Six classes, three workforce groups, two named owners and the other owners, with
    /// eight links. The unplaced group and the owner "idle-holdings" have no link. No
    /// household stands in the public revenue, so the scene leaves that class out. Only the
    /// two wage-selling classes work and command hours, as the class reading writes them.
    pub(crate) fn wayne_graph() -> CountyClassGraph {
        use ClassLinkTarget::{OtherOwners as Rest, Owner, Workforce};
        use ClassRelation::{
            LabourAristocracy, LabourReserve, Lumpen, Ownership, Proletariat, PublicRevenue,
        };
        let worked = |relation, persons, (hours, commanded)| ClassNode {
            hours,
            hours_commanded_micros: commanded,
            ..class(relation, persons)
        };
        CountyClassGraph {
            county: read::wayne(),
            households: 700_000,
            classes: [
                worked(Proletariat, 1_200_000, PROLETARIAN_HOURS),
                worked(LabourAristocracy, 300_000, ARISTOCRATIC_HOURS),
                class(LabourReserve, 150_000),
                class(Lumpen, 20_000),
                class(Ownership, 75_000),
                class(PublicRevenue, 0),
            ],
            workforces: vec![
                group(MAKING, 90_000),
                group(CARE, 40_000),
                group(UNPLACED, 12),
            ],
            owners: vec![
                OwnerNode {
                    company: "forge-motor".into(),
                    label: None,
                    households: 4_000,
                    distributions_micros: 8_000_000_000_000,
                },
                OwnerNode {
                    company: "idle-holdings".into(),
                    label: None,
                    households: 0,
                    distributions_micros: 2_000_000_000_000,
                },
            ],
            other_owners: Some(OtherOwners {
                companies: 412,
                households: 9_000,
                distributions_micros: 1_000_000_000_000,
            }),
            links: vec![
                link(Proletariat, Workforce(MAKING), 60_000),
                link(Proletariat, Workforce(CARE), 30_000),
                link(LabourAristocracy, Workforce(MAKING), 25_000),
                link(LabourAristocracy, Owner("forge-motor".into()), 500),
                link(LabourReserve, Workforce(MAKING), 5_000),
                link(Lumpen, Workforce(CARE), 10),
                link(Ownership, Owner("forge-motor".into()), 3_500),
                link(Ownership, Rest, 9_000),
            ],
            groups: Vec::new(),
            ties: Vec::new(),
        }
    }

    /// The county's public statistics over the same households: the totals of four classes,
    /// the lumpen withheld as one household's figures, one workforce group and every owner
    /// as one node.
    pub(crate) fn wayne_public() -> PublicClassGraph {
        use ClassRelation::{LabourAristocracy, Lumpen, Ownership, Proletariat};
        let full = wayne_graph();
        let link = |class, target, households| PublicClassLink {
            class,
            target,
            households,
        };
        PublicClassGraph {
            county: full.county,
            households: full.households,
            classes: full
                .classes
                .iter()
                .copied()
                .filter(|class| class.relation != Lumpen)
                .collect(),
            withheld_classes: vec![Lumpen],
            workforces: vec![full.workforces[0]],
            withheld_groups: 2,
            owners: Some(OwnersAggregate {
                companies: 414,
                households: 13_000,
                distributions_micros: 11_000_000_000_000,
            }),
            withheld_owners: 0,
            links: vec![
                link(Proletariat, PublicLinkTarget::Workforce(MAKING), 60_000),
                link(
                    LabourAristocracy,
                    PublicLinkTarget::Workforce(MAKING),
                    25_000,
                ),
                link(LabourAristocracy, PublicLinkTarget::Owners, 500),
                link(Ownership, PublicLinkTarget::Owners, 12_500),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use babylon_persistence::observer_reader::{
        ClassOrientation, ClassRelation, ClassSurvival, MovementStanding, SurvivalWeighing,
    };

    use super::fixture::{self, ARISTOCRATIC_HOURS, CARE, MAKING, PROLETARIAN_HOURS, UNPLACED};
    use super::{
        class_name, workforce_id, ClassScene, EdgeKind, FlowAmount, FlowEnd, FlowKind, FlowMedium,
        SceneEdge, SceneFlow, SceneNode, SceneSpoke,
    };
    use crate::class_layout::NodeKind;

    fn flow<'scene>(scene: &'scene ClassScene, id: &str) -> &'scene SceneFlow {
        scene
            .flows
            .iter()
            .find(|flow| flow.id == id)
            .unwrap_or_else(|| panic!("no flow {id}"))
    }

    fn production() -> FlowEnd {
        FlowEnd::Production
    }

    fn at(id: &str) -> FlowEnd {
        FlowEnd::Node(id.into())
    }

    fn node<'scene>(scene: &'scene ClassScene, id: &str) -> &'scene SceneNode {
        scene
            .nodes
            .iter()
            .find(|node| node.id == id)
            .unwrap_or_else(|| panic!("no node {id}"))
    }

    fn edge<'scene>(scene: &'scene ClassScene, id: &str) -> &'scene SceneEdge {
        scene
            .edges
            .iter()
            .find(|edge| edge.id == id)
            .unwrap_or_else(|| panic!("no hyperedge {id}"))
    }

    fn spoke(node: &str, households: u64) -> SceneSpoke {
        SceneSpoke {
            node: node.into(),
            households,
        }
    }

    #[test]
    fn each_class_group_and_owner_is_one_node_of_its_kind() {
        let scene = ClassScene::of(&fixture::wayne_graph());
        let kinds = |kind| scene.nodes.iter().filter(|node| node.kind == kind).count();
        assert_eq!(kinds(NodeKind::Class), 5);
        assert_eq!(kinds(NodeKind::WorkforceGroup), 3);
        assert_eq!(kinds(NodeKind::Owner), 2);
        assert_eq!(kinds(NodeKind::OtherOwners), 1);
        assert_eq!(scene.nodes.len(), 11);
        let classes: Vec<_> = scene.nodes.iter().filter_map(|node| node.class).collect();
        assert_eq!(
            classes,
            ClassRelation::ALL[..5],
            "the classes with a household, in declaration order"
        );
    }

    #[test]
    fn a_class_that_commands_more_hours_than_it_gives_shows_its_imperial_rent() {
        let mut graph = fixture::wayne_graph();
        graph.classes[0].imperial_rent_micros = Some(0);
        graph.classes[1].imperial_rent_micros = Some(7_400_000);
        let scene = ClassScene::of(&graph);
        assert_eq!(
            node(&scene, "class:labour-aristocracy").measure,
            "300,000 persons · 7 hours of imperial rent"
        );
        assert_eq!(
            node(&scene, "class:proletariat").measure,
            "1,200,000 persons",
            "a class with no rent shows none"
        );
    }

    #[test]
    fn a_class_shows_its_persons_by_where_they_survive_once_they_are_read() {
        let mut graph = fixture::wayne_graph();
        graph.classes[0].orientation = ClassOrientation {
            liberal: 900_000,
            stranded: 300_000,
            ..ClassOrientation::default()
        };
        let scene = ClassScene::of(&graph);
        let proletariat = node(&scene, "class:proletariat");
        assert_eq!(
            proletariat.measure,
            "1,200,000 persons\n900,000 liberal · 300,000 stranded"
        );
    }

    #[test]
    fn a_class_shows_its_name_and_its_persons() {
        let scene = ClassScene::of(&fixture::wayne_graph());
        let proletariat = node(&scene, "class:proletariat");
        assert_eq!(proletariat.name, "Proletariat");
        assert_eq!(proletariat.measure, "1,200,000 persons");
        assert_eq!(proletariat.size, 1_200_000);
        assert_eq!(proletariat.class, Some(ClassRelation::Proletariat));
        let names: Vec<_> = ClassRelation::ALL.map(class_name).to_vec();
        assert_eq!(
            names,
            [
                "Proletariat",
                "Labor aristocracy",
                "Labor reserve",
                "Lumpen",
                "Ownership",
                "Public revenue"
            ]
        );
    }

    #[test]
    fn a_class_with_no_household_is_left_out_of_the_scene_and_of_the_layout() {
        let mut graph = fixture::wayne_graph();
        // Wayne at period 1: no household reads the labour aristocracy, and no company has
        // paid an owner yet. Their links go with them.
        for index in [1, 4] {
            graph.classes[index].households = 0;
            graph.classes[index].persons = 0;
        }
        graph.links.retain(|link| {
            !matches!(
                link.class,
                ClassRelation::LabourAristocracy | ClassRelation::Ownership
            )
        });
        let scene = ClassScene::of(&graph);
        let classes: Vec<_> = scene.nodes.iter().filter_map(|node| node.class).collect();
        assert_eq!(
            classes,
            [
                ClassRelation::Proletariat,
                ClassRelation::LabourReserve,
                ClassRelation::Lumpen
            ]
        );
        assert_eq!(
            scene.empty,
            [
                ClassRelation::LabourAristocracy,
                ClassRelation::Ownership,
                ClassRelation::PublicRevenue
            ]
        );
        assert!(scene.nodes.iter().all(|node| node.measure != "0 persons"));
        let layout = scene.layout().expect("the scene is a graph");
        assert!(layout.nodes().all(|node| node.id != "class:ownership"));
        // An owner whose only classes are left out has no hyperedge, and keeps its node.
        assert!(scene
            .edges
            .iter()
            .all(|edge| edge.kind != EdgeKind::Ownership));
        assert_eq!(node(&scene, "owner:forge-motor").kind, NodeKind::Owner);
    }

    #[test]
    fn households_and_not_persons_decide_whether_a_class_is_in_the_scene() {
        let mut graph = fixture::wayne_graph();
        // The public revenue is a relation of money: the engine reads no person into it.
        graph.classes[5].households = 7;
        graph.classes[5].income_micros = 20_100_000_000_000;
        // The proletariat's income is ten times the public revenue's.
        graph.classes[0].income_micros = 201_000_000_000_000;
        // No household, whatever else the row says.
        graph.classes[3].households = 0;
        graph
            .links
            .retain(|link| link.class != ClassRelation::Lumpen);
        let scene = ClassScene::of(&graph);
        let public = node(&scene, "class:public-revenue");
        assert_eq!(public.name, "Public revenue");
        assert_eq!(public.measure, "$20,100,000 income");
        // A class of money takes the share of the largest class that its income is of the
        // largest income of a class, so its hull shows.
        assert_eq!(public.size, 1_200_000 / 10);
        assert_eq!(node(&scene, "class:proletariat").size, 1_200_000);
        assert_eq!(scene.empty, [ClassRelation::Lumpen]);
        // A class with households and neither a person nor an income shows its households.
        graph.classes[5].income_micros = 0;
        let scene = ClassScene::of(&graph);
        assert_eq!(
            node(&scene, "class:public-revenue").measure,
            "7 household groups"
        );
    }

    #[test]
    fn the_scene_names_its_empty_classes_in_one_line() {
        let mut graph = fixture::wayne_graph();
        assert_eq!(
            ClassScene::of(&graph).empty_note().as_deref(),
            Some("No one reads Public revenue in Wayne this period")
        );
        graph.classes[1].households = 0;
        graph
            .links
            .retain(|link| link.class != ClassRelation::LabourAristocracy);
        assert_eq!(
            ClassScene::of(&graph).empty_note().as_deref(),
            Some("No one reads Labor aristocracy or Public revenue in Wayne this period")
        );
        graph.classes[4].households = 0;
        graph
            .links
            .retain(|link| link.class != ClassRelation::Ownership);
        assert_eq!(
            ClassScene::of(&graph).empty_note().as_deref(),
            Some(
                "No one reads Labor aristocracy, Ownership or Public revenue in Wayne this \
                 period"
            )
        );
        graph.classes = graph.classes.map(|mut class| {
            class.households = 1;
            class
        });
        assert_eq!(ClassScene::of(&graph).empty_note(), None);
    }

    #[test]
    fn an_owner_shows_the_label_of_its_company_and_else_the_name_of_its_node() {
        let mut graph = fixture::wayne_graph();
        graph.owners[0].label = Some("Manufacturing · National 1".into());
        graph.owners[0].distributions_micros = 0;
        graph.owners[1].distributions_micros = 0;
        graph.other_owners = None;
        let scene = ClassScene::of(&graph);
        let forge = node(&scene, "owner:forge-motor");
        assert_eq!(forge.name, "Manufacturing · National 1");
        // No company paid an owner: each owner is a measured nothing, and says so.
        assert_eq!(forge.measure, "$0 distributed");
        assert_eq!(forge.size, 0);
        assert_eq!(node(&scene, "owner:idle-holdings").name, "idle-holdings");
    }

    #[test]
    fn a_workforce_group_shows_its_function_its_placement_and_its_employed() {
        let scene = ClassScene::of(&fixture::wayne_graph());
        let making = node(&scene, &workforce_id(MAKING));
        assert_eq!(making.id, "workforce:manufacturing:in-county");
        assert_eq!(making.name, "Manufacturing · in county");
        assert_eq!(making.measure, "90,000 employed");
        assert_eq!(making.size, 90_000);
        assert_eq!(making.class, None);
        let care = node(&scene, &workforce_id(CARE));
        assert_eq!(care.name, "Household services · outside county");
        let unplaced = node(&scene, &workforce_id(UNPLACED));
        assert_eq!(unplaced.id, "workforce:unknown:unknown");
        assert_eq!(unplaced.name, "Workplaces with no known site");
        assert_eq!(unplaced.measure, "12 employed");
    }

    #[test]
    fn an_owner_shows_its_distributions_and_takes_its_size_from_the_largest_class() {
        let scene = ClassScene::of(&fixture::wayne_graph());
        let forge = node(&scene, "owner:forge-motor");
        assert_eq!(forge.name, "forge-motor");
        assert_eq!(forge.measure, "$8,000,000 distributed");
        assert_eq!(
            super::distributed(1_285_714_290_000),
            "$1,285,714 distributed",
            "a label shows whole dollars"
        );
        // The largest owner stands at one sixteenth of the largest class.
        assert_eq!(forge.size, 1_200_000 / 16);
        assert_eq!(node(&scene, "owner:idle-holdings").size, 1_200_000 / 64);
        let rest = node(&scene, "owners:other");
        assert_eq!(rest.kind, NodeKind::OtherOwners);
        assert_eq!(rest.name, "412 other owners");
        assert_eq!(rest.measure, "$1,000,000 distributed");
        assert_eq!(rest.size, 1_200_000 / 128);
    }

    #[test]
    fn a_hyperedge_joins_a_group_or_an_owner_to_each_class_linked_to_it() {
        let scene = ClassScene::of(&fixture::wayne_graph());
        let making = edge(&scene, "works:manufacturing:in-county");
        assert_eq!(making.kind, EdgeKind::Workforce);
        assert_eq!(making.weight, 90_000);
        assert_eq!(
            making.spokes,
            [
                spoke("workforce:manufacturing:in-county", 90_000),
                spoke("class:proletariat", 60_000),
                spoke("class:labour-aristocracy", 25_000),
                spoke("class:labour-reserve", 5_000),
            ]
        );
        let forge = edge(&scene, "owns:forge-motor");
        assert_eq!(forge.kind, EdgeKind::Ownership);
        assert_eq!(
            forge.spokes,
            [
                spoke("owner:forge-motor", 4_000),
                spoke("class:labour-aristocracy", 500),
                spoke("class:ownership", 3_500),
            ]
        );
        let rest = edge(&scene, "owns:other");
        assert_eq!(
            rest.spokes,
            [
                spoke("owners:other", 9_000),
                spoke("class:ownership", 9_000)
            ]
        );
    }

    #[test]
    fn a_group_or_an_owner_with_no_linked_class_has_no_hyperedge() {
        let scene = ClassScene::of(&fixture::wayne_graph());
        let ids: Vec<_> = scene.edges.iter().map(|edge| edge.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "works:manufacturing:in-county",
                "works:household_services:outside-county",
                "owns:forge-motor",
                "owns:other"
            ]
        );
    }

    #[test]
    fn the_layout_graph_holds_each_node_and_each_hyperedge_of_the_scene() {
        let scene = ClassScene::of(&fixture::wayne_graph());
        let layout = scene.layout().expect("the fixture is a graph");
        let nodes: Vec<_> = layout.nodes().map(|node| node.id.clone()).collect();
        let mut expected: Vec<_> = scene.nodes.iter().map(|node| node.id.clone()).collect();
        expected.sort();
        assert_eq!(nodes, expected);
        for node in layout.nodes() {
            let drawn = self::node(&scene, &node.id);
            assert_eq!((node.kind, node.size), (drawn.kind, drawn.size));
        }
        assert_eq!(layout.edges().count(), 4);
        let making = layout
            .edges()
            .find(|edge| edge.id == "works:manufacturing:in-county")
            .expect("the hyperedge of the group");
        assert_eq!(making.weight, 90_000);
        assert_eq!(
            making.members,
            [
                "workforce:manufacturing:in-county",
                "class:proletariat",
                "class:labour-aristocracy",
                "class:labour-reserve"
            ]
        );
    }

    #[test]
    fn equal_readings_give_equal_scenes_and_a_new_amount_gives_another() {
        let graph = fixture::wayne_graph();
        assert_eq!(ClassScene::of(&graph), ClassScene::of(&graph.clone()));
        let mut grown = graph.clone();
        grown.classes[0].persons += 1;
        assert_ne!(ClassScene::of(&graph), ClassScene::of(&grown));
    }

    #[test]
    fn a_reading_with_no_owner_and_no_group_is_its_class_nodes_and_no_hyperedge() {
        let mut graph = fixture::wayne_graph();
        graph.workforces.clear();
        graph.owners.clear();
        graph.other_owners = None;
        graph.links.clear();
        let scene = ClassScene::of(&graph);
        assert_eq!(scene.nodes.len(), 5);
        assert_eq!(scene.edges, []);
        assert_eq!(scene.layout().expect("five nodes").edges().count(), 0);
    }

    #[test]
    fn a_reading_that_names_one_owner_twice_is_refused_by_the_layout() {
        let mut graph = fixture::wayne_graph();
        let again = graph.owners[0].clone();
        graph.owners.push(again);
        assert!(ClassScene::of(&graph).layout().is_err());
    }

    #[test]
    fn each_working_class_sends_its_hours_into_production_and_takes_its_hours_back() {
        let scene = ClassScene::of(&fixture::wayne_graph());
        let worked = flow(&scene, "worked:proletariat");
        assert_eq!(worked.kind, FlowKind::Worked);
        assert_eq!(
            (&worked.from, &worked.to),
            (&at("class:proletariat"), &production())
        );
        assert_eq!(worked.class, Some(ClassRelation::Proletariat));
        assert_eq!(
            worked.amount,
            FlowAmount::Hours(u128::from(PROLETARIAN_HOURS.0) * 1_000_000),
            "hours on the clock, in the millionths the hours commanded are read in"
        );
        let commanded = flow(&scene, "commanded:proletariat");
        assert_eq!(commanded.kind, FlowKind::Commanded);
        assert_eq!(
            (&commanded.from, &commanded.to),
            (&production(), &at("class:proletariat"))
        );
        assert_eq!(
            commanded.amount,
            FlowAmount::Hours(u128::from(PROLETARIAN_HOURS.1))
        );
        let aristocracy = flow(&scene, "commanded:labour-aristocracy");
        assert_eq!(
            aristocracy.amount,
            FlowAmount::Hours(u128::from(ARISTOCRATIC_HOURS.1))
        );
    }

    #[test]
    fn a_flow_joins_one_class_to_production_and_never_one_class_to_another() {
        let mut graph = fixture::wayne_graph();
        graph.classes[1].imperial_rent_micros = Some(7_400_000);
        let scene = ClassScene::of(&graph);
        for flow in &scene.flows {
            assert!(
                [&flow.from, &flow.to]
                    .iter()
                    .any(|end| matches!(end, FlowEnd::Production | FlowEnd::Periphery)),
                "{flow:?}"
            );
        }
    }

    #[test]
    fn a_class_with_no_hours_has_no_arrow_and_its_label_reads_both_numbers() {
        let scene = ClassScene::of(&fixture::wayne_graph());
        let hours: Vec<_> = scene
            .flows
            .iter()
            .filter(|flow| flow.kind != FlowKind::Distributed)
            .map(|flow| flow.id.as_str())
            .collect();
        assert_eq!(
            hours,
            [
                "worked:proletariat",
                "commanded:proletariat",
                "worked:labour-aristocracy",
                "commanded:labour-aristocracy"
            ]
        );
        assert_eq!(
            node(&scene, "class:proletariat").hours.as_deref(),
            Some("2,000,000 h worked · 1,500,000 h commanded through wages")
        );
        assert_eq!(
            node(&scene, "class:labour-aristocracy").hours.as_deref(),
            Some("400,000 h worked · 600,000 h commanded through wages")
        );
        assert_eq!(
            node(&scene, "class:labour-reserve").hours.as_deref(),
            Some("0 h worked · 0 h commanded through wages")
        );
        assert_eq!(
            node(&scene, "workforce:manufacturing:in-county").hours,
            None
        );
    }

    #[test]
    fn imperial_rent_flows_in_from_the_periphery_to_each_class_that_receives_it() {
        let mut graph = fixture::wayne_graph();
        graph.classes[0].imperial_rent_micros = Some(0);
        graph.classes[1].imperial_rent_micros = Some(7_400_000);
        let scene = ClassScene::of(&graph);
        let rent = flow(&scene, "rent:labour-aristocracy");
        assert_eq!(rent.kind, FlowKind::Rent);
        assert_eq!(
            (&rent.from, &rent.to),
            (&FlowEnd::Periphery, &at("class:labour-aristocracy"))
        );
        assert_eq!(rent.amount, FlowAmount::Hours(7_400_000));
        assert_eq!(rent.medium(), FlowMedium::Hours);
        let rents: Vec<_> = scene
            .flows
            .iter()
            .filter(|flow| flow.kind == FlowKind::Rent)
            .map(|flow| flow.id.as_str())
            .collect();
        assert_eq!(
            rents,
            ["rent:labour-aristocracy"],
            "a class with no rent, or a period kept before the class bodies, draws none"
        );
        assert!(scene
            .flows_note()
            .is_some_and(|note| note.contains("Tendrils from the edge carry imperial rent")));
    }

    /// A weighing whose won raise is `won`, `in_rent` of it past the clock.
    fn won(won: u64, in_rent: u64) -> ClassSurvival {
        ClassSurvival {
            now: SurvivalWeighing {
                rent_share_micros: 0,
                social_wage_micros: 0,
                won_raise_micros: won,
                comforts_micros: 0,
                strike_pay_micros: 0,
                home_share_micros: 0,
                organization_hours: 0,
                repression_hours: 0,
            },
            before: None,
            won_raise_in_rent_micros: in_rent,
            movement: MovementStanding::NoOrganization,
        }
    }

    #[test]
    fn a_won_raise_reaches_its_class_from_the_periphery_past_the_clock_and_from_profit_below_it() {
        let mut graph = fixture::wayne_graph();
        graph.classes[0].survival = Some(won(9_000_000, 2_000_000));
        let scene = ClassScene::of(&graph);
        let rent = flow(&scene, "won-from-rent:proletariat");
        assert_eq!(rent.kind, FlowKind::WonFromRent);
        assert_eq!(
            (&rent.from, &rent.to),
            (&FlowEnd::Periphery, &at("class:proletariat"))
        );
        // The part beyond the clock is paid out of imperial rent: a gold tendril.
        assert_eq!(rent.amount, FlowAmount::Money(2_000_000));
        let profit = flow(&scene, "won-from-profit:proletariat");
        assert_eq!(profit.kind, FlowKind::WonFromProfit);
        assert_eq!(
            (&profit.from, &profit.to),
            (&production(), &at("class:proletariat"))
        );
        assert_eq!(profit.amount, FlowAmount::Money(7_000_000));
        assert!(scene.flows_note().is_some_and(|note| note.contains(
            "A won raise reaches its class twice: the part past the clock as a gold tendril"
        )));
    }

    #[test]
    fn a_class_with_no_won_raise_or_no_weighing_draws_no_won_raise() {
        let mut graph = fixture::wayne_graph();
        graph.classes[0].survival = Some(won(0, 0));
        // A raise wholly inside the clock comes from profit alone.
        graph.classes[1].survival = Some(won(4_000_000, 0));
        let scene = ClassScene::of(&graph);
        let won: Vec<&str> = scene
            .flows
            .iter()
            .filter(|flow| matches!(flow.kind, FlowKind::WonFromRent | FlowKind::WonFromProfit))
            .map(|flow| flow.id.as_str())
            .collect();
        assert_eq!(won, ["won-from-profit:labour-aristocracy"]);
        // The fixture's other classes carry no weighing (a public or an early period).
        assert!(fixture::wayne_graph()
            .classes
            .iter()
            .all(|class| class.survival.is_none()));
    }

    #[test]
    fn a_class_income_flows_out_of_production_in_money() {
        let mut graph = fixture::wayne_graph();
        graph.classes[0].income_micros = 5_000_000;
        let scene = ClassScene::of(&graph);
        let income = flow(&scene, "income:proletariat");
        assert_eq!(income.kind, FlowKind::Income);
        assert_eq!(
            (&income.from, &income.to),
            (&production(), &at("class:proletariat"))
        );
        assert_eq!(income.amount, FlowAmount::Money(5_000_000));
        assert_eq!(income.medium(), FlowMedium::Money);
        assert!(
            scene
                .flows
                .iter()
                .all(|flow| flow.id != "income:labour-aristocracy"),
            "a class with no income has no arrow of money"
        );
    }

    #[test]
    fn hours_and_money_are_two_media_and_the_figure_is_in_the_unit_of_each() {
        assert_eq!(FlowAmount::Hours(3).medium(), FlowMedium::Hours);
        assert_eq!(FlowAmount::Money(3).medium(), FlowMedium::Money);
        assert_eq!(FlowAmount::Hours(u128::MAX).figure(), u128::MAX);
        assert_eq!(FlowAmount::Money(u64::MAX).figure(), u128::from(u64::MAX));
    }

    #[test]
    fn distributions_flow_out_of_production_to_each_owner_that_was_paid() {
        let mut graph = fixture::wayne_graph();
        graph.owners[1].distributions_micros = 0;
        let scene = ClassScene::of(&graph);
        let paid: Vec<_> = scene
            .flows
            .iter()
            .filter(|flow| flow.kind == FlowKind::Distributed)
            .collect();
        assert_eq!(
            paid.iter().map(|flow| flow.id.as_str()).collect::<Vec<_>>(),
            ["distributed:owner:forge-motor", "distributed:owners:other"]
        );
        for flow in paid {
            assert_eq!(flow.from, production());
            assert_eq!(flow.medium(), FlowMedium::Money, "distributions are money");
            assert_eq!(flow.class, None);
        }
    }

    #[test]
    fn the_public_scene_shows_every_owner_as_one_node_and_names_no_company() {
        let scene = ClassScene::of_public(&fixture::wayne_public());
        let ids: Vec<_> = scene.nodes.iter().map(|node| node.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "class:proletariat",
                "class:labour-aristocracy",
                "class:labour-reserve",
                "class:ownership",
                "workforce:manufacturing:in-county",
                "owners:all"
            ]
        );
        let owners = node(&scene, "owners:all");
        assert_eq!(owners.kind, NodeKind::OtherOwners);
        assert_eq!(owners.name, "All owners · 414 companies");
        assert_eq!(owners.measure, "$11,000,000 distributed");
        for node in &scene.nodes {
            assert!(
                !node.name.contains("forge") && !node.name.contains("idle"),
                "no company is named: {node:?}"
            );
        }
        assert_eq!(
            edge(&scene, "owns:all").spokes,
            [
                spoke("owners:all", 13_000),
                spoke("class:labour-aristocracy", 500),
                spoke("class:ownership", 12_500),
            ]
        );
        assert_eq!(flow(&scene, "distributed:owners:all").to, at("owners:all"));
        // The class totals and their flows are the full view's.
        let full = ClassScene::of(&fixture::wayne_graph());
        assert_eq!(
            node(&scene, "class:proletariat"),
            node(&full, "class:proletariat")
        );
        assert_eq!(
            flow(&scene, "worked:proletariat"),
            flow(&full, "worked:proletariat")
        );
    }

    #[test]
    fn the_public_scene_names_what_it_withholds_in_one_line() {
        let mut graph = fixture::wayne_public();
        let scene = ClassScene::of_public(&graph);
        assert_eq!(
            scene.withheld_note().as_deref(),
            Some(
                "Withheld as the figures of one household or one company: Lumpen; 2 workforce \
                 groups"
            )
        );
        assert_eq!(
            scene.empty_note().as_deref(),
            Some("No one reads Public revenue in Wayne this period")
        );
        graph.withheld_classes.clear();
        graph.withheld_groups = 1;
        graph.owners = None;
        graph.withheld_owners = 1;
        assert_eq!(
            ClassScene::of_public(&graph).withheld_note().as_deref(),
            Some(
                "Withheld as the figures of one household or one company: 1 workforce group; \
                 1 owner"
            )
        );
        graph.withheld_groups = 0;
        graph.withheld_owners = 0;
        assert_eq!(ClassScene::of_public(&graph).withheld_note(), None);
        assert_eq!(
            ClassScene::of(&fixture::wayne_graph()).withheld_note(),
            None
        );
    }
}
