//! The validated set of tree nodes an actor can adopt from.

use std::collections::BTreeMap;
use std::fmt::{Display, Formatter, Result as FormatResult};

use super::{TreeNode, TreeNodeId};

/// Why a set of nodes is not a catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogError {
    /// Two nodes share an id.
    DuplicateNode(TreeNodeId),
    /// A node's adoption cost spends negative money.
    NegativeCost(TreeNodeId),
    /// A node's upkeep spends negative money.
    NegativeUpkeep(TreeNodeId),
    /// A node grants nothing.
    EmptyGrants(TreeNodeId),
    /// A node excludes itself.
    ExcludesItself(TreeNodeId),
    /// A node's parent, requirement or exclusion names no node in the catalog.
    UnknownReference {
        node: TreeNodeId,
        reference: TreeNodeId,
    },
    /// A node's parent, requirement or exclusion is a node of another tree.
    CrossTreeReference {
        node: TreeNodeId,
        reference: TreeNodeId,
    },
    /// A node's parent is not among its requirements.
    ParentNotRequired(TreeNodeId),
    /// A node both requires and excludes another node.
    RequiresAndExcludes { node: TreeNodeId, other: TreeNodeId },
    /// A node excludes another that does not exclude it back.
    AsymmetricExclusion { node: TreeNodeId, other: TreeNodeId },
    /// The requirements hold a cycle through this node.
    RequirementCycle(TreeNodeId),
}

impl Display for CatalogError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        write!(f, "tree catalog: {self:?}")
    }
}

impl std::error::Error for CatalogError {}

/// A validated catalog of doctrine and State nodes, keyed and iterated by id.
///
/// Every reference resolves inside the node's own tree, exclusion is
/// symmetric, and the requirements form a directed acyclic graph. Each node
/// has a requirement depth: zero for a node with no requirement, otherwise one
/// more than its deepest requirement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeCatalog {
    nodes: BTreeMap<TreeNodeId, TreeNode>,
    depths: BTreeMap<TreeNodeId, usize>,
}

impl TreeCatalog {
    /// Validate the nodes into a catalog. The input order does not matter.
    ///
    /// # Errors
    ///
    /// Returns the first [`CatalogError`]: a duplicate id first; then, node by
    /// node in id order, negative cost money, negative upkeep money, empty
    /// grants, a self-exclusion, an unknown or cross-tree parent, requirement
    /// or exclusion (in that order), a parent outside the requirements, a node
    /// required and excluded, and a one-sided exclusion; last, a requirement
    /// cycle, named by the first node found on it searching in id order.
    pub fn new(nodes: Vec<TreeNode>) -> Result<Self, CatalogError> {
        let mut by_id = BTreeMap::new();
        for node in nodes {
            let id = node.id.clone();
            if by_id.insert(id.clone(), node).is_some() {
                return Err(CatalogError::DuplicateNode(id));
            }
        }
        for node in by_id.values() {
            check_node(&by_id, node)?;
        }
        let depths = requirement_depths(&by_id)?;
        Ok(Self {
            nodes: by_id,
            depths,
        })
    }

    /// The node with this id.
    #[must_use]
    pub fn get(&self, id: &TreeNodeId) -> Option<&TreeNode> {
        self.nodes.get(id)
    }

    /// The node's requirement depth.
    #[must_use]
    pub fn depth(&self, id: &TreeNodeId) -> Option<usize> {
        self.depths.get(id).copied()
    }

    /// Every node in id order.
    pub fn nodes(&self) -> impl Iterator<Item = &TreeNode> {
        self.nodes.values()
    }

    /// The number of nodes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Whether the catalog has no node.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
}

/// The rules one node must meet against the whole set.
fn check_node(by_id: &BTreeMap<TreeNodeId, TreeNode>, node: &TreeNode) -> Result<(), CatalogError> {
    if node.cost.money_micros < 0 {
        return Err(CatalogError::NegativeCost(node.id.clone()));
    }
    if node.upkeep.money_micros < 0 {
        return Err(CatalogError::NegativeUpkeep(node.id.clone()));
    }
    if node.grants.is_empty() {
        return Err(CatalogError::EmptyGrants(node.id.clone()));
    }
    if node.excludes.contains(&node.id) {
        return Err(CatalogError::ExcludesItself(node.id.clone()));
    }
    let references = node
        .parent
        .iter()
        .chain(&node.requires)
        .chain(&node.excludes);
    for reference in references {
        let Some(other) = by_id.get(reference) else {
            return Err(CatalogError::UnknownReference {
                node: node.id.clone(),
                reference: reference.clone(),
            });
        };
        if other.tree != node.tree {
            return Err(CatalogError::CrossTreeReference {
                node: node.id.clone(),
                reference: reference.clone(),
            });
        }
    }
    if let Some(parent) = &node.parent {
        if !node.requires.contains(parent) {
            return Err(CatalogError::ParentNotRequired(node.id.clone()));
        }
    }
    if let Some(other) = node.requires.intersection(&node.excludes).next() {
        return Err(CatalogError::RequiresAndExcludes {
            node: node.id.clone(),
            other: other.clone(),
        });
    }
    for other in &node.excludes {
        let excludes_back = by_id
            .get(other)
            .is_some_and(|other| other.excludes.contains(&node.id));
        if !excludes_back {
            return Err(CatalogError::AsymmetricExclusion {
                node: node.id.clone(),
                other: other.clone(),
            });
        }
    }
    Ok(())
}

/// Where a node stands in the depth-first search.
enum Visit {
    InProgress,
    Done(usize),
}

/// Each node's requirement depth, refusing a cycle.
fn requirement_depths(
    by_id: &BTreeMap<TreeNodeId, TreeNode>,
) -> Result<BTreeMap<TreeNodeId, usize>, CatalogError> {
    let mut visits = BTreeMap::new();
    for id in by_id.keys() {
        visit(by_id, id, &mut visits)?;
    }
    Ok(visits
        .into_iter()
        .map(|(id, state)| match state {
            Visit::Done(depth) => (id, depth),
            Visit::InProgress => unreachable!("every search finishes or returns a cycle"),
        })
        .collect())
}

fn visit(
    by_id: &BTreeMap<TreeNodeId, TreeNode>,
    id: &TreeNodeId,
    visits: &mut BTreeMap<TreeNodeId, Visit>,
) -> Result<usize, CatalogError> {
    match visits.get(id) {
        Some(Visit::Done(depth)) => return Ok(*depth),
        Some(Visit::InProgress) => return Err(CatalogError::RequirementCycle(id.clone())),
        None => {}
    }
    visits.insert(id.clone(), Visit::InProgress);
    let node = by_id
        .get(id)
        .expect("check_node resolved every requirement before the search");
    let mut depth = 0;
    for requirement in &node.requires {
        depth = depth.max(visit(by_id, requirement, visits)? + 1);
    }
    visits.insert(id.clone(), Visit::Done(depth));
    Ok(depth)
}
