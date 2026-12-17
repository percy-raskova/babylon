//! The nodes an actor holds, and what they grant.

use std::collections::BTreeSet;

use super::{NodeGrant, NodeTag, TreeCatalog, TreeNode, TreeNodeId};
use crate::{PracticeId, PracticeTargetTag};

/// The nodes one actor holds: its declared line.
///
/// A holding is immutable. It grows only through `adopt` and shrinks only
/// through `settle_upkeep`, which each return a new holding, so every held
/// node's requirements are held too and no two held nodes exclude each other.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TreeHolding {
    nodes: BTreeSet<TreeNodeId>,
}

impl TreeHolding {
    /// A holding with no node.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            nodes: BTreeSet::new(),
        }
    }

    /// Whether the node is held.
    #[must_use]
    pub fn contains(&self, id: &TreeNodeId) -> bool {
        self.nodes.contains(id)
    }

    /// The held nodes in id order.
    pub fn iter(&self) -> impl Iterator<Item = &TreeNodeId> {
        self.nodes.iter()
    }

    /// The number of held nodes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Whether no node is held.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// This holding plus one node.
    pub(super) fn with(&self, id: TreeNodeId) -> Self {
        let mut nodes = self.nodes.clone();
        nodes.insert(id);
        Self { nodes }
    }

    /// This holding without the given nodes.
    pub(super) fn without(&self, dropped: &BTreeSet<TreeNodeId>) -> Self {
        Self {
            nodes: self.nodes.difference(dropped).cloned().collect(),
        }
    }
}

/// Every grant of every held node the catalog knows.
fn held_grants<'catalog>(
    catalog: &'catalog TreeCatalog,
    holding: &'catalog TreeHolding,
) -> impl Iterator<Item = &'catalog NodeGrant> {
    holding
        .iter()
        .filter_map(|id| catalog.get(id))
        .flat_map(|node: &TreeNode| node.grants.iter())
}

/// The practices the holding opens.
#[must_use]
pub fn granted_practices(catalog: &TreeCatalog, holding: &TreeHolding) -> BTreeSet<PracticeId> {
    held_grants(catalog, holding)
        .filter_map(|grant| match grant {
            NodeGrant::OpensPractice(practice) => Some(*practice),
            NodeGrant::ValidTarget { .. } | NodeGrant::SetsTag(_) => None,
        })
        .collect()
}

/// The (practice, target kind) pairs the holding opens.
#[must_use]
pub fn granted_targets(
    catalog: &TreeCatalog,
    holding: &TreeHolding,
) -> BTreeSet<(PracticeId, PracticeTargetTag)> {
    held_grants(catalog, holding)
        .filter_map(|grant| match grant {
            NodeGrant::ValidTarget { practice, target } => Some((*practice, *target)),
            NodeGrant::OpensPractice(_) | NodeGrant::SetsTag(_) => None,
        })
        .collect()
}

/// The tags the holding sets.
#[must_use]
pub fn tags(catalog: &TreeCatalog, holding: &TreeHolding) -> BTreeSet<NodeTag> {
    held_grants(catalog, holding)
        .filter_map(|grant| match grant {
            NodeGrant::SetsTag(tag) => Some(tag.clone()),
            NodeGrant::OpensPractice(_) | NodeGrant::ValidTarget { .. } => None,
        })
        .collect()
}
