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
//! The seam for the industry layer is here. A production relation of the supply chain is one
//! more [`EdgeKind`], with nodes and hyperedges added to the same [`ClassScene`]. A strike
//! path is then a set of hyperedge ids that the scene lights. Neither exists yet.

use babylon_persistence::observer_reader::{
    ClassLinkTarget, ClassNode, ClassOrientation, ClassRelation, CountyClassGraph,
    WorkforceGroupKey, WorkplacePlacement,
};

use crate::class_layout::{LayoutEdge, LayoutGraph, LayoutGraphError, LayoutNode, NodeKind};
use crate::human_numbers;

/// The share of the largest class that the largest owner takes as its size weight.
///
/// Designed, for display only. Persons and money have no common unit, so the distributions
/// of the owners are set against each other, and the largest owner stands at one sixteenth
/// of the area of the largest class.
const OWNER_SIZE_DIVISOR: u128 = 16;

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

/// The nodes and the hyperedges of one county's class hypergraph.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ClassScene {
    pub(crate) nodes: Vec<SceneNode>,
    pub(crate) edges: Vec<SceneEdge>,
    /// The classes no household stands in this period, in class order. They have no node.
    pub(crate) empty: Vec<ClassRelation>,
}

impl ClassScene {
    /// The scene of this reading.
    pub(crate) fn of(graph: &CountyClassGraph) -> Self {
        let largest_class = graph
            .classes
            .iter()
            .filter(|class| class.households > 0)
            .map(|class| class.persons)
            .max()
            .unwrap_or(0);
        let largest_distribution = graph
            .owners
            .iter()
            .map(|owner| owner.distributions_micros)
            .chain(graph.other_owners.map(|rest| rest.distributions_micros))
            .max()
            .unwrap_or(0);
        let largest_income = graph
            .classes
            .iter()
            .filter(|class| class.households > 0)
            .map(|class| class.income_micros)
            .max()
            .unwrap_or(0);
        let owner_size =
            |distributions| owner_size(distributions, largest_distribution, largest_class);

        let mut scene = Self::default();
        for class in &graph.classes {
            // A link counts households that stand in its class, so no link of the reading
            // joins a class that is left out here.
            if class.households == 0 {
                scene.empty.push(class.relation);
                continue;
            }
            scene.nodes.push(SceneNode {
                id: class_id(class.relation),
                kind: NodeKind::Class,
                class: Some(class.relation),
                size: class_size(class, largest_income, largest_class),
                name: class_name(class.relation).into(),
                measure: class_measure(class),
            });
        }
        for group in &graph.workforces {
            let anchor = workforce_id(group.key);
            scene.nodes.push(SceneNode {
                id: anchor.clone(),
                kind: NodeKind::WorkforceGroup,
                class: None,
                size: group.employed,
                name: workforce_name(group.key),
                measure: format!("{} employed", human_numbers::grouped(group.employed.into())),
            });
            let target = ClassLinkTarget::Workforce(group.key);
            let id = format!("works:{}", workforce_tag(group.key));
            scene.join(graph, id, EdgeKind::Workforce, anchor, &target);
        }
        for owner in &graph.owners {
            let anchor = format!("owner:{}", owner.company);
            scene.nodes.push(SceneNode {
                id: anchor.clone(),
                kind: NodeKind::Owner,
                class: None,
                size: owner_size(owner.distributions_micros),
                name: owner.label.clone().unwrap_or_else(|| owner.company.clone()),
                measure: distributed(owner.distributions_micros),
            });
            let target = ClassLinkTarget::Owner(owner.company.clone());
            let id = format!("owns:{}", owner.company);
            scene.join(graph, id, EdgeKind::Ownership, anchor, &target);
        }
        if let Some(rest) = graph.other_owners {
            scene.nodes.push(SceneNode {
                id: OTHER_OWNERS_ID.into(),
                kind: NodeKind::OtherOwners,
                class: None,
                size: owner_size(rest.distributions_micros),
                name: format!(
                    "{} other owners",
                    human_numbers::grouped(rest.companies.into())
                ),
                measure: distributed(rest.distributions_micros),
            });
            scene.join(
                graph,
                "owns:other".into(),
                EdgeKind::Ownership,
                OTHER_OWNERS_ID.into(),
                &ClassLinkTarget::OtherOwners,
            );
        }
        scene
    }

    /// Adds the hyperedge that joins `anchor` to each class linked to `target`. A target that
    /// no class is linked to gets no hyperedge: a relation that joins no class is not drawn.
    fn join(
        &mut self,
        graph: &CountyClassGraph,
        id: String,
        kind: EdgeKind,
        anchor: String,
        target: &ClassLinkTarget,
    ) {
        let classes: Vec<SceneSpoke> = graph
            .links
            .iter()
            .filter(|link| &link.target == target)
            .map(|link| SceneSpoke {
                node: class_id(link.class),
                households: link.households,
            })
            .collect();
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
        let last = class_name(*last);
        let named = if rest.is_empty() {
            last.to_owned()
        } else {
            let rest: Vec<_> = rest.iter().copied().map(class_name).collect();
            format!("{} or {last}", rest.join(", "))
        };
        Some(format!("No one reads {named} in Wayne this period"))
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
/// income. A class with neither shows the households that stand in it. A class whose body
/// stored an imperial rent above zero (ADR365) adds it, in hours to the nearest hour. Once the
/// orientation has read its households, a second line counts its persons by where they survive
/// (ledger 1.2).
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
fn orientation_line(orientation: &ClassOrientation) -> Option<String> {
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
            "{} households",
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
        ClassRelation::LabourAristocracy => "Labour aristocracy",
        ClassRelation::LabourReserve => "Labour reserve",
        ClassRelation::Lumpen => "Lumpen",
        ClassRelation::Ownership => "Ownership",
        ClassRelation::PublicRevenue => "Public revenue",
    }
}

#[cfg(test)]
pub(crate) mod fixture {
    use babylon_kernel::economic_identity::EconomicFunction;
    use babylon_persistence::observer_reader::{
        ClassLink, ClassLinkTarget, ClassNode, ClassOrientation, ClassRelation, CountyClassGraph,
        OtherOwners, OwnerNode, WorkforceGroup, WorkforceGroupKey, WorkplacePlacement,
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
            hours_unknown_micros: 0,
            units_unmeasured_micros: 0,
            imperial_rent_micros: None,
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
            reserve: 0,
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

    /// Six classes, three workforce groups, two named owners and the other owners, with
    /// eight links. The unplaced group and the owner "idle-holdings" have no link. No
    /// household stands in the public revenue, so the scene leaves that class out.
    pub(crate) fn wayne_graph() -> CountyClassGraph {
        use ClassLinkTarget::{OtherOwners as Rest, Owner, Workforce};
        use ClassRelation::{
            LabourAristocracy, LabourReserve, Lumpen, Ownership, Proletariat, PublicRevenue,
        };
        CountyClassGraph {
            county: read::wayne(),
            households: 700_000,
            classes: [
                class(Proletariat, 1_200_000),
                class(LabourAristocracy, 300_000),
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
        }
    }
}

#[cfg(test)]
mod tests {
    use babylon_persistence::observer_reader::{ClassOrientation, ClassRelation};

    use super::fixture::{self, CARE, MAKING, UNPLACED};
    use super::{class_name, workforce_id, ClassScene, EdgeKind, SceneEdge, SceneNode, SceneSpoke};
    use crate::class_layout::NodeKind;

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
                "Labour aristocracy",
                "Labour reserve",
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
        assert_eq!(node(&scene, "class:public-revenue").measure, "7 households");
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
            Some("No one reads Labour aristocracy or Public revenue in Wayne this period")
        );
        graph.classes[4].households = 0;
        graph
            .links
            .retain(|link| link.class != ClassRelation::Ownership);
        assert_eq!(
            ClassScene::of(&graph).empty_note().as_deref(),
            Some(
                "No one reads Labour aristocracy, Ownership or Public revenue in Wayne this \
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
}
